//! Settings > Phone: switch phone connections on and off, show a pairing code, list and remove phones.

use meetesh_core::{Error, Result};
use meetesh_sync::{OfferInfo, Status};
use std::collections::HashMap;
use std::sync::OnceLock;
use parking_lot::Mutex;

use meetesh_core::assist::chat_actions::{self, ChatAction, Parsed};

use meetesh_core::sync::protocol::ServerMsg;
use tauri::{AppHandle, Manager, State};

use crate::state::AppState;

pub const FEATURE_KEY: &str = "feature.phone";
/// Tried first, so a phone paired earlier finds the laptop at the same place; another is chosen if it is taken.
pub const PREFERRED_PORT: u16 = 47890;

fn status(state: &AppState) -> Result<Status> {
    state.phone.status().map_err(Error::Other)
}

#[tauri::command]
pub fn phone_info(state: State<AppState>) -> Result<Status> {
    status(&state)
}

/// Turning on is the consent: the screen says what it opens before this is called.
#[tauri::command]
pub async fn set_phone_enabled(state: State<'_, AppState>, on: bool) -> Result<Status> {
    if on {
        state.phone.start(PREFERRED_PORT).await.map_err(Error::Other)?;
    } else {
        state.phone.stop();
    }
    state.db.lock().set_setting(FEATURE_KEY, if on { "on" } else { "off" })?;
    log::info!("phone connections turned {}", if on { "on" } else { "off" });
    status(&state)
}

/// A new pairing code (the text for the QR code). Each call replaces the previous code.
#[tauri::command]
pub fn phone_pair_offer(state: State<AppState>) -> Result<OfferInfo> {
    state.phone.new_offer().map_err(Error::Other)
}

#[tauri::command]
pub fn phone_revoke(state: State<AppState>, id: i64) -> Result<Status> {
    state.phone.revoke(id).map_err(Error::Other)?;
    status(&state)
}

static APP: OnceLock<AppHandle> = OnceLock::new();

/// Changes a phone was asked to confirm, by (phone, question number): what to do on yes, and its one-line summary.
/// Kept in memory only, so a restart forgets them and the phone's buttons then get "nothing was waiting".
static PENDING: Mutex<Option<HashMap<(i64, u32), (ChatAction, String)>>> = Mutex::new(None);

/// Remember the app so a phone's question can be answered from the receiver's thread. Called once at start.
pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

/// What the receiver reports. Audio is handled elsewhere (it arrives many times a second); a phone's question goes
/// to Chat and the answer goes back to that phone.
pub fn on_event(e: meetesh_sync::Event) {
    use meetesh_sync::Event;
    match e {
        Event::Audio { .. } => {}
        Event::Chat { device_id, id, text } => {
            log::info!("phone: question from device {device_id}");
            let Some(app) = APP.get().cloned() else { return };
            let reply = |app: &AppHandle, text: String| {
                app.state::<AppState>().phone.send_to(device_id, ServerMsg::ChatAnswer { id, text, proposal: None });
            };
            // A request to change something ("star this meeting") is read without the model and sent back to be
            // confirmed on the phone; anything else is a question for the model.
            {
                let st = app.state::<AppState>();
                PENDING.lock().get_or_insert_with(HashMap::new).remove(&(device_id, id));
                let live = st.active.lock().as_ref().map(|a| a.meeting_id);
                let parsed = if crate::commands::features::active(&st, "chat") { Some(chat_actions::propose(&st.db.lock(), &text, live)) } else { None };
                match parsed {
                    Some(Ok(Parsed::Proposal { proposal })) => {
                        let shown = format!("{}\n{}", proposal.summary, proposal.detail).trim().to_string();
                        let mut p = PENDING.lock();
                        let map = p.get_or_insert_with(HashMap::new);
                        if map.len() >= 50 {
                            map.clear(); // never grows without bound
                        }
                        map.insert((device_id, id), (proposal.action, proposal.summary.clone()));
                        drop(p);
                        st.phone.send_to(device_id, ServerMsg::ChatAnswer { id, text: shown, proposal: Some(proposal.summary) });
                        return;
                    }
                    Some(Ok(Parsed::Unclear { message })) => {
                        reply(&app, message);
                        return;
                    }
                    _ => {} // an ordinary question (or Chat is off: the answer below says so)
                }
            }
            let done_app = app.clone();
            let st = app.state::<AppState>();
            let started = crate::commands::chat::send_question(
                app.clone(),
                &st,
                text,
                None,
                Some(Box::new(move |d| {
                    let text = match (&d.entry, &d.error) {
                        (Some(entry), _) => entry.text.clone(),
                        (None, Some(err)) => format!("No answer: {err}"),
                        (None, None) => "No answer (it was stopped).".to_string(),
                    };
                    done_app.state::<AppState>().phone.send_to(device_id, ServerMsg::ChatAnswer { id, text, proposal: None });
                })),
            );
            if let Err(err) = started {
                reply(&app, format!("No answer: {err}"));
            }
        }
        Event::Confirm { device_id, id, yes } => {
            let Some(app) = APP.get().cloned() else { return };
            let st = app.state::<AppState>();
            let pending = PENDING.lock().get_or_insert_with(HashMap::new).remove(&(device_id, id));
            let text = match pending {
                None => "Nothing was waiting for an answer.".to_string(),
                Some(_) if !yes => "Okay, left it as it was.".to_string(),
                Some((action, summary)) => match chat_actions::apply(&st.db.lock(), &action) {
                    Ok(_) => format!("Done: {summary}"),
                    Err(e) => format!("Could not do it: {e}"),
                },
            };
            log::info!("phone: confirm {id}={yes} from device {device_id}");
            st.phone.send_to(device_id, ServerMsg::ChatAnswer { id, text, proposal: None });
        }
        // Late frames were saved before the phone was told so; once they stop coming, they become a meeting.
        Event::LateAudio { .. } => schedule_late_import(),
        other => log::info!("phone: {other:?}"),
    }
}

/// Called once at start: phone connections come back by themselves if they were on when the app was last closed.
pub fn resume_at_startup(app: &tauri::AppHandle) {
    use tauri::Manager;
    let on = app.state::<AppState>().db.lock().get_setting(FEATURE_KEY).ok().flatten().as_deref() == Some("on");
    if !on {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let phone = app.state::<AppState>().phone.clone();
        if let Err(e) = phone.start(PREFERRED_PORT).await {
            log::warn!("phone connections could not start: {e}");
        }
    });
}


/// Late stretches shorter than this (10 seconds) wait until more arrives next to them.
const MIN_LATE_FRAMES: u32 = 20;
/// How long after the last late frame the stretch is turned into a meeting.
const LATE_QUIET: std::time::Duration = std::time::Duration::from_secs(20);

static LATE_TICKET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Called for every late frame: only the call that is still the newest after a quiet spell does the import.
fn schedule_late_import() {
    use std::sync::atomic::Ordering;
    let ticket = LATE_TICKET.fetch_add(1, Ordering::SeqCst) + 1;
    let Some(app) = APP.get().cloned() else { return };
    std::thread::spawn(move || {
        std::thread::sleep(LATE_QUIET);
        if LATE_TICKET.load(Ordering::SeqCst) != ticket {
            return;
        }
        import_late_stretches(&app);
    });
}

/// Deal with each saved late stretch that is long enough. The parts of it that lie inside a finished meeting recorded
/// with the phone as its microphone are put back into that meeting (patched into its silence, transcribed, notes
/// marked out of date); whatever is left, or whatever could not be put back, becomes a meeting "Recovered from phone",
/// transcribed like an imported recording. Nothing is dropped: the saved sound stays on disk either way.
fn import_late_stretches(app: &AppHandle) {
    let st = app.state::<AppState>();
    let Some(dir) = st.phone.late_audio_dir() else { return };
    let stretches = match st.phone.take_late_stretches(MIN_LATE_FRAMES) {
        Ok(s) => s,
        Err(e) => {
            log::warn!("phone: late stretches unreadable: {e}");
            return;
        }
    };
    let audio = meetesh_core::sync::session_audio::SessionAudio::new(dir.clone());
    for (device, session, whole_from, whole_to) in stretches {
        for (from, to) in put_back_into_meetings(app, &audio, device, &session, whole_from, whole_to) {
            recover_as_meeting(app, &audio, &dir, device, &session, from, to);
        }
    }
}

/// Put what can be put back into the meetings it belongs to; returns the frames that remain.
fn put_back_into_meetings(app: &AppHandle, audio: &meetesh_core::sync::session_audio::SessionAudio, device: i64, session: &str, from: u32, to: u32) -> Vec<(u32, u32)> {
    let st = app.state::<AppState>();
    let sources = st.phone.phone_sources_of(device, session).unwrap_or_default();
    let (inside, mut left) = meetesh_core::db::plan_late_stretch(&sources, from, to);
    for (meeting_id, lo, hi) in inside {
        let Some((_, source)) = sources.iter().find(|(id, _)| *id == meeting_id) else { continue };
        match put_back_into_meeting(app, audio, device, session, meeting_id, source, lo, hi) {
            Ok(()) => log::info!("phone: late audio (frames {lo}-{hi}) went back into meeting {meeting_id}"),
            Err(e) => {
                log::warn!("phone: late audio could not go back into meeting {meeting_id}: {e}");
                left.push((lo, hi));
            }
        }
    }
    left
}

#[allow(clippy::too_many_arguments)]
fn put_back_into_meeting(
    app: &AppHandle,
    audio: &meetesh_core::sync::session_audio::SessionAudio,
    device: i64,
    session: &str,
    meeting_id: i64,
    source: &meetesh_core::db::PhoneSource,
    lo: u32,
    hi: u32,
) -> std::result::Result<(), String> {
    use meetesh_core::asr::{run::transcribe_stretch, Source};
    let st = app.state::<AppState>();
    if st.active.lock().as_ref().is_some_and(|a| a.meeting_id == meeting_id) {
        return Err("the meeting is being recorded again".into());
    }
    let dir = {
        let meeting = st.db.lock().get_meeting(meeting_id).map_err(|e| e.to_string())?;
        if meeting.audio_dir.is_empty() {
            return Err("the meeting has no audio".into());
        }
        std::path::PathBuf::from(meeting.audio_dir)
    };
    let start_ms = source.time_of_frame(lo).filter(|ms| *ms >= 0).ok_or("the stretch starts before the meeting")?;
    let samples = audio.read(device, session, lo, hi).map_err(|e| e.to_string())?;
    // Refuses, changing nothing, when there is real sound where it would go.
    meetesh_core::audio::wav::patch_range(&dir, start_ms as u64, &samples).map_err(|e| e.to_string())?;
    // From here the sound is in the meeting, so a problem below must not make a second copy as another meeting.
    crate::commands::summary::mark_notes_stale(meeting_id);
    if let Err(e) = st.db.lock().phone_added_add(meeting_id, (samples.len() / meetesh_core::audio::TARGET_RATE as usize) as u32) {
        log::warn!("phone: could not note the added sound of meeting {meeting_id}: {e}");
    }
    let lines = crate::state::get_transcriber(app).map_err(|e| e.to_string()).and_then(|t| {
        transcribe_stretch(&samples, start_ms, Source::Mic, &*t, &std::sync::atomic::AtomicBool::new(false)).map_err(|e| e.to_string())
    });
    match lines {
        Ok(lines) => {
            let n = st.db.lock().add_late_lines(meeting_id, lines);
            log::info!("phone: {n:?} lines added to meeting {meeting_id} from late audio");
        }
        Err(e) => log::warn!("phone: late audio is in meeting {meeting_id} but could not be transcribed ({e}); Re-transcribe will do it"),
    }
    Ok(())
}

fn recover_as_meeting(app: &AppHandle, audio: &meetesh_core::sync::session_audio::SessionAudio, dir: &std::path::Path, device: i64, session: &str, from: u32, to: u32) {
    let st = app.state::<AppState>();
    {
        let wav = dir.join(format!("export-{device}-{from}-{to}.wav"));
        if to - from < MIN_LATE_FRAMES {
            // Too short to be a meeting: it waits for more.
            let _ = st.phone.keep_late_waiting(device, session, from, to);
            return;
        }
        let secs = match audio.export_wav(device, session, from, to, &wav) {
            Ok(s) => s,
            Err(e) => {
                log::warn!("phone: could not export late audio: {e}");
                let _ = st.phone.keep_late_waiting(device, session, from, to);
                return;
            }
        };
        let title = format!("Recovered from phone ({} min)", ((secs / 60.0).round() as u32).max(1));
        match crate::commands::import::import_file(app.clone(), wav, title, true) {
            Ok(m) => log::info!("phone: late audio from device {device} became meeting {}", m.id),
            Err(e) => log::warn!("phone: could not make a meeting from late audio: {e}"),
        }
    }
}

/// Seconds of sound the phone sent late that were put into this meeting after it ended, not yet seen by the person.
#[tauri::command]
pub fn phone_added_secs(state: State<AppState>, id: i64) -> Result<u32> {
    state.db.lock().phone_added_secs(id)
}

/// The person has seen it, or wrote the notes again.
#[tauri::command]
pub fn phone_added_clear(state: State<AppState>, id: i64) -> Result<()> {
    state.db.lock().phone_added_clear(id)
}
