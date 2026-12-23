//! Microphone capture with cpal (also the base for Windows system-audio loopback). Platform-specific, so it lives in the shell, not the core.
//! The cpal stream is built and owned by one dedicated thread (streams are not Send everywhere).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, SupportedStreamConfig};
use meetesh_core::audio::follow::{Follower, Step};
use meetesh_core::audio::Pusher;
use serde::Serialize;

#[derive(Serialize)]
pub struct InputDevice {
    pub name: String,
    pub is_default: bool,
}

pub fn list_input_devices() -> Result<Vec<InputDevice>, String> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.name().ok());
    let devices = host.input_devices().map_err(|e| e.to_string())?;
    Ok(devices
        .filter_map(|d| d.name().ok())
        .map(|name| InputDevice { is_default: default.as_deref() == Some(name.as_str()), name })
        .collect())
}

fn pick_device(name: Option<&str>) -> Result<Device, String> {
    let host = cpal::default_host();
    match name {
        Some(n) => host
            .input_devices()
            .map_err(|e| e.to_string())?
            .find(|d| d.name().ok().as_deref() == Some(n))
            .ok_or_else(|| format!("Microphone \"{n}\" not found")),
        None => host.default_input_device().ok_or_else(|| "No microphone found".to_string()),
    }
}

/// The name under which a connected phone appears in the list of microphones.
pub const PHONE_DEVICE: &str = "Meetesh phone (over Wi-Fi)";

/// Use the paired phone as the microphone: what it sends goes to the recording as if it were captured here. The
/// phone sends 16 kHz mono, so the pusher is made for that. Stopping lets go of the phone's audio.
pub fn start_phone<F>(phone: std::sync::Arc<meetesh_sync::Service>, make_pusher: F) -> Result<CaptureHandle, String>
where
    F: FnOnce(u32, u16) -> Pusher + Send + 'static,
{
    if !phone.any_connected() {
        return Err("No phone is connected. Open the Meetesh phone app on the same Wi-Fi (Settings > Phone shows how to pair it).".into());
    }
    let pusher = std::sync::Mutex::new(make_pusher(16_000, 1));
    phone.set_audio_sink(Some(std::sync::Arc::new(move |samples: &[f32]| pusher.lock().unwrap().push_interleaved(samples))));
    Ok(CaptureHandle::new(move || phone.set_audio_sink(None)))
}

/// A running capture. Dropping it without calling `stop` leaves the capture running.
pub struct CaptureHandle {
    stop: Box<dyn FnOnce() + Send>,
}

impl CaptureHandle {
    pub fn new(stop: impl FnOnce() + Send + 'static) -> Self {
        CaptureHandle { stop: Box::new(stop) }
    }

    /// Stops the stream and waits for the capture to wind down.
    pub fn stop(self) {
        (self.stop)()
    }
}

/// How often the open microphone is compared with what the system says.
const CHECK_EVERY: Duration = Duration::from_secs(1);

/// The microphone changed while capturing (or the picked one was not there at the start).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MicChange {
    /// This one is heard from now on.
    Now(String),
    /// The microphone is gone and no other could be opened yet. It is tried again every second.
    Gone,
}

/// Start capturing from the microphone `device_name` (or the default input). `make_pusher` is
/// called with the device's native sample rate and channel count. Returns once the stream is
/// running, or the reason it could not start (no device, permission denied, ...).
///
/// The capture follows the system: without a `device_name` it moves to a new default microphone, and a
/// microphone that disappears is replaced by the default one. `on_change` hears about it (on the capture thread).
pub fn start_capture<F, C>(device_name: Option<String>, make_pusher: F, on_change: C) -> Result<CaptureHandle, String>
where
    F: FnOnce(u32, u16) -> Pusher + Send + 'static,
    C: Fn(MicChange) + Send + 'static,
{
    run_on_thread("microphone", move |ready, stop| {
        let picked = device_name.is_some();
        let mut follower = Follower::new(device_name);
        let mut make = Some(make_pusher);
        let mut pusher: Option<Arc<Mutex<Pusher>>> = None;
        let mut open = |follower: &mut Follower| {
            open_mic(follower, |rate, ch| match (&pusher, make.take()) {
                (Some(p), _) => {
                    p.lock().unwrap().switch_source(rate, ch);
                    p.clone()
                }
                (None, Some(make)) => pusher.insert(Arc::new(Mutex::new(make(rate, ch)))).clone(),
                (None, None) => unreachable!("the pusher is kept once it is made"),
            })
        };

        let (first, name, sink) = match open(&mut follower) {
            Ok(m) => m,
            Err(e) => {
                let _ = ready.send(Err(e));
                return;
            }
        };
        let mut mic = Some(first);
        let mut last = name.clone();
        let _ = ready.send(Ok(()));
        if picked && follower.wanted().is_none() {
            log::warn!("the chosen microphone is not connected: using the default one");
            on_change(MicChange::Now(name));
        }
        let mut told_gone = false;

        while let Err(RecvTimeoutError::Timeout) = stop.recv_timeout(CHECK_EVERY) {
            let (delivered, failed) = mic.as_ref().map(|m| m.take_state()).unwrap_or((false, false));
            let step = follower.tick(default_input_name().as_deref(), delivered, failed);
            if step == Step::Keep {
                continue;
            }
            if let Some(old) = mic.take() {
                log::info!("opening the microphone again ({step:?})");
                old.close(); // before the pusher is touched: the old callback must be over
            }
            sink.lock().unwrap().pad_to_now(); // the recording's clock goes on without a microphone
            match open(&mut follower) {
                Ok((m, name, _)) => {
                    mic = Some(m);
                    if told_gone || name != last {
                        on_change(MicChange::Now(name.clone()));
                    }
                    told_gone = false;
                    last = name;
                }
                Err(e) => {
                    if !told_gone {
                        log::warn!("no microphone to record from: {e}");
                        on_change(MicChange::Gone);
                        told_gone = true;
                    }
                }
            }
        }
        if let Some(m) = mic {
            m.close();
        }
    })
}

fn default_input_name() -> Option<String> {
    cpal::default_host().default_input_device().and_then(|d| d.name().ok())
}

type OpenedMic = (OpenStream, String, Arc<Mutex<Pusher>>);

/// Open the microphone `follower` wants, or the default one when that is not possible.
fn open_mic(follower: &mut Follower, mut sink: impl FnMut(u32, u16) -> Arc<Mutex<Pusher>>) -> Result<OpenedMic, String> {
    let mut open = |name: Option<&str>| -> Result<OpenedMic, String> {
        let device = pick_device(name)?;
        let config = device.default_input_config().map_err(|e| format!("Microphone unavailable: {e}"))?;
        let name = device.name().unwrap_or_else(|_| "Default microphone".into());
        let sink = sink(config.sample_rate().0, config.channels());
        let to = sink.clone();
        let stream = open_stream("microphone", &device, config, move |samples| to.lock().unwrap().push_interleaved(samples))?;
        Ok((stream, name, sink))
    };
    let opened = match open(follower.wanted()) {
        Err(e) if follower.wanted().is_some() => {
            log::warn!("{e}");
            follower.use_default();
            open(None)?
        }
        other => other?,
    };
    follower.opened(opened.1.clone());
    Ok(opened)
}

/// Capture through cpal from whatever device `select` returns, and stay on it. The stream is built and owned by
/// one dedicated thread (streams are not Send everywhere). `what` names the source in errors.
#[cfg(target_os = "windows")]
pub fn start_cpal<S, F>(what: &'static str, select: S, make_pusher: F) -> Result<CaptureHandle, String>
where
    S: FnOnce() -> Result<(Device, SupportedStreamConfig), String> + Send + 'static,
    F: FnOnce(u32, u16) -> Pusher + Send + 'static,
{
    run_on_thread(what, move |ready, stop| {
        let built = select().and_then(|(device, config)| {
            let mut pusher = make_pusher(config.sample_rate().0, config.channels());
            open_stream(what, &device, config, move |samples| pusher.push_interleaved(samples))
        });
        match built {
            Ok(stream) => {
                let _ = ready.send(Ok(()));
                let _ = stop.recv(); // keep the stream alive until stop
                stream.close();
            }
            Err(e) => {
                let _ = ready.send(Err(e));
            }
        }
    })
}

/// A running stream, and what its callbacks noticed.
struct OpenStream {
    stream: cpal::Stream,
    delivered: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
}

impl OpenStream {
    /// Whether audio arrived since the last call, and whether the system said the device is gone.
    fn take_state(&self) -> (bool, bool) {
        (self.delivered.swap(false, Ordering::Relaxed), self.failed.load(Ordering::Relaxed))
    }

    /// Dropping is not enough: on macOS cpal keeps a stream on a device picked by name alive (its disconnect
    /// listener holds a copy), so it would go on delivering, with the microphone indicator on.
    fn close(self) {
        if let Err(e) = self.stream.pause() {
            log::warn!("could not stop an audio stream: {e}");
        }
    }
}

fn open_stream(
    what: &'static str,
    device: &Device,
    config: SupportedStreamConfig,
    mut push: impl FnMut(&[f32]) + Send + 'static,
) -> Result<OpenStream, String> {
    let (delivered, failed) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (heard, gone) = (delivered.clone(), failed.clone());
    let mut push = move |samples: &[f32]| {
        heard.store(true, Ordering::Relaxed);
        push(samples)
    };
    let err_fn = move |e| {
        log::error!("{what} stream error: {e}");
        // Other errors (a buffer that came late, for example) do not end the stream.
        if matches!(e, cpal::StreamError::DeviceNotAvailable) {
            gone.store(true, Ordering::Relaxed);
        }
    };
    let format = config.sample_format();
    let cfg = config.into();
    let stream = match format {
        SampleFormat::F32 => device.build_input_stream(&cfg, move |data: &[f32], _| push(data), err_fn, None),
        SampleFormat::I16 => device.build_input_stream(
            &cfg,
            move |data: &[i16], _| {
                let v: Vec<f32> = data.iter().map(|s| *s as f32 / i16::MAX as f32).collect();
                push(&v)
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            &cfg,
            move |data: &[u16], _| {
                let v: Vec<f32> = data.iter().map(|s| (*s as f32 - 32768.0) / 32768.0).collect();
                push(&v)
            },
            err_fn,
            None,
        ),
        other => return Err(format!("Unsupported sample format {other:?}")),
    }
    .map_err(|e| format!("Could not open the {what}: {e}"))?;
    let open = OpenStream { stream, delivered, failed };
    if let Err(e) = open.stream.play() {
        open.close();
        return Err(format!("Could not start the {what}: {e}"));
    }
    Ok(open)
}

/// Run a capture on its own thread. `body` reports through the first channel whether it started, and returns when
/// the second one says stop.
fn run_on_thread<B>(what: &'static str, body: B) -> Result<CaptureHandle, String>
where
    B: FnOnce(std::sync::mpsc::Sender<Result<(), String>>, std::sync::mpsc::Receiver<()>) + Send + 'static,
{
    let (stop_tx, stop_rx) = channel::<()>();
    let (ready_tx, ready_rx) = channel::<Result<(), String>>();
    let join = std::thread::Builder::new()
        .name(format!("meetesh-capture-{what}"))
        .spawn(move || body(ready_tx, stop_rx))
        .map_err(|e| e.to_string())?;
    match ready_rx.recv() {
        Ok(Ok(())) => Ok(CaptureHandle::new(move || {
            let _ = stop_tx.send(());
            let _ = join.join();
        })),
        Ok(Err(e)) => {
            let _ = join.join();
            Err(e)
        }
        Err(_) => Err("Audio thread failed to start".into()),
    }
}
