//! Listening without start and stop.
//!
//! While listening is on (opt-in, and only while the app is open) the microphone, and the other
//! participants' audio when that is allowed, are watched by a nearly free `Monitor`. Nothing is written to
//! disk and nothing is transcribed while nobody talks: all that is kept is the last few seconds, in memory.
//! When speech goes on long enough a meeting is created and recorded by the same code as the Record button
//! (starting with the sound from just before); when it has been quiet long enough the meeting is stopped.
//! A "meeting" that held next to no speech is deleted again.
//!
//! The rules (what counts as the start and the end) are `meetesh_core::listen`, tested without a microphone.

use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use meetesh_core::audio::{FrameSink, RecordingSession};
use meetesh_core::listen::{Activity, EndReason, Event, ListenConfig, Monitor, PreRoll, Tracker};
use meetesh_core::{Error, Result};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

use crate::capture::{self, CaptureHandle};
use crate::commands::recording::{self, PreRoll as RecordingPreRoll};
use crate::events::{ListenState, LISTEN_STATE};
use crate::state::AppState;
use crate::system_audio;

pub const ENABLED_KEY: &str = "listen.enabled";
pub const DEVICE_KEY: &str = "listen.device";

const TICK: Duration = Duration::from_millis(250);
/// After the person stops a meeting that started by itself, listening waits this long before it may start
/// another (they are still talking, and they just said they did not want it).
const AFTER_MANUAL_STOP: Duration = Duration::from_secs(30 * 60);
/// After a start that failed (no microphone, no permission), wait before trying again.
const AFTER_FAILURE: Duration = Duration::from_secs(5 * 60);

/// Why the other participants could not be heard, once the system has refused (permission). Kept for the rest of
/// the session so that pausing, resuming or a meeting ending does not make macOS ask again; turning listening
/// on again clears it, and the person is asked once more.
static REFUSED: Mutex<Option<String>> = Mutex::new(None);

fn notice() -> Option<String> {
    REFUSED.lock().unwrap().as_ref().map(|why| format!("Listening to your microphone only: the other participants cannot be heard. {why}"))
}

enum Cmd {
    Pause(Option<Duration>),
    Resume,
    Stop,
}

/// One watched track: a monitor on its own pipeline, and the capture feeding it.
struct Side {
    session: RecordingSession,
    capture: CaptureHandle,
    activity: Arc<Activity>,
    pre_roll: PreRoll,
    seen_ms: u64,
}

impl Side {
    fn close(self) {
        self.capture.stop();
        self.session.stop();
    }

    /// Speech heard since the last call.
    fn new_speech_ms(&mut self) -> u64 {
        let now = self.activity.speech_ms();
        let d = now.saturating_sub(self.seen_ms);
        self.seen_ms = now;
        d
    }
}

fn open_mic(device: Option<String>, preroll_ms: u64) -> std::result::Result<Side, String> {
    // Listening to a blocked microphone would hear only silence, forever, without any error.
    if let Some(why) = meetesh_core::permissions::microphone_block(crate::os_permissions::platform(), crate::os_permissions::microphone()) {
        return Err(why);
    }
    let monitor = Monitor::new(preroll_ms);
    let (activity, pre_roll) = (monitor.activity(), monitor.pre_roll());
    let session = RecordingSession::start(vec![Box::new(monitor) as Box<dyn FrameSink>], 256);
    let factory = session.pusher_factory();
    match capture::start_capture(device, move |rate, ch| factory.make(rate, ch)) {
        Ok(capture) => Ok(Side { session, capture, activity, pre_roll, seen_ms: 0 }),
        Err(e) => {
            session.stop();
            Err(e)
        }
    }
}

fn open_system(preroll_ms: u64) -> std::result::Result<Side, String> {
    let monitor = Monitor::new(preroll_ms);
    let (activity, pre_roll) = (monitor.activity(), monitor.pre_roll());
    let session = RecordingSession::start(vec![Box::new(monitor) as Box<dyn FrameSink>], 256);
    let factory = session.pusher_factory();
    let origin = Instant::now();
    match system_audio::start(move |rate, ch| factory.make(rate, ch).fill_gaps_from(origin)) {
        Ok(capture) => Ok(Side { session, capture, activity, pre_roll, seen_ms: 0 }),
        Err(e) => {
            session.stop();
            Err(e)
        }
    }
}

/// Handle to the listening thread, kept in the app state.
pub struct Listener {
    tx: Mutex<Option<Sender<Cmd>>>,
    view: Mutex<ListenState>,
}

impl Listener {
    pub fn new() -> Self {
        Listener { tx: Mutex::new(None), view: Mutex::new(ListenState { mode: "off", ..Default::default() }) }
    }

    pub fn view(&self) -> ListenState {
        self.view.lock().unwrap().clone()
    }

    fn publish(&self, app: &AppHandle, f: impl FnOnce(&mut ListenState)) {
        let v = {
            let mut v = self.view.lock().unwrap();
            f(&mut v);
            v.clone()
        };
        let _ = app.emit(LISTEN_STATE, v);
    }

    /// Start listening (a no-op if it already is).
    pub fn start(self: &Arc<Self>, app: &AppHandle, device: Option<String>) {
        let mut slot = self.tx.lock().unwrap();
        if slot.is_some() {
            return;
        }
        *REFUSED.lock().unwrap() = None; // switching it on is a fresh start: try the other participants once more
        let (tx, rx) = channel();
        *slot = Some(tx);
        drop(slot);
        let (this, app) = (self.clone(), app.clone());
        std::thread::Builder::new()
            .name("meetesh-listen".into())
            .spawn(move || {
                run(&this, &app, device, rx);
                *this.tx.lock().unwrap() = None;
            })
            .expect("spawn listening thread");
    }

    fn send(&self, c: Cmd) {
        if let Some(tx) = self.tx.lock().unwrap().as_ref() {
            let _ = tx.send(c);
        }
    }

    /// Stop listening. A meeting in progress that listening started is stopped too.
    pub fn stop(&self) {
        self.send(Cmd::Stop);
    }

    /// Pause for `minutes` (none: until resumed). The microphone is released while paused.
    pub fn pause(&self, minutes: Option<u64>) {
        self.send(Cmd::Pause(minutes.map(|m| Duration::from_secs(m * 60))));
    }

    pub fn resume(&self) {
        self.send(Cmd::Resume);
    }
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The listening thread: opens the monitors, ticks the rule, starts and stops meetings, obeys commands.
fn run(me: &Arc<Listener>, app: &AppHandle, device: Option<String>, rx: std::sync::mpsc::Receiver<Cmd>) {
    let cfg = ListenConfig::default();
    let mut tracker = Tracker::new(cfg.clone());
    let mut mic: Option<Side> = None;
    let mut sys: Option<Side> = None;
    let mut paused: Option<(Option<Instant>, ())> = None;
    let mut discarded = 0u32;

    let open = |mic: &mut Option<Side>, sys: &mut Option<Side>, me: &Arc<Listener>, discarded: u32| -> std::result::Result<(), String> {
        let side = open_mic(device.clone(), cfg.preroll_ms)?;
        *mic = Some(side);
        let st = app.state::<AppState>();
        // The other participants only when allowed and supported; failing to get them never stops listening.
        let refused = REFUSED.lock().unwrap().is_some();
        *sys = if !refused && crate::commands::permissions::system_audio_allowed(&st) && system_audio::support().available {
            match open_system(cfg.preroll_ms) {
                Ok(s) => Some(s),
                Err(e) => {
                    log::info!("listening without the other participants: {e}");
                    *REFUSED.lock().unwrap() = Some(e);
                    None
                }
            }
        } else {
            None
        };
        let has_sys = sys.is_some();
        me.publish(app, |v| *v = ListenState { mode: "listening", system: has_sys, discarded, notice: notice(), ..Default::default() });
        Ok(())
    };

    if let Err(e) = open(&mut mic, &mut sys, me, discarded) {
        log::warn!("listening could not start: {e}");
        me.publish(app, |v| *v = ListenState { mode: "off", error: Some(e), ..Default::default() });
        let _ = app.state::<AppState>().db.lock().unwrap().set_setting(ENABLED_KEY, "off");
        return;
    }
    log::info!("listening started");

    loop {
        // Commands first (and the wait that paces the ticks).
        let cmd = match rx.recv_timeout(TICK) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Cmd::Stop),
        };
        match cmd {
            Some(Cmd::Stop) => break,
            Some(Cmd::Pause(d)) => {
                end_meeting(app, &mut tracker, &mut discarded);
                if let Some(s) = mic.take() { s.close(); }
                if let Some(s) = sys.take() { s.close(); }
                let until = d.map(|d| Instant::now() + d);
                paused = Some((until, ()));
                let ts = d.map(|d| unix_now() + d.as_secs() as i64);
                me.publish(app, |v| *v = ListenState { mode: "paused", paused_until: ts, discarded, ..Default::default() });
                log::info!("listening paused");
                continue;
            }
            Some(Cmd::Resume) => {
                if paused.take().is_some() {
                    if let Err(e) = open(&mut mic, &mut sys, me, discarded) {
                        me.publish(app, |v| *v = ListenState { mode: "off", error: Some(e), ..Default::default() });
                        break;
                    }
                }
                continue;
            }
            None => {}
        }

        // A pause that has run out.
        if let Some((Some(until), _)) = paused {
            if Instant::now() >= until {
                paused = None;
                if let Err(e) = open(&mut mic, &mut sys, me, discarded) {
                    me.publish(app, |v| *v = ListenState { mode: "off", error: Some(e), ..Default::default() });
                    break;
                }
            }
            continue;
        }
        let (Some(m), sys_side) = (mic.as_mut(), sys.as_mut()) else { continue };

        // What is being recorded right now, and by whom.
        let recording = app.state::<AppState>().active.lock().unwrap().as_ref().map(|a| (a.meeting_id, a.by_listener));
        let heard = m.new_speech_ms().max(sys_side.map(|s| s.new_speech_ms()).unwrap_or(0));
        match recording {
            // The person is recording a meeting themselves: listening stays out of it.
            Some((_, false)) => {
                tracker.stop();
                continue;
            }
            // The person stopped a meeting that listening had started: respect that for a while.
            None if tracker.is_active() => {
                tracker.stop();
                if let Some(s) = mic.take() { s.close(); }
                if let Some(s) = sys.take() { s.close(); }
                paused = Some((Some(Instant::now() + AFTER_MANUAL_STOP), ()));
                let ts = unix_now() + AFTER_MANUAL_STOP.as_secs() as i64;
                me.publish(app, |v| *v = ListenState { mode: "paused", paused_until: Some(ts), discarded, ..Default::default() });
                log::info!("meeting stopped by the person: listening paused for a while");
                continue;
            }
            _ => {}
        }

        match tracker.tick(TICK.as_millis() as u64, heard) {
            Some(Event::Start) => {
                let st = app.state::<AppState>();
                let sound = RecordingPreRoll { mic: m.pre_roll.snapshot(), system: sys.as_ref().map(|s| s.pre_roll.snapshot()).unwrap_or_default() };
                let with_system = sys.is_some();
                let started = st
                    .db
                    .lock()
                    .unwrap()
                    .create_meeting(None)
                    .and_then(|meeting| match recording::start_recording_with(app, meeting.id, device.clone(), with_system, Some(sound), true) {
                        Ok(_) => Ok(meeting.id),
                        Err(e) => {
                            let _ = st.db.lock().unwrap().delete_meeting(meeting.id);
                            Err(e)
                        }
                    });
                match started {
                    Ok(id) => {
                        log::info!("a meeting started by itself (id {id})");
                        me.publish(app, |v| *v = ListenState { mode: "recording", meeting_id: Some(id), system: with_system, discarded, notice: notice(), ..Default::default() });
                    }
                    Err(e) => {
                        log::warn!("could not start recording by itself: {e}");
                        tracker.stop();
                        paused = Some((Some(Instant::now() + AFTER_FAILURE), ()));
                        if let Some(s) = mic.take() { s.close(); }
                        if let Some(s) = sys.take() { s.close(); }
                        let ts = unix_now() + AFTER_FAILURE.as_secs() as i64;
                        me.publish(app, |v| *v = ListenState { mode: "paused", paused_until: Some(ts), error: Some(e.to_string()), discarded, ..Default::default() });
                    }
                }
            }
            Some(Event::End { reason, speech_ms, keep }) => {
                finish(app, reason, speech_ms, keep, &mut discarded);
                let has_sys = sys.is_some();
                me.publish(app, |v| *v = ListenState { mode: "listening", system: has_sys, discarded, notice: notice(), ..Default::default() });
            }
            None => {}
        }
    }

    end_meeting(app, &mut tracker, &mut discarded);
    if let Some(s) = mic.take() { s.close(); }
    if let Some(s) = sys.take() { s.close(); }
    me.publish(app, |v| *v = ListenState { mode: "off", discarded, ..Default::default() });
    log::info!("listening stopped");
}

/// Close the meeting listening started, if one is open (listening was stopped or paused).
fn end_meeting(app: &AppHandle, tracker: &mut Tracker, discarded: &mut u32) {
    if let Some(Event::End { reason, speech_ms, keep }) = tracker.stop() {
        finish(app, reason, speech_ms, keep, discarded);
    }
}

/// Stop the recording that listening started and, if it held next to no speech, delete it.
fn finish(app: &AppHandle, reason: EndReason, speech_ms: u64, keep: bool, discarded: &mut u32) {
    let st = app.state::<AppState>();
    let ours = st.active.lock().unwrap().as_ref().map(|a| a.by_listener).unwrap_or(false);
    if !ours {
        return; // already stopped by the person
    }
    match recording::stop_recording_with(app) {
        Ok(meeting) if !keep => {
            log::info!("a meeting that held {speech_ms} ms of speech was thrown away ({reason:?})");
            if let Err(e) = st.db.lock().unwrap().delete_meeting(meeting.id) {
                log::warn!("could not remove the empty meeting: {e}");
            }
            *discarded += 1;
        }
        Ok(meeting) => log::info!("meeting {} ended by itself ({reason:?}, {speech_ms} ms of speech)", meeting.id),
        Err(e) => log::warn!("could not stop the meeting that listening started: {e}"),
    }
}

// ------------------------------------------------------------------------------------------ commands

/// Where the saved choices live, and the commands the window uses.
pub fn saved_enabled(st: &AppState) -> bool {
    st.db.lock().unwrap().get_setting(ENABLED_KEY).ok().flatten().as_deref() == Some("on")
}

pub fn saved_device(st: &AppState) -> Option<String> {
    st.db.lock().unwrap().get_setting(DEVICE_KEY).ok().flatten().filter(|d| !d.is_empty())
}

/// Called when the app starts: resume listening if it was on when the app was last closed.
pub fn resume_at_startup(app: &AppHandle) {
    let st = app.state::<AppState>();
    if saved_enabled(&st) {
        st.listener.start(app, saved_device(&st));
    }
}

pub fn turn_on(app: &AppHandle, device: Option<String>) -> Result<()> {
    let st = app.state::<AppState>();
    let db = st.db.lock().unwrap();
    db.set_setting(ENABLED_KEY, "on")?;
    db.set_setting(DEVICE_KEY, device.as_deref().unwrap_or(""))?;
    drop(db);
    st.listener.start(app, device);
    Ok(())
}

pub fn turn_off(app: &AppHandle) -> Result<()> {
    let st = app.state::<AppState>();
    st.db.lock().unwrap().set_setting(ENABLED_KEY, "off")?;
    st.listener.stop();
    Ok(())
}

pub fn require_consent(consent: bool) -> Result<()> {
    if consent {
        Ok(())
    } else {
        Err(Error::Other("Confirm that you understand what listening does before turning it on".into()))
    }
}
