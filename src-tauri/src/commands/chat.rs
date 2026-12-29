//! Chat with Meetesh: ask a question and get an answer written from your meetings (see `assist::chat`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use parking_lot::Mutex;

use meetesh_core::assist::chat_actions::{self, ChatAction, Parsed};
use meetesh_core::assist::chat::{answer, chat_messages_for, gather_sources, mark_cited, ChatFormat, ChatSource, LiveContext};
use meetesh_core::assist::prompt::{recent_window, transcript_lines};
use meetesh_core::assist::summary::SummaryRun;
use meetesh_core::assist::Assistant;
use meetesh_core::db::ChatEntry;
use meetesh_core::{Error, Result};
use meetesh_core::error::no_panic;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::{get_assistant, get_notes_assistant, release_unused_assistants, AppState};

pub const CHAT_PIECE: &str = "chat-piece";
pub const CHAT_DONE: &str = "chat-done";

/// How much of the live meeting a question about "this meeting" can see.
const LIVE_WINDOW_MS: i64 = 10 * 60 * 1000;

/// The answer being written (only one at a time). Setting it stops the answer.
static CURRENT: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

#[derive(Clone, Serialize)]
struct ChatPiece {
    text: String,
    /// The model started over (a more important job wanted the processor): clear what was shown.
    restart: bool,
}

#[derive(Clone, Serialize)]
pub struct ChatDone {
    /// The saved answer, `None` when it failed or was stopped before any text.
    pub entry: Option<ChatEntry>,
    /// The places found, shown while the answer is written and kept with it.
    sources: Vec<ChatSource>,
    cancelled: bool,
    pub error: Option<String>,
}

/// The saved conversation, oldest first.
#[tauri::command]
pub fn chat_history(state: State<AppState>) -> Result<Vec<ChatEntry>> {
    state.db.lock().chat_history(200)
}

/// Forget the whole conversation.
#[tauri::command]
pub fn chat_clear(state: State<AppState>) -> Result<()> {
    state.db.lock().clear_chat()
}

/// Remove one message.
#[tauri::command]
pub fn chat_delete(state: State<AppState>, id: i64) -> Result<()> {
    state.db.lock().delete_chat_message(id)
}

/// Stop the answer being written.
#[tauri::command]
pub fn chat_cancel() {
    if let Some(c) = CURRENT.lock().as_ref() {
        c.store(true, Ordering::SeqCst);
    }
}

struct Clear;
impl Drop for Clear {
    fn drop(&mut self) {
        *CURRENT.lock() = None;
    }
}

/// Ask a question. The question is saved at once; the answer streams as `chat-piece` events and ends with `chat-done`.
/// When a meeting is being recorded, its latest lines are part of what can be asked about.
#[tauri::command]
pub fn chat_send(app: AppHandle, state: State<AppState>, question: String, format: Option<String>) -> Result<ChatEntry> {
    send_question(app, &state, question, format, None)
}

/// What to do with the finished answer besides showing it (the phone's question sends it back to the phone).
pub type OnDone = Box<dyn FnOnce(&ChatDone) + Send>;

/// `chat_send` for callers that are not the window: the same question, saving and answering, plus a callback.
pub fn send_question(app: AppHandle, state: &AppState, question: String, format: Option<String>, on_done: Option<OnDone>) -> Result<ChatEntry> {
    let format = ChatFormat::parse(format.as_deref().unwrap_or("answer"));
    let question = question.trim().to_string();
    if question.is_empty() {
        return Err(Error::Other("Type a question first.".into()));
    }
    if !crate::commands::features::active(&state, "chat") {
        return Err(Error::Other("Chat is turned off in Settings > Features.".into()));
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut cur = CURRENT.lock();
        if cur.is_some() {
            return Err(Error::Other("An answer is already being written. Stop it or wait for it.".into()));
        }
        *cur = Some(cancel.clone());
    }
    let (asked, history) = {
        let db = state.db.lock();
        // The earlier turns, taken before this question is saved, so it is not shown twice.
        let history: Vec<(String, String)> = db.chat_history(12)?.into_iter().map(|m| (m.role, m.text)).collect();
        let id = db.add_chat_message("user", &question, &[])?;
        (db.chat_history(1).map(|mut v| v.pop()).ok().flatten().filter(|m| m.id == id), history)
    };
    let asked = asked.ok_or_else(|| Error::Other("could not save the question".into()))?;
    let interactive = state.gate.begin_interactive();

    std::thread::spawn(move || {
        let _interactive = interactive;
        let _clear = Clear;
        let st = app.state::<AppState>();
        let done = no_panic(|| Ok(run(&app, &st, &question, &history, &cancel, format)))
            .unwrap_or_else(|e| ChatDone { entry: None, sources: Vec::new(), cancelled: false, error: Some(e.to_string()) });
        if let Some(f) = on_done {
            f(&done);
        }
        let _ = app.emit(CHAT_DONE, done);
        release_unused_assistants(&app);
    });
    Ok(asked)
}

fn run(app: &AppHandle, st: &AppState, question: &str, history: &[(String, String)], cancel: &Arc<AtomicBool>, format: ChatFormat) -> ChatDone {
    let fail = |e: Error, sources: Vec<ChatSource>| ChatDone {
        entry: None,
        sources,
        cancelled: matches!(e, Error::Cancelled),
        error: if matches!(e, Error::Cancelled) { None } else { Some(e.to_string()) },
    };

    // What is being recorded now, if anything.
    let live = st.active.lock().as_ref().map(|a| a.meeting_id);
    let live_tail = live.and_then(|id| {
        let db = st.db.lock();
        let segs = db.get_transcript(id).ok()?;
        let title = db.get_meeting(id).ok()?.title;
        Some((id, title, transcript_lines(&recent_window(&segs, LIVE_WINDOW_MS)).join("\n")))
    });
    let ctx = live_tail.as_ref().map(|(id, title, tail)| LiveContext { meeting_id: *id, title, tail });
    let mut sources = match gather_sources(&st.db.lock(), question, ctx.as_ref()) {
        Ok(s) => s,
        Err(e) => return fail(e, vec![]),
    };
    let who = st.db.lock().profile().map(|p| p.about_line()).unwrap_or_default();
    let messages = chat_messages_for(question, history, &sources, format, &who);

    // Online notes provider if the person turned it on (their text then goes there, as for notes);
    // otherwise the on-device model: the small hints model while recording (it stays loaded and is quick),
    // the notes model otherwise.
    let remote = match crate::commands::online::active(st) {
        Ok(r) => r,
        Err(e) => return fail(e, sources),
    };
    let local;
    let (assistant, mut run): (&dyn Assistant, SummaryRun) = match &remote {
        Some((r, _)) => (r, SummaryRun::plain(cancel.clone())),
        None => {
            let loaded = if live.is_some() { get_assistant(app) } else { get_notes_assistant(app) };
            match loaded {
                Ok(a) => {
                    local = a;
                    (local.as_ref(), SummaryRun::plain(cancel.clone()))
                }
                Err(e) => return fail(e, sources),
            }
        }
    };
    run.yield_to = Some(st.asr_pending.clone()); // live transcription goes first
    let so_far = std::cell::RefCell::new(String::new());
    let text = answer(
        assistant,
        &run,
        &messages,
        &mut |piece| {
            let mut shown = so_far.borrow_mut();
            shown.push_str(piece);
            let _ = app.emit(CHAT_PIECE, ChatPiece { text: shown.clone(), restart: false });
            !cancel.load(Ordering::Relaxed)
        },
        &mut || {
            so_far.borrow_mut().clear();
            let _ = app.emit(CHAT_PIECE, ChatPiece { text: String::new(), restart: true });
        },
    );
    match text {
        Ok(text) if !text.is_empty() => {
            mark_cited(&text, &mut sources);
            // One lock for both steps: taking it twice in one statement waits on itself and freezes the app.
            let saved = {
                let db = st.db.lock();
                db.add_chat_message("assistant", &text, &sources).and_then(|_| db.chat_history(1).map(|mut v| v.pop()))
            };
            match saved {
                Ok(entry) => ChatDone { entry, sources, cancelled: false, error: None },
                Err(e) => fail(e, sources),
            }
        }
        Ok(_) => fail(Error::Other("The model gave no answer. Try asking again.".into()), sources),
        Err(e) => fail(e, sources),
    }
}

/// Keep a chat answer as a note: a new meeting with no recording, titled with the question, whose notes are the answer.
#[tauri::command]
pub fn chat_save_note(state: State<AppState>, question: String, text: String) -> Result<meetesh_core::Meeting> {
    let title: String = question.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    let db = state.db.lock();
    let m = db.create_meeting(Some(if title.is_empty() { "Note from Chat" } else { &title }))?;
    db.set_summary(m.id, text.trim(), "chat")
}

/// Read a typed request that would change something ("star this meeting", "set the category of X to Y", "add action …
/// to thread Z"). Nothing is written: the answer says what would change, or `question` when it is an ordinary question.
#[tauri::command]
pub fn chat_propose(state: State<AppState>, request: String) -> Result<Parsed> {
    if !crate::commands::features::active(&state, "chat") {
        return Err(Error::Other("Chat is turned off in Settings > Features.".into()));
    }
    // "this meeting" is the one being recorded, if any. Read it first: never lock two mutexes in one statement.
    let live = state.active.lock().as_ref().map(|a| a.meeting_id);
    let db = state.db.lock();
    chat_actions::propose(&db, &request, live)
}

/// Make a change the person confirmed. Returns the change that undoes it (apply that to undo), if there is one.
#[tauri::command]
pub fn chat_apply(state: State<AppState>, action: ChatAction) -> Result<Option<ChatAction>> {
    let db = state.db.lock();
    chat_actions::apply(&db, &action)
}
