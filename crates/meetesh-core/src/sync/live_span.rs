//! Which phone frames went into the recording that used the phone as its microphone (phase 3b of
//! `docs/design/phone-companion.md`). The recording is made of every live frame in order, with silence put in for a
//! frame that never arrived, so frame `n` sits `(n - first) * 500` ms after the first one. That only holds while the
//! frames stay in one unbroken run, so anything that breaks the run (another phone or listening session, frame
//! numbers that go back, a gap too long to be filled with silence) closes the span: what came before is still known,
//! what comes after is not claimed.

/// The unbroken run of live frames so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveSpan {
    pub device_id: i64,
    pub session: String,
    pub first_seq: u32,
    pub last_seq: u32,
    closed: bool,
}

impl LiveSpan {
    /// Note a live frame `seq` (that arrived after `lost` missing ones). `gap_too_long` says the silence put in for
    /// the missing ones was cut short. Returns the new state of `span` (`None` until the first frame with a session).
    pub fn note(span: &mut Option<LiveSpan>, device_id: i64, session: Option<&str>, seq: u32, lost: u64, gap_too_long: bool) {
        let Some(session) = session else { return };
        match span {
            None => {
                *span = Some(LiveSpan { device_id, session: session.to_string(), first_seq: seq, last_seq: seq, closed: false });
            }
            Some(s) if s.closed => {}
            Some(s) => {
                let in_run = s.device_id == device_id && s.session == session && seq > s.last_seq && u64::from(seq - s.last_seq) == lost + 1;
                if in_run && !gap_too_long {
                    s.last_seq = seq;
                } else {
                    s.closed = true; // frames before this one stay claimed, this one and later do not
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(frames: &[(i64, &str, u32, u64, bool)]) -> Option<LiveSpan> {
        let mut s = None;
        for &(d, sess, seq, lost, long) in frames {
            LiveSpan::note(&mut s, d, Some(sess), seq, lost, long);
        }
        s
    }

    #[test]
    fn an_unbroken_run_is_claimed_in_full_including_filled_gaps() {
        let s = run(&[(1, "a", 5, 0, false), (1, "a", 6, 0, false), (1, "a", 9, 2, false), (1, "a", 10, 0, false)]).unwrap();
        assert_eq!((s.first_seq, s.last_seq), (5, 10));
    }

    #[test]
    fn a_break_closes_the_span_and_nothing_after_it_is_claimed() {
        for broken in [(2, "a", 7, 0, false), (1, "b", 7, 0, false), (1, "a", 3, 0, false), (1, "a", 7, 0, true), (1, "a", 9, 0, false)] {
            let s = run(&[(1, "a", 5, 0, false), (1, "a", 6, 0, false), broken, (1, "a", 8, 0, false)]).unwrap();
            assert_eq!((s.first_seq, s.last_seq), (5, 6), "{broken:?}");
        }
    }

    #[test]
    fn frames_without_a_session_are_not_tracked() {
        let mut s = None;
        LiveSpan::note(&mut s, 1, None, 1, 0, false);
        assert!(s.is_none());
    }
}
