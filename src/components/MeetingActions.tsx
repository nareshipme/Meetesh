import { useCallback, useEffect, useState } from "react";
import { api, Track, TrackAction } from "../api";
import { errorText } from "../lib/format";
import { ME } from "../lib/mine";
import type { Notify } from "../hooks/useToasts";

interface Props {
  meetingId: number;
  notify: Notify;
  onOpenTrack: (id: number) => void;
  /** Tells the tab how many are still open. */
  onOpenCount?: (n: number) => void;
}

/** What came out of this meeting to do: each action with who it is for, who asked, when it is due, and its thread. */
export default function MeetingActions({ meetingId, notify, onOpenTrack, onOpenCount }: Props) {
  const [items, setItems] = useState<TrackAction[] | null>(null);
  const [tracks, setTracks] = useState<Track[]>([]);
  const load = useCallback(async () => {
    try {
      const [a, t] = await Promise.all([api.meetingActions(meetingId), api.tracksList()]);
      setItems(a);
      setTracks(t);
      onOpenCount?.(a.filter((x) => !x.done).length);
    } catch (e) {
      setItems([]);
      notify("error", errorText(e));
    }
  }, [meetingId, notify, onOpenCount]);
  useEffect(() => {
    void load();
    const un = api.onTracksChanged(() => void load());
    return () => {
      un.then((f) => f());
    };
  }, [load]);

  if (items === null) return <p className="muted small">Loading…</p>;
  if (items.length === 0) return <p className="muted small">No action items came out of this meeting.</p>;
  return (
    <ul className="track-actions meeting-actions" aria-label="Action items from this meeting">
      {items.map((a) => {
        const thread = tracks.find((t) => t.id === a.track_id);
        return (
          <li key={a.id} className={a.done ? "done" : ""}>
            <label className="check">
              <input
                type="checkbox"
                checked={a.done}
                onChange={(e) => api.trackSetActionDone(a.id, e.target.checked).then(load, (err) => notify("error", errorText(err)))}
              />
              {a.text}
            </label>
            <span className="muted small">
              {a.owner === ME ? <strong>For you</strong> : a.owner ? `For ${a.owner}` : "No owner"}
              {a.asker ? ` · Asked by ${a.asker === ME ? "you" : a.asker}` : ""}
              {a.due_at ? ` · Due ${new Date(a.due_at * 1000).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short", timeZone: "UTC" })}` : ""}
              {thread && (
                <>
                  {" · "}
                  <button className="link-btn" onClick={() => onOpenTrack(thread.id)}>
                    {thread.name}
                  </button>
                </>
              )}
            </span>
          </li>
        );
      })}
    </ul>
  );
}
