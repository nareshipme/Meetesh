//! What a paired phone and the laptop say to each other while a meeting is going on.
//!
//! Text frames carry JSON messages ([`ClientMsg`] from the phone, [`ServerMsg`] from the laptop); binary frames carry
//! audio from the phone ([`encode_audio`] / [`decode_audio`]): a sequence number and 16 kHz mono samples. The phone only
//! ever receives short texts (points, hints, decisions), never the transcript or the audio.

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Bumped when the messages change in a way an older phone cannot follow.
pub const VERSION: u32 = 1;
/// Audio is sent as 16 kHz, 16-bit, mono.
pub const SAMPLE_RATE: u32 = 16_000;
/// The most samples in one audio frame (5 seconds): a bigger frame is refused rather than buffered.
/// Samples in one regular audio frame (half a second). Frame `n` (counting from 1) covers seconds `(n-1)/2` to `n/2`.
pub const FRAME_SAMPLES: usize = SAMPLE_RATE as usize / 2;
pub const MAX_FRAME_SAMPLES: usize = 5 * SAMPLE_RATE as usize;
/// The longest text the laptop sends in one message.
pub const MAX_TEXT_CHARS: usize = 600;

/// From the phone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    /// First message: who it is and which protocol version it speaks.
    Hello { key: String, version: u32 },
    /// First message of a phone that is not paired yet: the one-time secret from the QR code and a name for the phone.
    Pair { secret: String, name: String, version: u32 },
    /// The person paused listening on the phone (capture and streaming have stopped).
    Pause,
    /// The person resumed.
    Resume,
    /// Ask a question in Chat (answered by the laptop); an action it proposes needs `Confirm` from the phone.
    Chat { id: u32, text: String },
    /// Confirm or refuse the change a chat answer proposed.
    Confirm { id: u32, yes: bool },
    /// Which audio frames of listening session `session` the phone has stored (`[from, to)` frame numbers). Sent first
    /// after every connection and again after an upload; the laptop answers with `Need` and `Stored`.
    Have { session: String, ranges: Vec<(u32, u32)> },
}

/// From the laptop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    /// Answer to `Pair`: the key the phone keeps and shows in `Hello` from now on.
    Paired { key: String },
    /// Answer to `Hello`: paired and accepted. `listening` tells the phone whether the laptop is taking audio.
    Welcome { version: u32, listening: bool },
    /// What is being discussed now (a few short lines, replacing the previous ones).
    Points { items: Vec<String> },
    /// A hint, as the person would see it on the laptop.
    Hint { text: String },
    /// A decision or an action item just noticed.
    Decision { text: String },
    /// A chat answer; `proposal` is set when it wants to change something and waits for `Confirm`.
    ChatAnswer { id: u32, text: String, proposal: Option<String> },
    /// The frames of `session` the laptop does not hold: upload them (as late frames).
    Need { session: String, ranges: Vec<(u32, u32)> },
    /// Every frame of `session` numbered below `below_seq` is safe on the laptop (frames count from 1): the phone may
    /// delete its copy of them.
    Stored { session: String, below_seq: u32 },
    /// Something is wrong; the phone should show it (for example "this phone was revoked").
    Error { message: String },
}

/// Decisions sent to a phone for one meeting.
pub const MAX_DECISIONS: usize = 5;

fn clip(s: &str) -> String {
    s.chars().take(MAX_TEXT_CHARS).collect()
}

impl ServerMsg {
    /// The same message with every text cut to [`MAX_TEXT_CHARS`], so a long answer cannot flood the phone.
    pub fn clipped(self) -> ServerMsg {
        match self {
            ServerMsg::Points { items } => ServerMsg::Points { items: items.iter().take(8).map(|s| clip(s)).collect() },
            ServerMsg::Hint { text } => ServerMsg::Hint { text: clip(&text) },
            ServerMsg::Decision { text } => ServerMsg::Decision { text: clip(&text) },
            ServerMsg::ChatAnswer { id, text, proposal } => ServerMsg::ChatAnswer { id, text: clip(&text), proposal: proposal.map(|p| clip(&p)) },
            ServerMsg::Error { message } => ServerMsg::Error { message: clip(&message) },
            other => other,
        }
    }

    /// The messages that tell a phone about a finished meeting's decisions: at most `MAX_DECISIONS`, empty ones left
    /// out, in the order to send them. The phone puts the newest on top, so the first decision is sent last and ends
    /// up first on the list.
    pub fn decisions(decisions: &[String]) -> Vec<ServerMsg> {
        let kept: Vec<&str> = decisions.iter().map(|d| d.trim()).filter(|d| !d.is_empty()).take(MAX_DECISIONS).collect();
        kept.into_iter().rev().map(|d| ServerMsg::Decision { text: d.to_string() }).collect()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.clone().clipped()).unwrap_or_else(|_| "{\"type\":\"error\",\"message\":\"internal error\"}".into())
    }
}

impl ClientMsg {
    pub fn parse(text: &str) -> Result<ClientMsg> {
        if text.len() > 8_000 {
            return Err(Error::Other("message too long".into()));
        }
        serde_json::from_str(text).map_err(|_| Error::Other("not a Meetesh message".into()))
    }
}

/// An audio frame: 4 bytes of sequence number (little endian), then the samples as 16-bit little endian.
pub fn encode_audio(seq: u32, samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + samples.len() * 2);
    out.extend_from_slice(&seq.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    out
}

/// Set in the sequence number of an audio frame that is sent late (catching up), not live.
pub const LATE_FLAG: u32 = 0x8000_0000;

/// A frame sent late: the same as [`encode_audio`] with [`LATE_FLAG`] set. `seq` must be below the flag.
pub fn encode_late_audio(seq: u32, samples: &[f32]) -> Vec<u8> {
    encode_audio(seq | LATE_FLAG, samples)
}

/// Read an audio frame and say whether it was sent late: `(seq, late, samples)`.
pub fn decode_frame(bytes: &[u8]) -> Result<(u32, bool, Vec<f32>)> {
    let (raw, samples) = decode_audio(bytes)?;
    Ok((raw & !LATE_FLAG, raw & LATE_FLAG != 0, samples))
}

/// Read an audio frame. Refuses an odd length, a frame without samples, and one bigger than [`MAX_FRAME_SAMPLES`].
pub fn decode_audio(bytes: &[u8]) -> Result<(u32, Vec<f32>)> {
    if bytes.len() < 6 || !(bytes.len() - 4).is_multiple_of(2) {
        return Err(Error::Other("bad audio frame".into()));
    }
    let n = (bytes.len() - 4) / 2;
    if n > MAX_FRAME_SAMPLES {
        return Err(Error::Other("audio frame too big".into()));
    }
    let seq = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let samples = bytes[4..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
    Ok((seq, samples))
}

/// Tracks the sequence numbers of incoming audio frames: tells how many frames were lost (the phone keeps its own
/// copy, so a gap is repaired later) and ignores a frame it already had.
#[derive(Debug, Default)]
pub struct FrameCounter {
    next: u32,
    started: bool,
    pub lost: u64,
}

impl FrameCounter {
    /// Whether to use this frame (false for a repeat or an out-of-order old one).
    pub fn accept(&mut self, seq: u32) -> bool {
        if !self.started {
            self.started = true;
            self.next = seq.wrapping_add(1);
            return true;
        }
        if seq == self.next {
            self.next = seq.wrapping_add(1);
            true
        } else if seq.wrapping_sub(self.next) < u32::MAX / 2 {
            self.lost += u64::from(seq.wrapping_sub(self.next));
            self.next = seq.wrapping_add(1);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn late_frames_carry_a_flag_and_the_new_messages_round_trip() {
        let live = encode_audio(7, &[0.5, -0.5]);
        assert_eq!(decode_frame(&live).unwrap().0, 7);
        assert!(!decode_frame(&live).unwrap().1);
        let late = encode_late_audio(7, &[0.5, -0.5]);
        let (seq, is_late, samples) = decode_frame(&late).unwrap();
        assert_eq!((seq, is_late, samples.len()), (7, true, 2));
        for m in [ClientMsg::Have { session: "s1".into(), ranges: vec![(1, 40), (60, 90)] }] {
            assert_eq!(ClientMsg::parse(&serde_json::to_string(&m).unwrap()).unwrap(), m);
        }
        for m in [ServerMsg::Need { session: "s1".into(), ranges: vec![(40, 60)] }, ServerMsg::Stored { session: "s1".into(), below_seq: 40 }] {
            let back: ServerMsg = serde_json::from_str(&m.to_json()).unwrap();
            assert_eq!(back, m);
        }
    }

    #[test]
    fn decisions_go_to_the_phone_first_one_last_so_it_lands_on_top() {
        let d: Vec<String> = ["Launch Friday", "  ", "Android test Thursday", "Notes by Thursday"].iter().map(|s| s.to_string()).collect();
        let m = ServerMsg::decisions(&d);
        assert_eq!(m, vec![ServerMsg::Decision { text: "Notes by Thursday".into() }, ServerMsg::Decision { text: "Android test Thursday".into() }, ServerMsg::Decision { text: "Launch Friday".into() }]);
        let many: Vec<String> = (0..12).map(|i| format!("d{i}")).collect();
        assert_eq!(ServerMsg::decisions(&many).len(), MAX_DECISIONS);
        assert!(ServerMsg::decisions(&[]).is_empty());
    }

    use super::*;

    #[test]
    fn messages_round_trip_as_json_and_unknown_ones_are_refused() {
        let m = ClientMsg::Hello { key: "ab".into(), version: VERSION };
        assert_eq!(ClientMsg::parse(&serde_json::to_string(&m).unwrap()).unwrap(), m);
        assert_eq!(ClientMsg::parse("{\"type\":\"pause\"}").unwrap(), ClientMsg::Pause);
        let p = ClientMsg::Pair { secret: "s".into(), name: "Pixel".into(), version: VERSION };
        assert_eq!(ClientMsg::parse(&serde_json::to_string(&p).unwrap()).unwrap(), p);
        assert!(ClientMsg::parse("{\"type\":\"format_disk\"}").is_err());
        assert!(ClientMsg::parse("nonsense").is_err());
        assert!(ClientMsg::parse(&"x".repeat(9_000)).is_err());
        let s = ServerMsg::ChatAnswer { id: 3, text: "ok".into(), proposal: Some("Star it".into()) };
        let back: ServerMsg = serde_json::from_str(&s.to_json()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn texts_sent_to_the_phone_are_cut_short() {
        let long = "é".repeat(2_000);
        match (ServerMsg::Hint { text: long.clone() }).clipped() {
            ServerMsg::Hint { text } => assert_eq!(text.chars().count(), MAX_TEXT_CHARS),
            _ => unreachable!(),
        }
        match (ServerMsg::Points { items: (0..20).map(|i| format!("point {i}")).collect() }).clipped() {
            ServerMsg::Points { items } => assert_eq!(items.len(), 8),
            _ => unreachable!(),
        }
        assert!(ServerMsg::Error { message: long }.to_json().len() < 2_000);
    }

    #[test]
    fn audio_frames_round_trip_within_one_step_and_bad_ones_are_refused() {
        let samples: Vec<f32> = (0..160).map(|i| (i as f32 / 160.0) * 2.0 - 1.0).collect();
        let bytes = encode_audio(7, &samples);
        assert_eq!(bytes.len(), 4 + 160 * 2);
        let (seq, back) = decode_audio(&bytes).unwrap();
        assert_eq!(seq, 7);
        assert!(samples.iter().zip(&back).all(|(a, b)| (a - b).abs() < 1.0 / 16_000.0));
        assert!(decode_audio(&[]).is_err());
        assert!(decode_audio(&[0, 0, 0, 0]).is_err(), "no samples");
        assert!(decode_audio(&[0, 0, 0, 0, 1]).is_err(), "odd length");
        assert!(decode_audio(&encode_audio(0, &vec![0.0; MAX_FRAME_SAMPLES + 1])).is_err(), "too big");
        assert!(decode_audio(&encode_audio(0, &vec![0.0; MAX_FRAME_SAMPLES])).is_ok());
        // out of range samples are clamped, not wrapped
        let (_, b) = decode_audio(&encode_audio(0, &[2.0, -2.0])).unwrap();
        assert!(b[0] > 0.99 && b[1] < -0.99);
    }

    #[test]
    fn the_frame_counter_counts_gaps_and_drops_repeats() {
        let mut c = FrameCounter::default();
        assert!(c.accept(10) && c.accept(11) && c.accept(12));
        assert!(!c.accept(11), "a repeat");
        assert!(c.accept(15), "a gap is accepted");
        assert_eq!(c.lost, 2);
        assert!(!c.accept(14), "late, already skipped");
        let mut w = FrameCounter::default();
        assert!(w.accept(u32::MAX) && w.accept(0), "wraps around");
        assert_eq!(w.lost, 0);
    }
}
