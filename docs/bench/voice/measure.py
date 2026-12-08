# Measures Chatterbox on CPU: load time, and for 3 short sentences the time to generate and the real-time factor.
# No reference voice of a real person is used: the built-in default voice only (this is a speed/quality spike, not cloning).
import time, resource, sys, json
import torch
t0 = time.time()
from chatterbox.tts import ChatterboxTTS
load_start = time.time()
model = ChatterboxTTS.from_pretrained(device="cpu")
load_s = time.time() - load_start
sentences = [
    "Last time Acme said their finance lead signs, and she is away until the twenty-first.",
    "Can we get the date confirmed in writing before we move on?",
    "I will send the revised pricing page copy to legal by Friday afternoon.",
]
rows = []
for i, text in enumerate(sentences):
    s = time.time()
    wav = model.generate(text)
    took = time.time() - s
    secs = wav.shape[-1] / model.sr
    rows.append({"chars": len(text), "gen_s": round(took, 2), "audio_s": round(secs, 2), "rtf": round(took / secs, 2)})
    print(i, rows[-1], flush=True)
peak_mb = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024
print(json.dumps({"torch": torch.__version__, "threads": torch.get_num_threads(), "load_s": round(load_s, 1), "peak_rss_mb": round(peak_mb), "runs": rows}))
