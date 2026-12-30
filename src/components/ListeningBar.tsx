import { useEffect, useRef, useState } from "react";
import { api, ListenState } from "../api";
import { useDialog } from "../hooks/useDialog";

interface Props {
  state: ListenState;
  onTurnOn: () => void;
  onTurnOff: () => void;
  onPause: (minutes: number | null) => void;
  onResume: () => void;
  onOpenMeeting: (id: number) => void;
  /** The meeting open in the window (the button is not needed when it is the one being recorded). */
  viewingId?: number | null;
}

const PAUSES: [string, number | null][] = [
  ["30 minutes", 30],
  ["1 hour", 60],
  ["Until I turn it back on", null],
];

function until(ts: number | null): string {
  if (ts === null) return "until you resume";
  return "until " + new Date(ts * 1000).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
}

/** The bar at the top of the window: whether Meetesh is listening for meetings by itself, and the controls. */
export default function ListeningBar({ state, onTurnOn, onTurnOff, onPause, onResume, onOpenMeeting, viewingId }: Props) {
  const [confirm, setConfirm] = useState(false);
  const [menu, setMenu] = useState(false);
  const dialogRef = useRef<HTMLDivElement>(null);
  const okRef = useRef<HTMLButtonElement>(null);
  // The button that opens the confirmation is not on the page while it shows, so the focus is given back to the new one.
  const openRef = useRef<HTMLButtonElement>(null);
  const wasOpen = useRef(false);
  // What the confirmation says about audio must be what Settings says.
  const [retention, setRetention] = useState("none");

  useEffect(() => {
    if (!confirm) return;
    api.getAudioRetention().then(setRetention).catch(() => {});
  }, [confirm]);
  const keep =
    retention === "none"
      ? "Your recordings are not kept: the audio is deleted once its transcript is ready (you can change that in Settings)."
      : retention === "forever"
        ? "Your recordings are kept until you delete the meeting (you can change that in Settings)."
        : `Your recordings are kept for ${retention === "7d" ? "7" : "30"} days, then deleted (you can change that in Settings).`;
  useDialog(dialogRef, () => setConfirm(false), okRef, confirm);
  useEffect(() => {
    if (wasOpen.current && !confirm) openRef.current?.focus();
    wasOpen.current = confirm;
  }, [confirm]);

  if (confirm) {
    return (
      <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && setConfirm(false)}>
        <div ref={dialogRef} className="modal listen-confirm" role="dialog" aria-modal="true" aria-label="Listen for meetings by itself">
          <div className="modal-head">
            <h2>Listen for meetings by itself?</h2>
          </div>
          <ul className="listen-points">
            <li>While Meetesh is open, the microphone stays on. Nothing is saved or written down while nobody talks: only the last few seconds are held in memory.</li>
            <li>When people start talking, Meetesh starts a meeting by itself. After five quiet minutes it stops.</li>
            <li>{keep}</li>
            <li>It only listens while the app is open. Pause it from this bar, or turn it off in Settings &gt; Features.</li>
          </ul>
          <p className="muted">
            Make sure everyone who may be heard knows. Recording without consent may be illegal where you live.
          </p>
          <div className="row">
            <button
              ref={okRef}
              className="btn btn-primary"
              onClick={() => {
                setConfirm(false);
                onTurnOn();
              }}
            >
              Turn on listening
            </button>
            <button className="btn" onClick={() => setConfirm(false)}>Not now</button>
          </div>
        </div>
      </div>
    );
  }

  if (state.mode === "off") {
    return (
      <div className={`listen-bar listen-off${state.error ? "" : " listen-idle"}`} role="status">
        <span className="muted">
          {state.error ? state.error : "Listening is off: you press Record for each meeting."}
        </span>
        <button ref={openRef} className="btn btn-small" onClick={() => setConfirm(true)}>
          Listen for meetings
        </button>
      </div>
    );
  }

  const discarded =
    state.discarded > 0 ? (
      <span className="muted" title="Short bursts of talk that were not a meeting are thrown away">
        {state.discarded} skipped today
      </span>
    ) : null;

  return (
    <div className={`listen-bar listen-${state.mode}`} role="status" aria-live="polite">
      <span className={`dot ${state.mode === "recording" ? "dot-bad" : state.mode === "listening" ? "dot-busy" : ""}`} aria-hidden />
      {state.mode === "listening" && <span>Listening for a meeting. Nothing is saved until people talk. When one starts, this bar offers a button to watch its live captions and points.</span>}
      {state.mode === "recording" && (
        <span>
          Recording a meeting by itself.{" "}
          {state.meeting_id !== null && state.meeting_id !== viewingId && (
            <button className="btn btn-sm btn-primary" onClick={() => onOpenMeeting(state.meeting_id!)}>
              Watch live captions and points
            </button>
          )}
          {state.meeting_id !== null && state.meeting_id === viewingId && <span className="muted">Live captions are below.</span>}
        </span>
      )}
      {state.mode === "paused" && <span>Listening is paused {until(state.paused_until)}.</span>}
      {discarded}
      {state.notice && <span className="muted listen-notice">{state.notice}</span>}
      <span className="listen-actions">
        {state.mode === "paused" ? (
          <button className="btn btn-small" onClick={onResume}>
            Resume
          </button>
        ) : (
          <span className="listen-pause">
            <button className="btn btn-small" aria-haspopup="menu" aria-expanded={menu} onClick={() => setMenu((m) => !m)}>
              Pause
            </button>
            {menu && (
              <div className="listen-menu" role="menu">
                {PAUSES.map(([label, mins]) => (
                  <button
                    key={label}
                    role="menuitem"
                    onClick={() => {
                      setMenu(false);
                      onPause(mins);
                    }}
                  >
                    {label}
                  </button>
                ))}
              </div>
            )}
          </span>
        )}
        <button className="btn btn-small" onClick={onTurnOff}>
          Turn off
        </button>
      </span>
    </div>
  );
}
