import { useState } from "react";
import type { Feature, FeatureGroup } from "../api";
import { useFeatures } from "../hooks/useFeatures";

const GROUPS: { id: FeatureGroup; title: string }[] = [
  { id: "recording", title: "Recording" },
  { id: "hints", title: "Hints" },
  { id: "notes", title: "Notes" },
  { id: "privacy", title: "Online" },
];

/**
 * Every feature, with a switch. A feature whose dependency is off shows why and cannot be turned on until
 * that is; one that needs setup (online notes) says where to do it. Turning a feature off really stops it.
 */
export default function FeaturesPanel() {
  const { features, set } = useFeatures();
  const [error, setError] = useState<string | null>(null);
  if (features.length === 0) return null;

  async function toggle(f: Feature, on: boolean) {
    setError(await set(f.id, on));
  }

  return (
    <div className="features">
      {GROUPS.map((g) => {
        const rows = features.filter((f) => f.group === g.id);
        if (rows.length === 0) return null;
        return (
          <div key={g.id} className="feature-group" role="group" aria-label={g.title}>
            <h4 className="feature-group-title">{g.title}</h4>
            {rows.map((f) => (
              <div key={f.id} className="feature" data-feature={f.id} data-active={f.active}>
                <label className="check">
                  <input
                    type="checkbox"
                    checked={f.on}
                    // Turning off is always allowed; turning on only where it can work from here.
                    disabled={!f.on && !f.can_turn_on}
                    onChange={(e) => toggle(f, e.target.checked)}
                  />
                  <span>
                    <strong>{f.name}</strong>
                    <span className="muted small block">{f.description}</span>
                  </span>
                </label>
                {f.on && f.blocked_by && (
                  <p className="warn small" role="status">
                    Switched on, but not working: it needs &quot;{f.blocked_by}&quot;.
                  </p>
                )}
                {!f.on && f.setup && <p className="muted small">{f.setup}</p>}
                {!f.on && !f.can_turn_on && !f.setup && <p className="muted small">Turn on what it needs first.</p>}
                {f.privacy && <p className="muted small">⚠ {f.privacy}</p>}
              </div>
            ))}
          </div>
        );
      })}
      {error && (
        <p className="error-text small" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
