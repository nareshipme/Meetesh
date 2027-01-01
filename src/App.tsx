import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "./api";
import MeetingView from "./components/MeetingView";
import ListeningBar from "./components/ListeningBar";
import LoadingBanner from "./components/LoadingBanner";
import SettingsDialog from "./components/SettingsDialog";
import SetupCard from "./components/SetupCard";
import Sidebar from "./components/Sidebar";
import Toasts from "./components/Toasts";
import { useMeetings } from "./hooks/useMeetings";
import { useAutoHints } from "./hooks/useAutoHints";
import { useListening } from "./hooks/useListening";
import { useModels } from "./hooks/useModels";
import { useToasts } from "./hooks/useToasts";
import { errorText } from "./lib/format";
import { useFeatures } from "./hooks/useFeatures";
import Home from "./components/Home";
import ImportDialog from "./components/ImportDialog";
import TracksView from "./components/TracksView";
import ChatView from "./components/ChatView";
import SpeakersView from "./components/SpeakersView";
import { loadProfileNames } from "./components/ProfilePanel";
import { useTrackSummaries } from "./hooks/useTrackSummaries";

export default function App() {
  const { toasts, notify, dismiss } = useToasts();

  // Said here and not in the recorder: the person may be looking at another meeting.
  useEffect(() => {
    const un = api.onMicrophone((name) =>
      name === null
        ? notify("error", "No microphone is connected, so nothing you say is recorded. Connect one and the recording carries on by itself.", "microphone")
        : notify("info", `The microphone changed. Now recording from ${name}.`, "microphone"),
    );
    // Both stay until dismissed: sound was lost either way, and the person may be away from the window.
    const unSaved = api.onNotSaved((why) =>
      notify(
        "error",
        why === null
          ? "The recording is being saved again. The sound in between is missing from it."
          : `The sound of this recording is not being saved. ${why} Meetesh keeps trying and carries on by itself once it can.`,
        "saving",
      ),
    );
    return () => {
      un.then((f) => f());
      unSaved.then((f) => f());
    };
  }, [notify]);

  const tracksOn = useFeatures().isActive("tracks");
  const { meetings, recordingId, transcribingId, refresh } = useMeetings(notify);
  const models = useModels(notify);
  const autoHints = useAutoHints(notify);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const openSettings = useCallback(() => setSettingsOpen(true), []);
  const closeSettings = useCallback(() => setSettingsOpen(false), []);
  const [selectedId, setSelectedIdRaw] = useState<number | null>(null);
  const [tracksOpen, setTracksOpen] = useState(false);
  useEffect(() => {
    void loadProfileNames(); // the names that count as "me" in action items
  }, []);
  const [chatOpen, setChatOpen] = useState(false);
  const [speakersOpen, setSpeakersOpen] = useState(false);
  const [trackFocus, setTrackFocus] = useState<number | null>(null);
  const trackSummaries = useTrackSummaries();
  // Opening a meeting leaves the tracks page.
  const setSelectedId = useCallback((v: number | null | ((cur: number | null) => number | null)) => {
    setSelectedIdRaw(v);
    setTracksOpen(false);
    setChatOpen(false);
    setSpeakersOpen(false);
  }, []);
  // A meeting started or ended by itself: read the list again, and show the new one if nothing is open.
  const listening = useListening(
    notify,
    useCallback(
      (id: number | null) => {
        refresh();
        if (id !== null) setSelectedId((cur) => cur ?? id);
      },
      [refresh],
    ),
  );
  // The first-run setup stays until the person has gone past it once (or skipped it).
  const [setupDone, setSetupDone] = useState(() => {
    try {
      return localStorage.getItem("meetesh.setupDone") === "yes";
    } catch {
      return false;
    }
  });
  const finishSetup = useCallback(() => {
    setSetupDone(true);
    try {
      localStorage.setItem("meetesh.setupDone", "yes");
    } catch {
      /* the card then shows again next time, which is harmless */
    }
  }, []);
  // A meeting just created by "New recording": its consent notice opens straight away.
  const [pendingConsent, setPendingConsent] = useState<{ id: number; title: string } | null>(null);

  const selected = meetings.find((m) => m.id === selectedId) ?? null;
  // First run: the setup card has the whole window on a narrow screen too.
  const showSetup = selected === null && meetings.length === 0 && !setupDone;

  /** `recording`: also open the consent notice, so one confirmation starts recording. */
  const createMeeting = useCallback(
    async (recording: boolean) => {
      if (recording && recordingId !== null) {
        // Only one recording at a time: go to the one in progress.
        setSelectedId(recordingId);
        notify("info", "A recording is already in progress");
        return;
      }
      try {
        const m = await api.createMeeting();
        await refresh();
        setSelectedId(m.id);
        setPendingConsent(recording ? { id: m.id, title: m.title } : null);
      } catch (e) {
        notify("error", errorText(e));
      }
    },
    [refresh, notify, recordingId],
  );
  const newRecording = useCallback(() => createMeeting(true), [createMeeting]);
  const newNotes = useCallback(() => createMeeting(false), [createMeeting]);

  // Importing an audio file: the dialog, or a file dropped on the window.
  const [importOpen, setImportOpen] = useState(false);
  const [importing, setImporting] = useState(false);
  const importFile = useCallback(
    async (path: string) => {
      setImporting(true);
      try {
        const m = await api.importAudio(path);
        await refresh();
        setSelectedId(m.id);
        setImportOpen(false);
        notify("info", "Importing the audio. The transcript follows when it is read.");
      } catch (e) {
        notify("error", errorText(e));
      } finally {
        setImporting(false);
      }
    },
    [refresh, notify],
  );
  useEffect(() => {
    const subs = [
      api.onImport((e) => {
        if (e.done) {
          void refresh();
          if (e.error) notify("error", e.error);
        }
      }),
      api.onFileDrop((paths) => paths[0] && void importFile(paths[0])),
    ];
    return () => subs.forEach((u) => u.then((f) => f()));
  }, [refresh, notify, importFile]);

  // Cmd/Ctrl+N starts a new recording; Cmd/Ctrl+, opens Settings.
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if ((e.metaKey || e.ctrlKey) && !e.shiftKey && e.key.toLowerCase() === "n") {
        e.preventDefault();
        newRecording();
      }
      if ((e.metaKey || e.ctrlKey) && e.key === ",") {
        e.preventDefault();
        setSettingsOpen(true);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [newRecording]);

  // The menu bar / tray icon: New recording and Settings open here; start and stop elsewhere refresh the list.
  const latest = useRef({ newRecording, refresh });
  latest.current = { newRecording, refresh };
  useEffect(() => {
    const subs = [
      api.onTrayNewRecording(() => latest.current.newRecording()),
      api.onTraySettings(() => setSettingsOpen(true)),
      api.onTrayOpenMeeting((id) => setSelectedId(id)),
      api.onRecordingChanged(() => latest.current.refresh()),
    ];
    return () => subs.forEach((u) => u.then((f) => f()));
  }, []);

  /** The consent notice of an auto-opened meeting was closed. If it was cancelled and nothing was
   *  entered, remove the empty meeting so cancelling leaves no clutter behind. */
  const onConsentClosed = useCallback(
    async (started: boolean) => {
      const p = pendingConsent;
      setPendingConsent(null);
      if (!p || started) return;
      const m = meetings.find((x) => x.id === p.id);
      if (m && m.title === p.title && m.agenda === "" && m.duration_ms === 0 && m.status === "stopped") {
        try {
          await api.deleteMeeting(p.id);
          setSelectedId(null);
          refresh();
        } catch {
          /* leaving an empty meeting behind is harmless */
        }
      }
    },
    [pendingConsent, meetings, refresh],
  );

  const openTrack = (id: number) => {
    setSelectedIdRaw(null);
    setChatOpen(false);
    setSpeakersOpen(false);
    setTracksOpen(true);
    setTrackFocus(id);
  };

  return (
    <div className="app">
      <Sidebar
        meetings={meetings}
        selectedId={selectedId}
        recordingId={recordingId}
        transcribingId={transcribingId}
        models={models}
        onSelect={(id) => (id < 0 ? (setSelectedId(null), undefined) : setSelectedId(id))}
        onDeleteMany={async (ids) => {
          try {
            await api.deleteMeetings(ids);
            if (selectedId !== null && ids.includes(selectedId)) setSelectedId(null);
            refresh();
          } catch (e) {
            notify("error", errorText(e));
            throw e;
          }
        }}
        onChanged={refresh}
        notify={notify}
        onNewRecording={newRecording}
        onNewNotes={newNotes}
        onImport={() => setImportOpen(true)}
        onOpenSettings={openSettings}
        onOpenChat={() => {
          setSelectedIdRaw(null);
          setTracksOpen(false);
          setSpeakersOpen(false);
          setChatOpen(true);
        }}
        chatOpen={chatOpen}
        onOpenSpeakers={() => {
          setSelectedIdRaw(null);
          setTracksOpen(false);
          setChatOpen(false);
          setSpeakersOpen(true);
        }}
        speakersOpen={speakersOpen}
        onOpenTracks={(id) => {
          setSelectedIdRaw(null);
          setChatOpen(false);
          setSpeakersOpen(false);
          setTracksOpen(true);
          setTrackFocus(id ?? null);
        }}
        tracksOpen={tracksOpen}
        tracks={trackSummaries}
        listenMode={listening.state.mode}
        hidden={selected !== null || showSetup || tracksOpen || chatOpen || speakersOpen}
      />
      <main className={selected || showSetup || tracksOpen || chatOpen || speakersOpen ? "main" : "main hide-on-mobile"}>
        <LoadingBanner ms={models} />
        <ListeningBar
          state={listening.state}
          onTurnOn={() => listening.turnOn()}
          onTurnOff={listening.turnOff}
          onPause={listening.pause}
          onResume={listening.resume}
          onOpenMeeting={setSelectedId}
          viewingId={selectedId}
        />
        {speakersOpen ? (
          <SpeakersView notify={notify} onOpenMeeting={setSelectedId} onBack={() => setSpeakersOpen(false)} />
        ) : chatOpen ? (
          <ChatView notify={notify} recording={recordingId !== null} onOpenMeeting={setSelectedId} onBack={() => setChatOpen(false)} />
        ) : tracksOpen ? (
          <TracksView focusId={trackFocus} notify={notify} onOpenMeeting={setSelectedId} onBack={() => setTracksOpen(false)} />
        ) : selected ? (
          <MeetingView
            meeting={selected}
            recording={recordingId === selected.id}
            modelReady={models.speechInstalled}
            speakersReady={models.speakersInstalled}
            speakersAvailable={models.models.some((m) => m.role === "diarize")}
            assistReady={models.assistInstalled}
            assistLoad={models.assistLoad}
            notify={notify}
            autoConsent={pendingConsent?.id === selected.id}
            onConsentClosed={onConsentClosed}
            onChange={refresh}
            onOpenSettings={openSettings}
            onOpenMeeting={setSelectedId}
            onOpenTrack={openTrack}
            onBack={() => setSelectedId(null)}
            onDeleted={() => {
              setSelectedId(null);
              refresh();
            }}
          />
        ) : (
          showSetup ? (
            <SetupCard
              ms={models}
              onRecord={() => {
                finishSetup();
                newRecording();
              }}
              onNotesOnly={() => {
                finishSetup();
                newNotes();
              }}
              onSkip={finishSetup}
            />
          ) : (
            <Home
              meetings={meetings}
              tracksOn={tracksOn}
              onOpenMeeting={setSelectedId}
              onOpenTrack={openTrack}
              onNewRecording={newRecording}
              onNewNotes={newNotes}
              notify={notify}
            />
          )
        )}
      </main>
      {settingsOpen && <SettingsDialog ms={models} auto={autoHints} onClose={closeSettings} />}
      {importOpen && <ImportDialog busy={importing} onImport={importFile} onClose={() => setImportOpen(false)} />}
      <Toasts toasts={toasts} onDismiss={dismiss} />
    </div>
  );
}
