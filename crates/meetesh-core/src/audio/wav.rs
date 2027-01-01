//! Crash-safe audio storage: the recording is split into fixed-length WAV segments
//! (`seg-000001.wav`, ...). The open segment's header is refreshed about once per second,
//! so after a crash or power loss at most about a second of audio is unreadable (NFR-09).

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use hound::{SampleFormat, WavSpec, WavWriter};

use crate::audio::TARGET_RATE;
use crate::error::{Error, Result};

pub const SEGMENT_SECONDS: u64 = 5;
const FLUSH_EVERY_SAMPLES: u64 = TARGET_RATE as u64; // 1 s
const WAV_HEADER_BYTES: u64 = 44;

fn spec() -> WavSpec {
    WavSpec { channels: 1, sample_rate: TARGET_RATE, bits_per_sample: 16, sample_format: SampleFormat::Int }
}

fn hound_err(e: hound::Error) -> Error {
    match e {
        hound::Error::IoError(io) => Error::Io(io), // keeps the kind, so a full disk can be told from the rest
        e => Error::Other(format!("wav: {e}")),
    }
}

pub fn segment_path(dir: &Path, index: u32) -> PathBuf {
    dir.join(format!("seg-{index:06}.wav"))
}

pub struct SegmentWriter {
    dir: PathBuf,
    seg_samples: u64,
    index: u32,
    current: Option<WavWriter<BufWriter<File>>>,
    in_segment: u64,
    since_flush: u64,
    total: u64,
}

impl SegmentWriter {
    pub fn new(dir: impl Into<PathBuf>) -> Result<Self> {
        Self::with_segment_seconds(dir, SEGMENT_SECONDS)
    }

    pub fn with_segment_seconds(dir: impl Into<PathBuf>, secs: u64) -> Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        Ok(SegmentWriter {
            dir,
            seg_samples: secs * TARGET_RATE as u64,
            index: 0,
            current: None,
            in_segment: 0,
            since_flush: 0,
            total: 0,
        })
    }

    /// Carry on after segments already in `dir` (a meeting that is being continued): new files are
    /// numbered after the existing ones, which are left untouched.
    pub fn continuing(dir: impl Into<PathBuf>) -> Result<Self> {
        let mut w = Self::new(dir)?;
        w.index = list_segments(&w.dir)?
            .iter()
            .filter_map(|p| p.file_stem()?.to_str()?.strip_prefix("seg-")?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        Ok(w)
    }

    pub fn total_samples(&self) -> u64 {
        self.total
    }

    pub fn push(&mut self, samples: &[f32]) -> Result<()> {
        for &s in samples {
            if self.current.is_none() {
                self.index += 1;
                let w = WavWriter::create(segment_path(&self.dir, self.index), spec()).map_err(hound_err)?;
                self.current = Some(w);
                self.in_segment = 0;
            }
            let w = self.current.as_mut().unwrap();
            let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            w.write_sample(v).map_err(hound_err)?;
            self.in_segment += 1;
            self.since_flush += 1;
            self.total += 1;
            if self.in_segment >= self.seg_samples {
                self.current.take().unwrap().finalize().map_err(hound_err)?;
                self.in_segment = 0;
            } else if self.since_flush >= FLUSH_EVERY_SAMPLES {
                self.current.as_mut().unwrap().flush().map_err(hound_err)?;
                self.since_flush = 0;
            }
        }
        Ok(())
    }

    pub fn finish(&mut self) -> Result<u64> {
        if let Some(w) = self.current.take() {
            w.finalize().map_err(hound_err)?;
            self.in_segment = 0;
        }
        Ok(self.total)
    }

    /// After an error: close the segment that failed, keep what reached the disk of it, and take the rest off
    /// [`total_samples`](Self::total_samples). The next `push` starts a new segment.
    pub fn give_up_segment(&mut self) {
        drop(self.current.take()); // writes out what it still can
        let path = segment_path(&self.dir, self.index);
        let on_disk = fs::metadata(&path).map_or(0, |m| m.len().saturating_sub(WAV_HEADER_BYTES) / 2);
        if on_disk == 0 && self.index > 0 && fs::metadata(&path).is_ok() {
            let _ = fs::remove_file(&path); // no sound in it
        }
        self.total -= self.in_segment.saturating_sub(on_disk);
        self.in_segment = 0;
        self.since_flush = 0;
    }
}

/// Segment files in a recording directory, oldest first.
pub fn list_segments(dir: &Path) -> Result<Vec<PathBuf>> {
    if !dir.exists() {
        return Ok(vec![]);
    }
    let mut v: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("seg-") && n.ends_with(".wav"))
        })
        .collect();
    v.sort();
    Ok(v)
}

/// Duration from file sizes. Works even for a segment whose header was never finalized.
pub fn duration_ms(dir: &Path) -> Result<u64> {
    let mut samples = 0u64;
    for p in list_segments(dir)? {
        samples += fs::metadata(&p)?.len().saturating_sub(WAV_HEADER_BYTES) / 2;
    }
    Ok(samples * 1000 / TARGET_RATE as u64)
}

/// Read one segment as f32 samples. Tolerates a segment cut off by a crash.
pub fn read_segment(path: &Path) -> Result<Vec<f32>> {
    let bytes = fs::read(path)?;
    if (bytes.len() as u64) < WAV_HEADER_BYTES {
        return Ok(vec![]);
    }
    // Decode PCM straight from the data section; ignores a stale length field after a crash.
    Ok(bytes[WAV_HEADER_BYTES as usize..]
        .chunks_exact(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / i16::MAX as f32)
        .collect())
}

/// Merge all segments into one playable WAV file.
pub fn merge_segments(dir: &Path, out: &Path) -> Result<u64> {
    let mut w = WavWriter::create(out, spec()).map_err(hound_err)?;
    let mut n = 0u64;
    for p in list_segments(dir)? {
        for s in read_segment(&p)? {
            w.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).map_err(hound_err)?;
            n += 1;
        }
    }
    w.finalize().map_err(hound_err)?;
    Ok(n)
}

/// The samples from `start_ms` to `end_ms` of a recording (shorter if the recording ends first).
pub fn read_range(dir: &Path, start_ms: u64, end_ms: u64) -> Result<Vec<f32>> {
    let (start, end) = (start_ms * TARGET_RATE as u64 / 1000, end_ms * TARGET_RATE as u64 / 1000);
    let mut out = vec![];
    let mut at = 0u64;
    for p in list_segments(dir)? {
        let len = fs::metadata(&p)?.len().saturating_sub(WAV_HEADER_BYTES) / 2;
        if at < end && at + len > start {
            let data = read_segment(&p)?;
            let from = start.saturating_sub(at) as usize;
            let to = ((end - at) as usize).min(data.len());
            if from < to {
                out.extend_from_slice(&data[from..to]);
            }
        }
        at += len;
    }
    Ok(out)
}

/// Sound quieter than this counts as silence when a stretch is patched in (a frame that never arrived is exact zeros).
pub const PATCH_SILENCE_PEAK: f32 = 0.002;

fn write_segment_atomically(path: &Path, samples: &[f32]) -> Result<()> {
    let tmp = path.with_extension("wav.tmp");
    let mut w = WavWriter::create(&tmp, spec()).map_err(hound_err)?;
    for s in samples {
        w.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).map_err(hound_err)?;
    }
    w.finalize().map_err(hound_err)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Put `samples` into a finished recording at `start_ms` (phase 3b of the phone design: sound that reached the laptop
/// late). Refuses, changing nothing, when the stretch is not entirely inside the recording or when there is real sound
/// where it would go: it only fills silence. Each segment is rewritten as a new file and renamed over the old one, so
/// a crash leaves every segment either old or new, never half written.
pub fn patch_range(dir: &Path, start_ms: u64, samples: &[f32]) -> Result<()> {
    let start = start_ms * TARGET_RATE as u64 / 1000;
    let end = start + samples.len() as u64;
    // (path, first sample of this segment on the recording's clock, its samples)
    let mut touched: Vec<(PathBuf, u64, Vec<f32>)> = vec![];
    let mut at = 0u64;
    for p in list_segments(dir)? {
        let len = fs::metadata(&p)?.len().saturating_sub(WAV_HEADER_BYTES) / 2;
        if at < end && at + len > start {
            let data = read_segment(&p)?;
            touched.push((p, at, data));
        }
        at += len;
    }
    if end > at || samples.is_empty() {
        return Err(Error::Other("The stretch does not lie inside the recording.".into()));
    }
    let overlap = |seg_start: u64, seg_len: usize| {
        let from = start.max(seg_start) - seg_start;
        let to = end.min(seg_start + seg_len as u64) - seg_start;
        (from as usize, to as usize, (seg_start + from - start) as usize)
    };
    for (_, seg_start, data) in &touched {
        let (from, to, _) = overlap(*seg_start, data.len());
        if data[from..to].iter().any(|v| v.abs() > PATCH_SILENCE_PEAK) {
            return Err(Error::Other("There is sound where the stretch would go, so it was not put there.".into()));
        }
    }
    for (path, seg_start, mut data) in touched {
        let (from, to, src) = overlap(seg_start, data.len());
        data[from..to].copy_from_slice(&samples[src..src + (to - from)]);
        write_segment_atomically(&path, &data)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("meetesh-wav-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn tone(n: usize) -> Vec<f32> {
        (0..n).map(|i| (i as f32 * 0.05).sin() * 0.4).collect()
    }

    #[test]
    fn splits_into_segments_and_reads_back() {
        let dir = tmp("split");
        let mut w = SegmentWriter::with_segment_seconds(&dir, 1).unwrap();
        let input = tone(16_000 * 2 + 4_000); // 2.25 s
        w.push(&input).unwrap();
        w.finish().unwrap();
        let segs = list_segments(&dir).unwrap();
        assert_eq!(segs.len(), 3);
        let back: Vec<f32> = segs.iter().flat_map(|p| read_segment(p).unwrap()).collect();
        assert_eq!(back.len(), input.len());
        assert!(back.iter().zip(&input).all(|(a, b)| (a - b).abs() < 1e-3));
        assert_eq!(duration_ms(&dir).unwrap(), 2250);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn crash_loses_at_most_the_unflushed_tail() {
        let dir = tmp("crash");
        let mut w = SegmentWriter::with_segment_seconds(&dir, 5).unwrap();
        w.push(&tone(16_000 * 3 + 5_000)).unwrap(); // 3.3 s, then "crash": never finish()
        let flushed_floor = 3 * 16_000; // a flush happened at each full second
        let got: usize = list_segments(&dir).unwrap().iter().map(|p| read_segment(p).unwrap().len()).sum();
        assert!(got >= flushed_floor, "recovered {got} samples");
        std::mem::forget(w); // simulate no destructor running
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn merge_produces_valid_wav() {
        let dir = tmp("merge");
        let mut w = SegmentWriter::with_segment_seconds(&dir, 1).unwrap();
        w.push(&tone(16_000 + 800)).unwrap();
        w.finish().unwrap();
        let out = dir.join("all.wav");
        let n = merge_segments(&dir, &out).unwrap();
        assert_eq!(n, 16_800);
        let r = hound::WavReader::open(&out).unwrap();
        assert_eq!(r.spec().sample_rate, TARGET_RATE);
        assert_eq!(r.len(), 16_800);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_stretch_is_patched_into_silence_across_segments() {
        let dir = tmp("patch");
        let mut w = SegmentWriter::with_segment_seconds(&dir, 1).unwrap();
        let mut input = tone(16_000);
        input.extend(vec![0.0; 16_000 * 2]); // a gap of 2 s
        input.extend(tone(16_000));
        w.push(&input).unwrap();
        w.finish().unwrap();
        let patch = tone(16_000 + 8_000); // 1.5 s starting at 1.25 s: spans two segments
        patch_range(&dir, 1250, &patch).unwrap();
        let all: Vec<f32> = list_segments(&dir).unwrap().iter().flat_map(|p| read_segment(p).unwrap()).collect();
        assert_eq!(all.len(), input.len(), "length unchanged");
        let at = 20_000;
        assert!(all[at..at + patch.len()].iter().zip(&patch).all(|(a, b)| (a - b).abs() < 1e-3));
        assert!(all[16_000..at].iter().all(|v| *v == 0.0) && all[at + patch.len()..48_000].iter().all(|v| *v == 0.0));
        assert!(all[..16_000].iter().zip(&input).all(|(a, b)| (a - b).abs() < 1e-3), "what was there before is untouched");
        assert!(fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_stretch_is_refused_over_real_sound_or_outside_the_recording() {
        let dir = tmp("patch-refuse");
        let mut w = SegmentWriter::with_segment_seconds(&dir, 1).unwrap();
        let mut input = tone(16_000);
        input.extend(vec![0.0; 16_000]);
        w.push(&input).unwrap();
        w.finish().unwrap();
        let before: Vec<Vec<f32>> = list_segments(&dir).unwrap().iter().map(|p| read_segment(p).unwrap()).collect();
        assert!(patch_range(&dir, 500, &tone(16_000)).is_err(), "half of it would land on sound");
        assert!(patch_range(&dir, 1500, &tone(16_000)).is_err(), "runs past the end");
        assert!(patch_range(&dir, 1000, &[]).is_err());
        let after: Vec<Vec<f32>> = list_segments(&dir).unwrap().iter().map(|p| read_segment(p).unwrap()).collect();
        assert_eq!(before, after, "a refusal changes nothing");
        patch_range(&dir, 1000, &tone(16_000)).unwrap();
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_leftover_temporary_file_from_a_crash_is_ignored() {
        let dir = tmp("patch-crash");
        let mut w = SegmentWriter::with_segment_seconds(&dir, 1).unwrap();
        w.push(&vec![0.0; 16_000 * 2]).unwrap();
        w.finish().unwrap();
        fs::write(dir.join("seg-000001.wav.tmp"), b"half written").unwrap(); // died before the rename
        assert_eq!(list_segments(&dir).unwrap().len(), 2);
        assert_eq!(duration_ms(&dir).unwrap(), 2000);
        patch_range(&dir, 0, &tone(8_000)).unwrap();
        assert_eq!(duration_ms(&dir).unwrap(), 2000);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_time_range_is_read_across_segments() {
        let dir = tmp("range");
        let mut w = SegmentWriter::with_segment_seconds(&dir, 1).unwrap();
        let input = tone(16_000 * 3);
        w.push(&input).unwrap();
        w.finish().unwrap();
        let got = read_range(&dir, 750, 2250).unwrap();
        assert_eq!(got.len(), 24_000);
        assert!(got.iter().zip(&input[12_000..36_000]).all(|(a, b)| (a - b).abs() < 1e-3));
        assert_eq!(read_range(&dir, 2500, 9000).unwrap().len(), 8_000, "stops where the recording stops");
        assert!(read_range(&dir, 5000, 6000).unwrap().is_empty());
        fs::remove_dir_all(dir).ok();
    }
}
