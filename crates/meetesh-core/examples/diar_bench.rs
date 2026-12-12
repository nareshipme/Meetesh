//! Measure speaker diarization (Sortformer v3) on a WAV file: how long it takes, how much memory, and who it
//! says spoke when. Prints one JSON object. Scoring against a known conversation is done by the caller.
//!
//!   ORT_DYLIB_PATH=/path/libonnxruntime.so cargo run --release -p meetesh-core \
//!     --features parakeet-dynamic --example diar_bench -- audio.wav model.onnx [offline|low|very-low|ultra] [stream]

#[cfg(feature = "parakeet-engine")]
fn peak_rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmHWM:")).map(str::to_string))
        .and_then(|l| l.split_whitespace().nth(1).and_then(|n| n.parse::<f64>().ok()))
        .map_or(0.0, |kb| kb / 1024.0)
}

#[cfg(feature = "parakeet-engine")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use parakeet_rs::sortformer::{DiarizationConfig, Sortformer, StreamingProfile};
    use parakeet_rs::ExecutionConfig;
    use std::time::Instant;

    let args: Vec<String> = std::env::args().collect();
    let (wav, model) = (&args[1], &args[2]);
    let profile = match args.get(3).map(String::as_str).unwrap_or("offline") {
        "low" => StreamingProfile::low_latency(),
        "very-low" => StreamingProfile::very_low_latency(),
        "ultra" => StreamingProfile::ultra_low_latency(),
        _ => StreamingProfile::offline(),
    };
    let mut reader = hound::WavReader::open(wav)?;
    let audio: Vec<f32> = reader.samples::<i16>().map(|s| s.map(|s| s as f32 / 32768.0)).collect::<Result<_, _>>()?;
    let secs = audio.len() as f64 / 16_000.0;

    let t = Instant::now();
    let mut config = ExecutionConfig::new().with_environment(parakeet_rs::ort::init().build()?);
    // DIAR_THREADS=n: let the model use n threads (default: ONNX Runtime's choice, all cores).
    if let Some(n) = std::env::var("DIAR_THREADS").ok().and_then(|v| v.parse::<usize>().ok()) {
        config = config.with_intra_threads(n).with_inter_threads(1);
    }
    let mut d = Sortformer::with_config(model, Some(config), DiarizationConfig::default())?;
    d.set_profile(profile)?;
    let load = t.elapsed().as_secs_f64();
    let t = Instant::now();
    // "stream": feed the audio in 10 s pieces, the way a long meeting would be processed with bounded memory.
    // After each piece: how much audio was fed, how long it took in all, and how far the labels reach. The gap between
    // the audio fed and the end of the newest label is how long a person waits for a speaker label (the label lag).
    let mut trace: Vec<String> = vec![];
    let piece_s: usize = std::env::var("PIECE_S").ok().and_then(|v| v.parse().ok()).unwrap_or(10);
    let segs = if args.get(4).map(String::as_str) == Some("stream") {
        let mut all = vec![];
        let mut fed = 0usize;
        for piece in audio.chunks(16_000 * piece_s) {
            all.extend(d.feed(piece)?);
            fed += piece.len();
            // PACE=1: feed at the speed of a microphone (wait until the audio fed so far has "happened"), so the CPU use
            // is what a live meeting would cause instead of the model running flat out.
            if std::env::var_os("PACE").is_some() {
                let due = std::time::Duration::from_secs_f64(fed as f64 / 16_000.0);
                if let Some(wait) = due.checked_sub(t.elapsed()) {
                    std::thread::sleep(wait);
                }
            }
            let reach = all.iter().map(|s: &parakeet_rs::sortformer::SpeakerSegment| s.end).max().unwrap_or(0);
            trace.push(format!("{{\"fed_s\":{:.1},\"wall_s\":{:.2},\"labelled_to_s\":{:.1}}}", fed as f64 / 16_000.0, t.elapsed().as_secs_f64(), reach as f64 / 16_000.0));
        }
        all.extend(d.flush()?);
        all
    } else {
        d.diarize(audio, 16_000, 1)?
    };
    let run = t.elapsed().as_secs_f64();
    let list: Vec<String> = segs
        .iter()
        .map(|s| format!("{{\"speaker\":{},\"start\":{:.3},\"end\":{:.3}}}", s.speaker_id, s.start as f64 / 16_000.0, s.end as f64 / 16_000.0))
        .collect();
    println!(
        "{{\"audio_s\":{secs:.1},\"load_s\":{load:.2},\"run_s\":{run:.2},\"realtime_x\":{:.1},\"peak_rss_mb\":{:.0},\"trace\":[{}],\"segments\":[{}]}}",
        secs / run,
        peak_rss_mb(),
        trace.join(","),
        list.join(",")
    );
    Ok(())
}

#[cfg(not(feature = "parakeet-engine"))]
fn main() {}
