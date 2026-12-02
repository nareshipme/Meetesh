import { useState, type ReactNode } from "react";
import type { TranscriptSegment } from "../api";
import { useFollowBottom } from "../hooks/useFollowBottom";
import { fmtDuration } from "../lib/format";
import { MAX_SPEAKER_NAME, who, whoClass } from "../lib/speakers";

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
}

/** The transcript lines in a scrolling box that stays on the newest line while it grows. */
export default function TranscriptList({ segments, following, empty, labelled, twoSided, onRename }: Props) {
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
            {segments.map((s, i) => {
              const name = labelled ? who(s, twoSided) : null;
              return (
                <li key={`${s.start_ms}-${i}`}>
                  <time>{fmtDuration(s.start_ms)}</time>
                  <span>
                    {name && onRename && s.speaker !== undefined && s.speaker !== null ? (
                      editing === i ? (
                        <input
                          className="who-input"
                          autoFocus
                          maxLength={MAX_SPEAKER_NAME}
                          defaultValue={s.speaker_name ?? ""}
                          placeholder={`Speaker ${s.speaker + 1}`}
                          aria-label={`Name for Speaker ${s.speaker + 1}`}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") finish(s.speaker as number, e.currentTarget.value, true);
                            if (e.key === "Escape") finish(s.speaker as number, "", false);
                          }}
                          onBlur={(e) => finish(s.speaker as number, e.currentTarget.value, e.currentTarget.value !== (s.speaker_name ?? ""))}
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

