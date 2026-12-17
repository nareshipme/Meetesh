# Languages

Meetesh can transcribe English, Hindi, Telugu, Chinese and French, and writes **notes, titles, hints and Chat answers in English** whatever was spoken. The transcript itself stays in the language that was spoken.

## How to set it up

1. **Settings > Models & notes > Speech to text**: choose a model marked **many languages**. The English-only models (Tiny, Base, Small compact) cannot do Hindi, Telugu or Chinese. Parakeet detects the language itself but covers European languages (French yes; Hindi, Telugu and Chinese no).
2. Download it (the first time only).
3. Under it, **Language spoken in your meetings**: pick the language when a meeting is in one language, or **Detect automatically** for a meeting that switches. The choice applies to the next recording. Forcing one language is more reliable: automatic detection can guess wrong on a short remark.
4. Nothing to set for the notes: **Meeting notes and titles** are written in English by the same on-device model that writes them today (Gemma). An online notes provider, if you turned one on, gets the same instruction.

Which model to start with:

| Model | Size | Use it for |
|---|---|---|
| Whisper Small (many languages, compact) | 190 MB | French and Chinese; Hindi is understandable but has mistakes; Telugu is weak. Fastest. |
| Whisper Medium (many languages) | 539 MB | Better Hindi and Telugu than Small; about three times slower. |
| Whisper Large v3 Turbo (many languages) | 574 MB | The first thing to try for Hindi, Chinese and French on a recent computer. |
| Whisper Large v3 (many languages, most accurate) | 1.1 GB | The one to try for Telugu if Medium is not enough. Slow: better for notes after a meeting than for live captions. |

## What was measured, and what was not

Measured here, on a Linux CPU with **synthetic speech** (a speech synthesizer reading one Hindi, one Chinese and one French sentence; no real voices, no noise, no accents). It shows the models load, honour the chosen language, write in the right script, and roughly how long they take. It is **not** an accuracy figure for real meetings. See `docs/bench/languages/README.md` for the raw output.

- **French**: Small wrote the sentence exactly; Medium and Large v3 Turbo did as well apart from one name.
- **Hindi**: Small gets most words with some wrong letters; Medium and Large v3 Turbo got the sentence right apart from small spelling differences.
- **Chinese**: wrong words at every size on this synthesizer's voice, so the real quality is unknown. Small wrote Traditional characters; Meetesh now prompts the model for Simplified when Chinese is chosen (automatic detection can still give Traditional).
- **Telugu**: could not be judged properly. The only Telugu voice available here (a rough synthesizer) is barely intelligible to a person. With it, Small and Medium wrote nothing useful; Large v3 Turbo gave mixed-script garbage when Telugu was chosen, but with automatic detection it wrote the sentence as Telugu in **Latin letters**, close to what was said. So Telugu is the least certain of the five: Whisper is known to be weakest on it. Try both "Telugu" and "Detect automatically" with Medium or Large v3 on a real recording before relying on it. If Telugu comes out in Latin letters, the notes model can still usually follow it, but search will not match Telugu script.
- **Automatic detection** guessed the right language on the Hindi, Chinese and French clips; on a rougher Hindi voice Small guessed Latin and wrote the Hindi in English letters, and on the unintelligible Telugu clip it guessed other languages. That is why picking the language is advised.
- **Notes in English** were checked with the real notes model (Gemma 4 E2B): a Hindi, a Telugu, a Chinese and a French call (hand-written transcripts) all came out as English notes and an English title, with the right decision and days. Not checked: without the English instruction, real transcripts with recognition errors, long meetings.
- **Speed** on this shared CPU (no GPU, busy): Small about 1.2x the audio's length, Medium about 3.5x, Large v3 Turbo about 5x (it should be faster than Medium; treat these as rough). Live captions need faster than real time, so on a slow machine use Small live, or record and let a larger model transcribe afterwards. Apple silicon and GPUs are much faster; not measured.

## What works in English only (known limits)

- **Hide ums and repeated words** only knows English fillers.
- **Search** finds words in all five languages. For Chinese, Japanese and Korean it looks for the text you typed anywhere in the notes and transcripts (the normal word index cannot split them), which is a little slower. **Chat** picks its search words by spaces, so a question in Chinese finds little; ask Chat in English (it finds the Chinese text only if the words match, so for Chinese meetings use Search).
- **Notes about a Hindi, Telugu or Chinese meeting** depend on how well the notes model understands that language. This was checked on hand-written transcripts (see below), not on real recordings.
- Thread suggestions, "Yours" matching of your name and the profile use the words as written: a name in Devanagari or Telugu script will not match a Latin spelling.
