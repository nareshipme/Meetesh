use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use meetesh_core::asr::chunker::ChunkerConfig;
use meetesh_core::asr::run::transcribe_track;
use meetesh_core::audio::{system_dir, wav};
use meetesh_core::{Error, Result, Source, TranscriptSegment};
use meetesh_core::error::no_panic;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::events::{TranscribeEvent, TRANSCRIBE_PROGRESS};
use crate::state::{get_transcriber, load_transcriber, AppState, TranscriptionJob};

#[tauri::command]
pub fn get_transcript(state: State<AppState>, id: i64) -> Result<Vec<TranscriptSegment>> {
    state.db.lock().get_transcript(id)
}

/// Transcribe a finished recording again. `model_id` and `language` are for this run only ("another speech model or
/// language just once"): the Settings choice is not changed, and the model used is not kept in memory afterwards.
#[tauri::command]
pub fn transcribe_meeting(app: AppHandle, id: i64, model_id: Option<String>, language: Option<String>) -> Result<()> {
    start_transcription_with(&app, id, model_id.filter(|m| !m.is_empty()), language.filter(|l| !l.is_empty()))
}

/// Id of the meeting being transcribed, if any (lets the UI resync after a reload).
#[tauri::command]
pub fn active_transcription(state: State<AppState>) -> Option<i64> {
    state.job.lock().as_ref().map(|j| j.meeting_id)
}

#[tauri::command]
pub fn cancel_transcription(state: State<AppState>) {
    if let Some(job) = state.job.lock().as_ref() {
        job.cancel.store(true, Ordering::Relaxed);
    }
}

/// Transcribe a finished recording on a background thread. Emits `transcribe-progress`.
pub fn start_transcription(app: &AppHandle, meeting_id: i64) -> Result<()> {
    start_transcription_with(app, meeting_id, None, None)
}

/// Whose turn it is when a transcription is asked for.
#[derive(Debug, PartialEq)]
enum Turn {
    Now,
    /// The running one is for this same meeting, so it already does what is asked.
    Running,
    Later,
}

fn take_turn(running: Option<i64>, waiting: &mut VecDeque<i64>, id: i64) -> Turn {
    match running {
        None => Turn::Now,
        Some(r) if r == id => Turn::Running,
        Some(_) => {
            if !waiting.contains(&id) {
                waiting.push_back(id);
            }
            Turn::Later
        }
    }
}

/// Like `start_transcription`, but when another one is running this meeting waits its turn. For what the app starts
/// by itself: skipping it would leave a meeting without its text, or with gaps in it, and nobody would know.
pub fn transcribe_when_free(app: &AppHandle, meeting_id: i64) -> Result<()> {
    loop {
        match start_transcription(app, meeting_id) {
            Err(Error::AlreadyTranscribing) => {}
            other => return other,
        }
        let st = app.state::<AppState>();
        let job = st.job.lock(); // held while queueing, so the running one cannot end in between and miss it
        let turn = take_turn(job.as_ref().map(|j| j.meeting_id), &mut st.transcribe_next.lock(), meeting_id);
        match turn {
            Turn::Now => continue, // it ended just now
            Turn::Running => return Ok(()),
            Turn::Later => {
                log::info!("meeting {meeting_id} will be transcribed after the one running now");
                return Ok(());
            }
        }
    }
}

/// A transcription has ended: start the next one that waits, if any.
fn start_waiting(app: &AppHandle) {
    let st = app.state::<AppState>();
    loop {
        let Some(id) = st.transcribe_next.lock().pop_front() else { return };
        match transcribe_when_free(app, id) {
            Ok(()) => return,
            // Deleted, or being continued (then it is asked for again when that recording stops).
            Err(e) => log::info!("meeting {id} was waiting to be transcribed, but cannot be now: {e}"),
        }
    }
}

fn start_transcription_with(app: &AppHandle, meeting_id: i64, model_id: Option<String>, language: Option<String>) -> Result<()> {
    let st = app.state::<AppState>();
    let meeting = st.db.lock().get_meeting(meeting_id)?;
    if meeting.audio_dir.is_empty() || meeting.duration_ms == 0 {
        return Err(Error::Other("This meeting has no audio to transcribe: it is not kept after the transcript is ready (see Settings > Audio)".into()));
    }
    if meeting.status == "recording" {
        return Err(Error::Other("Stop the recording first".into()));
    }
    // A model chosen for this run only, else the speech model chosen in Settings.
    let once = model_id.is_some() || language.is_some();
    let entry = match &model_id {
        Some(id) => {
            let e = st.manifest.get(id).cloned().ok_or_else(|| Error::Other("That speech model is not in the list".into()))?;
            if e.role != meetesh_core::models::Role::Asr {
                return Err(Error::Other(format!("{} is not a speech model", e.name)));
            }
            e
        }
        None => st.asr_model()?.clone(),
    };
    if !st.models.is_installed(&entry) {
        return Err(Error::Other(format!("Download the speech model first ({})", entry.name)));
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut job = st.job.lock();
        if job.is_some() {
            return Err(Error::AlreadyTranscribing);
        }
        *job = Some(TranscriptionJob { meeting_id, cancel: cancel.clone() });
        st.transcribe_next.lock().retain(|id| *id != meeting_id); // its turn has come
    }

    let app = app.clone();
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let emit = |progress, done, cancelled, error| {
            let _ = app.emit(TRANSCRIBE_PROGRESS, TranscribeEvent { meeting_id, progress, done, cancelled, error });
        };
        let outcome = no_panic(|| {
            // A run with its own model or language loads it for this run and lets it go afterwards.
            let transcriber = if once {
                let chosen = match &language {
                    Some(l) => meetesh_core::asr::languages::normalize(l).to_string(),
                    None => st.db.lock().get_setting(meetesh_core::asr::languages::SETTING).ok().flatten().unwrap_or_default(),
                };
                load_transcriber(&st, &entry, &chosen)?
            } else {
                get_transcriber(&app)?
            };
            // The microphone, then (if it was recorded) the other participants' track. Progress is
            // shared out by how much audio each has.
            let dir = std::path::Path::new(&meeting.audio_dir);
            let sys_dir = system_dir(dir);
            let mic_ms = wav::duration_ms(dir)? as f32;
            let sys_ms = if meeting.has_system_audio { wav::duration_ms(&sys_dir).unwrap_or(0) as f32 } else { 0.0 };
            let total = (mic_ms + sys_ms).max(1.0);
            let cfg = ChunkerConfig::default;
            let mut segments = transcribe_track(
                dir,
                Source::Mic,
                transcriber.as_ref(),
                cfg(),
                &cancel,
                |p| emit(p * mic_ms / total, false, false, None),
                |_| {},
            )?;
            if sys_ms > 0.0 {
                segments.extend(transcribe_track(
                    &sys_dir,
                    Source::System,
                    transcriber.as_ref(),
                    cfg(),
                    &cancel,
                    |p| emit((mic_ms + p * sys_ms) / total, false, false, None),
                    |_| {},
                )?);
                segments.sort_by_key(|s| s.start_ms);
            }
            st.db.lock().replace_transcript(meeting_id, &entry.id, &segments)?;
            log::info!("transcribed meeting {meeting_id}: {} segments", segments.len()); // never log text
            Ok(())
        });
        *st.job.lock() = None;
        match outcome {
            Ok(()) => {
                emit(1.0, true, false, None);
                crate::commands::speakers::after_transcript(&app, meeting_id);
            }
            Err(Error::Cancelled) => emit(0.0, true, true, None),
            Err(e) => {
                log::warn!("transcription failed: {e}");
                emit(0.0, true, false, Some(e.to_string()))
            }
        }
        start_waiting(&app);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcriptions_take_turns() {
        let mut waiting = VecDeque::new();
        assert_eq!(take_turn(None, &mut waiting, 1), Turn::Now);
        assert_eq!(take_turn(Some(1), &mut waiting, 1), Turn::Running);
        assert!(waiting.is_empty());
        assert_eq!(take_turn(Some(1), &mut waiting, 2), Turn::Later);
        assert_eq!(take_turn(Some(1), &mut waiting, 3), Turn::Later);
        assert_eq!(take_turn(Some(1), &mut waiting, 2), Turn::Later);
        assert_eq!(waiting, [2, 3], "in order, each once");
    }
}
