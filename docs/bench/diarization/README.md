# Speaker diarization bench (who spoke when)

Measured 2026-12-02 on a 4-core Linux CPU with **NVIDIA Nemotron-3 Diarization** (Sortformer v3, up to 8
speakers, OpenMDW-1.1 licence), ONNX export from `altunenes/parakeet-rs`, run through `parakeet-rs` on
ONNX Runtime (the runtime Parakeet speech already uses). The model is `nemotron3_diar_v3.onnx`, 402,167,515
bytes (383.5 MiB), sha256 `c32d6056f1ca52bdd50a74e1e7c66d91e5147bc29f19ffa4c39cbe5452397d15`.

## How

`make_convo.py` builds scripted meetings with neural Piper voices (ryan, amy, alan, lessac) and a known
timeline; `score.py` gives, per 0.1 s frame of speech, the share labelled with the right speaker (best
matching of found to true speakers; frames where two people talk count as wrong), plus how many speakers
were found. The example is `crates/meetesh-core/examples/diar_bench.rs`.

## Results (default 30 s "offline" profile)

| Audio | Speakers true / found | Frames with the right speaker | Run time | Peak RAM |
|---|---|---|---|---|
| 33 s, 2 voices | 2 / 2 | 95.0 % | 0.5 s | 617 MB |
| 50 s, 3 voices | 3 / 3 | 92.1 % | 0.6 s | 627 MB |
| 61 s, 4 voices | 4 / 4 | 92.9 % | 1.0 s | 653 MB |
| 43 s, 3 voices, turns overlap by 0.8 s | 3 / 3 | 90.8 % | 0.6 s | 617 MB |
| 50 s, 3 voices, background noise | 3 / 3 | 90.5 % | 0.6 s | 628 MB |
| 20 min, 4 voices, whole file at once | 4 / 4 | 93.0 % | 21 s | 1027 MB |
| 20 min, fed in 10 s pieces (streaming) | 4 / 4 | 93.0 % | 25 s | 748 MB |
| 61 min, fed in 10 s pieces (streaming) | 4 / 4 | 93.0 % | 68 s | 896 MB |

- Speed is about 50 to 80 times faster than real time, so a one-hour meeting is labelled in about a minute.
- Feeding the audio in pieces (`feed`) keeps the speaker identities across the whole meeting and uses less
  memory than doing the file in one go (which grew about 19 MB per audio minute); streaming grows about 3 MB per minute.
- The low-latency profile (1 s) gave the same accuracy and ran 20 times slower (2.5x real time on 4 cores),
  so it is not used for finished meetings.
- With the first test voices (espeak, robotic formant synthesis) the model found **one** speaker every time
  (47 %, 32 %, 26 % of frames "right" by chance). It is made for human voices.

## What this does not show

All voices are text-to-speech: clean, no room echo, one microphone, regular turns. Real meetings (several people
in one room on one microphone, people talking over each other, similar voices, a bad connection) will be
worse, and this has **not been tried on a real recording**. Treat the numbers as "the model works and is fast
enough", not as an accuracy claim.

## Night 5: could speakers be told apart live, while the meeting runs?

Question from the maintainer: the live screen shows only "You" and "Others"; can "Speaker 1, 2, 3" appear during
the meeting? Measured with the same model, the same scripted meetings (3 and 4 voices, 50 s and 61 s) and the same
scorer, but feeding the audio in small pieces the way a recording would, and writing down after each piece how far
the labels reach (`diar_bench` now prints a `trace`; `PIECE_S` sets the piece length). Same 4-core CPU.

| Profile | Label lag (audio fed minus end of newest label) | Right speaker | Speed | CPU used |
| --- | --- | --- | --- | --- |
| offline (what finished meetings use) | up to 30 s, in steps: labels arrive in 30 s blocks | 92.1 % (3 voices), 92.9 % (4) | 60 times real time | about 5 CPU-seconds per minute of audio |
| low latency, 5 s pieces | 0.3 to 1.2 s | 91.8 % (3 voices), 92.9 % (4) | 3.2 to 3.4 times real time | about 67 CPU-seconds per minute of audio |
| low latency, 1 s pieces | median 0.7 s, 90th percentile 1.0 s, max 1.7 s | 92.9 % (4) | 3.3 times real time | same |

What this says:
- **It can be done:** with the low-latency profile a speaker label follows the speech by about a second, and the
  accuracy is the same as for the finished-meeting pass. Speaker identities stayed stable across the whole file
  (the scorer maps them one to one over the whole run, so a flip would have cost accuracy).
- **The price is the CPU:** about **one full CPU core all through the meeting** (67 CPU-seconds per 61 s of audio),
  against about 5 CPU-seconds for the finished-meeting pass. On this 4-core machine that leaves 3 cores for live
  transcription and everything else; **the two competing was not measured**, and it is the first thing to measure
  next (live words falling behind would be worse than "Others"). Only the other participants' track needs it: your
  own microphone is already "You", so half the audio is saved in a two-sided call.
- **Names are a second step:** the live labels are anonymous (Speaker 1, 2, 3). Showing a remembered name live would
  mean also computing a voice fingerprint on the running audio and matching it, which was **not measured**; today
  that happens only after the meeting, with the user confirming each name.

What this does not show: same limits as above (clean synthetic voices, one microphone, regular turns, nothing
tried on a real recording), plus: the run was a file fed fast, not a real-time capture; no transcription was running
beside it; the first label of a new voice can only come once the voice has spoken for a few seconds (not measured
separately). Decision: worth a prototype behind a switch only if the competition with live transcription measures
acceptable on the slowest machine we support. No product code was written.

