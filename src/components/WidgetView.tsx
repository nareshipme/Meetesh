import { useEffect, useRef, useState } from "react";
import { api, TranscriptSegment } from "../api";
import { errorText } from "../lib/format";

const KEEP = 12; // lines kept in the little window
const SIZES = [13, 15, 18, 22];

/** The floating live transcript: the newest lines of what is being said, in a small window that stays on top. */
export default function WidgetView() {
  const [lines, setLines] = useState<TranscriptSegment[]>([]);
  const [live, setLive] = useState(true);
  const [onTop, setOnTop] = useState(true);
  const [size, setSize] = useState(() => {
    try {
      const v = Number(localStorage.getItem("meetesh.widgetSize"));
      return SIZES.includes(v) ? v : 15;
    } catch {
      return 15;
    }
  });
  const [error, setError] = useState<string | null>(null);
  const end = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const seg = api.onLiveSegments((e) => {
      setLive(true);
      setLines((cur) => [...cur, ...e.segments].slice(-KEEP));
    });
    const done = api.onLiveDone(() => setLive(false));
    return () => {
      seg.then((f) => f());
      done.then((f) => f());
    };
  }, []);
  useEffect(() => {
    end.current?.scrollIntoView?.({ block: "end" });
  }, [lines]);

  const bigger = (d: number) => {
    const i = Math.min(SIZES.length - 1, Math.max(0, SIZES.indexOf(size) + d));
    setSize(SIZES[i]);
    try {
      localStorage.setItem("meetesh.widgetSize", String(SIZES[i]));
    } catch {
      /* not remembered */
    }
  };
  const toggleTop = async () => {
    try {
      await api.widgetSetOnTop(!onTop);
      setOnTop(!onTop);
    } catch (e) {
      setError(errorText(e));
    }
  };

  return (
    <div className="widget">
      <div className="widget-bar">
        <span className={live ? "widget-dot on" : "widget-dot"} aria-hidden /> {live ? "Live" : "Not recording"}
        <span className="widget-spacer" />
        <button className="btn btn-sm" onClick={() => bigger(-1)} aria-label="Smaller text" disabled={size === SIZES[0]}>
          A−
        </button>
        <button className="btn btn-sm" onClick={() => bigger(1)} aria-label="Larger text" disabled={size === SIZES[SIZES.length - 1]}>
          A+
        </button>
        <button className="btn btn-sm" aria-pressed={onTop} onClick={toggleTop} title="Keep this window above other apps">
          {onTop ? "Pinned" : "Pin"}
        </button>
        <button className="btn btn-sm" onClick={() => api.widgetClose().catch((e) => setError(errorText(e)))}>
          Close
        </button>
      </div>
      <div className="widget-body" style={{ fontSize: size }} role="log" aria-live="polite">
        {lines.length === 0 ? <p className="muted">Waiting for the next words…</p> : lines.map((s, i) => <p key={`${s.start_ms}-${i}`}>{s.text}</p>)}
        <div ref={end} />
      </div>
      {error && <div className="widget-error">{error}</div>}
    </div>
  );
}
