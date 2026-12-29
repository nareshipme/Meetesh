//! English translation of a meeting's transcript lines, on request, by the on-device notes model.
//! The original transcript is never changed; each line's translation is stored beside it
//! (`transcript_segments.translation`). One meeting at a time; progress arrives as `translation-progress`.

use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use parking_lot::Mutex;

use meetesh_core::assist::summary::SummaryRun;
use meetesh_core::assist::translate::{batches, looks_english, translate_batch};
use meetesh_core::{Error, Result};
use meetesh_core::error::no_panic;
use tauri::{AppHandle, Emitter, Manager};

use crate::events::{SummaryEvent, TRANSLATION_PROGRESS};
use crate::state::{get_notes_assistant, release_unused_assistants, AppState};

/// Meetings being translated now.
static RUNNING: Mutex<Option<HashSet<i64>>> = Mutex::new(None);

fn emit(app: &AppHandle, meeting_id: i64, state: &'static str, done: usize, total: usize, error: Option<String>) {
    let _ = app.emit(TRANSLATION_PROGRESS, SummaryEvent { meeting_id, state, position: 0, paused_for: None, done, total, finished: state == "finished", cancelled: false, error });
}

/// Translate every line of the meeting that has no translation yet into English. Returns at once.
#[tauri::command]
pub fn translate_meeting(app: AppHandle, id: i64) -> Result<()> {
    {
        let mut r = RUNNING.lock();
        if !r.get_or_insert_with(HashSet::new).insert(id) {
            return Err(Error::Other("This meeting is already being translated".into()));
        }
    }
    emit(&app, id, "running", 0, 1, None);
    std::thread::Builder::new()
        .name("meetesh-translate".into())
        .spawn(move || {
            let result = no_panic(|| run(&app, id));
            RUNNING.lock().get_or_insert_with(HashSet::new).remove(&id);
            match result {
                Ok(()) => emit(&app, id, "finished", 1, 1, None),
                Err(e) => {
                    log::warn!("translation failed: {e}");
                    emit(&app, id, "finished", 0, 1, Some(e.to_string()));
                }
            }
            release_unused_assistants(&app);
        })
        .expect("spawn translate worker");
    Ok(())
}

/// Forget a meeting's translations (to translate it again, for instance with a different model).
#[tauri::command]
pub fn clear_translation(app: AppHandle, id: i64) -> Result<()> {
    app.state::<AppState>().db.lock().clear_translations(id)
}

fn run(app: &AppHandle, id: i64) -> Result<()> {
    let st = app.state::<AppState>();
    let lines = st.db.lock().untranslated_lines(id)?;
    // Lines that are plainly English need no model: they are their own translation.
    let (english, other): (Vec<_>, Vec<_>) = lines.into_iter().partition(|(_, t)| looks_english(t));
    {
        let db = st.db.lock();
        for (line, text) in &english {
            db.set_line_translation(*line, text)?;
        }
    }
    if other.is_empty() {
        return Ok(());
    }
    // The text never leaves the computer: always the on-device model, whatever the notes setting says.
    let cancel = Arc::new(AtomicBool::new(false));
    if !st.gate.wait_for_turn(true, &cancel, |_| {}) {
        return Err(Error::Cancelled);
    }
    let assistant = get_notes_assistant(app)?;
    let run = SummaryRun { cancel: cancel.clone(), yield_to: Some(st.asr_pending.clone()), gate: Some(st.gate.clone()), cpu_bound: !assistant.uses_gpu(), on_pause: None };
    let groups = batches(&other);
    let total = groups.len();
    for (i, group) in groups.iter().enumerate() {
        let done = translate_batch(assistant.as_ref(), &run, group)?;
        {
            let db = st.db.lock();
            // The meeting may have been deleted or transcribed again meanwhile: an update then changes nothing.
            for (line, text) in done {
                db.set_line_translation(line, &text)?;
            }
        }
        emit(app, id, "running", i + 1, total, None);
    }
    Ok(())
}
