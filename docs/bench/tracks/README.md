# Tracks of work: bench (Phase A, core only)

What was measured: whether the automatic filing in `crates/meetesh-core/src/tracks` puts the right stretches of
conversation under the right track, without a model. This is the keyword-statistics baseline (TF-IDF and cosine). A
language model will only be asked for a track's *name* and *running summary* (Phase B), so these numbers say how well
the part that decides **what belongs together** works.

## How

`cargo test -p meetesh-core --lib tracks::tests::bench -- --ignored --nocapture` (and `sweep` for the settings table).

Scripted, deterministic meetings (a fixed pseudo-random source, 40 runs per row): twelve meetings per run, each with
one to three stretches of 10 to 17 transcript lines. Three real recurring topics (vendor contract, product launch,
hiring), one one-off topic (infrastructure), and small talk in about one stretch in five. Small talk uses different
words every time, because real small talk does not repeat itself (the first version of this bench reused the same
words, and the filer correctly treated that as a recurring topic: 99% of small talk "filed", a bench bug, not a product bug).
Every line mixes four topic words with seven everyday words. **Noise** is the chance that a topic word comes from
another topic instead, standing for threads that overlap ("the launch needs the contract signed").

Meetings are filed in order, as the app would, then every true stretch is judged by where its middle ended up.

## Result (shipped settings: window 6, split below 0.30, join at 0.35 with a 0.10 margin)

| Noise | Topic changes found (±2 lines) | Filed under the right track | Recurring stretches filed at all | Small talk wrongly filed | Tracks made (3 real) |
|---|---|---|---|---|---|
| 0.00 | 86% | 100% | 100% | 0% | 3.0 |
| 0.15 | 87% | 92% | 100% | 0% | 3.0 |
| 0.30 | 82% | 61% | 98% | 0% | 2.8 |
| 0.45 | 68% | 56% | 97% | 0% | 5.1 |

The settings came from a sweep (`sweep`, 30 other runs per row). Lower thresholds, the first guess, gave 70% right at
noise 0.15 and 48% at 0.30: they merged topics.

## What this says, honestly

- It never filed small talk and made no track from a topic that came up once, in all 1,800 small-talk stretches.
- With clearly separate topics it is exact. With moderate overlap (15% of topic words from another thread) it is right
  about 9 times in 10. With heavy overlap (30%+) it is right only about 6 times in 10, and at 45% it also starts
  splitting one topic into several tracks. Real meetings are probably between 0.15 and 0.30: expect it to be useful but
  to need the correction buttons now and then.
- About one topic change in eight is missed even without noise: short stretches next to small talk are merged into their neighbour.
- This is synthetic text with a fixed vocabulary. Real speech has paraphrase ("the deal" / "the contract"), which keyword
  matching cannot see; that is where a model should help. Not measured on real meetings yet.

## What Phase B should try

1. Let the local model decide the close calls (a stretch that scores between 0.2 and 0.35 against the best track): ask it
   "is this about the same thing as this summary?" and measure whether it beats the threshold.
2. Use the model to merge tracks that keep alternating (the 0.45 fragmentation).
3. A real-meeting check once there are a few weeks of the maintainer's own meetings (opt-in, local, never committed).
