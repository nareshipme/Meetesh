import { useCallback, useEffect, useState } from "react";
import { api, Meeting, TranscriptSegment } from "../api";
import { errorText } from "../lib/format";
import type { Notify } from "./useToasts";

/** The transcript of one meeting: saved lines, lines arriving live, and a transcription run in progress. */
export function useTranscript(meeting: Meeting, notify: Notify, onChange: () => void) {
  const [segments, setSegments] = useState<TranscriptSegment[]>([]);
  const [progress, setProgress] = useState<number | null>(null);
  // Telling the speakers apart, after the text is done.
  const [speakersProgress, setSpeakersProgress] = useState<number | null>(null);

  const load = useCallback(() => {
    api.getTranscript(meeting.id).then(setSegments).catch((e) => notify("error", errorText(e)));
  }, [meeting.id, notify]);

  useEffect(() => {
    load();
    api.activeTranscription().then((id) => setProgress(id === meeting.id ? 0 : null)).catch(() => {});
    const unProgress = api.onTranscribe((e) => {
      if (e.meeting_id !== meeting.id) return;
      if (e.done) {
        setProgress(null);
        if (e.error) notify("error", e.error);
        load();
        onChange();
      } else {
        setProgress(e.progress);
      }
    });
    // Live transcription: text arrives while the meeting is being recorded.
    const unLive = api.onLiveSegments((e) => {
      if (e.meeting_id === meeting.id) setSegments((prev) => [...prev, ...e.segments]);
    });
    const unDone = api.onLiveDone((e) => {
      if (e.meeting_id !== meeting.id) return;
      load(); // pick up the result of a gap-filling pass, if one ran
      onChange();
    });
    const unSpeakers = api.onSpeakers((e) => {
      if (e.meeting_id !== meeting.id) return;
      if (e.done) {
        setSpeakersProgress(null);
        if (e.error) notify("error", e.error);
        load(); // the lines now say who spoke
        onChange();
      } else {
        setSpeakersProgress(e.progress);
      }
    });
    return () => {
      unSpeakers.then((f) => f());
      unProgress.then((f) => f());
      unLive.then((f) => f());
      unDone.then((f) => f());
    };
  }, [meeting.id, load, notify, onChange]);

  const run = useCallback(async (modelId: string | null = null, language: string | null = null) => {
    try {
      setProgress(0);
      await api.transcribeMeeting(meeting.id, modelId, language);
    } catch (e) {
      setProgress(null);
      notify("error", errorText(e));
    }
  }, [meeting.id, notify]);

  const renameSpeaker = useCallback(
    async (speaker: number, name: string) => {
      try {
        await api.renameSpeaker(meeting.id, speaker, name);
        load();
        onChange();
      } catch (e) {
        notify("error", errorText(e));
      }
    },
    [meeting.id, load, notify, onChange],
  );

  const labelSpeakers = useCallback(async () => {
    try {
      setSpeakersProgress(0);
      await api.labelSpeakers(meeting.id);
    } catch (e) {
      setSpeakersProgress(null);
      notify("error", errorText(e));
    }
  }, [meeting.id, notify]);

  return { segments, reload: load, progress, run, transcribing: progress !== null, speakersProgress, labelSpeakers, renameSpeaker };
}
