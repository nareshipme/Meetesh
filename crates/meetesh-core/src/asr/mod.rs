//! Speech recognition: a backend-agnostic `Transcriber` trait, a voice-activity chunker, and
//! helpers that turn recordings (finished or live) into timestamped transcript segments.
//!
//! Whisper (whisper.cpp, `whisper` feature) and Parakeet (ONNX Runtime, `parakeet` feature) are backends. Models are chosen by id
//! from the manifest, never named in logic (NFR-21).

pub mod chunker;
pub mod indic;
pub mod languages;
pub mod live;
pub mod run;
#[cfg(has_parakeet)]
pub mod parakeet;
#[cfg(feature = "whisper")]
pub mod whisper;

use serde::{Deserialize, Serialize};

use crate::Result;

/// Which audio track a piece of speech came from.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The user's microphone ("You").
    #[default]
    Mic,
    /// Audio played by the computer: the other participants on a call ("Others").
    System,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Mic => "mic",
            Source::System => "system",
        }
    }

    pub fn parse(s: &str) -> Source {
        if s == "system" {
            Source::System
        } else {
            Source::Mic
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TranscriptSegment {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    /// Older data and transcribers that do not know about tracks mean the microphone.
    #[serde(default)]
    pub source: Source,
    /// Who spoke (0-based, shown as "Speaker N"), once speaker labels have been worked out. Nothing means
    /// not known: "You" or "Others" is shown instead.
    #[serde(default)]
    pub speaker: Option<u8>,
    /// The name the person gave that speaker in this meeting, if any.
    #[serde(default)]
    pub speaker_name: Option<String>,
    /// The line in English, once it has been translated on request. Nothing means not translated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
}

impl TranscriptSegment {
    pub fn new(start_ms: i64, end_ms: i64, text: impl Into<String>) -> Self {
        TranscriptSegment { start_ms, end_ms, text: text.into(), source: Source::Mic, speaker: None, speaker_name: None, translation: None }
    }

    pub fn from_source(mut self, source: Source) -> Self {
        self.source = source;
        self
    }
}

/// Turns 16 kHz mono audio into text. Timestamps are relative to the start of `samples`.
pub trait Transcriber: Send + Sync {
    /// Manifest id of the model, recorded with every transcript.
    fn model_id(&self) -> &str;
    fn transcribe(&self, samples: &[f32]) -> Result<Vec<TranscriptSegment>>;
}

/// Load a Parakeet model from its folder. Says plainly when this build does not have the engine (an
/// Intel Mac, or a build made without it).
pub fn load_parakeet(model_id: &str, dir: &std::path::Path) -> Result<std::sync::Arc<dyn Transcriber>> {
    #[cfg(has_parakeet)]
    {
        Ok(std::sync::Arc::new(parakeet::ParakeetTranscriber::load(model_id, dir)?))
    }
    #[cfg(not(has_parakeet))]
    {
        let _ = (model_id, dir);
        Err(crate::Error::Other("This build of Meetesh does not include the Parakeet speech engine (it is not available on Intel Macs). Choose a Whisper model in Settings.".into()))
    }
}

/// Load an IndicConformer model (Hindi or Telugu) from its folder. `model_file` is the main ONNX file's name.
pub fn load_indic(model_id: &str, dir: &std::path::Path, model_file: &str) -> Result<std::sync::Arc<dyn Transcriber>> {
    #[cfg(has_parakeet)]
    {
        Ok(std::sync::Arc::new(indic::IndicTranscriber::load(model_id, dir, model_file)?))
    }
    #[cfg(not(has_parakeet))]
    {
        let _ = (model_id, dir, model_file);
        Err(crate::Error::Other("This build of Meetesh does not include the ONNX speech engine (it is not available on Intel Macs). Choose a Whisper model in Settings.".into()))
    }
}

/// Whisper emits markers like `[BLANK_AUDIO]` or `(music)` for non-speech; drop them.
pub fn is_noise_marker(text: &str) -> bool {
    let t = text.trim();
    t.is_empty()
        || (t.starts_with('[') && t.ends_with(']'))
        || (t.starts_with('(') && t.ends_with(')'))
        || (t.starts_with('*') && t.ends_with('*'))
}
