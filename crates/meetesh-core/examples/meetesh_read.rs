//! Read Meetesh meetings from the local database, for an assistant that cannot use MCP servers (the
//! `meetesh-read` skill in `skills/meetesh-read/`). It opens the database read-only and runs the same
//! read-only tools as the MCP server, so the opt-in switch in Settings applies here too.
//!
//! Usage: `cargo run -p meetesh-core --example meetesh_read -- <path to meetesh.db> <tool> ['{"json": "args"}']`
//! Tools: list_meetings, search_meetings, get_meeting, get_live_meeting, list_tracks, get_track, open_actions.
//! Prints the answer to standard output; on a refusal or error prints the message to standard error and exits 1.

use std::path::Path;

use meetesh_core::mcp;
use serde_json::{json, Value};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 || args.len() > 3 {
        eprintln!(
            "usage: meetesh_read <path to meetesh.db> <tool> [json arguments]\ntools: {}",
            mcp::tool_names().join(", ")
        );
        std::process::exit(2);
    }
    let input: Value = match args.get(2) {
        Some(text) => match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("the arguments are not JSON: {e}");
                std::process::exit(2);
            }
        },
        None => json!({}),
    };
    match mcp::read_tool(Path::new(&args[0]), &args[1], &input) {
        Ok(text) => println!("{text}"),
        Err(text) => {
            eprintln!("{text}");
            std::process::exit(1);
        }
    }
}
