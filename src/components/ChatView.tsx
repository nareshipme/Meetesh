import { useEffect, useRef, useState } from "react";
import type { ChatAction, ChatFormat, ChatProposal, ChatSource } from "../api";
import { api } from "../api";
import ChatText from "./ChatText";
import { errorText } from "../lib/format";
import type { Notify } from "../hooks/useToasts";
import { useChat } from "../hooks/useChat";
import { fmtDuration } from "../lib/format";

interface Props {
  notify: Notify;
  /** Open the meeting a source came from. */
  onOpenMeeting: (id: number) => void;
  onBack: () => void;
  /** A meeting is being recorded right now: its latest lines can be asked about. */
  recording: boolean;
}

const FORMATS: { value: ChatFormat; label: string }[] = [
  { value: "answer", label: "Answer" },
  { value: "bullets", label: "Bullet list" },
  { value: "table", label: "Table" },
  { value: "email", label: "Email draft" },
  { value: "status", label: "Status report" },
  { value: "summary", label: "Summary" },
];

const EXAMPLES = ["What did we decide about pricing?", "What is open with Acme?", "When is the launch date?"];

/** Source chips: the places an answer is based on. Cited ones are marked; click opens that meeting. */
function Sources({ sources, onOpen }: { sources: ChatSource[]; onOpen: (id: number) => void }) {
  if (sources.length === 0) return null;
  return (
    <ul className="chat-sources" aria-label="Where this came from">
      {sources.map((s, i) => (
        <li key={i}>
          <button
            className={s.cited ? "chip chip-cited" : "chip"}
            disabled={s.meeting_id === null}
            onClick={() => s.meeting_id !== null && onOpen(s.meeting_id)}
            title={s.excerpt}
          >
            <span className="chip-n">{i + 1}</span> {s.title}
            <span className="muted"> · {s.day}{s.start_ms != null ? ` · ${fmtDuration(s.start_ms)}` : ""}</span>
          </button>
        </li>
      ))}
    </ul>
  );
}

/** Talk to Meetesh about your meetings, finished or being recorded. The conversation is saved on this computer. */
export default function ChatView({ notify, onOpenMeeting, onBack, recording }: Props) {
  const c = useChat(notify);
  const [text, setText] = useState("");
  const [confirmClear, setConfirmClear] = useState(false);
  const [format, setFormat] = useState<ChatFormat>("answer");
  const endRef = useRef<HTMLDivElement>(null);
  // A change Chat understood from what was typed: shown with what it will change, written only after "Do it".
  const [proposal, setProposal] = useState<{ request: string; p: ChatProposal } | null>(null);
  // What was done last, with the way to take it back.
  const [done, setDone] = useState<{ text: string; undo: ChatAction | null } | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    endRef.current?.scrollIntoView?.({ block: "end" });
  }, [c.messages.length, c.draft]);

  const copy = (t: string) => {
    navigator.clipboard
      ?.writeText(t)
      .then(() => notify("info", "Copied"))
      .catch(() => notify("error", "Could not copy"));
  };
  // The question an answer belongs to is the message before it.
  const saveNote = async (id: number, t: string) => {
    const i = c.messages.findIndex((x) => x.id === id);
    const q = [...c.messages.slice(0, i)].reverse().find((x) => x.role === "user")?.text ?? "";
    try {
      const m = await api.chatSaveNote(q, t);
      notify("info", `Saved as the note "${m.title}"`);
    } catch (e) {
      notify("error", errorText(e));
    }
  };

  const submit = async () => {
    const q = text;
    if (!q.trim() || c.busy) return;
    setProblem(null);
    setDone(null);
    // A request to change something is read without the model, shown, and only done after the person says so.
    try {
      const r = await api.chatPropose(q);
      if (r.result === "proposal") {
        setProposal({ request: q, p: r.proposal });
        setText("");
        return;
      }
      if (r.result === "unclear") {
        setProblem(r.message);
        return;
      }
    } catch (e) {
      notify("error", errorText(e));
      return;
    }
    setProposal(null);
    if (await c.send(q, format)) setText("");
  };

  const confirmProposal = async () => {
    if (!proposal) return;
    try {
      const undo = await api.chatApply(proposal.p.action);
      setDone({ text: proposal.p.summary, undo });
      setProposal(null);
    } catch (e) {
      setProblem(errorText(e));
      setProposal(null);
    }
  };
  const undoLast = async () => {
    if (!done?.undo) return;
    try {
      await api.chatApply(done.undo);
      notify("info", "Undone");
      setDone(null);
    } catch (e) {
      notify("error", errorText(e));
    }
  };

  return (
    <section className="chat" aria-label="Chat with Meetesh">
      <div className="tracks-head">
        <button className="btn btn-sm back" onClick={onBack}>← Back</button>
        <h2>Chat with Meetesh</h2>
        {c.messages.length > 0 &&
          (confirmClear ? (
            <span className="confirm-bar">
              Forget this whole conversation?
              <button className="btn btn-sm btn-danger" onClick={() => { c.clear(); setConfirmClear(false); }}>Forget it</button>
              <button className="btn btn-sm" onClick={() => setConfirmClear(false)}>Keep it</button>
            </span>
          ) : (
            <button className="btn btn-sm" onClick={() => setConfirmClear(true)} disabled={c.busy}>Clear</button>
          ))}
      </div>
      <p className="muted chat-note">
        Answers come only from your meetings{recording ? ", including the one being recorded now" : ""}, and show where they came from.
        It searches by words, so ask with the words the meeting used.
      </p>

      <div className="chat-log" role="log" aria-live="polite">
        {c.loaded && c.messages.length === 0 && !c.busy && (
          <div className="chat-empty">
            <p>Ask about any of your meetings. For example:</p>
            <ul>
              {EXAMPLES.map((e) => (
                <li key={e}><button className="link" onClick={() => setText(e)}>{e}</button></li>
              ))}
              {recording && <li><button className="link" onClick={() => setText("What was just said in this meeting?")}>What was just said in this meeting?</button></li>}
            </ul>
          </div>
        )}
        {c.messages.map((m) => (
          <div key={m.id} className={m.role === "user" ? "chat-msg me" : "chat-msg"}>
            {m.role === "assistant" ? <ChatText text={m.text} /> : <div className="chat-text">{m.text}</div>}
            {m.role === "assistant" && <Sources sources={m.sources} onOpen={onOpenMeeting} />}
            {m.role === "assistant" && (
              <span className="chat-actions">
                <button className="link-btn" onClick={() => copy(m.text)}>Copy</button>
                <button className="link-btn" onClick={() => saveNote(m.id, m.text)}>Save as a note</button>
              </span>
            )}
            <button className="link chat-del" onClick={() => c.remove(m.id)} aria-label="Remove this message">Remove</button>
          </div>
        ))}
        {c.busy && (
          <div className="chat-msg" aria-busy="true">
            <div className="chat-text">{c.draft || "Looking through your meetings…"}</div>
          </div>
        )}
        {c.error && <div className="chat-error" role="alert">{c.error}</div>}
        {problem && <div className="chat-error" role="alert">{problem}</div>}
        {proposal && (
          <div className="chat-proposal" role="group" aria-label="Confirm this change">
            <div className="chat-proposal-q muted">{proposal.request}</div>
            <strong>{proposal.p.summary}</strong>
            <div className="muted">{proposal.p.detail}</div>
            <span className="confirm-bar">
              <button className="btn btn-sm btn-primary" onClick={confirmProposal}>Do it</button>
              <button className="btn btn-sm" onClick={() => setProposal(null)}>Cancel</button>
            </span>
          </div>
        )}
        {done && (
          <div className="chat-proposal chat-done" role="status">
            Done: {done.text}.
            {done.undo && <button className="link-btn" onClick={undoLast}>Undo</button>}
          </div>
        )}
        <div ref={endRef} />
      </div>

      <form
        className="chat-compose"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <textarea
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              submit();
            }
          }}
          placeholder="Ask about your meetings…"
          aria-label="Your question"
          rows={2}
        />
        <select aria-label="How to write the answer" value={format} onChange={(e) => setFormat(e.target.value as ChatFormat)} disabled={c.busy}>
          {FORMATS.map((f) => (
            <option key={f.value} value={f.value}>
              {f.label}
            </option>
          ))}
        </select>
        {c.busy ? (
          <button type="button" className="btn" onClick={c.stop}>Stop</button>
        ) : (
          <button type="submit" className="btn btn-primary" disabled={!text.trim()}>Ask</button>
        )}
      </form>
    </section>
  );
}
