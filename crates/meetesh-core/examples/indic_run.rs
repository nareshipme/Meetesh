//! Run an IndicConformer model on 16 kHz mono WAV files and print the text (a manual check, and the
//! source of the numbers in docs/bench/languages). Needs ONNX Runtime (feature `parakeet` or
//! `parakeet-dynamic` with ORT_DYLIB_PATH).
//!
//! `cargo run --release -p meetesh-core --features parakeet-dynamic --example indic_run -- <model dir> <model file> <wav>...`

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!("usage: indic_run <model dir> <model file> <wav>...");
        std::process::exit(2);
    }
    let t = meetesh_core::asr::load_indic("indic", std::path::Path::new(&args[0]), &args[1]).expect("load");
    for wav in &args[2..] {
        let mut r = hound::WavReader::open(wav).expect("open wav");
        let spec = r.spec();
        assert_eq!((spec.sample_rate, spec.channels), (16_000, 1), "16 kHz mono only");
        let samples: Vec<f32> = r.samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect();
        let start = std::time::Instant::now();
        let segs = t.transcribe(&samples).expect("transcribe");
        let secs = start.elapsed().as_secs_f32();
        let text = segs.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
        println!("{}\t{:.2}\t{}", wav, secs / (samples.len() as f32 / 16_000.0), text);
    }
}
