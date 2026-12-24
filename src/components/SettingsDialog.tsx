import { useEffect, useRef, useState, type ReactNode } from "react";
import Tabs from "./Tabs";
import type { useAutoHints } from "../hooks/useAutoHints";
import type { ModelsState } from "../hooks/useModels";
import ModelSettings from "./ModelSettings";
import OnlineNotes from "./OnlineNotes";
import DownloadHelp from "./DownloadHelp";
import PermissionsPanel from "./PermissionsPanel";
import FeaturesPanel from "./FeaturesPanel";
import AudioRetention from "./AudioRetention";
import McpPanel from "./McpPanel";
import PhonePanel from "./PhonePanel";
import PeoplePanel from "./PeoplePanel";
import ProfilePanel from "./ProfilePanel";
import AboutPanel from "./AboutPanel";
import type { AutoHintMode } from "../api";

interface Props {
  ms: ModelsState;
  auto: ReturnType<typeof useAutoHints>;
  onClose: () => void;
}

/** Everything you set up once: which models to use, automatic hints, and where things are. */
export default function SettingsDialog({ ms, auto, onClose }: Props) {
  const ref = useRef<HTMLDivElement>(null);

  // Focus the dialog, close on Escape, and give focus back to whatever opened it.
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    ref.current?.focus();
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") onClose();
    }
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
      before?.focus?.();
    };
  }, [onClose]);

  const [tab, setTab] = useState("models");
  const [query, setQuery] = useState("");
  const q = query.trim().toLowerCase();
  const panels: { id: string; label: string; words: string; body: ReactNode }[] = [
    {
      id: "models",
      label: "Models & notes",
      words: "models speech whisper parakeet gemma notes summary titles online openrouter api key provider download speaker voice fingerprint hints",
      body: (
        <>
          <section>
          <h3 className="section-title">Models</h3>
            <p className="muted small">Models run on this device. Each job can use a different one; downloads happen once.</p>
            <ModelSettings ms={ms} />
            <DownloadHelp ms={ms} />
            <OnlineNotes />
          </section>
        </>
      ),
    },
    {
      id: "features",
      label: "Features",
      words: "features switch on off hints automatic live points listening listen system audio question pause notes titles speaker labels",
      body: (
        <>
          <section>
          <h3 className="section-title">Features</h3>
            <p className="muted small">Switch off what you do not want. A feature that is off does nothing at all.</p>
            <FeaturesPanel />
            <label className="field">
              <span>When automatic hints are on, offer one</span>
              <select disabled={auto.mode === "off"} value={auto.mode === "off" ? "questions" : auto.mode} onChange={(e) => auto.choose(e.target.value as AutoHintMode)}>
                <option value="questions">on questions from the other participants</option>
                <option value="questions_and_pauses">on questions and after pauses</option>
              </select>
            </label>
            <p className="muted small">Questions need the other participants recorded (system audio). Pauses work with a microphone alone.</p>
          </section>
        </>
      ),
    },
    {
      id: "profile",
      label: "Profile",
      words: "profile you name nickname role about who i am yours persona",
      body: (
        <section>
          <h3 className="section-title">Profile</h3>
          <ProfilePanel />
        </section>
      ),
    },
    {
      id: "privacy",
      label: "Privacy & data",
      words: "privacy audio keep delete retention people voices remember fingerprint permissions microphone system audio network biometric",
      body: (
        <>
          <section>
          <h3 className="section-title">Audio</h3>
            <p className="muted small">Meetesh writes what you say down and does not need to keep the recording.</p>
            <AudioRetention />
          </section>
          <section>
          <h3 className="section-title">People</h3>
            <PeoplePanel />
          </section>
          <section>
          <h3 className="section-title">Permissions</h3>
            <p className="muted small">What each feature needs. Only the microphone is required; everything else is optional and can be turned off.</p>
            <PermissionsPanel />
          </section>
        </>
      ),
    },
    {
      id: "phone",
      label: "Phone",
      words: "phone companion android iphone wifi qr code pair record remote",
      body: (
        <>
          <section>
            <h3 className="section-title">Phone</h3>
            <PhonePanel />
          </section>
        </>
      ),
    },
    {
      id: "apps",
      label: "Other apps",
      words: "mcp command terminal api web address key agent claude desktop cursor connector other apps read meetings",
      body: (
        <>
          <section>
          <h3 className="section-title">Other apps</h3>
            <McpPanel />
          </section>
        </>
      ),
    },
    {
      id: "about",
      label: "About",
      words: "about version logs license log folder",
      body: (
        <>
          <section>
          <h3 className="section-title">About</h3>
            <AboutPanel logDir={ms.logDir ?? null} />
          </section>
        </>
      ),
    },
  ];
  // Searching looks at every group at once; without a search, one group at a time.
  const hay = (p: { label: string; words: string }) => (p.label + " " + p.words).toLowerCase();
  const shown = q ? panels.filter((p) => q.split(/\s+/).every((w) => hay(p).includes(w))) : panels.filter((p) => p.id === tab);

  return (
    <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal" role="dialog" aria-modal="true" aria-label="Settings" tabIndex={-1} ref={ref}>
        <header className="modal-head">
          <h2>Settings</h2>
          <button className="btn btn-sm" onClick={onClose} aria-label="Close settings">
            Close
          </button>
        </header>

        <input type="search" className="settings-search" aria-label="Search settings" placeholder="Search settings (for example: key, audio, voices)" value={query} onChange={(e) => setQuery(e.target.value)} />
        {!q && <Tabs label="Settings groups" active={tab} onChange={setTab} tabs={panels.map((p) => ({ id: p.id, label: p.label }))} />}
        {q && shown.length === 0 && <p className="muted" role="status">Nothing matches &quot;{query}&quot;.</p>}
        {shown.map((p) => (
          <div key={p.id} role={q ? undefined : "tabpanel"} id={q ? undefined : `panel-${p.id}`} aria-labelledby={q ? undefined : `tab-${p.id}`} className="settings-group">
            {q && <h3 className="group-title">{p.label}</h3>}
            {p.body}
          </div>
        ))}
      </div>
    </div>
  );
}
