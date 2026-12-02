//! Listening without start and stop: deciding, from the sound alone, when a meeting begins and ends.
//!
//! Two small pieces, both pure and tested without a microphone:
//!
//! - `Monitor` is an audio sink that costs almost nothing. It judges every 20 ms of sound as speech or not
//!   (against a noise level it learns), counts the speech, and keeps the last few seconds in memory so that
//!   a meeting that starts can include the moment just before it was noticed. It writes nothing to disk.
//! - `Tracker` is the rule: speech that keeps going starts a meeting; a long enough silence ends it; a
//!   "meeting" with hardly any speech in it was just noise and is thrown away.
//!
//! While nobody is talking nothing is stored: the only thing held is the last few seconds, in memory.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::audio::pipeline::FrameSink;
use crate::audio::TARGET_RATE;
use crate::Result;

const FRAME: usize = (TARGET_RATE / 50) as usize; // 20 ms

/// How the rule behaves. The defaults suit meetings; they can be changed without touching the logic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListenConfig {
    /// A meeting starts when this much speech is heard within `start_window_ms`.
    pub start_speech_ms: u64,
    pub start_window_ms: u64,
    /// A meeting ends after this long without speech.
    pub end_silence_ms: u64,
    /// A meeting with less speech than this in it is discarded (a cough, a door, a notification sound).
    pub min_meeting_speech_ms: u64,
    /// A meeting is closed after this long, and the next speech starts a new one.
    pub max_meeting_ms: u64,
    /// How much sound from before the start is kept (in memory) and included.
    pub preroll_ms: u64,
}

impl Default for ListenConfig {
    fn default() -> Self {
        ListenConfig {
            start_speech_ms: 4_000,
            start_window_ms: 12_000,
            end_silence_ms: 5 * 60_000,
            min_meeting_speech_ms: 20_000,
            max_meeting_ms: 3 * 3_600_000,
            preroll_ms: 15_000,
        }
    }
}

// ---------------------------------------------------------------------------------------------- Monitor

/// What the monitor has seen, readable from any thread.
#[derive(Default)]
pub struct Activity {
    /// Milliseconds of speech heard since the monitor started.
    speech_ms: AtomicU64,
    /// Milliseconds of sound seen since the monitor started.
    heard_ms: AtomicU64,
    /// Time of the end of the most recent speech, in ms since the monitor started (0 = none yet).
    last_speech_end_ms: AtomicU64,
}

impl Activity {
    pub fn speech_ms(&self) -> u64 {
        self.speech_ms.load(Ordering::Relaxed)
    }
    pub fn heard_ms(&self) -> u64 {
        self.heard_ms.load(Ordering::Relaxed)
    }
    pub fn last_speech_end_ms(&self) -> u64 {
        self.last_speech_end_ms.load(Ordering::Relaxed)
    }
}

/// The recent sound, held in memory only.
#[derive(Clone, Default)]
pub struct PreRoll(Arc<Mutex<VecDeque<f32>>>);

impl PreRoll {
    /// The sound kept so far, oldest first. (It is copied; the monitor keeps listening.)
    pub fn snapshot(&self) -> Vec<f32> {
        self.0.lock().unwrap().iter().copied().collect()
    }
}

/// Judges sound as speech or not, counts it, and keeps the last few seconds. See the module docs.
pub struct Monitor {
    activity: Arc<Activity>,
    pre_roll: PreRoll,
    cap: usize,
    pending: Vec<f32>,
    /// The quiet level of the room, learned: it follows the sound down quickly and up slowly.
    floor: f32,
}

impl Monitor {
    pub fn new(preroll_ms: u64) -> Self {
        Monitor {
            activity: Arc::default(),
            pre_roll: PreRoll::default(),
            cap: (preroll_ms * TARGET_RATE as u64 / 1000) as usize,
            pending: Vec::new(),
            floor: 0.002,
        }
    }

    pub fn activity(&self) -> Arc<Activity> {
        self.activity.clone()
    }

    pub fn pre_roll(&self) -> PreRoll {
        self.pre_roll.clone()
    }

    /// Is this 20 ms of sound speech? Louder than the room's usual level by a clear margin and above a
    /// small absolute level (so a silent microphone is never "speech").
    fn is_speech(&mut self, frame: &[f32]) -> bool {
        let rms = (frame.iter().map(|s| s * s).sum::<f32>() / frame.len().max(1) as f32).sqrt();
        let speech = rms > (self.floor * 3.0).max(0.006);
        // Learn the room's level from what is not speech; creep up slowly otherwise, so a loud room
        // eventually stops counting as speech.
        if !speech {
            self.floor += (rms - self.floor) * if rms < self.floor { 0.2 } else { 0.01 };
        } else {
            self.floor += (rms - self.floor) * 0.0005;
        }
        self.floor = self.floor.clamp(0.0005, 0.05);
        speech
    }
}

impl FrameSink for Monitor {
    fn on_samples(&mut self, samples: &[f32], _start_sample: u64) -> Result<()> {
        self.pending.extend_from_slice(samples);
        let mut used = 0;
        while self.pending.len() - used >= FRAME {
            let frame: Vec<f32> = self.pending[used..used + FRAME].to_vec();
            used += FRAME;
            let speech = self.is_speech(&frame);
            let heard = self.activity.heard_ms.fetch_add(20, Ordering::Relaxed) + 20;
            if speech {
                self.activity.speech_ms.fetch_add(20, Ordering::Relaxed);
                self.activity.last_speech_end_ms.store(heard, Ordering::Relaxed);
            }
        }
        self.pending.drain(..used);
        let mut ring = self.pre_roll.0.lock().unwrap();
        ring.extend(samples.iter().copied());
        let over = ring.len().saturating_sub(self.cap);
        ring.drain(..over);
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------- Tracker

/// Why a meeting ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    /// Nobody spoke for the configured time.
    Silence,
    /// It reached the longest allowed length; the next speech starts a new meeting.
    TooLong,
    /// Listening was paused or switched off.
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Speech has gone on long enough: start a meeting (include the pre-roll).
    Start,
    /// The meeting is over. `keep` is false when it held too little speech to be worth keeping.
    End { reason: EndReason, speech_ms: u64, keep: bool },
}

/// The rule that turns "was there speech in the last moment?" into start and end. Fed at a steady tick.
pub struct Tracker {
    cfg: ListenConfig,
    /// Recent ticks, oldest first: milliseconds of speech in each.
    recent: VecDeque<u64>,
    window_ticks: usize,
    active: Option<Active>,
}

struct Active {
    elapsed_ms: u64,
    speech_ms: u64,
    silent_ms: u64,
}

impl Tracker {
    pub fn new(cfg: ListenConfig) -> Self {
        Tracker { cfg, recent: VecDeque::new(), window_ticks: 0, active: None }
    }

    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    /// One step: `tick_ms` of time went by, of which `speech_ms` was speech (on any track).
    pub fn tick(&mut self, tick_ms: u64, speech_ms: u64) -> Option<Event> {
        let speech_ms = speech_ms.min(tick_ms);
        match &mut self.active {
            None => {
                self.window_ticks = (self.cfg.start_window_ms / tick_ms.max(1)).max(1) as usize;
                self.recent.push_back(speech_ms);
                while self.recent.len() > self.window_ticks {
                    self.recent.pop_front();
                }
                if self.recent.iter().sum::<u64>() >= self.cfg.start_speech_ms {
                    let heard: u64 = self.recent.iter().sum();
                    self.recent.clear();
                    self.active = Some(Active { elapsed_ms: 0, speech_ms: heard, silent_ms: 0 });
                    return Some(Event::Start);
                }
                None
            }
            Some(a) => {
                a.elapsed_ms += tick_ms;
                a.speech_ms += speech_ms;
                if speech_ms * 4 >= tick_ms {
                    a.silent_ms = 0;
                } else {
                    a.silent_ms += tick_ms;
                }
                let reason = if a.silent_ms >= self.cfg.end_silence_ms {
                    Some(EndReason::Silence)
                } else if a.elapsed_ms >= self.cfg.max_meeting_ms {
                    Some(EndReason::TooLong)
                } else {
                    None
                };
                reason.map(|r| self.finish(r))
            }
        }
    }

    /// Listening was paused or switched off (or a manual recording took over): close what is open.
    pub fn stop(&mut self) -> Option<Event> {
        self.recent.clear();
        self.active.is_some().then(|| self.finish(EndReason::Stopped))
    }

    fn finish(&mut self, reason: EndReason) -> Event {
        let a = self.active.take().expect("an active meeting");
        // The silence that ended it does not count as part of the speech, so only speech is judged.
        Event::End { reason, speech_ms: a.speech_ms, keep: a.speech_ms >= self.cfg.min_meeting_speech_ms }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: u64 = 250;

    /// Feed `seconds` of `speech` (true) or silence into the tracker; returns the events seen.
    fn run(t: &mut Tracker, seconds: u64, speech: bool) -> Vec<Event> {
        (0..seconds * 1000 / TICK).filter_map(|_| t.tick(TICK, if speech { TICK } else { 0 })).collect()
    }

    fn cfg() -> ListenConfig {
        ListenConfig { start_speech_ms: 4_000, start_window_ms: 12_000, end_silence_ms: 60_000, min_meeting_speech_ms: 20_000, max_meeting_ms: 600_000, preroll_ms: 10_000 }
    }

    #[test]
    fn a_little_noise_does_not_start_a_meeting() {
        let mut t = Tracker::new(cfg());
        // two seconds of speech, a long gap, two more seconds: never four seconds within twelve
        let mut ev = run(&mut t, 2, true);
        ev.extend(run(&mut t, 30, false));
        ev.extend(run(&mut t, 2, true));
        ev.extend(run(&mut t, 30, false));
        assert!(ev.is_empty() && !t.is_active(), "{ev:?}");
    }

    #[test]
    fn speech_that_keeps_going_starts_a_meeting() {
        let mut t = Tracker::new(cfg());
        let ev = run(&mut t, 6, true);
        assert_eq!(ev, vec![Event::Start]);
        assert!(t.is_active());
        // and it only starts once
        assert!(run(&mut t, 20, true).is_empty());
    }

    #[test]
    fn talk_with_pauses_still_starts_one() {
        let mut t = Tracker::new(cfg());
        // 1 s of speech, 2 s of pause, repeated: 4 s of speech within 12 s is reached
        let mut ev = vec![];
        for _ in 0..6 {
            ev.extend(run(&mut t, 1, true));
            ev.extend(run(&mut t, 2, false));
        }
        assert_eq!(ev, vec![Event::Start]);
    }

    #[test]
    fn pauses_inside_a_meeting_do_not_end_it_but_a_long_silence_does() {
        let mut t = Tracker::new(cfg());
        run(&mut t, 30, true); // starts
        assert!(run(&mut t, 50, false).is_empty(), "50 s of quiet is a pause, not the end");
        run(&mut t, 5, true); // they carry on
        assert!(run(&mut t, 59, false).is_empty());
        let ev = run(&mut t, 5, false);
        match ev.as_slice() {
            [Event::End { reason: EndReason::Silence, keep: true, .. }] => {}
            other => panic!("{other:?}"),
        }
        assert!(!t.is_active(), "back to listening");
    }

    #[test]
    fn a_meeting_with_hardly_any_speech_is_thrown_away() {
        let mut t = Tracker::new(cfg());
        let mut ev = run(&mut t, 5, true); // starts
        ev.extend(run(&mut t, 70, false)); // then nothing
        match ev.as_slice() {
            [Event::Start, Event::End { reason: EndReason::Silence, keep: false, speech_ms }] => assert!(*speech_ms < 20_000),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_very_long_meeting_is_closed_and_the_next_speech_starts_a_new_one() {
        let mut t = Tracker::new(cfg());
        let ev = run(&mut t, 700, true);
        assert_eq!(ev.len(), 3, "start, too long, start again: {ev:?}");
        assert_eq!(ev[0], Event::Start);
        assert!(matches!(ev[1], Event::End { reason: EndReason::TooLong, keep: true, .. }));
        assert_eq!(ev[2], Event::Start);
    }

    #[test]
    fn stopping_closes_an_open_meeting_and_forgets_a_started_one() {
        let mut t = Tracker::new(cfg());
        assert!(t.stop().is_none(), "nothing open");
        run(&mut t, 3, true); // part way to a start
        assert!(t.stop().is_none());
        assert!(run(&mut t, 2, true).is_empty(), "the 3 s before the stop do not count towards a start");
        run(&mut t, 30, true);
        assert!(matches!(t.stop(), Some(Event::End { reason: EndReason::Stopped, keep: true, .. })));
        assert!(!t.is_active());
    }

    fn tone(ms: u64, amp: f32) -> Vec<f32> {
        (0..ms * TARGET_RATE as u64 / 1000).map(|i| (i as f32 * 0.3).sin() * amp).collect()
    }

    #[test]
    fn the_monitor_hears_speech_and_ignores_a_quiet_room() {
        let mut m = Monitor::new(10_000);
        let a = m.activity();
        m.on_samples(&tone(5_000, 0.001), 0).unwrap(); // a quiet room
        assert_eq!(a.speech_ms(), 0, "a quiet room is not speech");
        m.on_samples(&tone(2_000, 0.2), 0).unwrap(); // someone talking
        assert!((1_800..=2_000).contains(&a.speech_ms()), "{}", a.speech_ms());
        assert_eq!(a.heard_ms(), 7_000);
        assert!(a.last_speech_end_ms() >= 6_900);
        // a silent (zero) microphone is never speech
        let mut z = Monitor::new(1_000);
        z.on_samples(&vec![0.0; 16_000], 0).unwrap();
        assert_eq!(z.activity().speech_ms(), 0);
    }

    #[test]
    fn a_steady_loud_room_stops_counting_as_speech() {
        let mut m = Monitor::new(1_000);
        m.on_samples(&tone(120_000, 0.03), 0).unwrap(); // two minutes of a constant fan
        let early = m.activity().speech_ms();
        let before = m.activity().speech_ms();
        m.on_samples(&tone(30_000, 0.03), 0).unwrap();
        let later = m.activity().speech_ms() - before;
        assert!(later < 3_000, "after learning the room, a constant sound is not speech ({later} ms of {early} early)");
    }

    #[test]
    fn the_monitor_keeps_only_the_last_few_seconds_in_memory() {
        let mut m = Monitor::new(2_000);
        let pre = m.pre_roll();
        m.on_samples(&tone(10_000, 0.1), 0).unwrap();
        assert_eq!(pre.snapshot().len(), 2 * TARGET_RATE as usize, "two seconds, no more");
        // the newest sound is what stays
        m.on_samples(&vec![0.5; 100], 0).unwrap();
        let s = pre.snapshot();
        assert!(s[s.len() - 100..].iter().all(|v| *v == 0.5));
    }

    #[test]
    fn the_monitor_handles_sound_that_arrives_in_odd_sized_pieces() {
        let mut a = Monitor::new(1_000);
        let mut b = Monitor::new(1_000);
        let sound = tone(4_000, 0.2);
        a.on_samples(&sound, 0).unwrap();
        for chunk in sound.chunks(137) {
            b.on_samples(chunk, 0).unwrap();
        }
        assert_eq!(a.activity().speech_ms(), b.activity().speech_ms());
        assert_eq!(a.activity().heard_ms(), b.activity().heard_ms());
    }
}
