import { useEffect, useState } from "react";
import { api, CategorySuggestion, Meeting } from "../api";
import type { Notify } from "../hooks/useToasts";
import { errorText } from "../lib/format";
import { STARTER_CATEGORIES } from "../lib/groupMeetings";

interface Props {
  meeting: Meeting;
  notify: Notify;
  /** The meeting changed; read the list again. */
  onChange: () => void;
}

/** What you say a meeting is: a star, one category (Stand-up, 1:1, ...) and any labels. Nothing here is guessed by the app. */
export default function MeetingTags({ meeting, notify, onChange }: Props) {
  const [categories, setCategories] = useState<string[]>(STARTER_CATEGORIES);
  const [labels, setLabels] = useState<string[]>([]);
  const [newLabel, setNewLabel] = useState("");
  const [newCategory, setNewCategory] = useState<string | null>(null);

  // A category the optional "Suggest a category" feature kept for this meeting: shown, never applied by itself.
  const [suggestion, setSuggestion] = useState<CategorySuggestion | null>(null);
  useEffect(() => {
    let live = true;
    api.pendingCategorySuggestion(meeting.id).then((s) => live && setSuggestion(s)).catch(() => live && setSuggestion(null));
    return () => {
      live = false;
    };
  }, [meeting.id, meeting.category]);

  useEffect(() => {
    api.meetingCategories().then(setCategories).catch(() => {});
    api.meetingLabels().then(setLabels).catch(() => {});
  }, [meeting.id, meeting.category, meeting.labels.length]);

  async function run(f: () => Promise<unknown>) {
    try {
      await f();
      onChange();
    } catch (e) {
      notify("error", errorText(e));
    }
  }

  return (
    <>
    {suggestion && !meeting.category && (
      <div className="category-suggestion" role="group" aria-label="Suggested category">
        <span>
          Suggested category: <strong>{suggestion.category}</strong> <span className="muted">({suggestion.reason})</span>
        </span>
        <button className="btn btn-sm btn-primary" onClick={() => run(async () => { await api.answerCategorySuggestion(meeting.id, true); setSuggestion(null); })}>
          Use it
        </button>
        <button className="btn btn-sm" onClick={() => run(async () => { await api.answerCategorySuggestion(meeting.id, false); setSuggestion(null); })}>
          No thanks
        </button>
      </div>
    )}
    <div className="meeting-tags row" role="group" aria-label="Star, category and labels">
      <button
        className={meeting.starred ? "btn btn-sm star on" : "btn btn-sm star"}
        aria-pressed={meeting.starred}
        title={meeting.starred ? "Remove the star" : "Star this meeting"}
        onClick={() => run(() => api.meetingSetStarred(meeting.id, !meeting.starred))}
      >
        {meeting.starred ? "★ Starred" : "☆ Star"}
      </button>

      {newCategory === null ? (
        <select
          aria-label="Category"
          value={meeting.category}
          onChange={(e) => {
            if (e.target.value === "\u0000new") setNewCategory("");
            else run(() => api.meetingSetCategory(meeting.id, e.target.value));
          }}
        >
          <option value="">No category</option>
          {Array.from(new Set([...categories, ...(meeting.category ? [meeting.category] : [])])).map((c) => (
            <option key={c} value={c}>
              {c}
            </option>
          ))}
          <option value={"\u0000new"}>New category…</option>
        </select>
      ) : (
        <input
          aria-label="New category"
          placeholder="New category"
          value={newCategory}
          autoFocus
          maxLength={40}
          onChange={(e) => setNewCategory(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && newCategory.trim()) {
              run(() => api.meetingSetCategory(meeting.id, newCategory));
              setNewCategory(null);
            }
            if (e.key === "Escape") setNewCategory(null);
          }}
          onBlur={() => setNewCategory(null)}
        />
      )}

      {meeting.labels.map((l) => (
        <span key={l} className="chip label-chip">
          {l}
          <button className="chip-x" aria-label={`Remove label ${l}`} onClick={() => run(() => api.meetingRemoveLabel(meeting.id, l))}>
            ×
          </button>
        </span>
      ))}
      <input
        aria-label="Add a label"
        placeholder="Add label"
        list={`labels-${meeting.id}`}
        value={newLabel}
        maxLength={40}
        onChange={(e) => setNewLabel(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && newLabel.trim()) {
            run(() => api.meetingAddLabel(meeting.id, newLabel));
            setNewLabel("");
          }
        }}
      />
      <datalist id={`labels-${meeting.id}`}>
        {labels.filter((l) => !meeting.labels.includes(l)).map((l) => (
          <option key={l} value={l} />
        ))}
      </datalist>
    </div>
    </>
  );
}
