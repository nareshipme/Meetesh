import { useCallback, useEffect, useState } from "react";
import { api, NamedSpeaker } from "../api";
import type { Notify } from "../hooks/useToasts";
import { errorText } from "../lib/format";
import { MAX_SPEAKER_NAME } from "../lib/speakers";

interface Props {
  notify: Notify;
  onOpenMeeting: (id: number) => void;
  onBack: () => void;
}

/** Every name given to a speaker, with the meetings it is used in; a name can be changed in all of them at once. */
export default function SpeakersView({ notify, onOpenMeeting, onBack }: Props) {
  const [list, setList] = useState<NamedSpeaker[] | null>(null);
  const [editing, setEditing] = useState<string | null>(null);

  const load = useCallback(() => {
    api
      .namedSpeakers()
      .then(setList)
      .catch((e) => notify("error", errorText(e)));
  }, [notify]);
  useEffect(load, [load]);

  const rename = async (old: string, value: string) => {
    setEditing(null);
    if (value.trim() === old) return;
    try {
      const n = await api.renameSpeakerEverywhere(old, value);
      notify("info", value.trim() ? `Renamed in ${n} meeting${n === 1 ? "" : "s"}. Notes already written keep the old name.` : "Name removed");
      load();
    } catch (e) {
      notify("error", errorText(e));
    }
  };

  return (
    <section className="page speakers-page">
      <header className="page-head">
        <button className="btn btn-sm" onClick={onBack}>
          ← Back
        </button>
        <h2>Speakers</h2>
      </header>
      <p className="muted">
        Everyone you have named, with the meetings they were in. Name speakers in a meeting's Transcript tab (click a name); a name here can be changed in all
        meetings at once. People whose voice Meetesh remembers are in Settings &gt; People.
      </p>
      {list === null ? (
        <p className="muted">Loading…</p>
      ) : list.length === 0 ? (
        <p className="muted empty">Nobody is named yet. Open a meeting, go to Transcript and click "Speaker 1" or "Others" to give it a name.</p>
      ) : (
        <ul className="speaker-list">
          {list.map((s) => (
            <li key={s.name.toLowerCase()} className="card">
              <div className="row">
                {editing === s.name ? (
                  <input
                    className="who-input"
                    autoFocus
                    maxLength={MAX_SPEAKER_NAME}
                    defaultValue={s.name}
                    aria-label={`New name for ${s.name}`}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") rename(s.name, e.currentTarget.value);
                      if (e.key === "Escape") setEditing(null);
                    }}
                    onBlur={(e) => rename(s.name, e.currentTarget.value)}
                  />
                ) : (
                  <strong>{s.name}</strong>
                )}
                <span className="muted">
                  {s.meetings.length} meeting{s.meetings.length === 1 ? "" : "s"}
                </span>
                {editing !== s.name && (
                  <button className="btn btn-sm" onClick={() => setEditing(s.name)}>
                    Rename in all
                  </button>
                )}
              </div>
              <ul className="chat-sources">
                {s.meetings.slice(0, 12).map((m) => (
                  <li key={m.id}>
                    <button className="chip" onClick={() => onOpenMeeting(m.id)}>
                      {m.title}
                    </button>
                  </li>
                ))}
              </ul>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
