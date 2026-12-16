import { useState, type ReactNode } from "react";
import type { TranscriptSegment } from "../api";
import { useFollowBottom } from "../hooks/useFollowBottom";
import { fmtDuration } from "../lib/format";
import { cleanFillers } from "../lib/fillers";
import { MAX_SPEAKER_NAME, speakerKey, who, whoClass } from "../lib/speakers";

interface Props {
  segments: TranscriptSegment[];
  /** Follow the newest line (while recording or transcribing). */
  following: boolean;
  /** Shown instead of the list when there are no lines. */
  empty: ReactNode;
  /** Label the lines: You / Others when both sides of a call were recorded, Speaker N when speakers were told apart. */
  labelled: boolean;
  /** Both the microphone and the other participants were recorded. */
  twoSided: boolean;
  /** Give a speaker a name in this meeting (an empty name goes back to "Speaker N"). Omit where it makes no sense (live). */
  onRename?: (speaker: number, name: string) => void;
  /** Show the lines without ums, uhs and repeated words (display only). */
  clean?: boolean;
}

/** The transcript lines in a scrolling box that stays on the newest line while it grows. */
export default function TranscriptList({ segments, following, empty, labelled, twoSided, onRename, clean }: Props) {
  const follow = useFollowBottom<HTMLDivElement>(following, [segments]);
  // The line whose speaker name is being edited.
  const [editing, setEditing] = useState<number | null>(null);
  const finish = (speaker: number, value: string, save: boolean) => {
    setEditing(null);
    if (save && onRename) onRename(speaker, value);
  };
  return (
    <div className="transcript-wrap">
      <div className="transcript-body" ref={follow.ref} onScroll={follow.onScroll}>
        {segments.length > 0 ? (
          <ol className="segments">
            {segments.map((seg, i) => {
              const s = clean ? { ...seg, text: cleanFillers(seg.text) } : seg;
              if (clean && s.text === "") return null; // only a hesitation: nothing to read
              const name = labelled ? who(s, twoSided) : null;
              const key = speakerKey(s, twoSided);
              return (
                <li key={`${s.start_ms}-${i}`}>
                  <time>{fmtDuration(s.start_ms)}</time>
                  <span>
                    {name && onRename && key !== null ? (
                      editing === i ? (
                        <input
                          className="who-input"
                          autoFocus
                          maxLength={MAX_SPEAKER_NAME}
                          defaultValue={s.speaker_name ?? ""}
                          placeholder={s.speaker !== undefined && s.speaker !== null ? `Speaker ${s.speaker + 1}` : "Others"}
                          aria-label="Name for this speaker"
                          onKeyDown={(e) => {
                            if (e.key === "Enter") finish(key, e.currentTarget.value, true);
                            if (e.key === "Escape") finish(key, "", false);
                          }}
                          onBlur={(e) => finish(key, e.currentTarget.value, e.currentTarget.value !== (s.speaker_name ?? ""))}
                        />
                      ) : (
                        <button className={`who who-button ${whoClass(s)}`} title="Click to name this speaker" onClick={() => setEditing(i)}>
                          {name}
                        </button>
                      )
                    ) : (
                      name && <b className={`who ${whoClass(s)}`}>{name}</b>
                    )}
                    {s.text}
                  </span>
                </li>
              );
            })}
          </ol>
        ) : (
          <p className="muted empty">{empty}</p>
        )}
      </div>
      {follow.behind && (
        <button className="btn btn-sm btn-primary jump-latest" onClick={follow.jump}>
          ↓ Latest
        </button>
      )}
    </div>
  );
}

