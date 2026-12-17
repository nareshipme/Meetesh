"""Make the filler test clips with Kokoro (synthetic speech). Needs kokoro-onnx, soundfile and the Kokoro model files.

  python make_clips.py /path/to/kokoro-v1.0.onnx /path/to/voices-v1.0.bin /path/to/out_dir

Writes 16 kHz mono WAV files and `fillers.tsv` (file, how many fillers were put in, the script). The fillers are
written into the text ("um", "uh", "hmm"), so a clip says them out loud; clips with 0 are the control for invented ones.
"""
import sys, os
import numpy as np
import soundfile as sf
from kokoro_onnx import Kokoro

model, voices, out = sys.argv[1:4]
os.makedirs(out, exist_ok=True)
k = Kokoro(model, voices)

ROWS = [
    # (name, voice, fillers put in, text)
    ("f1", "af_bella", 3, "So, um, I think we should, uh, ship on Friday, and, um, tell the customers on Monday."),
    ("f2", "am_adam", 2, "The budget is, uh, forty thousand, and we need, hmm, one more engineer."),
    ("f3", "bf_emma", 4, "Well, um, the launch is, uh, tricky because, um, legal has not, uh, signed off."),
    ("f4", "am_michael", 1, "Let me check the numbers, um, before we decide anything about pricing."),
    ("c1", "af_bella", 0, "We should ship on Friday and tell the customers on Monday."),
    ("c2", "am_adam", 0, "The budget is forty thousand dollars and we need one more engineer."),
    ("c3", "bf_emma", 0, "The launch is tricky because legal has not signed off on the pricing page yet."),
    ("c4", "am_michael", 0, "Let me check the numbers before we decide anything about the pricing."),
]

def to16k(a, sr):
    if sr == 16000:
        return a.astype(np.float32)
    n = int(len(a) * 16000 / sr)
    return np.interp(np.linspace(0, len(a) - 1, n), np.arange(len(a)), a).astype(np.float32)

with open(os.path.join(out, "fillers.tsv"), "w") as f:
    for name, voice, n, text in ROWS:
        a, sr = k.create(text, voice=voice, speed=1.0, lang="en-us")
        sf.write(os.path.join(out, name + ".wav"), to16k(np.asarray(a), sr), 16000, subtype="PCM_16")
        f.write(f"{name}.wav\t{n}\t{text}\n")
        print(name, n, round(len(a) / sr, 1), "s")
