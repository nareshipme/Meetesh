//! The laptop's copy of the audio a phone sends late (catching up after an outage).
//!
//! One raw file per phone and listening session (16 kHz, 16-bit mono, no header), where frame `n` lives at byte
//! `(n - 1) * FRAME_SAMPLES * 2`. Writing at a position makes a repeat harmless and lets frames arrive in any order;
//! the ledger (`phone_frames`) says which positions are real audio, the rest of the file is silence. A stretch can be
//! exported as a WAV file for the normal finished-recording pipeline.

use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::sync::protocol::{FRAME_SAMPLES, SAMPLE_RATE};
use crate::{Error, Result};

/// A phone must not make the laptop's disk fill: no frame beyond this number is stored (about 11 hours of audio).
pub const MAX_SEQ: u32 = 80_000;

pub struct SessionAudio {
    dir: PathBuf,
}

/// The session name comes from the phone: keep only letters, digits, `-` and `_`, so it can never name another path.
fn clean(session: &str) -> String {
    session.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(64).collect()
}

impl SessionAudio {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        SessionAudio { dir: dir.into() }
    }

    fn file(&self, device_id: i64, session: &str) -> Result<PathBuf> {
        let s = clean(session);
        if s.is_empty() {
            return Err(Error::Other("empty session name".into()));
        }
        Ok(self.dir.join(format!("{device_id}-{s}.pcm")))
    }

    /// Store frame `seq` (counting from 1). Samples beyond one frame are cut.
    pub fn put(&self, device_id: i64, session: &str, seq: u32, samples: &[f32]) -> Result<()> {
        if seq == 0 || seq > MAX_SEQ {
            return Err(Error::Other("frame number out of range".into()));
        }
        let path = self.file(device_id, session)?;
        std::fs::create_dir_all(&self.dir)?;
        let mut f = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(path)?;
        f.seek(SeekFrom::Start((seq as u64 - 1) * FRAME_SAMPLES as u64 * 2))?;
        let mut bytes = Vec::with_capacity(samples.len().min(FRAME_SAMPLES) * 2);
        for s in samples.iter().take(FRAME_SAMPLES) {
            bytes.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
        }
        f.write_all(&bytes)?;
        f.flush()?;
        Ok(())
    }

    /// The samples of frames `[from, to)` (silence where nothing was stored).
    pub fn read(&self, device_id: i64, session: &str, from: u32, to: u32) -> Result<Vec<f32>> {
        use std::io::Read;
        if from == 0 || to <= from {
            return Err(Error::Other("empty range".into()));
        }
        let mut src = std::fs::File::open(self.file(device_id, session)?)?;
        let len = src.metadata()?.len();
        let frame_bytes = FRAME_SAMPLES as u64 * 2;
        let mut out = Vec::with_capacity((to - from) as usize * FRAME_SAMPLES);
        let mut buf = vec![0u8; frame_bytes as usize];
        for n in from..to {
            let at = (n as u64 - 1) * frame_bytes;
            buf.iter_mut().for_each(|b| *b = 0);
            if at < len {
                src.seek(SeekFrom::Start(at))?;
                let want = frame_bytes.min(len - at) as usize;
                src.read_exact(&mut buf[..want])?;
            }
            out.extend(buf.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0));
        }
        Ok(out)
    }

    /// Write frames `[from, to)` as a WAV file at `out` (silence where nothing was stored). Returns the seconds written.
    pub fn export_wav(&self, device_id: i64, session: &str, from: u32, to: u32, out: &Path) -> Result<f32> {
        use std::io::Read;
        if from == 0 || to <= from {
            return Err(Error::Other("empty range".into()));
        }
        let mut src = std::fs::File::open(self.file(device_id, session)?)?;
        let len = src.metadata()?.len();
        let spec = hound::WavSpec { channels: 1, sample_rate: SAMPLE_RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(out, spec).map_err(|e| Error::Other(e.to_string()))?;
        let frame_bytes = FRAME_SAMPLES as u64 * 2;
        let mut buf = vec![0u8; frame_bytes as usize];
        for n in from..to {
            let at = (n as u64 - 1) * frame_bytes;
            buf.iter_mut().for_each(|b| *b = 0);
            if at < len {
                src.seek(SeekFrom::Start(at))?;
                let want = frame_bytes.min(len - at) as usize;
                src.read_exact(&mut buf[..want])?;
            }
            for c in buf.chunks_exact(2) {
                w.write_sample(i16::from_le_bytes([c[0], c[1]])).map_err(|e| Error::Other(e.to_string()))?;
            }
        }
        w.finalize().map_err(|e| Error::Other(e.to_string()))?;
        Ok((to - from) as f32 * 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("meetesh-sa-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn frames_land_at_their_position_in_any_order_and_a_repeat_changes_nothing() {
        let dir = tmp("pos");
        let sa = SessionAudio::new(&dir);
        sa.put(1, "s1", 3, &vec![0.5; FRAME_SAMPLES]).unwrap();
        sa.put(1, "s1", 2, &vec![-0.5; FRAME_SAMPLES]).unwrap();
        sa.put(1, "s1", 3, &vec![0.5; FRAME_SAMPLES]).unwrap(); // again
        let wav = dir.join("out.wav");
        let secs = sa.export_wav(1, "s1", 1, 5, &wav).unwrap();
        assert_eq!(secs, 2.0);
        let mut r = hound::WavReader::open(&wav).unwrap();
        let v: Vec<i16> = r.samples::<i16>().map(|s| s.unwrap()).collect();
        assert_eq!(v.len(), 4 * FRAME_SAMPLES);
        assert_eq!(v[0], 0, "frame 1 was never stored: silence");
        assert_eq!(v[FRAME_SAMPLES], -16384, "frame 2");
        assert_eq!(v[2 * FRAME_SAMPLES], 16384, "frame 3");
        assert_eq!(v[3 * FRAME_SAMPLES + 5], 0, "frame 4 is past the end of the file: silence");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_phone_cannot_name_another_path_or_make_a_huge_file() {
        let dir = tmp("safe");
        let sa = SessionAudio::new(&dir);
        sa.put(7, "../../etc/x", 1, &[0.1; 10]).unwrap();
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into()).collect();
        assert_eq!(names, vec!["7-etcx.pcm".to_string()], "only the safe characters are kept, inside the folder");
        assert!(sa.put(7, "///", 1, &[0.1]).is_err(), "nothing usable in the name");
        assert!(sa.put(7, "ok", 0, &[0.1]).is_err());
        assert!(sa.put(7, "ok", MAX_SEQ + 1, &[0.1]).is_err());
        assert!(sa.export_wav(7, "ok", 5, 5, &dir.join("x.wav")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn frames_can_be_read_back_as_samples() {
        let dir = tmp("read");
        let sa = SessionAudio::new(&dir);
        sa.put(1, "s1", 2, &vec![0.5; FRAME_SAMPLES]).unwrap();
        let v = sa.read(1, "s1", 1, 4).unwrap();
        assert_eq!(v.len(), 3 * FRAME_SAMPLES);
        assert!(v[..FRAME_SAMPLES].iter().all(|x| *x == 0.0) && v[2 * FRAME_SAMPLES..].iter().all(|x| *x == 0.0));
        assert!((v[FRAME_SAMPLES] - 0.5).abs() < 1e-3);
        assert!(sa.read(1, "s1", 3, 3).is_err());
    }
}
