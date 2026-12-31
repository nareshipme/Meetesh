//! Running a `Transcriber` over audio: chunk at pauses, transcribe each chunk, offset timestamps.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::asr::chunker::{Chunk, Chunker, ChunkerConfig};
use crate::asr::{is_noise_marker, Source, TranscriptSegment, Transcriber};
use crate::audio::wav;
use crate::{Error, Result};

/// Transcribe just a stretch of sound that belongs at `start_ms` on a meeting's clock (late audio from the phone,
/// phase 3b of the phone design): the lines come back with times on the meeting's clock.
pub fn transcribe_stretch(samples: &[f32], start_ms: i64, source: Source, t: &dyn Transcriber, cancel: &AtomicBool) -> Result<Vec<TranscriptSegment>> {
    let mut chunker = Chunker::new(ChunkerConfig::default());
    let mut chunks = chunker.push(samples);
    chunks.extend(chunker.flush());
    let mut out = vec![];
    for chunk in chunks {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        out.extend(transcribe_chunk_on(t, &chunk, source)?.into_iter().map(|mut s| {
            s.start_ms += start_ms;
            s.end_ms += start_ms;
            s
        }));
    }
    Ok(out)
}

/// The lines in `new` that a transcript does not have yet: a line is a repeat when one with the same words already
/// overlaps it in time (live captions sometimes caught the start of a gap).
pub fn lines_not_yet_in(existing: &[TranscriptSegment], new: Vec<TranscriptSegment>) -> Vec<TranscriptSegment> {
    let norm = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    new.into_iter()
        .filter(|n| !existing.iter().any(|e| e.source == n.source && e.start_ms < n.end_ms && n.start_ms < e.end_ms && norm(&e.text) == norm(&n.text)))
        .collect()
}

/// Transcribe one chunk of the microphone; returns segments with timestamps relative to the recording start.
pub fn transcribe_chunk(t: &dyn Transcriber, chunk: &Chunk) -> Result<Vec<TranscriptSegment>> {
    transcribe_chunk_on(t, chunk, Source::Mic)
}

/// Like `transcribe_chunk`, for any track: segments are tagged with its source. Every track runs on
/// the meeting clock (the capture layer pads a late-starting track with silence).
pub fn transcribe_chunk_on(t: &dyn Transcriber, chunk: &Chunk, source: Source) -> Result<Vec<TranscriptSegment>> {
    let offset = chunk.start_ms();
    Ok(t.transcribe(&chunk.samples)?
        .into_iter()
        .filter(|s| !is_noise_marker(&s.text))
        .map(|s| TranscriptSegment::new(s.start_ms + offset, s.end_ms + offset, s.text.trim()).from_source(source))
        .collect())
}

/// Transcribe a finished recording from its segment files.
///
/// `on_progress` gets 0.0..=1.0; `on_segments` gets each batch as it is produced. Returns
/// `Error::Cancelled` if `cancel` is set (segments already delivered stay delivered).
pub fn transcribe_recording(
    dir: &Path,
    t: &dyn Transcriber,
    cancel: &AtomicBool,
    on_progress: impl FnMut(f32),
    on_segments: impl FnMut(&[TranscriptSegment]),
) -> Result<Vec<TranscriptSegment>> {
    transcribe_recording_with(dir, t, ChunkerConfig::default(), cancel, on_progress, on_segments)
}

/// Like `transcribe_recording`, with explicit chunking/enhancement settings (used to compare them).
pub fn transcribe_recording_with(
    dir: &Path,
    t: &dyn Transcriber,
    cfg: ChunkerConfig,
    cancel: &AtomicBool,
    on_progress: impl FnMut(f32),
    on_segments: impl FnMut(&[TranscriptSegment]),
) -> Result<Vec<TranscriptSegment>> {
    transcribe_track(dir, Source::Mic, t, cfg, cancel, on_progress, on_segments)
}

/// Transcribe the segment files in `dir` as one track of a meeting (the microphone, or the
/// other participants' audio).
pub fn transcribe_track(
    dir: &Path,
    source: Source,
    t: &dyn Transcriber,
    cfg: ChunkerConfig,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(f32),
    mut on_segments: impl FnMut(&[TranscriptSegment]),
) -> Result<Vec<TranscriptSegment>> {
    let total = (wav::duration_ms(dir)? * crate::audio::TARGET_RATE as u64 / 1000).max(1) as f32;
    let mut chunker = Chunker::new(cfg);
    let mut all = vec![];
    let mut done = 0f32;

    let mut handle = |chunk: Chunk, all: &mut Vec<TranscriptSegment>| -> Result<()> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let segs = transcribe_chunk_on(t, &chunk, source)?;
        if !segs.is_empty() {
            on_segments(&segs);
            all.extend(segs);
        }
        Ok(())
    };

    for path in wav::list_segments(dir)? {
        let samples = wav::read_segment(&path)?;
        done += samples.len() as f32;
        for chunk in chunker.push(&samples) {
            handle(chunk, &mut all)?;
        }
        on_progress((done / total).min(1.0));
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
    }
    if let Some(chunk) = chunker.flush() {
        handle(chunk, &mut all)?;
    }
    on_progress(1.0);
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::wav::SegmentWriter;
    use std::sync::atomic::AtomicUsize;

    /// Says how many ms of audio it was given.
    struct Fake;
    impl Transcriber for Fake {
        fn model_id(&self) -> &str {
            "fake"
        }
        fn transcribe(&self, samples: &[f32]) -> Result<Vec<TranscriptSegment>> {
            let ms = (samples.len() / 16) as i64;
            Ok(vec![
                TranscriptSegment::new(0, ms, format!(" heard {ms} ms ")),
                TranscriptSegment::new(0, 1, "[BLANK_AUDIO]"),
            ])
        }
    }

    fn write_recording(name: &str, parts: &[(bool, usize)]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("meetesh-run-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut w = SegmentWriter::with_segment_seconds(&dir, 2).unwrap();
        for &(talk, ms) in parts {
            let s: Vec<f32> = (0..ms * 16).map(|i| if talk { (i as f32 * 0.3).sin() * 0.3 } else { 0.0 }).collect();
            w.push(&s).unwrap();
        }
        w.finish().unwrap();
        dir
    }

    #[test]
    fn a_stretch_is_transcribed_on_the_meetings_clock() {
        let samples: Vec<f32> = (0..16 * 1500).map(|i| (i as f32 * 0.3).sin() * 0.3).collect();
        let out = transcribe_stretch(&samples, 60_000, Source::Mic, &Fake, &AtomicBool::new(false)).unwrap();
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].start_ms >= 60_000 && out[0].end_ms > out[0].start_ms && out[0].text.starts_with("heard"));
        assert!(matches!(transcribe_stretch(&samples, 0, Source::Mic, &Fake, &AtomicBool::new(true)), Err(Error::Cancelled)));
    }

    #[test]
    fn lines_the_transcript_already_has_are_not_added_twice() {
        let have = vec![TranscriptSegment::new(1000, 3000, "Hello  there")];
        let new = vec![
            TranscriptSegment::new(1500, 3500, "hello there"), // same words, overlapping: a repeat
            TranscriptSegment::new(1500, 3500, "something else"),
            TranscriptSegment::new(9000, 10_000, "hello there"), // same words, far away: kept
            TranscriptSegment::new(1500, 3500, "hello there").from_source(Source::System), // other side: kept
        ];
        let kept = lines_not_yet_in(&have, new);
        assert_eq!(kept.iter().map(|s| (s.start_ms, s.text.as_str())).collect::<Vec<_>>(), vec![(1500, "something else"), (9000, "hello there"), (1500, "hello there")]);
    }

    #[test]
    fn transcribes_across_segment_files_with_offsets_and_progress() {
        let dir = write_recording("ok", &[(false, 500), (true, 1500), (false, 1000), (true, 1200), (false, 800)]);
        let mut progress = vec![];
        let mut batches = 0;
        let out = transcribe_recording(&dir, &Fake, &AtomicBool::new(false), |p| progress.push(p), |_| batches += 1).unwrap();
        assert_eq!(out.len(), 2, "noise markers dropped: {out:?}");
        assert!(out[0].text.starts_with("heard") && !out[0].text.starts_with(' '));
        assert!(out[1].start_ms > out[0].start_ms);
        assert!((out[1].start_ms - 3_000).abs() < 400, "offset {}", out[1].start_ms);
        assert_eq!(batches, 2);
        assert!(progress.windows(2).all(|w| w[0] <= w[1]) && *progress.last().unwrap() == 1.0);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn cancel_stops_early() {
        let dir = write_recording("cancel", &[(true, 1000), (false, 1000), (true, 1000), (false, 1000), (true, 1000), (false, 1000)]);
        let cancel = AtomicBool::new(false);
        let seen = AtomicUsize::new(0);
        let r = transcribe_recording(&dir, &Fake, &cancel, |_| {}, |_| {
            if seen.fetch_add(1, Ordering::Relaxed) == 0 {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert!(matches!(r, Err(Error::Cancelled)));
        assert_eq!(seen.load(Ordering::Relaxed), 1);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn silent_recording_gives_empty_transcript() {
        let dir = write_recording("silent", &[(false, 4_000)]);
        let out = transcribe_recording(&dir, &Fake, &AtomicBool::new(false), |_| {}, |_| {}).unwrap();
        assert!(out.is_empty());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_track_is_tagged_with_its_source() {
        let dir = write_recording("track", &[(false, 500), (true, 1500), (false, 800)]);
        let out = transcribe_track(&dir, Source::System, &Fake, ChunkerConfig::default(), &AtomicBool::new(false), |_| {}, |_| {}).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].source, Source::System);
        assert!(out[0].start_ms >= 300, "start {}", out[0].start_ms);
        std::fs::remove_dir_all(dir).ok();
    }
}
