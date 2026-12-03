//! Remembering voices across meetings ("People").
//!
//! A speaker model (WeSpeaker ResNet34, 25 MB, on ONNX Runtime like the other models) turns a few seconds of
//! someone's speech into 256 numbers, a voice fingerprint. The same person gives similar fingerprints; different
//! people give different ones. After a meeting's speakers have been told apart (`diarize`), each speaker's turns
//! are turned into one fingerprint, which is compared with the fingerprints of the people the person has
//! chosen to remember. A close match is only ever a *suggestion* ("Speaker 2 sounds like Priya"): nothing is
//! named or remembered without the person confirming.
//!
//! Everything here is pure (or reads local files) and is tested without the model, with a stand-in embedder;
//! the model itself is `wespeaker`, and its real accuracy is measured in `docs/bench/people`.

pub mod fbank;

#[cfg(has_parakeet)]
mod wespeaker;
#[cfg(has_parakeet)]
pub use wespeaker::SpeakerEmbedder;

use std::collections::BTreeMap;
use std::path::Path;

use crate::audio::{wav, TARGET_RATE};
use crate::diarize::Turn;
use crate::Result;

/// Numbers in one fingerprint.
pub const EMBED_DIM: usize = 256;
/// How alike two voices must be for a name to be suggested, and how much closer than the next person. Chosen from
/// `docs/bench/people`: from 0.5 up no stranger was named; 0.6 leaves room for real voices varying more.
pub const SUGGEST_THRESHOLD: f32 = 0.60;
pub const SUGGEST_MARGIN: f32 = 0.10;
/// A turn shorter than this says too little about a voice.
pub const MIN_TURN_SECS: f32 = 1.5;
/// At most this much speech per speaker goes into a fingerprint (the longest turns first).
pub const MAX_SECS_PER_SPEAKER: f32 = 40.0;
/// A speaker with less speech than this in all gets no fingerprint at all.
pub const MIN_SECS_PER_SPEAKER: f32 = 4.0;

/// Something that turns 16 kHz mono speech into a fingerprint (the model, or a stand-in in tests).
pub trait Embedder {
    fn embed(&self, samples: &[f32]) -> Result<Vec<f32>>;
}

pub fn normalize(v: &mut [f32]) {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
}

/// Cosine similarity: 1 for the same direction, 0 for unrelated, negative for opposite.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let (mut dot, mut na, mut nb) = (0f32, 0f32, 0f32);
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

/// The average of fingerprints weighted by `weight` (seconds of speech), as one unit-length fingerprint.
pub fn average(items: &[(Vec<f32>, f32)]) -> Option<Vec<f32>> {
    let dim = items.first()?.0.len();
    let mut sum = vec![0f32; dim];
    for (e, w) in items {
        if e.len() != dim {
            return None;
        }
        // each is unit length first, so one loud or long clip cannot dominate by size alone
        let mut u = e.clone();
        normalize(&mut u);
        sum.iter_mut().zip(&u).for_each(|(s, x)| *s += x * w);
    }
    normalize(&mut sum);
    Some(sum)
}

/// A remembered person: the fingerprints of the meetings they were confirmed in.
#[derive(Debug, Clone)]
pub struct Profile {
    pub person_id: i64,
    pub name: String,
    pub samples: Vec<Vec<f32>>,
}

impl Profile {
    pub fn centroid(&self) -> Option<Vec<f32>> {
        average(&self.samples.iter().map(|s| (s.clone(), 1.0)).collect::<Vec<_>>())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub person_id: i64,
    pub name: String,
    pub score: f32,
    /// The next best person's score (0 when there is only one), so a close call can be told from a clear one.
    pub runner_up: f32,
}

/// The remembered person a fingerprint sounds most like, if it is similar enough (`threshold`) and clearly
/// closer to them than to anyone else (`margin`); otherwise nobody: an unknown voice must stay unknown.
pub fn best_match(e: &[f32], people: &[Profile], threshold: f32, margin: f32) -> Option<Match> {
    let mut scored: Vec<(f32, &Profile)> = people.iter().filter_map(|p| p.centroid().map(|c| (cosine(e, &c), p))).collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (score, best) = *scored.first()?;
    let runner_up = scored.get(1).map_or(0.0, |s| s.0);
    if score >= threshold && score - runner_up >= margin {
        Some(Match { person_id: best.person_id, name: best.name.clone(), score, runner_up })
    } else {
        None
    }
}

/// Fingerprint the speakers of a recorded track with the model file at `model`. Says plainly when this build does not
/// have ONNX Runtime (an Intel Mac, or a build made without it).
pub fn fingerprint_with_model(model: &Path, dir: &Path, turns: &[Turn]) -> Result<Vec<SpeakerPrint>> {
    #[cfg(has_parakeet)]
    {
        embed_speakers(&SpeakerEmbedder::load(model)?, dir, turns)
    }
    #[cfg(not(has_parakeet))]
    {
        let _ = (model, dir, turns);
        Err(crate::Error::Other("This build of Meetesh cannot make voice fingerprints (it needs ONNX Runtime, which Intel Macs do not have).".into()))
    }
}

/// A fingerprint for one speaker of a meeting, from the audio of their turns.
#[derive(Debug, Clone)]
pub struct SpeakerPrint {
    pub speaker: u8,
    pub embedding: Vec<f32>,
    /// Seconds of speech it is made from.
    pub seconds: f32,
}

/// The turns to use for each speaker: whole turns, longest first, at least `MIN_TURN_SECS` each, up to
/// `MAX_SECS_PER_SPEAKER` in all. Returns (speaker, start sample, end sample) in time order.
fn choose_turns(turns: &[Turn]) -> Vec<(u8, usize, usize)> {
    let rate = TARGET_RATE as f32;
    let mut by_speaker: BTreeMap<u8, Vec<&Turn>> = BTreeMap::new();
    for t in turns {
        if (t.end_ms - t.start_ms) as f32 / 1000.0 >= MIN_TURN_SECS {
            by_speaker.entry(t.speaker).or_default().push(t);
        }
    }
    let mut chosen = vec![];
    for (speaker, mut list) in by_speaker {
        list.sort_by_key(|t| std::cmp::Reverse(t.end_ms - t.start_ms));
        let mut used = 0f32;
        for t in list {
            let secs = (t.end_ms - t.start_ms) as f32 / 1000.0;
            if used >= MAX_SECS_PER_SPEAKER {
                break;
            }
            used += secs;
            chosen.push((speaker, (t.start_ms as f32 / 1000.0 * rate) as usize, (t.end_ms as f32 / 1000.0 * rate) as usize));
        }
    }
    chosen.sort_by_key(|c| c.1);
    chosen
}

/// Fingerprint every speaker of a recorded track (a folder of WAV segments) from the audio of their turns. A
/// speaker with too little speech gets none. Reads the track once, a segment at a time.
pub fn embed_speakers(e: &dyn Embedder, dir: &Path, turns: &[Turn]) -> Result<Vec<SpeakerPrint>> {
    let chosen = choose_turns(turns);
    let mut parts: BTreeMap<u8, Vec<(Vec<f32>, f32)>> = BTreeMap::new();
    let mut want: Vec<(u8, usize, usize, Vec<f32>)> = chosen.into_iter().map(|(s, a, b)| (s, a, b, Vec::new())).collect();
    let mut offset = 0usize;
    for path in wav::list_segments(dir)? {
        let samples = wav::read_segment(&path)?;
        let end = offset + samples.len();
        for w in want.iter_mut() {
            let (from, to) = (w.1.max(offset), w.2.min(end));
            if from < to {
                w.3.extend_from_slice(&samples[from - offset..to - offset]);
            }
        }
        offset = end;
    }
    for (speaker, _, _, audio) in want {
        let secs = audio.len() as f32 / TARGET_RATE as f32;
        if secs >= MIN_TURN_SECS {
            parts.entry(speaker).or_default().push((e.embed(&audio)?, secs));
        }
    }
    Ok(parts
        .into_iter()
        .filter_map(|(speaker, items)| {
            let seconds: f32 = items.iter().map(|i| i.1).sum();
            if seconds < MIN_SECS_PER_SPEAKER {
                return None;
            }
            average(&items).map(|embedding| SpeakerPrint { speaker, embedding, seconds })
        })
        .collect())
}

#[cfg(test)]
mod tests;
