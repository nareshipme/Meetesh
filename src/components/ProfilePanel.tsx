import { useEffect, useState } from "react";
import { api, Profile } from "../api";
import { setMyNames } from "../lib/mine";
import { errorText } from "../lib/format";

/** Load the saved profile and tell the rest of the app which names are "me". Call once at start. */
export async function loadProfileNames() {
  try {
    const p = await api.profileGet();
    setMyNames([p.name, ...p.nicknames]);
  } catch {
    /* no profile: only "You" is me */
  }
}

/** Settings > Profile: how you are called and what you do. Written by you, kept on this computer, never worked out from meetings. */
export default function ProfilePanel() {
  const [p, setP] = useState<Profile>({ name: "", nicknames: [], role: "", about: "", senior: [] });
  const [nick, setNick] = useState("");
  const [senior, setSenior] = useState("");
  const [state, setState] = useState<"loading" | "idle" | "saved" | string>("loading");
  useEffect(() => {
    api
      .profileGet()
      .then((x) => {
        setP(x);
        setNick(x.nicknames.join(", "));
        setSenior((x.senior ?? []).join(", "));
        setState("idle");
      })
      .catch((e) => setState(errorText(e)));
  }, []);
  const save = async () => {
    try {
      const saved = await api.profileSet({ ...p, nicknames: nick.split(","), senior: senior.split(",") });
      setP(saved);
      setNick(saved.nicknames.join(", "));
      setSenior((saved.senior ?? []).join(", "));
      setMyNames([saved.name, ...saved.nicknames]);
      setState("saved");
    } catch (e) {
      setState(errorText(e));
    }
  };
  return (
    <div className="profile-panel">
      <p className="muted small">
        Who you are, so Meetesh can tell which action items are yours ("Priya to review the redline" shows under <strong>Yours</strong> when you are Priya) and who is asking in Chat.
        You write it; nothing is worked out from your meetings and nothing leaves this computer (except the one line Chat gives the model, which goes to your online provider only if you turned online notes on).
      </p>
      <label className="field">
        <span>Your name</span>
        <input value={p.name} maxLength={60} placeholder="Priya Nair" onChange={(e) => setP({ ...p, name: e.target.value })} />
      </label>
      <label className="field">
        <span>Other names you answer to, separated by commas</span>
        <input value={nick} placeholder="Priya, PN, Pri" onChange={(e) => setNick(e.target.value)} />
      </label>
      <label className="field">
        <span>Your role</span>
        <input value={p.role} maxLength={80} placeholder="Founder" onChange={(e) => setP({ ...p, role: e.target.value })} />
      </label>
      <label className="field">
        <span>What you work on (a line or two)</span>
        <textarea rows={3} value={p.about} maxLength={400} placeholder="Runs the Acme renewal and the spring launch." onChange={(e) => setP({ ...p, about: e.target.value })} />
      </label>
      <label className="field">
        <span>Senior people, separated by commas</span>
        <input value={senior} placeholder="Dana Rao, Sam" onChange={(e) => setSenior(e.target.value)} />
      </label>
      <p className="muted small">Senior people are those whose requests matter more (your manager, a key customer). When one of them asks you for something in a meeting and it is still open, Home lists it under "Worth a look". Only the names you write count; nothing is guessed.</p>
      <div className="row">
        <button className="btn btn-primary btn-sm" onClick={save} disabled={state === "loading"}>
          Save
        </button>
        {state === "saved" && <span className="muted small">Saved</span>}
        {state !== "loading" && state !== "idle" && state !== "saved" && <span className="error small">{state}</span>}
      </div>
      <p className="muted small">Not used yet: hints and notes (that needs measuring first), and ranking threads by what matters to you.</p>
    </div>
  );
}
