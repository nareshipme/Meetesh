//! Settings > Phone: switch phone connections on and off, show a pairing code, list and remove phones.

use meetesh_core::{Error, Result};
use meetesh_sync::{OfferInfo, Status};
use std::sync::OnceLock;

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
            // Chat answers sent to the phone carry no proposal yet, so there is nothing to confirm.
            log::info!("phone: confirm {id}={yes} from device {device_id} ignored");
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
