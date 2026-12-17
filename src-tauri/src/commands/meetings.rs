use meetesh_core::db::SearchResult;
use meetesh_core::{export, Error, Meeting, Result};
use tauri::State;

use crate::state::AppState;

#[tauri::command]
pub fn create_meeting(state: State<AppState>, title: Option<String>) -> Result<Meeting> {
    state.db.lock().unwrap().create_meeting(title.as_deref())
}

#[tauri::command]
pub fn list_meetings(state: State<AppState>) -> Result<Vec<Meeting>> {
    state.db.lock().unwrap().list_meetings()
}

#[tauri::command]
pub fn rename_meeting(state: State<AppState>, id: i64, title: String) -> Result<Meeting> {
    state.db.lock().unwrap().rename_meeting(id, &title)
}

#[tauri::command]
pub fn delete_meeting(state: State<AppState>, id: i64) -> Result<()> {
    if state.active.lock().unwrap().as_ref().map(|a| a.meeting_id) == Some(id) {
        return Err(Error::Other("Stop the recording before deleting this meeting".into()));
    }
    let db = state.db.lock().unwrap();
    db.delete_meeting(id)?;
    db.drop_empty_tracks() // a track that only this meeting made goes with it
}

/// What the person says a meeting is: star, category, labels. Single and several at once.
#[tauri::command]
pub fn meeting_set_starred(state: State<AppState>, id: i64, starred: bool) -> Result<Meeting> {
    state.db.lock().unwrap().set_starred(id, starred)
}

#[tauri::command]
pub fn meeting_set_category(state: State<AppState>, id: i64, category: String) -> Result<Meeting> {
    state.db.lock().unwrap().set_category(id, &category)
}

#[tauri::command]
pub fn meeting_add_label(state: State<AppState>, id: i64, label: String) -> Result<Meeting> {
    state.db.lock().unwrap().add_label(id, &label)
}

#[tauri::command]
pub fn meeting_remove_label(state: State<AppState>, id: i64, label: String) -> Result<Meeting> {
    state.db.lock().unwrap().remove_label(id, &label)
}

#[tauri::command]
pub fn meetings_set_starred(state: State<AppState>, ids: Vec<i64>, starred: bool) -> Result<()> {
    state.db.lock().unwrap().set_meetings_starred(&ids, starred)
}

#[tauri::command]
pub fn meetings_set_category(state: State<AppState>, ids: Vec<i64>, category: String) -> Result<()> {
    state.db.lock().unwrap().set_meetings_category(&ids, &category)
}

#[tauri::command]
pub fn meetings_add_label(state: State<AppState>, ids: Vec<i64>, label: String) -> Result<()> {
    state.db.lock().unwrap().add_label_to_meetings(&ids, &label)
}

/// The starter categories plus the ones in use, and the labels in use (for the pickers).
#[tauri::command]
pub fn meeting_categories(state: State<AppState>) -> Result<Vec<String>> {
    state.db.lock().unwrap().categories()
}

#[tauri::command]
pub fn meeting_labels(state: State<AppState>) -> Result<Vec<String>> {
    state.db.lock().unwrap().labels()
}

/// Delete several meetings at once (not the one being recorded).
#[tauri::command]
pub fn delete_meetings(state: State<AppState>, ids: Vec<i64>) -> Result<()> {
    if let Some(active) = state.active.lock().unwrap().as_ref().map(|a| a.meeting_id) {
        if ids.contains(&active) {
            return Err(Error::Other("Stop the recording before deleting this meeting".into()));
        }
    }
    let db = state.db.lock().unwrap();
    db.delete_meetings(&ids)?;
    db.drop_empty_tracks()
}

#[tauri::command]
pub fn set_agenda(state: State<AppState>, id: i64, agenda: String) -> Result<Meeting> {
    state.db.lock().unwrap().set_agenda(id, &agenda)
}

/// Search titles, notes and transcripts of all meetings.
#[tauri::command]
pub fn search_meetings(state: State<AppState>, query: String) -> Result<Vec<SearchResult>> {
    state.db.lock().unwrap().search(&query)
}

fn markdown_of(state: &AppState, id: i64) -> Result<(meetesh_core::Meeting, String)> {
    let db = state.db.lock().unwrap();
    let meeting = db.get_meeting(id)?;
    let segments = db.get_transcript(id)?;
    let when = db.local_time(meeting.created_at)?;
    let assist = db.assist_log(id)?;
    let md = export::markdown_with_assist(&meeting, &segments, &assist, &when);
    Ok((meeting, md))
}

/// The meeting (notes and transcript) as Markdown text, for the clipboard.
#[tauri::command]
pub fn meeting_markdown(state: State<AppState>, id: i64) -> Result<String> {
    Ok(markdown_of(&state, id)?.1)
}

/// Write the meeting as a Markdown file in the app's exports folder and return its path.
#[tauri::command]
pub fn export_markdown(state: State<AppState>, id: i64) -> Result<String> {
    let (meeting, md) = markdown_of(&state, id)?;
    std::fs::create_dir_all(&state.exports_root)?;
    let path = state.exports_root.join(export::file_name(&meeting));
    std::fs::write(&path, md)?;
    Ok(path.to_string_lossy().into_owned())
}

/// The category suggestion waiting on a meeting (made by the optional "Suggest a category" feature), if any.
#[tauri::command]
pub fn pending_category_suggestion(state: State<AppState>, id: i64) -> Result<Option<meetesh_core::db::CategorySuggestion>> {
    state.db.lock().unwrap().pending_category_suggestion(id)
}

/// Accept or dismiss that suggestion. Accepting sets the category; neither is suggested again.
#[tauri::command]
pub fn answer_category_suggestion(state: State<AppState>, id: i64, accept: bool) -> Result<meetesh_core::Meeting> {
    state.db.lock().unwrap().answer_category_suggestion(id, accept)
}

/// Categories the app would suggest for meetings that have none (nothing is saved).
#[tauri::command]
pub fn suggest_categories(state: State<AppState>) -> Result<Vec<meetesh_core::db::CategorySuggestion>> {
    state.db.lock().unwrap().suggest_categories()
}

/// The tracks and named speakers of each meeting, for grouping the list.
#[tauri::command]
pub fn meeting_facets(state: State<AppState>) -> Result<Vec<meetesh_core::db::MeetingFacets>> {
    state.db.lock().unwrap().meeting_facets()
}

/// How the person is called, their role and what they work on (written by them, kept here).
#[tauri::command]
pub fn profile_get(state: State<AppState>) -> Result<meetesh_core::db::Profile> {
    state.db.lock().unwrap().profile()
}

/// Save the profile; returns it as stored (cleaned).
#[tauri::command]
pub fn profile_set(state: State<AppState>, profile: meetesh_core::db::Profile) -> Result<meetesh_core::db::Profile> {
    state.db.lock().unwrap().set_profile(&profile)
}
