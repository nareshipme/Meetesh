fn main() {
    link_clang_runtime_on_macos();
    tauri_build::build()
}

/// llama.cpp's Metal code asks "is macOS at least version N?" at run time (`@available`) when the app targets
/// an older macOS than the one it was written for, and clang turns that into a call to
/// `___isPlatformVersionAtLeast`. That function lives in clang's own runtime library, which Rust's link step
/// does not add by itself, so a release build (Tauri targets macOS 13) failed with "symbol(s) not found".
/// Linking the runtime library fixes it and is harmless when nothing needs it.
fn link_clang_runtime_on_macos() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let Ok(out) = std::process::Command::new("clang").arg("--print-resource-dir").output() else {
        println!("cargo:warning=could not ask clang for its runtime library; the Metal build may fail to link");
        return;
    };
    let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let lib_dir = format!("{dir}/lib/darwin");
    if std::path::Path::new(&format!("{lib_dir}/libclang_rt.osx.a")).exists() {
        println!("cargo:rustc-link-search=native={lib_dir}");
        println!("cargo:rustc-link-lib=static=clang_rt.osx");
    } else {
        println!("cargo:warning=libclang_rt.osx.a not found in {lib_dir}");
    }
}
