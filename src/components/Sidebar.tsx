import Logo from "./Logo";
import { useEffect, useRef, useState } from "react";
import type { ListenState, Meeting, Track } from "../api";
import type { Notify } from "../hooks/useToasts";
import { useSearch } from "../hooks/useSearch";
import SearchResults from "./SearchResults";
import type { ModelsState } from "../hooks/useModels";
import { api, MeetingFacets } from "../api";
import { errorText, fmtDuration, fmtWhen } from "../lib/format";
import { groupMeetings, GroupBy, GROUP_OPTIONS, MeetingGroup, STARTER_CATEGORIES } from "../lib/groupMeetings";
import CategorySuggestions from "./CategorySuggestions";

interface Props {
  meetings: Meeting[];
  selectedId: number | null;
  recordingId: number | null;
  transcribingId: number | null;
  models: ModelsState;
  onSelect: (id: number) => void;
  /** Delete these meetings (the app confirms first, here). */
  onDeleteMany: (ids: number[]) => Promise<void>;
  /** Stars, categories or labels changed; read the meetings again. */
  onChanged: () => void;
  notify: Notify;
  onNewRecording: () => void;
  onNewNotes: () => void;
  onImport: () => void;
  onOpenSettings: () => void;
  onOpenTracks: (id?: number) => void;
  tracksOpen: boolean;
  onOpenChat: () => void;
  chatOpen: boolean;
  onOpenSpeakers: () => void;
  speakersOpen: boolean;
  tracks: Track[];
  listenMode: ListenState["mode"];
  hidden: boolean; // on narrow screens only one pane shows at a time
}

function statusChip(m: Meeting, recordingId: number | null, transcribingId: number | null) {
  if (m.id === recordingId) return <span className="chip chip-rec">● Recording</span>;
  if (m.id === transcribingId) return <span className="chip chip-busy">Transcribing…</span>;
  if (m.status === "recovered") return <span className="chip chip-warn">Interrupted</span>;
  return null;
}

/** One line about the models: ready, loading, or what is missing. */
function modelStatus(ms: ModelsState): { dot: string; text: string } {
  if (!ms.speechInstalled) return { dot: "dot-bad", text: "Download a speech model to start" };
  const loading = ms.models.some((m) => m.installed && ["loading", "warming"].includes(ms.runtime[m.id]?.state ?? ""));
  if (loading) return { dot: "dot-busy", text: "Loading models…" };
  const failed = ms.models.some((m) => ms.runtime[m.id]?.state === "failed");
  if (failed) return { dot: "dot-bad", text: "A model could not load" };
  if (!ms.assistInstalled) return { dot: "dot-off", text: "Hints and notes: not set up" };
  return { dot: "dot-ok", text: "Models ready" };
}

export default function Sidebar({ meetings, selectedId, recordingId, transcribingId, models, onSelect, onDeleteMany, onChanged, notify, onNewRecording, onNewNotes, onImport, onOpenSettings, onOpenTracks, tracksOpen, onOpenChat, chatOpen, onOpenSpeakers, speakersOpen, tracks, listenMode, hidden }: Props) {
  const status = modelStatus(models);
  const [query, setQuery] = useState("");
  const search = useSearch(query);
  const searchRef = useRef<HTMLInputElement>(null);
  const [picking, setPicking] = useState(false);
  const [picked, setPicked] = useState<number[]>([]);
  const [confirming, setConfirming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  // the meeting being recorded or transcribed cannot be deleted
  const busyId = (id: number) => id === recordingId || id === transcribingId;
  // How the list is shown (remembered): sections by date by default; any of date, category, label, track, speaker, starred, or none,
  // and optionally split again by a second choice.
  const readBy = (k: string, def: GroupBy): GroupBy => {
    try {
      const v = localStorage.getItem(k);
      return GROUP_OPTIONS.some((o) => o.value === v) ? (v as GroupBy) : def;
    } catch {
      return def;
    }
  };
  const [groupBy, setGroupByRaw] = useState<GroupBy>(() => readBy("meetesh.groupBy", "date"));
  const [thenBy, setThenByRaw] = useState<GroupBy>(() => readBy("meetesh.thenBy", "none"));
  const remember = (k: string, g: GroupBy) => {
    try {
      localStorage.setItem(k, g);
    } catch {
      /* not remembered */
    }
  };
  const setGroupBy = (g: GroupBy) => {
    setGroupByRaw(g);
    remember("meetesh.groupBy", g);
    if (thenBy === g) {
      setThenByRaw("none");
      remember("meetesh.thenBy", "none");
    }
  };
  const setThenBy = (g: GroupBy) => {
    setThenByRaw(g);
    remember("meetesh.thenBy", g);
  };
  // Tracks and named speakers of each meeting, read only when the list is grouped by them.
  const [facets, setFacets] = useState<Map<number, MeetingFacets>>(new Map());
  const needFacets = [groupBy, thenBy].some((g) => g === "track" || g === "speaker");
  useEffect(() => {
    if (!needFacets) return;
    api
      .meetingFacets()
      .then((f) => setFacets(new Map(f.map((x) => [x.meeting_id, x]))))
      .catch(() => setFacets(new Map()));
  }, [needFacets, meetings]);
  const [suggesting, setSuggesting] = useState(false);
  const [closed, setClosed] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem("meetesh.groupsClosed") ?? "[]");
    } catch {
      return [];
    }
  });
  const toggleGroup = (key: string) =>
    setClosed((cur) => {
      const next = cur.includes(key) ? cur.filter((k) => k !== key) : [...cur, key];
      try {
        localStorage.setItem("meetesh.groupsClosed", JSON.stringify(next));
      } catch {
        /* not remembered */
      }
      return next;
    });
  const [onlyStarred, setOnlyStarred] = useState(false);
  const [onlyCategory, setOnlyCategory] = useState("");
  const [onlyLabel, setOnlyLabel] = useState("");
  const allLabels = Array.from(new Set(meetings.flatMap((m) => m.labels))).sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
  const allCategories = Array.from(new Set([...STARTER_CATEGORIES, ...meetings.map((m) => m.category).filter(Boolean)]));
  const shown = meetings.filter((m) => (!onlyStarred || m.starred) && (!onlyCategory || m.category === onlyCategory) && (!onlyLabel || m.labels.includes(onlyLabel)));
  const groups = groupMeetings(shown, groupBy, Date.now(), facets, thenBy);
  // What the list is narrowed to, in words; shown while the controls are folded away, so a short list is never a mystery.
  const filters = [onlyStarred ? "Starred" : "", onlyCategory, onlyLabel].filter(Boolean);
  const [controlsOpen, setControlsOpen] = useState(false);
  const showAll = () => {
    setOnlyStarred(false);
    setOnlyCategory("");
    setOnlyLabel("");
  };
  const [bulkLabel, setBulkLabel] = useState("");
  async function tagMany(f: () => Promise<unknown>) {
    try {
      await f();
      onChanged();
    } catch (e) {
      notify("error", errorText(e));
    }
  }
  const openActions = tracks.reduce((n, t) => n + t.open_actions, 0);
  // The ones the person marked: Now first, then Next (the app never marks any by itself).
  const focus = tracks.filter((t) => t.priority === "now" || t.priority === "next").sort((a, b) => (a.priority === b.priority ? 0 : a.priority === "now" ? -1 : 1));

  // Ctrl/Cmd+K jumps to the search box.
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const renderItem = (m: Meeting) => (
                <div key={m.id} className={picking ? "item-row picking" : "item-row"}>
                  {picking && (
                    <input
                      type="checkbox"
                      className="item-select"
                      aria-label={`Select meeting ${m.title}`}
                      disabled={busyId(m.id)}
                      checked={picked.includes(m.id)}
                      onChange={(e) => setPicked((cur) => (e.target.checked ? [...cur, m.id] : cur.filter((x) => x !== m.id)))}
                    />
                  )}
                  <button
                    className={m.id === selectedId ? "item active" : "item"}
                    aria-current={m.id === selectedId ? "true" : undefined}
                    onClick={() => (picking && !busyId(m.id) ? setPicked((cur) => (cur.includes(m.id) ? cur.filter((x) => x !== m.id) : [...cur, m.id])) : onSelect(m.id))}
                  >
                    <span className="item-title">
                      {m.starred && <span className="item-star" aria-label="Starred">★ </span>}
                      {m.title}
                    </span>
                    <span className="item-meta">
                      {fmtWhen(m.created_at)}
                      {m.category && <span className="chip chip-cat">{m.category}</span>}
                      {m.duration_ms > 0 && <> · {fmtDuration(m.duration_ms)}</>}
                      {statusChip(m, recordingId, transcribingId)}
                    </span>
                  </button>
                </div>
  );

  return (
    <aside className={hidden ? "sidebar hide-on-mobile" : "sidebar"}>
      <div className="sidebar-top">
        <div className="brand-row">
          <h1 className="brand">
            <Logo size={20} /> Meetesh
          </h1>
          <button className="icon-btn" onClick={onOpenSettings} aria-label="Settings" title="Settings (Ctrl/Cmd+,)">
            ⚙
          </button>
        </div>
        <div className="search">
          <input
            ref={searchRef}
            type="search"
            placeholder="Search everything (Ctrl/Cmd+K)"
            aria-label="Search meetings"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") setQuery("");
            }}
          />
        </div>
        {recordingId !== null ? (
          <button className="btn btn-recording btn-block" onClick={() => onSelect(recordingId)} title="Go to the meeting being recorded">
            ● Recording now
          </button>
        ) : (
          <button className="btn btn-primary btn-block" onClick={onNewRecording} title="Start a new recording (Ctrl/Cmd+N)">
            ● New recording
          </button>
        )}
        <div className="new-other">
          <button className="link-btn" onClick={onNewNotes} title="A meeting for notes only, without recording">
            Notes only
          </button>
          <button className="link-btn" onClick={onImport}>
            Import an audio file
          </button>
        </div>
        {listenMode !== "off" && (
          <div className="listen-status" role="status">
            <span className={listenMode === "paused" ? "dot dot-off" : "dot dot-ok"} aria-hidden />
            {listenMode === "paused" ? "Listening paused" : listenMode === "recording" ? "Listening: a meeting is on" : "Listening for meetings"}
          </div>
        )}
        <nav className="side-nav" aria-label="Sections">
          <button className={!tracksOpen && !chatOpen && !speakersOpen ? "nav-item active" : "nav-item"} aria-current={!tracksOpen && !chatOpen && !speakersOpen ? "page" : undefined} onClick={() => onSelect(-1)}>
            <span className="nav-label">Meetings</span>
            <span className="nav-count">{meetings.length}</span>
          </button>
          <button className={tracksOpen ? "nav-item active" : "nav-item"} aria-current={tracksOpen ? "page" : undefined} onClick={() => onOpenTracks()} title="Threads of work that come back across meetings">
            <span className="nav-label">Threads</span>
            <span className="nav-count">{openActions > 0 ? `${openActions} open` : tracks.length}</span>
          </button>
          <button className={chatOpen ? "nav-item active" : "nav-item"} aria-current={chatOpen ? "page" : undefined} onClick={onOpenChat} title="Ask questions about your meetings">
            <span className="nav-label">Chat</span>
          </button>
          <button className={speakersOpen ? "nav-item active" : "nav-item"} aria-current={speakersOpen ? "page" : undefined} onClick={onOpenSpeakers} title="Everyone you have named, and the meetings they were in">
            <span className="nav-label">Speakers</span>
          </button>
        </nav>
        {focus.length > 0 && (
          <div className="side-group">
            <div className="side-heading">Now and next</div>
            {focus.map((t) => (
              <button key={t.id} className="nav-item sub" onClick={() => onOpenTracks(t.id)} title={t.priority === "now" ? "Now" : "Next"}>
                <span className={t.priority === "now" ? "pin pin-now" : "pin pin-next"} aria-hidden />
                <span className="nav-label">{t.name}</span>
                {t.open_actions > 0 && <span className="nav-count">{t.open_actions}</span>}
              </button>
            ))}
          </div>
        )}
        <div className="side-heading row">
          <span>{query.trim() ? "Search results" : "Recent meetings"}</span>
          {query.trim() === "" && meetings.length > 0 && (
            <span className="list-buttons">
              <button
                className="btn btn-sm"
                aria-expanded={controlsOpen}
                aria-controls="list-controls"
                title="Group the list, or show only some meetings"
                onClick={() => setControlsOpen(!controlsOpen)}
              >
                Filter{filters.length > 0 && ` · ${filters.length}`}
              </button>
              <button
                className="btn btn-sm"
                aria-pressed={picking}
                onClick={() => {
                  setPicking(!picking);
                  setPicked([]);
                  setConfirming(false);
                }}
              >
                {picking ? "Done" : "Select"}
              </button>
            </span>
          )}
        </div>
        {query.trim() === "" && meetings.length > 0 && !controlsOpen && filters.length > 0 && (
          <div className="filter-summary">
            <span>Only {filters.join(", ")}</span>
            <button className="btn btn-sm" onClick={showAll}>
              Show all
            </button>
          </div>
        )}
        {picking && (
          <div className="bulk-bar" role="group" aria-label="Changes for the selected meetings">
            <strong>{picked.length} selected</strong>
            <button
              className="btn btn-sm"
              onClick={() => {
                const all = shown.filter((m) => !busyId(m.id)).map((m) => m.id);
                setPicked(picked.length === all.length ? [] : all);
              }}
            >
              {picked.length > 0 && picked.length === shown.filter((m) => !busyId(m.id)).length ? "Select none" : "Select all"}
            </button>
            <button className="btn btn-sm" disabled={picked.length === 0} onClick={() => tagMany(() => api.meetingsSetStarred(picked, true))}>
              ★ Star
            </button>
            <button className="btn btn-sm" disabled={picked.length === 0} onClick={() => tagMany(() => api.meetingsSetStarred(picked, false))}>
              Unstar
            </button>
            <select
              aria-label="Set category for the selected meetings"
              value=""
              disabled={picked.length === 0}
              onChange={(e) => e.target.value !== "" && tagMany(() => api.meetingsSetCategory(picked, e.target.value === "\u0000none" ? "" : e.target.value))}
            >
              <option value="">Category…</option>
              <option value={"\u0000none"}>No category</option>
              {allCategories.map((c) => (
                <option key={c} value={c}>
                  {c}
                </option>
              ))}
            </select>
            <input
              aria-label="Add a label to the selected meetings"
              placeholder="Add label + Enter"
              value={bulkLabel}
              disabled={picked.length === 0}
              maxLength={40}
              onChange={(e) => setBulkLabel(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && bulkLabel.trim()) {
                  tagMany(() => api.meetingsAddLabel(picked, bulkLabel));
                  setBulkLabel("");
                }
              }}
            />
            <button className="btn btn-sm btn-danger-text" disabled={picked.length === 0} onClick={() => setConfirming(true)}>
              Delete…
            </button>
          </div>
        )}
        {picking && confirming && (
          <div className="confirm-bar" role="alert">
            <span>
              Delete {picked.length} meeting{picked.length === 1 ? "" : "s"} and their audio? This cannot be undone.
            </span>
            <button
              className="btn btn-sm btn-danger"
              disabled={deleting}
              onClick={async () => {
                setDeleting(true);
                try {
                  await onDeleteMany(picked);
                  setPicked([]);
                  setPicking(false);
                  setConfirming(false);
                } catch {
                  /* the app already showed the error; keep the selection */
                } finally {
                  setDeleting(false);
                }
              }}
            >
              Delete {picked.length}
            </button>
            <button className="btn btn-sm" onClick={() => setConfirming(false)}>
              Cancel
            </button>
          </div>
        )}
      </div>

      <nav className="meeting-list" aria-label={query.trim() ? "Search results" : "Meetings"}>
        {query.trim() === "" && meetings.length > 0 && controlsOpen && (
          <div id="list-controls" className="list-controls row" role="group" aria-label="Show meetings">
            <select aria-label="Group meetings by" value={groupBy} onChange={(e) => setGroupBy(e.target.value as GroupBy)}>
              {GROUP_OPTIONS.map((o) => (
                <option key={o.value} value={o.value}>
                  {o.value === "none" ? "No groups" : `Group: ${o.label}`}
                </option>
              ))}
            </select>
            {groupBy !== "none" && (
              <select aria-label="Then group by" value={thenBy} onChange={(e) => setThenBy(e.target.value as GroupBy)}>
                <option value="none">Then: nothing</option>
                {GROUP_OPTIONS.filter((o) => o.value !== "none" && o.value !== groupBy).map((o) => (
                  <option key={o.value} value={o.value}>
                    Then: {o.label}
                  </option>
                ))}
              </select>
            )}
            <button className="btn btn-sm" aria-pressed={onlyStarred} title="Only starred meetings" onClick={() => setOnlyStarred(!onlyStarred)}>
              {onlyStarred ? "★" : "☆"} Starred
            </button>
            <select aria-label="Only this category" value={onlyCategory} onChange={(e) => setOnlyCategory(e.target.value)}>
              <option value="">Any category</option>
              {allCategories.map((c) => (
                <option key={c} value={c}>
                  {c}
                </option>
              ))}
            </select>
            {meetings.some((m) => !m.category) && (
              <button className="btn btn-sm" onClick={() => setSuggesting((v) => !v)} aria-pressed={suggesting} title="Guess a category for meetings that have none, from the title and the first minutes. You choose which to keep.">
                Suggest categories
              </button>
            )}
            {allLabels.length > 0 && (
              <select aria-label="Only this label" value={onlyLabel} onChange={(e) => setOnlyLabel(e.target.value)}>
                <option value="">Any label</option>
                {allLabels.map((l) => (
                  <option key={l} value={l}>
                    {l}
                  </option>
                ))}
              </select>
            )}
          </div>
        )}
        {suggesting && query.trim() === "" && <CategorySuggestions notify={notify} onClose={() => setSuggesting(false)} onApplied={onChanged} />}
        {query.trim() !== "" && (
          <SearchResults query={query} results={search.results} error={search.error} selectedId={selectedId} onSelect={onSelect} />
        )}
        {query.trim() === "" && meetings.length === 0 && <p className="muted pad">No meetings yet.</p>}
        {query.trim() === "" && meetings.length > 0 && shown.length === 0 && (
          <p className="muted pad">
            No meeting matches.{" "}
            {(controlsOpen || filters.length === 0) && (
              <button className="btn btn-sm" onClick={showAll}>
                Show all
              </button>
            )}
          </p>
        )}
        {query.trim() === "" &&
          groups.map((g) => (
            <section key={g.key} className="meeting-group" aria-label={g.label || "Meetings"}>
              {g.label !== "" && (
                <button className="group-head" aria-expanded={!closed.includes(g.key)} onClick={() => toggleGroup(g.key)}>
                  <span aria-hidden>{closed.includes(g.key) ? "▸" : "▾"}</span> {g.label} <span className="muted small">{g.items.length}</span>
                </button>
              )}
              {(g.label === "" || !closed.includes(g.key)) &&
                (g.sub
                  ? g.sub.map((sg) => (
                      <div key={sg.key} className="sub-group">
                        <button className="group-head sub" aria-expanded={!closed.includes(sg.key)} onClick={() => toggleGroup(sg.key)}>
                          <span aria-hidden>{closed.includes(sg.key) ? "▸" : "▾"}</span> {sg.label} <span className="muted small">{sg.items.length}</span>
                        </button>
                        {!closed.includes(sg.key) && sg.items.map(renderItem)}
                      </div>
                    ))
                  : g.items.map(renderItem))}
            </section>
          ))}
      </nav>

      <div className="sidebar-privacy">Your audio stays on this computer</div>
      <button className="sidebar-status" onClick={onOpenSettings} title="Open Settings">
        <span className={`dot ${status.dot}`} aria-hidden />
        <span>{status.text}</span>
      </button>
    </aside>
  );
}
