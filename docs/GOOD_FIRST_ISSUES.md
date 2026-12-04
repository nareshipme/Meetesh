# Good first issues

Small, self-contained pieces that need no deep knowledge of the whole app. Each says where to start. Open an issue
(or comment on one) before a large change so we do not both do the same work. The label `good first issue` on GitHub is
kept in step with this list.

| Idea | Where to start | What "done" looks like |
|---|---|---|
| A dark-mode check of every screen | `src/styles.css`, run `npm run dev` and open `?mock` | Screenshots of each screen in dark mode in the pull request, contrast problems fixed |
| Keyboard shortcuts list in About | `src/components/AboutPanel.tsx` | The shortcuts that exist (new recording, search, settings, hint) are listed |
| More meeting-title cases in tests | `crates/meetesh-core/src/db.rs` (`human_title`) | Tests for months, 12 am/pm and a different year |
| Translate the first-run screen | `src/components/SetupCard.tsx` | Text moved to one place, one extra language as a proof |
| A bigger tray icon set for Linux | `src-tauri/src/tray.rs`, `src-tauri/icons` | Looks right on GNOME and KDE (screenshots) |
| Add a speech model to the manifest | `crates/meetesh-core/src/models` (manifest) and `docs/DEVELOPING.md` "Model choices" | The model downloads, verifies its checksum and transcribes the bench clip |
| Fix a typo or unclear sentence | Any `.md` file | Smaller and clearer |

Bigger, discussed first: Qwen3-ASR as a speech engine, redaction before online notes, tracks of work (see `docs/bench/tracks`).
