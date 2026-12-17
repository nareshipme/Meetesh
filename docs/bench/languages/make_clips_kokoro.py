import soundfile as sf, numpy as np
from kokoro_onnx import Kokoro
k = Kokoro("kokoro-v1.0.onnx", "voices-v1.0.bin")
print(sorted(k.get_voices())[:80])
rows = [
 ("hi", "hf_alpha", "hi", "कल की बैठक में हमने बजट पर चर्चा की। प्रिया शुक्रवार तक रिपोर्ट भेजेगी।"),
 ("zh", "zf_xiaobei", "cmn", "昨天的会议上我们讨论了预算。小王星期五之前会发送报告。"),
 ("fr", "ff_siwis", "fr-fr", "Dans la réunion d'hier, nous avons discuté du budget. Priya enverra le rapport avant vendredi."),
]
for code, voice, lang, text in rows:
    try:
        a, sr = k.create(text, voice=voice, speed=1.0, lang=lang)
        sf.write(f"{code}.raw.wav", a, sr)
        print(code, "ok", len(a)/sr)
    except Exception as e:
        print(code, "FAILED", e)
