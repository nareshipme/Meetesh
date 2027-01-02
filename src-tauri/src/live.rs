//! Glue between the core's live transcriber and the app: saves segments, notifies the UI, and
//! decides what happens when the recording and the live worker have both finished.

use std::sync::Arc;
use parking_lot::Mutex;

use meetesh_core::asr::live::{live_chunker_config, LineSaver, LiveReport, LiveSettle, LiveTranscriber};
use meetesh_core::{Source, Transcriber};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::transcription::transcribe_when_free;
use crate::events::{LiveDoneEvent, LiveSegmentsEvent, LIVE_DONE, LIVE_SEGMENTS};
use crate::state::{get_transcriber, AppState};

/// How long to wait before a write that failed for a passing reason is tried again.
pub const RETRY_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// Build the live transcription sink for one track of a recording. Segments are saved as they
/// arrive and pushed to the UI. Never logs transcript text.
pub fn live_sink(app: &AppHandle, meeting_id: i64, model_id: String, source: Source, outcome: Arc<Mutex<LiveSettle>>, offset_ms: i64) -> LiveTranscriber {
    let (load_app, seg_app, done_app) = (app.clone(), app.clone(), app.clone());
    let saver = Arc::new(Mutex::new(LineSaver::new(meeting_id, model_id)));
    let last_saver = saver.clone();
    let pending = app.state::<AppState>().asr_pending.clone();
    LiveTranscriber::start_track(
        source,
        live_chunker_config(),
        8,
        Box::new(move || Ok(get_transcriber(&load_app)? as Arc<dyn Transcriber>)),
        move |mut segments| {
            // A continued meeting: this part of the recording starts where the earlier part ended.
            for s in &mut segments {
                s.start_ms += offset_ms;
                s.end_ms += offset_ms;
            }
            let st = seg_app.state::<AppState>();
            let mut saver = saver.lock();
            if let Err(e) = saver.save(&st.db.lock(), segments.clone()) {
                log::warn!("could not save live lines, {} waiting: {e}", saver.waiting());
            }
            drop(saver);
            st.auto_hints.on_segments(&segments);
            st.live_points.on_segments(&segments);
            let _ = seg_app.emit(LIVE_SEGMENTS, LiveSegmentsEvent { meeting_id, segments });
        },
        move |report| {
            log::info!(
                "live transcription ({}) for meeting {meeting_id}: {} chunks, {} dropped, {} errors",
                source.as_str(),
                report.chunks,
                report.dropped_chunks,
                report.errors.len()
            );
            for e in &report.errors {
                log::warn!("live transcription error: {e}");
            }
            // Lines still waiting for room on the disk: nothing that follows (notes, deleting the audio) may run before
            // they are saved. This is the track's own thread, so nobody waits for it.
            loop {
                let st = done_app.state::<AppState>();
                let saved = last_saver.lock().save(&st.db.lock(), vec![]);
                match saved {
                    Err(e) if e.may_pass() => std::thread::sleep(RETRY_EVERY),
                    _ => break,
                }
            }
            let settled = outcome.lock().worker_finished(report);
            if let Some(report) = settled {
                finish_live(&done_app, meeting_id, report);
            }
        },
        pending,
    )
}

/// Runs once both the recording and the live worker have finished, in either order.
pub fn finish_live(app: &AppHandle, meeting_id: i64, report: LiveReport) {
    // The live transcript has gaps (transcriber fell behind, or the model failed): fill them from the audio,
    // after the transcription that is running now, if there is one.
    let full_pass_started = report.needs_full_pass() && transcribe_when_free(app, meeting_id).is_ok();
    if !full_pass_started {
        // the transcript is complete as it is: speakers, then notes, then the audio goes (unless kept)
        crate::commands::speakers::after_transcript(app, meeting_id);
    }
    let _ = app.emit(LIVE_DONE, LiveDoneEvent { meeting_id, full_pass_started });
}
