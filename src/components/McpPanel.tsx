import { ReactNode, useEffect, useState } from "react";
import { api, McpInfo } from "../api";
import { errorText } from "../lib/format";

/** Settings > Other apps: let AI apps on this computer read meetings, by MCP, by command or by a local web address. Read-only, off until agreed. */
export default function McpPanel() {
  const [info, setInfo] = useState<McpInfo | null>(null);
  const [agreeing, setAgreeing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState<string | null>(null);

  useEffect(() => {
    api.mcpInfo().then(setInfo).catch((e) => setError(errorText(e)));
  }, []);

  async function change(action: () => Promise<McpInfo>) {
    setError(null);
    try {
      setInfo(await action());
      setAgreeing(false);
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function copy(what: string, text: string) {
    setError(null);
    try {
      await navigator.clipboard.writeText(text);
      setCopied(what);
      setTimeout(() => setCopied(null), 2000);
    } catch {
      setError("Could not copy; select the text and copy it.");
    }
  }

  if (!info) return error ? <p className="warn small" role="alert">{error}</p> : null;

  const copyButton = (what: string, label: string, text: string): ReactNode => (
    <button className="btn btn-sm" onClick={() => copy(what, text)}>
      {copied === what ? "Copied" : label}
    </button>
  );

  return (
    <div className="mcp">
      <p className="muted small">
        Let an AI app you use ask Meetesh about your meetings: what is being said right now, the notes, the transcript, search. It can only read;
        it cannot start or stop a recording or change or delete anything.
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
              <button className="btn btn-sm btn-primary" onClick={() => change(() => api.setMcpEnabled(true))}>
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
            <button className="btn btn-sm" onClick={() => change(() => api.setMcpEnabled(false))}>
              Turn off
            </button>
          </div>
          <p className="muted small">Pick the way that suits your AI app. All three give the same answers.</p>

          <section className="mcp-way" aria-labelledby="way-command">
            <h4 id="way-command">Command</h4>
            <p className="small">For AI agents that can run commands on this computer, such as Claude Code. Copy these instructions and paste them into the agent.</p>
            <pre className="mcp-config" aria-label="Instructions for the command">{info.command_text}</pre>
            <div className="row">{copyButton("command", "Copy instructions", info.command_text)}</div>
          </section>

          <section className="mcp-way" aria-labelledby="way-api">
            <h4 id="way-api">Local web address</h4>
            <p className="small">
              For scripts and agents that can make web requests. It answers only on this computer, only with the access key, and only while Meetesh is
              open. Agents that run in the cloud cannot reach it.
            </p>
            {info.api_enabled ? (
              <>
                {!info.api_running && (
                  <p className="warn small" role="alert">
                    It is on but not running, probably because another program uses its port. Turn it off and on to try again.
                  </p>
                )}
                <pre className="mcp-config" aria-label="Instructions for the local web address">{info.api_text.replace(/Bearer [0-9a-f]+/g, "Bearer ••••••••")}</pre>
                <div className="row">
                  {copyButton("api", "Copy instructions with key", info.api_text)}
                  <button className="btn btn-sm" onClick={() => change(api.newApiKey)} title="Programs that have the old key stop working">
                    Make a new key
                  </button>
                  <button className="btn btn-sm" onClick={() => change(() => api.setApiEnabled(false))}>
                    Turn off web address
                  </button>
                </div>
              </>
            ) : (
              <div className="row">
                <button className="btn btn-sm" onClick={() => change(() => api.setApiEnabled(true))}>
                  Turn on web address
                </button>
              </div>
            )}
          </section>

          <section className="mcp-way" aria-labelledby="way-mcp">
            <h4 id="way-mcp">MCP</h4>
            <p className="small">For apps that speak MCP. Add this to the app's MCP settings (for Claude Desktop: Settings &gt; Developer &gt; Edit config):</p>
            <pre className="mcp-config" aria-label="MCP configuration">{info.config}</pre>
            <div className="row">{copyButton("mcp", "Copy", info.config)}</div>
          </section>

          <p className="muted small">
            The other app reads Meetesh only when you ask it something. If you move or reinstall Meetesh, copy the command or MCP text again, because
            both contain the program's location.
          </p>
        </>
      )}
      {error && <p className="warn small" role="alert">{error}</p>}
    </div>
  );
}
