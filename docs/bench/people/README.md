# Voice fingerprints bench (remembering who is who)

Measured 2026-12-03 on a 4-core Linux CPU with **WeSpeaker ResNet34** (`voxceleb_resnet34.onnx`, 26,534,127 bytes,
Apache-2.0, sha256 `9fea6516d7ad6bf0a76c7689f5a49b65d330fad6dde96c91bb4435ffbfe056a1`, from
`Wespeaker/wespeaker-voxceleb-resnet34`, revision `ff1ac5bca8ef11e90662b879aa923979e0bd277b`), run on ONNX Runtime with
our own Kaldi-style 80-band features (`crates/meetesh-core/src/people/fbank.rs`). The model turns speech into 256
numbers (a fingerprint); the same voice gives similar numbers.

## How

`make_clips.py` makes 80 clips (10 neural Piper voices, each reading 8 different sentences, 407 s of speech).
`crates/meetesh-core/examples/embed_bench.rs` fingerprints every clip and compares them.

## Results

| | |
|---|---|
| Speed | 407 s of speech fingerprinted in 4.8 s (85 times real time) |
| Same voice, two clips (280 pairs) | median 0.89, 5 % below 0.72, lowest 0.36 |
| Different voices (2,880 pairs) | median 0.10, 95 % below 0.36, highest 0.55 |
| Equal error rate | about 1.1 % |
| Remembered 6 voices from 3 clips each, then identified their other clips | 30 of 30 right, 0 wrong, at any threshold from 0.30 to 0.70 |
| 4 voices never heard, 32 clips | wrongly given a name: 14 to 19 of 32 at threshold 0.30 to 0.40; **0 of 32 from 0.50 up** |

So a threshold of 0.5 or more keeps a stranger a stranger. The app suggests a name at **0.60 with a margin of 0.10 over the
next person** (a little above what this bench needs, because real voices vary more), and only ever as a suggestion
the person confirms.

End to end (`crates/meetesh-core/tests/people_real.rs`, ignored unless the models are supplied): a meeting of three
voices (two remembered, one stranger) is diarized with Sortformer, each speaker is fingerprinted from their own turns,
and matching names the two remembered voices correctly and leaves the stranger unnamed.

## What this does not show

All voices are text-to-speech: clean, consistent, no room echo, no overlap, one fixed way of speaking. Real people
change with mood, distance from the microphone, a bad connection and a cold; calls are compressed; people talk over
each other; two people can sound alike. Real accuracy will be lower and **has not been measured on real meetings**.
That is why a match is only ever a suggestion, and why a person's fingerprints can be deleted.
