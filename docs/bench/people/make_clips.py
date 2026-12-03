"""Make test clips for the voice-fingerprint bench: several voices (Piper neural text-to-speech) each reading
different sentences, as 16 kHz mono WAVs named <voice>_<n>.wav.

  python make_clips.py <piper voices dir> <out dir>

The voices dir holds the <name>.onnx and <name>.onnx.json files (https://huggingface.co/rhasspy/piper-voices).
Text-to-speech voices are cleaner and more distinct than people in a room: the numbers it gives are a best case.
"""
import subprocess, sys, wave, os, concurrent.futures as cf
import numpy as np

SENTENCES = [
    "Good morning everyone, let's start with the plan for the next quarter and who owns what.",
    "I think the first priority is the onboarding flow, because we keep losing people during their first week.",
    "The pricing page needs work too, since support gets questions about it every single day.",
    "Can you pull the numbers from the dashboard and share a short summary by Thursday afternoon?",
    "That is tight for engineering, but we can make the date if we cut the export feature from this release.",
    "I would rather remove a feature than delay the launch, so let's write that down as a decision.",
    "Before we finish, does anyone have a concern about the schedule or about the budget we agreed on?",
    "Thank you all for your time today, I will send the notes and the action items later this evening.",
]
VOICES = ["en_US-ryan-medium", "en_US-amy-medium", "en_GB-alan-medium", "en_US-lessac-medium", "en_US-joe-medium",
          "en_US-hfc_female-medium", "en_US-hfc_male-medium", "en_GB-jenny_dioco-medium",
          "en_GB-northern_english_male-medium", "en_US-kristin-medium"]

def render(job):
    voices_dir, out_dir, voice, n, text = job
    tmp = os.path.join(out_dir, f".{voice}_{n}.wav")
    subprocess.run([sys.executable, "-m", "piper", "-m", os.path.join(voices_dir, voice + ".onnx"), "-f", tmp], input=text.encode(), capture_output=True, check=True)
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", tmp, "-ar", "16000", "-ac", "1", "-f", "s16le", "-"], capture_output=True, check=True).stdout
    os.remove(tmp)
    name = voice.split("-")[1] if voice.count("-") == 2 else voice.split("-", 1)[1].rsplit("-", 1)[0]
    with wave.open(os.path.join(out_dir, f"{name}_{n}.wav"), "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000); w.writeframes(raw)
    return name, n, len(raw) / 2 / 16000

if __name__ == "__main__":
    voices_dir, out_dir = sys.argv[1], sys.argv[2]
    os.makedirs(out_dir, exist_ok=True)
    jobs = [(voices_dir, out_dir, v, n, t) for v in VOICES for n, t in enumerate(SENTENCES)]
    with cf.ThreadPoolExecutor(4) as ex:
        total = sum(secs for _, _, secs in ex.map(render, jobs))
    print(f"{len(jobs)} clips, {total:.0f} s of speech in {out_dir}")
