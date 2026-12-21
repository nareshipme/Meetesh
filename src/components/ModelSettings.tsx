import { useEffect, useState } from "react";
import { api, ModelInfo, ModelSlot } from "../api";
import { languageLabel, SPEECH_LANGUAGES } from "../lib/speechLanguages";
import type { ModelsState } from "../hooks/useModels";
import ModelRow from "./ModelRow";

const size = (b: number) => (b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : `${Math.round(b / 1e6)} MB`);

interface SlotInfo {
  slot: ModelSlot;
  title: string;
  help: string;
}

const SLOTS: SlotInfo[] = [
  { slot: "asr", title: "Speech to text", help: "Turns audio into the transcript. Bigger is more accurate and slower." },
  { slot: "assist", title: "Hints", help: "Writes live hints. Smaller is faster; faster matters most here." },
  { slot: "summary", title: "Meeting notes and titles", help: "Runs in the background after a meeting, so a slower, better model is fine." },
];

const label = (m: ModelInfo) => `${m.name} · ${size(m.size_bytes)}${m.installed ? " · installed" : ""}`;

/** Which language speech is expected in, for the multilingual models; what the other kinds do instead. */
function SpeechLanguage({ speech }: { speech: ModelInfo["speech"] }) {
  const [code, setCode] = useState("auto");
  useEffect(() => {
    api.speechLanguage().then(setCode).catch(() => {});
  }, []);
  if (speech === "english") {
    return (
      <p className="muted small">
        This model understands English only. For Hindi, Telugu, Chinese or French choose one marked "many languages". Notes are always written in English.
      </p>
    );
  }
  if (speech === "one-language") {
    return (
      <p className="muted small">
        This model understands one language only, the one in its name. Choose it for meetings held in that language (each meeting can be re-transcribed with another model). It writes English words in that language's script and no punctuation. Notes are always written in English.
      </p>
    );
  }
  if (speech === "auto") {
    return (
      <p className="muted small">
        This model detects the language itself. It covers European languages such as French, not Hindi, Telugu or Chinese: for those choose a Whisper model marked "many languages". Notes are always written in English.
      </p>
    );
  }
  if (speech !== "multilingual") return null;
  return (
    <div className="lang-row">
      <label>
        Language spoken in your meetings{" "}
        <select
          aria-label="Language spoken in your meetings"
          value={code}
          onChange={(e) => {
            const next = e.target.value;
            setCode(next);
            api.setSpeechLanguage(next).then(setCode).catch(() => {});
          }}
        >
          {SPEECH_LANGUAGES.map((l) => (
            <option key={l.code} value={l.code}>
              {languageLabel(l)}
            </option>
          ))}
        </select>
      </label>
      <p className="muted small">
        Pick the language when a meeting is in one language: it is more reliable than detecting it, which can guess wrong on a short remark. Detecting works for a meeting that
        switches language. The transcript stays in the language spoken; notes, titles, hints and Chat answers are always written in English. Applies to the next recording.
      </p>
    </div>
  );
}

/** Pick the model for each job, and see its download or load state. */
export default function ModelSettings({ ms }: { ms: ModelsState }) {
  // One model, not a choice: it tells the speakers of a finished meeting apart. Not offered where it cannot run.
  const speakers = ms.models.find((m) => m.role === "diarize");
  // Also one model: the voice fingerprints that "remember this voice" (People) needs.
  const voiceprint = ms.models.find((m) => m.role === "voiceprint");
  return (
    <div className="slots">
      {SLOTS.map(({ slot, title, help }) => {
        const kind = slot === "asr" ? "asr" : "assist";
        const choices = ms.models.filter((m) => m.role === kind);
        if (choices.length === 0) return null;
        const selectedId = ms.selection ? ms.selection[slot] : "";
        const selected = choices.find((m) => m.id === selectedId);
        const follows = slot === "summary" && ms.selection?.summary_follows_hints;
        // For notes, the row below shows whichever model is really used.
        const shown = selected ?? choices[0];
        return (
          <section className="slot" key={slot} aria-label={title}>
            <div className="slot-head">
              <h3>{title}</h3>
              <select
                aria-label={`Model for ${title}`}
                value={follows ? "" : selectedId}
                onChange={(e) => ms.choose(slot, e.target.value)}
              >
                {slot === "summary" && <option value="">Same as hints{selected ? ` (${selected.name})` : ""}</option>}
                {choices.map((m) => (
                  <option key={m.id} value={m.id}>
                    {label(m)}
                  </option>
                ))}
              </select>
            </div>
            <p className="muted small">{help}</p>
            <ModelRow m={shown} ms={ms} />
            {shown.description && <p className="muted small">{shown.description}</p>}
            {slot === "asr" && <SpeechLanguage speech={shown.speech} />}
          </section>
        );
      })}
      {speakers && (
        <section className="slot" aria-label="Speaker labels">
          <div className="slot-head">
            <h3>Speaker labels</h3>
          </div>
          <p className="muted small">Tells the speakers of a finished meeting apart (Speaker 1, Speaker 2). Optional; without it the transcript says You and Others.</p>
          <ModelRow m={speakers} ms={ms} />
          {speakers.description && <p className="muted small">{speakers.description}</p>}
        </section>
      )}
      {voiceprint && (
        <section className="slot" aria-label="Voice fingerprints">
          <div className="slot-head">
            <h3>Voice fingerprints</h3>
          </div>
          <p className="muted small">Needed to remember a voice you name and suggest the name next time (People, in Settings). Optional; without it you name speakers one meeting at a time.</p>
          <ModelRow m={voiceprint} ms={ms} />
          {voiceprint.description && <p className="muted small">{voiceprint.description}</p>}
        </section>
      )}
    </div>
  );
}
