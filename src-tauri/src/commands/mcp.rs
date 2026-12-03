//! Settings > Other apps: the switch for letting an AI app read meetings (MCP), and the line to give that app.

use meetesh_core::Result;
use serde::Serialize;
use tauri::State;

use crate::state::AppState;

#[derive(Serialize)]
pub struct McpInfo {
    pub enabled: bool,
    /// The program another app runs.
    pub command: String,
    pub args: Vec<String>,
    /// Ready to paste into the other app's MCP settings (Claude Desktop, Cursor, ...).
    pub config: String,
}

fn info(st: &AppState) -> McpInfo {
    let command = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| "meetesh".into());
    let args = vec!["--mcp".to_string()];
    let config = serde_json::to_string_pretty(&serde_json::json!({"mcpServers": {"meetesh": {"command": command, "args": args}}})).unwrap_or_default();
    McpInfo { enabled: st.db.lock().unwrap().get_setting("feature.mcp").ok().flatten().as_deref() == Some("on"), command, args, config }
}

#[tauri::command]
pub fn mcp_info(state: State<AppState>) -> McpInfo {
    info(&state)
}

/// Turning on is the consent: the screen says what the other app can read before this is called.
#[tauri::command]
pub fn set_mcp_enabled(state: State<AppState>, on: bool) -> Result<McpInfo> {
    state.db.lock().unwrap().set_setting("feature.mcp", if on { "on" } else { "off" })?;
    log::info!("feature mcp turned {}", if on { "on" } else { "off" });
    Ok(info(&state))
}
