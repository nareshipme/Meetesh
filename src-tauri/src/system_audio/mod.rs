//! Capturing what the computer plays (the other participants on a call), as a second track.
//!
//! - Windows: WASAPI loopback of the default output device, through cpal.
//! - macOS 14.4+: a Core Audio tap (`macos_tap`), audio only, permission "System Audio Recording Only".
//! - macOS 13 to 14.3, or if the tap cannot start: ScreenCaptureKit (`macos`), audio only, permission
//!   "Screen & System Audio Recording".
//! - Linux: not supported yet (PulseAudio/PipeWire monitor capture is planned).
//!
//! Everything here is platform-specific, so it lives in the shell. The core only sees a `Pusher`.

#[cfg(any(test, target_os = "macos"))]
mod interleave;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod macos_tap;

use meetesh_core::audio::Pusher;
use serde::Serialize;

use crate::capture::CaptureHandle;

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
#[cfg(target_os = "windows")]
pub fn start<F>(make_pusher: F) -> Result<CaptureHandle, String>
where
    F: FnOnce(u32, u16) -> Pusher + Send + 'static,
{
    use cpal::traits::{DeviceTrait, HostTrait};
    // Building an *input* stream on the default *output* device is how cpal asks WASAPI for loopback.
    crate::capture::start_cpal(
        "system audio",
        || {
            let device = cpal::default_host()
                .default_output_device()
                .ok_or_else(|| "No speakers or headphones found to capture".to_string())?;
            let config = device
                .default_output_config()
                .map_err(|e| format!("System audio unavailable: {e}"))?;
            Ok((device, config))
        },
        make_pusher,
    )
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
    use std::sync::{Arc, Mutex};
    // The audio format is only known once the first buffer arrives, so the pusher is made then. Either route
    // may be the one that ends up delivering, so both callbacks share the one maker.
    let maker = Arc::new(Mutex::new(Some(make_pusher)));
    let callback = || {
        let maker = maker.clone();
        let mut pusher: Option<Pusher> = None;
        Box::new(move |samples: &[f32], rate: u32, channels: u16| {
            if pusher.is_none() {
                if let Some(make) = maker.lock().ok().and_then(|mut m| m.take()) {
                    pusher = Some(make(rate, channels));
                }
            }
            if let Some(p) = pusher.as_mut() {
                p.push_interleaved(samples);
            }
        }) as Box<dyn FnMut(&[f32], u32, u16) + Send>
    };

    if macos_tap::available() {
        match macos_tap::start(callback()) {
            Ok(stop) => return Ok(CaptureHandle::new(stop)),
            // Not fatal: ScreenCaptureKit may still work (for example, the person allowed that permission).
            Err(e) => log::warn!("system audio through a Core Audio tap failed, trying ScreenCaptureKit: {e}"),
        }
    }
    let stop = macos::start(callback())?;
    Ok(CaptureHandle::new(stop))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn start<F>(_make_pusher: F) -> Result<CaptureHandle, String>
where
    F: FnOnce(u32, u16) -> Pusher + Send + 'static,
{
    Err(support().reason)
}
