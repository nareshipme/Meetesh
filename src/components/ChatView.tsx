import { useEffect, useRef, useState } from "react";
import type { ChatSource } from "../api";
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
  const endRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    endRef.current?.scrollIntoView?.({ block: "end" });
  }, [c.messages.length, c.draft]);

  const submit = async () => {
    const q = text;
    if (await c.send(q)) setText("");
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
            <div className="chat-text">{m.text}</div>
            {m.role === "assistant" && <Sources sources={m.sources} onOpen={onOpenMeeting} />}
            <button className="link chat-del" onClick={() => c.remove(m.id)} aria-label="Remove this message">Remove</button>
          </div>
        ))}
        {c.busy && (
          <div className="chat-msg" aria-busy="true">
            <div className="chat-text">{c.draft || "Looking through your meetings…"}</div>
          </div>
        )}
        {c.error && <div className="chat-error" role="alert">{c.error}</div>}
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
        {c.busy ? (
          <button type="button" className="btn" onClick={c.stop}>Stop</button>
        ) : (
          <button type="submit" className="btn btn-primary" disabled={!text.trim()}>Ask</button>
        )}
      </form>
    </section>
  );
}
