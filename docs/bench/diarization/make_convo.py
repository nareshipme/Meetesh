import subprocess, json, wave, sys, numpy as np
SR = 16000
VOICES = {  # name: espeak args
  "A": ["-v", "en-us+m1", "-p", "35", "-s", "160"],
  "B": ["-v", "en-gb+f3", "-p", "70", "-s", "170"],
  "C": ["-v", "en-us+m7", "-p", "20", "-s", "150"],
  "D": ["-v", "en-gb-x-rp+f1", "-p", "60", "-s", "165"],
}
LINES = [
 ("A","Good morning everyone. Let's start with the roadmap for next quarter."),
 ("B","Thanks. I think the first priority is the onboarding flow, because we keep losing people in the first week."),
 ("C","I agree, but we also need to talk about the pricing page. Support gets questions about it every single day."),
 ("A","Fair point. Can you put together the numbers by Thursday?"),
 ("C","Sure, I will pull the data from the dashboard and share a summary."),
 ("B","And I will draft the new onboarding screens so we can review them together next week."),
 ("D","Sorry I am late. What did I miss? Did we decide on the launch date?"),
 ("A","Not yet. We were just about to. Does the fifteenth of March work for everybody?"),
 ("D","That is tight for engineering, but I think we can make it if we cut the export feature."),
 ("B","I would rather cut the export feature than delay the launch."),
 ("C","Agreed. Let's write that down as a decision."),
 ("A","Great. Thank you all, talk next week."),
]
PIPER = {"A":"en_US-ryan-medium","B":"en_US-amy-medium","C":"en_GB-alan-medium","D":"en_US-lessac-medium"}
def tts(args, text, who=None):
    subprocess.run([sys.executable,"-m","piper","-m",PIPER[args],"-f","/tmp/_t.wav"], input=text.encode(), capture_output=True, check=True)
    out = subprocess.run(["ffmpeg","-v","error","-i","/tmp/_t.wav","-ar",str(SR),"-ac","1","-f","s16le","-"], capture_output=True, check=True).stdout
    return np.frombuffer(out, dtype=np.int16).astype(np.float32)/32768
def build(speakers, overlap_s=0.0, gap=(0.3,1.0), seed=1, noise=0.0):
    rng = np.random.default_rng(seed)
    lines = [l for l in LINES if l[0] in speakers]
    total = np.zeros(SR*400, dtype=np.float32); pos = int(0.5*SR); truth = []
    for who, text in lines:
        a = tts(who, text); a = a/ (np.abs(a).max()+1e-6) * 0.5
        # a second take of overlap: start a little before the previous turn ends
        start = max(0, pos - int(overlap_s*SR))
        total[start:start+len(a)] += a
        truth.append({"speaker": who, "start": start/SR, "end": (start+len(a))/SR})
        pos = start + len(a) + int(rng.uniform(*gap)*SR)
    total = total[:pos]
    if noise: total += rng.normal(0, noise, len(total)).astype(np.float32)
    return np.clip(total, -1, 1), truth
def save(name, audio, truth):
    with wave.open(name+".wav","wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(SR); w.writeframes((audio*32767).astype(np.int16).tobytes())
    json.dump(truth, open(name+".json","w"), indent=1)
    print(name, round(len(audio)/SR,1), "s", len(truth), "turns")
for name, spk, ov, noise in [("two", "AB", 0.0, 0.0), ("three", "ABC", 0.0, 0.0), ("four", "ABCD", 0.0, 0.0), ("three_overlap", "ABC", 0.8, 0.0), ("three_noisy", "ABC", 0.0, 0.01)]:
    a, t = build(spk, ov, noise=noise); save("n_"+name, a, t)
