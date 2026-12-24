//! The features list (Settings > Features): where each switch is stored, and the one question the rest
//! of the app asks, `active`. The list, its wording and its dependency rules are in
//! `meetesh_core::features`.
//!
//! Some switches already existed and keep their storage (live points, automatic hints, recording the
//! other participants, online notes); the rest are stored as `feature.<id>` in the settings table.

use meetesh_core::assist::trigger::AutoHintMode;
use meetesh_core::features::{self, Feature, FeatureState};
use meetesh_core::{Error, Result};
use tauri::{AppHandle, State};

use crate::commands::assist::AUTO_HINTS_KEY;
use crate::state::AppState;

fn setting(st: &AppState, key: &str) -> Option<String> {
    st.db.lock().unwrap().get_setting(key).ok().flatten()
}

/// The switch as stored, or the default when nothing is stored.
fn switch_on(st: &AppState, f: &Feature) -> bool {
    match f.id {
        // Existing settings keep their own storage and meaning.
        "live_points" => st.live_points.enabled(),
        "auto_hints" => st.auto_hints.mode() != AutoHintMode::Off,
        "system_audio" => crate::commands::permissions::system_audio_allowed(st),
        "online_notes" => crate::commands::online::load_settings(st).enabled,
        "listen_mode" => crate::listen::saved_enabled(st),
        id => match setting(st, &format!("feature.{id}")).as_deref() {
            Some("on") => true,
            Some("off") => false,
            _ => f.default_on,
        },
    }
}

/// Is the feature working: switched on, and everything it needs is too. Use this wherever a feature
/// would act.
pub fn active(st: &AppState, id: &str) -> bool {
    features::is_active(id, &|f| switch_on(st, f))
}

fn list(st: &AppState) -> Vec<FeatureState> {
    features::describe(&|f| switch_on(st, f))
}

#[tauri::command]
pub fn list_features(state: State<AppState>) -> Vec<FeatureState> {
    list(&state)
}

/// Turn a feature on or off. Turning on is refused where the feature needs setup somewhere else or is
/// blocked by something it needs; turning off always works.
#[tauri::command]
pub fn set_feature(app: AppHandle, state: State<AppState>, id: String, on: bool) -> Result<Vec<FeatureState>> {
    let f = features::get(&id).ok_or_else(|| Error::Other(format!("Unknown feature {id}")))?;
    if on {
        if let Some(setup) = f.setup {
            return Err(Error::Other(setup.to_string()));
        }
        let blocked = features::describe(&|g| switch_on(&state, g)).into_iter().find(|s| s.id == id).and_then(|s| {
            f.needs.iter().find(|n| !active(&state, n)).and_then(|n| features::get(n)).map(|n| (s.name, n.name))
        });
        if let Some((name, needs)) = blocked {
            return Err(Error::Other(format!("{name} needs \"{needs}\" turned on first")));
        }
    }
    match f.id {
        "live_points" => {
            state.db.lock().unwrap().set_setting(crate::live_points::SETTING_KEY, if on { "on" } else { "off" })?;
            state.live_points.set_enabled(&app, on);
        }
        "auto_hints" => {
            // On means "on questions" unless a mode was chosen; the mode itself is chosen where hints are used.
            let mode = if on {
                match AutoHintMode::parse(&setting(&state, AUTO_HINTS_KEY).unwrap_or_default()) {
                    AutoHintMode::Off => AutoHintMode::Questions,
                    m => m,
                }
            } else {
                AutoHintMode::Off
            };
            state.db.lock().unwrap().set_setting(AUTO_HINTS_KEY, mode.as_str())?;
            state.auto_hints.set_mode(mode);
        }
        "system_audio" => {
            state.db.lock().unwrap().set_setting("perm.system_audio", if on { "on" } else { "off" })?;
        }
        "listen_mode" => {
            // Only "off" gets here (turning on needs the confirmation in the listening bar).
            crate::listen::turn_off(&app)?;
        }
        "online_notes" => {
            // Only "off" gets here (turning on is refused above): keep the provider and key, stop using them.
            let mut s = crate::commands::online::load_settings(&state);
            s.enabled = false;
            state.db.lock().unwrap().set_setting("online.notes", &s.to_json())?;
        }
        "mcp" => {
            // Only "off" gets here (turning on is refused above); the local web API stops with it.
            state.db.lock().unwrap().set_setting("feature.mcp", if on { "on" } else { "off" })?;
            crate::commands::mcp::sync_api(&state)?;
        }
        id => state.db.lock().unwrap().set_setting(&format!("feature.{id}"), if on { "on" } else { "off" })?,
    }
    log::info!("feature {id} turned {}", if on { "on" } else { "off" });
    Ok(list(&state))
}
