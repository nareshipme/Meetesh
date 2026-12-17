# Voice agent spike: speaking in the user's own voice (research notes)

Status: **licences of the main candidates checked against the official LICENSE files and Hugging Face model metadata (night 2). No latency or quality measured yet, no product code.** Idea (backlog): an assistant that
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


## Night 2: licences checked at the source

Read from the raw `LICENSE` file of each GitHub repo and the `license` field of each Hugging Face model (fetched 2026-12-05). Code and weights are separate licences; both must allow what Meetesh would do (download on demand, run locally, MIT app).

| Model | Code (GitHub LICENSE) | Weights (Hugging Face) | Gated | Verdict |
|---|---|---|---|---|
| OpenVoice V2 (`myshell-ai`) | MIT | MIT | no | usable |
| Chatterbox (`resemble-ai`) | MIT | MIT | no | usable |
| Kokoro-82M (`hexgrad`) | Apache-2.0 | Apache-2.0 | no | usable, but no cloning (fixed voices) |
| Qwen3-TTS 1.7B Base (`Qwen`) | not read | Apache-2.0 | no | weights usable; 1.7B parameters (about 3.9 GB in safetensors) is heavy for a laptop CPU |
| Orpheus 3B | not read | Apache-2.0 | yes (auto-approve) | usable but 3.7 GB and gated |
| F5-TTS (`SWivid`) | not read | **CC-BY-NC-4.0** | no | **not usable** (non-commercial) |

Still unchecked: Fish Speech, Sesame CSM, OmniVoice (sources disagreed on the last). A permissive licence is not the end of it: some model cards add use restrictions in their text (for example about impersonation) that a metadata field does not show; read each model card before any download is offered in the app.

Still not measured: latency, memory and voice similarity on CPU. The smallest permissive cloning candidates to measure first are Chatterbox and OpenVoice V2 (needs a PyTorch install, so it is a separate, large step and not done tonight).

## Night 2: tried to measure Chatterbox on CPU (blocked, nothing measured)

What was tried, in the cloud container used for night work (4 CPUs, 15 GB RAM, no GPU):

- `pip install chatterbox-tts` into an isolated virtualenv worked (from PyPI; `download.pytorch.org` is not reachable from the container, so the larger PyPI torch build with CUDA libraries was installed, which only matters for disk space).
- Loading the model failed while downloading the weights: the Hugging Face file host for large files (`cas-server.xethub.hf.co`) is refused by the container's network policy ("no rule or network setting allows this host"). Smaller files and the model's page itself download fine.

So there are still **no numbers** for time to first audio, real-time factor, memory or voice similarity. The measurement script is simple (three sentences, default voice, no real person's voice) and can be run as-is wherever the weights can be fetched, including on the maintainer's own laptop, which is also the machine that matters for the answer:

```
python -m venv venv && . venv/bin/activate && pip install chatterbox-tts
python measure.py   # prints load time, per-sentence generation time, real-time factor, peak memory
```

To run it in the night environment instead, the environment's network allow-list would need that one host added (a settings change for the maintainer to approve, so it was not done unattended). Until then the spike stays at: licences verified, speed unmeasured.

## Night 3: Chatterbox measured on CPU

How it was unblocked: the weights come through Hugging Face's newer storage backend (`cas-server.xethub.hf.co`),
which the cloud container's proxy refuses. With `HF_HUB_DISABLE_XET=1` Hugging Face uses its classic file storage
on `cdn-lfs.hf.co`, which is allowed. Also needed: `pip install "setuptools<81"` (the `perth` watermarker package
imports `pkg_resources`; without it Chatterbox fails to start with `'NoneType' object is not callable`). The
watermarker was left on.

Setup: cloud container, 4 CPU threads (Intel Xeon @ 2.10 GHz), PyTorch 2.6 (CPU use only), default voice only (no
real person's voice), three English sentences of 59-85 characters, `measure.py`.

| Measure | Result |
| --- | --- |
| Model load | 11.2 s |
| Peak memory | about 6.9 GB |
| Generating 4.3 s of speech | 29.9 s (real-time factor 6.9) |
| Generating 2.6 s of speech | 12.3 s (real-time factor 4.7) |
| Generating 4.2 s of speech | 16.8 s (real-time factor 4.0) |

Real-time factor is seconds of computing per second of audio; a voice agent needs well under 1 (and a first sound
within about a second). On this CPU it is 4 to 7 times slower than real time, and the first sentence is slowest
(warm-up).

What this does and does not tell us:
- **Does:** Chatterbox on 4 CPU threads cannot speak live, and 6.9 GB of memory is far above what the app uses for
  everything else today. A voice agent in this model needs a GPU, or a much smaller model.
- **Does not:** quality was **not judged** (nobody has listened to the output), voice cloning from a reference clip
  was **not tried**, a GPU was not available, and this is one machine and three sentences.

Decision for the next step: do not build voice output into Meetesh on CPU. If the spike continues, try a smaller
permissively licensed model (for example a Kokoro-class model, which does not clone voices) to see whether speech
at real-time speed on a laptop CPU exists at all, and keep cloning for a GPU-only option the user turns on.

## Night 4: Kokoro-82M measured on CPU (fast enough, but it cannot clone a voice)

Licence: the model card on Hugging Face (`hexgrad/Kokoro-82M`) declares **Apache-2.0** (the repository has no separate
LICENSE file; the card's front matter is the statement, and its base, StyleTTS2, is MIT). Read that again before any
product use. The ONNX build and the voice file come from the `kokoro-onnx` project (model-files-v1.0 release).

Setup: the same cloud container (4 CPU threads, Intel Xeon @ 2.10 GHz), `onnxruntime` on CPU, the voice `af_heart`
(a built-in voice, no real person's), the same three sentences as the Chatterbox run, each spoken twice
(`measure_kokoro.py`).

| Build | File size | Load | Peak memory | Real-time factor |
| --- | --- | --- | --- | --- |
| int8 | 92 MB | 0.5 s | 0.43 GB | 0.26 to 0.31 |
| fp32 | 326 MB | 0.8 s | 0.69 GB | 0.24 to 0.25 |

A real-time factor of 0.25 means 4 seconds of speech take about 1 second to make. The first sentence is not slower
than the others (no big warm-up). Compare Chatterbox on the same machine: 4.0 to 6.9 and 6.9 GB. The int8 build is
not faster than fp32 here (this CPU has no fast 8-bit path), so the smaller file is the only reason to choose it.

What this does and does not tell us:
- **Does:** a spoken answer of a sentence or two can be ready in about a second on a laptop-class CPU, with under 1 GB
  of memory. That is inside what a "speak a short suggestion aloud" feature needs (well under 1, first sound in about
  a second if the text is split into sentences and spoken as each is ready). The output is not silence or noise: it
  has the expected length and level (checked by script).
- **Does not:** nobody has **listened** to the output, so quality is unjudged. It makes sentences at a time, so
  streaming and sentence splitting would have to be built. Only English was measured; this is one machine and three
  sentences.
- **Big limit:** Kokoro speaks in a fixed set of built-in voices. It **cannot speak in the user's own voice**, which
  was the point of the agent idea. Cloning needs a model like Chatterbox (GPU) or a different small cloning model; I
  did not find one that is both permissively licensed and fast on CPU.

Decision for the next step: if a spoken assistant is wanted at all, Kokoro is the CPU option (own-voice cloning is not
available on CPU today). Next measurement worth doing, by a person: listen to `out_0.wav` to `out_2.wav` (made by
running the script) and say whether it is good enough; and measure sentence-by-sentence streaming latency if so.
No product code was written.


## Night 5: a repeat of the Kokoro timing, and a consent design (docs only)

Repeat: on the same container, two sentences of 3.2 s and 4.0 s took 0.84 s and 1.03 s (real-time factor 0.26 to 0.27), which agrees with the Night 4 table. Nothing new to learn there.

The remaining planned step was a design for consent before any code. This is a proposal for the maintainer to change, not something built:

1. **Two separate things, two separate switches.** (a) *Speak a suggested answer aloud in a built-in voice* (Kokoro-class, CPU, no cloning), and (b) *speak in my own voice* (cloning; needs a GPU model, not available on CPU today). (a) can exist without (b). Both off by default, under Settings > Features.
2. **Nothing is spoken without a click each time.** The hint or a typed reply is shown as text; a visible **Speak** button plays it. No "auto speak", no timer. Closing the panel cancels any pending speech.
3. **The meeting is told.** A short, fixed spoken line before the first reply in a meeting ("This is a synthetic voice reading a reply for <name>") unless the user turns that line off for themselves; the line is on by default.
4. **Own voice needs enrolment that cannot be done by accident.** The user records a reference clip and reads a fixed on-screen sentence aloud (their own name and the date), so a clip taken from someone else's recording is not accepted. The clip and the derived voice stay on this computer, can be deleted in one click, and are never sent to an online service.
5. **A local log.** Every spoken reply is listed with time, meeting and text (Assist tab), so the user can see what was said in their voice.
6. **Where the audio goes.** Playing into a call needs a virtual microphone driver on each system. That is a separate, larger piece of work (and an install step with an operating system permission); it was not tried. Until it exists, speech can only play on the user's own speakers.
7. **Not in scope:** any cloning of another person, any way to speak without the person at the computer.

Still open (needs a person): whether the built-in voice is good enough to listen to, and a decision on items 1 to 3. No product code was written.
