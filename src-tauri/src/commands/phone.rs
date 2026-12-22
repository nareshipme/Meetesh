//! Settings > Phone: switch phone connections on and off, show a pairing code, list and remove phones.

use meetesh_core::{Error, Result};
use meetesh_sync::{OfferInfo, Status};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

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
    state.db.lock().unwrap().set_setting(FEATURE_KEY, if on { "on" } else { "off" })?;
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
                PENDING.lock().unwrap().get_or_insert_with(HashMap::new).remove(&(device_id, id));
                let live = st.active.lock().unwrap().as_ref().map(|a| a.meeting_id);
                let parsed = if crate::commands::features::active(&st, "chat") { Some(chat_actions::propose(&st.db.lock().unwrap(), &text, live)) } else { None };
                match parsed {
                    Some(Ok(Parsed::Proposal { proposal })) => {
                        let shown = format!("{}\n{}", proposal.summary, proposal.detail).trim().to_string();
                        let mut p = PENDING.lock().unwrap();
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
            let pending = PENDING.lock().unwrap().get_or_insert_with(HashMap::new).remove(&(device_id, id));
            let text = match pending {
                None => "Nothing was waiting for an answer.".to_string(),
                Some(_) if !yes => "Okay, left it as it was.".to_string(),
                Some((action, summary)) => match chat_actions::apply(&st.db.lock().unwrap(), &action) {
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
    let on = app.state::<AppState>().db.lock().unwrap().get_setting(FEATURE_KEY).ok().flatten().as_deref() == Some("on");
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

/// Make one meeting from each saved late stretch that is long enough ("Recovered from phone"), transcribed like an
/// imported recording. The stretch is not placed into the meeting it may have belonged to: that needs the laptop to
/// remember which frames each meeting covered (not built), so nothing is merged or lost, only kept apart.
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
    for (device, session, from, to) in stretches {
        let wav = dir.join(format!("export-{device}-{from}-{to}.wav"));
        let secs = match audio.export_wav(device, &session, from, to, &wav) {
            Ok(s) => s,
            Err(e) => {
                log::warn!("phone: could not export late audio: {e}");
                continue;
            }
        };
        let title = format!("Recovered from phone ({} min)", ((secs / 60.0).round() as u32).max(1));
        match crate::commands::import::import_file(app.clone(), wav, title, true) {
            Ok(m) => log::info!("phone: late audio from device {device} became meeting {}", m.id),
            Err(e) => log::warn!("phone: could not make a meeting from late audio: {e}"),
        }
    }
}
