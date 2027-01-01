/**
 * Development-only fake backend so the UI can be developed and screenshotted in a plain browser
 * (no Tauri, no microphone, no model). Open http://localhost:1420/?mock after `npm run dev`.
 *
 *   ?mock            two sample meetings, speech model installed
 *   ?mock=empty      no meetings
 *   ?mock=nomodel    neither model downloaded
 *   ?mock=noassist   speech model installed, live-assist model not downloaded
 *   ?mock=partial    live-assist download was paused at 42% earlier
 *   ?mock=loading    models installed; live assist stays stuck at "Loading 42%"
 *   ?mock=loadfail   live assist fails to load until you press Retry
 *   ?mock=gpufail    live assist loads, but the GPU failed so the CPU is used
 *   ?mock=nosystem   system-audio capture unavailable (like Linux)
 *   ?mock=sysfail    system-audio capture is asked for but fails (permission denied)
 *   ?mock=nogpu      the app was built without a GPU backend
 *   ?mock=sumfail    writing the meeting notes fails
 *   ?mock=dlfail     the first live-assist download fails at 40% (Retry works)
 *
 * Never bundled into production builds: main.tsx imports it only when `import.meta.env.DEV`.
 */
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { Meeting, TranscriptSegment } from "./api";

const now = () => Math.floor(Date.now() / 1000);

const SAMPLE_LINES = [
  "Okay, hello.",
  "I'm going to join this meeting and I would like to",
  "talk more about the certain topic that I am looking for.",
  "Let's discuss the topic. Today I'm building Meetesh.",
  "It has live transcription and then it also gives you hints.",
  "You can replay the audio and copy the transcript.",
];

const SAMPLE_NOTES = `## Summary
The team talked through the plan for Meetesh: live transcription, hints from an on-device model, and replaying and copying the transcript.

## Decisions
- Keep everything on the device
- Ship live transcription before summaries

## Action items
- Sam writes the release notes by Thursday
- Check the transcript on a real call`;

const CATALOG = [
  { id: "whisper-tiny.en", role: "asr", name: "Whisper Tiny (English)", description: "Fastest, lowest accuracy.", size: 77_704_715, license: "MIT" },
  { id: "whisper-base.en", role: "asr", name: "Whisper Base (English)", description: "Good balance of speed and accuracy for most laptops.", size: 147_964_211, license: "MIT" },
  { id: "whisper-small.en-q5_1", role: "asr", name: "Whisper Small (English, compact)", description: "More accurate than Base, about twice as slow.", size: 190_098_681, license: "MIT" },
  { id: "whisper-small-q5_1", role: "asr", name: "Whisper Small (many languages, compact)", description: "Understands about 100 languages, among them English, Hindi, Telugu, Chinese and French. The smallest multilingual choice: fine for French and Chinese, noticeably weaker for Hindi and weakest for Telugu.", size: 190_085_487, license: "MIT" },
  { id: "whisper-medium-q5_0", role: "asr", name: "Whisper Medium (many languages)", description: "Same languages as Small with fewer wrong words, notably for Hindi and Telugu, and about three times slower.", size: 539_212_467, license: "MIT" },
  { id: "whisper-large-v3-turbo-q5_0", role: "asr", name: "Whisper Large v3 Turbo (many languages)", description: "Large-model accuracy with a smaller, faster decoder. A good first thing to try for Hindi, Chinese and French.", size: 574_041_195, license: "MIT" },
  { id: "parakeet-tdt-0.6b-v3-int8", role: "asr", name: "Parakeet TDT 0.6B v3 (25 European languages)", description: "NVIDIA's speech model: fast, writes punctuation, detects the language. On our synthetic test speech it makes fewer errors than Whisper Base on normal audio, but did worse on very faint, distant microphones. 670 MB. Does not cover Hindi or other Indian languages.", size: 670_479_942, license: "CC-BY-4.0" },
  { id: "gemma-3-1b-it", role: "assist", name: "Gemma 3 1B (fast)", description: "About 1.5 times faster and under 1 GB of memory, but hints are more generic.", size: 806_058_272, license: "Gemma terms" },
  { id: "gemma-4-e2b-it", role: "assist", name: "Gemma 4 E2B", description: "The default: good hints, needs about 4 GB of memory.", size: 3_106_738_272, license: "Apache-2.0" },
  { id: "gemma-3-4b-it", role: "assist", name: "Gemma 3 4B", description: "Larger and about 2 times slower than Gemma 4 E2B; offered as an alternative.", size: 2_489_894_016, license: "Gemma terms" },
  { id: "sortformer-v3", role: "diarize", name: "Speaker labels (NVIDIA Sortformer v3, up to 8 speakers)", description: "Tells the speakers of a finished meeting apart. Measured on synthetic voices only; not yet tried on real meetings. 384 MB.", size: 402_167_515, license: "OpenMDW-1.1" },
  { id: "wespeaker-resnet34", role: "voiceprint", name: "Voice fingerprints (WeSpeaker ResNet34)", description: "Makes a short numeric fingerprint of each voice so a speaker you named once can be suggested in later meetings. 25 MB.", size: 26_534_127, license: "Apache-2.0" },
] as const;

export function installMock(variant: string) {
  let nextId = 6;
  let recordingId: number | null = null;
  let modelInstalled = !["nomodel", "fresh"].includes(variant);
  let assistInstalled = !["nomodel", "noassist", "partial", "dlfail", "fresh"].includes(variant);
  let hintBusy = false;
  const extraInstalled = new Set<string>(variant === "speakersready" ? ["sortformer-v3"] : variant === "peopleready" ? ["sortformer-v3", "wespeaker-resnet34"] : []);
  const sel = { asr: "whisper-base.en", assist: "gemma-4-e2b-it", summary: "" };
  let speechLanguage = "auto";
  const isInstalled = (id: string) => (id === "whisper-base.en" ? modelInstalled : id === "gemma-4-e2b-it" ? assistInstalled : extraInstalled.has(id));
  const selectedId = (slot: "asr" | "assist" | "summary") => (slot === "summary" ? sel.summary || sel.assist : sel[slot]);
  const currentSelection = () => ({ asr: sel.asr, assist: sel.assist, summary: sel.summary || sel.assist, summary_follows_hints: sel.summary === "" });
  const ASSIST_ID = "gemma-4-e2b-it";
  const SIZES: Record<string, number> = Object.fromEntries(CATALOG.map((c) => [c.id, c.size]));
  const partial: Record<string, number> = Object.fromEntries(CATALOG.map((c) => [c.id, c.id === ASSIST_ID && variant === "partial" ? Math.round(3_106_738_272 * 0.42) : 0]));
  const runtime: Record<string, any> = {};
  let dlTimer: number | undefined;
  let dlFailedOnce = false;
  let loadFailedOnce = false;
  let timers: number[] = [];
  const transcripts = new Map<number, TranscriptSegment[]>();

  const meeting = (id: number, title: string, ageSec: number, extra: Partial<Meeting> = {}): Meeting => ({
    id,
    title,
    created_at: now() - ageSec,
    summary: "",
    summary_model: "",
    title_source: "default",
    transcript_model: "",
    agenda: "",
    status: "stopped",
    duration_ms: 0,
    audio_dir: "",
    has_system_audio: false,
    starred: false,
    category: "",
    labels: [],
    ...extra,
  });

  const meetings: Meeting[] =
    variant === "empty" || variant === "fresh"
      ? []
      : [
          meeting(2, "Weekly product sync", 3600 * 3, { duration_ms: 52_000, title_source: "user", transcript_model: "whisper-base.en", audio_dir: variant === "noaudio" ? "" : "/tmp/2", has_system_audio: true, summary: SAMPLE_NOTES, summary_model: "gemma-4-e2b-it" }),
          meeting(1, "Meeting on Fri 20 Nov, 4:40 PM", 3600 * 30, { duration_ms: 1_805_000, status: "recovered", audio_dir: "/tmp/1" }),
          meeting(3, "Acme customer call", 3600 * 24 * 5, { duration_ms: 1_200_000, title_source: "user", category: "Customer", labels: ["Acme"], starred: true }),
          meeting(4, "Daily stand-up", 3600 * 24 * 12, { duration_ms: 600_000, title_source: "user", category: "Stand-up" }),
          meeting(5, "Quarterly planning", 3600 * 24 * 45, { duration_ms: 3_600_000, title_source: "user", category: "Planning", labels: ["q4"] }),
        ];
  transcripts.set(
    2,
    SAMPLE_LINES.map((text, i) => ({ start_ms: 2000 + i * 7000, end_ms: 6000 + i * 7000, text, source: i % 3 === 1 ? "mic" : "system" })),
  );

  // A call in Hindi, Telugu and English, to try "Translate to English" (the mock translates from this table).
  const TRANSLATIONS: Record<string, string> = {
    "नमस्ते, आज हम लॉन्च की तारीख पर बात करेंगे।": "Hello, today we will talk about the launch date.",
    "శుక్రవారం launch చేద్దాం, టెస్టింగ్ పూర్తయితే.": "Let's launch on Friday, if testing is finished.",
    "ठीक है, मैं रिलीज़ नोट्स गुरुवार तक भेज दूँगा।": "Okay, I will send the release notes by Thursday.",
  };
  transcripts.set(3, [
    { start_ms: 1000, end_ms: 5000, text: "नमस्ते, आज हम लॉन्च की तारीख पर बात करेंगे।", source: "system" },
    { start_ms: 6000, end_ms: 9000, text: "Sounds good, go ahead.", source: "mic" },
    { start_ms: 10000, end_ms: 14000, text: "శుక్రవారం launch చేద్దాం, టెస్టింగ్ పూర్తయితే.", source: "system" },
    { start_ms: 15000, end_ms: 19000, text: "ठीक है, मैं रिलीज़ नोट्स गुरुवार तक भेज दूँगा।", source: "system" },
  ]);

  const net = { proxy: "", mirror: "" };
  const online = { enabled: false, auto: false, preset: "openrouter", base_url: "", auth_header: "", model: "", has_key: false };
  const ONLINE_PRESETS = [
    { id: "openrouter", name: "OpenRouter (free models)", base_url: "https://openrouter.ai/api/v1", model: "", free_only: true, note: "Create a key at openrouter.ai/keys. Free models are shared and often slow down or refuse for a while; Meetesh retries. Free models may keep or learn from what you send, depending on the model's provider." },
    { id: "sarvam", name: "Sarvam", base_url: "https://api.sarvam.ai/v1", model: "sarvam-105b", free_only: false, note: "Key from dashboard.sarvam.ai. Good for Indian languages." },
    { id: "custom", name: "Other (OpenAI-compatible)", base_url: "", model: "", free_only: false, note: "Any server that accepts the OpenAI chat completions format: OpenAI, Groq, Together, or Ollama on this computer (http://localhost:11434/v1)." },
  ];
  // Features: a copy of the core's list, enough for the UI checks.
  const FEATS: { id: string; name: string; description: string; group: string; def: boolean; needs: string[]; setup?: string; privacy?: string }[] = [
    { id: "system_audio", name: "Hear the other participants", description: "Record what this computer plays (a call) as a second track, so the transcript can say You and Others.", group: "recording", def: true, needs: [], privacy: "Records everything this computer plays during a meeting. Tell the people on the call." },
    { id: "listen_mode", name: "Listen for meetings by itself", description: "While the app is open, notice when people start talking and record the meeting without you pressing anything; stop after a long silence. Nothing is saved while nobody talks.", group: "recording", def: false, needs: [], setup: "Turn it on from the bar at the top of the window: it asks you to confirm what listening does.", privacy: "The microphone stays open whenever the app is open and listening is on, so anyone talking nearby can be recorded." },
    { id: "speaker_labels", name: "Tell the speakers apart", description: "After a meeting, work out who spoke which line and show Speaker 1, Speaker 2 instead of just Others. Needs the speaker model (384 MB, in Settings > Models). The audio is looked at on this device, and is kept until this is done.", group: "notes", def: true, needs: [] },
    { id: "live_hints", name: "Hints", description: "A Hint button (and shortcut) that writes a short suggestion from the last few minutes, using the on-device model.", group: "hints", def: true, needs: [] },
    { id: "auto_hints", name: "Automatic hints", description: "Offers a hint by itself when the other side asks a question, and optionally after a pause.", group: "hints", def: false, needs: ["live_hints"] },
    { id: "hint_memory", name: "Hints remember earlier meetings", description: "Lets a hint use short excerpts from your other meetings when they talk about the same thing.", group: "hints", def: true, needs: ["live_hints"] },
    { id: "live_widget", name: "Floating live transcript", description: "A small window you can pop out from the live screen that stays on top of other apps and shows the last lines of the transcript.", group: "notes", def: false, needs: [], privacy: "The window shows live text on your screen; it can appear in a screen share or recording. Nothing is sent anywhere." },
    { id: "chat", name: "Chat with Meetesh", description: "Ask questions about your meetings and get answers with the places they came from.", group: "notes", def: true, needs: [] },
    { id: "live_points", name: "Live points", description: "A short list of what is being discussed, updated about once a minute while recording. Uses the processor for part of each minute.", group: "hints", def: true, needs: [] },
    { id: "auto_notes", name: "Write notes automatically", description: "After a meeting, write its summary, decisions and action items by itself. Off: only when you click \"Write meeting notes\".", group: "notes", def: true, needs: [] },
    { id: "auto_category", name: "Suggest a category for each meeting", description: "After a meeting's notes are written, work out a category from its title and opening words and show it on the meeting for you to accept or dismiss. It never sets a category by itself.", group: "notes", def: false, needs: [] },
    { id: "auto_titles", name: "Name meetings from their notes", description: "Give a meeting a short title from its notes, unless you named it yourself.", group: "notes", def: true, needs: [] },
    { id: "online_notes", name: "Write notes with an online model", description: "Use a bigger online model (OpenRouter, Sarvam, ...) for meeting notes and titles.", group: "privacy", def: false, needs: [], setup: "Set up the provider, key and consent under Settings > Meeting notes written online.", privacy: "Sends the transcript text of a meeting to the provider you choose. Audio is never sent." },
    { id: "mcp", name: "Let other apps read my meetings", description: "Lets an AI app you set up ask Meetesh for your meetings, live captions, notes and search, through MCP, a command or a local web address. Read-only.", group: "privacy", def: false, needs: [], setup: "Turn it on under Settings > Other apps: it shows what the connected app can see and the line to add to it.", privacy: "Any program that can run Meetesh on this computer can then read your meeting transcripts and notes while this is on." },
    { id: "people", name: "Remember voices", description: "Remember how a person's voice sounds, so the next meeting can suggest their name for a speaker. You confirm every name. Needs the voice fingerprint model.", group: "privacy", def: true, needs: ["speaker_labels"], setup: "On by default, but nothing is kept until you install the voice fingerprint model and name a speaker.", privacy: "Keeps a numeric fingerprint of each voice you name. It is biometric data; it stays on this computer and you can delete it any time." },
  ];
  const featOn: Record<string, boolean> = variant === "peopleready" ? { people: true } : {};
  const isOn = (id: string): boolean => (id === "online_notes" ? online.enabled : id === "auto_hints" ? autoHints !== "off" : id === "live_points" ? livePointsOn : id === "system_audio" ? perm.systemAudioOn : id === "listen_mode" ? listenState.mode !== "off" : featOn[id] ?? FEATS.find((f) => f.id === id)!.def);
  const isAct = (id: string): boolean => isOn(id) && FEATS.find((f) => f.id === id)!.needs.every(isAct);
  let people: { id: number; name: string; samples: number }[] = variant === "peopleready" ? [{ id: 1, name: "Priya", samples: 3 }, { id: 2, name: "Sam", samples: 1 }] : [];
  const dismissed = new Set<string>();
  let apiOn = false;
  let apiKey = "a1b2c3";
  const mcpInfo = () => {
    const command = "/Applications/Meetesh.app/Contents/MacOS/meetesh";
    const on = isAct("mcp") && apiOn;
    return {
      enabled: isAct("mcp"), command, args: ["--mcp"], config: JSON.stringify({ mcpServers: { meetesh: { command, args: ["--mcp"] } } }, null, 2),
      // Shortened; the real texts are `agent_instructions` in meetesh-core (cli.rs and api.rs).
      command_text: `You can read my Meetesh meetings by running these commands on this computer. They only read.\n\n- "${command}" meetings\n  the most recent meetings, with their ids\n- "${command}" search acme pricing\n  find meetings; every word must appear\n`,
      api_enabled: apiOn, api_running: on,
      api_text: on ? `You can read my Meetesh meetings from a web address on this computer.\n\nAddress: http://127.0.0.1:47891\nSend this header with every request: Authorization: Bearer ${apiKey}\n\nGET /v1/meetings?limit=20        the most recent meetings, newest first\n` : "",
    };
  };
  const peopleState = () => ({ enabled: isAct("people"), labels_on: isAct("speaker_labels"), model_installed: isInstalled("wespeaker-resnet34"), people: people.map((p) => ({ ...p })) });
  const pa = { paired: false, pairing: false, laptop: "", status: "connected", message: "", paused: false, mic_open: true, mic_error: "", kept_secs: 0, points: [] as string[], hints: [] as string[], decisions: [] as string[], chat: [] as { id: number; question: string; answer: string | null; proposal: string | null }[] };
  const paState = () => ({ ...pa, points: [...pa.points], hints: [...pa.hints], decisions: [...pa.decisions], chat: pa.chat.map((c) => ({ ...c })) });
  let phoneOn = false;
  let phoneAddedSeen = false; // the "sound from the phone was added" line of "Weekly product sync", until it is dealt with
  let phones: any[] = [];
  const phoneStatus = () => ({ running: phoneOn, port: phoneOn ? 47890 : null, address: "192.168.1.20", fingerprint: "ab".repeat(32), devices: phones.map((p) => ({ ...p })), connected: phoneOn ? phones.filter((p) => !p.revoked).map((p) => p.id).slice(0, 1) : [] });
  let retention = "none";
  const pinned = new Set<number>();
  // The system refused the other participants earlier in this session (shared by recording and listening).
  let refusedWhy: string | null = null;
  // Listening: the bar's states, driven by the checks (`window.__listen(...)`).
  const listenState: any = { mode: "off", meeting_id: null, paused_until: null, system: false, error: variant === "listenerr" ? "Listening stopped: no microphone was found." : null, discarded: 0 };
  (window as any).__listen = (patch: any) => { Object.assign(listenState, patch); emit("listen-state", { ...listenState }); };
  (window as any).__emit = (name: string, payload?: any) => emit(name, payload ?? null);
  const featureList = () =>
    FEATS.map((f) => {
      const blocker = f.needs.find((n) => !isAct(n));
      const on = isOn(f.id);
      return { id: f.id, name: f.name, description: f.description, group: f.group, on, active: on && !blocker, blocked_by: on && blocker ? FEATS.find((x) => x.id === blocker)!.name : null, can_turn_on: !f.setup && !blocker, setup: f.setup ?? null, privacy: f.privacy ?? null };
    });
  // Permissions, like a Mac: the microphone can be asked for, screen and system audio too.
  const perm = { mic: variant === "permdenied" ? "denied" : variant === "permrestricted" ? "restricted" : variant === "permask" || variant === "fresh" ? "not_asked" : "granted", screen: "not_granted", systemAudioOn: true, networkOn: true };
  const permissionList = () => {
    const micOk = perm.mic === "granted";
    return [
      { id: "microphone", name: "Microphone", feature: "Recording your voice and live transcription", need: "required",
        status: micOk ? "granted" : perm.mic === "denied" ? "denied" : perm.mic === "restricted" ? "restricted" : "not_granted",
        detail: micOk ? "Allowed." : perm.mic === "restricted" ? "Restricted by a profile on this computer (your organization or parental controls). Meetesh cannot ask for it and System Settings has no switch for it: ask whoever manages this computer to allow Meetesh to use the microphone." : perm.mic === "denied" ? "Blocked. Allow Meetesh under System Settings > Privacy & Security > Microphone." : "Not allowed yet. Meetesh asks the first time you record, or you can allow it now.",
        can_request: perm.mic === "not_asked", opens_settings: perm.mic !== "restricted", switch: null,
        without: "Nothing can be recorded. Meetings you already have are still readable." },
      { id: "system_audio", name: "Other participants' audio", feature: "Hearing the other side of a call, so the transcript can say You and Others", need: "optional",
        status: !perm.systemAudioOn ? "off" : perm.screen === "granted" ? "granted" : "not_granted",
        detail: !perm.systemAudioOn ? "Turned off in Meetesh: the other participants are never recorded." : "Not allowed yet. macOS calls this \"Screen & System Audio Recording\"; Meetesh keeps only the sound and throws the picture away.",
        can_request: perm.systemAudioOn && perm.screen !== "granted", opens_settings: true, switch: perm.systemAudioOn,
        without: "Only your microphone is recorded, so everything is labelled as you." },
      { id: "listening", name: "Listening for meetings", feature: "Starting and stopping recordings by itself while the app is open", need: "optional",
        status: listenState.mode !== "off" ? "granted" : "off",
        detail: listenState.mode !== "off" ? "On. The microphone stays open while the app is open; nothing is kept while nobody talks. Turn it off under Settings > Features." : "Off. You press Record for each meeting. Turn it on from the bar at the top of the window.",
        can_request: false, opens_settings: false, switch: null, without: "You start and stop each recording yourself." },
      { id: "network", name: "Internet access", feature: "Downloading speech and language models, and (only if you turn it on) writing notes with an online model", need: "optional",
        status: perm.networkOn ? "granted" : "off",
        detail: perm.networkOn ? "Allowed. Used only when you download a model or use online notes. Recording, transcripts and hints work without it." : "Offline mode: Meetesh makes no network requests at all.",
        can_request: false, opens_settings: false, switch: perm.networkOn,
        without: "Models cannot be downloaded (ones you already have keep working) and online notes cannot be used." },
      { id: "keychain", name: "Keychain", feature: "Keeping the API key for online notes safe (only if you use online notes)", need: "optional",
        status: online.has_key ? "granted" : "not_needed",
        detail: online.has_key ? "An API key is stored in this computer's keychain. Remove it to take it back." : "Not used: no API key is stored.",
        can_request: false, opens_settings: false, switch: null, without: "Online notes cannot be used. Everything else is unaffected." },
      { id: "storage", name: "Files", feature: "Keeping your recordings, transcripts and notes", need: "required", status: "not_needed",
        detail: "Stored on this computer in /Users/me/Library/Application Support/app.meetesh.desktop. No permission is needed for Meetesh's own folder.", can_request: false, opens_settings: false, switch: null, without: "Nothing could be saved." },
    ];
  };
  const onlineStatus = () => ({ ...online, keychain_error: null, presets: ONLINE_PRESETS });

  const find = (id: number) => meetings.find((m) => m.id === id)!;

  let recordingSince = 0;
  let resumeBase = 0; // when a finished meeting is continued: how long it already was
  function startRecordingSim(id: number, withSystem: boolean, resume = false) {
    recordingId = id;
    resumeBase = resume ? find(id).duration_ms : 0;
    startPointsSim(id);
    find(id).has_system_audio = withSystem;
    find(id).status = "recording";
    const t0 = Date.now();
    recordingSince = t0;
    let line = 0;
    if (!resume) transcripts.set(id, []);
    timers.push(
      window.setInterval(() => {
        const speaking = Math.floor((Date.now() - t0) / 1500) % 3 !== 2;
        const rms = speaking ? 0.01 + Math.random() * 0.06 : 0.0008;
        emit("recording-level", rms);
      }, 100),
      window.setInterval(() => {
        const seg = { start_ms: resumeBase + Date.now() - t0, end_ms: resumeBase + Date.now() - t0 + 2000, text: SAMPLE_LINES[line++ % SAMPLE_LINES.length], source: (withSystem && line % 2 === 0 ? "system" : "mic") as "mic" | "system" };
        // Every fourth line is a question from the other side.
        if (withSystem && line % 4 === 0) {
          seg.text = "Can you tell us when the release will be ready?";
          seg.source = "system";
        }
        transcripts.get(id)!.push(seg);
        if (modelInstalled) emit("live-segments", { meeting_id: id, segments: [seg] });
        if (assistInstalled && withSystem && autoHints !== "off" && seg.source === "system" && seg.text.endsWith("?")) {
          window.setTimeout(() => {
            try {
              runHintSim(id, "question");
            } catch {
              /* busy: skipped, like the app */
            }
          }, 1600);
        }
      }, 2500),
    );
  }

  let autoHints = "off";
  let livePointsOn = true;
  const POINT_STEPS: Array<{ now: string; points: string[] }> = [
    { now: "Discussing the spring campaign budget", points: ["Marketing wants to spend sixty thousand", "The cap from last quarter was forty thousand", "Open: Sam to get a second quote by Wednesday"] },
    { now: "Discussing the launch date", points: ["Open: Sam to get a second quote by Wednesday", "Decided: launch on the twenty second", "Priya confirms with support by Friday"] },
    { now: "Who owns the pricing page?", points: ["Decided: launch on the twenty second", "Open: nobody owns the pricing page since Dana left"] },
  ];
  let pointsTimers: number[] = [];
  const pointsEvent = (id: number, step: number, updating: boolean) =>
    emit("live-points", { meeting_id: id, enabled: livePointsOn, now: step >= 0 ? POINT_STEPS[step].now : "", points: step >= 0 ? POINT_STEPS[step].points : [], updating });
  function startPointsSim(id: number) {
    pointsTimers.forEach((t) => clearTimeout(t));
    pointsTimers = [];
    for (let i = 0; i < POINT_STEPS.length; i++) {
      pointsTimers.push(window.setTimeout(() => livePointsOn && pointsEvent(id, i, true), 5000 + i * 7000));
      pointsTimers.push(window.setTimeout(() => livePointsOn && pointsEvent(id, i, false), 6500 + i * 7000));
    }
  }
  function runHintSim(meetingId: number, trigger: "question" | "pause" | null): number {
    if (hintBusy) throw "A hint is already being generated";
    hintBusy = true;
    const words = "Can you clarify what support needs that extra week for?".split(" ");
    let i = 0;
    const t0 = Date.now();
    const id = Date.now();
    const timer = window.setInterval(() => {
      if (!hintBusy) {
        clearInterval(timer);
        emit("hint-done", { sources: [], trigger, meeting_id: meetingId, hint_id: id, text: null, cancelled: true, error: null, first_token_ms: 0, total_ms: 0, tokens: 0, on_gpu: false, cpu_fallback: false });
        return;
      }
      i++;
      emit("hint-piece", { trigger, meeting_id: meetingId, hint_id: id, text: words.slice(0, i).join(" ") });
      if (i >= words.length) {
        clearInterval(timer);
        hintBusy = false;
        emit("hint-done", { sources: meetingId === 2 ? [] : [{ meeting_id: 2, title: "Weekly product sync", day: "Mon 16 Nov" }], trigger, meeting_id: meetingId, hint_id: id, text: words.join(" "), cancelled: false, error: null, first_token_ms: 900, total_ms: Date.now() - t0, tokens: words.length, on_gpu: true, cpu_fallback: false });
      }
    }, 450);
    return id;
  }

  // Meeting notes: a line of jobs, written one at a time; paused (not cancelled) while a hint runs or a recording is going.
  const notesLine: number[] = [];
  let notesRunning: number | null = null;
  let notesStep = 0;
  let notesTimer: number | undefined;
  const NOTES_STEPS = 3;
  const evt = (id: number, state: string, extra: Record<string, unknown> = {}) =>
    emit("summary-progress", { meeting_id: id, state, position: 0, paused_for: null, done: notesStep, total: NOTES_STEPS, finished: state === "finished", cancelled: false, error: null, ...extra });
  const pausedFor = (): "hint" | "recording" | null => (hintBusy ? "hint" : recordingId !== null ? "recording" : null);
  let lastPaused: string | null = null;
  function pumpNotes() {
    if (notesRunning === null) {
      const next = notesLine.shift();
      if (next === undefined) return;
      notesRunning = next;
      notesStep = 0;
      lastPaused = null;
      evt(next, "running");
      notesTimer = window.setInterval(() => {
        const why = pausedFor();
        if (why !== lastPaused) {
          lastPaused = why;
          evt(notesRunning!, why ? "paused" : "running", { paused_for: why });
        }
        if (why) return; // waiting, not cancelled
        notesStep++;
        const id = notesRunning!;
        if (notesStep < NOTES_STEPS) return void evt(id, "running");
        clearInterval(notesTimer);
        notesRunning = null;
        if (variant === "sumfail") evt(id, "finished", { error: "The model did not return usable meeting notes. Try again." });
        else {
          const m = find(id);
          m.summary = SAMPLE_NOTES;
          m.summary_model = "gemma-4-e2b-it";
          if (m.title_source !== "user") {
            m.title = "Onboarding launch date";
            m.title_source = "model";
          }
          evt(id, "finished", { done: NOTES_STEPS });
        }
        pumpNotes();
      }, 1200);
    }
  }
  function queueNotes(id: number) {
    if (notesRunning === id || notesLine.includes(id)) throw "Notes for this meeting are already being written or waiting their turn";
    notesLine.push(id);
    evt(id, "queued", { position: notesLine.length - 1 + (notesRunning !== null ? 1 : 0) });
    pumpNotes();
  }

  function stopRecordingSim() {
    timers.forEach((t) => clearInterval(t));
    timers = [];
    const m = find(recordingId!);
    m.status = "stopped";
    m.duration_ms = resumeBase + 30_000;
    m.audio_dir = "/tmp/x";
    if (modelInstalled) m.transcript_model = "whisper-base.en";
    const id = recordingId!;
    recordingId = null;
    emit("live-done", { meeting_id: id, full_pass_started: false });
    // Like the app: notes are written by themselves once the transcript is complete.
    if (modelInstalled && assistInstalled) window.setTimeout(() => queueNotes(id), 300);
    return m;
  }

  const publish = (id: string, state: string, extra: Record<string, unknown> = {}) => {
    const role = id === ASSIST_ID ? "assist" : "asr";
    runtime[id] = { id, role, state, progress: null, backend: null, error: null, ...extra };
    emit("model-load", runtime[id]);
  };

  /** Fake loading: real-looking progress for the live-assist model, indeterminate for speech. */
  function startLoad(id: string) {
    publish(id, "loading", id === ASSIST_ID ? { progress: 0 } : {});
    let p = 0;
    const t = window.setInterval(() => {
      if (id !== ASSIST_ID) {
        clearInterval(t);
        publish(id, "warming");
        window.setTimeout(() => publish(id, "ready", { backend: "CPU" }), 600);
        return;
      }
      p += 0.07;
      if (variant === "loading" && p >= 0.42) {
        clearInterval(t);
        publish(id, "loading", { progress: 0.42 });
        return;
      }
      if (variant === "loadfail" && !loadFailedOnce && p >= 0.3) {
        clearInterval(t);
        loadFailedOnce = true;
        publish(id, "failed", { error: "llama could not load model: out of memory" });
        return;
      }
      if (p >= 1) {
        clearInterval(t);
        publish(id, "warming", { progress: 1 });
        window.setTimeout(() => publish(id, "ready", { backend: variant === "gpufail" ? "CPU (GPU failed)" : variant === "nogpu" ? "CPU (no GPU support in this build)" : "GPU" }), 1200);
      } else publish(id, "loading", { progress: p });
    }, 250);
  }
  window.setTimeout(() => {
    if (modelInstalled) startLoad("whisper-base.en");
    if (assistInstalled) startLoad(ASSIST_ID);
  }, 400);

  // Tracks of work: a few threads across the sample meetings, with corrections that can be undone.
  const day = 86400;
  const mkSeg = (id: number, track: number | null, mid: number, title: string, ago: number, excerpt: string): any => ({ id, track_id: track, meeting_id: mid, meeting_title: title, meeting_at: Math.floor(Date.now() / 1000) - ago * day, start_ms: 0, end_ms: 600000, excerpt, words: 180, state: track ? "assigned" : "unfiled", rejected_from: null });
  const chatLog: any[] = [];
  const hiddenSuggestions = new Set<number>();
  const dismissedNudges = new Set<string>();
const suggestionAnswered = new Set<number>();
let chatSeq = 0;
  let chatCancelled = false;
  let profile = { name: "", nicknames: [] as string[], role: "", about: "", senior: [] as string[] };
  let tTracks: any[] = [
    { id: 1, name: "Acme contract renewal", name_source: "auto", summary: "- Legal sent a redline on the liability cap; Priya is reviewing it.\n- Acme wants a 12-month term with a 60-day exit.\n- Signature slipped from the 14th to the 21st.", created_at: 0, updated_at: 0, meetings: 3, open_actions: 2, priority: "now", status: "Done: Send the redline (Priya)\nIn progress: Priya to review the liability cap\nBlocked on: -\nNext step: Send Acme the new signature date due Mon 21 Dec\nChanged: discussed in Legal check-in, 1 new action item", description: "" },
    { id: 2, name: "Spring launch", name_source: "auto", summary: "- Launch date holds for 4 April.\n- Pricing page copy still needs a final pass.", created_at: 0, updated_at: 0, meetings: 2, open_actions: 1, priority: "next", status: "Done: -\nIn progress: Lock pricing page copy\nBlocked on: -\nNext step: Lock pricing page copy\nChanged: discussed in Legal check-in" , description: "Launch plan and pricing page" },
  ];
  let tSegs: any[] = [
    mkSeg(1, 1, 1, "Weekly product sync", 9, "We got the redline back from Acme's counsel, mostly the liability cap. Priya will go through it before Thursday and we ask for a 60-day exit."),
    mkSeg(2, 1, 2, "Customer call: Acme", 5, "They want twelve months, not twenty-four. We said fine if the price holds. They asked about signing the week of the fourteenth."),
    mkSeg(3, 1, 3, "Legal check-in", 1, "Signature moves to the twenty-first because their finance lead is away. Liability cap is agreed in principle."),
    mkSeg(4, 2, 1, "Weekly product sync", 9, "Launch stays on April fourth. Marketing needs the pricing page copy locked by Friday."),
    mkSeg(5, 2, 3, "Legal check-in", 1, "Pricing page disclaimer wording agreed with legal for the spring launch."),
  ];
  let tActions: any[] = [
    { id: 1, track_id: 1, meeting_id: 1, text: "Priya to review Acme's redline", done: false, closed_hint: "Legal check-in: \"liability cap is agreed\"", created_at: 0, owner: "Priya", asker: "Meera", due_at: 1798070400 },
    { id: 2, track_id: 1, meeting_id: 3, text: "Send Acme the updated signature date", done: false, closed_hint: "", created_at: 0, owner: "You", asker: "Meera", due_at: null },
    { id: 3, track_id: 2, meeting_id: 1, text: "Lock pricing page copy", done: false, closed_hint: "", created_at: 0, owner: "Dan", asker: "You", due_at: null },
  ];
  let tUndo: string[] = [];
  const tSnap = () => tUndo.push(JSON.stringify([tTracks, tSegs, tActions]));
  const tCount = () => {
    for (const t of tTracks) {
      t.meetings = new Set(tSegs.filter((x) => x.track_id === t.id).map((x) => x.meeting_id)).size;
      t.open_actions = tActions.filter((x) => x.track_id === t.id && !x.done).length;
    }
    tTracks = tTracks.filter((t) => t.meetings > 0 || t.name_source === "user"); // like the core: only tracks the app found go when empty
    emit("tracks-changed", null);
  };

  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, any>;
      switch (cmd) {
        case "list_meetings":
          return meetings.map((m) => ({ ...m })).sort((x, y) => y.id - x.id);
        case "create_meeting": {
          const now = new Date();
          const wd = now.toLocaleDateString("en-US", { weekday: "short" });
          const mon = now.toLocaleDateString("en-US", { month: "short" });
          const m = meeting(nextId++, `Meeting on ${wd} ${now.getDate()} ${mon}, ${now.toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" })}`, 0);
          meetings.push(m);
          return m;
        }
        case "rename_meeting":
          find(a.id).title = a.title;
          find(a.id).title_source = "user";
          return find(a.id);
        case "meeting_set_starred":
          find(a.id).starred = !!a.starred;
          return find(a.id);
        case "meeting_set_category":
          find(a.id).category = String(a.category).trim();
          return find(a.id);
        case "meeting_add_label":
          if (!find(a.id).labels.includes(a.label.trim())) find(a.id).labels = [...find(a.id).labels, a.label.trim()].sort();
          return find(a.id);
        case "meeting_remove_label":
          find(a.id).labels = find(a.id).labels.filter((l: string) => l !== a.label);
          return find(a.id);
        case "meetings_set_starred":
          a.ids.forEach((i: number) => (find(i).starred = !!a.starred));
          return null;
        case "meetings_set_category":
          a.ids.forEach((i: number) => (find(i).category = String(a.category).trim()));
          return null;
        case "meetings_add_label":
          a.ids.forEach((i: number) => !find(i).labels.includes(a.label.trim()) && (find(i).labels = [...find(i).labels, a.label.trim()].sort()));
          return null;
        case "suggest_categories": {
          const rules: [string, RegExp][] = [["Stand-up", /stand-?up|daily|scrum/i], ["1:1", /1:1|one.on.one|catch.?up/i], ["Planning", /planning|roadmap|sprint|kick.?off/i], ["Review", /review|retro|demo/i], ["Customer", /customer|client|prospect/i], ["Interview", /interview|candidate/i]];
          return meetings.filter((m) => !m.category).flatMap((m) => {
            const r = rules.find(([, re]) => re.test(m.title));
            return r ? [{ meeting_id: m.id, title: m.title, category: r[0], reason: `the title says "${(m.title.match(r[1]) ?? [""])[0].toLowerCase()}"` }] : [];
          });
        }
        case "meeting_facets": {
          const pool = ["Acme contract", "Launch plan", "Hiring"];
          return meetings.map((m) => ({
            meeting_id: m.id,
            tracks: m.id % 3 === 0 ? [] : [pool[m.id % 3], ...(m.id % 4 === 0 ? [pool[(m.id + 1) % 3]] : [])],
            speakers: Array.from(new Set(((transcripts.get(m.id) ?? []) as any[]).map((x) => x.speaker_name).filter(Boolean))),
          }));
        }
        case "meeting_categories":
          return Array.from(new Set(["Stand-up", "1:1", "Planning", "Review", "Customer", "Interview", "Other", ...meetings.map((m) => m.category).filter(Boolean)]));
        case "meeting_labels":
          return Array.from(new Set(meetings.flatMap((m) => m.labels))).sort();
        case "delete_meeting":
          meetings.splice(meetings.findIndex((m) => m.id === a.id), 1);
          return null;
        case "delete_meetings":
          for (const id of a.ids) {
            const i = meetings.findIndex((m) => m.id === id);
            if (i >= 0) meetings.splice(i, 1);
          }
          return null;
        case "list_input_devices":
          return [
            { name: "MacBook Pro Microphone", is_default: true },
            { name: "External USB Microphone", is_default: false },
          ];
        case "active_recording":
          return recordingId;
        case "recording_elapsed":
          return recordingId === null ? null : resumeBase + Date.now() - recordingSince;
        case "start_recording":
          if (perm.mic === "restricted") throw "The microphone is restricted by a profile on this computer (your organization or parental controls), so nothing would be recorded. Ask whoever manages this computer to allow Meetesh to use the microphone.";
          if (perm.mic === "denied") throw "The microphone is blocked, so nothing would be recorded. Allow Meetesh under System Settings > Privacy & Security > Microphone, then try again (Settings > Permissions opens it).";
          if (a.systemAudio) (window as any).__sysAsks = ((window as any).__sysAsks ?? 0) + 1; // how often the other participants were asked for
          if (a.systemAudio) refusedWhy = null; // asking for the other participants again lets the system be asked once more
          if (a.systemAudio && variant === "sysfail") {
            startRecordingSim(a.meetingId, false);
            refusedWhy = "Could not capture system audio: permission denied.";
            return { meeting: find(a.meetingId), system_audio_error: refusedWhy };
          }
          startRecordingSim(a.meetingId, !!a.systemAudio);
          return { meeting: find(a.meetingId), system_audio_error: null };
        case "tracks_list":
          return tTracks.map((t) => ({ ...t }));
        case "track_detail":
          if (!tTracks.some((t) => t.id === a.id)) throw "That track no longer exists.";
          return { track: { ...tTracks.find((t) => t.id === a.id) }, segments: tSegs.filter((x) => x.track_id === a.id).map((x) => ({ ...x })), actions: tActions.filter((x) => x.track_id === a.id).map((x) => ({ ...x })) };
        case "meeting_assist_log": {
          const t0 = Math.floor(Date.now() / 1000) - 3600;
          return [
            { id: 1, meeting_id: a.meetingId, kind: "points", trigger: "", text: "Renewal terms for the Acme contract", items: ["Price is the open question"], created_at: t0 },
            { id: 2, meeting_id: a.meetingId, kind: "hint", trigger: "question", text: "Ask whether the discount applies to the second year as well.", items: ["Acme kickoff · Mon 16 Nov"], created_at: t0 + 240 },
            { id: 3, meeting_id: a.meetingId, kind: "points", trigger: "", text: "Who signs, and by when", items: ["Price is the open question", "Legal wants the draft by Friday"], created_at: t0 + 600 },
            { id: 4, meeting_id: a.meetingId, kind: "hint", trigger: "", text: "Summarise the three open points before the call ends.", items: [], created_at: t0 + 900 },
          ];
        }
        case "meeting_actions":
          return tActions.filter((x) => x.meeting_id === a.meetingId).sort((x, y) => Number(x.done) - Number(y.done) || x.id - y.id).map((x) => ({ ...x }));
        case "meeting_tracks":
          return tSegs.filter((x) => x.meeting_id === a.meetingId && x.track_id).map((x) => ({ ...x }));
        case "track_rename":
          tSnap();
          Object.assign(tTracks.find((t) => t.id === a.id), { name: a.name, name_source: "user" });
          tCount();
          return null;
        case "chat_history":
          return chatLog.map((m) => ({ ...m }));
        case "widget_open": window.open(`${location.pathname}?mock&widget=1`, "meetesh-widget", "width=380,height=260"); return null;
        case "widget_close": window.close(); return null;
        case "widget_set_on_top": return null;
        case "home_nudges":
          return [
            { key: "due:1:1", kind: "due", track_id: 1, action_id: 1, title: "Priya to review Acme's redline", detail: "Overdue by 2 days.", urgency: 1002 },
            ...(profile.senior.length ? [{ key: "senior:3", kind: "senior", track_id: 1, action_id: 3, title: "Send Acme the new signature date", detail: `${profile.senior[0]} asked for this and it is still open.`, urgency: 500 }] : []),
            { key: "quiet:2:1", kind: "quiet", track_id: 2, action_id: null, title: "Spring launch", detail: "No meeting for 9 days; 1 action still open.", urgency: 9 },
          ].filter((n) => !dismissedNudges.has(n.key));
        case "dismiss_nudge":
          dismissedNudges.add(a.key);
          return null;
        case "thread_suggestions":
          return tTracks
            .filter((t) => t.priority === "none" && !hiddenSuggestions.has(t.id) && /pricing|launch/i.test(t.name + t.description))
            .map((t) => ({ track_id: t.id, name: t.name, score: 4, reason: "mentions pricing, launch" }));
        case "hide_thread_suggestion":
          hiddenSuggestions.add(a.id);
          return null;
        case "profile_get": return { ...profile };
        case "profile_set": {
          const n = (x: string) => String(x).split(/\s+/).filter(Boolean).join(" ");
          if (n(a.profile.name).length > 60) throw "The name can be at most 60 characters";
          profile = { name: n(a.profile.name), nicknames: (a.profile.nicknames as string[]).map(n).filter(Boolean), role: n(a.profile.role), about: n(a.profile.about), senior: ((a.profile.senior ?? []) as string[]).map(n).filter(Boolean) };
          return { ...profile };
        }
        case "pending_category_suggestion": {
          const m = find(a.id);
          if (m.category || suggestionAnswered.has(a.id) || !/standup|stand-up|daily/i.test(m.title)) return null;
          return { meeting_id: m.id, title: m.title, category: "Stand-up", reason: 'the title says "stand-up"' };
        }
        case "answer_category_suggestion": {
          suggestionAnswered.add(a.id);
          const m = find(a.id);
          if (a.accept) m.category = "Stand-up";
          return m;
        }
        case "chat_propose": {
          const q = String(a.request).trim();
          const lower = q.toLowerCase();
          const cur = meetings[0] as any;
          if (/^(un)?star /.test(lower)) {
            const starred = !lower.startsWith("un");
            return { result: "proposal", proposal: { action: { kind: "star", meeting_id: cur.id, starred }, summary: `${starred ? "Star" : "Remove the star from"} “${cur.title}”`, detail: `Now: ${cur.starred ? "starred" : "not starred"}.` } };
          }
          const cat = lower.match(/^set (?:the )?category (?:of|for) .+ to (.+?)\.?$/);
          if (cat) {
            const c = q.match(/ to (.+?)\.?$/)![1];
            return { result: "proposal", proposal: { action: { kind: "set_category", meeting_id: cur.id, category: c }, summary: `Set the category of “${cur.title}” to “${c}”`, detail: `Now: ${cur.category ? `“${cur.category}”` : "no category"}. After: “${c}”.` } };
          }
          const act = q.match(/^add action ['“"](.+?)['”"] to (?:the )?thread (.+?)\.?$/i);
          if (act) {
            return { result: "proposal", proposal: { action: { kind: "add_thread_action", track_id: 1, meeting_id: 2, text: act[1] }, summary: `Add the action “${act[1]}” to the thread “Acme contract renewal”`, detail: "It is filed under “Customer call: Acme”, the thread's latest meeting. Nobody is named as owner." } };
          }
          const ren = q.match(/^rename (?:the )?thread (.+?) to (.+?)\.?$/i);
          if (ren) {
            return { result: "proposal", proposal: { action: { kind: "rename_thread", track_id: 1, name: ren[2] }, summary: `Rename the thread “Acme contract renewal” to “${ren[2]}”`, detail: "Only the name changes; its meetings and actions stay. A name you give is not changed again by the app." } };
          }
          if (/^add action/.test(lower)) return { result: "unclear", message: "I can add an action to a thread like this: “add action ‘Send the invoice’ to thread Acme” or “add action to Acme: Send the invoice”. I can also star a meeting or set its category." };
          return { result: "question" };
        }
        case "chat_apply": {
          const x = a.action;
          if (x.kind === "star") { const m = find(x.meeting_id); const was = m.starred; m.starred = x.starred; return { kind: "star", meeting_id: x.meeting_id, starred: was }; }
          if (x.kind === "set_category") { const m = find(x.meeting_id); const was = m.category; m.category = x.category; return { kind: "set_category", meeting_id: x.meeting_id, category: was }; }
          if (x.kind === "add_thread_action") return { kind: "remove_thread_action", action_id: 999 };
          if (x.kind === "rename_thread") return { kind: "rename_thread", track_id: x.track_id, name: "Acme contract renewal" };
          return null;
        }
        case "chat_save_note": {
          const m = { id: meetings.length + 100, title: String(a.question).slice(0, 80) || "Note from Chat", created_at: now(), summary: String(a.text), status: "done", duration_ms: 0, audio_dir: "", transcript_model: "", agenda: "", has_system_audio: false, summary_model: "chat", title_source: "user", starred: false, category: "", labels: [] };
          meetings.unshift(m as any);
          return m;
        }
        case "chat_send": {
          const q = String(a.question);
          const asked = { id: ++chatSeq, role: "user", text: q, sources: [], created_at: now() };
          chatLog.push(asked);
          const srcs = [
            { meeting_id: 4, title: "Daily stand-up", day: "Mon 14 Dec", excerpt: "Acme wants the liability cap at two million.", start_ms: 65_000, cited: true },
            { meeting_id: 5, title: "Quarterly planning", day: "Fri 4 Dec", excerpt: "Procurement wants the signature page by the twentieth.", start_ms: null, cited: false },
          ];
          const fmt = String(a.format ?? "answer");
          const full =
            fmt === "table" ? "Here is what is open:\n| Who | What | When |\n|---|---|---|\n| Acme | Liability cap at two million [1] | Mon 14 Dec |\n| Procurement | Signature page | the twentieth |"
            : fmt === "bullets" ? "- Acme wants the liability cap at two million [1]\n- Procurement wants the signature page by the twentieth"
            : fmt === "email" ? "Subject: Liability cap and signature page\n\nHi Priya,\n\n- Acme asked for the cap at two million [1].\n- Procurement needs the signature page by the twentieth.\n\nThanks"
            : fmt === "status" ? "## Done\n- nothing\n## In progress\n- Liability cap talks [1]\n## Blocked\n- nothing\n## Next\n- Signature page by the twentieth"
            : "Acme asked for the liability cap to be two million, and procurement wants the signature page by the twentieth. [1]";
          let i = 0;
          const tick = () => {
            i = Math.min(full.length, i + 12);
            if (chatCancelled) {
              chatCancelled = false;
              emit("chat-done", { entry: null, sources: srcs, cancelled: true, error: null });
              return;
            }
            emit("chat-piece", { text: full.slice(0, i), restart: false });
            if (i < full.length) setTimeout(tick, 80);
            else {
              const entry = { id: ++chatSeq, role: "assistant", text: full, sources: srcs, created_at: now() };
              chatLog.push(entry);
              emit("chat-done", { entry, sources: srcs, cancelled: false, error: null });
            }
          };
          setTimeout(tick, 300);
          return asked;
        }
        case "chat_cancel":
          chatCancelled = true;
          return null;
        case "chat_clear":
          chatLog.length = 0;
          return null;
        case "chat_delete": {
          const i = chatLog.findIndex((m) => m.id === a.id);
          if (i >= 0) chatLog.splice(i, 1);
          return null;
        }
        case "tracks_find": {
          const n = meetings.length;
          setTimeout(() => emit("tracks-find-progress", { done: n, total: n, running: false }), 300);
          return n;
        }
        case "tracks_write_titles": {
          const ids: number[] = a.ids ?? tTracks.filter((t) => t.name_source === "auto").map((t) => t.id);
          if (ids.length === 0) return 0;
          tSnap();
          setTimeout(() => {
            for (const id of ids) {
              const t = tTracks.find((x) => x.id === id);
              if (t && t.name_source !== "user") Object.assign(t, { name: t.id === 1 ? "Acme contract renewal: liability cap and signing date" : "Spring launch: pricing page and 4 April date", name_source: "model" });
            }
            emit("tracks-changed", null);
            emit("tracks-titles-progress", { done: ids.length, total: ids.length, running: false, error: null });
          }, 300);
          return ids.length;
        }
        case "track_gather":
          return [
            { meeting_id: 4, meeting_title: "Daily stand-up", meeting_at: now() - 3600 * 24 * 12, start_ms: 60_000, end_ms: 180_000, excerpt: "Acme asked again about the exit clause and whether the renewal price holds if we sign before the end of the month.", words: 120, score: 0.41, now_in: null },
            { meeting_id: 5, meeting_title: "Quarterly planning", meeting_at: now() - 3600 * 24 * 45, start_ms: 600_000, end_ms: 780_000, excerpt: "Budget line for the Acme contract was discussed; procurement wants the signature page by the twentieth.", words: 150, score: 0.19, now_in: "Spring launch" },
          ];
        case "track_gather_accept":
          tSnap();
          tSegs.push(mkSeg(Math.max(0, ...tSegs.map((x) => x.id)) + 1, a.id, a.suggestion.meeting_id, a.suggestion.meeting_title, 3, a.suggestion.excerpt));
          tCount();
          return null;
        case "track_gather_reject":
          tSnap();
          tCount();
          return null;
        case "track_create": {
          tSnap();
          const id = Math.max(0, ...tTracks.map((t) => t.id)) + 1;
          tTracks.push({ id, name: String(a.name).trim(), name_source: "user", summary: "", created_at: 0, updated_at: 0, meetings: 0, open_actions: 0, priority: "none", status: "", description: String(a.description).trim() });
          tCount();
          return id;
        }
        case "track_set_description":
          tSnap();
          Object.assign(tTracks.find((t) => t.id === a.id), { description: String(a.description).trim() });
          tCount();
          return null;
        case "track_place": {
          tSnap();
          const t = tTracks.find((x) => x.id === a.id);
          const lane = tTracks.filter((x) => x.priority === a.priority && x.id !== a.id).sort((p, q) => (p.sort_order ?? 0) - (q.sort_order ?? 0));
          const at = a.before == null ? lane.length : Math.max(0, lane.findIndex((x) => x.id === a.before));
          lane.splice(at === -1 ? lane.length : at, 0, t);
          lane.forEach((x, i) => (x.sort_order = i * 10));
          t.priority = a.priority;
          tCount();
          return null;
        }
        case "track_set_priority":
          tSnap();
          Object.assign(tTracks.find((t) => t.id === a.id), { priority: a.priority });
          tCount();
          return null;
        case "track_merge":
          tSnap();
          tSegs.forEach((x) => x.track_id === a.from && (x.track_id = a.into));
          tActions.forEach((x) => x.track_id === a.from && (x.track_id = a.into));
          tCount();
          return null;
        case "track_delete":
          tSnap();
          tSegs.forEach((x) => x.track_id === a.id && (x.track_id = null, x.state = "unfiled"));
          tActions.forEach((x) => x.track_id === a.id && (x.track_id = null));
          tCount();
          return null;
        case "track_split": {
          tSnap();
          const id = Math.max(0, ...tTracks.map((t) => t.id)) + 1;
          tTracks.push({ id, name: a.name, name_source: "user", summary: "", created_at: 0, updated_at: 0, meetings: 0, open_actions: 0, priority: "none", status: "", description: "" });
          tSegs.forEach((x) => a.segmentIds.includes(x.id) && (x.track_id = id));
          tCount();
          return id;
        }
        case "track_reject_segment":
          tSnap();
          tSegs.forEach((x) => x.id === a.segmentId && (x.rejected_from = x.track_id, x.track_id = null, x.state = "unfiled"));
          tCount();
          return null;
        case "track_set_action_done":
          tSnap();
          tActions.forEach((x) => x.id === a.id && (x.done = a.done));
          tCount();
          return null;
        case "track_edit_action":
          tSnap();
          tActions.forEach((x) => {
            if (x.id !== a.id) return;
            x.text = String(a.text).trim() || x.text;
            if (a.owner !== null && a.owner !== undefined) x.owner = String(a.owner).trim();
            if (a.due !== null && a.due !== undefined) x.due_at = a.due ? Math.floor(Date.parse(a.due + "T00:00:00Z") / 1000) : null;
          });
          tCount();
          return null;
        case "track_delete_action": {
          tSnap();
          const i = tActions.findIndex((x) => x.id === a.id);
          if (i >= 0) tActions.splice(i, 1);
          tCount();
          return null;
        }
        case "tracks_delete_many":
          tSnap();
          tSegs.forEach((x) => a.ids.includes(x.track_id) && (x.track_id = null, x.state = "unfiled"));
          tActions.forEach((x) => a.ids.includes(x.track_id) && (x.track_id = null));
          for (let i = tTracks.length - 1; i >= 0; i--) if (a.ids.includes(tTracks[i].id)) tTracks.splice(i, 1);
          tCount();
          return null;
        case "tracks_merge_many":
          tSnap();
          tSegs.forEach((x) => a.from.includes(x.track_id) && (x.track_id = a.into));
          tActions.forEach((x) => a.from.includes(x.track_id) && (x.track_id = a.into));
          for (let i = tTracks.length - 1; i >= 0; i--) if (a.from.includes(tTracks[i].id) && tTracks[i].id !== a.into) tTracks.splice(i, 1);
          tCount();
          return null;
        case "tracks_set_priority_many":
          tSnap();
          tTracks.forEach((x) => a.ids.includes(x.id) && (x.priority = a.priority));
          tCount();
          return null;
        case "actions_set_done_many":
          tSnap();
          tActions.forEach((x) => a.ids.includes(x.id) && (x.done = a.done));
          tCount();
          return null;
        case "actions_delete_many":
          tSnap();
          for (let i = tActions.length - 1; i >= 0; i--) if (a.ids.includes(tActions[i].id)) tActions.splice(i, 1);
          tCount();
          return null;
        case "tracks_can_undo":
          return tUndo.length > 0;
        case "tracks_undo": {
          const last = tUndo.pop();
          if (!last) return false;
          [tTracks, tSegs, tActions] = JSON.parse(last);
          emit("tracks-changed", null);
          return true;
        }
        case "import_audio": {
          const path = String(a.path ?? "").trim();
          if (!/\.(wav|mp3|m4a|aac|flac|ogg)$/i.test(path)) throw "This does not look like an audio file Meetesh can read (WAV, MP3, M4A/AAC, FLAC and Ogg are supported).";
          const title = path.split(/[\\/]/).pop()!.replace(/\.[^.]+$/, "");
          const m: Meeting = { ...find(1), id: 900 + Math.floor(Math.random() * 90), title, status: "recording", duration_ms: 0 };
          meetings.unshift(m);
          let p = 0;
          const t = setInterval(() => {
            p += 0.25;
            if (p >= 1) {
              clearInterval(t);
              m.status = "stopped";
              m.duration_ms = 754000;
              emit("import-progress", { meeting_id: m.id, progress: 1, done: true, error: null });
            } else emit("import-progress", { meeting_id: m.id, progress: p, done: false, error: null });
          }, 300);
          return m;
        }
        case "resume_recording":
          startRecordingSim(a.meetingId, !!a.systemAudio, true);
          return { meeting: find(a.meetingId), system_audio_error: null };
        case "system_audio_support":
          if (!perm.systemAudioOn) return { available: false, reason: "Recording the other participants is turned off in Settings > Permissions." };
          return variant === "nosystem"
            ? { available: false, reason: "Capturing the other participants is not available on Linux yet. Only your microphone is recorded." }
            : { available: true, reason: "", refused: refusedWhy };
        case "stop_recording":
          return stopRecordingSim();
        case "search_meetings": {
          const words = String(a.query).toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean);
          const mark = (text: string) => text.replace(new RegExp(`(${words.map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})`, "gi"), "\u0001$1\u0002");
          const has = (text: string) => words.every((w) => text.toLowerCase().includes(w));
          const out: any[] = [];
          for (const m of [...meetings].sort((x, y) => y.id - x.id)) {
            const matches: any[] = [];
            if (has(m.title)) matches.push({ kind: "title", snippet: mark(m.title), start_ms: null });
            if (m.summary && has(m.summary)) matches.push({ kind: "notes", snippet: mark(m.summary.replace(/\n+/g, " ").slice(0, 120)), start_ms: null });
            for (const s of transcripts.get(m.id) ?? []) if (has(s.text) && matches.length < 3) matches.push({ kind: "transcript", snippet: mark(s.text), start_ms: s.start_ms });
            if (words.length && matches.length) out.push({ meeting_id: m.id, title: m.title, created_at: m.created_at, matches });
          }
          return out;
        }
        case "meeting_markdown":
          return `# ${find(a.id).title}\n\n*sample*\n`;
        case "export_markdown":
          return `/Users/me/Library/Application Support/app.meetesh.desktop/exports/${a.id}-meeting.md`;
        case "translate_meeting": {
          emit("translation-progress", { meeting_id: a.id, state: "running", position: 0, paused_for: null, done: 0, total: 2, finished: false, cancelled: false, error: null });
          setTimeout(() => {
            transcripts.set(a.id, (transcripts.get(a.id) ?? []).map((x: any) => (x.translation ? x : { ...x, translation: /^[\x00-\x7F]*$/.test(x.text) ? x.text : TRANSLATIONS[x.text] ?? x.text })));
            emit("translation-progress", { meeting_id: a.id, state: "finished", position: 0, paused_for: null, done: 2, total: 2, finished: true, cancelled: false, error: null });
          }, 700);
          return null;
        }
        case "clear_translation":
          transcripts.set(a.id, (transcripts.get(a.id) ?? []).map((x: any) => ({ ...x, translation: null })));
          return null;
        case "summarize_meeting":
          queueNotes(a.id);
          return null;
        case "cancel_summary": {
          if (notesRunning === a.id) {
            clearInterval(notesTimer);
            notesRunning = null;
            emit("summary-progress", { meeting_id: a.id, state: "finished", position: 0, paused_for: null, done: 0, total: NOTES_STEPS, finished: true, cancelled: true, error: null });
            pumpNotes();
          } else if (notesLine.includes(a.id)) {
            notesLine.splice(notesLine.indexOf(a.id), 1);
            emit("summary-progress", { meeting_id: a.id, state: "finished", position: 0, paused_for: null, done: 0, total: NOTES_STEPS, finished: true, cancelled: true, error: null });
          }
          return null;
        }
        case "summary_status":
          if (notesRunning === a.id) return { state: pausedFor() ? "paused" : "running", position: 0, paused_for: pausedFor() };
          if (notesLine.includes(a.id)) return { state: "queued", position: notesLine.indexOf(a.id) + (notesRunning !== null ? 1 : 0), paused_for: null };
          return { state: "idle", position: 0, paused_for: null };
        case "open_link":
          (window as any).__openedLink = a.id;
          return null;
        case "network_settings":
          return net;
        case "set_network_settings": {
          const m = String(a.settings.mirror).trim();
          if (m && !m.startsWith("https://") && !m.startsWith("http://localhost")) throw "The download address must start with https:// (or be http://localhost for a server on this computer)";
          Object.assign(net, { proxy: a.settings.proxy.trim(), mirror: m.replace(/\/$/, "") });
          return net;
        }
        case "test_download_address":
          return new Promise((res, rej) =>
            setTimeout(() => {
              const host = a.settings.mirror ? new URL(a.settings.mirror).host : "huggingface.co";
              if (variant === "blocked" && !a.settings.mirror) rej("Could not find huggingface.co. It is probably blocked by your network, or you are offline.");
              else res(`${host} can be reached. Downloads should work.`);
            }, 250),
          );
        case "models_folder":
          return "/Users/me/Library/Application Support/app.meetesh.desktop/models";
        case "open_models_folder":
          (window as any).__openedFolder = true;
          return null;
        case "verify_model_files":
          return new Promise((res) => setTimeout(() => res(variant === "blocked" ? [`${a.id}.bin is missing`] : []), 250));
        case "audio_pinned":
          return pinned.has(a.id);
        case "set_audio_pinned":
          if (a.pinned) pinned.add(a.id);
          else pinned.delete(a.id);
          return null;
        case "get_audio_retention":
          return retention;
        case "set_audio_retention":
          if (!["none", "7d", "30d", "forever"].includes(a.policy)) throw `Unknown choice "${a.policy}"`;
          retention = a.policy;
          return retention;
        case "get_listen_state":
          return { ...listenState };
        case "set_listening":
          if (a.enabled && !a.consent) throw "Listening needs your confirmation first.";
          listenState.mode = a.enabled ? "listening" : "off";
          listenState.error = null;
          listenState.meeting_id = null;
          return null;
        case "pause_listening":
          listenState.mode = "paused";
          listenState.paused_until = a.minutes ? Math.floor(Date.now() / 1000) + a.minutes * 60 : null;
          return null;
        case "resume_listening":
          listenState.mode = "listening";
          listenState.paused_until = null;
          return null;
        case "list_features":
          return featureList();
        case "set_feature": {
          const f = FEATS.find((x) => x.id === a.id);
          if (!f) throw "Unknown feature " + a.id;
          if (a.on && f.setup) throw f.setup;
          if (a.on) { const n = f.needs.find((x) => !isAct(x)); if (n) throw `${f.name} needs "${FEATS.find((x) => x.id === n)!.name}" turned on first`; }
          if (f.id === "online_notes") online.enabled = false;
          else if (f.id === "auto_hints") autoHints = a.on ? (autoHints === "off" ? "questions" : autoHints) : "off";
          else if (f.id === "live_points") { livePointsOn = !!a.on; emit("live-points", { meeting_id: recordingId ?? 0, enabled: livePointsOn, now: "", points: [], updating: false }); }
          else if (f.id === "system_audio") perm.systemAudioOn = !!a.on;
          else if (f.id === "listen_mode") { listenState.mode = "off"; listenState.meeting_id = null; emit("listen-state", { ...listenState }); }
          else featOn[f.id] = !!a.on;
          return featureList();
        }
        case "list_permissions":
          return permissionList();
        case "request_permission":
          if (a.id === "microphone") perm.mic = "granted";
          else if (a.id === "system_audio") perm.screen = "granted";
          return null;
        case "open_system_settings":
          (window as any).__openedSettings = a.id;
          return null;
        case "set_permission_switch":
          if (a.id === "network") perm.networkOn = !!a.on;
          else if (a.id === "system_audio") perm.systemAudioOn = !!a.on;
          else throw "That permission has no switch inside Meetesh";
          return permissionList();
        case "online_status":
          return onlineStatus();
        case "save_online": {
          if (a.settings.enabled) {
            if (!a.consent) throw "Tick the box to confirm that your meeting text will be sent to this provider";
            if (!online.has_key) throw "Add the API key first";
            if (!a.settings.model.trim()) throw "Choose a model";
          }
          Object.assign(online, a.settings);
          return onlineStatus();
        }
        case "set_online_key":
          if (!String(a.key).trim()) throw "Enter an API key";
          online.has_key = true;
          return onlineStatus();
        case "clear_online_key":
          online.has_key = false;
          online.enabled = false;
          return onlineStatus();
        case "test_online":
          return new Promise((res, rej) =>
            setTimeout(() => (variant === "onlinefail" ? rej("The provider rejected the API key. Check that it is correct and still valid.") : res(null)), 300),
          );
        case "list_online_models":
          return new Promise((res, rej) =>
            setTimeout(() => (online.has_key ? res(["google/gemma-3-27b-it:free", "meta-llama/llama-3.3-70b-instruct:free", "poolside/laguna-s-2.1:free"]) : rej("Add the API key first")), 300),
          );
        case "clear_summary":
          find(a.id).summary = "";
          find(a.id).summary_model = "";
          return find(a.id);
        case "export_audio":
          return "/Users/me/Library/Application Support/app.meetesh.desktop/recordings/2/meeting.wav";
        case "list_models":
          return CATALOG.map((c) => ({
            id: c.id,
            role: c.role,
            name: c.name,
            description: c.description,
            size_bytes: c.size,
            license: c.license,
            installed: isInstalled(c.id),
            partial_bytes: partial[c.id] ?? 0,
            is_default: c.id === "whisper-base.en" || c.id === ASSIST_ID,
            speech: c.role !== "asr" ? "" : c.id.startsWith("parakeet") ? "auto" : c.id.startsWith("indicconformer") ? "one-language" : c.id.endsWith(".en") || c.id.includes(".en-") ? "english" : "multilingual",
            selected_for: (["asr", "assist", "summary"] as const).filter((slot) => selectedId(slot) === c.id),
            files:
              c.id === "parakeet-tdt-0.6b-v3-int8"
                ? [
                    { name: "parakeet-tdt-0.6b-v3-int8/encoder-model.int8.onnx", url: "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/96a516af/encoder-model.int8.onnx", size_bytes: 652_183_999, sha256: "6139d2fa7e1b086097b277c7149725edbab89cc7c7ae64b23c741be4055aff09" },
                    { name: "parakeet-tdt-0.6b-v3-int8/vocab.txt", url: "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/96a516af/vocab.txt", size_bytes: 93_939, sha256: "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d" },
                  ]
                : [{ name: `${c.id}.bin`, url: `https://huggingface.co/example/${c.id}/resolve/main/${c.id}.bin`, size_bytes: c.size, sha256: "ab".repeat(32) }],
          }));
        case "model_selection":
          return currentSelection();
        case "speech_language":
          return speechLanguage;
        case "set_speech_language":
          speechLanguage = ["auto", "en", "hi", "te", "zh", "fr"].includes(a.code) ? a.code : "auto";
          return speechLanguage;
        case "select_model": {
          if (a.slot === "summary" && a.id === "") sel.summary = "";
          else sel[a.slot as "asr" | "assist" | "summary"] = a.id;
          if (a.id && isInstalled(a.id) && a.slot !== "summary") startLoad(a.id);
          return currentSelection();
        }
        case "set_agenda":
          find(a.id).agenda = a.agenda;
          return find(a.id);
        case "assist_ready":
          return assistInstalled;
        case "active_hint":
          return null;
        case "cancel_hint":
          hintBusy = false;
          return null;
        case "request_hint":
          return runHintSim(a.meetingId, null);
        case "get_live_points":
          return { meeting_id: recordingId ?? 0, enabled: livePointsOn, now: "", points: [], updating: false };
        case "set_live_points":
          livePointsOn = !!a.enabled;
          emit("live-points", { meeting_id: recordingId ?? 0, enabled: livePointsOn, now: "", points: [], updating: false });
          return null;
        case "get_auto_hints":
          return autoHints;
        case "set_auto_hints":
          autoHints = a.mode;
          return null;
        case "download_model": {
          const id: string = a.id;
          const total = SIZES[id];
          const step = SIZES[id] > 1e9 ? 90_000_000 : 12_000_000;
          if (variant === "blocked" && !net.mirror) {
            window.setTimeout(() => emit("model-download", { id, phase: "failed", downloaded: 0, total, error: "Could not find huggingface.co. It is probably blocked by your network, or you are offline." }), 300);
            return null;
          }
          const failAt = variant === "dlfail" && id === ASSIST_ID && !dlFailedOnce ? total * 0.4 : Infinity;
          dlTimer = window.setInterval(() => {
            partial[id] = Math.min(total, partial[id] + step);
            if (partial[id] >= failAt) {
              clearInterval(dlTimer);
              dlFailedOnce = true;
              emit("model-download", { id, phase: "failed", downloaded: partial[id], total, error: "download interrupted: connection reset by peer" });
              return;
            }
            if (partial[id] >= total) {
              clearInterval(dlTimer);
              emit("model-download", { id, phase: "verifying", downloaded: total, total, error: null });
              window.setTimeout(() => {
                partial[id] = 0;
                if (id === ASSIST_ID) assistInstalled = true;
                else if (id === "whisper-base.en") modelInstalled = true;
                else extraInstalled.add(id);
                emit("model-download", { id, phase: "done", downloaded: total, total, error: null });
                startLoad(id);
              }, 1500);
            } else emit("model-download", { id, phase: "downloading", downloaded: partial[id], total, error: null });
          }, 250);
          return null;
        }
        case "cancel_download": {
          clearInterval(dlTimer);
          const id = Object.keys(partial).find((k) => partial[k] > 0 && partial[k] < SIZES[k]);
          if (id) emit("model-download", { id, phase: "paused", downloaded: partial[id], total: SIZES[id], error: null });
          return null;
        }
        case "discard_download":
          partial[a.id] = 0;
          return null;
        case "log_dir":
          return "/Users/me/Library/Logs/app.meetesh.desktop";
        case "model_runtime":
          return Object.values(runtime);
        case "retry_model_load":
          startLoad(a.id);
          return null;
        case "phone_app_state": return paState();
        case "phone_app_pair":
          if (!String(a.uri).startsWith("meetesh://pair?")) throw "That is not a Meetesh pairing code";
          Object.assign(pa, { paired: true, laptop: "192.168.1.20", status: "connected", paused: false, kept_secs: 780, points: ["Renewal terms for the Acme contract", "Price is the open question", "Legal wants the draft by Friday"], hints: ["Ask whether the discount applies to the second year as well."], decisions: ["Ship the pricing page on Friday"] });
          return paState();
        case "phone_app_set_paused": pa.paused = !!a.paused; pa.mic_open = !pa.paused; return paState();
        case "phone_app_ask": {
          const q = String(a.text ?? "").trim();
          if (!q) throw "Type a question first.";
          const id = (pa.chat[0]?.id ?? 0) + 1;
          pa.chat.unshift({ id, question: q, answer: null, proposal: null });
          pa.chat = pa.chat.slice(0, 5);
          const star = /^star /i.test(q); // the mock reads "star ..." as a change to confirm
          setTimeout(() => { const l = pa.chat.find((c) => c.id === id); if (l) { if (star) { l.answer = "Star “Acme customer call”?"; l.proposal = "Star “Acme customer call”"; } else l.answer = "Dana asked about the second-year discount; the answer was left open."; emit("phone-app-changed", null); } }, 700);
          return paState();
        }
        case "phone_app_confirm": {
          const l = pa.chat.find((c) => c.id === a.id && c.proposal);
          if (!l) throw "Nothing is waiting for an answer.";
          l.proposal = null;
          setTimeout(() => { l.answer = a.yes ? "Done: Star “Acme customer call”" : "Okay, left it as it was."; emit("phone-app-changed", null); }, 400);
          return paState();
        }
        case "phone_app_forget": Object.assign(pa, { paired: false, laptop: "", points: [], hints: [], decisions: [], chat: [], paused: false }); return paState();
        case "phone_info": return phoneStatus();
        case "set_phone_enabled": phoneOn = !!a.on; return phoneStatus();
        case "phone_pair_offer": {
          if (!phoneOn) throw "Phone connections are off.";
          if (!phones.length) phones.push({ id: 1, name: "Pixel 8", created_at: Math.floor(Date.now() / 1000) - 86400, last_seen: Math.floor(Date.now() / 1000) - 60, revoked: false });
          return { uri: "meetesh://pair?host=192.168.1.20&port=47890&secret=" + "cd".repeat(16) + "&fp=" + "ab".repeat(32), expires_at: Math.floor(Date.now() / 1000) + 300 };
        }
        case "phone_revoke": phones.forEach((p) => p.id === a.id && (p.revoked = true)); return phoneStatus();
        case "mcp_info": return mcpInfo();
        case "set_mcp_enabled": featOn.mcp = !!a.on; return mcpInfo();
        case "set_api_enabled": apiOn = !!a.on; return mcpInfo();
        case "new_api_key": apiKey = Math.random().toString(16).slice(2); return mcpInfo();
        case "people_state": return peopleState();
        case "set_people_enabled": featOn.people = !!a.on; return peopleState();
        case "rename_person": { const p = people.find((x) => x.id === a.id); if (p) p.name = String(a.name).trim(); return peopleState(); }
        case "delete_person": people = people.filter((x) => x.id !== a.id); return peopleState();
        case "forget_voices": people = []; return peopleState();
        case "meeting_voice_speakers": return isAct("people") ? [0, 1, 2] : [];
        case "speaker_suggestions": {
          if (!isAct("people")) return [];
          const named = new Set((transcripts.get(a.id) ?? []).filter((x: any) => x.speaker_name).map((x: any) => x.speaker));
          const p = people.find((x) => x.name === "Priya");
          return p && !named.has(0) && !dismissed.has(`${a.id}:0:${p.id}`) ? [{ speaker: 0, person_id: p.id, name: p.name, score: 0.82 }] : [];
        }
        case "confirm_voice": {
          const p = people.find((x) => x.id === a.personId);
          if (p) { p.samples++; transcripts.set(a.id, (transcripts.get(a.id) ?? []).map((x: any) => (x.speaker === a.speaker ? { ...x, speaker_name: p.name } : x))); }
          return null;
        }
        case "dismiss_voice": dismissed.add(`${a.id}:${a.speaker}:${a.personId}`); return null;
        case "remember_voice": {
          const name = String(a.name).trim();
          const ex = people.find((x) => x.name.toLowerCase() === name.toLowerCase());
          if (ex) ex.samples++; else people.push({ id: people.length + 10, name, samples: 1 });
          return peopleState();
        }
        case "phone_added_secs": return a.id === 2 && !phoneAddedSeen ? 150 : 0;
        case "phone_added_clear": phoneAddedSeen = true; return null;
        case "notes_old_names": {
          const m: any = find(a.id);
          const named = new Set((transcripts.get(a.id) ?? []).filter((x: any) => x.speaker_name).map((x: any) => x.speaker));
          return [...named].map((n: any) => `Speaker ${n + 1}`).filter((l) => new RegExp(`${l}(?!\\d)`).test(m?.summary ?? ""));
        }
        case "rename_speaker": {
          const name = String(a.name).split(/\s+/).filter(Boolean).join(" ");
          if (name.length > 60) throw "A name can be at most 60 characters";
          const isOthers = a.speaker === 200;
          if (a.speaker >= 8 && !isOthers) throw "There is no such speaker";
          transcripts.set(a.id, (transcripts.get(a.id) ?? []).map((s: any) => {
            const hit = isOthers ? s.source === "system" && (s.speaker === undefined || s.speaker === null) : s.speaker === a.speaker;
            return hit ? { ...s, speaker_name: name || null } : s;
          }));
          return null;
        }
        case "meeting_speakers": {
          const segs: any[] = transcripts.get(a.id) ?? [];
          const by = new Map<string, any>();
          for (const x of segs) {
            const key = x.speaker !== undefined && x.speaker !== null ? x.speaker : x.source === "system" ? 200 : null;
            const k = String(key);
            const e = by.get(k) ?? { key, label: key === null ? "You" : key === 200 ? "Others" : `Speaker ${key + 1}`, name: null, lines: 0, talk_ms: 0 };
            if (x.speaker_name) { e.name = x.speaker_name; e.label = x.speaker_name; }
            e.lines++; e.talk_ms += Math.max(0, x.end_ms - x.start_ms);
            by.set(k, e);
          }
          const list = [...by.values()].filter((e) => e.key !== null || by.size > 1);
          return list.sort((p, q) => q.talk_ms - p.talk_ms);
        }
        case "named_speakers": {
          const out = new Map<string, any>();
          for (const [id, segs] of transcripts.entries()) {
            const m: any = find(id as number);
            for (const x of segs as any[]) {
              if (!x.speaker_name) continue;
              const e = out.get(x.speaker_name.toLowerCase()) ?? { name: x.speaker_name, meetings: [] };
              if (!e.meetings.some((y: any) => y.id === id)) e.meetings.push({ id, title: m?.title ?? "Meeting", created_at: m?.created_at ?? 0 });
              out.set(x.speaker_name.toLowerCase(), e);
            }
          }
          return [...out.values()].sort((p, q) => q.meetings.length - p.meetings.length);
        }
        case "rename_speaker_everywhere": {
          let n = 0;
          const name = String(a.new).split(/\s+/).filter(Boolean).join(" ");
          for (const [id, segs] of transcripts.entries()) {
            transcripts.set(id, (segs as any[]).map((x: any) => {
              if (x.speaker_name && x.speaker_name.toLowerCase() === String(a.old).toLowerCase()) { n++; return { ...x, speaker_name: name || null }; }
              return x;
            }));
          }
          return n;
        }
        case "label_speakers": {
          if (!isInstalled("sortformer-v3")) throw "Download the speaker model first (Settings > Models)";
          const segs = transcripts.get(a.id) ?? [];
          let p = 0;
          const t = window.setInterval(() => {
            p += 0.25;
            if (p >= 1) {
              clearInterval(t);
              // other participants alternate between three people; you stay "You"
              let n = 0;
              transcripts.set(a.id, segs.map((s) => (s.source === "system" ? { ...s, speaker: [0, 1, 2, 0, 1][n++ % 5] } : s)));
              emit("speakers-progress", { meeting_id: a.id, progress: 1, done: true, found: 3, error: null });
            } else emit("speakers-progress", { meeting_id: a.id, progress: p, done: false, found: 0, error: null });
          }, 300);
          return null;
        }
        case "get_transcript":
          return transcripts.get(a.id) ?? [];
        case "transcribe_meeting": {
          let p = 0;
          const t = window.setInterval(() => {
            p += 0.1;
            if (p >= 1) {
              clearInterval(t);
              emit("transcribe-progress", { meeting_id: a.id, progress: 1, done: true, cancelled: false, error: null });
            } else emit("transcribe-progress", { meeting_id: a.id, progress: p, done: false, cancelled: false, error: null });
          }, 400);
          return null;
        }
        case "active_transcription":
          return null;
        default:
          return null; // cancel_download, cancel_transcription, delete_model, ...
      }
    },
    { shouldMockEvents: true },
  );
}
