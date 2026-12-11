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

## Status on demand: owners, due dates, status lines (rules, not a model)

`tracks/commitments.rs` finds, from the words of an action item and the transcript, **who it is for**, **who asked** and **when it is due**, and writes each track's five-line status (Done / In progress / Blocked on / Next step / Changed). All keyword rules; when they are unsure they say nothing.

Measured with `cargo test -p meetesh-core --lib commitments_bench -- --nocapture` on 25 action items written by hand in the way people phrase them:

| | result |
|---|---|
| owners found | 14 of 14 that the words name |
| wrong or invented owners | 0 |
| due dates right | 17 of 17 that the words give |
| invented due dates | 0 |

**Read this honestly:** the same person (an AI session) wrote the rules and the 25 cases, so 100% mostly says the rules cover the phrasings that came to mind, not how they do on real meetings. The cases were chosen to include traps ("Friday's notes", "Legal to confirm", a verb at the start, a bare date that has passed). Real transcripts will have phrasing nobody thought of; the expected result there is: many owners and dates missed (shown empty), few wrong. The test fails if any owner is wrong or any date is invented, so a regression towards guessing is caught. Asker detection (the speaker of the line that sounds like a request and shares words with the action) is covered by unit tests with two scripted meetings, not by this table. Dates are worked out in UTC from the meeting's date.

What to do next with real data: record 5 real meetings, list the action items the app found and what it filled in, and count right, missing and wrong by hand; write that in docs/VERIFICATION.md.

## Hints from tracks (synthetic)

`cargo test -p meetesh-core --lib bench_on_synthetic_live_talk -- --nocapture` runs 13 live-talk snippets against three tracks (Acme renewal, Spring launch, Hiring). Result: 9 of 9 right, 0 wrong track, 4 of 4 correctly silent (small talk, an unknown topic, and one sentence that mixes three tracks). Same caveat as above: the matching rules and the cases come from one author, so this shows the rules behave as designed, not how they do on real conversation. Words only, no meaning: a paraphrase that shares no distinctive word with the track finds nothing. Embeddings are added only if real use shows this missing too often.

## Is it too many tracks? (measure on your own meetings)

A 30 minute meeting was seen to make 5-6 tracks, many of them single-meeting and named from filler words. Before
changing how stretches are filed, measure on real meetings. The script opens your database **read-only** and
never writes:

```bash
cargo run -p meetesh-core --example track_stats -- "<path to meetesh.db>" --sample 20
```

| Measure | What it prints | Target |
| --- | --- | --- |
| Tracks per meeting | median tracks touched per meeting, and per 30 minutes | median 1-2 for a 30 minute meeting |
| Single-meeting tracks | share of tracks that only one meeting touches | under about 30% |
| Filing quality | 20 spread-out stretches with their track name; you mark each yes or no by hand | 80% or more yes |

Only the first two measures are plain numbers that are safe to share. The `--sample` list prints a little meeting
text to your own terminal and nowhere else; leave it off to print numbers only. Record the numbers here, with the
date and how many meetings, before and after any change to how stretches are filed, so a change is judged on
measurements and not on how it feels.

Baseline on real meetings: **not measured yet** (the author has no real meetings in the cloud container). The
script itself was run on a small made-up database (2 meetings, 2 tracks) and printed the numbers as expected.

**Owners from requests (added later):** an action with no owner of its own now takes one from the request in the meeting. "Priya, can you get the redline reviewed" makes the action Priya's; the same request from the other side of the call with nobody named ("Can you send the budget by Monday") makes it **yours**; a request you made, one put to everyone ("can we get ...") or to two named people leaves it empty. First-person forms ("I'm going to", "Let me", "Me to", "You to") count as yours. Covered by one unit test with scripted lines, not by real meetings; the rule "never name the wrong person" is the thing to watch there, so expect it to miss more than it gets wrong.
