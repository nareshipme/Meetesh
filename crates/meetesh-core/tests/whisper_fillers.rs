//! Does the speech model write the "um" and "uh" that were said? Opt-in (needs a Whisper model and the clips from
//! docs/bench/fillers/make_clips.py):
//!
//!   MEETESH_TEST_ASR_MODEL=/path/to/ggml-base.en.bin MEETESH_TEST_FILLER_DIR=/dir/with/fillers.tsv \
//!     cargo test -p meetesh-core --features whisper --test whisper_fillers --release -- --nocapture
//!   (add MEETESH_TEST_ASR_LANG=en for a multilingual model)
//!
//! Per clip it prints what was written and counts, against how many fillers were spoken: **kept** (written),
//! **dropped** (spoken, not written) and **invented** (written, not spoken; the control clips have none spoken).
//! The clips are synthetic (Kokoro) speech, so this says how the model treats a clearly spoken "um", not how it
//! behaves on a real, hurried meeting. It asserts only that the model ran.
#![cfg(feature = "whisper")]

use std::path::PathBuf;

use meetesh_core::asr::whisper::WhisperTranscriber;
use meetesh_core::asr::Transcriber;
use meetesh_core::audio::wav::read_segment;

/// The same words the "Hide ums" display setting leaves out (src/lib/fillers.ts), without the repeats and false starts.
fn is_filler(word: &str) -> bool {
    let w: String = word.trim_matches(|c: char| !c.is_alphabetic() && c != '-').to_lowercase();
    if w == "uh-huh" || w == "mm-hm" || w == "mm-hmm" {
        return true;
    }
    let only = |chars: &[char]| !w.is_empty() && w.chars().all(|c| chars.contains(&c));
    // u+h+m*  u+m+h*  e+r+m+  e+h+m+  h+m+  m+h*m+
    (only(&['u', 'h', 'm']) && w.starts_with('u') && (w.contains('h') || w.contains('m')) && !w.contains("hu") && !w.contains("mu"))
        || (w.starts_with('e') && only(&['e', 'r', 'h', 'm']) && w.contains('m'))
        || (only(&['h', 'm']) && w.starts_with('h') && w.contains('m'))
        || (only(&['m', 'h']) && w.starts_with('m') && w.matches('m').count() >= 2)
}

fn count(text: &str) -> usize {
    text.split_whitespace().filter(|w| is_filler(w)).count()
}

#[test]
fn counting_matches_the_display_rule() {
    assert_eq!(count("So, um, I think, uh, we, Hmm. should, erm, go. Uh-huh"), 5);
    assert_eq!(count("The human mum hummed"), 0);
}

#[test]
fn spoken_fillers_are_kept_dropped_or_invented() {
    let (Some(model), Some(dir)) = (std::env::var_os("MEETESH_TEST_ASR_MODEL").map(PathBuf::from), std::env::var_os("MEETESH_TEST_FILLER_DIR").map(PathBuf::from)) else {
        return eprintln!("MEETESH_TEST_ASR_MODEL / MEETESH_TEST_FILLER_DIR not set; skipping");
    };
    let lang = std::env::var("MEETESH_TEST_ASR_LANG").ok();
    let t = WhisperTranscriber::load("m", &model, lang.as_deref()).unwrap();
    let (mut spoken, mut kept, mut dropped, mut invented) = (0usize, 0usize, 0usize, 0usize);
    for line in std::fs::read_to_string(dir.join("fillers.tsv")).unwrap().lines() {
        let mut p = line.split('\t');
        let (file, n, script) = (p.next().unwrap(), p.next().unwrap().parse::<usize>().unwrap(), p.next().unwrap_or(""));
        let samples = read_segment(&dir.join(file)).unwrap();
        let text = t.transcribe(&samples).unwrap().iter().map(|s| s.text.trim().to_string()).collect::<Vec<_>>().join(" ");
        let found = count(&text);
        spoken += n;
        kept += found.min(n);
        dropped += n.saturating_sub(found);
        invented += found.saturating_sub(n);
        eprintln!("[{file}] spoken {n}, written {found}: {text}\n      script: {script}");
    }
    eprintln!("\nTOTAL: spoken {spoken}, kept {kept}, dropped {dropped}, invented {invented}");
}
