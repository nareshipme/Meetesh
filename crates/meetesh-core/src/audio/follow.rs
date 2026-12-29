//! When to open the microphone again: the rules, without any audio API, so they can be tested.
//!
//! A capture stream stays on the device it was opened on. When headphones are connected the system's default
//! microphone changes, and when they are disconnected their microphone is gone, on macOS without any error when it
//! was the default one. The shell asks `Follower::tick` regularly and does what it says.

/// What to do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Keep,
    /// The open microphone is gone or silent as a dead line (no audio at all, not even silence). Open one again.
    Lost,
    /// The system's default microphone is another one now.
    DefaultChanged,
}

/// Ticks without any audio before a microphone counts as gone. Bluetooth ones can take a few seconds to start.
const STALLED_TICKS: u32 = 5;
/// A new default must be the same for this many ticks: it can flicker while a headset connects.
const STEADY_TICKS: u32 = 2;

#[derive(Debug, Clone, Default)]
pub struct Follower {
    /// The microphone the person picked by name; none follows the system's default.
    wanted: Option<String>,
    /// The microphone that is open.
    open: Option<String>,
    delivered: bool,
    quiet_ticks: u32,
    /// Another default that was seen, and for how many ticks.
    candidate: Option<(String, u32)>,
}

impl Follower {
    pub fn new(wanted: Option<String>) -> Self {
        Follower { wanted, ..Default::default() }
    }

    /// The microphone to open: a name, or none for the system's default.
    pub fn wanted(&self) -> Option<&str> {
        self.wanted.as_deref()
    }

    /// The picked microphone cannot be used: from now on follow the system's default.
    pub fn use_default(&mut self) {
        self.wanted = None;
    }

    /// `name` was opened.
    pub fn opened(&mut self, name: String) {
        *self = Follower { wanted: self.wanted.take(), open: Some(name), ..Default::default() };
    }

    /// Call once a second. `default`: the system's default microphone now. `delivered`: audio arrived since the last
    /// call. `failed`: the system said the microphone is gone.
    pub fn tick(&mut self, default: Option<&str>, delivered: bool, failed: bool) -> Step {
        let Some(open) = self.open.as_deref() else { return Step::Lost };
        self.delivered |= delivered;
        self.quiet_ticks = if delivered { 0 } else { self.quiet_ticks + 1 };
        if failed || self.quiet_ticks >= STALLED_TICKS {
            self.open = None;
            // It was opened and never gave anything: trying the same one again would go on forever.
            if !self.delivered {
                self.use_default();
            }
            return Step::Lost;
        }
        if self.wanted.is_some() {
            return Step::Keep; // the person's own choice stays, whatever the system's default is
        }
        match default {
            Some(d) if d != open => {
                let seen = match self.candidate.take() {
                    Some((c, n)) if c == d => n + 1,
                    _ => 1,
                };
                self.candidate = Some((d.to_string(), seen));
                if seen >= STEADY_TICKS {
                    self.open = None;
                    return Step::DefaultChanged;
                }
            }
            _ => self.candidate = None,
        }
        Step::Keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(wanted: Option<&str>, name: &str) -> Follower {
        let mut f = Follower::new(wanted.map(String::from));
        f.opened(name.into());
        f
    }

    #[test]
    fn follows_a_new_default_once_it_is_steady() {
        let mut f = opened(None, "Built-in");
        assert_eq!(f.tick(Some("Built-in"), true, false), Step::Keep);
        assert_eq!(f.tick(Some("AirPods"), true, false), Step::Keep);
        assert_eq!(f.tick(Some("AirPods"), true, false), Step::DefaultChanged);
        f.opened("AirPods".into());
        assert_eq!(f.tick(Some("AirPods"), true, false), Step::Keep);
    }

    #[test]
    fn a_flickering_default_is_ignored() {
        let mut f = opened(None, "Built-in");
        for d in ["AirPods", "Built-in", "AirPods", "Built-in"] {
            assert_eq!(f.tick(Some(d), true, false), Step::Keep);
        }
    }

    #[test]
    fn a_picked_microphone_stays_when_the_default_changes() {
        let mut f = opened(Some("Desk"), "Desk");
        for _ in 0..10 {
            assert_eq!(f.tick(Some("AirPods"), true, false), Step::Keep);
        }
        assert_eq!(f.wanted(), Some("Desk"));
    }

    #[test]
    fn a_microphone_that_stops_delivering_is_lost_without_any_error() {
        let mut f = opened(None, "AirPods");
        assert_eq!(f.tick(Some("AirPods"), true, false), Step::Keep);
        for _ in 1..STALLED_TICKS {
            assert_eq!(f.tick(Some("AirPods"), false, false), Step::Keep);
        }
        assert_eq!(f.tick(Some("AirPods"), false, false), Step::Lost);
        // Nothing could be opened: keep asking.
        assert_eq!(f.tick(None, false, false), Step::Lost);
    }

    #[test]
    fn a_picked_microphone_is_tried_again_once_then_the_default() {
        let mut f = opened(Some("Desk"), "Desk");
        f.tick(Some("Built-in"), true, false);
        assert_eq!(f.tick(Some("Built-in"), false, true), Step::Lost);
        assert_eq!(f.wanted(), Some("Desk"), "it worked before, so it is worth one more try");
        f.opened("Desk".into());
        assert_eq!(f.tick(Some("Built-in"), false, true), Step::Lost);
        assert_eq!(f.wanted(), None);
    }
}
