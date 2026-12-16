import { useCallback, useEffect, useState } from "react";
import { api, Track, TrackSegment } from "../api";
import { fmtDuration } from "../lib/format";
import type { Notify } from "../hooks/useToasts";
import { errorText } from "../lib/format";

interface Props {
  meetingId: number;
  notify: Notify;
  onOpenTrack: (id: number) => void;
}

/** The tracks of work this meeting touched, with the stretch of the meeting and a way to say "not this track". */
export default function MeetingTracks({ meetingId, notify, onOpenTrack }: Props) {
  const [segs, setSegs] = useState<TrackSegment[]>([]);
  const [tracks, setTracks] = useState<Track[]>([]);
  const load = useCallback(async () => {
    try {
      const [s, t] = await Promise.all([api.meetingTracks(meetingId), api.tracksList()]);
      setSegs(s.filter((x) => x.state === "assigned" && x.track_id !== null));
      setTracks(t);
    } catch {
      setSegs([]); // a side panel: the meeting itself must still work
    }
  }, [meetingId]);
  useEffect(() => {
    void load();
    const un = api.onTracksChanged(() => void load());
    return () => {
      un.then((f) => f());
    };
  }, [load]);

  const [looking, setLooking] = useState(false);
  const [looked, setLooked] = useState(false);
  useEffect(() => {
    const un = api.onTracksFindProgress((p) => {
      if (!p.running) {
        setLooking(false);
        setLooked(true);
      }
    });
    return () => {
      un.then((f) => f());
    };
  }, []);
  if (segs.length === 0)
    return (
      <aside className="meeting-tracks" aria-label="Threads this meeting touched">
        <h3>THREADS</h3>
        <span className="muted small">{looked ? "No thread found in this meeting." : "Threads are found when you ask."}</span>{" "}
        <button
          className="link-btn"
          disabled={looking}
          onClick={() => {
            setLooking(true);
            api
              .tracksFind(meetingId, true)
              .then((n) => n === 0 && setLooking(false))
              .catch((e) => {
                setLooking(false);
                notify("error", errorText(e));
              });
          }}
        >
          {looking ? "Looking…" : "Find threads in this meeting"}
        </button>
      </aside>
    );
  const ids = [...new Set(segs.map((s) => s.track_id as number))];
  return (
    <aside className="meeting-tracks" aria-label="Threads this meeting touched">
      <h3>THREADS THIS MEETING TOUCHED</h3>
      {ids.map((id) => {
        const t = tracks.find((x) => x.id === id);
        const mine = segs.filter((s) => s.track_id === id);
        if (!t) return null;
        return (
          <div key={id} className="meeting-track">
            <button className="meeting-track-name" onClick={() => onOpenTrack(id)}>
              {t.name}
            </button>
            <span className="muted small">{mine.map((s) => `${fmtDuration(s.start_ms)}–${fmtDuration(s.end_ms)}`).join(", ")}</span>
            {t.status && <span className="meeting-track-status">{t.status.split("\n")[0]}</span>}
            <button
              className="link-btn"
              onClick={() =>
                Promise.all(mine.map((s) => api.trackRejectSegment(s.id)))
                  .then(load)
                  .catch((e) => notify("error", errorText(e)))
              }
            >
              Not this thread
            </button>
          </div>
        );
      })}
    </aside>
  );
}
