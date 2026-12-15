import { useState } from "react";
import { useChat } from "../hooks/useChat";
import type { Notify } from "../hooks/useToasts";

interface Props {
  notify: Notify;
  onOpenMeeting: (id: number) => void;
}

/** A small "ask Meetesh" box for the live screen: the latest question and answer, with where it came from. The full conversation is on the Chat page. */
export default function AskPanel({ notify, onOpenMeeting }: Props) {
  const c = useChat(notify);
  const [text, setText] = useState("");
  const last = [...c.messages].reverse().find((m) => m.role === "assistant");
  const lastQ = [...c.messages].reverse().find((m) => m.role === "user");
  const submit = async () => {
    if (await c.send(text)) setText("");
  };
  return (
    <div className="ask-panel">
      <h3 className="assist-sub">Ask Meetesh</h3>
      <form
        className="ask-form"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <input
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder="What was just said? What did we decide last time?"
          aria-label="Ask about your meetings"
        />
        {c.busy ? (
          <button type="button" className="btn btn-sm" onClick={c.stop}>Stop</button>
        ) : (
          <button type="submit" className="btn btn-sm" disabled={!text.trim()}>Ask</button>
        )}
      </form>
      {(c.busy || last) && lastQ && (
        <div className="ask-answer" aria-live="polite">
          <div className="muted small">{lastQ.text}</div>
          <div className="chat-text">{c.busy ? c.draft || "Looking through your meetings…" : last?.text}</div>
          {!c.busy && last && last.sources.length > 0 && (
            <ul className="chat-sources">
              {last.sources.map((s, i) => (
                <li key={i}>
                  <button className={s.cited ? "chip chip-cited" : "chip"} disabled={s.meeting_id === null} onClick={() => s.meeting_id !== null && onOpenMeeting(s.meeting_id)} title={s.excerpt}>
                    <span className="chip-n">{i + 1}</span> {s.title}
                    <span className="muted"> · {s.day}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
      {c.error && <div className="chat-error" role="alert">{c.error}</div>}
    </div>
  );
}
