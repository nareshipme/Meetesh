//! A small web API on this computer, for scripts and AI agents that can make web requests but cannot use MCP or
//! run a program. `GET http://127.0.0.1:47891/v1/meetings` with the access key answers in plain text.
//!
//! - It listens on 127.0.0.1 only, so nothing outside this computer can connect.
//! - Every request needs the key (another person logged in to this computer can reach the port, but not the key).
//! - The `Host` must be this computer, so a web page cannot reach it by pointing its own name here (DNS rebinding);
//!   no CORS headers are sent, so pages cannot read answers either.
//! - Answers come from `mcp::read_tool`: read-only, and only while "Let other apps read my meetings" is on.
//!
//! It is written on the standard library: a handful of GET addresses does not need a web framework.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::db::Db;
use crate::sync::pairing::{random_hex, same};
use crate::{mcp, Error, Result};

/// Fixed, because the address is pasted into other programs and has to keep working after a restart.
pub const PORT: u16 = 47891;
/// The switch for the API itself ("on"); the reading switch is needed as well.
pub const SETTING: &str = "api.enabled";
const KEY_SETTING: &str = "api.key";

const MAX_HEAD: usize = 16 * 1024;
const MAX_CONNECTIONS: usize = 16;
const TIMEOUT: Duration = Duration::from_secs(5);

const HELP: &str = "\
Meetesh on this computer. Read-only, plain text answers.

GET /v1/meetings?limit=20        the most recent meetings, newest first
GET /v1/meetings/<id>            one meeting: notes, action items, transcript
GET /v1/search?q=acme+pricing    find meetings; every word must appear (&thread=<id> for one thread)
GET /v1/live?lines=40            the meeting being recorded right now
GET /v1/threads                  threads of work
GET /v1/threads/<id>             where one thread stands (or /v1/thread?name=acme)
GET /v1/actions                  open action items (?thread=<id> for one thread)
";

/// The access key, made the first time it is asked for.
pub fn key(db: &Db) -> Result<String> {
    match db.get_setting(KEY_SETTING)?.filter(|k| !k.is_empty()) {
        Some(k) => Ok(k),
        None => new_key(db),
    }
}

/// Replace the key; the old one stops working once the server has the new one (`Server::set_key`).
pub fn new_key(db: &Db) -> Result<String> {
    let k = random_hex(24)?;
    db.set_setting(KEY_SETTING, &k)?;
    Ok(k)
}

/// Text to paste into an AI agent so it knows the API.
pub fn agent_instructions(port: u16, key: &str) -> String {
    let addresses = HELP.split_once("\n\n").map_or(HELP, |(_, rest)| rest);
    format!(
        "You can read my Meetesh meetings from a web address on this computer. It only reads; it cannot record, change or delete anything.\n\n\
         Address: http://127.0.0.1:{port}\nSend this header with every request: Authorization: Bearer {key}\n\n{addresses}\n\
         Example: curl -H \"Authorization: Bearer {key}\" \"http://127.0.0.1:{port}/v1/meetings\"\n\n\
         It works only while Meetesh is open. {}",
        mcp::AGENT_RULES
    )
}

struct Shared {
    db_path: PathBuf,
    key: Mutex<String>,
    stop: AtomicBool,
    open: AtomicUsize,
}

/// The running API. Dropping it stops listening and frees the port.
pub struct Server {
    shared: Arc<Shared>,
    addr: SocketAddr,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    /// Listen on 127.0.0.1 (`port` 0 picks a free one, for tests).
    pub fn start(db_path: &Path, port: u16, key: String) -> Result<Self> {
        if key.is_empty() {
            return Err(Error::Other("the local web API needs an access key".into()));
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .map_err(|e| Error::Other(format!("Could not open port {port} on this computer; another program may be using it ({e}).")))?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared { db_path: db_path.into(), key: Mutex::new(key), stop: AtomicBool::new(false), open: AtomicUsize::new(0) });
        let s = shared.clone();
        let thread = std::thread::Builder::new().name("meetesh-api".into()).spawn(move || accept(&listener, &s))?;
        Ok(Server { shared, addr, thread: Some(thread) })
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    /// Use another key from the next request on.
    pub fn set_key(&self, key: String) {
        *self.shared.key.lock().unwrap_or_else(PoisonError::into_inner) = key;
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // `accept` waits for a connection, so make one to let it see the flag.
        let woken = TcpStream::connect_timeout(&self.addr, Duration::from_secs(1)).is_ok();
        if let Some(t) = self.thread.take().filter(|_| woken) {
            let _ = t.join();
        }
    }
}

/// Counts an open connection for as long as it lives, also if its thread fails.
struct Slot(Arc<Shared>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::SeqCst);
    }
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    for conn in listener.incoming() {
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = conn else {
            std::thread::sleep(Duration::from_millis(50)); // for example out of file handles: do not spin
            continue;
        };
        shared.open.fetch_add(1, Ordering::SeqCst);
        let slot = Slot(shared.clone());
        if shared.open.load(Ordering::SeqCst) > MAX_CONNECTIONS {
            continue; // too many at once: this one is closed
        }
        let _ = std::thread::Builder::new().name("meetesh-api-request".into()).spawn(move || serve(stream, &slot.0));
    }
}

fn serve(mut stream: TcpStream, shared: &Shared) {
    let _ = stream.set_write_timeout(Some(TIMEOUT));
    let (code, body) = match read_head(&mut stream) {
        Some(head) => {
            let key = shared.key.lock().unwrap_or_else(PoisonError::into_inner).clone();
            answer(&shared.db_path, &key, &head)
        }
        None => (400, "Not a request Meetesh understands.".into()),
    };
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Method Not Allowed",
    };
    let extra = match code {
        401 => "WWW-Authenticate: Bearer\r\n",
        405 => "Allow: GET\r\n",
        _ => "",
    };
    let body = format!("{}\n", body.trim_end());
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\n{extra}Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body.as_bytes()));
    // Closing with unread bytes (a request body, too long a request) resets the connection, and the caller may then
    // lose the answer. Say "done", then read a little of what is left.
    let _ = stream.shutdown(Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let mut rest = [0u8; 2048];
    for _ in 0..32 {
        if !matches!(stream.read(&mut rest), Ok(n) if n > 0) {
            break;
        }
    }
}

/// The request line and headers, or `None` if they are too long, too slow or not text.
fn read_head(stream: &mut TcpStream) -> Option<String> {
    let until = Instant::now() + TIMEOUT;
    let mut head = vec![];
    let mut buf = [0u8; 2048];
    loop {
        if let Some(end) = head.windows(4).position(|w| w == b"\r\n\r\n") {
            head.truncate(end);
            return String::from_utf8(head).ok();
        }
        let left = until.saturating_duration_since(Instant::now());
        if head.len() > MAX_HEAD || left.is_zero() {
            return None;
        }
        stream.set_read_timeout(Some(left)).ok()?;
        match stream.read(&mut buf) {
            Ok(n) if n > 0 => head.extend_from_slice(&buf[..n]),
            _ => return None,
        }
    }
}

/// The status and text for one request.
fn answer(db_path: &Path, key: &str, head: &str) -> (u16, String) {
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let headers: Vec<(&str, &str)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim(), v.trim())).collect();
    let header = |name: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map_or("", |(_, v)| *v);

    let host = header("host");
    let name = host.rsplit_once(':').map_or(host, |(h, _)| h);
    if name != "127.0.0.1" && !name.eq_ignore_ascii_case("localhost") {
        return (403, "Use http://127.0.0.1 or http://localhost.".into());
    }
    let sent = header("authorization").split_once(' ').filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer")).map_or("", |(_, k)| k.trim());
    if !same(sent, key) {
        return (401, "Send the access key from Meetesh > Settings > Other apps as \"Authorization: Bearer <key>\".".into());
    }
    if method != "GET" {
        return (405, "Meetesh only answers GET: it can be read, not changed.".into());
    }
    let (tool, args) = match route(target) {
        Ok(Some(x)) => x,
        Ok(None) => return (200, HELP.into()),
        Err(e) => return e,
    };
    match mcp::read_tool(db_path, tool, &args) {
        Ok(t) => (200, t),
        Err(t) if t == mcp::OFF => (403, t),
        Err(t) if args.get("id").is_some() || args.get("name").is_some() => (404, t),
        Err(t) => (400, t),
    }
}

/// Which read-only tool an address asks for. `Ok(None)` is the list of addresses.
fn route(target: &str) -> std::result::Result<Option<(&'static str, Value)>, (u16, String)> {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let id = |text: &str| text.parse::<i64>().map(|n| json!({ "id": n })).map_err(|_| (400, format!("\"{text}\" is not an id.")));
    // (tool, arguments from the path, what may follow the "?": its name here, the tool's name, is it a number)
    let (tool, args, allowed): (&'static str, Value, &[(&str, &str, bool)]) = match parts.as_slice() {
        [] | ["v1"] => return Ok(None),
        ["v1", "meetings"] => ("list_meetings", json!({}), &[("limit", "limit", true)]),
        ["v1", "meetings", n] => ("get_meeting", id(n)?, &[]),
        ["v1", "search"] => ("search_meetings", json!({}), &[("q", "query", false), ("thread", "track_id", true)]),
        ["v1", "live"] => ("get_live_meeting", json!({}), &[("lines", "lines", true)]),
        ["v1", "threads"] => ("list_tracks", json!({}), &[]),
        ["v1", "threads", n] => ("get_track", id(n)?, &[("history", "history", true)]),
        ["v1", "thread"] => ("get_track", json!({}), &[("name", "name", false), ("history", "history", true)]),
        ["v1", "actions"] => ("open_actions", json!({}), &[("thread", "track_id", true)]),
        _ => return Err((404, format!("No such address.\n\n{HELP}"))),
    };
    let mut out: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let Some((_, key, number)) = allowed.iter().find(|(n, _, _)| *n == k) else {
            return Err((400, format!("{path} does not take \"{k}\".")));
        };
        let v = decode(v);
        let value = if *number { json!(v.parse::<i64>().map_err(|_| (400, format!("{k} needs a whole number.")))?) } else { json!(v) };
        out.insert(key.to_string(), value);
    }
    if tool == "search_meetings" && out.get("query").and_then(Value::as_str).map_or(true, |q| q.trim().is_empty()) {
        return Err((400, "Say what to search for: /v1/search?q=acme+pricing".into()));
    }
    Ok(Some((tool, Value::Object(out))))
}

/// `%20` and `+` in the part after "?" back to text.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: Option<&u8>| c.and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(b.get(i + 1)), hex(b.get(i + 2))) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 2;
            }
            (b'+', _, _) => out.push(b' '),
            (c, _, _) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tests::fixture;

    const KEY: &str = "secret";

    fn send(port: u16, raw: &str) -> (u16, String) {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        (out.split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(0), out)
    }

    fn get(port: u16, target: &str) -> (u16, String) {
        send(port, &format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {KEY}\r\n\r\n"))
    }

    #[test]
    fn answers_every_address() {
        let (path, id, _) = fixture(true);
        let t = Db::open(&path).unwrap().create_track("Acme contract", false).unwrap();
        let s = Server::start(&path, 0, KEY.into()).unwrap();
        for (target, has) in [
            ("/".to_string(), "GET /v1/meetings"),
            ("/v1/meetings?limit=5".into(), "Budget review"),
            (format!("/v1/meetings/{id}"), "we agreed the pineapple budget"),
            ("/v1/search?q=pineapple%20budget".into(), "Budget review"),
            ("/v1/search?q=pineapple+budget".into(), "Budget review"),
            ("/v1/live?lines=1".into(), "second live line"),
            ("/v1/threads".into(), "Acme contract"),
            (format!("/v1/threads/{t}"), "# Acme contract"),
            ("/v1/thread?name=acme".into(), "# Acme contract"),
            ("/v1/actions".into(), "No open action items"),
        ] {
            let (code, text) = get(s.port(), &target);
            assert!(code == 200 && text.contains(has), "{target}: {text}");
        }
    }

    #[test]
    fn wrong_requests_say_what_is_wrong() {
        let (path, _, _) = fixture(true);
        let s = Server::start(&path, 0, KEY.into()).unwrap();
        for (target, code) in [("/v1/meetings/999", 404), ("/v1/thread?name=nobody", 404), ("/nope", 404), ("/v1/meetings/x", 400), ("/v1/meetings?limit=x", 400), ("/v1/meetings?all=1", 400), ("/v1/search", 400)] {
            assert_eq!(get(s.port(), target).0, code, "{target}");
        }
        assert_eq!(send(s.port(), "hello\r\n\r\n").0, 403);
        let long = format!("GET /{} HTTP/1.1\r\n", "a".repeat(MAX_HEAD + 2048));
        assert_eq!(send(s.port(), &long).0, 400);
    }

    #[test]
    fn needs_the_key_this_computer_and_get() {
        let (path, _, _) = fixture(true);
        let s = Server::start(&path, 0, KEY.into()).unwrap();
        let ask = |method: &str, host: &str, auth: &str| send(s.port(), &format!("{method} /v1/meetings HTTP/1.1\r\nHost: {host}\r\n{auth}\r\n"));
        let good = "Authorization: Bearer secret\r\n";
        assert_eq!(ask("GET", "localhost:1", good).0, 200);
        for auth in ["", "Authorization: Bearer nope\r\n", "Authorization: Bearer \r\n", "Authorization: secret\r\n", "Authorization: Basic secret\r\n"] {
            let (code, text) = ask("GET", "127.0.0.1", auth);
            assert!(code == 401 && !text.contains("Budget"), "{auth}: {text}");
        }
        for host in ["evil.example", "127.0.0.1.evil.example:80", ""] {
            let (code, text) = ask("GET", host, good);
            assert!(code == 403 && !text.contains("Budget"), "{host}: {text}");
        }
        for method in ["POST", "DELETE", "PUT"] {
            assert_eq!(ask(method, "127.0.0.1", good).0, 405);
        }
        assert!(!ask("GET", "127.0.0.1", good).1.to_lowercase().contains("access-control"));
    }

    #[test]
    fn a_new_key_replaces_the_old_one() {
        let (path, _, _) = fixture(true);
        let db = Db::open(&path).unwrap();
        let first = key(&db).unwrap();
        assert!(first.len() == 48 && key(&db).unwrap() == first, "kept between calls");
        let second = new_key(&db).unwrap();
        assert!(second != first && key(&db).unwrap() == second);
        let s = Server::start(&path, 0, KEY.into()).unwrap();
        s.set_key(second);
        assert_eq!(get(s.port(), "/v1/meetings").0, 401);
        assert!(Server::start(&path, 0, String::new()).is_err(), "never without a key");
    }

    #[test]
    fn the_reading_switch_applies_while_running() {
        let (path, _, _) = fixture(true);
        let s = Server::start(&path, 0, KEY.into()).unwrap();
        assert_eq!(get(s.port(), "/v1/meetings").0, 200);
        Db::open(&path).unwrap().set_setting("feature.mcp", "off").unwrap();
        let (code, text) = get(s.port(), "/v1/meetings");
        assert!(code == 403 && text.contains("Let other apps read my meetings") && !text.contains("Budget"), "{text}");
    }

    #[test]
    fn stopping_frees_the_port_and_a_taken_port_is_an_error() {
        let (path, _, _) = fixture(true);
        let s = Server::start(&path, 0, KEY.into()).unwrap();
        let port = s.port();
        let taken = Server::start(&path, port, KEY.into()).err().unwrap().to_string();
        assert!(taken.contains(&port.to_string()), "{taken}");
        drop(s);
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
    }

    #[test]
    fn instructions_have_the_address_and_key() {
        let t = agent_instructions(PORT, "abc");
        assert!(t.contains("http://127.0.0.1:47891") && t.contains("Bearer abc") && t.contains("/v1/search?q="), "{t}");
    }
}
