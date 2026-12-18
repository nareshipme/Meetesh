//! Speaker labels: who spoke which line of a finished meeting. The model and the rules are in
//! `meetesh_core::diarize`; this runs them in the background and keeps the order of things right:
//!
//! 1. the transcript is complete,
//! 2. speakers are told apart (needs the audio),
//! 3. the notes are written (so they can say who said what),
//! 4. the audio is deleted, unless the person keeps it (`retention`).
//!
//! Telling speakers apart is never allowed to get in the way: if it cannot run, or fails, the meeting simply
//! keeps "You" and "Others", and the notes and the audio rule carry on.

use std::sync::atomic::AtomicBool;

use meetesh_core::audio::system_dir;
use meetesh_core::diarize::{diarize_with_model, label_tracks, tracks_to_label};
use meetesh_core::{Error, Result, Source};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::features;
use crate::events::{SpeakersEvent, SPEAKERS_PROGRESS};
use crate::state::AppState;

/// Why speaker labels cannot be worked out right now, in plain words (nothing when they can).
fn blocker(st: &AppState) -> Option<String> {
    if !features::active(st, "speaker_labels") {
        return Some("Telling the speakers apart is turned off in Settings > Features".into());
    }
    match st.diarize_model() {
        Err(_) => Some("Telling the speakers apart is not available on this computer (it needs ONNX Runtime, which Intel Macs do not have)".into()),
        Ok(m) if !st.models.is_installed(m) => Some("Download the speaker model first (Settings > Models)".into()),
        Ok(_) => None,
    }
}

/// A meeting's transcript is complete. Runs in the background: speakers, then notes, then the audio rule.
pub fn after_transcript(app: &AppHandle, meeting_id: i64) {
    let app = app.clone();
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        if blocker(&st).is_none() {
            // A failure is shown (and logged) by `label`; what follows does not depend on it.
            let _ = label(&app, meeting_id);
        }
        crate::commands::summary::maybe_auto_summarize(&app, meeting_id);
        crate::commands::retention::transcript_complete(&app, meeting_id);
    });
}

/// Tell the speakers of a meeting apart now (needs its audio).
#[tauri::command]
pub fn label_speakers(app: AppHandle, id: i64) -> Result<()> {
    let st = app.state::<AppState>();
    if let Some(why) = blocker(&st) {
        return Err(Error::Other(why));
    }
    let m = st.db.lock().unwrap().get_meeting(id)?;
    if m.audio_dir.is_empty() {
        return Err(Error::Other("This meeting's audio is not kept, so its speakers cannot be told apart now (see Settings > Audio)".into()));
    }
    if st.labelling.lock().unwrap().is_some() {
        return Err(Error::Other("Speakers are already being worked out for a meeting".into()));
    }
    std::thread::spawn(move || {
        let _ = label(&app, id);
        // the audio rule applies once this is done, as after a transcription
        crate::commands::retention::transcript_complete(&app, id);
    });
    Ok(())
}

/// Give a speaker of this meeting a name ("Speaker 2" becomes "Priya"); an empty name goes back to "Speaker 2".
/// The name belongs to this meeting only.
#[tauri::command]
pub fn rename_speaker(state: tauri::State<AppState>, id: i64, speaker: u8, name: String) -> Result<()> {
    state.db.lock().unwrap().set_speaker_name(id, speaker, &name)
}

/// Speakers that were named after the notes were written and that the notes still call "Speaker N".
#[tauri::command]
pub fn notes_old_names(state: tauri::State<AppState>, id: i64) -> Result<Vec<String>> {
    state.db.lock().unwrap().notes_with_old_speaker_names(id)
}

/// Work out and store the speakers of one meeting. Emits `speakers-progress`.
fn label(app: &AppHandle, meeting_id: i64) -> Result<()> {
    let st = app.state::<AppState>();
    {
        let mut busy = st.labelling.lock().unwrap();
        if busy.is_some() {
            return Err(Error::Other("Speakers are already being worked out for a meeting".into()));
        }
        *busy = Some(meeting_id);
    }
    let emit = |progress: f32, done: bool, found: u8, error: Option<String>| {
        let _ = app.emit(SPEAKERS_PROGRESS, SpeakersEvent { meeting_id, progress, done, found, error });
    };
    let outcome = work(app, meeting_id, &|p| emit(p, false, 0, None));
    *st.labelling.lock().unwrap() = None;
    match &outcome {
        Ok(found) => {
            log::info!("speakers of meeting {meeting_id}: {found} found"); // never log text
            emit(1.0, true, *found, None);
        }
        Err(e) => {
            log::warn!("telling the speakers of meeting {meeting_id} apart failed: {e}");
            emit(0.0, true, 0, Some(e.to_string()));
        }
    }
    outcome.map(|_| ())
}

fn work(app: &AppHandle, meeting_id: i64, progress: &dyn Fn(f32)) -> Result<u8> {
    let st = app.state::<AppState>();
    let m = st.db.lock().unwrap().get_meeting(meeting_id)?;
    if m.audio_dir.is_empty() {
        return Ok(0); // the audio is gone: nothing to work from
    }
    let segments = st.db.lock().unwrap().get_transcript(meeting_id)?;
    // The other participants (if recorded) and the microphone are both worked on: two people can share one
    // microphone. Voices are numbered across both so "Speaker 1" is never two people.
    let tracks: Vec<Source> = tracks_to_label(m.has_system_audio).into_iter().filter(|t| segments.iter().any(|s| s.source == *t)).collect();
    if tracks.is_empty() {
        return Ok(0);
    }
    let base = std::path::Path::new(&m.audio_dir);
    let entry = st.diarize_model()?.clone();
    let model = st.models.path(&entry);
    let cancel = AtomicBool::new(false);
    let n = tracks.len() as f32;
    let mut work_tracks: Vec<(Source, std::path::PathBuf, Vec<meetesh_core::diarize::Turn>)> = vec![];
    for (i, track) in tracks.iter().enumerate() {
        let dir = if *track == Source::System { system_dir(base) } else { base.to_path_buf() };
        let turns = diarize_with_model(&model, &dir, &cancel, |p| progress((i as f32 + p) / n))?;
        work_tracks.push((*track, dir, turns));
    }
    let labelled = label_tracks(&segments, &work_tracks.iter().map(|(t, _, turns)| (*t, turns.clone())).collect::<Vec<_>>());
    let labels = labelled.labels;
    st.db.lock().unwrap().set_speakers(meeting_id, &labels)?;
    // Remember what each voice sounds like (People). Never allowed to fail the labelling.
    if crate::commands::people::ready(&st) {
        let mut all = vec![];
        let mut failed = None;
        for ((_, dir, _), turns) in work_tracks.iter().zip(&labelled.turns) {
            if turns.is_empty() {
                continue;
            }
            let fp = st.voiceprint_model().map(|e| st.models.path(e)).and_then(|m| meetesh_core::people::fingerprint_with_model(&m, dir, turns));
            match fp {
                Ok(mut prints) => all.append(&mut prints),
                Err(e) => failed = Some(e),
            }
        }
        if let Some(e) = failed {
            log::warn!("voice fingerprints skipped: {e}");
        }
        if !all.is_empty() {
            if let Err(e) = st.db.lock().unwrap().store_meeting_voices(meeting_id, &all) {
                log::warn!("voice fingerprints not stored: {e}");
            }
        }
    }
    let mut seen: Vec<u8> = labels.iter().flatten().copied().collect();
    seen.sort_unstable();
    seen.dedup();
    Ok(seen.len() as u8)
}

/// The speakers of one meeting (named or not), the most talkative first.
#[tauri::command]
pub fn meeting_speakers(state: tauri::State<AppState>, id: i64) -> Result<Vec<meetesh_core::db::MeetingSpeaker>> {
    state.db.lock().unwrap().meeting_speakers(id)
}

/// Every name given to a speaker, with the meetings it is used in.
#[tauri::command]
pub fn named_speakers(state: tauri::State<AppState>) -> Result<Vec<meetesh_core::db::NamedSpeaker>> {
    state.db.lock().unwrap().named_speakers()
}

/// Change a name in every meeting that uses it (empty removes it). Returns how many names changed.
#[tauri::command]
pub fn rename_speaker_everywhere(state: tauri::State<AppState>, old: String, new: String) -> Result<usize> {
    state.db.lock().unwrap().rename_speaker_everywhere(&old, &new)
}
