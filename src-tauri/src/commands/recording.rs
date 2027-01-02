use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use parking_lot::Mutex;
use std::time::Instant;

use meetesh_core::asr::live::LiveSettle;
use meetesh_core::audio::sinks::{LevelSink, WavSink};
use meetesh_core::audio::{system_dir, wav, FrameSink, RecordingSession, TARGET_RATE};
use meetesh_core::{Error, Meeting, Result, Source};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::capture;
use crate::commands::transcription::transcribe_when_free;
use crate::events::{RECORDING_LEVEL, RECORDING_MICROPHONE, RECORDING_NOT_SAVED};
use crate::live::{finish_live, live_sink, RETRY_EVERY};
use crate::state::{ActiveRecording, AppState, SystemTrack};
use crate::system_audio;

#[tauri::command]
pub fn list_input_devices(state: State<AppState>) -> Result<Vec<capture::InputDevice>> {
    let mut devices = capture::list_input_devices().map_err(Error::Other)?;
    // A phone that is connected right now can be the microphone too.
    if state.phone.any_connected() {
        devices.push(capture::InputDevice { name: capture::PHONE_DEVICE.to_string(), is_default: false });
    }
    Ok(devices)
}

/// Id of the meeting being recorded, if any (lets the UI resync after a reload).
#[tauri::command]
pub fn active_recording(state: State<AppState>) -> Option<i64> {
    state.active.lock().as_ref().map(|a| a.meeting_id)
}

/// How long the meeting being recorded has been going, in ms. The window asks because it may be opened, or show
/// the meeting, long after the recording began.
#[tauri::command]
pub fn recording_elapsed(state: State<AppState>) -> Option<i64> {
    state.active.lock().as_ref().map(|a| a.elapsed_ms())
}

/// Result of starting a recording. The microphone is the recording; the other participants'
/// audio is best effort, and `system_audio_error` says why it is missing when it was asked for.
#[derive(Serialize)]
pub struct StartedRecording {
    pub meeting: Meeting,
    pub system_audio_error: Option<String>,
}

#[tauri::command]
pub fn system_audio_support(state: State<AppState>) -> system_audio::SystemAudioSupport {
    system_audio_support_for(&state)
}

/// Whether the other participants can be recorded: the system must support it and the user must not
/// have turned it off (Settings > Permissions).
fn system_audio_support_for(st: &AppState) -> system_audio::SystemAudioSupport {
    if !crate::commands::permissions::system_audio_allowed(st) {
        return system_audio::SystemAudioSupport {
            available: false,
            reason: "Recording the other participants is turned off in Settings > Permissions.".into(),
            refused: None,
        };
    }
    system_audio::support()
}

/// Sound heard just before a meeting was noticed (kept in memory by the listener), put at the start of the
/// recording so the first words are not lost.
pub struct PreRoll {
    pub mic: Vec<f32>,
    pub system: Vec<f32>,
}

#[tauri::command]
pub fn start_recording(
    app: AppHandle,
    meeting_id: i64,
    device: Option<String>,
    system_audio: Option<bool>,
) -> Result<StartedRecording> {
    start_recording_with(&app, meeting_id, device, system_audio.unwrap_or(false), None, false)
}

/// Start recording a meeting. Used by the button and by the listener (`by_listener`), which also passes the
/// sound from just before the start.
pub fn start_recording_with(
    app: &AppHandle,
    meeting_id: i64,
    device: Option<String>,
    system_audio: bool,
    preroll: Option<PreRoll>,
    by_listener: bool,
) -> Result<StartedRecording> {
    start_inner(app, meeting_id, device, system_audio, preroll, by_listener, false)
}

/// Carry on recording a meeting that was stopped (by mistake, or because there was more to say). The
/// transcript and audio so far stay; what is said now is added after them, and the notes are made again.
#[tauri::command]
pub fn resume_recording(app: AppHandle, meeting_id: i64, device: Option<String>, system_audio: Option<bool>) -> Result<StartedRecording> {
    start_inner(&app, meeting_id, device, system_audio.unwrap_or(false), None, false, true)
}

/// Tells the window when the sound cannot be saved, and when it is saved again. `failing` counts the tracks of this
/// recording that cannot be saved, so that two tracks on one full disk are one message.
fn tell_when_not_saved(app: &AppHandle, failing: &Arc<AtomicUsize>) -> impl Fn(Option<&Error>) + Send + 'static {
    let (app, failing) = (app.clone(), failing.clone());
    move |problem| match problem {
        Some(e) => {
            log::error!("the recording cannot be saved: {e}");
            if failing.fetch_add(1, Ordering::SeqCst) == 0 {
                let _ = app.emit(RECORDING_NOT_SAVED, Some(not_saved_reason(e)));
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.request_user_attention(Some(tauri::UserAttentionType::Critical));
                }
            }
        }
        None => {
            log::info!("the recording is saved again");
            if failing.fetch_sub(1, Ordering::SeqCst) == 1 {
                let _ = app.emit(RECORDING_NOT_SAVED, None::<String>);
            }
        }
    }
}

fn not_saved_reason(e: &Error) -> String {
    match e {
        Error::Io(io) if matches!(io.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded) => "The disk is full.".into(),
        e => format!("The recording's folder cannot be written to ({e})."),
    }
}

fn start_inner(
    app: &AppHandle,
    meeting_id: i64,
    device: Option<String>,
    system_audio: bool,
    preroll: Option<PreRoll>,
    by_listener: bool,
    resume: bool,
) -> Result<StartedRecording> {
    let app = app.clone();
    let state = app.state::<AppState>();
    let mut active = state.active.lock();
    if active.is_some() {
        return Err(Error::Other("A recording is already in progress".into()));
    }
    // A blocked microphone records silence without any error, so say so now rather than leave an empty meeting.
    let use_phone = device.as_deref() == Some(capture::PHONE_DEVICE);
    if !use_phone {
        if let Some(why) = meetesh_core::permissions::microphone_block(crate::os_permissions::platform(), crate::os_permissions::microphone()) {
            return Err(Error::Other(why));
        }
    }
    let meeting = if resume {
        state.db.lock().resume_recording(meeting_id, &state.recordings_root)?
    } else {
        state.db.lock().begin_recording(meeting_id, &state.recordings_root)?
    };
    // Where the new part starts on the meeting's clock (nothing for a new meeting).
    let base_ms = if resume { meeting.duration_ms } else { 0 };
    // Notes for an earlier meeting are not cancelled: on a processor-bound machine they pause until
    // this recording is over, then carry on (see `ModelGate`).
    state.gate.set_recording(true);
    // If the recording cannot start: undo everything, so that no empty meeting is left behind.
    let undo = || {
        if resume {
            // Put the meeting back as it was; it must not be deleted.
            let _ = state.db.lock().finish_recording(meeting.id, base_ms);
        } else {
            let _ = state.db.lock().abort_recording(meeting.id);
        }
        state.gate.set_recording(false);
    };

    let failing = Arc::new(AtomicUsize::new(0));
    let wav = if resume { WavSink::continuing(&meeting.audio_dir) } else { WavSink::new(&meeting.audio_dir) };
    let wav = match wav {
        Ok(w) => w.on_problem(tell_when_not_saved(&app, &failing)),
        Err(e) => {
            undo();
            return Err(Error::Other(format!("The recording could not start. {}", not_saved_reason(&e))));
        }
    };
    let level_app = app.clone();
    let mut sinks: Vec<Box<dyn FrameSink>> = vec![
        Box::new(wav),
        Box::new(LevelSink::new(move |l| {
            let _ = level_app.emit(RECORDING_LEVEL, l);
        })),
    ];

    // Live transcription, if the speech model is installed. Never required for recording.
    let mut live_model: Option<String> = None;
    let live = match state.asr_model() {
        Ok(entry) if state.models.is_installed(entry) => {
            let outcome = Arc::new(Mutex::new(LiveSettle::default()));
            sinks.push(Box::new(live_sink(&app, meeting.id, entry.id.clone(), Source::Mic, outcome.clone(), base_ms)));
            live_model = Some(entry.id.clone());
            Some(outcome)
        }
        _ => None,
    };
    let session = RecordingSession::start(sinks, 256);
    let factory = session.pusher_factory();
    // The sound from before the start goes in first, so the recording begins where the speech did.
    if let Some(p) = &preroll {
        if !p.mic.is_empty() {
            factory.make(TARGET_RATE, 1).push_interleaved(&p.mic);
        }
    }

    let started = if use_phone {
        capture::start_phone(state.phone.clone(), move |rate, ch| factory.make(rate, ch))
    } else {
        let mic_app = app.clone();
        capture::start_capture(device, move |rate, ch| factory.make(rate, ch), move |change| {
            let name = match change {
                capture::MicChange::Now(name) => Some(name),
                capture::MicChange::Gone => None,
            };
            let _ = mic_app.emit(RECORDING_MICROPHONE, name);
        })
    };
    let capture = match started {
        Ok(capture) => capture,
        Err(e) => {
            let _ = session.stop(); // could not open the microphone
            undo();
            // The usual cause is a blocked microphone; the permissions screen shows and fixes that.
            return Err(Error::Other(format!("{e} If the microphone is blocked, Settings > Permissions shows how to allow it.")));
        }
    };
    // The meeting clock starts now. The other participants' track is padded with silence up to its
    // first sound, so both tracks share this clock.
    let clock_start = Instant::now();
    let preroll_ms = preroll.as_ref().map_or(0, |p| p.mic.len() as i64 * 1000 / TARGET_RATE as i64);

    let mut system_audio_error = None;
    let mut system = None;
    if system_audio && !by_listener {
        // The person asked for the other participants again: let the system be asked once more.
        crate::system_audio::clear_refused();
    }
    if system_audio {
        match start_system_track(&app, &state, &meeting, live.as_ref(), live_model, clock_start, preroll.as_ref().map(|p| p.system.as_slice()), resume, base_ms, &failing) {
            Ok(track) => system = Some(track),
            Err(e) => {
                log::warn!("system audio not recorded for meeting {}: {e}", meeting.id);
                crate::system_audio::set_refused(e.clone());
                system_audio_error = Some(e);
            }
        }
    }
    let meeting = if system.is_some() {
        state.db.lock().set_system_audio(meeting.id)?
    } else {
        meeting
    };

    state.auto_hints.begin(&app, meeting.id, system.is_some());
    state.live_points.begin(&app, meeting.id);
    log::info!("recording started for meeting {} (system audio: {})", meeting.id, system.is_some());
    *active = Some(ActiveRecording {
        meeting_id: meeting.id,
        session,
        capture,
        system,
        live,
        by_listener,
        base_ms,
        clock_start,
        clock_base_ms: base_ms + preroll_ms,
        phone: use_phone,
    });
    // `active` is still locked here: tell the menu without asking for that lock again (that froze the app).
    crate::tray::refresh_with(&app, true);
    Ok(StartedRecording { meeting, system_audio_error })
}

/// Record the other participants as a second track in `<audio_dir>/system`, with its own live
/// transcription. On failure nothing is left behind and the microphone recording carries on.
fn start_system_track(
    app: &AppHandle,
    state: &AppState,
    meeting: &Meeting,
    live: Option<&Arc<Mutex<LiveSettle>>>,
    live_model: Option<String>,
    clock_start: Instant,
    preroll: Option<&[f32]>,
    resume: bool,
    base_ms: i64,
    failing: &Arc<AtomicUsize>,
) -> std::result::Result<SystemTrack, String> {
    let support = system_audio_support_for(state);
    if !support.available {
        return Err(support.reason);
    }
    let dir = system_dir(Path::new(&meeting.audio_dir));
    let wav = if resume { WavSink::continuing(&dir) } else { WavSink::new(&dir) };
    let mut sinks: Vec<Box<dyn FrameSink>> = vec![Box::new(wav.map_err(|e| e.to_string())?.on_problem(tell_when_not_saved(app, failing)))];
    if let (Some(outcome), Some(model)) = (live, live_model) {
        outcome.lock().expect_another_worker();
        sinks.push(Box::new(live_sink(app, meeting.id, model, Source::System, outcome.clone(), base_ms)));
    }
    let session = RecordingSession::start(sinks, 256);
    let factory = session.pusher_factory();
    if let Some(p) = preroll.filter(|p| !p.is_empty()) {
        factory.make(TARGET_RATE, 1).push_interleaved(p);
    }
    match system_audio::start(move |rate, ch| factory.make(rate, ch).fill_gaps_from(clock_start)) {
        Ok(capture) => Ok(SystemTrack { session, capture }),
        Err(e) => {
            let _ = session.stop(); // its live worker reports an empty result, so settling still completes
            if !resume {
                let _ = std::fs::remove_dir_all(&dir); // when continuing, the earlier track stays
            }
            Err(e)
        }
    }
}

#[tauri::command]
pub fn stop_recording(app: AppHandle) -> Result<Meeting> {
    stop_recording_with(&app)
}

/// Remember which phone frames this meeting's microphone track is made of, so that sound the phone sends late can be
/// put back where it belongs (design: docs/design/phone-companion.md, phase 3b). A meeting that already has such a
/// note (it was continued) keeps it: the later part is not claimed, so its late sound becomes a recovered meeting.
fn note_phone_frames(state: &AppState, meeting_id: i64, clock_base_ms: i64) {
    let Some(span) = state.phone.live_span() else { return };
    let db = state.db.lock();
    match db.phone_source(meeting_id) {
        Ok(None) => {
            let saved = db
                .phone_source_start(meeting_id, span.device_id, &span.session, span.first_seq, clock_base_ms)
                .and_then(|_| db.phone_source_finish(meeting_id, span.last_seq));
            if let Err(e) = saved {
                log::warn!("could not note the phone frames of meeting {}: {e}", meeting_id);
            }
        }
        Ok(Some(_)) => {}
        Err(e) => log::warn!("could not read the phone frames of meeting {}: {e}", meeting_id),
    }
}

/// Stop the recording in progress (the button, or the listener when a meeting is over).
pub fn stop_recording_with(app: &AppHandle) -> Result<Meeting> {
    let state = app.state::<AppState>();
    let rec = state
        .active
        .lock()
        .take()
        .ok_or_else(|| Error::Other("No recording in progress".into()))?;
    state.auto_hints.end();
    state.live_points.end();
    state.gate.set_recording(false); // paused notes may carry on
    rec.capture.stop(); // stop the capture first, then drain the pipeline
    if rec.phone {
        note_phone_frames(&state, rec.meeting_id, rec.clock_base_ms);
    }
    let report = rec.session.stop();
    if let Some(system) = rec.system {
        system.capture.stop();
        let sys = system.session.stop();
        if sys.dropped_frames > 0 || !sys.errors.is_empty() {
            log::warn!(
                "system audio of recording {} finished with {} dropped frames, errors: {:?}",
                rec.meeting_id,
                sys.dropped_frames,
                sys.errors
            );
        }
    }
    if report.dropped_frames > 0 || !report.errors.is_empty() {
        log::warn!(
            "recording {} finished with {} dropped frames, errors: {:?}",
            rec.meeting_id,
            report.dropped_frames,
            report.errors
        );
    }
    let duration_ms = rec.base_ms + (report.samples * 1000 / TARGET_RATE as u64) as i64;
    log::info!("recording stopped for meeting {} ({} ms)", rec.meeting_id, duration_ms);
    let (id, resumed, live) = (rec.meeting_id, rec.base_ms > 0, rec.live);
    let finished = state.db.lock().finish_recording(id, duration_ms);
    match finished {
        Ok(meeting) => {
            recording_finished(app, &meeting, resumed, live);
            Ok(meeting)
        }
        // The disk is full, for example. The recording has ended and its sound is safe; finish it when there is room.
        Err(e) if e.may_pass() => {
            log::warn!("meeting {id} could not be finished yet: {e}");
            let app2 = app.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(RETRY_EVERY);
                let finished = app2.state::<AppState>().db.lock().finish_recording(id, duration_ms);
                match finished {
                    Ok(meeting) => return recording_finished(&app2, &meeting, resumed, live),
                    Err(e) if e.may_pass() => {}
                    Err(e) => return log::warn!("meeting {id} could not be finished: {e}"),
                }
            });
            crate::tray::refresh_with(app, false);
            Err(Error::Other("The recording has stopped, but the meeting cannot be saved completely yet, probably because the disk is full. Free some space and keep Meetesh open: it finishes by itself.".into()))
        }
        Err(e) => Err(e),
    }
}

/// The meeting is marked as finished: get its transcript completed and tell the window and the menu.
fn recording_finished(app: &AppHandle, meeting: &Meeting, resumed: bool, live: Option<Arc<Mutex<LiveSettle>>>) {
    crate::tray::set_last_stopped(meeting.id);
    if resumed {
        crate::commands::summary::mark_notes_stale(meeting.id); // what was said now belongs in the notes
    }
    match live {
        // Live transcription is finishing in the background; it decides whether a full pass is needed.
        Some(outcome) => {
            let settled = outcome.lock().recording_stopped();
            if let Some(report) = settled {
                finish_live(app, meeting.id, report);
            }
        }
        // No live transcript (model not installed at start): transcribe now if possible.
        None => {
            if let Err(e) = transcribe_when_free(app, meeting.id) {
                log::info!("not transcribing meeting {} automatically: {e}", meeting.id);
            }
        }
    }
    crate::tray::refresh_with(app, false);
}

/// Merge the recording's segments into one WAV file and return its path.
#[tauri::command]
pub fn export_audio(state: State<AppState>, id: i64) -> Result<String> {
    let m = state.db.lock().get_meeting(id)?;
    if m.audio_dir.is_empty() {
        return Err(Error::Other("This meeting's audio is not kept (see Settings > Audio)".into()));
    }
    let dir = PathBuf::from(&m.audio_dir);
    let out = dir.join("meeting.wav");
    wav::merge_segments(&dir, &out)?;
    Ok(out.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_named_in_plain_words() {
        let full = Error::Io(std::io::Error::from(std::io::ErrorKind::StorageFull));
        assert_eq!(not_saved_reason(&full), "The disk is full.");
        let gone = Error::Io(std::io::Error::from(std::io::ErrorKind::NotFound));
        assert!(not_saved_reason(&gone).contains("cannot be written to"));
    }
}
