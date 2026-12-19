//! The phone's microphone: opened while listening, closed when paused (so the system's microphone indicator goes off).
//! The stream lives on its own thread (streams are not Send everywhere).

use std::sync::mpsc::channel;
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use meetesh_core::audio::Resampler;

pub struct Mic {
    stop: std::sync::mpsc::Sender<()>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Mic {
    /// Start listening; `on_audio` gets 16 kHz mono samples.
    pub fn start(on_audio: Arc<dyn Fn(&[f32]) + Send + Sync>) -> Result<Mic, String> {
        let (stop_tx, stop_rx) = channel::<()>();
        let (ready_tx, ready_rx) = channel::<Result<(), String>>();
        let join = std::thread::Builder::new()
            .name("meetesh-phone-mic".into())
            .spawn(move || {
                let built = (|| -> Result<cpal::Stream, String> {
                    let device = cpal::default_host().default_input_device().ok_or("No microphone found")?;
                    let config = device.default_input_config().map_err(|e| format!("Microphone unavailable: {e}"))?;
                    let (rate, channels, format) = (config.sample_rate().0, config.channels(), config.sample_format());
                    let mut resampler = Resampler::new(rate, channels);
                    let mut out: Vec<f32> = Vec::new();
                    let err_fn = |e| log::error!("microphone stream error: {e}");
                    let cfg = config.into();
                    let mut push = move |data: &[f32]| {
                        out.clear();
                        resampler.process(data, &mut out);
                        if !out.is_empty() {
                            on_audio(&out);
                        }
                    };
                    let stream = match format {
                        SampleFormat::F32 => device.build_input_stream(&cfg, move |d: &[f32], _| push(d), err_fn, None),
                        SampleFormat::I16 => device.build_input_stream(
                            &cfg,
                            move |d: &[i16], _| push(&d.iter().map(|s| *s as f32 / i16::MAX as f32).collect::<Vec<f32>>()),
                            err_fn,
                            None,
                        ),
                        other => return Err(format!("Unsupported sample format {other:?}")),
                    }
                    .map_err(|e| format!("Could not open the microphone: {e}"))?;
                    stream.play().map_err(|e| format!("Could not start the microphone: {e}"))?;
                    Ok(stream)
                })();
                match built {
                    Ok(stream) => {
                        let _ = ready_tx.send(Ok(()));
                        let _ = stop_rx.recv();
                        drop(stream);
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Mic { stop: stop_tx, join: Some(join) }),
            Ok(Err(e)) => {
                let _ = join.join();
                Err(e)
            }
            Err(_) => Err("The microphone thread failed to start".into()),
        }
    }

    pub fn stop(mut self) {
        let _ = self.stop.send(());
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
