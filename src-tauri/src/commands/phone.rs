//! Settings > Phone: switch phone connections on and off, show a pairing code, list and remove phones.

use meetesh_core::{Error, Result};
use meetesh_sync::{OfferInfo, Status};
use tauri::State;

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
