# Languages: speech to text and English notes (2026-12-17)

What this measures: whether the multilingual Whisper models and the notes model (Gemma 4 E2B) do what Meetesh now promises for Hindi, Telugu, Chinese and French: transcribe in the language spoken, write the notes in English. **It is a smoke test on synthetic speech and hand-written transcripts, not an accuracy measurement on real meetings.** Real voices, noise, accents and Hindi-English mixing will be worse.

## Speech to text

Clips (16 kHz mono WAV, one sentence each, 5 to 8 seconds):

- Hindi, Chinese, French: Kokoro-82M voices (`hf_alpha`, `zf_xiaobei`, `ff_siwis`), made with `make_clips_kokoro.py`. Sentence: "In yesterday's meeting we discussed the budget. Priya will send the report by Friday."
- Telugu: Kokoro has no Telugu voice. The only Telugu synthesizer here was `espeak-ng -v te`, which is barely intelligible even to a person. **Telugu is therefore barely measured**: forced Telugu failed in every model, but Large v3 Turbo with automatic detection wrote the sentence as Telugu in Latin letters. That says little about real Telugu speech, except that it is the least certain language.

Run: `MEETESH_TEST_MULTI_MODEL=<ggml model> MEETESH_TEST_LANG_DIR=<dir with hi.wav te.wav zh.wav fr.wav> cargo test -p meetesh-core --features whisper --test whisper_languages -- --nocapture`

What each model wrote (language forced / detected automatically):

| Clip | Small (190 MB) | Medium (539 MB) | Large v3 Turbo (574 MB) |
|---|---|---|---|
| Hindi, forced | कल की बैट्खग में हमने बजज़ट पर चर्चा की प्र्या शुक्रवार तक रिपोर्ट बेजेगी | कल की बैथक में हमने बज़ट पर चर्चा की प्रिया शुक्रवार तक रिपॉर्ट भेजेगी। | कल की बैठक में हमने बजट पर चर्चा की प्रिया शुक्रवार तक रिपोर्ट भेजेगी |
| Hindi, detected | same as forced (on this clip) | same | same |
| Chinese, forced | Simplified (after the Simplified prompt added in this change); several wrong words | Simplified, several wrong words | Simplified, several wrong words |
| Chinese, detected | **Traditional** characters, several wrong words | same as forced | same as forced |
| French, forced | exactly right | right except "Priat" for "Priya" | exactly right |
| Telugu, forced | not Telugu (mixed scripts, English guesses) | "illos" | mixed-script garbage |
| Telugu, detected | English guess ("It's an unusual fear Serpent") | Russian letters ("Ниннати сама механ…") | **Telugu in Latin letters, close to the spoken words** ("Ninnati samamehan lomanan badgetturinci charcinciamu…"); language detected as English (p 0.46) |

Reading it: French is solved even by Small. Hindi is good from Medium up and understandable from Small. Chinese on this synthetic voice is wrong in words at every size (the synthesizer's tones are probably part of the cause; unmeasured on real speakers). Detection picked the right language on the Hindi, Chinese and French clips for every model (probabilities 0.94 to 0.999), except that Small wrote Chinese in Traditional characters (the Simplified prompt only applies when Chinese is chosen). On the rougher espeak Hindi clip, Small once guessed Latin (p 0.22) and wrote the Hindi in English letters. On the Telugu clip detection guessed Latin, Latin and English.

Speed (this Linux CPU, no GPU, also busy with other work, so only a rough guide): Small about 1.2 times the audio's length per clip, Medium about 3.5 times, Large v3 Turbo about 5 times (Turbo should be faster than Medium; the machine was busier during its run). Live captions need faster than real time, so for live use pick Small on a slow computer.

Checksums: the manifest checksums of Small, Medium and Large v3 Turbo were checked against the downloaded files (they match). Large v3 (1.1 GB) was not downloaded here; its checksum comes from the Hugging Face file listing.

## Notes in English

`cargo test -p meetesh-core --features llm --test notes_languages --release -- --nocapture --test-threads=1` with `MEETESH_TEST_ASSIST_MODEL` set to Gemma 4 E2B (Q4_K_M).

The same eight-line call (launch on Friday unless the Android test fails on Thursday; release notes by Thursday) written by hand in Hindi, Telugu, Chinese and French. For each: notes and title were 100% Latin letters, named Friday, Thursday and Monday, got the decision right, and the title was English ("Onboarding flow launch decision and plan", "Onboarding flow launch date decision", "Onboarding flow launch decision and timeline", "Welcome journey launch decision made"). About 35 s each on this CPU.

Not done: the same run without the English instruction (to show it is the instruction doing it), several runs per language, real transcripts with recognition errors, a longer meeting.

## Search

Hindi, Telugu and French words are found by the normal search. Chinese words were not (the index sees a whole sentence as one word); search now falls back to a plain "contains" search when the query has Chinese, Japanese or Korean characters (`db/search.rs`, tested on the sentences above).

## IndicConformer vs Whisper (Hindi, Telugu), 2026-12-21

Spike for Backlog B20. Public FLEURS test clips (read sentences, not conversation, not mixed language, not the maintainer's own recordings), reference text from FLEURS, word error rate (lower is better) after only trimming spaces (no punctuation or spelling normalisation, so absolute numbers are pessimistic).

| Engine (language set by hand) | Hindi WER | Telugu WER | Speed on this CPU (4 threads, int8) |
|---|---|---|---|
| AI4Bharat IndicConformer 600M, int8, 40 clips each | 14.6% (CER 6.1%) | 23.2% (CER 7.1%) | about 20 times faster than the audio |
| Whisper Large v3 Turbo, int8, first 12 clips each | 34.4% (CER 11.0%) | 73.7% (CER 37.3%) | about the audio's length (Hindi 1.2x, Telugu 0.6x) |
| Whisper Small, int8, first 12 clips each | 59.9% | 113.6% | Hindi 0.8x, Telugu 6x (loops) |

The Whisper rows use fewer clips (they are slow here), so treat them as a rough order of magnitude; the gap is large enough that it does not hang on those clips.

Model used: the community int8 repackaging `Gowtham-Docglasses-AI/indic-conformer-600m-sherpa-onnx-int8` (MIT, one 659 MB file per language plus a shared tokens file, run with sherpa-onnx). The official `ai4bharat/indic-conformer-600m-multilingual` is gated on Hugging Face (needs a login), so the app cannot download it anonymously.

Things seen: the model writes English words in the script of the chosen language (Hindi file: "नॉर्थ", Telugu file: "రిసార్ట్స్"); it needs the language chosen per recording (the language mask is part of the file), which fits "no per-segment detection". Not measured: conversation audio, Hindi-English or Telugu-English mixing, noise, speakers talking over each other, memory use inside the app.

### Through Meetesh's own Rust engine, and cut into pieces (2026-12-21)

The Rust engine (`asr/indic.rs`, own mel features, CTC decoding) gives the same text quality as sherpa-onnx: first 20 clips, Hindi 11.6% and Telugu 23.1% word errors, 0.05 times the audio's length on this CPU (4 threads).

Live captions cut the audio and transcribe each piece alone. A worst-case simulation (30 FLEURS clips per language, fixed cuts that ignore pauses, sherpa-onnx): whole clip Hindi 13.2% / Telugu 20.6%; 8 s pieces 16.0 / 24.0; 5 s 19.0 / 29.0; 3 s 24.0 / 34.0; 3 s cut at the quietest spot 21.5 / 36.0; 2 s 27.9 / 51.0. Meetesh cuts at pauses (minimum about a second of silence) rather than at fixed lengths, so real use should be closer to the whole-clip numbers, but this was not measured on conversation. Even 3 s pieces of Telugu are better than Whisper Large v3 Turbo on whole clips (74%).

## English translation by the notes model (2026-12-22)

`cargo run --release -p meetesh-core --features llm --example translate_check -- gemma-4-E2B-it-Q4_K_M.gguf`: ten hand-written lines (4 Hindi, 4 Telugu, 2 mixed with English words) through the same batching and numbered-reply code the app uses. All 10 got an answer, in about 3 seconds per line on this CPU (26.5 s for a batch of 8, 9.9 s for 2). Read by hand: Hindi and the two mixed lines were accurate and natural ("Okay so I will send the release notes by Thursday, then we can launch."); Telugu kept the meaning but was less fluent in places ("Priya, how much testing has come?", "If the Android test is correct on Thursday"). Not measured: a score against reference translations, longer or noisier real transcripts, other models (AI4Bharat IndicTrans2 would likely be better for Telugu but is a separate ~1B model), names that the speech engine misspelled.
