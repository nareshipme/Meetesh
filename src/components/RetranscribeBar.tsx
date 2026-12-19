import { useEffect, useState } from "react";
import { api, type ModelInfo } from "../api";
import { languageLabel, SPEECH_LANGUAGES } from "../lib/speechLanguages";

/** "Re-transcribe with…": run speech-to-text again with another speech model or language, for this run only.
 * The choice in Settings is not changed. English-only models ignore the language. */
export default function RetranscribeBar({ onStart, onClose }: { onStart: (modelId: string | null, language: string | null) => void; onClose: () => void }) {
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [model, setModel] = useState(""); // "" = the one chosen in Settings
  const [language, setLanguage] = useState(""); // "" = the one chosen in Settings
  useEffect(() => {
    api.listModels().then((all) => setModels(all.filter((m) => m.role === "asr" && m.installed))).catch(() => {});
  }, []);
  const picked = models.find((m) => m.id === model);
  const langMatters = model === "" || picked?.speech !== "english";
  return (
    <div className="retranscribe-bar" role="group" aria-label="Re-transcribe with another speech model or language">
      <label>
        <span className="muted small">Speech model</span>
        <select value={model} onChange={(e) => setModel(e.target.value)}>
          <option value="">The one chosen in Settings</option>
          {models.map((m) => (
            <option key={m.id} value={m.id}>
              {m.name}
            </option>
          ))}
        </select>
      </label>
      <label>
        <span className="muted small">Language spoken</span>
        <select value={language} onChange={(e) => setLanguage(e.target.value)} disabled={!langMatters}>
          <option value="">The one chosen in Settings</option>
          {SPEECH_LANGUAGES.map((l) => (
            <option key={l.code} value={l.code}>
              {languageLabel(l)}
            </option>
          ))}
        </select>
      </label>
      {!langMatters && <span className="muted small">This model is English only.</span>}
      <button className="btn btn-sm btn-primary" onClick={() => onStart(model || null, langMatters ? language || null : null)}>
        Transcribe again
      </button>
      <button className="btn btn-sm" onClick={onClose}>
        Cancel
      </button>
      <p className="muted small retranscribe-note">Only for this run: your Settings stay as they are. The old transcript is replaced (speaker names of Speaker 1, 2, … start again).</p>
    </div>
  );
}
