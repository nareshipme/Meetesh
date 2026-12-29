//! Capturing what the computer plays (the other participants on a call), as a second track.
//!
//! - Windows: WASAPI loopback of the default output device, through cpal.
//! - macOS 14.4+: a Core Audio tap (`macos_tap`), audio only, permission "System Audio Recording Only".
//! - macOS 13 to 14.3, or if the tap cannot start: ScreenCaptureKit (`macos`), audio only, permission
//!   "Screen & System Audio Recording".
//! - Linux: not supported yet (PulseAudio/PipeWire monitor capture is planned).
//!
//! Everything here is platform-specific, so it lives in the shell. The core only sees a `Pusher`.

#[cfg(any(test, target_os = "windows", target_os = "macos"))]
mod follow;
#[cfg(any(test, target_os = "macos"))]
mod interleave;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod macos_tap;

use meetesh_core::audio::Pusher;
use serde::Serialize;

use crate::capture::CaptureHandle;
#[cfg(any(target_os = "windows", target_os = "macos"))]
use follow::Track;

#[derive(Serialize)]
pub struct SystemAudioSupport {
    pub available: bool,
    /// Why it is not available (empty when it is), written for the user.
    pub reason: String,
    /// The system refused earlier in this session (a permission): new recordings do not ask again unless the person
    /// asks for it ("try again"). Why, in words for the user.
    pub refused: Option<String>,
}

/// Why the other participants could not be heard, once the system has refused (a permission). Kept for the rest of
/// the session so that a new recording, a pause or a resume does not make macOS ask again and again. Cleared when
/// the person asks for it again.
static REFUSED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn refused() -> Option<String> {
    REFUSED.lock().unwrap().clone()
}

pub fn set_refused(why: String) {
    *REFUSED.lock().unwrap() = Some(why);
}

pub fn clear_refused() {
    *REFUSED.lock().unwrap() = None;
}

pub fn support() -> SystemAudioSupport {
    if cfg!(any(target_os = "windows", target_os = "macos")) {
        SystemAudioSupport { available: true, reason: String::new(), refused: refused() }
    } else {
        SystemAudioSupport {
            available: false,
            reason: "Capturing the other participants is not available on Linux yet. Only your microphone is recorded.".into(),
            refused: None,
        }
    }
}

/// Start capturing system audio. `make_pusher` gets the native sample rate and channel count.
/// Returns once capture is running, or the reason it could not start (permission, no device, ...).
/// It carries on when the speakers or headphones change.
#[cfg(target_os = "windows")]
pub fn start<F>(make_pusher: F) -> Result<CaptureHandle, String>
where
    F: FnOnce(u32, u16) -> Pusher + Send + 'static,
{
    use cpal::traits::{DeviceTrait, HostTrait};
    follow::start(
        Track::new(make_pusher),
        || cpal::default_host().default_output_device().and_then(|d| d.name().ok()),
        |track| {
            // Building an *input* stream on the default *output* device is how cpal asks WASAPI for loopback.
            let device = cpal::default_host()
                .default_output_device()
                .ok_or_else(|| "No speakers or headphones found to capture".to_string())?;
            let config = device
                .default_output_config()
                .map_err(|e| format!("System audio unavailable: {e}"))?;
            let (rate, channels) = (config.sample_rate().0, config.channels());
            let stream = crate::capture::open_stream("system audio", &device, config, move |samples| track.push(samples, rate, channels))?;
            Ok(Loopback(Some(stream)))
        },
    )
}

#[cfg(target_os = "windows")]
struct Loopback(Option<crate::capture::OpenStream>);

#[cfg(target_os = "windows")]
impl follow::Source for Loopback {
    fn failed(&self) -> bool {
        self.0.as_ref().is_some_and(|s| s.take_state().1)
    }
}

#[cfg(target_os = "windows")]
impl Drop for Loopback {
    fn drop(&mut self) {
        if let Some(s) = self.0.take() {
            s.close();
        }
    }
}

/// Which macOS route is used: a Core Audio tap (macOS 14.4+, permission "System Audio Recording Only") when this
/// system has it, else ScreenCaptureKit (permission "Screen & System Audio Recording").
#[cfg(target_os = "macos")]
pub fn uses_tap() -> bool {
    macos_tap::available()
}

/// Make macOS show its "System Audio Recording" prompt now, by listening for a moment and throwing it away.
#[cfg(target_os = "macos")]
pub fn trigger_prompt() {
    std::thread::spawn(|| match macos_tap::start(Box::new(|_, _, _| {})) {
        Ok(stop) => {
            std::thread::sleep(std::time::Duration::from_millis(800));
            stop();
        }
        Err(e) => log::warn!("could not ask for the system audio permission: {e}"),
    });
}

#[cfg(target_os = "macos")]
pub fn start<F>(make_pusher: F) -> Result<CaptureHandle, String>
where
    F: FnOnce(u32, u16) -> Pusher + Send + 'static,
{
    // Either route may be the one that ends up delivering, so both feed the one track.
    let track = Track::new(make_pusher);
    let callback = |track: Track| Box::new(move |samples: &[f32], rate: u32, channels: u16| track.push(samples, rate, channels)) as macos_tap::OnAudio;

    if macos_tap::available() {
        match follow::start(track.clone(), macos_tap::clock, move |track| macos_tap::start(callback(track)).map(|stop| Tap(Some(stop)))) {
            Ok(capture) => return Ok(capture),
            // Not fatal: ScreenCaptureKit may still work (for example, the person allowed that permission).
            Err(e) => log::warn!("system audio through a Core Audio tap failed, trying ScreenCaptureKit: {e}"),
        }
    }
    // ScreenCaptureKit is not tied to an output device, so there is nothing to follow.
    let stop = macos::start(callback(track))?;
    Ok(CaptureHandle::new(stop))
}

#[cfg(target_os = "macos")]
struct Tap(Option<macos_tap::StopFn>);

#[cfg(target_os = "macos")]
impl follow::Source for Tap {}

#[cfg(target_os = "macos")]
impl Drop for Tap {
    fn drop(&mut self) {
        if let Some(stop) = self.0.take() {
            stop();
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn start<F>(_make_pusher: F) -> Result<CaptureHandle, String>
where
    F: FnOnce(u32, u16) -> Pusher + Send + 'static,
{
    Err(support().reason)
}
