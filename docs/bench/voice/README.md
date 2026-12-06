# Voice agent spike: speaking in the user's own voice (research notes)

Status: **night 1, licences only. No latency or quality measured yet, no product code.** Idea (backlog): an assistant that
can answer in the main user's own voice, only after clear consent from that user, and only on an explicit "speak" approval
each time. Consent and misuse are the hard part; the model is the easy part.

## Licences (from one web search of secondary sources; the official LICENSE file of each repo must be read before any use)

| Model | Licence, as reported | Commercial use | Notes |
|---|---|---|---|
| OpenVoice V2 | MIT | yes | Zero-shot cloning; changes the tone colour of a base voice; multilingual |
| Chatterbox | MIT | yes | Zero-shot cloning, English first |
| Kokoro | Apache-2.0 | yes | Small and fast, but a fixed set of voices (no cloning) |
| Orpheus 3B | Apache-2.0 | yes | Streaming, zero-shot cloning; 3B parameters, heavy for a laptop CPU |
| Sesame CSM-1B | Apache-2.0 (one source) | yes | English only; 1B |
| Qwen3-TTS (Base) | not verified | ? | Reported to clone from about 3 seconds of audio |
| F5-TTS | code MIT, **weights CC-BY-NC** | **no** | Non-commercial weights |
| XTTS-v2 | Coqui CPML | **no** | Company closed, so no way to buy a licence |
| Fish Speech | research licence / limited commercial | unclear | Read the exact repo licence |
| OmniVoice | sources disagree (Apache-2.0 vs CC-BY-NC) | unresolved | Do not use until settled |

Meetesh is MIT and would download models on demand, so a non-commercial weight licence is a blocker for shipping the
download, even if the app itself is free.

## Next nights
1. Read the real LICENSE files of OpenVoice V2, Chatterbox and Qwen3-TTS (network permitting) and fix this table.
2. Pick one permissive model and measure on CPU: time to first audio, real-time factor, memory, and similarity to a reference voice.
3. Only if that is workable: a design for consent (voice enrolment with an on-screen statement read aloud, a visible
   "speaking as you" indicator, per-utterance approval, a local log) before any code.
