//! NVIDIA Sortformer v3 ("Nemotron-3 Diarization", up to 8 speakers) through `parakeet-rs`, on the same ONNX
//! Runtime as the Parakeet speech model. Measured in `docs/bench/diarization`: about 50 times faster than real
//! time on 4 CPU cores, whole meetings fed in 10 s pieces keep the same speakers throughout.
//!
//! The default (30 s) latency profile is used: it is the fastest, and a finished recording has no need for
//! the low-latency ones (which were 20 times slower for the same accuracy).

use std::path::Path;

use parakeet_rs::sortformer::{DiarizationConfig, Sortformer, SpeakerSegment, StreamingProfile};
use parakeet_rs::ExecutionConfig;

use super::{PieceDiarizer, RawTurn};
use crate::asr::parakeet::environment;
use crate::{Error, Result};

fn derr(what: &str, e: impl std::fmt::Display) -> Error {
    Error::Other(format!("speaker labels, {what}: {e}"))
}

pub struct SortformerDiarizer {
    model: Sortformer,
}

impl SortformerDiarizer {
    /// `file` is the model's `.onnx` file.
    pub fn load(file: &Path) -> Result<Self> {
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
        let config = ExecutionConfig::new().with_environment(environment()?).with_intra_threads(threads);
        let mut model = Sortformer::with_config(file, Some(config), DiarizationConfig::default()).map_err(|e| derr("could not load the model", e))?;
        model.set_profile(StreamingProfile::offline()).map_err(|e| derr("could not set it up", e))?;
        Ok(SortformerDiarizer { model })
    }
}

fn raw(segs: Vec<SpeakerSegment>) -> Vec<RawTurn> {
    segs.into_iter().map(|s| RawTurn { speaker: s.speaker_id, start: s.start, end: s.end }).collect()
}

impl PieceDiarizer for SortformerDiarizer {
    fn feed(&mut self, samples: &[f32]) -> Result<Vec<RawTurn>> {
        self.model.feed(samples).map(raw).map_err(|e| derr("failed", e))
    }

    fn flush(&mut self) -> Result<Vec<RawTurn>> {
        self.model.flush().map(raw).map_err(|e| derr("failed at the end", e))
    }
}
