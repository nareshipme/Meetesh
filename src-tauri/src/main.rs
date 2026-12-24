// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `Meetesh --mcp` is run by another app (an AI assistant) and talks over standard input and output.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--mcp") {
        std::process::exit(meetesh_lib::run_mcp(&args));
    }
    // `meetesh meetings`, `meetesh search ...`: the same answers as text, for an AI agent without MCP.
    if meetesh_lib::is_command(&args) {
        std::process::exit(meetesh_lib::run_command(&args));
    }
    meetesh_lib::run()
}
