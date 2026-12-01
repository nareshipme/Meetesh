import type { ModelInfo } from "../api";
import type { ModelsState } from "../hooks/useModels";
import { usePermissions } from "../hooks/usePermissions";
import Logo from "./Logo";
import ModelRow from "./ModelRow";

interface Props {
  ms: ModelsState;
  onRecord: () => void;
  onNotesOnly: () => void;
  onSkip: () => void;
}

/**
 * The first thing a new install shows: what is needed to start, in order, each with its own button, and
 * what is optional. Nothing is downloaded or asked for until you press its button.
 */
export default function SetupCard({ ms, onRecord, onNotesOnly, onSkip }: Props) {
  const perms = usePermissions();
  const speech: ModelInfo | undefined = ms.models.find((m) => m.id === ms.selection?.asr) ?? ms.models.find((m) => m.role === "asr");
  const hints: ModelInfo | undefined = ms.models.find((m) => m.id === ms.selection?.assist) ?? ms.models.find((m) => m.role === "assist");
  const mic = perms.list?.find((p) => p.id === "microphone");
  const micOk = !mic || mic.status === "granted" || mic.status === "unknown" || mic.status === "not_needed";
  const ready = ms.speechInstalled;

  return (
    <div className="welcome setup">
      <div className="setup-title">
        <Logo size={40} />
        <h2>Welcome to Meetesh</h2>
      </div>
      <p className="muted">Private meeting notes. Everything runs on this device. Two quick steps and you can record.</p>

      <section className="setup-step" aria-label="Speech model" data-done={ready}>
        <h3>
          1. A speech model {ready && <span className="chip chip-busy">Ready</span>}
        </h3>
        <p className="muted small">Turns what is said into text. It is downloaded once, then works without the internet.</p>
        {speech && <ModelRow m={speech} ms={ms} />}
      </section>

      <section className="setup-step" aria-label="Microphone" data-done={micOk}>
        <h3>
          2. Your microphone {micOk && mic && <span className="chip chip-busy">Allowed</span>}
        </h3>
        {mic && mic.status !== "granted" && <p className="muted small">{mic.detail}</p>}
        {(!mic || mic.status === "granted") && <p className="muted small">Meetesh can hear your microphone.</p>}
        {mic && (mic.can_request || mic.opens_settings) && mic.status !== "granted" && (
          <div className="row">
            {mic.can_request && (
              <button className="btn btn-sm btn-primary" onClick={() => perms.request("microphone")}>
                Allow…
              </button>
            )}
            {mic.opens_settings && (
              <button className="btn btn-sm" onClick={() => perms.openSettings("microphone")}>
                Open system settings
              </button>
            )}
          </div>
        )}
      </section>

      {hints && (
        <section className="setup-step" aria-label="Hints and notes">
          <h3>
            Optional: hints and meeting notes {hints.installed && <span className="chip chip-busy">Ready</span>}
          </h3>
          <p className="muted small">
            A language model writes live hints and meeting notes. It is bigger, so skip it for now if you like; you can pick a smaller one in Settings
            later.
          </p>
          <ModelRow m={hints} ms={ms} />
        </section>
      )}

      <div className="row">
        <button className="btn btn-primary" onClick={onRecord} disabled={!ready} title={ready ? "Start your first recording" : "Download the speech model first"}>
          ● Start your first recording
        </button>
        <button className="btn" onClick={onNotesOnly}>
          Notes only
        </button>
        <button className="link-btn" onClick={onSkip}>
          Skip setup
        </button>
      </div>
      <small className="muted">Shortcut: Ctrl/Cmd+N. Everything is also in Settings (the gear).</small>
    </div>
  );
}
