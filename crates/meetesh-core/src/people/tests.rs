use super::*;

/// Unit vector along one axis, a stand-in for "a voice".
fn voice(axis: usize) -> Vec<f32> {
    let mut v = vec![0.0; EMBED_DIM];
    v[axis] = 1.0;
    v
}
/// A voice nudged a little towards another one: the same person on another day.
fn drift(axis: usize, towards: usize, amount: f32) -> Vec<f32> {
    let mut v = voice(axis);
    v[towards] = amount;
    normalize(&mut v);
    v
}
fn person(id: i64, name: &str, samples: Vec<Vec<f32>>) -> Profile {
    Profile { person_id: id, name: name.into(), samples }
}

#[test]
fn cosine_is_one_for_the_same_voice_and_zero_for_unrelated_ones() {
    assert!((cosine(&voice(0), &voice(0)) - 1.0).abs() < 1e-6);
    assert!(cosine(&voice(0), &voice(1)).abs() < 1e-6);
    assert_eq!(cosine(&vec![0.0; 4], &voice(0)[..4]), 0.0, "silence matches nothing");
}

#[test]
fn an_average_is_weighted_by_speech_and_stays_unit_length() {
    let a = average(&[(voice(0), 9.0), (voice(1), 1.0)]).unwrap();
    assert!((a.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 1e-5);
    assert!(a[0] > 5.0 * a[1], "nine seconds of one voice outweigh one of another");
    assert!(average(&[]).is_none());
    assert!(average(&[(vec![1.0, 0.0], 1.0), (vec![1.0], 1.0)]).is_none(), "different sizes are refused");
}

#[test]
fn the_closest_remembered_person_is_suggested_when_clearly_close() {
    let people = [person(1, "Priya", vec![voice(0), drift(0, 5, 0.1)]), person(2, "Sam", vec![voice(1)])];
    let m = best_match(&drift(0, 7, 0.2), &people, 0.6, 0.1).unwrap();
    assert_eq!((m.person_id, m.name.as_str()), (1, "Priya"));
    assert!(m.score > 0.9 && m.runner_up < 0.2);
}

#[test]
fn an_unknown_voice_stays_unknown() {
    let people = [person(1, "Priya", vec![voice(0)]), person(2, "Sam", vec![voice(1)])];
    assert!(best_match(&voice(9), &people, 0.6, 0.1).is_none(), "nobody is close");
    assert!(best_match(&voice(9), &[], 0.6, 0.1).is_none(), "nobody is remembered");
    assert!(best_match(&voice(0), &[person(3, "Nobody", vec![])], 0.6, 0.1).is_none(), "a person with no fingerprints cannot match");
}

#[test]
fn a_close_call_between_two_people_is_not_guessed() {
    // a voice that sounds equally like both
    let mut e = voice(0);
    e[1] = 1.0;
    normalize(&mut e);
    let people = [person(1, "Priya", vec![voice(0)]), person(2, "Sam", vec![voice(1)])];
    assert!(best_match(&e, &people, 0.5, 0.1).is_none());
    assert!(best_match(&e, &people, 0.5, 0.0).is_some(), "without a margin it would pick one");
}

#[test]
fn the_threshold_is_honoured() {
    let people = [person(1, "Priya", vec![voice(0)])];
    let far = drift(0, 1, 1.5); // cosine about 0.55
    assert!(best_match(&far, &people, 0.5, 0.0).is_some());
    assert!(best_match(&far, &people, 0.7, 0.0).is_none());
}

fn turn(speaker: u8, start_s: f32, end_s: f32) -> Turn {
    Turn { speaker, start_ms: (start_s * 1000.0) as i64, end_ms: (end_s * 1000.0) as i64 }
}

#[test]
fn short_turns_are_skipped_and_the_longest_come_first_up_to_the_cap() {
    let t = [turn(0, 0.0, 1.0), turn(0, 2.0, 12.0), turn(0, 20.0, 50.0), turn(0, 60.0, 90.0), turn(1, 100.0, 103.0)];
    let c = choose_turns(&t);
    // speaker 0: the 30 s turns first (30 + 30 = 60 s, past the cap), the 1 s turn never, the 10 s turn not needed
    let s0: Vec<_> = c.iter().filter(|c| c.0 == 0).collect();
    assert_eq!(s0.len(), 2);
    assert!(s0.iter().all(|c| (c.2 - c.1) / 16_000 == 30));
    assert!(c.windows(2).all(|w| w[0].1 <= w[1].1), "in time order");
    assert_eq!(c.iter().filter(|c| c.0 == 1).count(), 1);
}

/// A stand-in model: the fingerprint is the audio's level, so each "voice" (a constant level) has its own.
struct ByLevel;
impl Embedder for ByLevel {
    fn embed(&self, samples: &[f32]) -> Result<Vec<f32>> {
        let level = samples.iter().map(|s| s.abs()).sum::<f32>() / samples.len() as f32;
        Ok(voice((level * 10.0).round() as usize))
    }
}

#[test]
fn each_speaker_gets_a_fingerprint_from_their_own_turns_and_a_barely_heard_one_gets_none() {
    use crate::audio::wav::SegmentWriter;
    let dir = std::env::temp_dir().join(format!("meetesh-people-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // 0-10 s: voice A (level 0.1), 10-20 s: voice B (0.2), 20-22 s: voice C (0.3, too little)
    let mut audio = vec![0.1f32; 16_000 * 10];
    audio.extend(vec![0.2f32; 16_000 * 10]);
    audio.extend(vec![0.3f32; 16_000 * 2]);
    let mut w = SegmentWriter::with_segment_seconds(&dir, 7).unwrap(); // several segments: turns cross their edges
    w.push(&audio).unwrap();
    w.finish().unwrap();
    let turns = [turn(0, 0.0, 10.0), turn(1, 10.0, 20.0), turn(2, 20.0, 22.0)];
    let prints = embed_speakers(&ByLevel, &dir, &turns).unwrap();
    assert_eq!(prints.iter().map(|p| p.speaker).collect::<Vec<_>>(), [0, 1], "speaker 2 has under 4 s");
    assert!(cosine(&prints[0].embedding, &voice(1)) > 0.99, "speaker 0 is level 0.1");
    assert!(cosine(&prints[1].embedding, &voice(2)) > 0.99, "speaker 1 is level 0.2");
    assert!((prints[0].seconds - 10.0).abs() < 0.1);
    std::fs::remove_dir_all(dir).ok();
}
