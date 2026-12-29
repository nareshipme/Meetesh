import { useEffect, useRef, useState } from "react";
import { api, InputDevice, Meeting, SystemAudioSupport } from "../api";
import type { Notify } from "../hooks/useToasts";
import { errorText, fmtDuration } from "../lib/format";
import LevelMeter from "./LevelMeter";

interface Props {
  meeting: Meeting;
  recording: boolean;
  notify: Notify;
  /** Open the consent notice immediately (set for a meeting just created by "New recording"). */
  autoConsent: boolean;
  /** The consent notice closed: `started` is true if recording began, false if it was cancelled. */
  onConsentClosed: (started: boolean) => void;
  onChange: () => void;
}

const MIC_KEY = "meetesh.microphone";

function savedMic(): string {
  try {
    return localStorage.getItem(MIC_KEY) ?? "";
  } catch {
    return "";
  }
}

const SYSTEM_KEY = "meetesh.systemAudio";

/** Capturing the other participants is on unless the user turned it off (and is remembered). */
function savedSystemAudio(): boolean {
  try {
    return localStorage.getItem(SYSTEM_KEY) !== "off";
  } catch {
    return true;
  }
}

/** Record / stop controls for one meeting: consent notice, microphone choice, timer, level meter. */
export default function Recorder({ meeting, recording, notify, autoConsent, onConsentClosed, onChange }: Props) {
  const [devices, setDevices] = useState<InputDevice[]>([]);
  const [device, setDevice] = useState(savedMic);
  const [systemSupport, setSystemSupport] = useState<SystemAudioSupport | null>(null);
  const [systemAudio, setSystemAudio] = useState(savedSystemAudio);
  const [consent, setConsent] = useState(autoConsent && meeting.duration_ms === 0);
  // A finished meeting can be carried on (Stop pressed by mistake, or more to say): same consent notice.
  const resuming = meeting.duration_ms > 0;
  const confirmRef = useRef<HTMLButtonElement>(null);
  const [level, setLevel] = useState(0);
  const [elapsed, setElapsed] = useState<number | null>(null); // null until the app has said how long it is
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api
      .listInputDevices()
      .then((list) => {
        setDevices(list);
        // Forget a remembered microphone that is no longer connected.
        setDevice((d) => (d && !list.some((x) => x.name === d) ? "" : d));
      })
      .catch((e) => notify("error", errorText(e)));
  }, [notify, consent]); // read again when the confirmation opens: headphones may have been connected since

  useEffect(() => {
    api
      .systemAudioSupport()
      .then((s) => {
        setSystemSupport(s);
        // Refused earlier: do not ask again by default; ticking the box is asking for it again.
        if (s.refused) setSystemAudio(false);
      })
      .catch(() => setSystemSupport(null));
  }, []);

  // When the consent notice opens, focus its confirm button so Enter starts recording.
  useEffect(() => {
    if (consent) confirmRef.current?.focus();
  }, [consent]);

  function chooseDevice(name: string) {
    setDevice(name);
    try {
      localStorage.setItem(MIC_KEY, name);
    } catch {
      /* remembering the microphone is a convenience only */
    }
  }

  function chooseSystemAudio(on: boolean) {
    setSystemAudio(on);
    try {
      localStorage.setItem(SYSTEM_KEY, on ? "on" : "off");
    } catch {
      /* a convenience only */
    }
  }

  function closeConsent(started: boolean) {
    setConsent(false);
    onConsentClosed(started);
  }

  useEffect(() => {
    if (!recording) return;
    // The recording may have begun long before this is shown (another meeting was open, the window was closed, or
    // listening started it), so the app says how long it has been going; in between it is counted here.
    let startedAt: number | null = null;
    let gone = false;
    const tick = () => startedAt !== null && setElapsed(Date.now() - startedAt);
    const sync = () =>
      api
        .recordingElapsed()
        .then((ms) => {
          if (gone || ms === null) return;
          startedAt = Date.now() - ms;
          tick();
        })
        .catch(() => {});
    void sync();
    const timer = setInterval(tick, 250);
    window.addEventListener("focus", sync); // the computer may have slept, which the recording does not count
    const unlisten = api.onLevel(setLevel);
    return () => {
      gone = true;
      clearInterval(timer);
      window.removeEventListener("focus", sync);
      setElapsed(null);
      unlisten.then((f) => f());
      setLevel(0);
    };
  }, [recording]);

  async function start() {
    closeConsent(true);
    setBusy(true);
    try {
      const withSystem = systemSupport?.available && systemAudio;
      const started = resuming ? await api.resumeRecording(meeting.id, device || undefined, withSystem) : await api.startRecording(meeting.id, device || undefined, withSystem);
      // The microphone is recording; only the other participants could not be captured.
      if (started.system_audio_error) notify("error", `${started.system_audio_error} Recording your microphone only.`);
    } catch (e) {
      notify("error", errorText(e));
    }
    setBusy(false);
    onChange();
  }

  async function stop() {
    setBusy(true);
    try {
      await api.stopRecording();
    } catch (e) {
      notify("error", errorText(e));
    }
    setBusy(false);
    onChange();
  }

  if (recording) {
    return (
      <div className="recorder recording live-bar" role="group" aria-label="Recording">
        <span className="rec-dot" aria-hidden />
        <span className="rec-label">Recording</span>
        <span className="timer" aria-label="Elapsed time">
          {elapsed === null ? "–:––" : fmtDuration(elapsed)}
        </span>
        <LevelMeter level={level} />
        {meeting.has_system_audio && <span className="chip chip-busy" title="The sound this computer plays is recorded as “Others”">+ Others</span>}
        <button className="btn btn-danger live-stop" onClick={stop} disabled={busy}>
          ■ Stop
        </button>
        <p className="live-consent">Everyone who can be heard has been told. Press Stop to end the recording.</p>
      </div>
    );
  }

  // A meeting that has audio can be continued once it is finished; otherwise there is nothing to offer.
  if (meeting.duration_ms > 0 && meeting.status !== "stopped" && meeting.status !== "recovered") return null;

  if (consent) {
    return (
      <div
        className="consent"
        role="alert"
        onKeyDown={(e) => {
          if (e.key === "Escape") closeConsent(false);
        }}
      >
        <p>
          Make sure everyone in the meeting knows it is being recorded. Recording without consent may be illegal where you
          live.
        </p>
        {systemSupport?.available && (
          <label className="check">
            <input type="checkbox" checked={systemAudio} onChange={(e) => chooseSystemAudio(e.target.checked)} />
            Also record the other participants (sound this computer plays, such as a call)
          </label>
        )}
        {systemSupport?.available && systemSupport.refused && !systemAudio && (
          <p className="muted small">The system did not allow this earlier ({systemSupport.refused}). Tick the box to ask again; otherwise only your microphone is recorded.</p>
        )}
        {systemSupport && !systemSupport.available && <p className="muted small">{systemSupport.reason}</p>}
        <div className="row">
          <button ref={confirmRef} className="btn btn-danger" onClick={start} disabled={busy}>
            {resuming ? "● Everyone knows, continue recording" : "● Everyone knows, start recording"}
          </button>
          <button className="btn" onClick={() => closeConsent(false)}>
            Cancel
          </button>
          <select aria-label="Microphone" value={device} onChange={(e) => chooseDevice(e.target.value)}>
            <option value="">Default microphone</option>
            {devices.map((d) => (
              <option key={d.name} value={d.name}>
                {d.name}
              </option>
            ))}
          </select>
        </div>
      </div>
    );
  }

  return (
    <div className="recorder">
      <button className={resuming ? "btn" : "btn btn-primary"} onClick={() => setConsent(true)} disabled={busy} title={resuming ? "Add to this meeting: what is said now follows the transcript so far, and the notes are made again" : undefined}>
        {resuming ? "● Continue recording" : "● Record"}
      </button>
      <select aria-label="Microphone" value={device} onChange={(e) => chooseDevice(e.target.value)}>
        <option value="">Default microphone</option>
        {devices.map((d) => (
          <option key={d.name} value={d.name}>
            {d.name}
          </option>
        ))}
      </select>
    </div>
  );
}
