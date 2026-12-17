//! Hindi, Telugu, Chinese and French speech with a multilingual Whisper model. Opt-in (needs a model and clips):
//!
//!   MEETESH_TEST_MULTI_MODEL=/path/to/ggml-small-q5_1.bin MEETESH_TEST_LANG_DIR=/dir/with/hi.wav,te.wav,zh.wav,fr.wav \
//!     cargo test -p meetesh-core --features whisper --test whisper_languages -- --nocapture
//!
//! The clips are 16 kHz mono WAV files named by language code. This prints what the model wrote with the language
//! forced and with automatic detection, whether it is in the right script, and how long it took. It asserts only that
//! the model runs and writes something: the clips are synthetic (espeak-ng) speech, so this says nothing reliable about
//! accuracy on real voices, and a small model writing the wrong script for Telugu is a finding, not a failure.
#![cfg(feature = "whisper")]

use std::path::PathBuf;

use meetesh_core::asr::languages::whisper_language;
use meetesh_core::asr::whisper::WhisperTranscriber;
use meetesh_core::asr::Transcriber;
use meetesh_core::audio::wav::read_segment;

fn in_script(code: &str, text: &str) -> bool {
    let any = |lo: u32, hi: u32| text.chars().any(|c| (lo..=hi).contains(&(c as u32)));
    match code {
        "hi" => any(0x0900, 0x097F),
        "te" => any(0x0C00, 0x0C7F),
        "zh" => any(0x4E00, 0x9FFF),
        _ => text.chars().any(|c| c.is_ascii_alphabetic()),
    }
}

#[test]
fn each_language_comes_out_in_its_own_script_forced_or_detected() {
    let (Some(model), Some(dir)) = (std::env::var_os("MEETESH_TEST_MULTI_MODEL").map(PathBuf::from), std::env::var_os("MEETESH_TEST_LANG_DIR").map(PathBuf::from)) else {
        return eprintln!("MEETESH_TEST_MULTI_MODEL / MEETESH_TEST_LANG_DIR not set; skipping");
    };
    for code in ["hi", "te", "zh", "fr"] {
        let samples = read_segment(&dir.join(format!("{code}.wav"))).unwrap();
        for choice in [code, "auto"] {
            let t = WhisperTranscriber::load("multi", &model, whisper_language(choice)).unwrap();
            let t0 = std::time::Instant::now();
            let text = t.transcribe(&samples).unwrap().iter().map(|s| s.text.clone()).collect::<Vec<_>>().join(" ");
            eprintln!("[{code} / {choice}] {:.1}s for {:.1}s of audio: {text}", t0.elapsed().as_secs_f32(), samples.len() as f32 / 16_000.0);
            eprintln!("    in the right script: {}", in_script(code, &text));
            assert!(!text.trim().is_empty(), "{code}/{choice}: nothing written");
        }
    }
}
