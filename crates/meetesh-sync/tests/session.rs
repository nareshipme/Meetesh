//! The phone's session against a real receiver on the loopback interface.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use meetesh_core::db::Db;
use meetesh_core::sync::pairing::PairingOffer;
use meetesh_core::sync::protocol::ServerMsg;
use meetesh_sync::{Event, Identity, PhoneSession, Server, ServerHandle, SessionConfig, SessionEvent};
use tokio::sync::mpsc;

struct Laptop {
    server: ServerHandle,
    id: Identity,
    db: Arc<Mutex<Db>>,
    offer: Arc<Mutex<Option<PairingOffer>>>,
    events: mpsc::UnboundedReceiver<Event>,
    secret: String,
}

async fn laptop_on(port: u16, id: Identity, db: Arc<Mutex<Db>>) -> Laptop {
    let offer = Arc::new(Mutex::new(None));
    let o = PairingOffer::new(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64).unwrap();
    let secret = o.secret().to_string();
    *offer.lock().unwrap() = Some(o);
    let (tx, events) = mpsc::unbounded_channel();
    let server = Server::start(format!("127.0.0.1:{port}").parse().unwrap(), &id, db.clone(), offer.clone(), tx).await.unwrap();
    Laptop { server, id, db, offer, events, secret }
}

fn collector() -> (Arc<dyn Fn(SessionEvent) + Send + Sync>, Arc<Mutex<Vec<SessionEvent>>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    (Arc::new(move |e| l.lock().unwrap().push(e)), log)
}

async fn until<F: Fn() -> bool>(what: &str, f: F) {
    for _ in 0..100 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out waiting for {what}");
}

async fn audio_events(l: &mut Laptop, n: usize) -> Vec<(u32, usize, u64)> {
    let mut got = vec![];
    while got.len() < n {
        match tokio::time::timeout(Duration::from_secs(5), l.events.recv()).await.expect("timeout").expect("closed") {
            Event::Audio { seq, samples, lost, .. } => got.push((seq, samples.len(), lost)),
            _ => {}
        }
    }
    got
}

#[tokio::test]
async fn pairs_streams_in_half_second_frames_pauses_and_gets_texts() {
    let db = Arc::new(Mutex::new(Db::open_in_memory().unwrap()));
    let mut l = laptop_on(0, Identity::generate().unwrap(), db).await;
    let (on, log) = collector();
    let s = PhoneSession::start(SessionConfig { addr: l.server.addr.to_string(), fingerprint: l.id.fingerprint(), name: "Pixel".into(), key: None, secret: Some(l.secret.clone()) }, on);
    until("connected", || log.lock().unwrap().iter().any(|e| matches!(e, SessionEvent::Connected { .. }))).await;
    assert!(log.lock().unwrap().iter().any(|e| matches!(e, SessionEvent::Paired { .. })), "got a key");

    s.push_audio(&vec![0.1; 12_000]); // 1.5 frames: one goes now, the rest waits for more
    s.push_audio(&vec![0.1; 4_000]);
    let got = audio_events(&mut l, 2).await;
    assert_eq!(got, vec![(1, 8_000, 0), (2, 8_000, 0)]);

    s.set_paused(true);
    s.push_audio(&vec![0.1; 16_000]); // dropped
    let mut saw_pause = false;
    while let Ok(Some(e)) = tokio::time::timeout(Duration::from_secs(2), l.events.recv()).await {
        match e {
            Event::Paused { paused: true, .. } => {
                saw_pause = true;
                break;
            }
            Event::Audio { .. } => panic!("audio while paused"),
            _ => {}
        }
    }
    assert!(saw_pause);
    s.set_paused(false);
    s.push_audio(&vec![0.1; 8_000]);
    let got = audio_events(&mut l, 1).await;
    assert_eq!(got[0].0, 3, "numbering continues after a pause");

    l.server.send(ServerMsg::Decision { text: "Ship on Friday".into() });
    until("decision", || log.lock().unwrap().iter().any(|e| matches!(e, SessionEvent::Message(ServerMsg::Decision { text }) if text == "Ship on Friday"))).await;
    let _ = (&l.db, &l.offer);
}

#[tokio::test]
async fn audio_is_kept_while_the_laptop_is_away_and_sent_in_order_when_it_is_back_with_the_key() {
    let db = Arc::new(Mutex::new(Db::open_in_memory().unwrap()));
    let id = Identity::generate().unwrap();
    let l = laptop_on(0, id.clone(), db.clone()).await;
    let port = l.server.addr.port();
    let (on, log) = collector();
    let s = PhoneSession::start(SessionConfig { addr: format!("127.0.0.1:{port}"), fingerprint: id.fingerprint(), name: "Pixel".into(), key: None, secret: Some(l.secret.clone()) }, on);
    until("paired", || log.lock().unwrap().iter().any(|e| matches!(e, SessionEvent::Connected { .. }))).await;
    let key = log.lock().unwrap().iter().find_map(|e| if let SessionEvent::Paired { key } = e { Some(key.clone()) } else { None }).unwrap();
    assert!(!key.is_empty());

    // the laptop goes away
    drop(l);
    until("disconnected", || log.lock().unwrap().iter().any(|e| matches!(e, SessionEvent::Disconnected { .. }))).await;
    for _ in 0..3 {
        s.push_audio(&vec![0.2; 8_000]);
    }
    tokio::time::sleep(Duration::from_millis(300)).await;

    // and comes back on the same port: the phone signs in with its key (the old secret is gone) and the frames follow
    let mut back = laptop_on(port, id, db).await;
    let got = audio_events(&mut back, 3).await;
    assert_eq!(got.iter().map(|g| g.0).collect::<Vec<_>>(), vec![1, 2, 3]);
    assert!(log.lock().unwrap().iter().filter(|e| matches!(e, SessionEvent::Connected { .. })).count() >= 2);
}

#[tokio::test]
async fn a_phone_that_is_not_paired_or_trusts_another_laptop_is_refused_without_retrying_forever() {
    let db = Arc::new(Mutex::new(Db::open_in_memory().unwrap()));
    let l = laptop_on(0, Identity::generate().unwrap(), db).await;
    let (on, log) = collector();
    let _s = PhoneSession::start(SessionConfig { addr: l.server.addr.to_string(), fingerprint: "0".repeat(64), name: "X".into(), key: None, secret: Some("whatever".into()) }, on);
    until("refused", || log.lock().unwrap().iter().any(|e| matches!(e, SessionEvent::Refused { .. }))).await;

    let (on, log) = collector();
    let _s = PhoneSession::start(SessionConfig { addr: l.server.addr.to_string(), fingerprint: l.id.fingerprint(), name: "X".into(), key: Some("not a key".into()), secret: None }, on);
    until("refused", || log.lock().unwrap().iter().any(|e| matches!(e, SessionEvent::Refused { .. }))).await;
}
