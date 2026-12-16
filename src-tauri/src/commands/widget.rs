//! The floating live transcript: a small second window that stays on top of other apps. It shows what the main window
//! already receives (the `live-segments` events), so it needs no new permission and does no extra work.

use meetesh_core::{Error, Result};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "widget";

/// Open the floating window (or bring it back if it is already open). Async: windows are made off the main thread.
#[tauri::command]
pub async fn widget_open(app: AppHandle, state: tauri::State<'_, crate::state::AppState>) -> Result<()> {
    if !crate::commands::features::active(&state, "live_widget") {
        return Err(Error::Other("The floating transcript is turned off in Settings > Features.".into()));
    }
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Meetesh live")
        .inner_size(380.0, 260.0)
        .min_inner_size(240.0, 120.0)
        .resizable(true)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .build()
        .map_err(|e| Error::Other(format!("Could not open the window: {e}")))?;
    Ok(())
}

/// Close the floating window.
#[tauri::command]
pub async fn widget_close(app: AppHandle) -> Result<()> {
    if let Some(w) = app.get_webview_window(LABEL) {
        w.close().map_err(|e| Error::Other(e.to_string()))?;
    }
    Ok(())
}

/// Keep the floating window on top of other apps, or let it sit behind them like any window.
#[tauri::command]
pub async fn widget_set_on_top(app: AppHandle, on_top: bool) -> Result<()> {
    if let Some(w) = app.get_webview_window(LABEL) {
        w.set_always_on_top(on_top).map_err(|e| Error::Other(e.to_string()))?;
    }
    Ok(())
}
