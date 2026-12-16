import { useCallback, useEffect, useState } from "react";
import { api, MeetingSpeaker } from "../api";
import type { Notify } from "../hooks/useToasts";
import { errorText, fmtDuration } from "../lib/format";
import { MAX_SPEAKER_NAME } from "../lib/speakers";

interface Props {
  meetingId: number;
  /** Changes whenever the transcript is read again, so the list follows renames and re-labelling. */
  version: unknown;
  notify: Notify;
  /** A name was changed: read the transcript and the notes again. */
  onRenamed: () => void;
}

/** Who spoke in this meeting, with how long, and a name box for each (also "Others" when it is one person). */
export default function MeetingSpeakers({ meetingId, version, notify, onRenamed }: Props) {
  const [list, setList] = useState<MeetingSpeaker[]>([]);
  const [editing, setEditing] = useState<number | null>(null);

  const load = useCallback(() => {
    api
      .meetingSpeakers(meetingId)
      .then(setList)
      .catch(() => setList([]));
  }, [meetingId]);
  useEffect(load, [load, version]);

  if (list.length < 2) return null;

  const save = async (key: number, value: string) => {
    setEditing(null);
    try {
      await api.renameSpeaker(meetingId, key, value);
      load();
      onRenamed();
    } catch (e) {
      notify("error", errorText(e));
    }
  };

  return (
    <div className="meeting-speakers" aria-label="Speakers in this meeting">
      <span className="muted">Speakers:</span>
      {list.map((s) =>
        s.key === null ? (
          <span key="you" className="chip" title="The microphone: you">
            {s.label} <span className="muted">· {fmtDuration(s.talk_ms)}</span>
          </span>
        ) : editing === s.key ? (
          <input
            key={s.key}
            className="who-input"
            autoFocus
            maxLength={MAX_SPEAKER_NAME}
            defaultValue={s.name ?? ""}
            placeholder={s.key === 200 ? "Others" : `Speaker ${s.key + 1}`}
            aria-label="Name for this speaker"
            onKeyDown={(e) => {
              if (e.key === "Enter") save(s.key as number, e.currentTarget.value);
              if (e.key === "Escape") setEditing(null);
            }}
            onBlur={(e) => (e.currentTarget.value !== (s.name ?? "") ? save(s.key as number, e.currentTarget.value) : setEditing(null))}
          />
        ) : (
          <button key={s.key} className="chip" onClick={() => setEditing(s.key)} title="Click to name this speaker">
            {s.label} <span className="muted">· {fmtDuration(s.talk_ms)}</span>
          </button>
        ),
      )}
    </div>
  );
}
