import { api } from "../api";
import Logo from "./Logo";

declare const __APP_VERSION__: string;

const CREDITS = [
  ["whisper.cpp", "speech recognition (MIT)"],
  ["NVIDIA Parakeet", "speech recognition (CC-BY-4.0)"],
  ["llama.cpp", "running language models on this device (MIT)"],
  ["Google Gemma, Qwen", "language models (Gemma terms, Apache-2.0)"],
  ["Tauri", "the app shell (MIT / Apache-2.0)"],
];

/** What this is, which version, where to find help, and what it is built on. */
export default function AboutPanel({ logDir }: { logDir: string | null }) {
  const version = typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : "dev";
  const link = (id: string, label: string) => (
    <button className="link-btn inline" onClick={() => api.openLink(id).catch(() => {})}>
      {label}
    </button>
  );
  return (
    <div className="about">
      <div className="about-head">
        <Logo size={44} />
        <div>
          <strong className="about-name">Meetesh</strong>
          <div className="muted small">Version {version} · MIT licence</div>
        </div>
      </div>
      <p className="small">
        A private meeting assistant. It listens, writes the transcript, and helps you in the moment, with the speech and language models running on
        this computer. Audio and transcripts are not sent anywhere unless you turn on online meeting notes.
      </p>
      <p className="small">
        {link("repo", "Project page")} · {link("releases", "Releases")} · {link("issues", "Report a problem")} · {link("license", "Licence")} ·{" "}
        {link("privacy", "Privacy")}
      </p>
      <p className="muted small">
        Built on:{" "}
        {CREDITS.map(([name, what], i) => (
          <span key={name}>
            {i > 0 && "; "}
            <strong>{name}</strong> ({what})
          </span>
        ))}
        .
      </p>
      {logDir && (
        <p className="muted small">
          Log folder (no audio, transcripts or notes are ever written to it): <code>{logDir}</code>
        </p>
      )}
      <p className="muted small">
        Capturing other people&apos;s audio may need their consent where you live. You are responsible for following the recording laws that apply to you.
      </p>
    </div>
  );
}
