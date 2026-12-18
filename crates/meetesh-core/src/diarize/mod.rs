//! Speaker labels: who spoke when, and which transcript lines were whose.
//!
//! A diarizer turns a track of audio into *turns* (speaker, start, end). The turns are then laid over the
//! transcript: each line gets the speaker who talks most during it. Everything here is pure and tested without
//! a model; the model itself (`sortformer`) only produces the raw turns.
//!
//! Which track is labelled: when the other participants were recorded as their own track, only that track is
//! labelled (the microphone is you). With a microphone alone (a meeting in one room) the microphone is.
//! Speakers are numbered from 0 in order of first speech and shown as "Speaker 1", "Speaker 2", ...
//! A track with only one speaker gets no labels at all: "Speaker 1" on every line would only be noise.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::audio::{wav, TARGET_RATE};
use crate::{Error, Result, Source, TranscriptSegment};

#[cfg(has_parakeet)]
mod sortformer;
#[cfg(has_parakeet)]
pub use sortformer::SortformerDiarizer;

/// What the model can tell apart.
pub const MAX_SPEAKERS: usize = 8;

/// Turns closer than this (same speaker) are one turn.
const MERGE_GAP_MS: i64 = 400;
/// A "speaker" who talks for less than this in all is a false alarm (a cough, a keyboard) and is dropped.
const MIN_SPEAKER_MS: i64 = 2_000;
/// A transcript line with no turn over it takes the speaker of a turn this close.
const NEAREST_MS: i64 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Turn {
    /// 0-based, in order of first speech.
    pub speaker: u8,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// A turn as the model reports it: a speaker slot and sample positions at 16 kHz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawTurn {
    pub speaker: usize,
    pub start: u64,
    pub end: u64,
}

/// A model that is fed a track in pieces and keeps who-is-who between them.
pub trait PieceDiarizer {
    fn feed(&mut self, samples: &[f32]) -> Result<Vec<RawTurn>>;
    /// The end of the track: anything still held back.
    fn flush(&mut self) -> Result<Vec<RawTurn>>;
}

/// Diarize a recorded track (a folder of WAV segments), reading it a piece at a time so a three-hour meeting
/// does not have to fit in memory. `on_progress` gets 0..1.
pub fn diarize_track(d: &mut dyn PieceDiarizer, dir: &Path, cancel: &AtomicBool, mut on_progress: impl FnMut(f32)) -> Result<Vec<Turn>> {
    let total = (wav::duration_ms(dir)? * TARGET_RATE as u64 / 1000).max(1) as f32;
    let (mut raw, mut done) = (vec![], 0f32);
    for path in wav::list_segments(dir)? {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let samples = wav::read_segment(&path)?;
        // The model likes pieces of about ten seconds.
        for piece in samples.chunks(TARGET_RATE as usize * 10) {
            raw.extend(d.feed(piece)?);
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
        }
        done += samples.len() as f32;
        on_progress((done / total).min(0.99));
    }
    raw.extend(d.flush()?);
    on_progress(1.0);
    Ok(tidy(&raw))
}

/// Diarize a recorded track with the Sortformer model file at `model`. Says plainly when this build does not
/// have the engine (an Intel Mac, or a build made without it).
pub fn diarize_with_model(model: &Path, dir: &Path, cancel: &AtomicBool, on_progress: impl FnMut(f32)) -> Result<Vec<Turn>> {
    #[cfg(has_parakeet)]
    {
        let mut d = SortformerDiarizer::load(model)?;
        diarize_track(&mut d, dir, cancel, on_progress)
    }
    #[cfg(not(has_parakeet))]
    {
        let _ = (model, dir, cancel, on_progress);
        Err(Error::Other("This build of Meetesh cannot tell speakers apart (it needs ONNX Runtime, which Intel Macs do not have).".into()))
    }
}

/// Raw model output to final turns: sorted, same-speaker neighbours joined, false alarms dropped, speakers
/// numbered by first speech.
pub fn tidy(raw: &[RawTurn]) -> Vec<Turn> {
    let ms = |s: u64| (s * 1000 / TARGET_RATE as u64) as i64;
    let mut r: Vec<(usize, i64, i64)> = raw.iter().filter(|t| t.end > t.start).map(|t| (t.speaker, ms(t.start), ms(t.end))).collect();
    r.sort_by_key(|&(sp, s, e)| (sp, s, e));
    // join each speaker's neighbouring turns
    let mut joined: Vec<(usize, i64, i64)> = vec![];
    for (sp, s, e) in r {
        match joined.last_mut() {
            Some(last) if last.0 == sp && s - last.2 <= MERGE_GAP_MS => last.2 = last.2.max(e),
            _ => joined.push((sp, s, e)),
        }
    }
    // drop speakers with next to no speech
    let mut total = std::collections::HashMap::<usize, i64>::new();
    for &(sp, s, e) in &joined {
        *total.entry(sp).or_default() += e - s;
    }
    joined.retain(|&(sp, _, _)| total[&sp] >= MIN_SPEAKER_MS);
    joined.sort_by_key(|&(sp, s, e)| (s, e, sp));
    // number by first speech
    let mut order: Vec<usize> = vec![];
    for &(sp, _, _) in &joined {
        if !order.contains(&sp) {
            order.push(sp);
        }
    }
    joined
        .into_iter()
        .map(|(sp, s, e)| Turn { speaker: order.iter().position(|&o| o == sp).unwrap_or(0).min(MAX_SPEAKERS - 1) as u8, start_ms: s, end_ms: e })
        .collect()
}

/// The speaker of a transcript line: the one with the most speech inside it, else the one nearest (within a
/// second), else nobody.
pub fn speaker_for(start_ms: i64, end_ms: i64, turns: &[Turn]) -> Option<u8> {
    let mut by = [0i64; MAX_SPEAKERS];
    for t in turns {
        let o = end_ms.min(t.end_ms) - start_ms.max(t.start_ms);
        if o > 0 {
            by[t.speaker as usize] += o;
        }
    }
    if let Some((i, &best)) = by.iter().enumerate().max_by_key(|&(i, &v)| (v, std::cmp::Reverse(i))) {
        if best > 0 {
            return Some(i as u8);
        }
    }
    turns
        .iter()
        .map(|t| (if t.end_ms <= start_ms { start_ms - t.end_ms } else { t.start_ms - end_ms }, t.speaker))
        .filter(|&(gap, _)| gap <= NEAREST_MS)
        .min_by_key(|&(gap, sp)| (gap, sp))
        .map(|(_, sp)| sp)
}

/// Which track holds the voices to tell apart: the other participants when they were recorded, else the
/// microphone.
pub fn track_to_label(has_system_audio: bool) -> Source {
    if has_system_audio {
        Source::System
    } else {
        Source::Mic
    }
}

/// Speaker numbers for every transcript line, in the same order. Lines of the other track, and lines nobody
/// can be matched to, are `None`. If the labelled track has fewer than two speakers, nothing is labelled.
pub fn label_lines(segments: &[TranscriptSegment], track: Source, turns: &[Turn]) -> Vec<Option<u8>> {
    let mut out: Vec<Option<u8>> = segments.iter().map(|s| if s.source == track { speaker_for(s.start_ms, s.end_ms, turns) } else { None }).collect();
    let mut seen: Vec<u8> = out.iter().flatten().copied().collect();
    seen.sort_unstable();
    seen.dedup();
    if seen.len() < 2 {
        out.iter_mut().for_each(|l| *l = None);
    }
    out
}

/// The result of labelling several tracks at once (see [`label_tracks`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Labelled {
    /// Speaker number for every transcript line (in order); `None` where the line's track was not labelled.
    pub labels: Vec<Option<u8>>,
    /// For each input track, its turns with the speaker numbers of `labels` (empty if that track was not
    /// labelled). Use these to fingerprint voices, so a fingerprint carries the same number as the lines.
    pub turns: Vec<Vec<Turn>>,
}

/// Label the voices of more than one track in one numbering. Tracks are numbered in the order given (the
/// other participants first, then the microphone), so "Speaker 1" is never two different people. A track in
/// which fewer than two voices are found is left unlabelled (the microphone stays "You", the other side
/// "Others"). This is what lets two people who share one microphone be told apart even when the other
/// participants were recorded too.
pub fn label_tracks(segments: &[TranscriptSegment], tracks: &[(Source, Vec<Turn>)]) -> Labelled {
    let mut labels: Vec<Option<u8>> = vec![None; segments.len()];
    let mut out_turns = Vec::with_capacity(tracks.len());
    let mut offset: u8 = 0;
    for (track, turns) in tracks {
        let mine = label_lines(segments, *track, turns);
        if mine.iter().all(|l| l.is_none()) {
            out_turns.push(vec![]);
            continue;
        }
        for (slot, l) in labels.iter_mut().zip(&mine) {
            if let Some(n) = l {
                *slot = Some(n.saturating_add(offset));
            }
        }
        let used = turns.iter().map(|t| t.speaker).max().map_or(0, |m| m + 1);
        out_turns.push(turns.iter().map(|t| Turn { speaker: t.speaker.saturating_add(offset), ..*t }).collect());
        offset = offset.saturating_add(used);
    }
    Labelled { labels, turns: out_turns }
}

/// Which tracks to tell voices apart on, in numbering order: the other participants when they were
/// recorded, then always the microphone.
pub fn tracks_to_label(has_system_audio: bool) -> Vec<Source> {
    if has_system_audio {
        vec![Source::System, Source::Mic]
    } else {
        vec![Source::Mic]
    }
}

/// The name shown for a line: "You" for the microphone when the other participants are there too, the name the
/// person gave the speaker or else "Speaker N" when a speaker is known, "Others" for the other track, nothing
/// when there are no labels at all.
pub fn who(s: &TranscriptSegment, two_sided: bool) -> Option<String> {
    if let Some(n) = s.speaker {
        return Some(s.speaker_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("Speaker {}", n + 1)));
    }
    match (two_sided, s.source) {
        (false, _) => None,
        (true, Source::Mic) => Some("You".into()),
        (true, Source::System) => Some("Others".into()),
    }
}

#[cfg(test)]
mod tests;
