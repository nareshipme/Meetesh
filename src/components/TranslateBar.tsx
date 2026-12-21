import { useEffect, useState } from "react";
import { api, type TranscriptSegment } from "../api";
import type { Notify } from "../hooks/useToasts";

/** Only ASCII letters, digits and punctuation: already English (the same test the translator uses). */
const isEnglish = (t: string) => t.trim() !== "" && /^[\x00-\x7F]*$/.test(t);

interface Props {
  meetingId: number;
  segments: TranscriptSegment[];
  /** A notes model is installed (it does the translating, on this computer). */
  assistReady: boolean;
  show: boolean;
  onShow: (v: boolean) => void;
  reload: () => void;
  notify: Notify;
}

/** "Translate to English" for a transcript in Hindi, Telugu or another language, and the switch between the two. */
export default function TranslateBar({ meetingId, segments, assistReady, show, onShow, reload, notify }: Props) {
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const foreign = segments.filter((s) => !isEnglish(s.text));
  const missing = foreign.filter((s) => !s.translation).length;
  const translated = segments.some((s) => s.translation && s.translation !== s.text);

  useEffect(() => {
    const un = api.onTranslation((e) => {
      if (e.meeting_id !== meetingId) return;
      if (e.finished) {
        setProgress(null);
        if (e.error) notify("error", `Could not translate: ${e.error}`);
        else onShow(true);
        reload();
      } else {
        setProgress({ done: e.done, total: e.total });
        if (e.done > 0) reload();
      }
    });
    return () => {
      un.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [meetingId]);

  if (foreign.length === 0 && !translated) return null; // English only: nothing to translate
  const start = () => {
    setProgress({ done: 0, total: 1 });
    api.translateMeeting(meetingId).catch((e) => {
      setProgress(null);
      notify("error", String(e));
    });
  };
  return (
    <div className="row translate-bar">
      {progress ? (
        <>
          <progress value={progress.done} max={Math.max(progress.total, 1)} aria-label="Translation progress" />
          <span className="muted">Translating to English… {progress.done}/{progress.total}</span>
        </>
      ) : (
        <>
          {translated && (
            <label className="check small" title="Show the English translation of each line instead of the words as spoken. The transcript itself, search and exports keep the original.">
              <input type="checkbox" checked={show} onChange={(e) => onShow(e.target.checked)} /> Show in English
            </label>
          )}
          {missing > 0 && (
            <button
              className="btn btn-sm"
              onClick={start}
              disabled={!assistReady}
              title={assistReady ? "Translate the lines that are not in English, on this computer (the notes model). It can take a few minutes for a long meeting." : "Download a notes model in Settings first: it does the translating."}
            >
              {translated ? `Translate ${missing} more line${missing === 1 ? "" : "s"}` : "Translate to English"}
            </button>
          )}
        </>
      )}
    </div>
  );
}
