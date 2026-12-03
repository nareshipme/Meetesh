//! The whole path with the real models: a meeting is diarized (Sortformer), each speaker is fingerprinted
//! (WeSpeaker) from their turns, and the fingerprints are matched with remembered people. Ignored unless the models
//! and the test clips are supplied:
//!
//!   MEETESH_DIAR_MODEL=nemotron3_diar_v3.onnx MEETESH_EMBED_MODEL=voxceleb_resnet34.onnx \
//!   MEETESH_PEOPLE_CLIPS=<folder of <voice>_<n>.wav> ORT_DYLIB_PATH=<libonnxruntime.so> \
//!   cargo test -p meetesh-core --features parakeet-dynamic --test people_real -- --ignored --nocapture
//!
//! (`docs/bench/people/make_clips.py` makes the clips.)
#![cfg(has_parakeet)]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use meetesh_core::audio::wav::SegmentWriter;
use meetesh_core::diarize::diarize_with_model;
use meetesh_core::people::{best_match, embed_speakers, Embedder, Profile, SpeakerEmbedder};

fn env(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("set {name}")))
}

fn clip(dir: &Path, voice: &str, n: usize) -> Vec<f32> {
    hound::WavReader::open(dir.join(format!("{voice}_{n}.wav"))).unwrap().samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect()
}

#[test]
#[ignore = "needs both models, ONNX Runtime and the clips"]
fn remembered_voices_are_named_in_a_new_meeting_and_a_stranger_is_not() {
    let clips = env("MEETESH_PEOPLE_CLIPS");
    let embedder = SpeakerEmbedder::load(&env("MEETESH_EMBED_MODEL")).unwrap();

    // remember two people from clips 0 to 2 of each
    let profiles: Vec<Profile> = ["ryan", "amy"]
        .iter()
        .enumerate()
        .map(|(id, v)| Profile { person_id: id as i64, name: v.to_string(), samples: (0..3).map(|n| embedder.embed(&clip(&clips, v, n)).unwrap()).collect() })
        .collect();

    // a new meeting with different sentences: ryan, amy, then a stranger (joe), each three times, with pauses
    let (mut audio, mut order) = (vec![], vec![]);
    for round in 3..6 {
        for v in ["ryan", "amy", "joe"] {
            audio.extend(vec![0.0f32; 16_000 / 2]);
            audio.extend(clip(&clips, v, round));
            order.push(v);
        }
    }
    let track = std::env::temp_dir().join(format!("meetesh-people-real-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&track);
    let mut w = SegmentWriter::with_segment_seconds(&track, 20).unwrap();
    w.push(&audio).unwrap();
    w.finish().unwrap();

    let turns = diarize_with_model(&env("MEETESH_DIAR_MODEL"), &track, &AtomicBool::new(false), |_| {}).unwrap();
    let prints = embed_speakers(&embedder, &track, &turns).unwrap();
    println!("{} speakers found: {:?}", prints.len(), prints.iter().map(|p| (p.speaker, p.seconds.round())).collect::<Vec<_>>());
    assert_eq!(prints.len(), 3, "three voices in the meeting");

    // speakers are numbered by first speech: ryan, amy, joe
    let names: Vec<Option<String>> = prints.iter().map(|p| best_match(&p.embedding, &profiles, 0.6, 0.1).map(|m| m.name)).collect();
    println!("matches: {names:?}");
    assert_eq!(names[0].as_deref(), Some("ryan"));
    assert_eq!(names[1].as_deref(), Some("amy"));
    assert_eq!(names[2], None, "a voice nobody remembered stays unnamed");
    std::fs::remove_dir_all(track).ok();
}
