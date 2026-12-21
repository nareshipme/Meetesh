import MeetingTags from "./MeetingTags";
import RetranscribeBar from "./RetranscribeBar";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, Meeting } from "../api";
import type { ModelLoadEvent } from "../api";
import { useAutoHints } from "../hooks/useAutoHints";
import { useFeatures } from "../hooks/useFeatures";
import { useHint } from "../hooks/useHint";
import { useLivePoints } from "../hooks/useLivePoints";
import type { Notify } from "../hooks/useToasts";
import { useTranscript } from "../hooks/useTranscript";
import { errorText, fmtDuration, fmtWhen } from "../lib/format";
import MeetingSpeakers from "./MeetingSpeakers";
import SpeakerHints from "./SpeakerHints";
import { hasSpeakers, isTwoSided, who } from "../lib/speakers";
import AssistHistory, { useAssistLog } from "./AssistHistory";
import AgendaField from "./AgendaField";
import LiveAssist from "./LiveAssist";
import Menu, { type MenuItem } from "./Menu";
import Recorder from "./Recorder";
import SummaryPanel from "./SummaryPanel";
import Tabs from "./Tabs";
import MeetingActions from "./MeetingActions";
import MeetingTracks from "./MeetingTracks";
import TranscriptList from "./TranscriptList";
import TranslateBar from "./TranslateBar";

interface Props {
  meeting: Meeting;
  recording: boolean;
  modelReady: boolean;
  /** The speaker model is downloaded. */
  speakersReady: boolean;
  /** This computer can use the speaker model at all (not an Intel Mac). */
  speakersAvailable: boolean;
  assistReady: boolean;
  assistLoad: ModelLoadEvent | undefined;
  notify: Notify;
  autoConsent: boolean;
  onConsentClosed: (started: boolean) => void;
  onChange: () => void;
  onBack: () => void;
  onDeleted: () => void;
  onOpenSettings: () => void;
  /** Open another meeting (used by hints that point at an earlier one). */
  onOpenMeeting: (id: number) => void;
  /** Open a track's page (from the tracks this meeting touched). */
  onOpenTrack: (id: number) => void;
}

type TabId = "notes" | "transcript" | "assist" | "goals" | "threads" | "actions";

export default function MeetingView(props: Props) {
  const { meeting, recording, notify, onChange, onBack, onDeleted } = props;
  const [title, setTitle] = useState(meeting.title);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [retranscribeOpen, setRetranscribeOpen] = useState(false);
  const titleRef = useRef<HTMLInputElement>(null);
  const transcript = useTranscript(meeting, notify, onChange);
  const { isActive } = useFeatures();
  // "Keep this meeting's audio" (so it can be transcribed again whatever Settings > Audio says).
  const [pinned, setPinned] = useState(false);
  useEffect(() => {
    let live = true;
    api.audioPinned(meeting.id).then((p) => live && setPinned(p)).catch(() => live && setPinned(false));
    return () => {
      live = false;
    };
  }, [meeting.id]);

  useEffect(() => {
    // A title written by the model can arrive while the user is typing their own: never overwrite that.
    if (document.activeElement !== titleRef.current) setTitle(meeting.title);
    setConfirmDelete(false);
  }, [meeting.id, meeting.title]);

  async function commitTitle() {
    const t = title.trim();
    if (!t) return setTitle(meeting.title); // never leave a meeting untitled
    if (t === meeting.title) return;
    try {
      await api.renameMeeting(meeting.id, t);
      onChange();
    } catch (e) {
      notify("error", errorText(e));
      setTitle(meeting.title);
    }
  }

  const hasAudio = meeting.duration_ms > 0;
  // The audio itself may be gone: it is deleted once the transcript is ready, unless kept (Settings > Audio).
  const audioKept = hasAudio && meeting.audio_dir !== "";
  const twoSided = isTwoSided(meeting.has_system_audio, transcript.segments);
  const labelled = twoSided || hasSpeakers(transcript.segments);
  const speakersOn = isActive("speaker_labels");

  const copyText = useCallback(async (text: string, done: string) => {
    try {
      await navigator.clipboard.writeText(text);
      notify("info", done);
    } catch {
      notify("error", "Could not copy to the clipboard");
    }
  }, [notify]);

  const items: MenuItem[] = [
    {
      label: "Copy as Markdown",
      onSelect: async () => {
        try {
          copyText(await api.meetingMarkdown(meeting.id), "Meeting copied as Markdown");
        } catch (e) {
          notify("error", errorText(e));
        }
      },
    },
    {
      label: "Export Markdown file",
      onSelect: async () => {
        try {
          notify("info", `Markdown saved to ${await api.exportMarkdown(meeting.id)}`);
        } catch (e) {
          notify("error", errorText(e));
        }
      },
    },
    ...(transcript.segments.length > 0
      ? [{ label: "Copy transcript", onSelect: () => copyText(transcript.segments.map((s) => `${fmtDuration(s.start_ms)}  ${labelled && who(s, twoSided) ? `${who(s, twoSided)}: ` : ""}${s.text}`).join("\n"), "Transcript copied") }]
      : []),
    // Offered while the audio exists, including during the recording: by default it is deleted as soon as the
    // transcript is complete, so this has to be chosen before then.
    ...(meeting.audio_dir !== ""
      ? [
          {
            label: pinned ? "Stop keeping this meeting's audio" : "Keep this meeting's audio",
            onSelect: async () => {
              try {
                await api.setAudioPinned(meeting.id, !pinned);
                setPinned(!pinned);
                notify("info", pinned ? "The audio follows Settings > Audio again" : "The audio of this meeting is kept, so it can be transcribed again");
              } catch (e) {
                notify("error", errorText(e));
              }
            },
          },
        ]
      : []),
    ...(audioKept
      ? [
          {
            label: "Export audio (WAV)",
            onSelect: async () => {
              try {
                notify("info", `Audio saved to ${await api.exportAudio(meeting.id)}`);
              } catch (e) {
                notify("error", errorText(e));
              }
            },
          },
          ...(speakersOn && transcript.segments.length > 0
            ? [
                {
                  label: hasSpeakers(transcript.segments) ? "Tell the speakers apart again" : "Tell the speakers apart",
                  disabled: !props.speakersReady || transcript.speakersProgress !== null,
                  onSelect: transcript.labelSpeakers,
                },
              ]
            : []),
          {
            label: transcript.segments.length ? "Re-transcribe" : "Transcribe",
            disabled: !props.modelReady || transcript.transcribing,
            onSelect: () => transcript.run(),
          },
          ...(transcript.segments.length
            ? [{ label: "Re-transcribe with another model or language…", disabled: !props.modelReady || transcript.transcribing, onSelect: () => setRetranscribeOpen(true) }]
            : []),
        ]
      : []),
    { label: "Delete meeting…", danger: true, separated: true, onSelect: () => setConfirmDelete(true) },
  ];

  async function remove() {
    try {
      await api.deleteMeeting(meeting.id);
      onDeleted();
    } catch (e) {
      notify("error", errorText(e));
      setConfirmDelete(false);
    }
  }

  const meta = [
    fmtWhen(meeting.created_at),
    hasAudio ? fmtDuration(meeting.duration_ms) : null,
    meeting.status === "recovered" ? "Recording was interrupted; the audio up to that point was kept" : null,
  ].filter(Boolean);

  return (
    <div className="meeting">
      <button className="back" onClick={onBack}>
        ← Meetings
      </button>

      <header className="meeting-head">
        <div className="title-row">
          <input
            ref={titleRef}
            className="title"
            aria-label="Meeting title"
            title={meeting.title_source === "model" ? "Written by the on-device model from the notes. Edit it to keep your own." : undefined}
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            onBlur={commitTitle}
            onKeyDown={(e) => {
              if (e.key === "Enter") titleRef.current?.blur();
              if (e.key === "Escape") {
                setTitle(meeting.title);
                titleRef.current?.blur();
              }
            }}
            disabled={recording}
          />
          {!recording && <Menu items={items} label="More actions" />}
        </div>
        <p className="meta">{meta.join(" · ")}</p>
        <MeetingTags meeting={meeting} notify={notify} onChange={onChange} />
        {retranscribeOpen && (
          <RetranscribeBar
            onClose={() => setRetranscribeOpen(false)}
            onStart={(m, l) => {
              setRetranscribeOpen(false);
              void transcript.run(m, l);
            }}
          />
        )}
        {confirmDelete && (
          <div className="confirm-bar" role="alert">
            <span>Delete this meeting and its audio?</span>
            <button className="btn btn-sm btn-danger" onClick={remove}>
              Delete
            </button>
            <button className="btn btn-sm" onClick={() => setConfirmDelete(false)}>
              Cancel
            </button>
          </div>
        )}
      </header>

      {recording ? <LiveView {...props} transcript={transcript} labelled={labelled} twoSided={twoSided} /> : <ReviewView {...props} transcript={transcript} labelled={labelled} twoSided={twoSided} hasAudio={hasAudio} audioKept={audioKept} />}
    </div>
  );
}

type TranscriptState = ReturnType<typeof useTranscript>;

/** While recording: the transcript fills the left, hints and goals sit in a column on the right. */
function LiveView({ meeting, modelReady, assistReady, assistLoad, notify, onChange, onOpenSettings, onOpenMeeting, autoConsent, onConsentClosed, transcript, labelled, twoSided }: Props & { transcript: TranscriptState; labelled: boolean; twoSided: boolean }) {
  const { isActive } = useFeatures();
  const hint = useHint(meeting.id, notify);
  const auto = useAutoHints(notify);
  const points = useLivePoints(meeting.id, notify);
  const assistLoading = assistLoad?.state === "loading" || assistLoad?.state === "warming";
  const blocked = !assistReady
    ? "Download a live assist model first (Settings)"
    : assistLoading
      ? "The live assist model is still loading (see the bar at the top)"
      : transcript.segments.length === 0
        ? "Nothing to base a hint on yet"
        : hint.state.kind === "working"
          ? "A hint is already being written"
          : "";

  // Cmd/Ctrl+Shift+H asks for a hint (in-app shortcut; a global hotkey comes later).
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if ((e.metaKey || e.ctrlKey) && e.shiftKey && e.key.toLowerCase() === "h" && blocked === "") {
        e.preventDefault();
        hint.request();
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [blocked, hint.request]);

  return (
    <div className="live">
      <div className="live-main">
        <Recorder key={meeting.id} meeting={meeting} recording notify={notify} autoConsent={autoConsent} onConsentClosed={onConsentClosed} onChange={onChange} />
        <div className="live-label">
          <h2>
            Transcript <span className="live-badge">{modelReady ? "Live" : ""}</span>
          </h2>
          {isActive("live_widget") && (
            <button className="btn btn-sm" title="Open a small window that stays on top of other apps and shows the latest lines. It also shows in a screen share." onClick={() => api.widgetOpen().catch((e) => notify("error", errorText(e)))}>
              Pop out captions
            </button>
          )}
        </div>
        <TranscriptList
          segments={transcript.segments}
          following
          labelled={labelled}
          twoSided={twoSided}
          empty={modelReady ? "Listening… text appears here a few seconds after you speak." : "Download the speech model (Settings) to see live text while recording."}
        />
      </div>
      <LiveAssist meeting={meeting} hint={hint} auto={auto} points={points} assistReady={assistReady} hintBlockedReason={blocked} notify={notify} onChange={onChange} onOpenSettings={onOpenSettings} onOpenMeeting={onOpenMeeting} />
    </div>
  );
}

/** After (or before) recording: tabs for the notes, the transcript and the goals. */
function ReviewView({ meeting, modelReady, onOpenTrack, assistReady, speakersReady, speakersAvailable, notify, onChange, onOpenSettings, autoConsent, onConsentClosed, transcript, labelled, twoSided, hasAudio, audioKept }: Props & { transcript: TranscriptState; labelled: boolean; twoSided: boolean; hasAudio: boolean; audioKept: boolean }) {
  const { isActive } = useFeatures(); // a hook: it must run before any early return below
  const [openActions, setOpenActions] = useState(0);
  const [tab, setTab] = useState<TabId>(meeting.summary ? "notes" : "transcript");
  const [writing, setWriting] = useState(false); // notes are being written
  // "Hide ums and repeated words" while reading the transcript (remembered; display only)
  const [cleanRead, setCleanReadRaw] = useState(() => {
    try {
      return localStorage.getItem("meetesh.cleanRead") === "1";
    } catch {
      return false;
    }
  });
  const setCleanRead = (v: boolean) => {
    setCleanReadRaw(v);
    try {
      localStorage.setItem("meetesh.cleanRead", v ? "1" : "0");
    } catch {
      /* not remembered */
    }
  };
  // "Show in English" (display only; remembered)
  const [showEnglish, setShowEnglishRaw] = useState(() => {
    try {
      return localStorage.getItem("meetesh.showEnglish") === "1";
    } catch {
      return false;
    }
  });
  const setShowEnglish = (v: boolean) => {
    setShowEnglishRaw(v);
    try {
      localStorage.setItem("meetesh.showEnglish", v ? "1" : "0");
    } catch {
      /* not remembered */
    }
  };
  const assistLog = useAssistLog(meeting.id, meeting.status);
  const picked = useRef(false); // the user chose a tab themselves: stop switching for them
  useEffect(() => {
    picked.current = false;
    setTab(meeting.summary ? "notes" : "transcript");
    setWriting(false);
  }, [meeting.id]); // eslint-disable-line react-hooks/exhaustive-deps

  // Notes start by themselves after a recording: show them, unless the user is already somewhere on purpose.
  useEffect(() => {
    const un = api.onSummary((e) => {
      if (e.meeting_id !== meeting.id) return;
      setWriting(!e.finished);
      if (!e.finished && !picked.current) setTab("notes");
    });
    return () => {
      un.then((f) => f());
    };
  }, [meeting.id]);

  // A meeting with no recording yet: record, or write goals for later.
  if (!hasAudio) {
    return (
      <div className="review-empty">
        <Recorder key={meeting.id} meeting={meeting} recording={false} notify={notify} autoConsent={autoConsent} onConsentClosed={onConsentClosed} onChange={onChange} />
        <AgendaField plain meeting={meeting} notify={notify} onChange={onChange} />
        <p className="muted">Record the meeting to get a transcript and notes.</p>
      </div>
    );
  }

  // Voices are only told apart if the speaker model was downloaded when the meeting finished; otherwise say so, rather
  // than leave "You" and "Others" (or nothing) looking like the answer.
  const speakersMissing = isActive("speaker_labels") && speakersAvailable && !speakersReady && transcript.segments.length > 0 && !hasSpeakers(transcript.segments);

  return (
    <div className="review">
      <Recorder key={meeting.id} meeting={meeting} recording={false} notify={notify} autoConsent={false} onConsentClosed={onConsentClosed} onChange={onChange} />
      <Tabs
        label="Meeting sections"
        active={tab}
        onChange={(t) => {
          picked.current = true;
          setTab(t as TabId);
        }}
        tabs={[
          { id: "notes", label: "Notes", badge: writing ? <span className="tab-dot busy" aria-label="being written" /> : undefined },
          { id: "transcript", label: "Transcript", badge: transcript.segments.length ? <span className="tab-count">{transcript.segments.length}</span> : undefined },
          ...(isActive("tracks") ? [{ id: "actions", label: "Actions", badge: openActions > 0 ? <span className="tab-count">{openActions}</span> : undefined }, { id: "threads", label: "Threads" }] : []),
          ...(assistLog.length > 0 ? [{ id: "assist", label: "Assist", badge: <span className="tab-count">{assistLog.length}</span> }] : []),
          { id: "goals", label: "Goals", badge: meeting.agenda ? <span className="tab-dot" aria-label="has text" /> : undefined },
        ]}
      />
      <div className="tab-panel" role="tabpanel" id={`panel-${tab}`} aria-labelledby={`tab-${tab}`}>
        {tab === "notes" && (
          <>
            <SummaryPanel namesKey={transcript.segments.map((x) => x.speaker_name ?? "").filter((v, i, a) => a.indexOf(v) === i).join("|")} meeting={meeting} assistReady={assistReady} notify={notify} onChange={onChange} onOpenSettings={onOpenSettings} />
          </>
        )}
        {tab === "transcript" && (
          <>
            {speakersMissing && (
              <p className="muted small speakers-note" role="note">
                Different people are not told apart in this transcript because the speaker model is not downloaded (384 MB).{" "}
                <button className="link-btn inline" onClick={onOpenSettings}>
                  Open Settings
                </button>{" "}
                to download it; meetings you record afterwards get Speaker 1, Speaker 2, ... (the audio of this one is deleted once its transcript is ready, unless you keep it in Settings &gt; Audio).
              </p>
            )}
            {transcript.speakersProgress !== null && (
              <div className="row progress-row" role="status">
                <progress value={transcript.speakersProgress} max={1} aria-label="Speakers progress" />
                <span className="muted">Telling the speakers apart… {Math.round(transcript.speakersProgress * 100)}%</span>
              </div>
            )}
            {transcript.transcribing && (
              <div className="row progress-row">
                <progress value={transcript.progress ?? 0} max={1} aria-label="Transcription progress" />
                <span className="muted">Transcribing… {Math.round((transcript.progress ?? 0) * 100)}%</span>
                <button className="btn btn-sm" onClick={() => api.cancelTranscription()}>
                  Cancel
                </button>
              </div>
            )}
            <SpeakerHints meetingId={meeting.id} segments={transcript.segments} notify={notify} onNamed={transcript.reload} />
            <MeetingSpeakers meetingId={meeting.id} version={transcript.segments} notify={notify} onRenamed={() => { transcript.reload(); onChange(); }} />
            <label className="check small clean-toggle" title="Leave out ums, uhs and repeated words while you read. The transcript itself, search, notes and exports keep the words as spoken.">
              <input type="checkbox" checked={cleanRead} onChange={(e) => setCleanRead(e.target.checked)} /> Hide ums and repeated words
            </label>
            <TranslateBar meetingId={meeting.id} segments={transcript.segments} assistReady={assistReady} show={showEnglish} onShow={setShowEnglish} reload={transcript.reload} notify={notify} />
            <TranscriptList
              clean={cleanRead}
              english={showEnglish}
              segments={transcript.segments}
              following={transcript.transcribing}
              labelled={labelled}
              twoSided={twoSided}
              onRename={transcript.renameSpeaker}
              empty={
                !audioKept ? (
                  <>No transcript, and the audio is not kept, so it cannot be transcribed now. To be able to transcribe again, choose Keep this meeting&apos;s audio in the ⋯ menu while recording, or keep audio in Settings &gt; Audio.</>
                ) : modelReady ? (
                  <>
                    No transcript yet.{" "}
                    <button className="link-btn inline" onClick={() => transcript.run()} disabled={transcript.transcribing}>
                      Transcribe this recording
                    </button>
                  </>
                ) : (
                  <>
                    Download a speech model to transcribe this recording.{" "}
                    <button className="link-btn inline" onClick={onOpenSettings}>
                      Open Settings
                    </button>
                  </>
                )
              }
            />
            {meeting.transcript_model && transcript.segments.length > 0 && <small className="muted model-note">Model: {meeting.transcript_model}</small>}
          </>
        )}
        {tab === "actions" && <MeetingActions meetingId={meeting.id} notify={notify} onOpenTrack={onOpenTrack} onOpenCount={setOpenActions} />}
        {tab === "threads" && <MeetingTracks meetingId={meeting.id} notify={notify} onOpenTrack={onOpenTrack} />}
        {tab === "assist" && <AssistHistory entries={assistLog} />}
        {tab === "goals" && <AgendaField plain meeting={meeting} notify={notify} onChange={onChange} />}
      </div>
    </div>
  );
}
