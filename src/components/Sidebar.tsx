import Logo from "./Logo";
import { useEffect, useRef, useState } from "react";
import type { ListenState, Meeting, Track } from "../api";
import { useSearch } from "../hooks/useSearch";
import SearchResults from "./SearchResults";
import type { ModelsState } from "../hooks/useModels";
import { fmtDuration, fmtWhen } from "../lib/format";

interface Props {
  meetings: Meeting[];
  selectedId: number | null;
  recordingId: number | null;
  transcribingId: number | null;
  models: ModelsState;
  onSelect: (id: number) => void;
  onNewRecording: () => void;
  onNewNotes: () => void;
  onImport: () => void;
  onOpenSettings: () => void;
  onOpenTracks: (id?: number) => void;
  tracksOpen: boolean;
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

export default function Sidebar({ meetings, selectedId, recordingId, transcribingId, models, onSelect, onNewRecording, onNewNotes, onImport, onOpenSettings, onOpenTracks, tracksOpen, tracks, listenMode, hidden }: Props) {
  const status = modelStatus(models);
  const [query, setQuery] = useState("");
  const search = useSearch(query);
  const searchRef = useRef<HTMLInputElement>(null);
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
        <button className="link-btn" onClick={onNewNotes}>
          or a meeting for notes only
        </button>
        <button className="link-btn" onClick={onImport}>
          or import an audio file
        </button>
        {listenMode !== "off" && (
          <div className="listen-status" role="status">
            <span className={listenMode === "paused" ? "dot dot-off" : "dot dot-ok"} aria-hidden />
            {listenMode === "paused" ? "Listening paused" : listenMode === "recording" ? "Listening: a meeting is on" : "Listening for meetings"}
          </div>
        )}
        <nav className="side-nav" aria-label="Sections">
          <button className={!tracksOpen ? "nav-item active" : "nav-item"} aria-current={!tracksOpen ? "page" : undefined} onClick={() => onSelect(-1)}>
            <span className="nav-label">Meetings</span>
            <span className="nav-count">{meetings.length}</span>
          </button>
          <button className={tracksOpen ? "nav-item active" : "nav-item"} aria-current={tracksOpen ? "page" : undefined} onClick={() => onOpenTracks()} title="Threads of work that come back across meetings">
            <span className="nav-label">Tracks</span>
            <span className="nav-count">{openActions > 0 ? `${openActions} open` : tracks.length}</span>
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
        <div className="side-heading">{query.trim() ? "Search results" : "Recent meetings"}</div>
      </div>

      <nav className="meeting-list" aria-label={query.trim() ? "Search results" : "Meetings"}>
        {query.trim() !== "" && (
          <SearchResults query={query} results={search.results} error={search.error} selectedId={selectedId} onSelect={onSelect} />
        )}
        {query.trim() === "" && meetings.length === 0 && <p className="muted pad">No meetings yet.</p>}
        {query.trim() === "" && meetings.map((m) => (
          <button
            key={m.id}
            className={m.id === selectedId ? "item active" : "item"}
            aria-current={m.id === selectedId ? "true" : undefined}
            onClick={() => onSelect(m.id)}
          >
            <span className="item-title">{m.title}</span>
            <span className="item-meta">
              {fmtWhen(m.created_at)}
              {m.duration_ms > 0 && <> · {fmtDuration(m.duration_ms)}</>}
              {statusChip(m, recordingId, transcribingId)}
            </span>
          </button>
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
