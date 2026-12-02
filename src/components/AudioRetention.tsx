import { useEffect, useState } from "react";
import { api } from "../api";
import { errorText } from "../lib/format";

const CHOICES: { id: string; label: string; note?: string }[] = [
  { id: "none", label: "Delete the audio once the transcript is ready", note: "Recommended. The transcript and notes stay; the recording does not." },
  { id: "7d", label: "Keep the audio for 7 days" },
  { id: "30d", label: "Keep the audio for 30 days" },
  { id: "forever", label: "Keep the audio until I delete the meeting", note: "Needed to re-transcribe with another model later, or to export the recording." },
];

/** How long recordings are kept (Settings > Audio). The default is not at all. */
export default function AudioRetention() {
  const [policy, setPolicy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.getAudioRetention().then(setPolicy).catch((e) => setError(errorText(e)));
  }, []);

  async function choose(id: string) {
    setError(null);
    try {
      setPolicy(await api.setAudioRetention(id));
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <div className="retention" role="radiogroup" aria-label="How long audio is kept">
      {CHOICES.map((c) => (
        <label className="retention-choice" key={c.id}>
          <input type="radio" name="audio-retention" checked={policy === c.id} disabled={policy === null} onChange={() => choose(c.id)} />
          <span>
            {c.label}
            {c.note && <span className="muted small retention-note">{c.note}</span>}
          </span>
        </label>
      ))}
      <p className="muted small">Applies to meetings recorded from now on. Meetings recorded before keep their audio until you delete them.</p>
      {error && (
        <p className="warn small" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
