# Building and developing Meetesh

## Build from source

You need Rust, Node 20+, a C/C++ toolchain with `cmake` and clang (Whisper compiles from source on the first build), and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```bash
git clone https://github.com/nareshipme/Meetesh.git
cd Meetesh
npm install
npm run tauri dev
```

The first build takes several minutes: Whisper and llama.cpp compile from source, and dependencies are built optimized even in dev builds (so hashing a 3 GB model is fast). Then in the app:
1. Open **Settings** (the gear, or Ctrl/Cmd+,) and download the speech model (Whisper Base, about 148 MB, once). The optional live-assist model (Gemma 4 E2B) is 3.1 GB; a smaller, faster one (Gemma 3 1B, 0.8 GB) is also offered. Downloaded models load in the background at every start; the bar at the top shows progress.
2. Click **● New recording** (or press Ctrl/Cmd+N) and confirm the consent notice. Your OS may ask for microphone permission.
3. Talk. Live text appears as you speak. Click **Stop** when done.

See [TESTING.md](../TESTING.md) for a full manual test checklist.

## GPU acceleration

Only the live-assist model (llama.cpp) can use the GPU. Speech recognition runs on the CPU on every platform.

| Platform | How |
|---|---|
| macOS | Metal is compiled in automatically. If it fails on your Mac the app falls back to the CPU (see Troubleshooting). |
| Windows, Linux | **Opt-in** Vulkan (a normal build has no GPU support at all, and the sidebar then says "CPU (no GPU support in this build)") (works with NVIDIA, AMD and Intel GPUs). Install the Vulkan SDK first (Windows: LunarG SDK; Ubuntu: `sudo apt install libvulkan-dev glslc spirv-headers`), then run `npm run tauri:gpu` (the same as `npm run tauri dev -- --features vulkan`). |

**Windows Vulkan build.** It builds, but only with the Ninja generator. With the default Visual Studio generator, llama.cpp's shader generator fails (`CMake error : Not a file: ...cmake_install.cmake`, "cannot find the batch label specified - VCEnd"), on Visual Studio 2022 and 18 alike and with short paths, so this is not the path limit or the Visual Studio version. CI shows the following works on a clean machine: install the LunarG Vulkan SDK and Ninja, open an **x64 Native Tools Command Prompt for VS**, then

```bat
set CMAKE_GENERATOR=Ninja
npm run tauri:gpu
```

CI built it this way in about 8 minutes and a program linked against the Vulkan loader started (the runner has no GPU, so nothing was run on one). **Whether it uses your GPU and how fast is not yet verified**; the live-assist row should say "GPU", and please send the time a hint takes.

The Vulkan build has been verified to compile, load the model onto a Vulkan device and generate with it on Linux using a software Vulkan driver (so the speed on a real GPU is not yet measured). CUDA is not wired up yet.

## Model choices

Each job picks its own model in **Settings**. What we measured on a 4-core CPU with no GPU (Linux sandbox), so you can choose, and so you can compare with your own machine:

**Speech to text.** Mean word error rate over seven synthetic scenarios (clean, quiet, noisy, rushed, trailing off, hum, far microphone; machine-made speech, so absolute numbers are pessimistic and only the comparison matters). Lower is better; "live" is the path used while recording, "whole" is a pass over the finished recording.

| Model | Download | Live | Whole | Time for the bench |
|---|---|---|---|---|
| Whisper Tiny (English) | 78 MB | 23.0% | 21.2% | 175 s (includes a first compile) |
| Whisper Base (English), the default | 148 MB | 18.4% | 14.1% | 288 s |
| Whisper Base, 5-bit | 60 MB | 21.0% | 15.4% | 261 s (not offered: smaller but not faster) |
| Whisper Small (English, compact) | 190 MB | 15.4% | 10.4% | 854 s (measured while other work ran, so roughly 2.5 to 3 times Base) |
| Parakeet TDT 0.6B v3 (int8, 25 European languages) | 670 MB | 17.7% | 15.7% | 47 s |

Speed, measured separately with nothing else running (`report_speed` in the bench: 26 s of speech, one warm-up pass first): Parakeet **14 to 16 times faster than real time**, Whisper Tiny 7.2x, Whisper Base 3.5x, Whisper Small (compact) 0.9x, which is slower than real time on 4 cores, so while recording it could fall behind.

How to read the Parakeet row: its mean is pulled up by one scenario. On the six ordinary scenarios (clean, quiet, noisy, rushed, trailing off, hum) it made about 9% word errors live and 9% on the whole file, against 12 to 29% for Whisper Base; it also adds punctuation and capital letters itself. On the very faint, distant microphone scenario (speech at -48 dB, noise at -58 dB) it did clearly worse: 69% live and 58% whole, against 24% and 21% for Whisper Base. So Parakeet looks better for normal laptop microphones and worse for a very quiet or far-away one. This is machine-made speech and one 62-word script, so the differences are indicative only; confirming on real voices is on the checklist in [docs/VERIFICATION.md](VERIFICATION.md). It is not the default: Whisper Base stays the default until someone has tried both on real calls.

**Language models** (same scripted 11-line call and 176-line meeting for all):

| Model | Download | Memory | A hint | Notes, short call | Notes, 26 min | Title |
|---|---|---|---|---|---|---|
| Gemma 3 1B | 0.8 GB | 0.9 GB | 4.1 to 4.6 s | 19 s | 145 s | 3.5 s |
| Gemma 4 E2B, the default | 3.1 GB | about 4 GB | about 6 s | 29 s | 222 s | 6.4 s |
| Gemma 3 4B | 2.5 GB | 3.9 GB | 12.7 to 13.1 s | 46 s | 354 s | 9.7 s |

**Tiny models for hints** (all under 1 GB; five scripted meeting moments, same prompt, one run each at the hint temperature, 4-core CPU, nothing else running; `hint_models` in the tests):

| Model | File | Memory | Hint (mean) | Follows the format | What it did |
|---|---|---|---|---|---|
| Gemma 3 270M | 253 MB | 0.3 GB | 0.5 s | 5/5 | **Returned nothing at all** for every case (not investigated: it may be our prompt handling or the model; not offered) |
| SmolLM2 360M | 386 MB | 0.4 GB | 3.0 s | 2/5 | Chatty: three sentences, quoted timestamps, invented a reply to the speaker; not offered |
| Qwen3 0.6B | 397 MB | 0.6 GB | 1.9 s | 5/5 | Answered "NO_HINT" or "What should I say next?" almost every time; useless as set up; not offered |
| **Qwen2.5 0.5B** | 491 MB | 0.5 GB | 2.6 s | 5/5 | Short "You should ask: ..." hints, mostly about the right thing (budget review, the support tier), one off the point, and it did not stay quiet during small talk. **Offered as "tiny"** |
| Llama 3.2 1B | 808 MB | 1.2 GB | 4.2 s | 5/5 | Formulaic "You could ask: ..." and not better than Gemma 3 1B, with more memory; not offered |
| Gemma 3 1B (comparison) | 806 MB | 0.8 GB | 4.0 s | 5/5 | The tersest and most to the point; stays the recommended small model |

So nothing beat Gemma 3 1B on the hint text; Qwen2.5 0.5B is the one trade worth offering (about a third faster and 40% smaller, for plainer hints). Honest limits: five invented moments, one run each, a keyword check that is only a rough guide, and I read the hints myself. Qwen3 may do better with its thinking mode handled differently, and Gemma 3 270M may be fixable; neither was tried further.

What the notes looked like: Gemma 4 E2B was faithful to the script; Gemma 3 1B was faster but repeated bullets and put action items under decisions; Gemma 3 4B was well structured but not clearly better than E2B on this script, and slower, so it is offered as an alternative, not as an upgrade. These are single scripted dialogues, not real meetings: treat the quality notes as a first impression. A GPU changes all the speeds.

### Building a binary to give to other people

By default whisper.cpp is compiled for the CPU of the machine that builds it (`-march=native`), which is fastest for you but crashes with "illegal instruction" on an older CPU. For anything you distribute, build with `GGML_NATIVE=OFF` (CI does, after a real SIGILL on a CI runner whose cached build came from a different CPU model). llama.cpp already avoids native code unless you set `RUSTFLAGS=-C target-cpu=native`.

## How it works

```
mic (cpal) ─> resample to 16 kHz mono ─┬─> segmented WAV on disk   (crash-safe)
                                       ├─> level meter
                                       └─> VAD chunker ─> bounded queue ─> Whisper worker ─> transcript (SQLite) ─> UI

system audio (WASAPI loopback / Core Audio tap / ScreenCaptureKit) ─> same pipeline, own folder (recordings/<id>/system) and own
                                       VAD chunker, tagged "Others"; padded with silence so both tracks share one clock
```

- The audio callback never blocks. Slow transcription drops live chunks (counted) instead of slowing capture, and a full pass over the saved audio fills any gaps after you stop.
- Everything that does not depend on the operating system lives in a platform-neutral Rust crate, so other front ends (and later a mobile app) can reuse it.

```
crates/meetesh-core/   platform-neutral core: storage, audio pipeline, ASR, model manager (no desktop-only deps)
src-tauri/             desktop shell: microphone and system-audio capture (capture.rs, system_audio/) and thin Tauri commands over the core (commands/, state, live, events)
src/                   React + TypeScript UI: components/, hooks/, lib/ (all backend calls go through src/api.ts)
prototype-web/         the original Python/browser prototype, kept for reference
```

Meeting notes use the same on-device model: `crates/meetesh-core/src/assist/summary.rs` (prompts, parsing and the step-by-step plan for long meetings) is pure and tested with a scripted fake model; `src-tauri/src/commands/summary.rs` runs it in the background.

Models are described in [`crates/meetesh-core/manifest.json`](../crates/meetesh-core/manifest.json): id, URL, SHA-256, size, license and per-device defaults.

## Development

```bash
cargo test --workspace      # unit and end-to-end tests, no hardware or models needed
npm test                    # interface logic (src/**/*.test.ts), Node's own test runner
```

Tests that run a real speech model are opt-in:

```bash
MEETESH_TEST_MODEL=/path/to/ggml-tiny.en.bin \
  cargo test -p meetesh-core --features whisper --test whisper_fixture --test whisper_live -- --nocapture
```

```bash
npm run tauri build         # installers for the OS you build on
```

### Transcription quality bench

Changes to voice detection, chunking or volume handling must be measured, not guessed. `tests/asr_quality.rs` plays known sentences (synthetic speech, see `tests/fixtures/speech/README.md`) through the pipeline in different conditions (clean, quiet, noisy, no pauses, trailing off, hum, faint far-away microphone) and reports the word error rate and how many words went missing, for the live path and for the whole recording:

```bash
MEETESH_TEST_MODEL=/path/to/ggml-base.en.bin \
  cargo test -p meetesh-core --features whisper --test asr_quality -- --nocapture
# one change at a time (old behaviour, each feature alone, everything):
MEETESH_ABLATION=1 MEETESH_TEST_MODEL=... cargo test -p meetesh-core --features whisper --test asr_quality ablation -- --nocapture
```

For Parakeet the same bench runs against a folder with `encoder-model.int8.onnx`, `decoder_joint-model.int8.onnx` and `vocab.txt` (the app downloads these for you into `models/parakeet-tdt-0.6b-v3-int8/`):

```bash
MEETESH_TEST_PARAKEET=/path/to/folder cargo test --release -p meetesh-core --features parakeet --test asr_quality -- --nocapture
MEETESH_TEST_PARAKEET=/path/to/folder cargo test --release -p meetesh-core --features parakeet --test parakeet_real -- --nocapture
```

The Parakeet engine is a default feature of the app (`parakeet`): the build downloads a prebuilt ONNX Runtime from the `ort` project's CDN and links it in, so nothing extra has to be installed or shipped. **Intel Macs are the exception**: ONNX Runtime ships no prebuilt library for them, so there the Parakeet engine is simply left out of the build (the model is not offered; Whisper works as everywhere). On a machine that cannot download it (offline, or a locked-down network), use `--features parakeet-dynamic` instead and point `ORT_DYLIB_PATH` at an ONNX Runtime library (for example the one inside the `onnxruntime` Python wheel); **Linux needs a recent system for the default build:** the prebuilt ONNX Runtime was compiled against glibc 2.38 and a newer libstdc++, so linking it fails on Ubuntu 22.04 (CI hit exactly this and now builds on Ubuntu 24.04). On an older distribution build with `--no-default-features` (no Parakeet) or `parakeet-dynamic` with an ONNX Runtime library of your own. `cargo build -p meetesh --no-default-features` builds the app without Parakeet, and the model is then simply not offered.

The speech is synthetic, so it checks the audio handling and says nothing about Whisper's accuracy on real voices. Numbers vary by a few words between runs of different settings, so compare more than one model before trusting a small difference.

### Hints versus live transcription

`tests/hint_vs_live.rs` plays speech through live transcription in real time while hints are generated back to back, and reports how late each transcript segment arrives (no hints, hints that ignore transcription, hints that yield). It needs both models:

```bash
MEETESH_TEST_MODEL=/path/to/ggml-base.en.bin MEETESH_TEST_ASSIST_MODEL=/path/to/gemma-4-E2B-it-Q4_K_M.gguf \
  cargo test -p meetesh-core --features "whisper llm" --test hint_vs_live -- --nocapture
```

## Test build of the newest main (Apple silicon), every morning

The Release workflow also runs every night (23:00 UTC) and builds the Apple silicon installer from the newest `main`. Open the newest run of **Actions > Release**, scroll to **Artifacts** and download `installers-macos-cross`. It is not code-signed, so macOS asks you to confirm on first open (see docs/INSTALL.md). Nothing is released or published by that run. To build another branch by hand: Actions > Release > Run workflow, pick the branch, platforms `macos-cross`.
