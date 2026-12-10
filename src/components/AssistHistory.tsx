import { useEffect, useState } from "react";
import { api, AssistEntry } from "../api";
import { fmtWhen } from "../lib/format";

/** Hints and discussion points live assist produced while the meeting ran, oldest first. */
export default function AssistHistory({ entries }: { entries: AssistEntry[] }) {
  if (entries.length === 0) {
    return <p className="muted">Nothing was saved from live assist in this meeting. Hints and the “Now discussing” list are kept from now on.</p>;
  }
  return (
    <ol className="assist-history" aria-label="Live assist history">
      {entries.map((e) => (
        <li key={e.id} className={`ah-item ah-${e.kind}`}>
          <small className="muted ah-when">
            {fmtWhen(e.created_at)} · {e.kind === "hint" ? (e.trigger === "question" ? "Hint, after a question" : e.trigger === "pause" ? "Hint, during a pause" : "Hint") : "Now discussing"}
          </small>
          {e.kind === "hint" ? (
            <p className="ah-text">✦ {e.text}</p>
          ) : (
            <>
              {e.text && <p className="ah-text points-now">{e.text}</p>}
              {e.items.length > 0 && (
                <ul className="points-list">
                  {e.items.map((p, i) => (
                    <li key={`${i}-${p}`}>{p}</li>
                  ))}
                </ul>
              )}
            </>
          )}
          {e.kind === "hint" && e.items.length > 0 && <small className="muted">The model also saw notes from: {e.items.join(", ")}</small>}
        </li>
      ))}
    </ol>
  );
}

/** Load a meeting's assist history (reloads when the meeting changes or notes finish). */
export function useAssistLog(meetingId: number, reloadKey: unknown): AssistEntry[] {
  const [entries, setEntries] = useState<AssistEntry[]>([]);
  useEffect(() => {
    let live = true;
    api
      .meetingAssistLog(meetingId)
      .then((e) => live && setEntries(e))
      .catch(() => live && setEntries([]));
    return () => {
      live = false;
    };
  }, [meetingId, reloadKey]);
  return entries;
}
