import { useEffect, useState } from "react";
import { api, ModelInfo, NetworkSettings } from "../api";
import type { ModelsState } from "../hooks/useModels";
import { errorText } from "../lib/format";

const HF = "";
const MIRROR = "https://hf-mirror.com";
const size = (b: number) => (b >= 1e9 ? `${(b / 1e9).toFixed(2)} GB` : `${(b / 1e6).toFixed(1)} MB`);

/**
 * For when models cannot be downloaded the normal way: a different download address, a proxy, a connection
 * test, and downloading the files by hand. The files are always checked against their checksums, so any
 * address is safe to use.
 */
export default function DownloadHelp({ ms }: { ms: ModelsState }) {
  const [saved, setSaved] = useState<NetworkSettings>({ proxy: "", mirror: "" });
  const [proxy, setProxy] = useState("");
  const [mirrorChoice, setMirrorChoice] = useState<"hf" | "mirror" | "custom">("hf");
  const [custom, setCustom] = useState("");
  const [folder, setFolder] = useState("");
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [checks, setChecks] = useState<Record<string, string[] | "checking">>({});
  const failed = Object.values(ms.downloads).some((d) => d.phase === "failed");

  useEffect(() => {
    api.networkSettings().then((s) => {
      setSaved(s);
      setProxy(s.proxy);
      if (s.mirror === HF) setMirrorChoice("hf");
      else if (s.mirror === MIRROR) setMirrorChoice("mirror");
      else {
        setMirrorChoice("custom");
        setCustom(s.mirror);
      }
    }).catch(() => {});
    api.modelsFolder().then(setFolder).catch(() => {});
  }, []);

  const mirror = mirrorChoice === "hf" ? HF : mirrorChoice === "mirror" ? MIRROR : custom.trim();
  const current: NetworkSettings = { proxy: proxy.trim(), mirror };
  const changed = current.proxy !== saved.proxy || current.mirror !== saved.mirror;

  async function run(f: () => Promise<string>) {
    setBusy(true);
    setMsg(null);
    try {
      setMsg({ ok: true, text: await f() });
    } catch (e) {
      setMsg({ ok: false, text: errorText(e) });
    }
    setBusy(false);
  }
  const test = () => run(() => api.testDownloadAddress(current));
  const save = () =>
    run(async () => {
      setSaved(await api.setNetworkSettings(current));
      return "Saved. Downloads now use these settings.";
    });
  async function check(m: ModelInfo) {
    setChecks((c) => ({ ...c, [m.id]: "checking" }));
    try {
      const bad = await api.verifyModelFiles(m.id);
      setChecks((c) => ({ ...c, [m.id]: bad }));
      if (bad.length === 0) await ms.refresh();
    } catch (e) {
      setChecks((c) => ({ ...c, [m.id]: [errorText(e)] }));
    }
  }
  const copy = (text: string) => navigator.clipboard?.writeText(text).catch(() => {});

  return (
    <details className="slot download-help" open={failed}>
      <summary>
        <strong>Cannot download models?</strong> <span className="muted small">A different address, a proxy, or downloading the files yourself</span>
      </summary>
      <p className="muted small">
        Models come from huggingface.co. Some networks (company, school, some countries) block it or inspect the connection. Every file is checked against a fixed
        checksum, so any address below is safe: a wrong or tampered file is rejected.
      </p>

      <h4>1. Download from somewhere else</h4>
      <label className="field">
        <span>Download address</span>
        <select aria-label="Download address" value={mirrorChoice} onChange={(e) => setMirrorChoice(e.target.value as "hf" | "mirror" | "custom")}>
          <option value="hf">Hugging Face (default)</option>
          <option value="mirror">hf-mirror.com (a community mirror, run by a third party)</option>
          <option value="custom">Another address (your company&apos;s, or one on this computer)</option>
        </select>
      </label>
      {mirrorChoice === "custom" && (
        <label className="field">
          <span>Address</span>
          <input aria-label="Custom download address" type="text" placeholder="https://models.example.com/hf" value={custom} onChange={(e) => setCustom(e.target.value)} />
        </label>
      )}
      <label className="field">
        <span>Proxy (optional)</span>
        <input aria-label="Proxy" type="text" placeholder="http://proxy.example.com:8080" value={proxy} onChange={(e) => setProxy(e.target.value)} />
      </label>
      <p className="muted small">Leave the proxy empty to use the system one, if there is one. A login goes in the address: http://user:password@host:port.</p>
      <div className="row">
        <button className="btn btn-sm" onClick={test} disabled={busy}>
          Test
        </button>
        <button className="btn btn-sm btn-primary" onClick={save} disabled={busy || !changed}>
          Save
        </button>
      </div>
      {msg && (
        <p className={msg.ok ? "small" : "error-text small"} role={msg.ok ? "status" : "alert"}>
          {msg.text}
        </p>
      )}

      <h4>2. Download the files yourself</h4>
      <p className="muted small">
        On a network that allows it (or another computer), download the files below, then put them in the models folder with exactly the names shown. Then press
        &quot;Check my files&quot; for that model: it checks them and, if they are right, the model is ready to use.
      </p>
      <div className="row">
        <button className="btn btn-sm" onClick={() => api.openModelsFolder().catch((e) => setMsg({ ok: false, text: errorText(e) }))}>
          Open the models folder
        </button>
        {folder && <code className="small">{folder}</code>}
      </div>
      {ms.models.map((m) => (
        <details key={m.id} className="manual-model">
          <summary>
            {m.name} <span className="muted small">· {size(m.size_bytes)}{m.installed ? " · installed" : ""}</span>
          </summary>
          <ul className="manual-files">
            {m.files.map((f) => (
              <li key={f.name}>
                <code>{f.name}</code> <span className="muted small">{size(f.size_bytes)}</span>{" "}
                <button className="link-btn inline" onClick={() => copy(f.url)}>
                  Copy link
                </button>
                <div className="muted small">
                  <a href={f.url} target="_blank" rel="noreferrer">
                    {f.url}
                  </a>
                </div>
                <div className="muted small">SHA-256: <code>{f.sha256}</code></div>
              </li>
            ))}
          </ul>
          <div className="row">
            <button className="btn btn-sm" onClick={() => check(m)} disabled={checks[m.id] === "checking"}>
              Check my files
            </button>
            {checks[m.id] === "checking" && <span className="muted small">Checking (large files take a moment)...</span>}
            {Array.isArray(checks[m.id]) && (checks[m.id] as string[]).length === 0 && (
              <span className="small" role="status">
                All files are there and correct.
              </span>
            )}
          </div>
          {Array.isArray(checks[m.id]) && (checks[m.id] as string[]).length > 0 && (
            <ul className="error-text small" role="alert">
              {(checks[m.id] as string[]).map((l) => (
                <li key={l}>{l}</li>
              ))}
            </ul>
          )}
        </details>
      ))}
    </details>
  );
}
