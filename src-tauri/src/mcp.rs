//! `Meetesh --mcp`: the app's own program, run by another app, answers on standard input and output with the
//! MCP server from the core (no window, no models, read-only). See `meetesh_core::mcp`.
//! `meetesh meetings` and the other commands print one answer and end. See `meetesh_core::cli`.

use std::io::Write;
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

/// Run one command (`meetesh meetings`) and print the answer. Returns the process exit code.
pub fn run_command(args: &[String]) -> i32 {
    #[cfg(windows)]
    attach_console();
    let Some(dir) = data_dir(args) else {
        eprintln!("meetesh: cannot tell where Meetesh keeps its data; pass --data-dir <folder>");
        return 2;
    };
    let o = meetesh_core::cli::run(&dir.join("meetesh.db"), args);
    // Not `print!`: it panics when the reader has gone (`meetesh meetings | head`).
    let _ = std::io::stdout().write_all(o.out.as_bytes()).and_then(|()| std::io::stdout().flush());
    let _ = std::io::stderr().write_all(o.err.as_bytes());
    o.code
}

/// On Windows the app is a windowed program, which starts without a console: typed into a terminal it would print
/// nothing. Use the terminal's console, unless the output already goes somewhere (a pipe or a file, as with an agent).
#[cfg(windows)]
fn attach_console() {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    if std::io::stdout().as_raw_handle().is_null() {
        // Safety: a plain system call without pointers; it fails harmlessly when the parent has no console.
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}
