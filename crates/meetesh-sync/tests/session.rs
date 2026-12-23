//! The phone's session against a real receiver on the loopback interface.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use meetesh_core::db::Db;
use meetesh_core::sync::pairing::PairingOffer;
use meetesh_core::sync::protocol::ServerMsg;
use meetesh_sync::{Event, FrameStore, Identity, MemoryStore, PhoneSession, Server, ServerHandle, SessionConfig, SessionEvent, Store};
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

fn store_with(frames: std::ops::RangeInclusive<u32>) -> Store {
    let mut m = MemoryStore::new(10_000);
    for n in frames {
        m.put(n, &vec![n as f32 / 100.0; 8_000]);
    }
    Arc::new(Mutex::new(m))
}

/// Late frames the laptop receives, as (session, seq, first sample), until `quiet` passes with nothing new.
async fn late_events(l: &mut Laptop, quiet: Duration) -> Vec<(String, u32, f32)> {
    let mut got = vec![];
    while let Ok(Some(e)) = tokio::time::timeout(quiet, l.events.recv()).await {
        if let Event::LateAudio { session, seq, samples, .. } = e {
            got.push((session, seq, samples[0]));
        }
    }
    got
}

#[tokio::test]
async fn frames_stored_on_the_phone_but_never_streamed_are_uploaded_once_and_then_released() {
    let db = Arc::new(Mutex::new(Db::open_in_memory().unwrap()));
    let id = Identity::generate().unwrap();
    let mut l = laptop_on(0, id.clone(), db.clone()).await;
    l.server.set_late_sink(Some(Arc::new(|_, _, _, _| true)));
    let (on, log) = collector();
    let cfg = SessionConfig { addr: l.server.addr.to_string(), fingerprint: id.fingerprint(), name: "Pixel".into(), key: None, secret: Some(l.secret.clone()) };

    // The phone has frames 1..=6 stored that the laptop never heard (for example the app was closed with a long outage).
    let store = store_with(1..=6);
    let _s = PhoneSession::start_with(cfg, on, store.clone(), "listen-1".into());
    let got = late_events(&mut l, Duration::from_millis(800)).await;
    assert_eq!(got.iter().map(|g| (g.0.as_str(), g.1)).collect::<Vec<_>>(), (1..=6).map(|n| ("listen-1", n)).collect::<Vec<_>>(), "each frame once, in order");
    assert!((got[2].2 - 0.03).abs() < 0.001, "the samples are the stored ones");
    until("released", || store.lock().unwrap().have().is_empty()).await;
    assert!(log.lock().unwrap().iter().any(|e| matches!(e, SessionEvent::Stored { below_seq: 7 })));
    let device = db.lock().unwrap().devices().unwrap()[0].id;
    assert_eq!(db.lock().unwrap().phone_frames(device, "listen-1").unwrap().pairs(), &[(1, 7)], "the laptop remembers what it holds");
}

#[tokio::test]
async fn only_the_frames_the_laptop_lacks_are_sent_and_a_repeat_sends_nothing() {
    let db = Arc::new(Mutex::new(Db::open_in_memory().unwrap()));
    let id = Identity::generate().unwrap();
    let mut l = laptop_on(0, id.clone(), db.clone()).await;
    l.server.set_late_sink(Some(Arc::new(|_, _, _, _| true)));
    let (on, log) = collector();
    // First connection pairs the phone (nothing stored).
    let s = PhoneSession::start(SessionConfig { addr: l.server.addr.to_string(), fingerprint: id.fingerprint(), name: "Pixel".into(), key: None, secret: Some(l.secret.clone()) }, on);
    until("paired", || log.lock().unwrap().iter().any(|e| matches!(e, SessionEvent::Connected { .. }))).await;
    let key = log.lock().unwrap().iter().find_map(|e| if let SessionEvent::Paired { key } = e { Some(key.clone()) } else { None }).unwrap();
    s.stop();
    drop(s);
    let device = db.lock().unwrap().devices().unwrap()[0].id;
    // The laptop already holds frames 1..=3 of this listening session.
    db.lock().unwrap().phone_frames_set(device, "listen-2", &meetesh_core::sync::ranges::Ranges::from_pairs([(1, 4)])).unwrap();
    while l.events.try_recv().is_ok() {}

    let addr = l.server.addr.to_string();
    let cfg = |key: &str| SessionConfig { addr: addr.clone(), fingerprint: id.fingerprint(), name: "Pixel".into(), key: Some(key.into()), secret: None };
    let (on2, _log2) = collector();
    let _s2 = PhoneSession::start_with(cfg(&key), on2, store_with(1..=6), "listen-2".into());
    let got = late_events(&mut l, Duration::from_millis(800)).await;
    assert_eq!(got.iter().map(|g| g.1).collect::<Vec<_>>(), vec![4, 5, 6], "frames 1 to 3 are not sent again");

    // The same frames offered again (a restart that kept its files): nothing is sent, the laptop already holds all.
    let (on3, log3) = collector();
    let store3 = store_with(1..=6);
    let _s3 = PhoneSession::start_with(cfg(&key), on3, store3.clone(), "listen-2".into());
    let again = late_events(&mut l, Duration::from_millis(800)).await;
    assert!(again.is_empty(), "no frame is uploaded twice: {again:?}");
    until("released again", || store3.lock().unwrap().have().is_empty()).await;
    assert!(log3.lock().unwrap().iter().any(|e| matches!(e, SessionEvent::Stored { below_seq: 7 })));
}

#[tokio::test]
async fn nothing_is_asked_for_or_confirmed_late_while_the_app_does_not_save_late_frames() {
    let db = Arc::new(Mutex::new(Db::open_in_memory().unwrap()));
    let id = Identity::generate().unwrap();
    let mut l = laptop_on(0, id.clone(), db).await; // no late sink set
    let (on, _log) = collector();
    let store = store_with(1..=4);
    let _s = PhoneSession::start_with(SessionConfig { addr: l.server.addr.to_string(), fingerprint: id.fingerprint(), name: "Pixel".into(), key: None, secret: Some(l.secret.clone()) }, on, store.clone(), "listen-3".into());
    assert!(late_events(&mut l, Duration::from_millis(800)).await.is_empty());
    assert_eq!(store.lock().unwrap().have().len(), 4, "the phone keeps what the laptop does not hold");
}

#[tokio::test]
async fn a_frame_the_sink_could_not_save_is_not_held_and_not_confirmed() {
    let db = Arc::new(Mutex::new(Db::open_in_memory().unwrap()));
    let id = Identity::generate().unwrap();
    let mut l = laptop_on(0, id.clone(), db.clone()).await;
    l.server.set_late_sink(Some(Arc::new(|_, _, seq, _| seq != 3))); // frame 3 cannot be written
    let (on, _log) = collector();
    let store = store_with(1..=4);
    let _s = PhoneSession::start_with(SessionConfig { addr: l.server.addr.to_string(), fingerprint: id.fingerprint(), name: "Pixel".into(), key: None, secret: Some(l.secret.clone()) }, on, store.clone(), "listen-4".into());
    let got = late_events(&mut l, Duration::from_millis(800)).await;
    assert_eq!(got.iter().map(|g| g.1).collect::<Vec<_>>(), vec![1, 2, 4]);
    until("released up to the gap", || store.lock().unwrap().have().pairs() == [(3, 5)]).await;
    let device = db.lock().unwrap().devices().unwrap()[0].id;
    assert_eq!(db.lock().unwrap().phone_frames(device, "listen-4").unwrap().pairs(), &[(1, 3), (4, 5)]);
}

#[tokio::test]
async fn a_long_live_connection_keeps_releasing_what_the_laptop_confirmed() {
    let db = Arc::new(Mutex::new(Db::open_in_memory().unwrap()));
    let id = Identity::generate().unwrap();
    let mut l = laptop_on(0, id.clone(), db).await;
    l.server.set_late_sink(Some(Arc::new(|_, _, _, _| true)));
    let (on, _log) = collector();
    let store: Store = Arc::new(Mutex::new(MemoryStore::new(10_000)));
    let s = PhoneSession::start_with(SessionConfig { addr: l.server.addr.to_string(), fingerprint: id.fingerprint(), name: "Pixel".into(), key: None, secret: Some(l.secret.clone()) }, on, store.clone(), "live-1".into());
    for _ in 0..130 {
        s.push_audio(&vec![0.1; 8_000]);
    }
    let _ = audio_events(&mut l, 130).await;
    until("old frames released", || store.lock().unwrap().have().pairs().first().map(|p| p.0).unwrap_or(0) > 100).await;
    assert!(s.kept_seconds() < 30, "only the last few frames are kept: {}", s.kept_seconds());
}
