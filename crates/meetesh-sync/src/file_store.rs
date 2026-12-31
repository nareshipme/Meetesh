//! The phone's own copy of what it heard, kept in files so an app restart or a long outage loses nothing.
//!
//! Frames are written in files of [`FRAMES_PER_FILE`] frames (five minutes), named by the number of their first
//! frame (`f-<first>.pcm`, 16 kHz 16-bit mono without a header). A file is deleted once the laptop confirms
//! everything in it (`release_below`), after [`MAX_AGE`], or, oldest first, when the folder grows past the byte budget.
//! The folder also remembers the listening session's name, so a restarted app carries on with the same numbering.

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use meetesh_core::sync::protocol::FRAME_SAMPLES;
use meetesh_core::sync::ranges::Ranges;

use crate::session::FrameStore;

/// Five minutes of half-second frames.
pub const FRAMES_PER_FILE: u32 = 600;
/// A copy nobody collected is deleted after a week.
pub const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
const FRAME_BYTES: u64 = FRAME_SAMPLES as u64 * 2;
/// About 2.8 GB: a day of continuous listening (design: phone-companion.md, phase 3).
pub const DEFAULT_BUDGET: u64 = 2_800_000_000;

/// Free space the phone's own copy never uses up, so the phone stays usable (photos, updates, the app itself).
pub const FREE_SPACE_RESERVE: u64 = 1_000_000_000;

/// How much room is left where `dir` lives, or `None` when that cannot be told.
fn free_space(dir: &Path) -> Option<u64> {
    fs4::available_space(dir).ok()
}

pub struct FileStore {
    dir: PathBuf,
    budget: u64,
    /// Free space as seen now; a test can stand in for the real answer.
    free: Box<dyn Fn(&Path) -> Option<u64> + Send>,
    /// The budget the free space allows, worked out when a new file starts (every five minutes of sound).
    limit: u64,
    limit_for_file: u32,
}

fn first_of(seq: u32) -> u32 {
    ((seq - 1) / FRAMES_PER_FILE) * FRAMES_PER_FILE + 1
}

impl FileStore {
    /// Open (or start) the copy in `dir`. Returns the store and the listening session's name: the saved one while
    /// frames are still kept, a new one when the folder is empty (numbering then starts again at 1, so the laptop must
    /// not mistake the new frames for old ones).
    pub fn open(dir: impl Into<PathBuf>, budget: u64, new_session: impl FnOnce() -> String) -> std::io::Result<(FileStore, String)> {
        let dir = dir.into();
        std::fs::create_dir_all(&dir)?;
        let mut store = FileStore { dir, budget, free: Box::new(free_space), limit: budget, limit_for_file: 0 };
        store.expire(SystemTime::now());
        let saved = std::fs::read_to_string(store.dir.join("session.txt")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let session = match saved {
            Some(s) if !store.files().is_empty() => s,
            _ => {
                let s = new_session();
                std::fs::write(store.dir.join("session.txt"), &s)?;
                s
            }
        };
        Ok((store, session))
    }

    /// Use another way to tell how much room is left (for tests).
    pub fn with_free_space(mut self, free: impl Fn(&Path) -> Option<u64> + Send + 'static) -> Self {
        self.free = Box::new(free);
        self
    }

    /// The most bytes the copy may use: the budget, and never so much that less than [`FREE_SPACE_RESERVE`] stays free.
    /// When the room cannot be told, the budget alone applies.
    fn limit_now(&mut self, seq: u32) -> u64 {
        let file = first_of(seq);
        if self.limit_for_file != file {
            self.limit_for_file = file;
            let used = self.bytes();
            self.limit = match (self.free)(&self.dir) {
                Some(free) => self.budget.min(used + free.saturating_sub(FREE_SPACE_RESERVE)),
                None => self.budget,
            };
        }
        self.limit
    }

    /// The files by first frame number, with their sizes.
    fn files(&self) -> BTreeMap<u32, u64> {
        let mut out = BTreeMap::new();
        if let Ok(rd) = std::fs::read_dir(&self.dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if let Some(n) = name.strip_prefix("f-").and_then(|r| r.strip_suffix(".pcm")).and_then(|n| n.parse::<u32>().ok()) {
                    out.insert(n, e.metadata().map(|m| m.len()).unwrap_or(0));
                }
            }
        }
        out
    }

    fn path(&self, first: u32) -> PathBuf {
        self.dir.join(format!("f-{first}.pcm"))
    }

    /// Delete files older than [`MAX_AGE`].
    pub fn expire(&mut self, now: SystemTime) {
        for first in self.files().keys().copied().collect::<Vec<_>>() {
            let old = std::fs::metadata(self.path(first)).and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok()).map(|a| a > MAX_AGE).unwrap_or(false);
            if old {
                let _ = std::fs::remove_file(self.path(first));
            }
        }
    }

    /// Bytes the copy uses now.
    pub fn bytes(&self) -> u64 {
        self.files().values().sum()
    }

    /// The folder this copy lives in.
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

impl FrameStore for FileStore {
    fn put(&mut self, seq: u32, samples: &[f32]) {
        if seq == 0 {
            return;
        }
        // Over the budget: the oldest file is given up (the laptop may not have it; the screen should say so).
        let limit = self.limit_now(seq);
        while self.bytes() + FRAME_BYTES > limit {
            let Some(oldest) = self.files().keys().next().copied() else { break };
            if oldest == first_of(seq) {
                break;
            }
            let _ = std::fs::remove_file(self.path(oldest));
        }
        let mut bytes = Vec::with_capacity(FRAME_BYTES as usize);
        for s in samples.iter().take(FRAME_SAMPLES) {
            bytes.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
        }
        bytes.resize(FRAME_BYTES as usize, 0); // a short frame is padded so every slot has the same size
        let first = first_of(seq);
        let result = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(self.path(first)).and_then(|mut f| {
            f.seek(SeekFrom::Start((seq - first) as u64 * FRAME_BYTES))?;
            f.write_all(&bytes)
        });
        if let Err(e) = result {
            eprintln!("phone: could not keep a frame: {e}");
        }
    }

    fn have(&self) -> Ranges {
        Ranges::from_pairs(self.files().into_iter().map(|(first, len)| (first, first + (len / FRAME_BYTES) as u32)))
    }

    fn get(&self, seq: u32) -> Option<Vec<f32>> {
        let first = first_of(seq.max(1));
        let mut f = std::fs::File::open(self.path(first)).ok()?;
        f.seek(SeekFrom::Start((seq - first) as u64 * FRAME_BYTES)).ok()?;
        let mut buf = vec![0u8; FRAME_BYTES as usize];
        f.read_exact(&mut buf).ok()?;
        Some(buf.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect())
    }

    fn release_below(&mut self, below: u32) {
        for (first, len) in self.files() {
            let end = first + (len / FRAME_BYTES) as u32; // one past the last stored frame
            // The whole file is confirmed (and nothing more will be added to a full one).
            if end <= below && (end - first >= FRAMES_PER_FILE || below >= first + FRAMES_PER_FILE) {
                let _ = std::fs::remove_file(self.path(first));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("meetesh-fs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    fn frame(v: f32) -> Vec<f32> {
        vec![v; FRAME_SAMPLES]
    }

    #[test]
    fn frames_are_kept_in_five_minute_files_and_read_back() {
        let d = tmp("keep");
        let (mut s, session) = FileStore::open(&d, DEFAULT_BUDGET, || "sess-a".into()).unwrap();
        assert_eq!(session, "sess-a");
        for n in 1..=605 {
            s.put(n, &frame(0.25));
        }
        assert_eq!(s.have().pairs(), &[(1, 606)], "two files, no gap between them");
        assert!((s.get(600).unwrap()[10] - 0.25).abs() < 0.001);
        assert!((s.get(601).unwrap()[10] - 0.25).abs() < 0.001);
        assert!(s.get(700).is_none());
        let names: Vec<_> = s.files().keys().copied().collect();
        assert_eq!(names, vec![1, 601]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_restart_keeps_the_session_while_frames_remain_and_starts_a_new_one_when_empty() {
        let d = tmp("restart");
        let (mut s, a) = FileStore::open(&d, DEFAULT_BUDGET, || "one".into()).unwrap();
        s.put(1, &frame(0.1));
        let (s2, b) = FileStore::open(&d, DEFAULT_BUDGET, || "two".into()).unwrap();
        assert_eq!((a.as_str(), b.as_str()), ("one", "one"), "frames are still kept: same session, numbering goes on");
        assert_eq!(s2.have().pairs(), &[(1, 2)]);
        drop(s2);
        let mut s3 = FileStore::open(&d, DEFAULT_BUDGET, || "x".into()).unwrap().0;
        s3.release_below(10_000);
        let (_, c) = FileStore::open(&d, DEFAULT_BUDGET, || "three".into()).unwrap();
        assert_eq!(c, "three", "nothing left: a new session, so new frame 1 is not taken for the old frame 1");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_files_the_laptop_has_fully_confirmed_are_deleted() {
        let d = tmp("release");
        let (mut s, _) = FileStore::open(&d, DEFAULT_BUDGET, || "s".into()).unwrap();
        for n in 1..=650 {
            s.put(n, &frame(0.1));
        }
        s.release_below(300);
        assert_eq!(s.have().pairs(), &[(1, 651)], "half a file confirmed: kept");
        s.release_below(601);
        assert_eq!(s.have().pairs(), &[(601, 651)], "the first file is entirely confirmed: deleted");
        s.release_below(651);
        assert_eq!(s.have().pairs(), &[(601, 651)], "a file still being written is kept");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_budget_gives_up_the_oldest_file_and_never_the_one_being_written() {
        let d = tmp("budget");
        let two_files = FRAME_BYTES * FRAMES_PER_FILE as u64 * 2;
        let (mut s, _) = FileStore::open(&d, two_files, || "s".into()).unwrap();
        for n in 1..=1800 {
            s.put(n, &frame(0.1));
        }
        let have = s.have();
        assert!(have.pairs().first().unwrap().0 > 1, "the oldest file went: {:?}", have.pairs());
        assert!(have.contains(1800), "the newest frame is kept");
        assert!(s.bytes() <= two_files);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn old_copies_expire() {
        let d = tmp("expire");
        let (mut s, _) = FileStore::open(&d, DEFAULT_BUDGET, || "s".into()).unwrap();
        s.put(1, &frame(0.1));
        s.expire(SystemTime::now() + Duration::from_secs(6 * 24 * 3600));
        assert!(!s.have().is_empty(), "six days: kept");
        s.expire(SystemTime::now() + Duration::from_secs(8 * 24 * 3600));
        assert!(s.have().is_empty(), "eight days: deleted");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A disk of `total` bytes with room for nothing but this folder: what is free shrinks as the copy grows.
    fn disk(total: u64) -> impl Fn(&Path) -> Option<u64> + Send + 'static {
        move |dir| {
            let used: u64 = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.metadata().unwrap().len()).sum();
            Some(total.saturating_sub(used))
        }
    }

    #[test]
    fn little_free_space_shrinks_the_copy_and_a_failed_check_changes_nothing() {
        let two_files = FRAME_BYTES * FRAMES_PER_FILE as u64 * 2;
        // room for two files beyond the reserve: the copy may hold about two files
        let d = tmp("free");
        let (s, _) = FileStore::open(&d, DEFAULT_BUDGET, || "s".into()).unwrap();
        let mut s = s.with_free_space(disk(FREE_SPACE_RESERVE + two_files));
        for n in 1..=1800 {
            s.put(n, &frame(0.1));
        }
        assert!(s.bytes() <= two_files + FRAME_BYTES * FRAMES_PER_FILE as u64, "kept {} bytes", s.bytes());
        assert!(s.have().contains(1800) && !s.have().contains(1), "the oldest went, the newest stays");
        let _ = std::fs::remove_dir_all(&d);
        // less free space than the reserve: only the file being written is kept
        let d = tmp("free-none");
        let (s, _) = FileStore::open(&d, DEFAULT_BUDGET, || "s".into()).unwrap();
        let mut s = s.with_free_space(disk(0));
        for n in 1..=1300 {
            s.put(n, &frame(0.1));
        }
        assert!(s.have().contains(1300) && s.bytes() <= 2 * FRAME_BYTES * FRAMES_PER_FILE as u64);
        let _ = std::fs::remove_dir_all(&d);
        // the room cannot be told: the budget alone applies, nothing is given up early
        let d = tmp("free-unknown");
        let (s, _) = FileStore::open(&d, DEFAULT_BUDGET, || "s".into()).unwrap();
        let mut s = s.with_free_space(|_| None);
        for n in 1..=1300 {
            s.put(n, &frame(0.1));
        }
        assert!(s.have().contains(1), "nothing given up");
        let _ = std::fs::remove_dir_all(&d);
    }
}
