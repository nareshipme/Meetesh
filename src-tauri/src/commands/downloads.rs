//! When models cannot be downloaded the normal way (a network that blocks Hugging Face, a proxy, an
//! inspected connection): where to download from, a proxy, a connection test, and the way out that always
//! works, downloading the files by hand and putting them in the models folder.

use std::sync::atomic::AtomicBool;

use meetesh_core::{Error, Result};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::state::AppState;

const PROXY_KEY: &str = "net.proxy";
const MIRROR_KEY: &str = "net.mirror";

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct NetworkSettings {
    /// A proxy for downloads ("" = the system's HTTPS_PROXY, if any).
    pub proxy: String,
    /// Where models come from instead of Hugging Face ("" = Hugging Face).
    pub mirror: String,
}

fn read(st: &AppState) -> NetworkSettings {
    let get = |k: &str| st.db.lock().unwrap().get_setting(k).ok().flatten().unwrap_or_default();
    NetworkSettings { proxy: get(PROXY_KEY), mirror: get(MIRROR_KEY) }
}

/// Apply the saved settings to the model store (called at start-up).
pub fn apply_saved(st: &AppState) {
    let s = read(st);
    if let Err(e) = st.models.set_network(&s.proxy, &s.mirror) {
        log::warn!("saved download settings were not usable: {e}");
    }
}

#[tauri::command]
pub fn network_settings(state: State<AppState>) -> NetworkSettings {
    read(&state)
}

/// Save and apply the proxy and the download address. Refuses an unusable address before saving it.
#[tauri::command]
pub fn set_network_settings(state: State<AppState>, settings: NetworkSettings) -> Result<NetworkSettings> {
    state.models.set_network(&settings.proxy, &settings.mirror)?;
    let db = state.db.lock().unwrap();
    db.set_setting(PROXY_KEY, settings.proxy.trim())?;
    db.set_setting(MIRROR_KEY, settings.mirror.trim().trim_end_matches('/'))?;
    log::info!("download settings saved: proxy={} mirror={}", !settings.proxy.trim().is_empty(), !settings.mirror.trim().is_empty());
    Ok(read_back(&db))
}

fn read_back(db: &meetesh_core::Db) -> NetworkSettings {
    let get = |k: &str| db.get_setting(k).ok().flatten().unwrap_or_default();
    NetworkSettings { proxy: get(PROXY_KEY), mirror: get(MIRROR_KEY) }
}

/// Can models be downloaded with the current settings? Says why not, in plain words. `settings` are the
/// values on screen (not necessarily saved yet), so the test can be tried before saving.
#[tauri::command]
pub async fn test_download_address(state: State<'_, AppState>, settings: NetworkSettings) -> Result<String> {
    crate::commands::permissions::require_network(&state, "test the download address")?;
    // Try the values on screen without disturbing the saved ones: a separate store for the test.
    let probe = meetesh_core::models::store::ModelStore::new(state.models.dir());
    probe.set_network(&settings.proxy, &settings.mirror)?;
    let entry = state.asr_model()?.clone();
    tauri::async_runtime::spawn_blocking(move || probe.check_connection(&entry))
        .await
        .map_err(|e| Error::Other(format!("The test stopped: {e}")))?
}

/// The models folder, so the person knows where downloaded files go.
#[tauri::command]
pub fn models_folder(state: State<AppState>) -> String {
    state.models.dir().to_string_lossy().into_owned()
}

/// Open the models folder in the file manager (created first if it does not exist yet).
#[tauri::command]
pub fn open_models_folder(state: State<AppState>) -> Result<()> {
    std::fs::create_dir_all(state.models.dir())?;
    crate::os_permissions::open_url(&state.models.dir().to_string_lossy()).map_err(Error::Other)
}

/// Check the files of a model that were put in the models folder by hand against their checksums.
/// Returns what is wrong (empty: all is well and the model is ready to use).
#[tauri::command]
pub async fn verify_model_files(state: State<'_, AppState>, id: String) -> Result<Vec<String>> {
    let entry = state.manifest.get(&id).cloned().ok_or_else(|| Error::Other(format!("Unknown model {id}")))?;
    let dir = state.models.dir().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        let store = meetesh_core::models::store::ModelStore::new(dir);
        store.verify_files(&entry, &AtomicBool::new(false))
    })
    .await
    .map_err(|e| Error::Other(format!("The check stopped: {e}")))?
}
