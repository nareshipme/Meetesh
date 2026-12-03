//! `Meetesh --mcp`: the app's own program, run by another app, answers on standard input and output with the
//! MCP server from the core (no window, no models, read-only). See `meetesh_core::mcp`.

use std::path::PathBuf;

const IDENTIFIER: &str = "app.meetesh.desktop";

/// Where the app keeps its data (the same folder Tauri uses), or the folder given with `--data-dir` /
/// `MEETESH_DATA_DIR`.
pub fn data_dir(args: &[String]) -> Option<PathBuf> {
    if let Some(i) = args.iter().position(|a| a == "--data-dir") {
        return args.get(i + 1).map(PathBuf::from);
    }
    if let Some(d) = std::env::var_os("MEETESH_DATA_DIR") {
        return Some(PathBuf::from(d));
    }
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    #[cfg(target_os = "macos")]
    return var("HOME").map(|h| h.join("Library/Application Support").join(IDENTIFIER));
    #[cfg(target_os = "windows")]
    return var("APPDATA").map(|a| a.join(IDENTIFIER));
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share"))).map(|d| d.join(IDENTIFIER));
}

/// Serve until the other app closes the connection. Returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    let Some(dir) = data_dir(args) else {
        eprintln!("meetesh --mcp: cannot tell where Meetesh keeps its data; pass --data-dir <folder>");
        return 2;
    };
    let db = dir.join("meetesh.db");
    let stdin = std::io::stdin();
    match meetesh_core::mcp::serve(&db, stdin.lock(), std::io::stdout()) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("meetesh --mcp: {e}");
            1
        }
    }
}
