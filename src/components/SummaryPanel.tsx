import { useEffect, useState } from "react";
import { api, Meeting, SummaryStatus } from "../api";
import type { Notify } from "../hooks/useToasts";
import { errorText } from "../lib/format";

interface Props {
  meeting: Meeting;
  assistReady: boolean;
  notify: Notify;
  onChange: () => void;
  onOpenSettings: () => void;
  /** Changes when a speaker is named or renamed, so the notes are checked again. */
  namesKey?: string;
}

/** The notes are stored as small Markdown: "## Heading", "- item" and plain paragraphs. */
function Notes({ text }: { text: string }) {
  const blocks: JSX.Element[] = [];
  let items: string[] = [];
  const flush = () => {
    if (items.length) blocks.push(<ul key={`l${blocks.length}`}>{items.map((t, i) => <li key={i}>{t}</li>)}</ul>);
    items = [];
  };
  for (const line of text.split("\n")) {
    if (line.startsWith("- ")) items.push(line.slice(2));
    else {
      flush();
      if (line.startsWith("## ")) blocks.push(<h3 key={`h${blocks.length}`}>{line.slice(3)}</h3>);
      else if (line.trim()) blocks.push(<p key={`p${blocks.length}`}>{line}</p>);
    }
  }
  flush();
  return <div className="notes-body">{blocks}</div>;
}

/** Where the notes were written: on this device, or by an online model (the text was sent there). */
function writtenBy(model: string): string {
  if (!model) return "";
  if (model === "chat") return "Saved from a Chat answer";
  if (model.startsWith("online:")) return `Written online by ${model.slice(7)} (the transcript text was sent to that provider)`;
  return `Written on this device by ${model}`;
}

/** Meeting notes (summary, decisions, action items), written after a meeting by the on-device model or, if chosen, an online one. */
export default function SummaryPanel({ meeting, assistReady, notify, onChange, onOpenSettings, namesKey }: Props) {
  // Speakers named after the notes were written: the notes still say "Speaker 2". Never rewritten silently.
  const [oldNames, setOldNames] = useState<string[]>([]);
  useEffect(() => {
    let live = true;
    api
      .notesOldNames(meeting.id)
      .then((l) => live && setOldNames(l))
      .catch(() => live && setOldNames([]));
    return () => {
      live = false;
    };
  }, [meeting.id, meeting.summary, namesKey]);
  // Sound the phone sent late that was put into this meeting after the notes were written (seconds; 0 = none or seen).
  const [addedSecs, setAddedSecs] = useState(0);
  useEffect(() => {
    let live = true;
    api
      .phoneAddedSecs(meeting.id)
      .then((n) => live && setAddedSecs(n))
      .catch(() => live && setAddedSecs(0));
    return () => {
      live = false;
    };
  }, [meeting.id, meeting.summary]);
  // null: nothing is being written for this meeting. Otherwise where the notes are in the background job.
  const [progress, setProgress] = useState<(SummaryStatus & { done: number; total: number }) | null>(null);

  useEffect(() => {
    setProgress(null);
    api
      .summaryStatus(meeting.id)
      .then((s) => s.state !== "idle" && setProgress({ ...s, done: 0, total: 1 }))
      .catch(() => {});
    const un = api.onSummary((e) => {
      if (e.meeting_id !== meeting.id) return;
      if (e.state === "finished") {
        setProgress(null);
        if (e.error) notify("error", e.error);
        onChange();
        return;
      }
      setProgress({ state: e.state, position: e.position, paused_for: e.paused_for, done: e.done, total: e.total });
    });
    return () => {
      un.then((f) => f());
    };
  }, [meeting.id, notify, onChange]);

  const hasTranscript = meeting.transcript_model !== "";

  async function seenAdded() {
    setAddedSecs(0);
    await api.phoneAddedClear(meeting.id).catch(() => {});
  }

  async function run() {
    if (addedSecs > 0) void seenAdded(); // the notes are being written again from the whole transcript
    setProgress({ state: "queued", position: 0, paused_for: null, done: 0, total: 1 });
    try {
      await api.summarizeMeeting(meeting.id); // joins the line; progress comes as events
    } catch (e) {
      setProgress(null);
      notify("error", errorText(e));
    }
  }

  async function remove() {
    try {
      await api.clearSummary(meeting.id);
      onChange();
    } catch (e) {
      notify("error", errorText(e));
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(meeting.summary);
      notify("info", "Notes copied");
    } catch {
      notify("error", "Could not copy to the clipboard");
    }
  }

  if (progress) {
    const waiting = progress.state === "queued";
    const paused = progress.state === "paused";
    return (
      <section className="notes">
        <div className="row progress-row">
          {waiting ? <progress aria-label="Waiting for its turn" /> : <progress value={progress.done} max={Math.max(progress.total, 1)} aria-label="Writing notes" />}
          <span className="muted">
            {waiting
              ? progress.position > 0
                ? `Waiting for its turn: ${progress.position} ahead of this one. It starts by itself.`
                : "Starting…"
              : paused
                ? progress.paused_for === "recording"
                  ? "Paused while you record, so live transcription keeps up. It carries on by itself afterwards."
                  : "Paused while a hint is written. It carries on by itself."
                : `Writing notes… ${progress.total > 1 ? `step ${Math.min(progress.done + 1, progress.total)} of ${progress.total}` : ""}`}
          </span>
          <button className="btn btn-sm" onClick={() => api.cancelSummary(meeting.id)}>
            Cancel
          </button>
        </div>
        {meeting.summary && <Notes text={meeting.summary} />}
      </section>
    );
  }

  if (!meeting.summary) {
    return (
      <section className="notes notes-empty">
        <p className="muted">
          {!hasTranscript
            ? "There is no transcript yet, so there are no notes."
            : assistReady
              ? "No notes yet. The on-device model writes a summary, decisions and action items."
              : "Notes are written by the on-device model."}
        </p>
        {hasTranscript &&
          (assistReady ? (
            <button className="btn btn-hint" onClick={run}>
              ✦ Write meeting notes
            </button>
          ) : (
            <button className="btn" onClick={onOpenSettings}>
              Set up the model in Settings
            </button>
          ))}
      </section>
    );
  }

  return (
    <section className="notes">
      <div className="notes-bar">
        <small className="muted">{writtenBy(meeting.summary_model)}</small>
        <div className="row">
          <button className="btn btn-sm" onClick={copy}>
            Copy
          </button>
          <button className="btn btn-sm" onClick={run} disabled={!assistReady} title="Write the notes again from the current transcript">
            Regenerate
          </button>
          <button className="btn btn-sm btn-ghost-danger" onClick={remove}>
            Remove
          </button>
        </div>
      </div>
      {oldNames.length > 0 && (
        <div className="row notes-stale" role="status">
          <span>
            You named {oldNames.length === 1 ? "a speaker" : "speakers"} after these notes were written, so they still say {oldNames.join(", ")}. Writing them again uses the names (any edits you made to the notes are replaced).
          </span>
          <button className="btn btn-sm btn-hint" onClick={run} disabled={!assistReady} title={assistReady ? "Write the notes again from the transcript" : "Needs a notes model (Settings)"}>
            Write again
          </button>
        </div>
      )}
      {addedSecs > 0 && (
        <div className="row notes-stale" role="status">
          <span>
            {addedSecs < 90 ? `${addedSecs} seconds` : `${Math.round(addedSecs / 60)} minutes`} of sound from your phone reached the laptop late and{" "}
            {addedSecs < 90 ? "was" : "were"} added to this meeting, so the notes may not cover {addedSecs < 90 ? "it" : "them"}. Writing them again uses the whole transcript (any edits you made to the notes are replaced).
          </span>
          <button className="btn btn-sm btn-hint" onClick={run} disabled={!assistReady} title={assistReady ? "Write the notes again from the transcript" : "Needs a notes model (Settings)"}>
            Write again
          </button>
          <button className="btn btn-sm" onClick={seenAdded}>
            Dismiss
          </button>
        </div>
      )}
      <Notes text={meeting.summary} />
    </section>
  );
}
