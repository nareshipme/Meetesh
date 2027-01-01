//! Ready-made sinks: disk writer and level meter.

use std::path::PathBuf;

use crate::audio::pipeline::FrameSink;
use crate::audio::wav::SegmentWriter;
use crate::audio::TARGET_RATE;
use crate::{Error, Result};

/// How long after a failed write the next one is tried.
const RETRY_AFTER_SAMPLES: u64 = 5 * TARGET_RATE as u64;

/// Writes the recording to segmented WAV files. When a write fails (the disk is full, or was taken away) it says so
/// and tries again every few seconds. Once writing works again, silence stands in for what was lost, so what is said
/// afterwards keeps its place in time.
pub struct WavSink {
    writer: SegmentWriter,
    /// Samples handed to this sink, saved or not. What is missing is this minus what the writer holds.
    received: u64,
    /// While writing fails: `received` at the last try.
    failed_at: Option<u64>,
    on_problem: Option<Box<dyn Fn(Option<&Error>) + Send>>,
}

impl WavSink {
    pub fn new(dir: impl Into<PathBuf>) -> Result<Self> {
        Ok(Self::with(SegmentWriter::new(dir)?))
    }

    /// Append to the audio already in `dir` instead of starting at the first segment.
    pub fn continuing(dir: impl Into<PathBuf>) -> Result<Self> {
        Ok(Self::with(SegmentWriter::continuing(dir)?))
    }

    fn with(writer: SegmentWriter) -> Self {
        WavSink { writer, received: 0, failed_at: None, on_problem: None }
    }

    /// `f` is called with the error when sound stops being saved, and with nothing when it is saved again.
    pub fn on_problem(mut self, f: impl Fn(Option<&Error>) + Send + 'static) -> Self {
        self.on_problem = Some(Box::new(f));
        self
    }

    fn missing(&self) -> u64 {
        self.received - self.writer.total_samples()
    }

    /// Silence for what was lost.
    fn fill(&mut self) -> Result<()> {
        let second = [0.0; TARGET_RATE as usize];
        while self.missing() > 0 {
            let n = self.missing().min(second.len() as u64) as usize;
            self.writer.push(&second[..n])?;
        }
        Ok(())
    }

    fn failed(&mut self, e: &Error) {
        self.writer.give_up_segment();
        if self.failed_at.replace(self.received).is_none() {
            if let Some(f) = &self.on_problem {
                f(Some(e));
            }
        }
    }
}

impl FrameSink for WavSink {
    fn on_samples(&mut self, samples: &[f32], _start: u64) -> Result<()> {
        if self.failed_at.is_some_and(|at| self.received - at < RETRY_AFTER_SAMPLES) {
            self.received += samples.len() as u64;
            return Ok(());
        }
        let written = self.fill().and_then(|()| self.writer.push(samples));
        self.received += samples.len() as u64;
        match written {
            Ok(()) => {
                if self.failed_at.take().is_some() {
                    if let Some(f) = &self.on_problem {
                        f(None);
                    }
                }
            }
            Err(e) => self.failed(&e),
        }
        Ok(()) // never an error: the session would stop calling this sink for good
    }

    fn finish(&mut self) -> Result<()> {
        if let Err(e) = self.fill().and_then(|()| self.writer.finish().map(|_| ())) {
            self.failed(&e);
            let secs = self.missing() as f64 / TARGET_RATE as f64;
            return Err(Error::Other(format!("the last {secs:.1} s of sound could not be saved: {e}")));
        }
        Ok(())
    }
}

/// Calls `on_level` about 10 times per second with an RMS level in 0.0 ..= 1.0.
pub struct LevelSink {
    on_level: Box<dyn Fn(f32) + Send>,
    window: usize,
    sum_sq: f64,
    n: usize,
}

impl LevelSink {
    pub fn new(on_level: impl Fn(f32) + Send + 'static) -> Self {
        LevelSink { on_level: Box::new(on_level), window: (TARGET_RATE / 10) as usize, sum_sq: 0.0, n: 0 }
    }
}

impl FrameSink for LevelSink {
    fn on_samples(&mut self, samples: &[f32], _start: u64) -> Result<()> {
        for &s in samples {
            self.sum_sq += (s as f64) * (s as f64);
            self.n += 1;
            if self.n >= self.window {
                let rms = (self.sum_sq / self.n as f64).sqrt() as f32;
                (self.on_level)(rms.clamp(0.0, 1.0));
                self.sum_sq = 0.0;
                self.n = 0;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use parking_lot::Mutex;

    #[test]
    fn level_reports_ten_times_a_second() {
        let levels = Arc::new(Mutex::new(vec![]));
        let l = levels.clone();
        let mut sink = LevelSink::new(move |v| l.lock().push(v));
        sink.on_samples(&vec![0.5; 16_000], 0).unwrap();
        let v = levels.lock();
        assert_eq!(v.len(), 10);
        assert!(v.iter().all(|x| (x - 0.5).abs() < 1e-4));
    }

    #[test]
    fn a_failed_write_is_reported_and_saving_carries_on_in_its_place() {
        let dir = std::env::temp_dir().join(format!("meetesh-sink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let told = Arc::new(Mutex::new(vec![]));
        let t = told.clone();
        let mut sink = WavSink::new(&dir).unwrap().on_problem(move |e| t.lock().push(e.is_some()));
        let second = |v: f32| vec![v; TARGET_RATE as usize];
        let send = |sink: &mut WavSink, v: f32, secs: u32| (0..secs).for_each(|_| sink.on_samples(&second(v), 0).unwrap());

        send(&mut sink, 0.5, 5); // exactly one segment, so no file is open when the folder goes
        let away = dir.with_extension("away");
        let _ = std::fs::remove_dir_all(&away);
        std::fs::rename(&dir, &away).unwrap();
        send(&mut sink, 0.5, 3);
        assert_eq!(*told.lock(), [true], "told once, not at every frame");
        std::fs::rename(&away, &dir).unwrap();
        send(&mut sink, 0.25, 7);
        sink.finish().unwrap();
        assert_eq!(*told.lock(), [true, false]);

        let all = crate::audio::wav::read_range(&dir, 0, 60_000).unwrap();
        assert_eq!(all.len(), 15 * TARGET_RATE as usize, "the recording is as long as it lasted");
        let at = |ms: usize| all[ms * TARGET_RATE as usize / 1000];
        assert!((at(4_900) - 0.5).abs() < 0.01 && at(5_100) == 0.0);
        assert!((at(14_900) - 0.25).abs() < 0.01, "what came later is at its own time");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// On a really full disk. Linux, as root: `mount -t tmpfs -o size=2m tmpfs DIR`, then
    /// `MEETESH_TEST_SMALL_DISK=DIR cargo test -p meetesh-core --lib full_disk -- --ignored`.
    #[test]
    #[ignore = "needs a small disk to fill"]
    fn a_full_disk_loses_only_the_time_it_was_full() {
        let root = PathBuf::from(std::env::var("MEETESH_TEST_SMALL_DISK").unwrap());
        let (dir, filler) = (root.join("audio"), root.join("filler"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::write(&filler, vec![1u8; 1_000_000]).unwrap();
        let told = Arc::new(Mutex::new(vec![]));
        let t = told.clone();
        let mut sink = WavSink::new(&dir).unwrap().on_problem(move |e| t.lock().push(e.map(|e| matches!(e, Error::Io(io) if io.kind() == std::io::ErrorKind::StorageFull))));
        let frame = vec![0.5; 160];
        let mut frames = 0;
        while told.lock().is_empty() {
            sink.on_samples(&frame, 0).unwrap();
            frames += 1;
            assert!(frames < 10_000, "the disk never filled");
        }
        assert_eq!(*told.lock(), [Some(true)]);
        let full_at = frames;
        for _ in 0..300 {
            sink.on_samples(&frame, 0).unwrap();
        }
        std::fs::remove_file(&filler).unwrap();
        for _ in 0..1000 {
            sink.on_samples(&frame, 0).unwrap();
        }
        frames += 1300;
        sink.finish().unwrap();
        assert_eq!(*told.lock(), [Some(true), None]);
        let all = crate::audio::wav::read_range(&dir, 0, 600_000).unwrap();
        assert_eq!(all.len(), frames * 160);
        let silent = all.iter().filter(|s| **s == 0.0).count() as f32 / TARGET_RATE as f32;
        println!("full after {:.1} s; {silent:.1} s lost", full_at as f32 / 100.0);
        assert!((4.0..7.0).contains(&silent), "{silent} s lost");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn silence_is_zero() {
        let levels = Arc::new(Mutex::new(vec![]));
        let l = levels.clone();
        let mut sink = LevelSink::new(move |v| l.lock().push(v));
        sink.on_samples(&vec![0.0; 3200], 0).unwrap();
        assert!(levels.lock().iter().all(|x| *x == 0.0));
    }
}
