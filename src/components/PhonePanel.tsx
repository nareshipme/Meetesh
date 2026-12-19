import { useCallback, useEffect, useState } from "react";
import QRCode from "qrcode";
import { api, PairOffer, PhoneStatus } from "../api";
import { errorText } from "../lib/format";

/** Settings > Phone: let the Meetesh phone app talk to this computer over the local network. Off until agreed. */
export default function PhonePanel() {
  const [st, setSt] = useState<PhoneStatus | null>(null);
  const [agreeing, setAgreeing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [offer, setOffer] = useState<PairOffer | null>(null);
  const [qr, setQr] = useState<string | null>(null);
  const [left, setLeft] = useState(0);

  const refresh = useCallback(() => api.phoneInfo().then(setSt).catch((e) => setError(errorText(e))), []);
  useEffect(() => {
    void refresh();
    const t = setInterval(() => void refresh(), 3000);
    return () => clearInterval(t);
  }, [refresh]);

  // The code is shown as a picture and counts down; when it runs out it is hidden (it no longer works).
  useEffect(() => {
    if (!offer) {
      setQr(null);
      return;
    }
    let live = true;
    QRCode.toDataURL(offer.uri, { margin: 1, width: 220 }).then((u) => live && setQr(u)).catch(() => live && setQr(null));
    const tick = () => {
      const s = offer.expires_at - Math.floor(Date.now() / 1000);
      setLeft(Math.max(0, s));
      if (s <= 0) setOffer(null);
    };
    tick();
    const t = setInterval(tick, 1000);
    return () => {
      live = false;
      clearInterval(t);
    };
  }, [offer]);

  async function set(on: boolean) {
    setError(null);
    try {
      setSt(await api.setPhoneEnabled(on));
      setAgreeing(false);
      if (!on) setOffer(null);
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function showCode() {
    setError(null);
    try {
      setOffer(await api.phonePairOffer());
    } catch (e) {
      setError(errorText(e));
    }
  }

  if (!st) return error ? <p className="warn small" role="alert">{error}</p> : null;
  const active = st.devices.filter((d) => !d.revoked);

  return (
    <div className="phone-panel">
      <p className="muted small">
        Use your phone as a second microphone and a small screen for the meeting: it listens by itself, you can pause it with one tap, and it shows only the
        points being discussed, hints and decisions (never the transcript). The phone and this computer talk directly over your Wi-Fi or hotspot; nothing goes
        through the internet.
      </p>
      {!st.running ? (
        agreeing ? (
          <div className="people-consent" role="group" aria-label="Allow phone connections">
            <p className="small">
              <b>What this opens.</b> While this is on, Meetesh waits for connections from other devices on your local network. A phone can connect only after
              it was paired by scanning the code shown here, and the connection is encrypted and checked against this computer's certificate. A paired phone can
              send audio into your meetings, so only pair your own phone, and remove it here if it is lost. Turn this off any time; every connection stops at once.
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
            Turn on phone connections…
          </button>
        )
      ) : (
        <>
          <p className="small">
            <b>On.</b> {st.address ? <>This computer is at {st.address}, port {st.port}.</> : <>This computer has no address on a local network: join the same Wi-Fi as the phone, or start a hotspot.</>}{" "}
            <button className="btn btn-sm" onClick={() => set(false)}>
              Turn off
            </button>
          </p>
          {offer && qr ? (
            <div className="phone-qr">
              <img src={qr} width={220} height={220} alt="Pairing code: scan it with the Meetesh phone app" />
              <p className="muted small">
                Scan this with the Meetesh phone app. It works once and stops in {Math.floor(left / 60)}:{String(left % 60).padStart(2, "0")}.
              </p>
              <button className="btn btn-sm" onClick={() => setOffer(null)}>
                Hide code
              </button>
            </div>
          ) : (
            <button className="btn btn-sm btn-primary" disabled={!st.address} onClick={showCode}>
              Pair a phone
            </button>
          )}
          <h4 className="small">Paired phones</h4>
          {active.length === 0 ? (
            <p className="muted small">No phone is paired yet.</p>
          ) : (
            <ul className="phone-list">
              {active.map((d) => (
                <li key={d.id}>
                  <span>
                    <b>{d.name}</b>{" "}
                    <span className="muted small">
                      {st.connected.includes(d.id) ? "connected now" : d.last_seen ? `last seen ${new Date(d.last_seen * 1000).toLocaleString()}` : "never connected"}
                    </span>
                  </span>
                  <button className="btn btn-sm btn-danger-text" aria-label={`Remove ${d.name}`} onClick={() => api.phoneRevoke(d.id).then(setSt, (e) => setError(errorText(e)))}>
                    Remove
                  </button>
                </li>
              ))}
            </ul>
          )}
        </>
      )}
      {st.running === false && active.length > 0 && <p className="muted small">{active.length} phone(s) stay paired while this is off.</p>}
      {error && <p className="warn small" role="alert">{error}</p>}
    </div>
  );
}
