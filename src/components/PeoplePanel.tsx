import { useEffect, useState } from "react";
import { api, PeopleState } from "../api";
import { errorText } from "../lib/format";

/** Settings > People: remembered voices. Off until the person agrees to what is kept. */
export default function PeoplePanel() {
  const [st, setSt] = useState<PeopleState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [agreeing, setAgreeing] = useState(false);
  const [editing, setEditing] = useState<number | null>(null);
  const [confirmAll, setConfirmAll] = useState(false);

  useEffect(() => {
    api.peopleState().then(setSt).catch((e) => setError(errorText(e)));
  }, []);

  async function run(f: () => Promise<PeopleState>) {
    setError(null);
    try {
      setSt(await f());
    } catch (e) {
      setError(errorText(e));
    }
  }

  if (!st) return error ? <p className="warn small" role="alert">{error}</p> : null;

  return (
    <div className="people">
      <p className="muted small">
        Name a speaker once and Meetesh can suggest that name in later meetings, by how the voice sounds. It only ever suggests: you click Yes or No.
      </p>
      {!st.labels_on && <p className="warn small">This needs "Tell the speakers apart" turned on under Features.</p>}
      {!st.enabled ? (
        agreeing ? (
          <div className="people-consent" role="group" aria-label="Remember voices">
            <p className="small">
              <b>What is kept.</b> For each person you name, a short list of numbers describing their voice (a voice fingerprint). It is made on this
              computer from the recording and stored here with your meetings; it is not sent anywhere. The recording itself is still deleted by your
              audio setting. It is biometric data: only keep it for people who know. You can delete one person or everything below, any time.
            </p>
            <div className="row">
              <button className="btn btn-sm btn-primary" disabled={!st.labels_on} onClick={() => run(() => api.setPeopleEnabled(true)).then(() => setAgreeing(false))}>
                Turn on
              </button>
              <button className="btn btn-sm" onClick={() => setAgreeing(false)}>
                Cancel
              </button>
            </div>
          </div>
        ) : (
          <button className="btn btn-sm" onClick={() => setAgreeing(true)}>
            Remember voices…
          </button>
        )
      ) : (
        <>
          <div className="row">
            <span className="small">Remembering voices is on.</span>
            <button className="btn btn-sm" onClick={() => run(() => api.setPeopleEnabled(false))}>
              Turn off
            </button>
          </div>
          {!st.model_installed && (
            <p className="warn small" role="note">
              The voice fingerprint model is not downloaded yet (25 MB): download it in Settings → Models, under Voice fingerprints. Until then nothing is remembered.
            </p>
          )}
          {st.people.length === 0 ? (
            <p className="muted small">Nobody yet. Name a speaker in a meeting, then choose "Remember this voice".</p>
          ) : (
            <ul className="people-list" aria-label="Remembered people">
              {st.people.map((p) => (
                <li key={p.id}>
                  {editing === p.id ? (
                    <input
                      className="who-input"
                      autoFocus
                      maxLength={60}
                      defaultValue={p.name}
                      aria-label={`New name for ${p.name}`}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          const v = e.currentTarget.value;
                          setEditing(null);
                          run(() => api.renamePerson(p.id, v));
                        }
                        if (e.key === "Escape") setEditing(null);
                      }}
                      onBlur={() => setEditing(null)}
                    />
                  ) : (
                    <span>
                      {p.name} <span className="muted small">({p.samples} {p.samples === 1 ? "meeting" : "meetings"})</span>
                    </span>
                  )}
                  <button className="btn btn-sm" onClick={() => setEditing(p.id)}>
                    Rename
                  </button>
                  <button className="btn btn-sm" aria-label={`Forget ${p.name}`} onClick={() => run(() => api.deletePerson(p.id))}>
                    Forget
                  </button>
                </li>
              ))}
            </ul>
          )}
        </>
      )}
      {(st.people.length > 0 || st.enabled) && (
        confirmAll ? (
          <div className="row">
            <span className="small">Delete every remembered voice and every stored fingerprint?</span>
            <button className="btn btn-sm btn-danger" onClick={() => run(() => api.forgetVoices()).then(() => setConfirmAll(false))}>
              Delete all voice data
            </button>
            <button className="btn btn-sm" onClick={() => setConfirmAll(false)}>
              Cancel
            </button>
          </div>
        ) : (
          <button className="btn btn-sm" onClick={() => setConfirmAll(true)}>
            Delete all voice data…
          </button>
        )
      )}
      {error && <p className="warn small" role="alert">{error}</p>}
    </div>
  );
}
