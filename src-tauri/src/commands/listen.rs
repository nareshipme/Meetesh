//! The window's controls for listening: see `crate::listen`.

use meetesh_core::Result;
use tauri::{AppHandle, State};

use crate::events::ListenState;
use crate::state::AppState;

#[tauri::command]
pub fn get_listen_state(state: State<AppState>) -> ListenState {
    state.listener.view()
}

/// Turn listening on or off. Turning it on needs `consent`: the person has been told what it does.
#[tauri::command]
pub fn set_listening(app: AppHandle, enabled: bool, consent: bool, device: Option<String>) -> Result<()> {
    if enabled {
        crate::listen::require_consent(consent)?;
        crate::listen::turn_on(&app, device)
    } else {
        crate::listen::turn_off(&app)
    }
}

/// Pause listening for some minutes (none: until resumed). The microphone is released while paused.
#[tauri::command]
pub fn pause_listening(state: State<AppState>, minutes: Option<u64>) {
    state.listener.pause(minutes);
}

#[tauri::command]
pub fn resume_listening(state: State<AppState>) {
    state.listener.resume();
}
