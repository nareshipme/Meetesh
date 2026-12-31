//! The phone companion, laptop side, platform-neutral parts (design: `docs/design/phone-companion.md`).
//!
//! - [`pairing`]: a one-time pairing offer (shown as a QR code), and the keys of paired phones (only a hash is kept).
//! - [`ranges`]: sets of audio frame numbers (what a phone has stored and what the laptop still lacks).
//! - [`protocol`]: the messages and audio frames a phone and the laptop exchange while a meeting is going on.
//!
//! No network code lives here: the listener is in the app shell, so this stays testable and compiles for mobile.

pub mod pairing;
pub mod live_span;
pub mod protocol;
pub mod ranges;
pub mod session_audio;
