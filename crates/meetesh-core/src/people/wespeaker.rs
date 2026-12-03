//! The WeSpeaker ResNet34 speaker model (Apache-2.0, `voxceleb_resnet34.onnx`, 25 MB) on ONNX Runtime, the same
//! runtime as Parakeet and the speaker labels. Input: 80 mel bands per 10 ms frame; output: 256 numbers.

use std::path::Path;
use std::sync::Mutex;

use parakeet_rs::ExecutionConfig;

use super::fbank::{Fbank, MELS};
use super::{normalize, Embedder, EMBED_DIM};
use crate::asr::parakeet::environment;
use crate::{Error, Result};

fn err(what: &str, e: impl std::fmt::Display) -> Error {
    Error::Other(format!("voice fingerprints, {what}: {e}"))
}

pub struct SpeakerEmbedder {
    fbank: Fbank,
    // running a session needs `&mut`; one clip at a time is plenty
    session: Mutex<ort_session::Session>,
}

mod ort_session {
    pub use parakeet_rs::ort::session::Session;
}

impl SpeakerEmbedder {
    pub fn load(file: &Path) -> Result<Self> {
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 4);
        let session = ExecutionConfig::new()
            .with_environment(environment()?)
            .with_intra_threads(threads)
            .build_session(file)
            .map_err(|e| err("could not load the model", e))?;
        Ok(SpeakerEmbedder { fbank: Fbank::new(), session: Mutex::new(session) })
    }
}

impl Embedder for SpeakerEmbedder {
    fn embed(&self, samples: &[f32]) -> Result<Vec<f32>> {
        let feats = self.fbank.compute(samples);
        let frames = feats.len() / MELS;
        if frames < 100 {
            return Err(Error::Other("That is too little speech to make a voice fingerprint".into()));
        }
        let input = parakeet_rs::ort::value::Tensor::from_array(([1usize, frames, MELS], feats)).map_err(|e| err("could not prepare the audio", e))?;
        let mut session = self.session.lock().map_err(|_| err("failed", "the model is busy"))?;
        let outputs = session.run(parakeet_rs::ort::inputs!["feats" => input]).map_err(|e| err("failed", e))?;
        let (_, data) = outputs[0].try_extract_tensor::<f32>().map_err(|e| err("gave no result", e))?;
        if data.len() != EMBED_DIM {
            return Err(err("gave an unexpected result", format!("{} numbers", data.len())));
        }
        let mut e = data.to_vec();
        normalize(&mut e);
        Ok(e)
    }
}
