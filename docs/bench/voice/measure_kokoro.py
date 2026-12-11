# Measures Kokoro-82M (ONNX, CPU) the same way measure.py measures Chatterbox: load time, and for 3 short sentences the
# time to generate and the real-time factor. Default voice only. Usage: python measure_kokoro.py MODEL.onnx VOICES.bin
import resource, sys, time

import numpy as np
from kokoro_onnx import Kokoro

model_path, voices_path = sys.argv[1], sys.argv[2]
t = time.time()
k = Kokoro(model_path, voices_path)
load_s = time.time() - t
sentences = [
    "Last time Acme said their finance lead signs, and she is away until the twenty-first.",
    "Can we get the date confirmed in writing before we move on?",
    "I will send the revised pricing page copy to legal by Friday afternoon.",
]
rows = []
for i, text in enumerate(sentences + sentences):  # the second pass shows warmed-up speed
    t = time.time()
    audio, sr = k.create(text, voice="af_heart", speed=1.0, lang="en-us")
    took = time.time() - t
    secs = len(audio) / sr
    rows.append((i, len(text), round(took, 2), round(secs, 2), round(took / secs, 3)))
    if i < 3:
        import soundfile as sf
        sf.write(f"out_{i}.wav", audio, sr)
print(f"load {load_s:.1f} s, peak memory {resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1e6:.2f} GB")
for r in rows:
    print("sentence %d: %d chars, generated in %.2f s, audio %.2f s, real-time factor %.3f" % r)
