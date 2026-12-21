//! AI4Bharat IndicConformer (Hindi, Telugu): a NeMo Conformer with a CTC head, one ONNX file per
//! language (the language is built into the file, so the language is chosen by choosing the model,
//! once per recording; there is no per-segment language detection).
//!
//! This file has two parts:
//! - `Features` and `ctc_greedy`/`Tokens`: plain Rust, no ONNX Runtime, always compiled and tested
//!   (the mel features were checked against a numpy version of NeMo's preprocessor, and the numpy
//!   version against sherpa-onnx's results on FLEURS clips, see docs/bench/languages).
//! - `IndicTranscriber` (only where ONNX Runtime is available, cfg `has_parakeet`): runs the model.
//!
//! Model input: `audio_signal` [1, 80, frames] f32 (log-mel, normalised per feature over the clip) and
//! `length` [1] i64. Output: `logprobs` [1, frames/8, 5633]. The last token (`<blk>`) is the CTC blank.

use std::f32::consts::PI;
use std::path::Path;

use crate::{Error, Result};

const SAMPLE_RATE: usize = 16_000;
const WIN: usize = 400; // 25 ms
const HOP: usize = 160; // 10 ms
const NFFT: usize = 512;
const MELS: usize = 80;
const PREEMPH: f32 = 0.97;
const LOG_GUARD: f32 = 5.960_464_5e-8; // 2^-24, as NeMo adds before the log
/// Shorter audio is padded with silence to this many samples (the model needs a few frames).
pub const MIN_SAMPLES: usize = SAMPLE_RATE / 2;

fn hz_to_mel(f: f64) -> f64 {
    // Slaney scale, as librosa/NeMo use.
    let fsp = 200.0 / 3.0;
    let min_log_hz = 1000.0;
    let min_log_mel = min_log_hz / fsp;
    let logstep = 6.4f64.ln() / 27.0;
    if f >= min_log_hz {
        min_log_mel + (f / min_log_hz).ln() / logstep
    } else {
        f / fsp
    }
}

fn mel_to_hz(m: f64) -> f64 {
    let fsp = 200.0 / 3.0;
    let min_log_hz = 1000.0;
    let min_log_mel = min_log_hz / fsp;
    let logstep = 6.4f64.ln() / 27.0;
    if m >= min_log_mel {
        min_log_hz * (logstep * (m - min_log_mel)).exp()
    } else {
        fsp * m
    }
}

/// In-place iterative radix-2 FFT on `re`/`im` (length a power of two).
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let ncr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = ncr;
            }
        }
        len <<= 1;
    }
}

/// Log-mel features the way NeMo's `AudioToMelSpectrogramPreprocessor` makes them for this model
/// (16 kHz, 25 ms Hann window in a 512 FFT, 10 ms hop, 80 Slaney mel bins, pre-emphasis 0.97, no
/// dither, `log(x + 2^-24)`, normalised per feature).
pub struct Features {
    filters: Vec<Vec<f32>>, // MELS x (NFFT/2+1)
    window: Vec<f32>,
}

impl Default for Features {
    fn default() -> Self {
        Self::new()
    }
}

impl Features {
    pub fn new() -> Self {
        let bins = NFFT / 2 + 1;
        let fmax = SAMPLE_RATE as f64 / 2.0;
        let (mlo, mhi) = (hz_to_mel(0.0), hz_to_mel(fmax));
        let pts: Vec<f64> = (0..MELS + 2).map(|i| mel_to_hz(mlo + (mhi - mlo) * i as f64 / (MELS + 1) as f64)).collect();
        let mut filters = vec![vec![0f32; bins]; MELS];
        for (m, row) in filters.iter_mut().enumerate() {
            let (lo, mid, hi) = (pts[m], pts[m + 1], pts[m + 2]);
            let enorm = 2.0 / (hi - lo);
            for (k, w) in row.iter_mut().enumerate() {
                let f = k as f64 * fmax / (bins - 1) as f64;
                let up = (f - lo) / (mid - lo);
                let down = (hi - f) / (hi - mid);
                *w = (up.min(down).max(0.0) * enorm) as f32;
            }
        }
        // Periodic Hann window.
        let window = (0..WIN).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / WIN as f32).cos()).collect();
        Features { filters, window }
    }

    /// Features for 16 kHz mono `samples`: `MELS` rows of `frames` values, row-major (bin, frame).
    pub fn compute(&self, samples: &[f32]) -> (Vec<f32>, usize) {
        let mut x: Vec<f32> = Vec::with_capacity(samples.len().max(MIN_SAMPLES));
        x.extend_from_slice(samples);
        x.resize(samples.len().max(MIN_SAMPLES), 0.0);
        // Pre-emphasis.
        for i in (1..x.len()).rev() {
            x[i] -= PREEMPH * x[i - 1];
        }
        let frames = 1 + x.len() / HOP;
        // Reflect-pad by NFFT/2 on both sides (centered frames).
        let pad = NFFT / 2;
        let n = x.len();
        let at = |i: isize| -> f32 {
            let mut i = i;
            if i < 0 {
                i = -i;
            }
            if i >= n as isize {
                i = 2 * (n as isize - 1) - i;
            }
            x[i.clamp(0, n as isize - 1) as usize]
        };
        let bins = NFFT / 2 + 1;
        let mut mel = vec![0f32; MELS * frames];
        let (mut re, mut im) = (vec![0f32; NFFT], vec![0f32; NFFT]);
        let lead = (NFFT - WIN) / 2; // the 400-sample window sits in the middle of the 512 FFT
        for t in 0..frames {
            re.iter_mut().for_each(|v| *v = 0.0);
            im.iter_mut().for_each(|v| *v = 0.0);
            let start = (t * HOP) as isize - pad as isize + lead as isize;
            for (i, w) in self.window.iter().enumerate() {
                re[lead + i] = at(start + i as isize) * w;
            }
            fft(&mut re, &mut im);
            let power: Vec<f32> = (0..bins).map(|k| re[k] * re[k] + im[k] * im[k]).collect();
            for (m, row) in self.filters.iter().enumerate() {
                let s: f32 = row.iter().zip(&power).map(|(a, b)| a * b).sum();
                mel[m * frames + t] = (s + LOG_GUARD).ln();
            }
        }
        // Per-feature normalisation over time (sample standard deviation, as NeMo).
        for m in 0..MELS {
            let row = &mut mel[m * frames..(m + 1) * frames];
            // In f64: a bin with no energy at all is constant, and f32 rounding of its mean would
            // otherwise be blown up by the tiny divisor.
            let mean = row.iter().map(|&v| v as f64).sum::<f64>() / frames as f64;
            let var = if frames > 1 { row.iter().map(|&v| (v as f64 - mean) * (v as f64 - mean)).sum::<f64>() / (frames - 1) as f64 } else { 0.0 };
            let sd = var.sqrt() + 1e-5;
            row.iter_mut().for_each(|v| *v = ((*v as f64 - mean) / sd) as f32);
        }
        (mel, frames)
    }
}

/// The model's token list (`tokens.txt`: "token id" per line, the last one is the CTC blank).
pub struct Tokens {
    pieces: Vec<String>,
}

impl Tokens {
    pub fn parse(text: &str) -> Result<Tokens> {
        let mut pieces: Vec<(usize, String)> = Vec::new();
        for line in text.lines().filter(|l| !l.is_empty()) {
            let (tok, id) = line.rsplit_once(' ').ok_or_else(|| Error::Other(format!("indic tokens: bad line {line:?}")))?;
            let id: usize = id.parse().map_err(|_| Error::Other(format!("indic tokens: bad id in {line:?}")))?;
            pieces.push((id, tok.to_string()));
        }
        pieces.sort_by_key(|p| p.0);
        if pieces.is_empty() || pieces.iter().enumerate().any(|(i, p)| p.0 != i) {
            return Err(Error::Other("indic tokens: ids are not 0..n".into()));
        }
        Ok(Tokens { pieces: pieces.into_iter().map(|p| p.1).collect() })
    }

    pub fn load(path: &Path) -> Result<Tokens> {
        let text = std::fs::read_to_string(path).map_err(|e| Error::Other(format!("indic tokens {}: {e}", path.display())))?;
        Tokens::parse(&text)
    }

    pub fn len(&self) -> usize {
        self.pieces.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// Greedy CTC decoding of `logprobs` (frames x `len()`, row-major): the best token per frame,
    /// repeats merged, blanks dropped, word pieces joined (`▁` starts a word).
    pub fn ctc_greedy(&self, logprobs: &[f32], frames: usize) -> String {
        let v = self.pieces.len();
        let blank = v - 1;
        let mut out = String::new();
        let mut prev = usize::MAX;
        for t in 0..frames {
            let row = &logprobs[t * v..(t + 1) * v];
            let best = row.iter().enumerate().fold((0usize, f32::NEG_INFINITY), |a, (i, &x)| if x > a.1 { (i, x) } else { a }).0;
            if best != prev && best != blank {
                out.push_str(&self.pieces[best]);
            }
            prev = best;
        }
        out.replace('\u{2581}', " ").trim().to_string()
    }
}

#[cfg(has_parakeet)]
pub use engine::IndicTranscriber;

#[cfg(has_parakeet)]
mod engine {
    use std::sync::Mutex;

    use parakeet_rs::ort::session::Session;
    use parakeet_rs::ort::value::Tensor;
    use parakeet_rs::ExecutionConfig;

    use super::*;
    use crate::asr::{is_noise_marker, TranscriptSegment, Transcriber};

    fn ierr(what: &str, e: impl std::fmt::Display) -> Error {
        Error::Other(format!("indic {what}: {e}"))
    }

    pub struct IndicTranscriber {
        model_id: String,
        session: Mutex<Session>,
        tokens: Tokens,
        features: Features,
    }

    impl IndicTranscriber {
        /// `dir` holds `indicconformer-<lang>.int8.onnx` (named by `model_file`) and `indicconformer-tokens.txt`.
        pub fn load(model_id: &str, dir: &Path, model_file: &str) -> Result<Self> {
            let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
            let config = ExecutionConfig::new().with_environment(crate::asr::parakeet::environment()?).with_intra_threads(threads);
            let session = config.build_session(&dir.join(model_file)).map_err(|e| ierr("could not load model", e))?;
            let tokens = Tokens::load(&dir.join("indicconformer-tokens.txt"))?;
            Ok(IndicTranscriber { model_id: model_id.to_string(), session: Mutex::new(session), tokens, features: Features::new() })
        }
    }

    impl Transcriber for IndicTranscriber {
        fn model_id(&self) -> &str {
            &self.model_id
        }

        fn transcribe(&self, samples: &[f32]) -> Result<Vec<TranscriptSegment>> {
            let (mel, frames) = self.features.compute(samples);
            let audio = Tensor::from_array(([1usize, MELS, frames], mel)).map_err(|e| ierr("input", e))?;
            let length = Tensor::from_array(([1usize], vec![frames as i64])).map_err(|e| ierr("input", e))?;
            let mut session = self.session.lock().unwrap();
            let outputs = session
                .run(parakeet_rs::ort::inputs!("audio_signal" => audio, "length" => length))
                .map_err(|e| ierr("inference failed", e))?;
            let (shape, data) = outputs["logprobs"].try_extract_tensor::<f32>().map_err(|e| ierr("output", e))?;
            if shape.len() != 3 || shape[2] as usize != self.tokens.len() {
                return Err(Error::Other(format!("indic: unexpected output shape {shape:?} for {} tokens", self.tokens.len())));
            }
            let text = self.tokens.ctc_greedy(data, shape[1] as usize);
            if is_noise_marker(&text) {
                return Ok(Vec::new());
            }
            let ms = (samples.len() as i64 * 1000) / SAMPLE_RATE as i64;
            Ok(vec![TranscriptSegment::new(0, ms, text)])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, ms: usize) -> Vec<f32> {
        (0..ms * 16).map(|i| (2.0 * PI * hz * i as f32 / 16_000.0).sin() * 0.3).collect()
    }

    #[test]
    fn fft_finds_the_tone() {
        let (mut re, mut im): (Vec<f32>, Vec<f32>) = ((0..512).map(|i| (2.0 * PI * 8.0 * i as f32 / 512.0).sin()).collect(), vec![0.0; 512]);
        fft(&mut re, &mut im);
        let mags: Vec<f32> = (0..256).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).collect();
        let peak = mags.iter().enumerate().fold((0, 0.0), |a, (i, &m)| if m > a.1 { (i, m) } else { a }).0;
        assert_eq!(peak, 8);
    }

    #[test]
    fn mel_scale_round_trips_and_filters_cover_the_band() {
        for f in [0.0, 300.0, 1000.0, 4000.0, 8000.0] {
            assert!((mel_to_hz(hz_to_mel(f)) - f).abs() < 1e-6);
        }
        let ft = Features::new();
        assert_eq!(ft.filters.len(), MELS);
        assert!(ft.filters.iter().all(|r| r.iter().any(|&w| w > 0.0)), "every mel bin has some weight");
    }

    #[test]
    fn features_have_the_right_shape_and_are_normalised() {
        let ft = Features::new();
        let (mel, frames) = ft.compute(&tone(440.0, 1000));
        assert_eq!(frames, 1 + 16_000 / 160);
        assert_eq!(mel.len(), MELS * frames);
        for m in 0..MELS {
            let row = &mel[m * frames..(m + 1) * frames];
            let mean = row.iter().sum::<f32>() / frames as f32;
            assert!(mean.abs() < 1e-3, "bin {m} mean {mean}");
            assert!(row.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn short_audio_is_padded_not_rejected() {
        let (_, frames) = Features::new().compute(&tone(300.0, 50));
        assert_eq!(frames, 1 + MIN_SAMPLES / HOP);
        let (_, silent) = Features::new().compute(&[]);
        assert_eq!(silent, frames, "silence of no length works too");
    }

    #[test]
    fn a_tone_lands_in_the_matching_mel_bin() {
        let ft = Features::new();
        let (low, f1) = ft.compute(&[tone(300.0, 600), tone(3000.0, 600)].concat());
        // Early frames are the 300 Hz tone, late frames the 3000 Hz one: the loudest bin moves up.
        let loudest = |t: usize| (0..MELS).max_by(|&a, &b| low[a * f1 + t].partial_cmp(&low[b * f1 + t]).unwrap()).unwrap();
        assert!(loudest(10) < loudest(f1 - 10), "{} vs {}", loudest(10), loudest(f1 - 10));
    }

    fn tokens() -> Tokens {
        Tokens::parse("<unk> 0\n▁नमस्ते 1\n▁दुनिया 2\nम 3\n<blk> 4\n").unwrap()
    }

    #[test]
    fn tokens_parse_and_reject_gaps() {
        assert_eq!(tokens().len(), 5);
        assert!(Tokens::parse("a 0\nb 2\n").is_err());
        assert!(Tokens::parse("").is_err());
        assert!(Tokens::parse("nospace").is_err());
    }

    fn lp(best: &[usize]) -> Vec<f32> {
        best.iter().flat_map(|&b| (0..5).map(move |i| if i == b { -0.1 } else { -9.0 })).collect()
    }

    #[test]
    fn ctc_merges_repeats_and_drops_blanks() {
        let t = tokens();
        // "नमस्ते" twice in a row, then blank, "दुनिया": repeats merge, but a blank between keeps a real repeat.
        assert_eq!(t.ctc_greedy(&lp(&[1, 1, 4, 2, 2, 4]), 6), "नमस्ते दुनिया");
        assert_eq!(t.ctc_greedy(&lp(&[1, 4, 1]), 3), "नमस्ते नमस्ते");
        assert_eq!(t.ctc_greedy(&lp(&[4, 4, 4]), 3), "");
    }
}
