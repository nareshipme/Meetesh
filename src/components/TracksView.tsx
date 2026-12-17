import { useThreadSuggestions } from "../hooks/useThreadSuggestions";
import { ME, mineFirst, useMyNames } from "../lib/mine";
import { useEffect, useState } from "react";
import type { Notify } from "../hooks/useToasts";
import { useTracks } from "../hooks/useTracks";
import type { GatherSuggestion } from "../api";
import { errorText } from "../lib/format";
import { fmtWhen } from "../lib/format";

interface Props {
  notify: Notify;
  /** Open this track (chosen in the sidebar). */
  focusId?: number | null;
  onOpenMeeting: (id: number) => void;
  onBack: () => void;
}

/** Threads of work that come back across meetings, found by themselves. Every change here can be undone. */
export default function TracksView({ notify, focusId, onOpenMeeting, onBack }: Props) {
  useMyNames(); // re-render when the profile's names change
  const t = useTracks(notify, true);
  const sugg = useThreadSuggestions(true, t.tracks);
  const { select } = t;
  useEffect(() => {
    if (focusId != null) select(focusId);
  }, [focusId, select]);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [picked, setPicked] = useState<number[]>([]);
  // The webview has no native confirm/prompt dialogs (clicking did nothing), so these are asked inside the page.
  const [confirmRemove, setConfirmRemove] = useState<{ id: number; name: string } | null>(null);
  const [splitName, setSplitName] = useState<string | null>(null);
  // Select several tracks (or several action items) and change them together; one Undo takes it back.
  const [selTracks, setSelTracks] = useState<number[] | null>(null);
  const [selActions, setSelActions] = useState<number[] | null>(null);
  const [mergeInto, setMergeInto] = useState("");
  const [confirmMany, setConfirmMany] = useState<number[] | null>(null);
  const [editing, setEditing] = useState<{ id: number; text: string; owner: string; due: string } | null>(null);
  const [adding, setAdding] = useState<{ name: string; description: string } | null>(null);
  const [editDesc, setEditDesc] = useState<string | null>(null);
  // "Find related meetings": what was offered for the open track (nothing is attached until you add it)
  const [gathered, setGathered] = useState<{ track: number; items: GatherSuggestion[] | null } | null>(null);
  const d = t.detail;

  return (
    <section className="tracks" aria-label="Threads">
      <header className="tracks-head">
        <button className="btn btn-sm back-on-mobile" onClick={onBack}>
          ← Back
        </button>
        <h2>Threads</h2>
        <button className="btn btn-sm" onClick={() => setAdding(adding ? null : { name: "", description: "" })} aria-expanded={adding !== null}>
          + Add thread
        </button>
        <button className="btn btn-sm" disabled={t.finding !== null} onClick={() => t.find(false)} title="Look for threads in the meetings that have not been looked at yet">
          {t.finding ? `Looking… ${t.finding.done} of ${t.finding.total}` : "Find threads"}
        </button>
        {t.tracks.some((x) => x.name_source === "auto") && (
          <button className="btn btn-sm" disabled={t.titling !== null} onClick={() => t.writeTitles(null)} title="Ask the notes model for a title of a few more words, for the threads named by counting words. A name you typed is never changed.">
            {t.titling ? `Titles… ${t.titling.done} of ${t.titling.total}` : "Write clearer titles"}
          </button>
        )}
        <button className="btn btn-sm" onClick={t.undo} disabled={!t.canUndo} title="Put the threads back as they were before your last change">
          ↶ Undo
        </button>
      </header>

      {adding && (
        <form
          className="add-track"
          aria-label="Add a thread"
          onSubmit={(e) => {
            e.preventDefault();
            if (!adding.name.trim()) return;
            t.create(adding.name, adding.description);
            setAdding(null);
          }}
        >
          <input aria-label="Thread name" placeholder="Name, for example: Acme contract renewal" value={adding.name} maxLength={60} autoFocus onChange={(e) => setAdding({ ...adding, name: e.target.value })} />
          <textarea aria-label="What it is about" placeholder="What is it about? A line or two helps Meetesh find the right meetings later." rows={2} maxLength={600} value={adding.description} onChange={(e) => setAdding({ ...adding, description: e.target.value })} />
          <div className="row">
            <button className="btn btn-sm btn-primary" type="submit" disabled={!adding.name.trim()}>
              Add thread
            </button>
            <button className="btn btn-sm" type="button" onClick={() => setAdding(null)}>
              Cancel
            </button>
          </div>
        </form>
      )}

      {confirmRemove && (
        <div className="confirm-bar" role="alert">
          <span>Remove the track “{confirmRemove.name}”? Your meetings are not changed. You can undo this.</span>
          <button
            className="btn btn-sm btn-danger"
            onClick={() => {
              t.remove(confirmRemove.id);
              setConfirmRemove(null);
            }}
          >
            Remove
          </button>
          <button className="btn btn-sm" onClick={() => setConfirmRemove(null)}>
            Cancel
          </button>
        </div>
      )}

      {confirmMany && (
        <div className="confirm-bar" role="alert">
          <span>
            Remove {confirmMany.length} track{confirmMany.length === 1 ? "" : "s"}? Your meetings are not changed. You can undo this.
          </span>
          <button
            className="btn btn-sm btn-danger"
            onClick={() => {
              t.removeMany(confirmMany);
              setConfirmMany(null);
              setSelTracks(null);
            }}
          >
            Remove {confirmMany.length}
          </button>
          <button className="btn btn-sm" onClick={() => setConfirmMany(null)}>
            Cancel
          </button>
        </div>
      )}

      {t.loaded && t.tracks.length === 0 ? (
        <div className="tracks-empty">
          <p className="muted">
            No threads yet. <strong>Find threads</strong> looks through your meetings for work that comes back (a contract, a launch, a hire): a thread
            appears once a topic has come up in two meetings, or one meeting spent a long stretch on it and left action items. Small talk never makes one. Or{" "}
            <strong>add a thread</strong> yourself. Meetesh only looks when you ask, unless you switch on “Find threads after every meeting” in Settings &gt; Features.
          </p>
        </div>
      ) : (
        <div className="tracks-body">
          <nav className="track-list" aria-label="Tracks">
            <div className="row track-list-head">
              <button
                className="btn btn-sm"
                aria-pressed={selTracks !== null}
                onClick={() => {
                  setSelTracks(selTracks === null ? [] : null);
                  setMergeInto("");
                }}
              >
                {selTracks === null ? "Select" : "Done selecting"}
              </button>
              {selTracks !== null && (
                <button className="btn btn-sm" onClick={() => setSelTracks(selTracks.length === t.tracks.length ? [] : t.tracks.map((x) => x.id))}>
                  {selTracks.length === t.tracks.length ? "Select none" : "Select all"}
                </button>
              )}
            </div>
            {selTracks !== null && (
              <div className="bulk-bar" role="group" aria-label="Changes for the selected threads">
                <strong>{selTracks.length} selected</strong>
                <button className="btn btn-sm btn-danger-text" disabled={selTracks.length === 0} onClick={() => setConfirmMany(selTracks)}>
                  Remove
                </button>
                <select aria-label="Merge the selected threads into" value={mergeInto} disabled={selTracks.length < 2} onChange={(e) => setMergeInto(e.target.value)}>
                  <option value="">Merge into…</option>
                  {t.tracks
                    .filter((x) => selTracks.includes(x.id))
                    .map((x) => (
                      <option key={x.id} value={x.id}>
                        {x.name}
                      </option>
                    ))}
                </select>
                <button
                  className="btn btn-sm"
                  disabled={!mergeInto}
                  onClick={() => {
                    t.mergeMany(selTracks, Number(mergeInto));
                    setSelTracks(null);
                    setMergeInto("");
                  }}
                >
                  Merge
                </button>
                <span className="row" role="group" aria-label="Priority for the selected threads">
                  {(["now", "next", "later", "none"] as const).map((p) => (
                    <button key={p} className="btn btn-sm" disabled={selTracks.length === 0} onClick={() => t.setPriorityMany(selTracks, p)}>
                      {p === "none" ? "Not set" : p[0].toUpperCase() + p.slice(1)}
                    </button>
                  ))}
                </span>
              </div>
            )}
            {t.tracks.map((tr) => (
              <div key={tr.id} className={selTracks !== null ? "track-row selecting" : "track-row"}>
                {selTracks !== null && (
                  <input
                    type="checkbox"
                    className="track-select"
                    aria-label={`Select thread ${tr.name}`}
                    checked={selTracks.includes(tr.id)}
                    onChange={(e) => setSelTracks((cur) => (e.target.checked ? [...(cur ?? []), tr.id] : (cur ?? []).filter((x) => x !== tr.id)))}
                  />
                )}
                <button className={tr.id === t.selected ? "track-item active" : "track-item"} onClick={() => t.select(tr.id)}>
                  <strong>{tr.name}</strong>
                  <span className="muted small">
                    {tr.meetings} meeting{tr.meetings === 1 ? "" : "s"}
                    {tr.open_actions > 0 && ` · ${tr.open_actions} open`}
                  </span>
                  {tr.priority === "none" && sugg.items.some((x) => x.track_id === tr.id) && (
                    <span className="muted small" title="Only a suggestion, from your profile. Set the priority yourself to place it.">
                      Suggested Now: {sugg.items.find((x) => x.track_id === tr.id)!.reason}
                    </span>
                  )}
                </button>
                {selTracks === null && (
                  <select
                    className={`prio-select prio-${tr.priority}`}
                    aria-label={`Priority of ${tr.name}`}
                    title="Priority: Now, Next or Later. Only you change it."
                    value={tr.priority}
                    onChange={(e) => t.setPriority(tr.id, e.target.value as typeof tr.priority)}
                  >
                    <option value="none">No priority</option>
                    <option value="now">Now</option>
                    <option value="next">Next</option>
                    <option value="later">Later</option>
                  </select>
                )}
                {selTracks === null && <button className="btn btn-sm btn-danger-text track-row-remove" aria-label={`Remove thread ${tr.name}`} title="Remove this thread" onClick={() => setConfirmRemove({ id: tr.id, name: tr.name })}>
                  Remove
                </button>}
              </div>
            ))}
          </nav>

          {d && (
            <div className="track-page">
              <div className="track-title">
                {renaming === null ? (
                  <h3>{d.track.name}</h3>
                ) : (
                  <input
                    aria-label="Thread name"
                    value={renaming}
                    autoFocus
                    onChange={(e) => setRenaming(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        t.rename(d.track.id, renaming);
                        setRenaming(null);
                      }
                      if (e.key === "Escape") setRenaming(null);
                    }}
                  />
                )}
                <div className="row">
                  <button className="btn btn-sm" onClick={() => setRenaming(renaming === null ? d.track.name : null)}>
                    {renaming === null ? "Rename" : "Cancel"}
                  </button>
                  {d.track.name_source !== "user" && (
                    <button className="btn btn-sm" disabled={t.titling !== null} onClick={() => t.writeTitles([d.track.id])} title="Ask the notes model for a title of a few more words">
                      {t.titling ? "Writing…" : "Write a clearer title"}
                    </button>
                  )}
                  {t.tracks.length > 1 && (
                    <select
                      aria-label="Merge into another thread"
                      value=""
                      onChange={(e) => e.target.value && t.merge(d.track.id, Number(e.target.value))}
                    >
                      <option value="">Merge into…</option>
                      {t.tracks
                        .filter((x) => x.id !== d.track.id)
                        .map((x) => (
                          <option key={x.id} value={x.id}>
                            {x.name}
                          </option>
                        ))}
                    </select>
                  )}
                  <button
                    className="btn btn-sm"
                    disabled={picked.length === 0 || picked.length === d.segments.length}
                    onClick={() => setSplitName("")}
                    title="Tick some meetings below, then move them into a new thread"
                  >
                    Split ticked…
                  </button>
                  <button
                    className="btn btn-sm btn-danger-text"
                    onClick={() => setConfirmRemove({ id: d.track.id, name: d.track.name })}
                  >
                    Remove thread
                  </button>
                </div>
              </div>

              {splitName !== null && (
                <div className="confirm-bar" role="group" aria-label="Split into a new thread">
                  <input
                    aria-label="Name for the new thread"
                    placeholder="Name for the new thread"
                    value={splitName}
                    autoFocus
                    onChange={(e) => setSplitName(e.target.value)}
                    onKeyDown={(e) => e.key === "Escape" && setSplitName(null)}
                  />
                  <button
                    className="btn btn-sm"
                    disabled={!splitName.trim()}
                    onClick={() => {
                      t.split(d.track.id, picked, splitName);
                      setPicked([]);
                      setSplitName(null);
                    }}
                  >
                    Split
                  </button>
                  <button className="btn btn-sm" onClick={() => setSplitName(null)}>
                    Cancel
                  </button>
                </div>
              )}

              <div className="row" role="group" aria-label="Priority">
                <span className="muted small">Priority</span>
                {(["now", "next", "later", "none"] as const).map((p) => (
                  <button key={p} className={d.track.priority === p ? "btn btn-sm active" : "btn btn-sm"} aria-pressed={d.track.priority === p} onClick={() => t.setPriority(d.track.id, p)}>
                    {p === "none" ? "Not set" : p[0].toUpperCase() + p.slice(1)}
                  </button>
                ))}
              </div>

              {editDesc === null ? (
                <p className="track-desc">
                  {d.track.description ? <span>{d.track.description}</span> : <span className="muted">No description.</span>}{" "}
                  <button className="link-btn" onClick={() => setEditDesc(d.track.description)}>
                    {d.track.description ? "Edit description" : "Add a description"}
                  </button>
                </p>
              ) : (
                <div className="row">
                  <textarea aria-label="What this thread is about" rows={2} maxLength={600} value={editDesc} autoFocus onChange={(e) => setEditDesc(e.target.value)} />
                  <button
                    className="btn btn-sm"
                    onClick={() => {
                      t.setDescription(d.track.id, editDesc);
                      setEditDesc(null);
                    }}
                  >
                    Save
                  </button>
                  <button className="btn btn-sm" onClick={() => setEditDesc(null)}>
                    Cancel
                  </button>
                </div>
              )}

              <div className="row">
                <button
                  className="btn btn-sm"
                  disabled={gathered?.track === d.track.id && gathered.items === null}
                  onClick={() => {
                    setGathered({ track: d.track.id, items: null });
                    t.gather(d.track.id)
                      .then((items) => setGathered({ track: d.track.id, items }))
                      .catch((e) => {
                        setGathered(null);
                        notify("error", errorText(e));
                      });
                  }}
                  title="Look through all your meetings for parts that read like this thread. Nothing is added until you say so."
                >
                  {gathered?.track === d.track.id && gathered.items === null ? "Looking…" : "Find related meetings"}
                </button>
              </div>
              {gathered?.track === d.track.id && gathered.items !== null && (
                <section className="gathered" aria-label="Related meetings found">
                  <h4>Found in your meetings</h4>
                  {gathered.items.length === 0 && <p className="muted small">Nothing else looks related. A description of what the thread is about helps.</p>}
                  <ul>
                    {gathered.items.map((g) => {
                      const drop = () => setGathered((cur) => (cur && cur.items ? { ...cur, items: cur.items.filter((x) => x !== g) } : cur));
                      return (
                        <li key={`${g.meeting_id}-${g.start_ms}`}>
                          <strong>{g.meeting_title}</strong> <span className="muted small">{fmtWhen(g.meeting_at)}</span>{" "}
                          <span className={g.score >= 0.3 ? "chip chip-ok" : "chip"}>{g.score >= 0.3 ? "Likely" : "Possible"}</span>
                          {g.now_in && <span className="muted small"> · now in “{g.now_in}” (adding moves it)</span>}
                          <p className="excerpt">{g.excerpt.length > 240 ? g.excerpt.slice(0, 240) + "…" : g.excerpt}</p>
                          <div className="row">
                            <button className="btn btn-sm" onClick={() => (t.acceptGathered(d.track.id, g), drop())}>
                              Add to this thread
                            </button>
                            <button className="btn btn-sm" onClick={() => (t.rejectGathered(d.track.id, g), drop())}>
                              Not this thread
                            </button>
                            <button className="btn btn-sm" onClick={() => onOpenMeeting(g.meeting_id)}>
                              Open meeting
                            </button>
                          </div>
                        </li>
                      );
                    })}
                  </ul>
                </section>
              )}

              {d.track.status && (
                <>
                  <h4>Status</h4>
                  <dl className="track-status">
                    {d.track.status.split("\n").map((line, i) => {
                      const at = line.indexOf(": ");
                      return (
                        <div key={i}>
                          <dt>{line.slice(0, at)}</dt>
                          <dd>{line.slice(at + 2)}</dd>
                        </div>
                      );
                    })}
                  </dl>
                </>
              )}

              <h4>Where it stands</h4>
              <ul className="track-summary">
                {d.track.summary
                  .split("\n")
                  .filter(Boolean)
                  .map((line, i) => (
                    <li key={i}>{line.replace(/^-\s*/, "")}</li>
                  ))}
                {!d.track.summary && <li className="muted">Nothing written yet.</li>}
              </ul>

              <h4>Open actions</h4>
              {d.actions.length > 0 && (
                <div className="row">
                  <button className="btn btn-sm" aria-pressed={selActions !== null} onClick={() => setSelActions(selActions === null ? [] : null)}>
                    {selActions === null ? "Select actions" : "Done selecting"}
                  </button>
                  {selActions !== null && (
                    <>
                      <button className="btn btn-sm" onClick={() => setSelActions(selActions.length === d.actions.length ? [] : d.actions.map((a) => a.id))}>
                        {selActions.length === d.actions.length ? "Select none" : "Select all"}
                      </button>
                      <strong className="small">{selActions.length} selected</strong>
                      <button
                        className="btn btn-sm"
                        disabled={selActions.length === 0}
                        onClick={() => {
                          t.setActionsDone(selActions, true);
                          setSelActions(null);
                        }}
                      >
                        Mark done
                      </button>
                      <button
                        className="btn btn-sm btn-danger-text"
                        disabled={selActions.length === 0}
                        onClick={() => {
                          t.removeActions(selActions);
                          setSelActions(null);
                        }}
                      >
                        Remove
                      </button>
                    </>
                  )}
                </div>
              )}
              {d.actions.length === 0 && <p className="muted small">No action items filed here.</p>}
              <ul className="track-actions">
                {mineFirst(d.actions).map((a) => (
                  <li key={a.id} className={a.done ? "done" : ""}>
                    {selActions !== null && (
                      <input
                        type="checkbox"
                        aria-label={`Select action: ${a.text}`}
                        checked={selActions.includes(a.id)}
                        onChange={(e) => setSelActions((cur) => (e.target.checked ? [...(cur ?? []), a.id] : (cur ?? []).filter((x) => x !== a.id)))}
                      />
                    )}
                    {editing?.id === a.id ? (
                      <span className="row edit-action">
                        <input
                          aria-label="Action item text"
                          value={editing.text}
                          autoFocus
                          onChange={(e) => setEditing({ ...editing, text: e.target.value })}
                          onKeyDown={(e) => {
                            if (e.key === "Enter" && editing.text.trim()) {
                              t.editAction(a.id, editing.text, editing.owner, editing.due);
                              setEditing(null);
                            }
                            if (e.key === "Escape") setEditing(null);
                          }}
                        />
                        <input aria-label="Who it is for" placeholder="For (name)" size={12} value={editing.owner} onChange={(e) => setEditing({ ...editing, owner: e.target.value })} />
                        <input aria-label="Due date" type="date" value={editing.due} onChange={(e) => setEditing({ ...editing, due: e.target.value })} />
                        <button className="btn btn-sm" disabled={!editing.text.trim()} onClick={() => { t.editAction(a.id, editing.text, editing.owner, editing.due); setEditing(null); }}>
                          Save
                        </button>
                        <button className="btn btn-sm" onClick={() => setEditing(null)}>
                          Cancel
                        </button>
                      </span>
                    ) : (
                      <span className="row">
                        <label className="check">
                          <input type="checkbox" checked={a.done} onChange={(e) => t.setActionDone(a.id, e.target.checked)} />
                          {a.text}
                        </label>
                        <button className="btn btn-sm" aria-label={`Edit: ${a.text}`} onClick={() => setEditing({ id: a.id, text: a.text, owner: a.owner, due: a.due_at ? new Date(a.due_at * 1000).toISOString().slice(0, 10) : "" })}>
                          Edit
                        </button>
                        <button className="btn btn-sm btn-danger-text" aria-label={`Remove: ${a.text}`} title="Remove this action item (Undo is at the top)" onClick={() => t.removeAction(a.id)}>
                          Remove
                        </button>
                      </span>
                    )}
                    {(a.owner || a.asker || a.due_at) && (
                      <span className="muted small">
                        {a.owner === ME ? <strong>For you</strong> : a.owner && `For ${a.owner}`}
                        {a.owner && a.asker && " · "}
                        {a.asker === ME ? "Asked by you" : a.asker && `Asked by ${a.asker}`}
                        {(a.owner || a.asker) && a.due_at ? " · " : ""}
                        {a.due_at ? `Due ${new Date(a.due_at * 1000).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short", timeZone: "UTC" })}` : ""}
                      </span>
                    )}
                    {a.closed_hint && !a.done && (
                      <span className="chip chip-busy" title="A later meeting seems to say this is done. Tick it if so.">
                        {a.closed_hint}
                      </span>
                    )}
                  </li>
                ))}
              </ul>

              <h4>History</h4>
              <ul className="track-history">
                {d.segments.map((s) => (
                  <li key={s.id}>
                    <label className="check" title="Tick to move into a new thread (Split ticked…)">
                      <input type="checkbox" checked={picked.includes(s.id)} onChange={(e) => setPicked((p) => (e.target.checked ? [...p, s.id] : p.filter((x) => x !== s.id)))} />
                      <strong>{s.meeting_title}</strong> <span className="muted small">{fmtWhen(s.meeting_at)}</span>
                    </label>
                    <p className="excerpt">{s.excerpt.length > 240 ? s.excerpt.slice(0, 240) + "…" : s.excerpt}</p>
                    <div className="row">
                      <button className="link-btn inline" onClick={() => onOpenMeeting(s.meeting_id)}>
                        Open meeting
                      </button>
                      <button className="link-btn inline" onClick={() => t.reject(s.id)}>
                        Not this thread
                      </button>
                    </div>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
