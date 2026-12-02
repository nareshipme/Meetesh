# Changelog

All notable changes to Meetesh. Dates are when a version was released. What has been tried by hand on real
machines, as opposed to tested by machine, is in [docs/VERIFICATION.md](docs/VERIFICATION.md).

## 0.1.1 (2026-12-02)

[Download](https://github.com/nareshipme/Meetesh/releases/tag/v0.1.1)

- The README explains how to open the unsigned macOS app without administrator rights.
- Models can be downloaded when Hugging Face is blocked: a different download address, a proxy, the system's certificates, a connection test with plain-language reasons, and downloading the files by hand with a checksum check.

## 0.1.0 (2026-12-02, first release)

[Download](https://github.com/nareshipme/Meetesh/releases/tag/v0.1.0)

- Record a meeting with live transcription and a full pass afterwards; crash-safe audio.
- Your microphone and the other participants (what the computer plays) as two tracks, You and Others, on Windows and macOS.
- Speech models: Whisper Tiny, Base and Small, and NVIDIA Parakeet (European languages), chosen per job.
- Live hints from an on-device language model, by request or by themselves, remembering earlier meetings; a live list of what is being discussed.
- Meeting notes and titles written in the background; optionally by an online model (OpenRouter, Sarvam, any OpenAI-compatible address) with your own key, kept in the system keychain.
- Search across meetings, Markdown export, readable default titles.
- Settings: Features (a switch per feature), Permissions (what each needs, required or optional), Models, About.
- A first-run setup card; app icon and logo.
- Installers for macOS (Apple silicon and Intel), Windows and Linux. The Parakeet speech engine is left out on Intel Macs (no ONNX Runtime library exists for them). **Not code-signed**: see the README for the one-time steps.
