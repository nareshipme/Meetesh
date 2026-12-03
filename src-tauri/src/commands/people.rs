//! People: voices remembered across meetings, so "Speaker 2" can be suggested as a name you already gave.
//! Off until the person turns it on here (it keeps a voice fingerprint, which is biometric data). Nothing is
//! named without a click: matches are only suggestions.

use meetesh_core::db::{PersonInfo, Suggestion};
use meetesh_core::people::{SUGGEST_MARGIN, SUGGEST_THRESHOLD};
use meetesh_core::Result;
use serde::Serialize;
use tauri::State;

use crate::state::AppState;

pub const FEATURE: &str = "people";

#[derive(Serialize)]
pub struct PeopleState {
    pub enabled: bool,
    /// The speaker labels it builds on are on too.
    pub labels_on: bool,
    pub model_installed: bool,
    pub people: Vec<PersonInfo>,
}

fn state_of(st: &AppState) -> Result<PeopleState> {
    let model_installed = st.voiceprint_model().map(|e| st.models.is_installed(e)).unwrap_or(false);
    Ok(PeopleState {
        enabled: crate::commands::features::active(st, FEATURE),
        labels_on: crate::commands::features::active(st, "speaker_labels"),
        model_installed,
        people: st.db.lock().unwrap().people()?,
    })
}

/// Fingerprints are made only when the feature is on and the model is installed.
pub fn ready(st: &AppState) -> bool {
    crate::commands::features::active(st, FEATURE) && st.voiceprint_model().map(|e| st.models.is_installed(e)).unwrap_or(false)
}

#[tauri::command]
pub fn people_state(state: State<AppState>) -> Result<PeopleState> {
    state_of(&state)
}

/// Turning on is the consent: the screen says what is kept before this is called.
#[tauri::command]
pub fn set_people_enabled(state: State<AppState>, on: bool) -> Result<PeopleState> {
    state.db.lock().unwrap().set_setting("feature.people", if on { "on" } else { "off" })?;
    log::info!("feature people turned {}", if on { "on" } else { "off" });
    state_of(&state)
}

#[tauri::command]
pub fn rename_person(state: State<AppState>, id: i64, name: String) -> Result<PeopleState> {
    state.db.lock().unwrap().rename_person(id, &name)?;
    state_of(&state)
}

#[tauri::command]
pub fn delete_person(state: State<AppState>, id: i64) -> Result<PeopleState> {
    state.db.lock().unwrap().delete_person(id)?;
    state_of(&state)
}

#[tauri::command]
pub fn forget_voices(state: State<AppState>) -> Result<PeopleState> {
    state.db.lock().unwrap().forget_all_voices()?;
    state_of(&state)
}

/// Who the unnamed speakers of this meeting sound like. Empty unless the feature is on.
#[tauri::command]
pub fn speaker_suggestions(state: State<AppState>, id: i64) -> Result<Vec<Suggestion>> {
    if !crate::commands::features::active(&state, FEATURE) {
        return Ok(vec![]);
    }
    state.db.lock().unwrap().speaker_suggestions(id, SUGGEST_THRESHOLD, SUGGEST_MARGIN)
}

/// Yes: name the speaker after this person and add this meeting's voice to theirs.
#[tauri::command]
pub fn confirm_voice(state: State<AppState>, id: i64, speaker: u8, person_id: i64) -> Result<()> {
    let db = state.db.lock().unwrap();
    let p = db.confirm_voice(id, speaker, person_id)?;
    db.set_speaker_name(id, speaker, &p.name)
}

#[tauri::command]
pub fn dismiss_voice(state: State<AppState>, id: i64, speaker: u8, person_id: i64) -> Result<()> {
    state.db.lock().unwrap().dismiss_voice_suggestion(id, speaker, person_id)
}

/// Remember the voice of a speaker already named in this meeting, under that name.
#[tauri::command]
pub fn remember_voice(state: State<AppState>, id: i64, speaker: u8, name: String) -> Result<PeopleState> {
    state.db.lock().unwrap().remember_voice(id, speaker, &name)?;
    state_of(&state)
}

/// Speakers of this meeting that have a stored fingerprint (so "Remember this voice" can be offered).
#[tauri::command]
pub fn meeting_voice_speakers(state: State<AppState>, id: i64) -> Result<Vec<u8>> {
    state.db.lock().unwrap().meeting_voice_speakers(id)
}
