import { Meeting, Track } from "../api";
import type { Notify } from "../hooks/useToasts";
import { useHome } from "../hooks/useHome";
import { fmtDuration, fmtWhen } from "../lib/format";

interface Props {
  meetings: Meeting[];
  tracksOn: boolean;
  onOpenMeeting: (id: number) => void;
  onOpenTrack: (id: number) => void;
  onNewRecording: () => void;
  onNewNotes: () => void;
  notify: Notify;
}

/** The page shown when nothing is open: where you left off, what is still to do, and what happened lately. */
export default function Home({ meetings, tracksOn, onOpenMeeting, onOpenTrack, onNewRecording, onNewNotes, notify }: Props) {
  const { groups, tracks, chips, setDone } = useHome(meetings, tracksOn);
  const finished = meetings.filter((m) => m.status !== "recording");
  const last = finished[0];
  const total = groups.reduce((n, g) => n + g.actions.length, 0);
  const titleOf = (id: number) => meetings.find((m) => m.id === id)?.title ?? "";

  return (
    <div className="home">
      <header className="home-head">
        <h2>Home</h2>
        <span className="muted">{new Date().toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" })}</span>
      </header>

      {last ? (
        <section className="home-resume" aria-label="Pick up where you left off">
          <div className="home-resume-text">
            <span className="home-kicker">PICK UP WHERE YOU LEFT OFF</span>
            <strong>{last.title}</strong>
            <span className="muted">
              {fmtWhen(last.created_at)} · {fmtDuration(last.duration_ms)}
              {last.summary ? " · notes ready" : ""}
            </span>
          </div>
          <button className="btn" onClick={() => onOpenMeeting(last.id)}>
            Open {last.summary ? "notes" : "meeting"}
          </button>
        </section>
      ) : (
        <section className="home-resume">
          <div className="home-resume-text">
            <strong>Welcome</strong>
            <span className="muted">Private meeting notes. Everything runs on this device.</span>
          </div>
          <button className="btn btn-primary" onClick={onNewRecording}>
            ● New recording
          </button>
          <button className="btn" onClick={onNewNotes}>
            Notes only
          </button>
        </section>
      )}

      {tracksOn && <HomeTracks tracks={tracks} onOpenTrack={onOpenTrack} />}

      <div className="home-cols">
        {tracksOn && (
          <section className="home-actions" aria-label="Open actions">
            <h3>
              Open actions <span className="muted">{total === 0 ? "none" : `${total} across ${groups.length} track${groups.length === 1 ? "" : "s"}`}</span>
            </h3>
            {groups.length === 0 ? (
              <p className="muted">Nothing open. Action items from your meetings collect here, grouped by the track of work they belong to.</p>
            ) : (
              <div className="home-card">
                {groups.map((g) => (
                  <div key={g.track.id} className="home-group">
                    <button className="home-group-name" onClick={() => onOpenTrack(g.track.id)}>
                      {g.track.name}
                    </button>
                    {g.actions.map((a) => (
                      <label key={a.id} className="home-action">
                        <input
                          type="checkbox"
                          checked={false}
                          aria-label={`Done: ${a.text}`}
                          onChange={() => setDone(a.id, true).catch(() => notify("error", "Could not update the action"))}
                        />
                        <span className="home-action-text">{a.text}</span>
                        {a.closed_hint ? <span className="chip chip-warm">Looks done: {a.closed_hint}</span> : <span className="muted">{titleOf(a.meeting_id)}</span>}
                      </label>
                    ))}
                  </div>
                ))}
              </div>
            )}
          </section>
        )}

        <section className="home-recent" aria-label="Recent meetings">
          <h3>Recent meetings</h3>
          {finished.length === 0 ? (
            <p className="muted">No meetings yet.</p>
          ) : (
            <div className="home-card">
              {finished.slice(0, 5).map((m) => (
                <button key={m.id} className="home-meeting" onClick={() => onOpenMeeting(m.id)}>
                  <span className="home-meeting-row">
                    <strong>{m.title}</strong>
                    <span className="muted">{fmtWhen(m.created_at)}</span>
                  </span>
                  {tracksOn && (chips[m.id]?.length ?? 0) > 0 && (
                    <span className="home-chips">
                      {chips[m.id].map((n) => (
                        <span key={n} className="chip">
                          {n}
                        </span>
                      ))}
                    </span>
                  )}
                </button>
              ))}
            </div>
          )}
        </section>
      </div>
    </div>
  );
}

const LANES: { id: "now" | "next" | "later"; label: string }[] = [
  { id: "now", label: "Now" },
  { id: "next", label: "Next" },
  { id: "later", label: "Later" },
];

/** The lines of a track's status that answer "where are we?": what blocks it, what is next, what changed. */
function keyLines(status: string): string[] {
  return status
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => /^(Blocked on|Next step|Changed)/i.test(l) && !/:\s*-?\s*$/.test(l));
}

/** Tracks the person marked Now, Next or Later, each with the status lines that matter. Nothing is shown until they mark one. */
function HomeTracks({ tracks, onOpenTrack }: { tracks: Track[]; onOpenTrack: (id: number) => void }) {
  const marked = tracks.filter((t) => t.priority !== "none");
  if (marked.length === 0) return null;
  return (
    <section className="home-lanes" aria-label="Your tracks by priority">
      <h3>Where things stand</h3>
      <div className="home-lanes-grid">
        {LANES.map((lane) => {
          const mine = marked.filter((t) => t.priority === lane.id);
          if (mine.length === 0) return null;
          return (
            <div key={lane.id} className="home-lane">
              <span className="home-kicker">{lane.label.toUpperCase()}</span>
              {mine.map((t) => (
                <button key={t.id} className="home-track" onClick={() => onOpenTrack(t.id)}>
                  <strong>{t.name}</strong>
                  {keyLines(t.status).map((l) => (
                    <span key={l} className="muted small">
                      {l}
                    </span>
                  ))}
                </button>
              ))}
            </div>
          );
        })}
      </div>
    </section>
  );
}
