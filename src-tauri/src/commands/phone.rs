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
        // Late frames are only taken once the app saves them (slice P17); never log their samples.
        Event::LateAudio { .. } => {}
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
