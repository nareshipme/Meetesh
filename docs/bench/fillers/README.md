# Fillers ("um", "uh") in the transcript: what the speech model does with them

Question (from the backlog): when someone says "um" and "uh", does the speech model write them, drop them, or make
them up? That decides whether notes, hints and search should be made to ignore fillers. The "Hide ums" setting in the
transcript view already hides them from what is *shown*; this measures what is *there to hide*.

## Run it

```
python docs/bench/fillers/make_clips.py kokoro-v1.0.onnx voices-v1.0.bin /some/dir      # needs kokoro-onnx, soundfile
MEETESH_TEST_ASR_MODEL=/path/to/ggml-base.en.bin MEETESH_TEST_FILLER_DIR=/some/dir \
  cargo test -p meetesh-core --features whisper --test whisper_fillers --release -- --nocapture
# add MEETESH_TEST_ASR_LANG=en for a multilingual model
```

`fillers.tsv` lists the clips: four with fillers spoken (10 in all) and four controls, the same kind of sentence with
none. The clips are **synthetic speech** (Kokoro, four voices), clearly spoken, which is the easy case. Raw output is
in `raw-run.log`.

## Result (Linux CPU, 10 fillers spoken, 4 clean controls)

| model | kept (written) | dropped | invented (written, not spoken) |
|---|---|---|---|
| Whisper tiny.en | 5 / 10 | 5 | 0 |
| Whisper base.en | 6 / 10 | 4 | 0 |
| Whisper small (many languages), English | 6 / 10 | 4 | 0 |
| Whisper medium (many languages), English | 6 / 10 | 4 | 0 |

- Whisper keeps about half of the fillers it hears and **never made one up** on the clean control clips.
- "um" is mostly kept, "uh" and "hmm" are often dropped.
- Dropping can change the neighbouring words: base.en wrote "we need him one more engineer" for "we need, hmm, one more
  engineer" and "a 40,000" for "uh, forty thousand". That is a bigger problem than a missing "um", and no filler filter
  fixes it.

## What this means for the product

- Nothing was changed. Because the model already drops about half, and never invents any, the extra benefit of a
  filter on notes, hints or search is small, and no test shows that notes or hints get better with fillers removed.
  Search for "um" is not something people do. The display toggle stays as the only filler handling.
- A note-quality comparison (the same transcript with and without fillers, through the notes model) was **not** run.
  If someone sees notes cluttered by fillers on real meetings, that is the next measurement.

## Not measured

- Real, hurried, overlapping speech; accents; noise. Clearly spoken synthetic fillers are the easy case, so real
  numbers are probably worse.
- Parakeet (the model files are 650 MB and were not downloaded here); Large v3 / Large v3 Turbo.
- Fillers in Hindi, Telugu, Chinese or French ("matlab", "తో", "那个", "euh").
