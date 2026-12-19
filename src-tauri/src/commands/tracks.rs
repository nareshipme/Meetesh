//! Tracks of work (see `meetesh_core::tracks`). Filing runs by itself after a meeting's notes are written; these
//! commands show the tracks and apply the person's corrections. Every correction keeps a copy of the tracks as they
//! were, so "Undo" can put them back. Filing and corrections only touch this computer's database.

use meetesh_core::db::{Track, TrackDetail, TrackSegment};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use meetesh_core::assist::summary::SummaryRun;
use meetesh_core::assist::track_title::{generate_track_title, TrackInput};
use meetesh_core::assist::Assistant;
use meetesh_core::tracks::gather::{self, Suggestion};
use meetesh_core::tracks::{file_meeting, Config, HeuristicModel};
use meetesh_core::Result;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::{get_notes_assistant, release_unused_assistants, AppState};

/// The tracks changed; the window should read them again.
pub const TRACKS_CHANGED: &str = "tracks-changed";

/// Work out which tracks a meeting touched. Called after its notes are written; runs in the background and
/// never blocks recording or transcription (it is a handful of quick queries, no model).
pub fn file_in_background(app: &AppHandle, meeting_id: i64) {
    let app = app.clone();
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        // Tracks are found on demand ("Find tracks"); only people who switched "Find tracks after every meeting" on get this.
        if !crate::commands::features::active(&st, "tracks") || !crate::commands::features::active(&st, "auto_tracks") {
            return;
        }
        let filed = {
            let db = st.db.lock().unwrap();
            file_meeting(&db, &HeuristicModel, meeting_id, &Config::default())
        };
        match filed {
            // Counts only: never log what was said.
            Ok(f) => {
                log::info!(
                    "tracks: meeting {meeting_id}: {} stretches, {} joined, {} new tracks, {} unfiled, {} actions",
                    f.stretches, f.joined, f.new_tracks, f.unfiled, f.actions
                );
                let _ = app.emit(TRACKS_CHANGED, ());
            }
            Err(e) => log::warn!("tracks: could not file meeting {meeting_id}: {e}"),
        }
    });
}

/// Progress of "Find tracks": how many meetings are done of how many.
pub const TRACKS_FIND_PROGRESS: &str = "tracks-find-progress";

static FINDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Clears the "already running" flag however the search ends (also if it panics).
struct FindingGuard;

impl Drop for FindingGuard {
    fn drop(&mut self) {
        FINDING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

#[derive(Clone, serde::Serialize)]
struct FindProgress {
    done: usize,
    total: usize,
    running: bool,
}

/// "Find tracks" on request: look for tracks in one meeting, or in every meeting not looked at yet (`redo`: in every
/// meeting with a transcript, which replaces what was found automatically and keeps what the person decided).
/// Runs in the background, oldest meeting first, and reports progress. Returns how many meetings it will look at
/// (0 when a search is already running or there is nothing to do).
#[tauri::command]
pub fn tracks_find(app: AppHandle, state: State<AppState>, meeting_id: Option<i64>, redo: bool) -> Result<usize> {
    if !crate::commands::features::active(&state, "tracks") {
        return Err(meetesh_core::Error::Other("Tracks of work is switched off in Settings > Features".into()));
    }
    let ids: Vec<i64> = {
        let db = state.db.lock().unwrap();
        match (meeting_id, redo) {
            (Some(id), _) => vec![id],
            (None, true) => db.meetings_with_transcript()?,
            (None, false) => db.meetings_not_yet_filed()?,
        }
    };
    if ids.is_empty() || FINDING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Ok(0);
    }
    let total = ids.len();
    let app2 = app.clone();
    std::thread::spawn(move || {
        let _guard = FindingGuard;
        let st = app2.state::<AppState>();
        for (i, id) in ids.iter().enumerate() {
            let before = st.db.lock().unwrap().tracks_snapshot().ok();
            let r = {
                let db = st.db.lock().unwrap();
                file_meeting(&db, &HeuristicModel, *id, &Config::default())
            };
            match r {
                Ok(f) => log::info!("tracks: meeting {id}: {} stretches, {} joined, {} new tracks, {} actions", f.stretches, f.joined, f.new_tracks, f.actions),
                Err(e) => log::warn!("tracks: could not look at meeting {id}: {e}"),
            }
            if i == 0 {
                // one Undo takes back the whole search
                *st.tracks_undo.lock().unwrap() = before;
            }
            let _ = app2.emit(TRACKS_FIND_PROGRESS, FindProgress { done: i + 1, total, running: i + 1 < total });
            let _ = app2.emit(TRACKS_CHANGED, ());
        }
    });
    Ok(total)
}

/// "Find related meetings" for a track: stretches of any meeting that read like it, best first. Nothing is attached
/// by this call. Runs off the main thread because it reads every transcript.
#[tauri::command(async)]
pub fn track_gather(state: State<AppState>, id: i64) -> Result<Vec<Suggestion>> {
    let db = state.db.lock().unwrap();
    gather::gather(&db, id, &Config::default(), 12)
}

/// Add a suggestion to the track (kept when the meeting is filed again; Undo takes it back).
#[tauri::command]
pub fn track_gather_accept(app: AppHandle, state: State<AppState>, id: i64, suggestion: Suggestion) -> Result<()> {
    correct(&app, &state, |db| gather::accept(db, id, &suggestion))
}

/// "Not this track": the stretch is not offered for this track again.
#[tauri::command]
pub fn track_gather_reject(app: AppHandle, state: State<AppState>, id: i64, suggestion: Suggestion) -> Result<()> {
    correct(&app, &state, |db| gather::reject(db, id, &suggestion))
}

/// Progress of "Write clearer titles".
pub const TRACKS_TITLES_PROGRESS: &str = "tracks-titles-progress";

static TITLING: AtomicBool = AtomicBool::new(false);

struct TitlingGuard;

impl Drop for TitlingGuard {
    fn drop(&mut self) {
        TITLING.store(false, Ordering::SeqCst);
    }
}

#[derive(Clone, serde::Serialize)]
struct TitleProgress {
    done: usize,
    total: usize,
    running: bool,
    /// Why it stopped early (no model, online notes misconfigured, ...), for the window to show.
    error: Option<String>,
}

/// Ask the notes model for a clearer title for some tracks (`ids`), or for every track whose name the app picked by counting
/// words. A name the person chose is never replaced. Runs in the background under the same rules as the notes (it waits for a
/// hint or a recording rather than slowing them), and one Undo takes all the new titles back. If online notes are switched on
/// the track text goes to that provider, like the notes do. Returns how many tracks it will look at.
#[tauri::command]
pub fn tracks_write_titles(app: AppHandle, state: State<AppState>, ids: Option<Vec<i64>>) -> Result<usize> {
    let ids: Vec<i64> = match ids {
        Some(v) => v,
        None => state.db.lock().unwrap().tracks()?.into_iter().filter(|t| t.name_source == "auto").map(|t| t.id).collect(),
    };
    if ids.is_empty() || TITLING.swap(true, Ordering::SeqCst) {
        return Ok(0);
    }
    let total = ids.len();
    std::thread::spawn(move || {
        let _guard = TitlingGuard;
        write_titles(&app, ids);
    });
    Ok(total)
}

fn write_titles(app: &AppHandle, ids: Vec<i64>) {
    let st = app.state::<AppState>();
    let total = ids.len();
    let report = |done: usize, running: bool, error: Option<String>| {
        let _ = app.emit(TRACKS_TITLES_PROGRESS, TitleProgress { done, total, running, error });
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let remote = match crate::commands::online::active(&st) {
        Ok(r) => r,
        Err(e) => return report(0, false, Some(e.to_string())),
    };
    let local;
    let (assistant, run): (&dyn Assistant, SummaryRun) = match &remote {
        Some((r, _)) => (r, SummaryRun::plain(cancel.clone())),
        None => match get_notes_assistant(app) {
            Ok(a) => {
                local = a;
                let run = SummaryRun { cancel: cancel.clone(), yield_to: Some(st.asr_pending.clone()), gate: Some(st.gate.clone()), cpu_bound: !local.uses_gpu(), on_pause: None };
                (local.as_ref(), run)
            }
            Err(e) => return report(0, false, Some(e.to_string())),
        },
    };
    let before = st.db.lock().unwrap().tracks_snapshot().ok();
    let mut changed = false;
    let mut done = 0;
    for id in ids {
        let input = st.db.lock().unwrap().track_title_input(id);
        if let Ok((name, description, summary, excerpts, actions)) = input {
            let t = TrackInput { current_name: &name, description: &description, summary: &summary, excerpts: &excerpts, actions: &actions };
            match generate_track_title(assistant, &t, &run) {
                Ok(Some(title)) => {
                    if st.db.lock().unwrap().set_model_track_name(id, &title).unwrap_or(false) {
                        changed = true;
                    }
                }
                Ok(None) => log::info!("tracks: the model gave no usable title for track {id}"),
                Err(e) => {
                    log::info!("tracks: no title for track {id}: {e}");
                    report(done, false, Some(e.to_string()));
                    break;
                }
            }
        }
        done += 1;
        report(done, done < total, None);
        let _ = app.emit(TRACKS_CHANGED, ());
    }
    if changed {
        *st.tracks_undo.lock().unwrap() = before; // one Undo takes back every new title
    }
    release_unused_assistants(app);
}

/// Start a track by hand.
#[tauri::command]
pub fn track_create(app: AppHandle, state: State<AppState>, name: String, description: String) -> Result<i64> {
    correct(&app, &state, |db| db.create_track_described(&name, &description))
}

#[tauri::command]
pub fn track_set_description(app: AppHandle, state: State<AppState>, id: i64, description: String) -> Result<()> {
    correct(&app, &state, |db| db.set_track_description(id, &description))
}

/// Apply a correction: keep a copy of the tracks first (for Undo), then tell the window.
fn correct<T>(app: &AppHandle, st: &AppState, f: impl FnOnce(&meetesh_core::Db) -> Result<T>) -> Result<T> {
    let out = {
        let db = st.db.lock().unwrap();
        let before = db.tracks_snapshot()?;
        let out = f(&db)?;
        *st.tracks_undo.lock().unwrap() = Some(before);
        out
    };
    let _ = app.emit(TRACKS_CHANGED, ());
    Ok(out)
}

#[tauri::command]
pub fn tracks_list(state: State<AppState>) -> Result<Vec<Track>> {
    state.db.lock().unwrap().tracks()
}

#[tauri::command]
pub fn track_detail(state: State<AppState>, id: i64) -> Result<TrackDetail> {
    state.db.lock().unwrap().track_detail(id)
}

/// The topic stretches of one meeting and where each was filed.
#[tauri::command]
pub fn meeting_tracks(state: State<AppState>, meeting_id: i64) -> Result<Vec<TrackSegment>> {
    state.db.lock().unwrap().track_segments_of_meeting(meeting_id)
}

/// Every action that came out of one meeting.
#[tauri::command]
pub fn meeting_actions(state: State<AppState>, meeting_id: i64) -> Result<Vec<meetesh_core::db::TrackAction>> {
    state.db.lock().unwrap().meeting_actions(meeting_id)
}

#[tauri::command]
pub fn track_rename(app: AppHandle, state: State<AppState>, id: i64, name: String) -> Result<()> {
    correct(&app, &state, |db| db.rename_track(id, &name))
}

/// Now / Next / Later (or none). Only the person sets it; the app never changes it by itself.
#[tauri::command]
pub fn track_set_priority(app: AppHandle, state: State<AppState>, id: i64, priority: String) -> Result<()> {
    correct(&app, &state, |db| db.set_track_priority(id, &priority))
}

/// Put a thread in a Now / Next / Later column just before another thread (or last). Only the person does this.
#[tauri::command]
pub fn track_place(app: AppHandle, state: State<AppState>, id: i64, priority: String, before: Option<i64>) -> Result<()> {
    correct(&app, &state, |db| db.place_track(id, &priority, before))
}

#[tauri::command]
pub fn track_merge(app: AppHandle, state: State<AppState>, from: i64, into: i64) -> Result<()> {
    correct(&app, &state, |db| db.merge_tracks(from, into))
}

#[tauri::command]
pub fn track_delete(app: AppHandle, state: State<AppState>, id: i64) -> Result<()> {
    correct(&app, &state, |db| db.delete_track(id))
}

#[tauri::command]
pub fn track_split(app: AppHandle, state: State<AppState>, id: i64, segment_ids: Vec<i64>, name: String) -> Result<i64> {
    correct(&app, &state, |db| db.split_track(id, &segment_ids, &name))
}

/// "Not this track": the stretch leaves the track and is not put back.
#[tauri::command]
pub fn track_reject_segment(app: AppHandle, state: State<AppState>, segment_id: i64) -> Result<()> {
    correct(&app, &state, |db| {
        db.reject_segment(segment_id)?;
        db.drop_empty_tracks()
    })
}

/// Several tracks at once: each is one undo step.
#[tauri::command]
pub fn tracks_delete_many(app: AppHandle, state: State<AppState>, ids: Vec<i64>) -> Result<()> {
    correct(&app, &state, |db| db.delete_tracks(&ids))
}

#[tauri::command]
pub fn tracks_merge_many(app: AppHandle, state: State<AppState>, from: Vec<i64>, into: i64) -> Result<()> {
    correct(&app, &state, |db| db.merge_tracks_into(&from, into))
}

#[tauri::command]
pub fn tracks_set_priority_many(app: AppHandle, state: State<AppState>, ids: Vec<i64>, priority: String) -> Result<()> {
    correct(&app, &state, |db| db.set_tracks_priority(&ids, &priority))
}

#[tauri::command]
pub fn actions_set_done_many(app: AppHandle, state: State<AppState>, ids: Vec<i64>, done: bool) -> Result<()> {
    correct(&app, &state, |db| db.set_actions_done(&ids, done))
}

#[tauri::command]
pub fn actions_delete_many(app: AppHandle, state: State<AppState>, ids: Vec<i64>) -> Result<()> {
    correct(&app, &state, |db| db.delete_actions(&ids))
}

/// Change what an action item says (kept when its meeting is filed again).
#[tauri::command]
pub fn track_edit_action(app: AppHandle, state: State<AppState>, id: i64, text: String, owner: Option<String>, due: Option<String>) -> Result<()> {
    // The window sends owner and due date only when the person could change them; without them just the words change.
    correct(&app, &state, |db| match (&owner, &due) {
        (Some(o), Some(d)) => db.edit_action_details(id, &text, o, d),
        _ => db.edit_action(id, &text),
    })
}

/// Remove an action item (it can be undone, and it is not made again).
#[tauri::command]
pub fn track_delete_action(app: AppHandle, state: State<AppState>, id: i64) -> Result<()> {
    correct(&app, &state, |db| db.delete_action(id))
}

#[tauri::command]
pub fn track_set_action_done(app: AppHandle, state: State<AppState>, id: i64, done: bool) -> Result<()> {
    correct(&app, &state, |db| db.set_action_done(id, done))
}

/// Put the tracks back as they were before the last correction. Returns whether there was anything to undo.
#[tauri::command]
pub fn tracks_undo(app: AppHandle, state: State<AppState>) -> Result<bool> {
    let Some(before) = state.tracks_undo.lock().unwrap().take() else { return Ok(false) };
    state.db.lock().unwrap().tracks_restore(&before)?;
    let _ = app.emit(TRACKS_CHANGED, ());
    Ok(true)
}

#[tauri::command]
pub fn tracks_can_undo(state: State<AppState>) -> bool {
    state.tracks_undo.lock().unwrap().is_some()
}

/// Threads that look relevant to the person (from the profile and what is open for them) and that they have not
/// prioritised: offered as "Suggested Now" with the reason. Nothing is changed.
#[tauri::command]
pub fn thread_suggestions(state: State<AppState>) -> Result<Vec<meetesh_core::tracks::relevance::ThreadSuggestion>> {
    meetesh_core::tracks::relevance::suggest_now(&state.db.lock().unwrap())
}

/// "Not this one": stop offering a thread as Suggested Now.
#[tauri::command]
pub fn hide_thread_suggestion(state: State<AppState>, id: i64) -> Result<()> {
    meetesh_core::tracks::relevance::hide_suggestion(&state.db.lock().unwrap(), id)
}

/// Things worth a look on Home: a thread marked Now or Next that went quiet with open actions, an action of yours due
/// soon or overdue. Only offered; nothing is changed.
#[tauri::command]
pub fn home_nudges(state: State<AppState>) -> Result<Vec<meetesh_core::tracks::nudges::Nudge>> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    meetesh_core::tracks::nudges::nudges(&state.db.lock().unwrap(), now)
}

/// Stop offering one nudge.
#[tauri::command]
pub fn dismiss_nudge(state: State<AppState>, key: String) -> Result<()> {
    meetesh_core::tracks::nudges::dismiss(&state.db.lock().unwrap(), &key)
}
