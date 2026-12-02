# Changelog

All notable changes to Meetesh. Dates are when a version was released. What has been tried by hand on real
machines, as opposed to tested by machine, is in [docs/VERIFICATION.md](docs/VERIFICATION.md).

## Unreleased

- Speaker labels: when the speaker model is not downloaded, the transcript now says that different people are not told apart and why, with a link to Settings (it used to skip this silently, and the default audio rule then deleted the recording, so that meeting could never be labelled).
- macOS: the installed app now carries the microphone entitlement. Without it the system refuses the microphone before showing any prompt, so Meetesh never appeared under System Settings > Privacy & Security > Microphone and always showed as blocked (the app run from source was unaffected).
- A microphone that a profile on the computer restricts (a work or school Mac) is now shown as **Restricted by a profile**, with who to ask, instead of "Blocked" with a dead-end settings link.
- Meetesh no longer starts recording (or listening) into a blocked or restricted microphone, which only ever captured silence; it says why instead.
- Audio is never deleted when nothing was transcribed from it (a blocked microphone, a failed model): it stays so it can be transcribed again.
- Speakers can be named per meeting: click "Speaker 2" in the transcript and type "Priya". The name is used for that meeting only.
- Speaker labels: after a meeting is transcribed, the transcript says Speaker 1, Speaker 2 instead of Others (optional 384 MB download; not on Intel Macs). It runs on this device before the audio is deleted, and the notes, copied text and Markdown export carry the names.

## 0.1.1 (2026-12-02)

[Download](https://github.com/nareshipme/Meetesh/releases/tag/v0.1.1)

- Meetesh can listen for meetings by itself instead of you pressing Record each time (off until you turn it on, with a confirmation): it starts when people start talking, includes the seconds before, stops after five quiet minutes, and throws away "meetings" with almost no speech. Pause, resume and turn off from the bar at the top. Windows and macOS.
- Audio is not kept by default: it is deleted once the transcript is ready (Settings > Audio: or keep it 7 days, 30 days or for good). Meetings recorded before the update keep their audio.
- Settings > Features and Settings > Permissions list the new listening switch.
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
