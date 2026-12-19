import { useState } from "react";
import { api, Meeting, Track } from "../api";
import type { Notify } from "../hooks/useToasts";
import { useHome } from "../hooks/useHome";
import { useThreadSuggestions } from "../hooks/useThreadSuggestions";
import { useNudges } from "../hooks/useNudges";
import { fmtDuration, fmtWhen } from "../lib/format";
import { isMine, isWaitingOn, useMyNames } from "../lib/mine";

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
  useMyNames(); // re-render when the profile's names change
  const { groups, tracks, chips, setDone, removeAction, reload } = useHome(meetings, tracksOn);
  const sugg = useThreadSuggestions(tracksOn, tracks);
  const nudges = useNudges(tracksOn, tracks);
  const finished = meetings.filter((m) => m.status !== "recording");
  const last = finished[0];
  const total = groups.reduce((n, g) => n + g.actions.length, 0);
  const titleOf = (id: number) => meetings.find((m) => m.id === id)?.title ?? "";
  // Yours first: what you took on, then what you asked others for; the rest keep their track grouping.
  const flat = groups.flatMap((g) => g.actions.map((a) => ({ a, track: g.track })));
  const mine = flat.filter((x) => isMine(x.a));
  const waiting = flat.filter((x) => isWaitingOn(x.a));
  const restGroups = groups
    .map((g) => ({ ...g, actions: g.actions.filter((a) => !isMine(a) && !isWaitingOn(a)) }))
    .filter((g) => g.actions.length > 0);
  const actionRow = (a: (typeof flat)[number]["a"]) => (
    <label key={a.id} className="home-action">
      <input type="checkbox" checked={false} aria-label={`Done: ${a.text}`} onChange={() => setDone(a.id, true).catch(() => notify("error", "Could not update the action"))} />
      <span className="home-action-text">{a.text}</span>
      {a.closed_hint ? <span className="chip chip-warm">Looks done: {a.closed_hint}</span> : <span className="muted">{titleOf(a.meeting_id)}</span>}
      <button
        type="button"
        className="btn btn-sm btn-danger-text"
        aria-label={`Remove: ${a.text}`}
        title="Remove this action item (Undo is on the Threads page)"
        onClick={() => removeAction(a.id).catch(() => notify("error", "Could not remove the action"))}
      >
        Remove
      </button>
    </label>
  );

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

      {tracksOn && nudges.items.length > 0 && (
        <section className="home-nudges" aria-label="Worth a look">
          <span className="home-kicker">WORTH A LOOK</span>
          {nudges.items.map((n) => (
            <div key={n.key} className="home-suggested-row">
              {n.track_id !== null ? (
                <button className="link" onClick={() => onOpenTrack(n.track_id!)}>
                  {n.title}
                </button>
              ) : (
                <strong>{n.title}</strong>
              )}
              <span className="muted small">{n.detail}</span>
              <button className="btn btn-sm" onClick={() => nudges.dismiss(n.key).catch(() => notify("error", "Could not dismiss it"))}>
                Dismiss
              </button>
            </div>
          ))}
        </section>
      )}
      {tracksOn && sugg.items.length > 0 && (
        <section className="home-suggested" aria-label="Suggested Now">
          <span className="home-kicker">SUGGESTED NOW</span>
          <span className="muted small">From your profile. Only a suggestion: nothing is set until you choose.</span>
          {sugg.items.map((s) => (
            <div key={s.track_id} className="home-suggested-row">
              <button className="link" onClick={() => onOpenTrack(s.track_id)}>
                {s.name}
              </button>
              <span className="muted small">{s.reason}</span>
              <button
                className="btn btn-sm"
                onClick={async () => {
                  try {
                    await api.trackSetPriority(s.track_id, "now");
                    await reload();
                  } catch {
                    notify("error", "Could not set the priority");
                  }
                }}
              >
                Set to Now
              </button>
              <button className="btn btn-sm" onClick={() => sugg.hide(s.track_id).catch(() => notify("error", "Could not hide it"))}>
                Not this one
              </button>
            </div>
          ))}
        </section>
      )}
      {tracksOn && <HomeTracks tracks={tracks} onOpenTrack={onOpenTrack} onMoved={reload} />}

      <div className="home-cols">
        {tracksOn && (
          <section className="home-actions" aria-label="Open actions">
            <h3>
              Open actions <span className="muted">{total === 0 ? "none" : `${total} across ${groups.length} thread${groups.length === 1 ? "" : "s"}`}</span>
            </h3>
            {groups.length === 0 ? (
              <p className="muted">Nothing open. Action items from your meetings collect here: yours first, then what you are waiting on, then the rest by thread. Items with no owner found in the words are under the thread.</p>
            ) : (
              <div className="home-card">
                {mine.length > 0 && (
                  <div className="home-group home-mine">
                    <span className="home-group-name static">Yours <span className="muted">{mine.length}</span></span>
                    {mine.map(({ a, track }) => (
                      <div key={a.id} className="home-mine-row">
                        {actionRow(a)}
                        <button className="link-btn small" onClick={() => onOpenTrack(track.id)}>
                          {track.name}
                        </button>
                      </div>
                    ))}
                  </div>
                )}
                {waiting.length > 0 && (
                  <div className="home-group">
                    <span className="home-group-name static">Waiting on others <span className="muted">{waiting.length}</span></span>
                    {waiting.map(({ a, track }) => (
                      <div key={a.id} className="home-mine-row">
                        {actionRow(a)}
                        <span className="muted small">
                          {a.owner} · {track.name}
                        </span>
                      </div>
                    ))}
                  </div>
                )}
                {restGroups.map((g) => (
                  <div key={g.track.id} className="home-group">
                    <button className="home-group-name" onClick={() => onOpenTrack(g.track.id)}>
                      {g.track.name}
                    </button>
                    {g.actions.map(actionRow)}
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

/** Tracks the person marked Now, Next or Later, each with the status lines that matter. Nothing is shown until they mark one.
 * A thread can be dragged to another column to change its priority (the same change the priority menu makes). */
function HomeTracks({
  tracks,
  onOpenTrack,
  onMoved,
}: {
  tracks: Track[];
  onOpenTrack: (id: number) => void;
  onMoved: () => void | Promise<void>;
}) {
  const [dragId, setDragId] = useState<number | null>(null);
  const [over, setOver] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const marked = tracks.filter((t) => t.priority !== "none");
  if (marked.length === 0) return null;
  // `before`: the thread it was dropped on (it goes just above that one), or null for the end of the column.
  const drop = async (lane: "now" | "next" | "later", before: number | null) => {
    const t = tracks.find((x) => x.id === dragId);
    setDragId(null);
    setOver(null);
    if (!t || t.id === before) return;
    try {
      await api.trackPlace(t.id, lane, before);
      const name = `${lane[0].toUpperCase()}${lane.slice(1)}`;
      setNote(t.priority === lane ? `"${t.name}" moved up in ${name}.` : `"${t.name}" moved to ${name}. Drag it back to undo.`);
      await onMoved();
    } catch (e) {
      setNote(`Could not move it: ${e}`);
    }
  };
  return (
    <section className="home-lanes" aria-label="Your threads by priority">
      <h3>Where things stand</h3>
      <div className="home-lanes-grid">
        {LANES.map((lane) => {
          const mine = marked.filter((t) => t.priority === lane.id).sort((a, b) => (a.sort_order ?? 0) - (b.sort_order ?? 0));
          if (mine.length === 0 && dragId === null) return null;
          return (
            <div
              key={lane.id}
              className={"home-lane" + (over === lane.id ? " drop-over" : "")}
              data-lane={lane.id}
              onDragOver={(e) => {
                if (dragId === null) return;
                e.preventDefault();
                setOver(lane.id);
              }}
              onDragLeave={() => setOver((o) => (o === lane.id ? null : o))}
              onDrop={(e) => {
                e.preventDefault();
                void drop(lane.id, null);
              }}
            >
              <span className="home-kicker">{lane.label.toUpperCase()}</span>
              {mine.length === 0 && <span className="muted small home-lane-empty">Drop a thread here</span>}
              {mine.map((t) => (
                <div
                  key={t.id}
                  className="home-track"
                  role="button"
                  tabIndex={0}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onOpenTrack(t.id);
                    }
                  }}
                  draggable
                  onDrop={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    void drop(lane.id, t.id);
                  }}
                  onDragStart={(e) => {
                    setDragId(t.id);
                    setNote(null);
                    e.dataTransfer.effectAllowed = "move";
                    e.dataTransfer.setData("text/plain", String(t.id));
                  }}
                  onDragEnd={() => {
                    setDragId(null);
                    setOver(null);
                  }}
                  onClick={() => onOpenTrack(t.id)}
                >
                  <strong>{t.name}</strong>
                  {keyLines(t.status).map((l) => (
                    <span key={l} className="muted small">
                      {l}
                    </span>
                  ))}
                </div>
              ))}
            </div>
          );
        })}
      </div>
      {note && (
        <p className="muted small" role="status">
          {note}
        </p>
      )}
    </section>
  );
}
