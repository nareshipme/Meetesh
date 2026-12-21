fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut r = hound::WavReader::open(&a[0]).unwrap();
    let s: Vec<f32> = r.samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect();
    let (m, f) = meetesh_core::asr::indic::Features::new().compute(&s);
    let bytes: Vec<u8> = m.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(&a[1], bytes).unwrap();
    println!("{f}");
}
