fn main() {
    // The Parakeet engine needs ONNX Runtime, which has no prebuilt library for Intel Macs. On those the
    // `parakeet` features are accepted but do nothing, so the app builds and uses Whisper.
    println!("cargo::rustc-check-cfg=cfg(has_parakeet)");
    let asked = std::env::var_os("CARGO_FEATURE_PARAKEET_ENGINE").is_some();
    let intel_mac = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") && std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64");
    if asked && !intel_mac {
        println!("cargo:rustc-cfg=has_parakeet");
    }
}
