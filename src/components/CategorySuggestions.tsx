import { useEffect, useState } from "react";
import { api, CategorySuggestion } from "../api";
import type { Notify } from "../hooks/useToasts";
import { errorText } from "../lib/format";

interface Props {
  notify: Notify;
  onClose: () => void;
  /** Categories were saved: read the meeting list again. */
  onApplied: () => void;
}

/** Guesses for meetings with no category: tick the ones to keep, then Apply. Nothing is saved before that. */
export default function CategorySuggestions({ notify, onClose, onApplied }: Props) {
  const [list, setList] = useState<CategorySuggestion[] | null>(null);
  const [off, setOff] = useState<number[]>([]);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api
      .suggestCategories()
      .then(setList)
      .catch((e) => {
        notify("error", errorText(e));
        onClose();
      });
  }, [notify, onClose]);

  const apply = async () => {
    if (!list) return;
    setBusy(true);
    try {
      const keep = list.filter((s) => !off.includes(s.meeting_id));
      const byCat = new Map<string, number[]>();
      for (const s of keep) byCat.set(s.category, [...(byCat.get(s.category) ?? []), s.meeting_id]);
      for (const [cat, ids] of byCat) await api.meetingsSetCategory(ids, cat);
      notify("info", `Category set on ${keep.length} meeting${keep.length === 1 ? "" : "s"}`);
      onApplied();
      onClose();
    } catch (e) {
      notify("error", errorText(e));
    }
    setBusy(false);
  };

  return (
    <div className="suggest-panel card" role="group" aria-label="Suggested categories">
      {list === null ? (
        <p className="muted">Looking…</p>
      ) : list.length === 0 ? (
        <>
          <p className="muted">No guesses: none of the meetings without a category has a title or opening that points to one. You can set a category on any meeting yourself (Select, then Category).</p>
          <button className="btn btn-sm" onClick={onClose}>
            Close
          </button>
        </>
      ) : (
        <>
          <p className="muted small">Guessed from the title and the first minutes, by simple rules. Untick the wrong ones.</p>
          <ul className="suggest-list">
            {list.map((s) => (
              <li key={s.meeting_id}>
                <label>
                  <input type="checkbox" checked={!off.includes(s.meeting_id)} onChange={(e) => setOff((cur) => (e.target.checked ? cur.filter((x) => x !== s.meeting_id) : [...cur, s.meeting_id]))} />{" "}
                  <span className="item-title">{s.title}</span> <span className="chip chip-cat">{s.category}</span>
                  <span className="muted small"> {s.reason}</span>
                </label>
              </li>
            ))}
          </ul>
          <div className="row">
            <button className="btn btn-sm btn-primary" onClick={apply} disabled={busy || off.length === list.length}>
              Apply ({list.length - off.length})
            </button>
            <button className="btn btn-sm" onClick={onClose}>
              Cancel
            </button>
          </div>
        </>
      )}
    </div>
  );
}
