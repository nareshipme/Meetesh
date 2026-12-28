import { useCallback, useEffect, useState } from "react";
import { api, PhoneAppState } from "../api";
import { errorText } from "../lib/format";

/**
 * The phone's screen. Listening starts by itself once paired; one big button pauses and resumes, and the state is the
 * first thing on the screen. It shows only what is being discussed, hints and decisions, never the transcript.
 */
/** The camera scanner exists only inside the phone app (Android / iOS), not in a browser or on a laptop. */
const canScan = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window && /Android|iPhone|iPad/i.test(navigator.userAgent);

async function scanPairingCode(): Promise<string> {
  const { scan, Format, checkPermissions, requestPermissions } = await import("@tauri-apps/plugin-barcode-scanner");
  let perm = await checkPermissions();
  if (perm !== "granted") perm = await requestPermissions();
  if (perm !== "granted") throw new Error("The camera is not allowed. Allow it in the phone's settings, or paste the code instead.");
  const result = await scan({ windowed: false, formats: [Format.QRCode] });
  return result.content;
}

export default function PhoneApp() {
  const [st, setSt] = useState<PhoneAppState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [question, setQuestion] = useState("");

  const refresh = useCallback(() => api.phoneAppState().then(setSt).catch((e) => setError(errorText(e))), []);
  useEffect(() => {
    void refresh();
    const un = api.onPhoneAppChanged(() => void refresh());
    const t = setInterval(() => void refresh(), 4000);
    return () => {
      un.then((f) => f());
      clearInterval(t);
    };
  }, [refresh]);

  async function run(f: () => Promise<PhoneAppState>) {
    setError(null);
    setBusy(true);
    try {
      setSt(await f());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  if (!st) return <main className="phone-app"><p className="muted">{error ?? "Loading…"}</p></main>;

  if (!st.paired) {
    return (
      <main className="phone-app">
        <h1>Meetesh</h1>
        <p>
          Pair this phone with your laptop. On the laptop open <b>Settings &gt; Phone</b>, turn on phone connections and choose <b>Pair a phone</b>; paste the
          pairing code text here.
        </p>
        <p className="muted small">
          Once paired, this phone listens by itself and sends the sound to your laptop over your Wi-Fi, whenever the app is open. You can pause with one tap.
          Only your own laptop receives it; nothing goes through the internet.
        </p>
        {canScan && (
          <button className="phone-big primary" disabled={busy} onClick={() => run(async () => api.phoneAppPair(await scanPairingCode()))}>
            Scan the code with the camera
          </button>
        )}
        <label className="phone-code">
          Pairing code
          <textarea value={code} onChange={(e) => setCode(e.target.value)} placeholder="meetesh://pair?host=…" rows={3} spellCheck={false} />
        </label>
        <button className="phone-big primary" disabled={busy || !code.trim()} onClick={() => run(() => api.phoneAppPair(code.trim()))}>
          Pair this phone
        </button>
        {error && <p className="warn" role="alert">{error}</p>}
      </main>
    );
  }

  const banner =
    st.status === "refused"
      ? { cls: "bad", title: "Not connected", sub: st.message || "The laptop refused this phone." }
      : st.status !== "connected"
        ? st.pairing
          ? {
              cls: "bad",
              title: st.status === "offline" ? "Pairing not finished: laptop not reachable" : "Pairing…",
              sub: `Trying ${st.laptop}${st.message ? ` (${st.message})` : ""}. The phone and the laptop must be on the same Wi-Fi, and the code works for 5 minutes: if it ran out, tap Forget this laptop and scan a new one.`,
            }
          : {
              cls: "bad",
              title: "Laptop not reachable",
              sub: `${st.paused ? "Paused." : "Still listening: the sound is kept here and sent when the laptop is back."} Trying ${st.laptop}${st.message ? ` (${st.message})` : ""}.`,
            }
        : st.paused
          ? { cls: "paused", title: "Paused", sub: "Nothing is being heard or sent." }
          : !st.mic_open
            ? { cls: "bad", title: "Not listening", sub: st.mic_error ? `The microphone is not available: ${st.mic_error}` : "Opening the microphone…" }
            : { cls: "live", title: "Listening", sub: `Sending to ${st.laptop || "your laptop"}.` };

  return (
    <main className="phone-app">
      <section className={`phone-state ${banner.cls}`} role="status" aria-live="polite">
        <span className="phone-dot" aria-hidden="true" />
        <div>
          <strong>{banner.title}</strong>
          <div className="small">{banner.sub}</div>
          {st.kept_secs >= 60 && <div className="small">{Math.round(st.kept_secs / 60)} min of sound is kept on this phone until the laptop confirms it.</div>}
        </div>
      </section>
      <button className={`phone-big ${st.paused ? "primary" : ""}`} disabled={busy || st.status === "refused"} onClick={() => run(() => api.phoneAppSetPaused(!st.paused))}>
        {st.paused ? "Resume listening" : "Pause"}
      </button>
      {error && <p className="warn" role="alert">{error}</p>}

      <section aria-label="Being discussed">
        <h2>Being discussed</h2>
        {st.points.length === 0 ? <p className="muted small">Nothing yet.</p> : <ul>{st.points.map((p, i) => <li key={i} className={i === 0 ? "now" : ""}>{p}</li>)}</ul>}
      </section>
      <section aria-label="Hints">
        <h2>Hints</h2>
        {st.hints.length === 0 ? <p className="muted small">None yet.</p> : <ul>{st.hints.map((h, i) => <li key={i}>{h}</li>)}</ul>}
      </section>
      <section aria-label="Decisions">
        <h2>Decisions</h2>
        {st.decisions.length === 0 ? <p className="muted small">None yet.</p> : <ul>{st.decisions.map((d, i) => <li key={i}>{d}</li>)}</ul>}
      </section>

      <section aria-label="Ask Meetesh">
        <h2>Ask</h2>
        <form
          className="phone-ask"
          onSubmit={(e) => {
            e.preventDefault();
            const q = question.trim();
            if (!q) return;
            setQuestion("");
            void run(() => api.phoneAppAsk(q));
          }}
        >
          <input value={question} onChange={(e) => setQuestion(e.target.value)} placeholder="Ask about your meetings…" aria-label="Question" />
          <button type="submit" disabled={busy || !question.trim() || st.status !== "connected"}>Ask</button>
        </form>
        {st.chat.map((c) => (
          <div key={c.id} className="phone-qa">
            <div className="q">{c.question}</div>
            <div className="a">{c.answer ?? <span className="muted">Asking your laptop…</span>}</div>
            {c.proposal && (
              <div className="phone-confirm" role="group" aria-label="Confirm the change">
                <button className="primary" disabled={busy} onClick={() => run(() => api.phoneAppConfirm(c.id, true))}>Yes, do it</button>
                <button disabled={busy} onClick={() => run(() => api.phoneAppConfirm(c.id, false))}>No</button>
              </div>
            )}
          </div>
        ))}
      </section>

      <button className="link-btn small" onClick={() => run(() => api.phoneAppForget())}>
        Forget this laptop
      </button>
    </main>
  );
}
