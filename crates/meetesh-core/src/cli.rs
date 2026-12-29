//! The `meetesh` command: `meetesh meetings`, `meetesh search acme pricing`, ... for AI agents (and people) that
//! can run a program but cannot use MCP. It is the app's own program, run with a word after it, and prints text.
//!
//! Every answer comes from `mcp::read_tool`, so the "Let other apps read my meetings" switch, the read-only
//! connection and the wording are the same as for MCP. The screens say "threads", so the command does too; the
//! tools underneath still say "track".

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::mcp;

pub const HELP: &str = "\
Read your Meetesh meetings from the command line. Read-only: it cannot record, change or delete anything.

  meetesh meetings [--limit 20]            the most recent meetings, newest first
  meetesh search <words> [--thread <id>]   find meetings; every word must appear
  meetesh show <meeting id>                one meeting: notes, action items, transcript
  meetesh live [--lines 40]                the meeting being recorded right now
  meetesh threads                          your threads of work
  meetesh thread <id or name>              one thread: where it stands, open actions, history
  meetesh actions [--thread <id>]          open action items

Add --data-dir <folder> if Meetesh keeps its data somewhere unusual.
Needs Settings > Other apps > \"Let other apps read my meetings\" turned on in Meetesh.
";

/// What the command printed and the code it ends with: 0 answered, 1 refused or not found, 2 not understood.
#[derive(Debug, PartialEq)]
pub struct Output {
    pub code: i32,
    pub out: String,
    pub err: String,
}

/// The arguments without `--data-dir <folder>`, which the shell reads itself.
fn without_data_dir(args: &[String]) -> Vec<&str> {
    let mut rest = vec![];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--data-dir" {
            it.next();
        } else {
            rest.push(a.as_str());
        }
    }
    rest
}

/// Was the program started as a command? Anything that starts with a plain word, or asks for help. Other flags
/// (macOS adds some of its own when it opens an app) open the window as usual.
pub fn is_command(args: &[String]) -> bool {
    without_data_dir(args).first().is_some_and(|a| !a.starts_with('-') || *a == "--help" || *a == "-h")
}

/// Turn the words into one read-only tool and its arguments. `Ok(None)` means "show the help".
fn parse(args: &[&str]) -> Result<Option<(&'static str, Value)>, String> {
    let Some((&command, rest)) = args.split_first() else { return Ok(None) };
    let (tool, flags): (&'static str, &[(&str, &str)]) = match command {
        "help" | "--help" | "-h" => return Ok(None),
        "meetings" => ("list_meetings", &[("--limit", "limit")]),
        "search" => ("search_meetings", &[("--thread", "track_id")]),
        "show" => ("get_meeting", &[]),
        "live" => ("get_live_meeting", &[("--lines", "lines")]),
        "threads" => ("list_tracks", &[]),
        "thread" => ("get_track", &[("--history", "history")]),
        "actions" => ("open_actions", &[("--thread", "track_id")]),
        other => return Err(format!("Unknown command \"{other}\".")),
    };
    let mut out = Map::new();
    let mut words = vec![];
    let mut it = rest.iter();
    while let Some(&a) = it.next() {
        if a == "--help" || a == "-h" {
            return Ok(None);
        }
        if !a.starts_with("--") {
            words.push(a);
            continue;
        }
        let (flag, inline) = a.split_once('=').map_or((a, None), |(f, v)| (f, Some(v)));
        let Some((_, key)) = flags.iter().find(|(f, _)| *f == flag) else {
            return Err(format!("\"meetesh {command}\" has no option {flag}."));
        };
        let value = inline.or_else(|| it.next().copied()).unwrap_or("");
        let n: i64 = value.parse().map_err(|_| format!("{flag} needs a whole number."))?;
        out.insert(key.to_string(), json!(n));
    }
    let text = words.join(" ");
    let text = text.trim();
    match command {
        "search" if text.is_empty() => return Err("Say what to search for, for example: meetesh search acme pricing".into()),
        "search" => {
            out.insert("query".into(), json!(text));
        }
        "show" => {
            let id: i64 = text.parse().map_err(|_| "Give a meeting id, for example: meetesh show 12 (\"meetesh meetings\" lists them)".to_string())?;
            out.insert("id".into(), json!(id));
        }
        "thread" if text.is_empty() => return Err("Give a thread id or part of its name (\"meetesh threads\" lists them).".into()),
        "thread" => match text.parse::<i64>() {
            Ok(id) => drop(out.insert("id".into(), json!(id))),
            Err(_) => drop(out.insert("name".into(), json!(text))),
        },
        _ if !text.is_empty() => return Err(format!("\"meetesh {command}\" does not take \"{text}\".")),
        _ => {}
    }
    Ok(Some((tool, Value::Object(out))))
}

/// Run the command against the database file.
pub fn run(db_path: &Path, args: &[String]) -> Output {
    let (tool, input) = match parse(&without_data_dir(args)) {
        Ok(Some(x)) => x,
        Ok(None) => return Output { code: 0, out: HELP.into(), err: String::new() },
        Err(e) => return Output { code: 2, out: String::new(), err: format!("{e}\n\n{HELP}") },
    };
    if !db_path.exists() {
        let err = format!("No Meetesh data at {}. Open Meetesh once, or pass --data-dir <folder>.\n", db_path.display());
        return Output { code: 1, out: String::new(), err };
    }
    match mcp::read_tool(db_path, tool, &input) {
        Ok(t) => Output { code: 0, out: format!("{}\n", t.trim_end()), err: String::new() },
        Err(t) => Output { code: 1, out: String::new(), err: format!("{}\n", t.trim_end()) },
    }
}

/// Text to paste into an AI agent so it knows the command. `program` is where Meetesh is on this computer.
pub fn agent_instructions(program: &str, windows: bool) -> String {
    // PowerShell needs `&` to run a quoted path, and only waits for a windowed program when its output is piped on.
    let line = |rest: &str| if windows { format!("& \"{program}\" {rest} | Out-String") } else { format!("\"{program}\" {rest}") };
    let rows = [
        ("meetings", "the most recent meetings, with their ids"),
        ("search acme pricing", "find meetings; every word must appear"),
        ("show 12", "one meeting by id: notes, action items, transcript"),
        ("live", "the meeting being recorded right now"),
        ("threads", "my threads of work"),
        ("thread acme", "where one thread stands, by name or id"),
        ("actions", "open action items"),
    ];
    let mut out = String::from("You can read my Meetesh meetings by running these commands on this computer");
    out += if windows { " (in PowerShell). " } else { ". " };
    out += "They only read; they cannot record, change or delete anything.\n\n";
    for (rest, what) in rows {
        out += &format!("- {}\n  {what}\n", line(rest));
    }
    out + "\n" + mcp::AGENT_RULES
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tests::fixture;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    fn parsed(line: &str) -> Result<Option<(&'static str, Value)>, String> {
        parse(&line.split_whitespace().collect::<Vec<_>>())
    }

    #[test]
    fn words_become_the_right_question() {
        for (line, tool, input) in [
            ("meetings", "list_meetings", json!({})),
            ("meetings --limit 5", "list_meetings", json!({"limit": 5})),
            ("search acme pricing --thread=2", "search_meetings", json!({"query": "acme pricing", "track_id": 2})),
            ("show 12", "get_meeting", json!({"id": 12})),
            ("live --lines 10", "get_live_meeting", json!({"lines": 10})),
            ("threads", "list_tracks", json!({})),
            ("thread 3", "get_track", json!({"id": 3})),
            ("thread Acme contract --history 9", "get_track", json!({"name": "Acme contract", "history": 9})),
            ("actions --thread 3", "open_actions", json!({"track_id": 3})),
        ] {
            assert_eq!(parsed(line), Ok(Some((tool, input))), "{line}");
        }
        for tool in ["list_meetings", "search_meetings", "get_meeting", "get_live_meeting", "list_tracks", "get_track", "open_actions"] {
            assert!(mcp::tool_names().iter().any(|t| t == tool), "{tool} no longer exists");
        }
    }

    #[test]
    fn mistakes_are_explained() {
        for line in ["delete 3", "search", "show", "show acme", "thread", "meetings --limit", "meetings --limit x", "meetings --all", "threads acme"] {
            assert!(parsed(line).is_err(), "{line}");
            assert_eq!(run(Path::new("/nowhere/m.db"), &args(line)).code, 2, "{line}");
        }
    }

    #[test]
    fn only_words_and_help_count_as_a_command() {
        for (line, yes) in [("", false), ("-psn_0_123", false), ("--data-dir /tmp/x", false), ("--data-dir /tmp/x meetings", true), ("meetings", true), ("nonsense", true), ("--help", true), ("-h", true)] {
            assert_eq!(is_command(&args(line)), yes, "{line}");
        }
    }

    #[test]
    fn answers_from_the_database_and_respects_the_switch() {
        let (on, id, _) = fixture(true);
        let shown = run(&on, &args(&format!("show {id}")));
        assert!(shown.code == 0 && shown.out.contains("pineapple budget") && shown.err.is_empty(), "{shown:?}");
        assert!(run(&on, &args("search pineapple")).out.contains("Budget review"));
        assert!(run(&on, &args("live")).out.contains("second live line"));
        assert_eq!(run(&on, &args("show 999")).code, 1);

        let (off, id, _) = fixture(false);
        let refused = run(&off, &args(&format!("show {id}")));
        assert!(refused.code == 1 && refused.out.is_empty() && refused.err.contains("Let other apps read my meetings"), "{refused:?}");
    }

    #[test]
    fn a_missing_database_is_named_and_not_created() {
        let path = std::env::temp_dir().join("meetesh-cli-missing").join("none.db");
        let o = run(&path, &args("meetings"));
        assert!(o.code == 1 && o.err.contains("none.db"));
        assert!(!path.exists());
    }

    #[test]
    fn instructions_quote_the_program() {
        let mac = agent_instructions("/Applications/My Apps/Meetesh", false);
        assert!(mac.contains("- \"/Applications/My Apps/Meetesh\" search acme pricing\n"), "{mac}");
        let win = agent_instructions("C:\\Meetesh\\meetesh.exe", true);
        assert!(win.contains("& \"C:\\Meetesh\\meetesh.exe\" live | Out-String"), "{win}");
    }
}
