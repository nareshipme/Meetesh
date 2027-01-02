# Troubleshooting

## Models will not download

Models come from huggingface.co. If your network blocks it (a company or school network, some countries) or inspects encrypted traffic, a download fails with a plain explanation (for example "Could not find huggingface.co" or "the security certificate was refused"). Open **Settings > Models > Cannot download models?**:

1. **Download from somewhere else:** pick another download address (a community mirror, your company's own, or one on this computer) and/or a proxy, press **Test** to see whether it works and why not, then **Save**. Every file is checked against a fixed checksum, so any address is safe: a wrong or tampered file is rejected.
2. **Download the files yourself:** each model lists its files with the exact name to give them, a link to copy, the size and the checksum. Download them on a network that allows it (or another computer), put them in the models folder (**Open the models folder** shows and opens it), then press **Check my files** for that model.

Meetesh trusts the operating system's own certificates, so a company certificate installed in macOS or Windows is accepted. Online meeting notes, if you use them, need their own provider's address to be reachable.

## Troubleshooting

**The live-assist row says "CPU" or "CPU (GPU failed)", or a hint failed with "llama decode failed".** The GPU could not run the model (seen with Metal on macOS). Meetesh falls back to the CPU automatically, and llama.cpp's own error message is written to the log file, so nothing is lost. To find out which GPU setting works on your machine, run the probe. It tries the known workarounds, each in a fresh process, and prints which one works and the real error from the ones that fail:

```bash
cargo run -p meetesh-core --example gpu_probe --features metal      # macOS
cargo run -p meetesh-core --example gpu_probe --features vulkan     # Windows / Linux (needs the Vulkan SDK)
```
It looks for the model in the app's models folder; or pass the path as the last argument. Paste the whole output into [#3](https://github.com/nareshipme/Meetesh/issues/3), together with your Mac model, chip, macOS version and memory.

Other switches: `MEETESH_GPU=off` forces the CPU, and `MEETESH_LLAMA_LOGS=1` also writes llama.cpp's routine messages to the log (very chatty).

**Where is the log file?** In the app's log folder, usually `~/Library/Logs/app.meetesh.desktop/` on macOS, `%LOCALAPPDATA%\app.meetesh.desktop\logs` on Windows and `~/.local/share/app.meetesh.desktop/logs` on Linux. The sidebar shows the exact folder when the GPU failed. Logs never contain transcript or audio content.

**A model download is stuck or failed.** Use Pause, Resume, Retry or Discard in the model panel. A paused or failed download keeps what it already has, so Resume continues from there.

**A model fails to load ("Could not load").** Press Retry in the model panel. If it keeps failing, there may not be enough free memory (the assist model needs about 4 GB).

**"Meetesh cannot start": your meetings were last opened by a newer version.** You went back to an older version of Meetesh, and it does not know how the newer one stores meetings. Nothing was changed or deleted. Install the newer version again and your meetings are there.

**"Something went wrong inside Meetesh."** One job (a transcription, a hint, notes, an import) hit a bug and stopped; your meetings and the rest of the app are fine. Try it again. If it comes back, please report it with the log line that starts with "internal error": it names the place in the code and contains no meeting text.

**"The sound of this recording is not being saved."** The disk is full, or the recordings folder went away (an external or network drive). Free some space or connect it again and leave the recording running: Meetesh tries again every five seconds and says when it works. The sound in between is lost and is silent in the recording. The live transcript lines from that time are not lost as long as you keep Meetesh open.

**Where is my data?** The database, recordings and models live in the app data folder (see [TESTING.md](../TESTING.md)). Deleting a meeting deletes its audio.
