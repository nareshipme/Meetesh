//! Sets of audio frame numbers, kept as sorted, separate, half-open ranges `[from, to)`.
//!
//! The phone numbers every half-second frame of a listening session; "which frames does the laptop already hold" and
//! "which frames are still missing" are then set questions (design: `docs/design/phone-companion.md`, phase 3). Frame
//! numbers are plain `u32`s that do not wrap within one session (a session would have to run for 68 years).

use serde::{Deserialize, Serialize};

/// A set of frame numbers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ranges(Vec<(u32, u32)>);

impl Ranges {
    pub fn new() -> Self {
        Ranges(Vec::new())
    }

    /// From any list of ranges (unsorted, overlapping, empty ones allowed).
    pub fn from_pairs(pairs: impl IntoIterator<Item = (u32, u32)>) -> Self {
        let mut r = Ranges::new();
        for (a, b) in pairs {
            r.insert(a, b);
        }
        r
    }

    /// The ranges as `(from, to)` pairs, in order.
    pub fn pairs(&self) -> &[(u32, u32)] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How many frames are in the set.
    pub fn len(&self) -> u64 {
        self.0.iter().map(|(a, b)| (*b - *a) as u64).sum()
    }

    pub fn contains(&self, n: u32) -> bool {
        self.0.binary_search_by(|&(a, b)| if n < a { std::cmp::Ordering::Greater } else if n >= b { std::cmp::Ordering::Less } else { std::cmp::Ordering::Equal }).is_ok()
    }

    /// Add `[from, to)`. Touching and overlapping ranges become one. An empty or backwards range adds nothing.
    pub fn insert(&mut self, from: u32, to: u32) {
        if from >= to {
            return;
        }
        let (mut from, mut to) = (from, to);
        let mut out: Vec<(u32, u32)> = Vec::with_capacity(self.0.len() + 1);
        let mut placed = false;
        for &(a, b) in &self.0 {
            if b < from {
                out.push((a, b)); // entirely before, not even touching
            } else if a > to {
                if !placed {
                    out.push((from, to));
                    placed = true;
                }
                out.push((a, b));
            } else {
                from = from.min(a); // overlaps or touches: absorb it
                to = to.max(b);
            }
        }
        if !placed {
            out.push((from, to));
        }
        self.0 = out;
    }

    /// The frames of `[from, to)` that are not in this set, as ranges.
    pub fn missing_within(&self, from: u32, to: u32) -> Ranges {
        let mut out = Ranges::new();
        let mut cursor = from;
        for &(a, b) in &self.0 {
            if b <= cursor {
                continue;
            }
            if a >= to {
                break;
            }
            if a > cursor {
                out.insert(cursor, a.min(to));
            }
            cursor = cursor.max(b);
            if cursor >= to {
                break;
            }
        }
        if cursor < to {
            out.insert(cursor, to);
        }
        out
    }

    /// What `other` has that this set lacks (the part of `other` still to be sent here).
    pub fn lacking_from(&self, other: &Ranges) -> Ranges {
        let mut out = Ranges::new();
        for &(a, b) in &other.0 {
            for &(x, y) in self.missing_within(a, b).pairs() {
                out.insert(x, y);
            }
        }
        out
    }

    /// The ranges cut into pieces of at most `max` frames, in order (the size of one upload).
    pub fn chunks(&self, max: u32) -> Vec<(u32, u32)> {
        let max = max.max(1);
        let mut out = Vec::new();
        for &(a, b) in &self.0 {
            let mut x = a;
            while x < b {
                let y = x.saturating_add(max).min(b);
                out.push((x, y));
                x = y;
            }
        }
        out
    }

    /// The first frame number not covered when counting from 0 (everything below it is held without a gap).
    pub fn contiguous_from_zero(&self) -> u32 {
        match self.0.first() {
            Some(&(0, b)) => b,
            _ => 0,
        }
    }

    /// The first frame number at or after `start` that is not in the set: everything from `start` up to it is held
    /// without a gap (equal to `start` when `start` itself is missing).
    pub fn contiguous_from(&self, start: u32) -> u32 {
        for &(a, b) in &self.0 {
            if start >= a && start < b {
                return b;
            }
        }
        start
    }

    /// Text for storing: "0-120,150-200".
    pub fn to_text(&self) -> String {
        self.0.iter().map(|(a, b)| format!("{a}-{b}")).collect::<Vec<_>>().join(",")
    }

    /// Read what [`Ranges::to_text`] wrote; anything unreadable is left out.
    pub fn from_text(s: &str) -> Ranges {
        Ranges::from_pairs(s.split(',').filter_map(|p| {
            let (a, b) = p.trim().split_once('-')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(p: &[(u32, u32)]) -> Ranges {
        Ranges::from_pairs(p.iter().copied())
    }

    #[test]
    fn inserting_merges_touching_and_overlapping_ranges() {
        let mut x = Ranges::new();
        x.insert(10, 20);
        x.insert(30, 40);
        assert_eq!(x.pairs(), &[(10, 20), (30, 40)]);
        x.insert(20, 30);
        assert_eq!(x.pairs(), &[(10, 40)], "touching ranges join");
        x.insert(5, 12);
        x.insert(38, 60);
        assert_eq!(x.pairs(), &[(5, 60)]);
        x.insert(7, 7);
        x.insert(9, 3);
        assert_eq!(x.pairs(), &[(5, 60)], "empty and backwards ranges add nothing");
        assert_eq!(x.len(), 55);
        assert_eq!(r(&[(50, 60), (0, 5), (4, 10)]).pairs(), &[(0, 10), (50, 60)], "order does not matter");
    }

    #[test]
    fn membership_is_half_open() {
        let x = r(&[(10, 20), (30, 31)]);
        assert!(!x.contains(9) && x.contains(10) && x.contains(19) && !x.contains(20));
        assert!(x.contains(30) && !x.contains(31));
        assert!(!Ranges::new().contains(0));
    }

    #[test]
    fn what_is_missing_within_a_window() {
        let held = r(&[(0, 10), (20, 30), (40, 50)]);
        assert_eq!(held.missing_within(0, 50).pairs(), &[(10, 20), (30, 40)]);
        assert_eq!(held.missing_within(5, 25).pairs(), &[(10, 20)]);
        assert_eq!(held.missing_within(50, 60).pairs(), &[(50, 60)]);
        assert_eq!(held.missing_within(12, 18).pairs(), &[(12, 18)]);
        assert!(held.missing_within(22, 28).is_empty());
        assert_eq!(Ranges::new().missing_within(3, 9).pairs(), &[(3, 9)]);
        assert!(held.missing_within(9, 9).is_empty());
    }

    #[test]
    fn what_the_laptop_still_needs_from_the_phone() {
        // The phone has frames 0..100 stored; the laptop received 0..40 and 60..100 live.
        let phone_has = r(&[(0, 100)]);
        let laptop_has = r(&[(0, 40), (60, 100)]);
        assert_eq!(laptop_has.lacking_from(&phone_has).pairs(), &[(40, 60)]);
        // Nothing to send once it is complete, and sending the same thing twice changes nothing.
        let mut laptop = laptop_has.clone();
        laptop.insert(40, 60);
        assert!(laptop.lacking_from(&phone_has).is_empty());
        laptop.insert(40, 60);
        assert_eq!(laptop.pairs(), &[(0, 100)]);
        // The phone has less than the laptop: nothing is asked for.
        assert!(r(&[(0, 100)]).lacking_from(&r(&[(10, 20)])).is_empty());
    }

    #[test]
    fn uploads_are_cut_into_small_pieces() {
        assert_eq!(r(&[(0, 25), (100, 103)]).chunks(10), vec![(0, 10), (10, 20), (20, 25), (100, 103)]);
        assert!(Ranges::new().chunks(10).is_empty());
        assert_eq!(r(&[(0, 3)]).chunks(0), vec![(0, 1), (1, 2), (2, 3)], "a size of zero is treated as one");
        assert_eq!(r(&[(u32::MAX - 2, u32::MAX)]).chunks(5), vec![(u32::MAX - 2, u32::MAX)]);
    }

    #[test]
    fn contiguous_from_any_start() {
        let x = r(&[(1, 40), (60, 100)]);
        assert_eq!(x.contiguous_from(1), 40);
        assert_eq!(x.contiguous_from(40), 40, "the first missing frame itself");
        assert_eq!(x.contiguous_from(60), 100);
        assert_eq!(Ranges::new().contiguous_from(1), 1);
    }

    #[test]
    fn contiguous_prefix_and_text_round_trip() {
        assert_eq!(r(&[(0, 40), (60, 100)]).contiguous_from_zero(), 40);
        assert_eq!(r(&[(5, 40)]).contiguous_from_zero(), 0, "a gap at the start means nothing is safe");
        assert_eq!(Ranges::new().contiguous_from_zero(), 0);
        let x = r(&[(0, 120), (150, 200)]);
        assert_eq!(x.to_text(), "0-120,150-200");
        assert_eq!(Ranges::from_text(&x.to_text()), x);
        assert_eq!(Ranges::from_text("garbage,3-x,5-9, 1-2 "), r(&[(5, 9), (1, 2)]));
        assert!(Ranges::from_text("").is_empty());
    }
}
