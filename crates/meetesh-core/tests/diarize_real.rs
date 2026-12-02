//! The real Sortformer model through the same code the app uses: a recorded track in, who spoke when out,
//! then the labels laid over lines. Needs the model, ONNX Runtime and a scripted meeting, so it is ignored
//! unless asked for:
//!
//!   MEETESH_DIAR_MODEL=nemotron3_diar_v3.onnx MEETESH_DIAR_DIR=<folder with n_three.wav and n_three.json> \
//!   ORT_DYLIB_PATH=<libonnxruntime.so> cargo test -p meetesh-core --features parakeet-dynamic \
//!   --test diarize_real -- --ignored --nocapture
//!
//! (`docs/bench/diarization/make_convo.py` makes the meetings.)
#![cfg(has_parakeet)]

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use meetesh_core::audio::wav::SegmentWriter;
use meetesh_core::diarize::{diarize_track, label_lines, SortformerDiarizer};
use meetesh_core::{Source, TranscriptSegment};

fn env(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("set {name}")))
}

/// (speaker letter, start s, end s) of each scripted turn.
fn truth(path: &std::path::Path) -> Vec<(String, f64, f64)> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    v.as_array().unwrap().iter().map(|t| (t["speaker"].as_str().unwrap().to_string(), t["start"].as_f64().unwrap(), t["end"].as_f64().unwrap())).collect()
}

/// Share of lines labelled with the speaker that matches, under the best matching of found to true speakers.
fn accuracy(truth: &[(String, f64, f64)], labels: &[Option<u8>]) -> f64 {
    let letters: Vec<String> = {
        let mut l: Vec<String> = truth.iter().map(|t| t.0.clone()).collect();
        l.sort();
        l.dedup();
        l
    };
    let mut best = 0;
    // try every assignment of true letters to speaker numbers 0..n
    let n = letters.len();
    let mut perm: Vec<usize> = (0..n).collect();
    fn permute(k: usize, perm: &mut Vec<usize>, f: &mut dyn FnMut(&[usize])) {
        if k == perm.len() {
            return f(perm);
        }
        for i in k..perm.len() {
            perm.swap(k, i);
            permute(k + 1, perm, f);
            perm.swap(k, i);
        }
    }
    permute(0, &mut perm, &mut |p| {
        let ok = truth.iter().zip(labels).filter(|(t, l)| **l == Some(p[letters.iter().position(|x| *x == t.0).unwrap()] as u8)).count();
        best = best.max(ok);
    });
    best as f64 / truth.len() as f64
}

#[test]
#[ignore = "needs the model, ONNX Runtime and scripted audio"]
fn the_real_model_tells_three_voices_apart_and_labels_their_lines() {
    let dir = env("MEETESH_DIAR_DIR");
    let wav = dir.join("n_three.wav");
    let t = truth(&dir.join("n_three.json"));

    // the audio as the app stores it: a folder of segments
    let track = std::env::temp_dir().join(format!("meetesh-diar-real-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&track);
    let samples: Vec<f32> = hound::WavReader::open(&wav).unwrap().samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect();
    let mut w = SegmentWriter::with_segment_seconds(&track, 20).unwrap();
    w.push(&samples).unwrap();
    w.finish().unwrap();

    let mut d = SortformerDiarizer::load(&env("MEETESH_DIAR_MODEL")).unwrap();
    let started = std::time::Instant::now();
    let turns = diarize_track(&mut d, &track, &AtomicBool::new(false), |_| {}).unwrap();
    println!("{} turns in {:.1}s", turns.len(), started.elapsed().as_secs_f32());

    // each scripted line, as a transcript line of the other participants' track
    let lines: Vec<TranscriptSegment> = t.iter().map(|(_, s, e)| TranscriptSegment::new((s * 1000.0) as i64, (e * 1000.0) as i64, "line").from_source(Source::System)).collect();
    let labels = label_lines(&lines, Source::System, &turns);
    let acc = accuracy(&t, &labels);
    println!("lines labelled right: {:.0}%  labels: {labels:?}", acc * 100.0);
    assert_eq!(labels.iter().flatten().collect::<std::collections::HashSet<_>>().len(), 3, "three speakers found");
    assert!(acc >= 0.9, "{acc}");
    std::fs::remove_dir_all(track).ok();
}
