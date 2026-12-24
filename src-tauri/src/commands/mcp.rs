//! Settings > Other apps: the switch for letting other apps read meetings, and the three ways in: MCP, the `meetesh`
//! command, and the local web API (which has its own switch, because it opens a port).

use meetesh_core::{api, cli, Result};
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
    /// Ready to paste into an AI agent that can run commands.
    pub command_text: String,
    /// The local web API is switched on.
    pub api_enabled: bool,
    /// It is listening now (it may be on but not running, if another program took its port).
    pub api_running: bool,
    /// Ready to paste into an AI agent that can make web requests; holds the access key. Empty while the API is off.
    pub api_text: String,
}

/// Where this program is. An AppImage runs from a temporary folder that changes every time, so use the file itself.
fn program() -> String {
    #[cfg(target_os = "linux")]
    if let Some(p) = std::env::var_os("APPIMAGE") {
        return p.to_string_lossy().into_owned();
    }
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| "meetesh".into())
}

fn info(st: &AppState) -> Result<McpInfo> {
    let command = program();
    let args = vec!["--mcp".to_string()];
    let config = serde_json::to_string_pretty(&serde_json::json!({"mcpServers": {"meetesh": {"command": command, "args": args}}})).unwrap_or_default();
    let command_text = cli::agent_instructions(&command, cfg!(windows));
    let api_running = st.api.lock().unwrap().is_some();
    let db = st.db.lock().unwrap();
    let on = |key: &str| Ok::<_, meetesh_core::Error>(db.get_setting(key)?.as_deref() == Some("on"));
    let (enabled, api_enabled) = (on("feature.mcp")?, on(api::SETTING)?);
    let api_text = if enabled && api_enabled { api::agent_instructions(api::PORT, &api::key(&db)?) } else { String::new() };
    Ok(McpInfo { enabled, command, args, config, command_text, api_enabled, api_running, api_text })
}

/// Start or stop the local web API to match the switches: it runs only while both it and reading are on.
pub fn sync_api(st: &AppState) -> Result<()> {
    let mut server = st.api.lock().unwrap();
    let key = {
        let db = st.db.lock().unwrap();
        let on = db.get_setting("feature.mcp")?.as_deref() == Some("on") && db.get_setting(api::SETTING)?.as_deref() == Some("on");
        if on { Some(api::key(&db)?) } else { None }
    };
    match (key, server.as_ref()) {
        (None, _) => *server = None,
        (Some(k), Some(s)) => s.set_key(k),
        (Some(k), None) => {
            *server = Some(api::Server::start(&st.data_dir.join("meetesh.db"), api::PORT, k)?);
            log::info!("local web API listening on 127.0.0.1:{}", api::PORT);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn mcp_info(state: State<AppState>) -> Result<McpInfo> {
    info(&state)
}

/// Turning on is the consent: the screen says what the other app can read before this is called.
#[tauri::command]
pub fn set_mcp_enabled(state: State<AppState>, on: bool) -> Result<McpInfo> {
    state.db.lock().unwrap().set_setting("feature.mcp", if on { "on" } else { "off" })?;
    log::info!("feature mcp turned {}", if on { "on" } else { "off" });
    if let Err(e) = sync_api(&state) {
        log::warn!("local web API: {e}"); // the switch itself worked; the screen shows that the API is not running
    }
    info(&state)
}

#[tauri::command]
pub fn set_api_enabled(state: State<AppState>, on: bool) -> Result<McpInfo> {
    let set = |on: bool| state.db.lock().unwrap().set_setting(api::SETTING, if on { "on" } else { "off" });
    set(on)?;
    if let Err(e) = sync_api(&state) {
        set(false)?;
        return Err(e);
    }
    log::info!("local web API turned {}", if on { "on" } else { "off" });
    info(&state)
}

/// Make a new access key; programs that have the old one stop working at once.
#[tauri::command]
pub fn new_api_key(state: State<AppState>) -> Result<McpInfo> {
    api::new_key(&state.db.lock().unwrap())?;
    sync_api(&state)?;
    info(&state)
}
