# Launch checklist (visibility)

For the maintainer. Nothing here is done automatically, and nothing is posted anywhere by tooling. Do it when you are ready.

## Before telling anyone
- [ ] A release with working installers for every system, and the README download links pointing at it
- [ ] Verified by hand on a real Mac and a real Windows machine (`docs/VERIFICATION.md` has no big "not yet tried" in the main flow)
- [ ] Repository About text, website field and topics are set (privacy, local-first, meeting-notes, whisper, tauri, rust, ai-assistant, offline)
- [ ] A social preview image (Settings > General > Social preview): `docs/brand/logo.png` on a plain background, 1280x640
- [ ] `good first issue` and `help wanted` labels exist and match `docs/GOOD_FIRST_ISSUES.md`
- [ ] GitHub Discussions on (Q&A and ideas)
- [ ] Automatically delete head branches on merge (Settings > General)

## The story (what makes people care)
- Private and local: nothing leaves the computer; works offline; no account. Say it in the first sentence.
- It stays in the background and gives you a quiet hint during the call, not a bot in the meeting.
- It is honest: the README says what has and has not been tried. Keep that.

## Where to share (pick a few, do not spam)
- Show HN: title "Show HN: Meetesh, a local-first meeting assistant (no cloud)" with the GIF and a plain first comment about how it was built and what is rough
- r/selfhosted, r/LocalLLaMA (it runs Gemma and Whisper locally), r/rust (Tauri and a platform-neutral core)
- Product Hunt (needs a signed installer to look credible)
- A short write-up of the measurements (transcription bench, speakers, tracks): people trust numbers
- Lists: awesome-tauri, awesome-selfhosted (once it is a stable release)

## Keep it going
- Answer every issue within a couple of days, even with "not now"
- Tag small releases often; each with a changelog people can read
- Code signing (macOS notarisation, Windows signing) removes the biggest first-run hurdle
