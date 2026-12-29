//! Keeps the other participants' track going when the speakers or headphones change.
//!
//! A system-audio capture belongs to the output device it was started with. This runs one on its own thread, looks
//! once a second at what a capture started now would use, and starts a new one when that is something else.
//! Platform-free, so it is tested with a made-up source.

use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};

use meetesh_core::audio::follow::{Follower, Step};
use meetesh_core::audio::{Pusher, TARGET_RATE};

use crate::capture::{run_on_thread, CaptureHandle, CHECK_EVERY};

/// A running capture. Dropping it stops it.
pub trait Source {
    /// The system said the device is gone.
    fn failed(&self) -> bool {
        false
    }
}

/// Where the audio goes, whichever capture it comes from.
#[derive(Clone)]
pub struct Track(Arc<Mutex<Inner>>);

struct Inner {
    pusher: Pusher,
    format: (u32, u16),
}

impl Track {
    pub fn new(make_pusher: impl FnOnce(u32, u16) -> Pusher) -> Self {
        // The real format is only known once audio arrives; `push` changes to it.
        let format = (TARGET_RATE, 1);
        Track(Arc::new(Mutex::new(Inner { pusher: make_pusher(format.0, format.1), format })))
    }

    pub fn push(&self, samples: &[f32], rate: u32, channels: u16) {
        let mut t = self.0.lock().unwrap();
        if t.format != (rate, channels) {
            t.format = (rate, channels);
            t.pusher.switch_source(rate, channels);
        }
        t.pusher.push_interleaved(samples);
    }
}

/// Capture into `track`. `device` names what a capture started now would use; `open` starts one.
/// Returns once the first capture runs, or why it could not start.
pub fn start<S, D, O>(track: Track, device: D, mut open: O) -> Result<CaptureHandle, String>
where
    S: Source,
    D: Fn() -> Option<String> + Send + 'static,
    O: FnMut(Track) -> Result<S, String> + Send + 'static,
{
    run_on_thread("system-audio", move |ready, stop| {
        let mut follower = Follower::new(None);
        // The device is read before opening: a change in between is then noticed at the next look.
        let mut now = device().unwrap_or_default();
        let mut source = match open(track.clone()) {
            Ok(s) => Some(s),
            Err(e) => {
                let _ = ready.send(Err(e));
                return;
            }
        };
        follower.opened(now);
        let _ = ready.send(Ok(()));
        let mut told_gone = false;

        while let Err(RecvTimeoutError::Timeout) = stop.recv_timeout(CHECK_EVERY) {
            track.0.lock().unwrap().pusher.keep_real_time();
            // No audio is no sign of trouble here: some systems deliver nothing while nothing plays.
            let failed = source.as_ref().is_some_and(|s| s.failed());
            let step = follower.tick(device().as_deref(), true, failed);
            if step == Step::Keep {
                continue;
            }
            if source.take().is_some() {
                log::info!("starting the system audio capture again ({step:?})");
            }
            now = device().unwrap_or_default();
            match open(track.clone()) {
                Ok(s) => {
                    source = Some(s);
                    follower.opened(now);
                    told_gone = false;
                }
                Err(e) if !told_gone => {
                    log::warn!("the other participants cannot be heard for now: {e}");
                    told_gone = true;
                }
                Err(_) => {}
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use meetesh_core::audio::RecordingSession;
    use std::time::{Duration, Instant};

    struct Fake(Arc<Mutex<Vec<String>>>, String);
    impl Source for Fake {}
    impl Drop for Fake {
        fn drop(&mut self) {
            self.0.lock().unwrap().push(format!("stop {}", self.1));
        }
    }

    #[test]
    fn a_new_output_device_gets_a_new_capture_after_the_old_one_is_stopped() {
        let session = RecordingSession::start(vec![], 256);
        let factory = session.pusher_factory();
        let origin = Instant::now();
        let track = Track::new(|rate, ch| factory.make(rate, ch).fill_gaps_from(origin));
        let events = Arc::new(Mutex::new(vec![]));
        let device = Arc::new(Mutex::new("Headphones".to_string()));

        let (d, d2, ev) = (device.clone(), device.clone(), events.clone());
        let capture = start(
            track,
            move || Some(d.lock().unwrap().clone()),
            move |track| {
                let name = d2.lock().unwrap().clone();
                ev.lock().unwrap().push(format!("start {name}"));
                // each device has its own format
                if name == "Headphones" { track.push(&[0.1; 480], 48_000, 1) } else { track.push(&[0.1; 882], 44_100, 2) }
                Ok(Fake(ev.clone(), name))
            },
        )
        .unwrap();
        *device.lock().unwrap() = "Speakers".into();
        let deadline = Instant::now() + Duration::from_secs(10);
        while events.lock().unwrap().len() < 3 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        capture.stop();
        assert_eq!(*events.lock().unwrap(), ["start Headphones", "stop Headphones", "start Speakers", "stop Speakers"]);
        // The track kept real time over the change.
        let (got, real) = (session.stop().samples as i64, origin.elapsed().as_millis() as i64 * 16);
        assert!(got <= real + 1_600 && got > real - 24_000, "{got} samples in a time of {real}");
    }

    #[test]
    fn a_capture_that_cannot_start_says_why() {
        let session = RecordingSession::start(vec![], 8);
        let track = Track::new(|rate, ch| session.pusher(rate, ch));
        let r = start(track, || None, |_| Err::<Fake, _>("no permission".to_string()));
        assert_eq!(r.err().as_deref(), Some("no permission"));
        session.stop();
    }
}
