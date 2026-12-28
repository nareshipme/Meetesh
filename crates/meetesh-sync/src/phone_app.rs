//! What the phone app keeps and shows, without any window or microphone code, so it can be tested here.

use std::sync::Mutex;

use meetesh_core::sync::pairing::PairPayload;
use meetesh_core::sync::protocol::ServerMsg;
use serde::{Deserialize, Serialize};

use crate::{SessionConfig, SessionEvent};

/// The laptop this phone is paired with, kept on the phone between runs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PairedLaptop {
    pub addr: String,
    pub fingerprint: String,
    pub name: String,
    /// The key from pairing; empty until the laptop has accepted the pairing code.
    pub key: String,
    /// The one-time secret from the QR code, until it is used.
    #[serde(default)]
    pub secret: String,
}

impl PairedLaptop {
    /// From the text of a pairing code.
    pub fn from_code(uri: &str, phone_name: &str) -> Result<PairedLaptop, String> {
        let p = PairPayload::parse(uri).map_err(|e| e.to_string())?;
        Ok(PairedLaptop { addr: format!("{}:{}", p.host, p.port), fingerprint: p.fingerprint, name: phone_name.to_string(), key: String::new(), secret: p.secret })
    }

    pub fn session_config(&self) -> SessionConfig {
        SessionConfig {
            addr: self.addr.clone(),
            fingerprint: self.fingerprint.clone(),
            name: self.name.clone(),
            key: (!self.key.is_empty()).then(|| self.key.clone()),
            secret: (!self.secret.is_empty()).then(|| self.secret.clone()),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Option<PairedLaptop> {
        serde_json::from_str(text).ok()
    }
}

/// What the screen shows.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PhoneAppState {
    pub paired: bool,
    /// Paired from a code, but the laptop has not accepted this phone yet (its first connection did not get through).
    pub pairing: bool,
    pub laptop: String,
    /// "connecting", "connected", "offline" or "refused".
    pub status: String,
    pub message: String,
    pub paused: bool,
    /// Whether the microphone is open right now (false while paused).
    pub mic_open: bool,
    /// Why the microphone is not open when it should be (no permission, in use by another app...).
    pub mic_error: String,
    /// Seconds of audio this phone still keeps because the laptop has not confirmed them (0 = nothing waits).
    pub kept_secs: u64,
    pub points: Vec<String>,
    pub hints: Vec<String>,
    pub decisions: Vec<String>,
    /// Questions asked of the laptop's Chat, newest first.
    pub chat: Vec<ChatLine>,
}

/// One question to the laptop and, once it arrives, the answer.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ChatLine {
    pub id: u32,
    pub question: String,
    pub answer: Option<String>,
    /// The laptop wants a yes or no to a change it read from the question ("Star “Acme sync”"); `None` when nothing waits.
    pub proposal: Option<String>,
}

const KEEP: usize = 20;

pub struct PhoneModel {
    state: Mutex<PhoneAppState>,
    next_chat: std::sync::atomic::AtomicU32,
}

impl PhoneModel {
    pub fn new(laptop: Option<&PairedLaptop>) -> PhoneModel {
        PhoneModel {
            state: Mutex::new(PhoneAppState {
                paired: laptop.is_some(),
                pairing: laptop.is_some_and(|l| l.key.is_empty()),
                laptop: laptop.map(|l| l.addr.split(':').next().unwrap_or("").to_string()).unwrap_or_default(),
                status: "connecting".into(),
                message: String::new(),
                paused: false,
                mic_open: false,
                mic_error: String::new(),
                kept_secs: 0,
                points: vec![],
                hints: vec![],
                decisions: vec![],
                chat: vec![],
            }),
            next_chat: std::sync::atomic::AtomicU32::new(1),
        }
    }

    /// Say how much audio the phone still keeps (shown on its screen).
    pub fn set_kept_secs(&self, secs: u64) {
        self.state.lock().unwrap().kept_secs = secs;
    }

    pub fn state(&self) -> PhoneAppState {
        self.state.lock().unwrap().clone()
    }

    /// Note a question about to be sent to the laptop and return its number. Refused while the laptop is not connected
    /// (the question would be lost), so the person is told instead of waiting for an answer that never comes.
    pub fn ask(&self, text: &str) -> Result<u32, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Type a question first.".into());
        }
        let mut s = self.state.lock().unwrap();
        if s.status != "connected" {
            return Err("The laptop is not connected right now.".into());
        }
        let id = self.next_chat.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        s.chat.insert(0, ChatLine { id, question: text.to_string(), answer: None, proposal: None });
        s.chat.truncate(5);
        Ok(id)
    }

    /// Note the yes or no for question `id`: the buttons go away at once, and the laptop's reply (what was done) replaces
    /// the answer. Refused while the laptop is not connected, or when no proposal waits on that question.
    pub fn confirm(&self, id: u32) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if s.status != "connected" {
            return Err("The laptop is not connected right now.".into());
        }
        match s.chat.iter_mut().find(|l| l.id == id && l.proposal.is_some()) {
            Some(l) => {
                l.proposal = None;
                Ok(())
            }
            None => Err("Nothing is waiting for an answer.".into()),
        }
    }

    pub fn set_paused(&self, paused: bool) {
        let mut s = self.state.lock().unwrap();
        s.paused = paused;
        if paused {
            s.mic_error.clear();
        }
    }

    /// The microphone was opened (Ok) or could not be (Err with the reason), or was closed on purpose (Ok(false)).
    pub fn set_mic(&self, r: Result<bool, String>) {
        let mut s = self.state.lock().unwrap();
        match r {
            Ok(open) => {
                s.mic_open = open;
                s.mic_error.clear();
            }
            Err(e) => {
                s.mic_open = false;
                s.mic_error = e;
            }
        }
    }

    /// Fold what the session reports into what is shown.
    pub fn apply(&self, e: &SessionEvent) {
        let mut s = self.state.lock().unwrap();
        match e {
            SessionEvent::Paired { .. } => s.pairing = false,
            SessionEvent::Connected { .. } => {
                s.status = "connected".into();
                s.message.clear();
            }
            SessionEvent::Disconnected { reason } => {
                s.status = "offline".into();
                s.message = reason.clone(); // shown, so a wrong address or a blocked port can be told apart
            }
            SessionEvent::Stored { .. } => {}
            SessionEvent::Moved { addr } => s.laptop = addr.split(':').next().unwrap_or("").to_string(),
            SessionEvent::Refused { message } => {
                s.status = "refused".into();
                s.message = message.clone();
            }
            SessionEvent::Message(m) => match m {
                ServerMsg::Points { items } => s.points = items.clone(),
                ServerMsg::Hint { text } => {
                    s.hints.insert(0, text.clone());
                    s.hints.truncate(KEEP);
                }
                ServerMsg::Decision { text } => {
                    s.decisions.insert(0, text.clone());
                    s.decisions.truncate(KEEP);
                }
                ServerMsg::ChatAnswer { id, text, proposal } => {
                    if let Some(l) = s.chat.iter_mut().find(|l| l.id == *id) {
                        l.answer = Some(text.clone());
                        l.proposal = proposal.clone();
                    }
                }
                _ => {}
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pairing_code_becomes_a_laptop_that_survives_being_saved() {
        let uri = "meetesh://pair?host=192.168.1.20&port=47890&secret=ab12&fp=cd34";
        let l = PairedLaptop::from_code(uri, "Pixel").unwrap();
        assert_eq!(l.addr, "192.168.1.20:47890");
        let c = l.session_config();
        assert_eq!((c.key.as_deref(), c.secret.as_deref()), (None, Some("ab12")));
        assert_eq!(PairedLaptop::from_json(&l.to_json()).unwrap(), l);
        let signed = PairedLaptop { key: "k".into(), secret: String::new(), ..l };
        let c = signed.session_config();
        assert_eq!((c.key.as_deref(), c.secret.as_deref()), (Some("k"), None));
        assert!(PairedLaptop::from_code("hello", "Pixel").is_err());
        assert!(PairedLaptop::from_json("nonsense").is_none());
    }

    #[test]
    fn the_screen_follows_the_session() {
        let m = PhoneModel::new(Some(&PairedLaptop::from_code("meetesh://pair?host=10.0.0.5&port=1&secret=ab&fp=cd", "P").unwrap()));
        assert_eq!(m.state().status, "connecting");
        assert!(m.state().pairing, "not accepted by the laptop yet");
        assert_eq!(m.state().laptop, "10.0.0.5");
        m.apply(&SessionEvent::Paired { key: "k".into() });
        assert!(!m.state().pairing, "accepted");
        m.apply(&SessionEvent::Connected { listening: true });
        m.apply(&SessionEvent::Message(ServerMsg::Points { items: vec!["a".into(), "b".into()] }));
        m.apply(&SessionEvent::Message(ServerMsg::Points { items: vec!["c".into()] }));
        assert_eq!(m.state().points, vec!["c"], "points replace the old list");
        for i in 0..25 {
            m.apply(&SessionEvent::Message(ServerMsg::Hint { text: format!("h{i}") }));
        }
        let s = m.state();
        assert_eq!((s.hints.len(), s.hints[0].as_str()), (20, "h24"), "newest first, twenty kept");
        m.apply(&SessionEvent::Message(ServerMsg::Decision { text: "ship".into() }));
        assert_eq!(m.state().decisions, vec!["ship"]);
        m.apply(&SessionEvent::Disconnected { reason: "x".into() });
        assert_eq!(m.state().status, "offline");
        assert!(!m.state().message.is_empty(), "the reason is shown");
        m.apply(&SessionEvent::Refused { message: "removed".into() });
        assert_eq!((m.state().status.as_str(), m.state().message.as_str()), ("refused", "removed"));
        m.set_mic(Err("no permission".into()));
        assert!(!m.state().mic_open && m.state().mic_error == "no permission");
        m.set_mic(Ok(true));
        assert!(m.state().mic_open && m.state().mic_error.is_empty());
        m.set_paused(true);
        assert!(m.state().paused);
        assert!(!PhoneModel::new(None).state().paired);
    }

    #[test]
    fn a_proposed_change_waits_for_a_yes_or_no_once() {
        let m = PhoneModel::new(None);
        m.apply(&SessionEvent::Connected { listening: true });
        let id = m.ask("star this meeting").unwrap();
        assert!(m.confirm(id).is_err(), "nothing is waiting yet");
        m.apply(&SessionEvent::Message(ServerMsg::ChatAnswer { id, text: "Star “Acme sync”?".into(), proposal: Some("Star “Acme sync”".into()) }));
        assert_eq!(m.state().chat[0].proposal.as_deref(), Some("Star “Acme sync”"));
        m.confirm(id).unwrap();
        assert!(m.state().chat[0].proposal.is_none(), "the buttons go away at once");
        assert!(m.confirm(id).is_err(), "answering twice is refused");
        m.apply(&SessionEvent::Message(ServerMsg::ChatAnswer { id, text: "Done: Star “Acme sync”".into(), proposal: None }));
        assert_eq!(m.state().chat[0].answer.as_deref(), Some("Done: Star “Acme sync”"));
        m.apply(&SessionEvent::Disconnected { reason: "x".into() });
        let id2 = 99;
        assert!(m.confirm(id2).is_err());
    }

    #[test]
    fn a_question_waits_for_its_answer() {
        let m = PhoneModel::new(None);
        assert!(m.ask("what did we decide?").is_err(), "not connected yet");
        m.apply(&SessionEvent::Connected { listening: true });
        assert!(m.ask("   ").is_err());
        let a = m.ask("what did we decide?").unwrap();
        let b = m.ask("who owns it?").unwrap();
        assert_ne!(a, b);
        m.apply(&SessionEvent::Message(ServerMsg::ChatAnswer { id: a, text: "ship Friday".into(), proposal: None }));
        let chat = m.state().chat;
        assert_eq!(chat[0].question, "who owns it?", "newest first");
        assert!(chat[0].answer.is_none());
        assert_eq!(chat[1].answer.as_deref(), Some("ship Friday"));
        for i in 0..8 {
            m.ask(&format!("q{i}")).unwrap();
        }
        assert_eq!(m.state().chat.len(), 5, "five kept");
    }
}
