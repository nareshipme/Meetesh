//! How long audio is kept: see `meetesh_core::retention`.

use meetesh_core::retention::{self, Policy};
use meetesh_core::{Error, Result};
use tauri::{AppHandle, Manager, State};

use crate::state::AppState;

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// "none" (delete once the transcript is ready, the default), "7d" or "30d", or "forever".
#[tauri::command]
pub fn get_audio_retention(state: State<AppState>) -> String {
    retention::policy(&state.db.lock().unwrap()).as_str()
}

#[tauri::command]
pub fn set_audio_retention(app: AppHandle, policy: String) -> Result<String> {
    let p = Policy::parse(&policy);
    if p.as_str() != policy {
        return Err(Error::Other(format!("Unknown choice \"{policy}\"")));
    }
    let st = app.state::<AppState>();
    retention::set_policy(&st.db.lock().unwrap(), p)?;
    log::info!("audio retention set to {}", p.as_str());
    sweep(&app);
    Ok(p.as_str())
}

/// Keep the audio of this one meeting whatever the policy says (so it can be transcribed again). Has to be
/// set before the audio is deleted, which under the default policy is when the transcript is complete.
#[tauri::command]
pub fn set_audio_pinned(state: State<AppState>, id: i64, pinned: bool) -> Result<()> {
    retention::set_pinned(&state.db.lock().unwrap(), id, pinned)
}

#[tauri::command]
pub fn audio_pinned(state: State<AppState>, id: i64) -> bool {
    retention::is_pinned(&state.db.lock().unwrap(), id)
}

/// A meeting's transcript is complete: under the default policy its audio is deleted now.
pub fn transcript_complete(app: &AppHandle, meeting_id: i64) {
    let st = app.state::<AppState>();
    let r = retention::on_transcript_complete(&st.db.lock().unwrap(), meeting_id);
    match r {
        Ok(true) => log::info!("deleted the audio of meeting {meeting_id} (kept: transcript and notes)"),
        Ok(false) => {}
        Err(e) => log::warn!("could not delete the audio of meeting {meeting_id}: {e}"),
    }
    sweep(app);
}

/// Delete audio that has outlived a "keep for N days" choice (at startup, when it changes, after each meeting).
pub fn sweep(app: &AppHandle) {
    let st = app.state::<AppState>();
    let mut busy: Vec<i64> = st.job.lock().unwrap().as_ref().map(|j| j.meeting_id).into_iter().collect();
    busy.extend(*st.labelling.lock().unwrap());
    let r = retention::sweep(&st.db.lock().unwrap(), unix_now(), &busy);
    match r {
        Ok(ids) if !ids.is_empty() => log::info!("deleted the audio of {} meeting(s) kept past their time", ids.len()),
        Ok(_) => {}
        Err(e) => log::warn!("audio clean-up failed: {e}"),
    }
}
