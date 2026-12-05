import { useEffect, useState } from "react";
import { api, McpInfo } from "../api";
import { errorText } from "../lib/format";

/** Settings > Other apps: let an AI app on this computer read meetings (MCP). Read-only, off until agreed. */
export default function McpPanel() {
  const [info, setInfo] = useState<McpInfo | null>(null);
  const [agreeing, setAgreeing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    api.mcpInfo().then(setInfo).catch((e) => setError(errorText(e)));
  }, []);

  async function set(on: boolean) {
    setError(null);
    try {
      setInfo(await api.setMcpEnabled(on));
      setAgreeing(false);
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(info!.config);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      setError("Could not copy; select the text and copy it.");
    }
  }

  if (!info) return error ? <p className="warn small" role="alert">{error}</p> : null;

  return (
    <div className="mcp">
      <p className="muted small">
        Let an AI app you use (Claude Desktop, Cursor and others that speak MCP) ask Meetesh about your meetings: what is being said right now,
        the notes, the transcript, search. It can only read; it cannot start or stop a recording or change or delete anything.
      </p>
      {!info.enabled ? (
        agreeing ? (
          <div className="people-consent" role="group" aria-label="Let other apps read my meetings">
            <p className="small">
              <b>What it can see.</b> While this is on, any program that can run Meetesh on this computer can read all your meeting titles, notes
              and transcripts, including the meeting being recorded now. Meetesh sends nothing anywhere itself, but the AI app you connect decides
              what to do with what it reads, and its provider may receive it. Turn this off any time; it stops at once.
            </p>
            <div className="row">
              <button className="btn btn-sm btn-primary" onClick={() => set(true)}>
                Turn on
              </button>
              <button className="btn btn-sm" onClick={() => setAgreeing(false)}>
                Cancel
              </button>
            </div>
          </div>
        ) : (
          <button className="btn btn-sm" onClick={() => setAgreeing(true)}>
            Let other apps read my meetings…
          </button>
        )
      ) : (
        <>
          <div className="row">
            <span className="small">Other apps can read your meetings.</span>
            <button className="btn btn-sm" onClick={() => set(false)}>
              Turn off
            </button>
          </div>
          <p className="small">Add this to the other app's MCP settings (for Claude Desktop: Settings &gt; Developer &gt; Edit config):</p>
          <pre className="mcp-config" aria-label="MCP configuration">{info.config}</pre>
          <div className="row">
            <button className="btn btn-sm" onClick={copy}>
              {copied ? "Copied" : "Copy"}
            </button>
          </div>
          <p className="muted small">
            Tools it gets: list_meetings, search_meetings, get_meeting, get_live_meeting (the meeting being recorded, with its latest lines), list_tracks, get_track and open_actions (your tracks of work: where each stands and what is still open). The other app reads Meetesh only when you ask it something. If you
            move or reinstall Meetesh, copy this again, because it contains the program's location.
          </p>
        </>
      )}
      {error && <p className="warn small" role="alert">{error}</p>}
    </div>
  );
}
