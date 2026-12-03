import { useCallback, useEffect, useState } from "react";
import { api, PeopleState, Suggestion, TranscriptSegment } from "../api";
import { errorText } from "../lib/format";
import { speakerLabel } from "../lib/speakers";
import type { Notify } from "../hooks/useToasts";

interface Props {
  meetingId: number;
  segments: TranscriptSegment[];
  notify: Notify;
  /** The transcript changed (a name was given): reload it. */
  onNamed: () => void;
}

/** Above the transcript: "Speaker 2 sounds like Priya [Yes] [No]" and "Remember this voice". Only with People on. */
export default function SpeakerHints({ meetingId, segments, notify, onNamed }: Props) {
  const [people, setPeople] = useState<PeopleState | null>(null);
  const [suggestions, setSuggestions] = useState<Suggestion[]>([]);
  const [voices, setVoices] = useState<number[]>([]);

  const refresh = useCallback(() => {
    api
      .peopleState()
      .then((p) => {
        setPeople(p);
        if (!p.enabled) {
          setSuggestions([]);
          setVoices([]);
          return;
        }
        api.speakerSuggestions(meetingId).then(setSuggestions).catch(() => {});
        api.meetingVoiceSpeakers(meetingId).then(setVoices).catch(() => {});
      })
      .catch(() => {});
  }, [meetingId]);

  useEffect(refresh, [refresh, segments]);

  if (!people?.enabled) return null;

  const act = async (f: () => Promise<unknown>, after?: () => void) => {
    try {
      await f();
      after?.();
      refresh();
    } catch (e) {
      notify("error", errorText(e));
    }
  };

  // Speakers named in this meeting whose voice is stored but not yet remembered under that name.
  const known = new Set(people.people.map((p) => p.name.toLowerCase()));
  const named = new Map<number, string>();
  for (const s of segments) if (s.speaker != null && s.speaker_name && voices.includes(s.speaker)) named.set(s.speaker, s.speaker_name);
  const toRemember = [...named.entries()].filter(([, n]) => !known.has(n.toLowerCase()));

  if (suggestions.length === 0 && toRemember.length === 0) return null;
  return (
    <div className="speaker-hints" aria-label="Voice suggestions">
      {suggestions.map((s) => (
        <p className="small speaker-hint" key={`s${s.speaker}`}>
          {speakerLabel(s.speaker)} sounds like <b>{s.name}</b>
          <button className="btn btn-sm btn-primary" onClick={() => act(() => api.confirmVoice(meetingId, s.speaker, s.person_id), onNamed)}>
            Yes
          </button>
          <button className="btn btn-sm" onClick={() => act(() => api.dismissVoice(meetingId, s.speaker, s.person_id))}>
            No
          </button>
        </p>
      ))}
      {toRemember.map(([speaker, name]) => (
        <p className="small speaker-hint" key={`r${speaker}`}>
          Remember <b>{name}</b>'s voice for next time?
          <button className="btn btn-sm" onClick={() => act(() => api.rememberVoice(meetingId, speaker, name))}>
            Remember this voice
          </button>
        </p>
      ))}
    </div>
  );
}
