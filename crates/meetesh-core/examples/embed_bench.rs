//! Measure the voice-fingerprint model: do clips of one voice score high against each other and clips of different
//! voices low, and can a remembered voice be recognised while a never-heard voice stays unknown?
//!
//!   ORT_DYLIB_PATH=/path/libonnxruntime.so cargo run --release -p meetesh-core --features parakeet-dynamic \
//!     --example embed_bench -- voxceleb_resnet34.onnx clips_dir
//!
//! `clips_dir` holds 16 kHz mono WAVs named `<voice>_<n>.wav` (`docs/bench/people/make_clips.py` makes them).

#[cfg(has_parakeet)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use meetesh_core::people::{average, best_match, cosine, Embedder, Profile, SpeakerEmbedder};
    use std::collections::BTreeMap;
    use std::time::Instant;

    let args: Vec<String> = std::env::args().collect();
    let (model, dir) = (&args[1], &args[2]);
    let enrolled_voices: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(6);

    let mut clips: Vec<(String, usize, Vec<f32>)> = vec![];
    let mut files: Vec<_> = std::fs::read_dir(dir)?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "wav")).collect();
    files.sort();
    for p in files {
        let stem = p.file_stem().unwrap().to_string_lossy().to_string();
        let (voice, n) = stem.rsplit_once('_').ok_or("name clips <voice>_<n>.wav")?;
        let samples: Vec<f32> = hound::WavReader::open(&p)?.samples::<i16>().map(|s| s.map(|s| s as f32 / 32768.0)).collect::<Result<_, _>>()?;
        clips.push((voice.to_string(), n.parse()?, samples));
    }
    let secs: f32 = clips.iter().map(|c| c.2.len() as f32 / 16_000.0).sum();
    println!("{} clips, {} voices, {:.0} s of speech", clips.len(), clips.iter().map(|c| c.0.clone()).collect::<std::collections::BTreeSet<_>>().len(), secs);

    let e = SpeakerEmbedder::load(std::path::Path::new(model))?;
    let t = Instant::now();
    let embs: Vec<Vec<f32>> = clips.iter().map(|c| e.embed(&c.2)).collect::<Result<_, _>>()?;
    let took = t.elapsed().as_secs_f32();
    println!("fingerprints: {:.2} s for {:.0} s of speech ({:.0}x real time)\n", took, secs, secs / took);

    // 1. same voice against different voice
    let (mut same, mut diff) = (vec![], vec![]);
    for i in 0..clips.len() {
        for j in i + 1..clips.len() {
            let s = cosine(&embs[i], &embs[j]);
            if clips[i].0 == clips[j].0 { same.push(s) } else { diff.push(s) }
        }
    }
    let stats = |v: &Vec<f32>| {
        let mut s = v.clone();
        s.sort_by(|a, b| a.total_cmp(b));
        (s[0], s[s.len() / 20], s[s.len() / 2], s[s.len() * 19 / 20], s[s.len() - 1])
    };
    let (a, b) = (stats(&same), stats(&diff));
    println!("same voice  ({} pairs): min {:.2}  5% {:.2}  median {:.2}  95% {:.2}  max {:.2}", same.len(), a.0, a.1, a.2, a.3, a.4);
    println!("other voice ({} pairs): min {:.2}  5% {:.2}  median {:.2}  95% {:.2}  max {:.2}", diff.len(), b.0, b.1, b.2, b.3, b.4);
    let mut eer = (1.0f32, 0.0f32);
    for k in 0..=200 {
        let thr = k as f32 / 200.0;
        let far = diff.iter().filter(|&&s| s >= thr).count() as f32 / diff.len() as f32;
        let frr = same.iter().filter(|&&s| s < thr).count() as f32 / same.len() as f32;
        if (far - frr).abs() < (eer.0 - eer.1).abs() { eer = (far, frr) }
        if k % 20 == 10 { println!("  threshold {thr:.2}: wrong voice accepted {:5.1}%  right voice rejected {:5.1}%", far * 100.0, frr * 100.0) }
    }
    println!("  equal error rate about {:.1}%\n", (eer.0 + eer.1) * 50.0);

    // 2. remembering: enrol the first voices from their first 3 clips, then identify the rest and the never-heard voices
    let voices: Vec<String> = clips.iter().map(|c| c.0.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let enrolled: Vec<&String> = voices.iter().take(enrolled_voices).collect();
    let profiles: Vec<Profile> = enrolled
        .iter()
        .enumerate()
        .map(|(id, v)| Profile { person_id: id as i64, name: (*v).clone(), samples: clips.iter().zip(&embs).filter(|(c, _)| &c.0 == *v && c.1 < 3).map(|(_, e)| e.clone()).collect() })
        .collect();
    let mut by_voice: BTreeMap<&str, Vec<&Vec<f32>>> = BTreeMap::new();
    for (c, e) in clips.iter().zip(&embs) {
        if c.1 >= 3 || !enrolled.contains(&&c.0) { by_voice.entry(&c.0).or_default().push(e) }
    }
    println!("enrolled {} voices from 3 clips each; {} never heard", enrolled.len(), voices.len() - enrolled.len());
    println!("  threshold margin | remembered voices: right / wrong / not recognised | never-heard voices: wrongly named");
    for thr in [0.30f32, 0.40, 0.50, 0.60, 0.70] {
        for margin in [0.0f32, 0.05, 0.10] {
            let (mut right, mut wrong, mut none, mut fa, mut unk) = (0, 0, 0, 0, 0);
            for (v, list) in &by_voice {
                for e in list {
                    let m = best_match(e, &profiles, thr, margin);
                    if enrolled.iter().any(|x| x.as_str() == *v) {
                        match m { Some(m) if m.name == *v => right += 1, Some(_) => wrong += 1, None => none += 1 }
                    } else {
                        unk += 1;
                        if m.is_some() { fa += 1 }
                    }
                }
            }
            println!("  {thr:.2}      {margin:.2}   |  {right:3} / {wrong:3} / {none:3}                             |  {fa:3} of {unk}");
        }
    }
    let _ = average;
    Ok(())
}

#[cfg(not(has_parakeet))]
fn main() {}
