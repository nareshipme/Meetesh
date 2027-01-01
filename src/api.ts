import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface Meeting {
  id: number;
  title: string;
  created_at: number; // unix seconds
  /** Meeting notes as Markdown ("" until written). */
  summary: string;
  /** Who chose the title: the date placeholder, the model, or the user (never replaced automatically). */
  title_source: "default" | "model" | "user";
  /** Model that wrote the notes. */
  summary_model: string;
  transcript_model: string;
  /** Goals typed by the user; context for live hints. */
  agenda: string;
  status: "stopped" | "recording" | "recovered";
  duration_ms: number;
  audio_dir: string;
  /** The other participants (sound from this computer) were recorded as a second track. */
  has_system_audio: boolean;
  /** Set by the person. */
  starred: boolean;
  /** One category ("" = none): Stand-up, 1:1, ... or their own. */
  category: string;
  labels: string[];
}

export interface SearchMatch {
  kind: "title" | "notes" | "transcript";
  /** Text around the match; matched words sit between \u0001 and \u0002. */
  snippet: string;
  /** For transcript lines: when it was said. */
  start_ms: number | null;
}

export interface SearchResult {
  meeting_id: number;
  title: string;
  created_at: number;
  matches: SearchMatch[];
}

export interface InputDevice {
  name: string;
  is_default: boolean;
}

export interface TranscriptSegment {
  start_ms: number;
  end_ms: number;
  text: string;
  /** "mic" = you, "system" = the other participants. */
  source: "mic" | "system";
  /** Who spoke (0-based, shown as "Speaker N"), when speakers were told apart. */
  speaker?: number | null;
  /** The name given to that speaker in this meeting, if any. */
  speaker_name?: string | null;
  /** The line in English, once translated on request (the original stays in `text`). */
  translation?: string | null;
}

/** Telling the speakers of a finished meeting apart. */
export interface SpeakersEvent {
  meeting_id: number;
  progress: number;
  done: boolean;
  /** How many different speakers were found (0 or 1: nothing was labelled). */
  found: number;
  error: string | null;
}

export interface SystemAudioSupport {
  available: boolean;
  /** Why not, in words for the user. Empty when available. */
  reason: string;
  /** The system refused earlier in this session: new recordings do not ask again unless the person ticks the box. */
  refused?: string | null;
}

export interface StartedRecording {
  meeting: Meeting;
  /** Set when the other participants were asked for but could not be captured. */
  system_audio_error: string | null;
}

export interface ModelInfo {
  id: string;
  /** "asr" = speech recognition, "assist" = live hints */
  role: "asr" | "assist" | "diarize" | "voiceprint";
  name: string;
  description: string;
  size_bytes: number;
  license: string;
  installed: boolean;
  /** Bytes on disk for a paused or failed download. */
  partial_bytes: number;
  is_default: boolean;
  /** Which jobs currently use this model: speech ("asr"), hints ("assist"), notes ("summary"). */
  selected_for: Array<"asr" | "assist" | "summary">;
  /** The files, for downloading by hand: where each goes in the models folder, where it comes from, size, checksum. */
  files: ModelFile[];
  /** Speech models: "english" (English only), "multilingual" (follows the speech language) "one-language" (one fixed language, picked by picking the model) or "auto" (detects it); "" otherwise. */
  speech: "english" | "multilingual" | "one-language" | "auto" | "";
}

export interface ModelFile {
  name: string;
  url: string;
  size_bytes: number;
  sha256: string;
}

/** How models are fetched when the normal way is blocked. */
export interface NetworkSettings {
  /** "" = the system's proxy, if any. */
  proxy: string;
  /** "" = Hugging Face. */
  mirror: string;
}

export type ModelSlot = "asr" | "assist" | "summary";

/** The model chosen for each job. `summary_follows_hints`: notes use the same model as hints. */
export interface ModelSelection {
  asr: string;
  assist: string;
  summary: string;
  summary_follows_hints: boolean;
}

export type DownloadPhase = "downloading" | "verifying" | "paused" | "failed" | "done";

export interface DownloadEvent {
  id: string;
  phase: DownloadPhase;
  downloaded: number;
  total: number;
  error: string | null;
}

/** What the user chose for online meeting notes (the API key is never part of this). */
export interface OnlineSettings {
  enabled: boolean;
  auto: boolean;
  preset: string;
  base_url: string;
  auth_header: string;
  model: string;
}

export interface OnlinePreset {
  id: string;
  name: string;
  base_url: string;
  model: string;
  free_only: boolean;
  note: string;
}

export interface OnlineStatus extends OnlineSettings {
  has_key: boolean;
  keychain_error: string | null;
  presets: OnlinePreset[];
}

export type PermissionStatus = "granted" | "denied" | "restricted" | "not_granted" | "off" | "unknown" | "not_needed" | "unsupported";

/** One row of the permissions list (the wording comes from the core, so it is the same everywhere). */
export interface Permission {
  id: string;
  name: string;
  feature: string;
  need: "required" | "optional";
  status: PermissionStatus;
  detail: string;
  /** Meetesh can make the system show its prompt now. */
  can_request: boolean;
  /** The system's own settings page can be opened from here (that is where a permission is taken back). */
  opens_settings: boolean;
  /** A switch inside Meetesh; null when there is none. */
  switch: boolean | null;
  without: string;
}

/** What listening is doing: off, watching for a meeting, recording one by itself, or paused. */
export interface ListenState {
  mode: "off" | "listening" | "recording" | "paused";
  meeting_id: number | null;
  /** Unix seconds when a pause ends; null means until resumed. */
  paused_until: number | null;
  /** The other participants' audio is watched too. */
  system: boolean;
  /** Why listening is off when that was not the person's doing. */
  error: string | null;
  /** Something to know while listening carries on (for example, only the microphone is heard). */
  notice?: string | null;
  /** Meetings thrown away for holding next to no speech. */
  discarded: number;
}

export type FeatureGroup = "recording" | "hints" | "notes" | "privacy";

/** A switchable feature: the switch, and whether it is actually working. */
export interface Feature {
  id: string;
  name: string;
  description: string;
  group: FeatureGroup;
  on: boolean;
  /** On, and everything it needs is on too. */
  active: boolean;
  /** Name of the feature it needs that is not working. */
  blocked_by: string | null;
  can_turn_on: boolean;
  /** Turning it on needs setup somewhere else. */
  setup: string | null;
  privacy: string | null;
}

export type LoadState = "idle" | "loading" | "warming" | "ready" | "failed";

/** Where an installed model is on its way into memory. */
export interface ModelLoadEvent {
  id: string;
  role: "asr" | "assist";
  state: LoadState;
  /** 0..1 when the loader reports real progress; null = indeterminate. */
  progress: number | null;
  /** "GPU", "CPU", or "CPU (GPU failed)" when the GPU could not run the model. */
  backend: string | null;
  error: string | null;
}

export interface TranscribeEvent {
  meeting_id: number;
  progress: number;
  done: boolean;
  cancelled: boolean;
  error: string | null;
}

export interface ImportEvent {
  meeting_id: number;
  progress: number;
  done: boolean;
  error: string | null;
}

export interface LiveSegmentsEvent {
  meeting_id: number;
  segments: TranscriptSegment[];
}

export interface LiveDoneEvent {
  meeting_id: number;
  full_pass_started: boolean;
}

export type NotesState = "idle" | "queued" | "running" | "paused";

export interface SummaryStatus {
  state: NotesState;
  /** Notes jobs ahead of this one (queued only). */
  position: number;
  /** Why it waits: a hint is being written, or you are recording. */
  paused_for: "hint" | "recording" | null;
}

export interface SummaryEvent {
  meeting_id: number;
  state: "queued" | "running" | "paused" | "finished";
  position: number;
  paused_for: "hint" | "recording" | null;
  done: number;
  total: number;
  /** The run ended (written, cancelled or failed); reload the meeting. */
  finished: boolean;
  cancelled: boolean;
  error: string | null;
}

/** Why a hint was offered without being asked; null for a hint the user requested. */
export type HintTrigger = "question" | "pause" | null;
export type AutoHintMode = "off" | "questions" | "questions_and_pauses";

/** The live list of what is being discussed. Also sent when the setting is switched (meeting_id may be 0). */
export interface LivePointsState {
  meeting_id: number;
  enabled: boolean;
  /** What is being discussed right now. */
  now: string;
  points: string[];
  /** An update is being written. */
  updating: boolean;
}

export interface HintPieceEvent {
  trigger: HintTrigger;
  meeting_id: number;
  hint_id: number;
  /** Everything generated so far (raw). */
  text: string;
}

/** An earlier meeting whose notes the model was shown for a hint. */
export interface HintSource {
  meeting_id: number;
  title: string;
  /** "Mon 16 Nov" */
  day: string;
}

export interface HintDoneEvent {
  sources: HintSource[];
  trigger: HintTrigger;
  meeting_id: number;
  hint_id: number;
  /** Cleaned hint; null when the model had nothing useful to say. */
  text: string | null;
  cancelled: boolean;
  error: string | null;
  first_token_ms: number;
  total_ms: number;
  tokens: number;
  on_gpu: boolean;
  /** The GPU failed and the CPU took over for this hint. */
  cpu_fallback: boolean;
}

// Thin typed wrapper over the Rust commands. Keep all invoke() calls here so the
// UI never depends on Tauri directly (easier to mock in tests, and for mobile).
export interface Person {
  id: number;
  name: string;
  samples: number;
}
export interface PeopleState {
  enabled: boolean;
  labels_on: boolean;
  model_installed: boolean;
  people: Person[];
}
export interface Suggestion {
  speaker: number;
  person_id: number;
  name: string;
  score: number;
}

export interface PairedPhone {
  id: number;
  name: string;
  created_at: number;
  last_seen: number | null;
  revoked: boolean;
}
export interface PhoneStatus {
  running: boolean;
  port: number | null;
  /** This computer's address on the local network, if it has one. */
  address: string | null;
  fingerprint: string;
  devices: PairedPhone[];
  /** Ids of the phones connected right now. */
  connected: number[];
}
/** What the phone app shows (the Meetesh phone app, not the laptop). */
export interface PhoneAppState {
  paired: boolean;
  /** Paired from a code, but the laptop has not accepted this phone yet. */
  pairing: boolean;
  laptop: string;
  status: "connecting" | "connected" | "offline" | "refused";
  /** Why the laptop refused this phone (status "refused"), or why it could not be reached (status "offline"). */
  message: string;
  paused: boolean;
  /** Whether the microphone is open right now. */
  mic_open: boolean;
  /** Why it is not open when it should be. */
  mic_error: string;
  /** Seconds of audio the phone still keeps because the laptop has not confirmed them. */
  kept_secs: number;
  points: string[];
  hints: string[];
  decisions: string[];
  /** Questions asked of the laptop's Chat, newest first. */
  chat: { id: number; question: string; answer: string | null; /** A change the laptop wants a yes or no to; null when nothing waits. */ proposal: string | null }[];
}
export interface PairOffer {
  /** What the QR code carries. */
  uri: string;
  /** Unix seconds. */
  expires_at: number;
}
export interface McpInfo {
  enabled: boolean;
  command: string;
  args: string[];
  config: string;
  /** Text to paste into an AI agent that can run commands. */
  command_text: string;
  api_enabled: boolean;
  /** On, but not running, means another program has its port. */
  api_running: boolean;
  /** Text to paste into an AI agent that can make web requests; holds the access key. Empty while the API is off. */
  api_text: string;
}

/** A thread offered as "Suggested Now" because it matches your profile or has actions open for you. Only a suggestion. */
export interface ThreadSuggestion {
  track_id: number;
  name: string;
  score: number;
  reason: string;
}
/** Something worth a look: a thread gone quiet, or an action of yours due soon. Only offered. */
export interface Nudge {
  key: string;
  kind: "quiet" | "due" | "senior";
  track_id: number | null;
  action_id: number | null;
  title: string;
  detail: string;
  urgency: number;
}
export interface Track {
  id: number;
  name: string;
  name_source: "auto" | "model" | "user";
  summary: string;
  created_at: number;
  updated_at: number;
  meetings: number;
  open_actions: number;
  /** "none" | "now" | "next" | "later": set by the person, never by the app. */
  priority: "none" | "now" | "next" | "later";
  /** Done / In progress / Blocked on / Next step / Changed, one per line. */
  status: string;
  /** What the person says it is about ("" for tracks the app found). */
  description: string;
  /** Place inside its Now / Next / Later column, lowest first. */
  sort_order: number;
}
/** How far "Write clearer titles" has got. */
export interface TitleProgress {
  done: number;
  total: number;
  running: boolean;
  error: string | null;
}
/** A stretch of a meeting that looks like it belongs to a track ("Find related meetings"). */
export interface GatherSuggestion {
  meeting_id: number;
  meeting_title: string;
  meeting_at: number;
  start_ms: number;
  end_ms: number;
  excerpt: string;
  words: number;
  score: number;
  /** The track the app filed it under, if any (adding it moves it). */
  now_in: string | null;
}
/** How far "Find tracks" has got. */
/** A place a chat answer was based on. */
/** One speaker of one meeting. `key` is what renaming needs (200 = Others); null for You. */
export interface MeetingSpeaker {
  key: number | null;
  label: string;
  name: string | null;
  lines: number;
  talk_ms: number;
}
export interface NamedSpeaker {
  name: string;
  meetings: { id: number; title: string; created_at: number }[];
}
/** Who the person is, written by them in Settings > Profile. */
export interface Profile {
  name: string;
  nicknames: string[];
  role: string;
  about: string;
  /** People whose requests matter more: an action they asked you to do shows under "Worth a look". */
  senior: string[];
}
export interface CategorySuggestion {
  meeting_id: number;
  title: string;
  category: string;
  reason: string;
}
export interface MeetingFacets {
  meeting_id: number;
  tracks: string[];
  speakers: string[];
}
/** How an answer should be written. */
export type ChatFormat = "answer" | "bullets" | "table" | "email" | "status" | "summary";

export interface ChatSource {
  /** null for the meeting being recorded right now. */
  meeting_id: number | null;
  title: string;
  day: string;
  excerpt: string;
  start_ms: number | null;
  /** The answer cites this place as [n]. */
  cited: boolean;
}
export interface ChatEntry {
  id: number;
  role: "user" | "assistant";
  text: string;
  sources: ChatSource[];
  created_at: number;
}
/** One change Chat can make after the person confirms it. */
export type ChatAction =
  | { kind: "star"; meeting_id: number; starred: boolean }
  | { kind: "set_category"; meeting_id: number; category: string }
  | { kind: "add_thread_action"; track_id: number; meeting_id: number; text: string }
  | { kind: "remove_thread_action"; action_id: number }
  | { kind: "rename_thread"; track_id: number; name: string };
export interface ChatProposal {
  action: ChatAction;
  summary: string;
  detail: string;
}
/** `question`: an ordinary question; `proposal`: a change to confirm; `unclear`: it looked like a change but could not be read. */
export type ChatParsed = { result: "question" } | { result: "proposal"; proposal: ChatProposal } | { result: "unclear"; message: string };
export interface ChatDone {
  entry: ChatEntry | null;
  sources: ChatSource[];
  cancelled: boolean;
  error: string | null;
}
export interface FindProgress {
  done: number;
  total: number;
  running: boolean;
}
/** One thing live assist said during a meeting: a hint, or a change in the "now discussing" list. */
export interface AssistEntry {
  id: number;
  meeting_id: number;
  kind: "hint" | "points";
  /** Hints: why it was offered ("question", "pause"); empty when the person asked. */
  trigger: string;
  text: string;
  /** Hints: earlier meetings it drew on. Points: the list so far. */
  items: string[];
  created_at: number;
}
export interface TrackSegment {
  id: number;
  track_id: number | null;
  meeting_id: number;
  meeting_title: string;
  meeting_at: number;
  start_ms: number;
  end_ms: number;
  excerpt: string;
  words: number;
  state: "assigned" | "candidate" | "unfiled";
  rejected_from: number | null;
}
export interface TrackAction {
  id: number;
  track_id: number | null;
  meeting_id: number;
  text: string;
  done: boolean;
  closed_hint: string;
  created_at: number;
  owner: string;
  asker: string;
  /** Unix seconds at midnight UTC, or null. */
  due_at: number | null;
}
export interface TrackDetail {
  track: Track;
  segments: TrackSegment[];
  actions: TrackAction[];
}

export const api = {
  tracksList: () => invoke<Track[]>("tracks_list"),
  trackDetail: (id: number) => invoke<TrackDetail>("track_detail", { id }),
  meetingAssistLog: (meetingId: number) => invoke<AssistEntry[]>("meeting_assist_log", { meetingId }),
  meetingActions: (meetingId: number) => invoke<TrackAction[]>("meeting_actions", { meetingId }),
  meetingTracks: (meetingId: number) => invoke<TrackSegment[]>("meeting_tracks", { meetingId }),
  trackRename: (id: number, name: string) => invoke<void>("track_rename", { id, name }),
  homeNudges: () => invoke<Nudge[]>("home_nudges"),
  dismissNudge: (key: string) => invoke<void>("dismiss_nudge", { key }),
  threadSuggestions: () => invoke<ThreadSuggestion[]>("thread_suggestions"),
  hideThreadSuggestion: (id: number) => invoke<void>("hide_thread_suggestion", { id }),
  trackPlace: (id: number, priority: "now" | "next" | "later", before: number | null) => invoke<void>("track_place", { id, priority, before }),
  trackSetPriority: (id: number, priority: Track["priority"]) => invoke<void>("track_set_priority", { id, priority }),
  trackMerge: (from: number, into: number) => invoke<void>("track_merge", { from, into }),
  trackDelete: (id: number) => invoke<void>("track_delete", { id }),
  trackSplit: (id: number, segmentIds: number[], name: string) => invoke<number>("track_split", { id, segmentIds, name }),
  trackRejectSegment: (segmentId: number) => invoke<void>("track_reject_segment", { segmentId }),
  trackSetActionDone: (id: number, done: boolean) => invoke<void>("track_set_action_done", { id, done }),
  widgetOpen: () => invoke<void>("widget_open"),
  widgetClose: () => invoke<void>("widget_close"),
  widgetSetOnTop: (onTop: boolean) => invoke<void>("widget_set_on_top", { onTop }),
  profileGet: () => invoke<Profile>("profile_get"),
  profileSet: (profile: Profile) => invoke<Profile>("profile_set", { profile }),
  chatSend: (question: string, format?: ChatFormat) => invoke<ChatEntry>("chat_send", { question, format }),
  chatPropose: (request: string) => invoke<ChatParsed>("chat_propose", { request }),
  chatApply: (action: ChatAction) => invoke<ChatAction | null>("chat_apply", { action }),
  chatSaveNote: (question: string, text: string) => invoke<Meeting>("chat_save_note", { question, text }),
  chatCancel: () => invoke<void>("chat_cancel"),
  chatHistory: () => invoke<ChatEntry[]>("chat_history"),
  chatClear: () => invoke<void>("chat_clear"),
  chatDelete: (id: number) => invoke<void>("chat_delete", { id }),
  onChatPiece: (cb: (p: { text: string; restart: boolean }) => void) => listen<{ text: string; restart: boolean }>("chat-piece", (e) => cb(e.payload)),
  onChatDone: (cb: (d: ChatDone) => void) => listen<ChatDone>("chat-done", (e) => cb(e.payload)),
  tracksFind: (meetingId: number | null, redo: boolean) => invoke<number>("tracks_find", { meetingId, redo }),
  trackGather: (id: number) => invoke<GatherSuggestion[]>("track_gather", { id }),
  trackGatherAccept: (id: number, suggestion: GatherSuggestion) => invoke<void>("track_gather_accept", { id, suggestion }),
  trackGatherReject: (id: number, suggestion: GatherSuggestion) => invoke<void>("track_gather_reject", { id, suggestion }),
  tracksWriteTitles: (ids: number[] | null) => invoke<number>("tracks_write_titles", { ids }),
  onTracksTitlesProgress: (cb: (p: TitleProgress) => void) => listen<TitleProgress>("tracks-titles-progress", (e) => cb(e.payload)),
  trackCreate: (name: string, description: string) => invoke<number>("track_create", { name, description }),
  trackSetDescription: (id: number, description: string) => invoke<void>("track_set_description", { id, description }),
  onTracksFindProgress: (cb: (p: FindProgress) => void) => listen<FindProgress>("tracks-find-progress", (e) => cb(e.payload)),
  trackEditAction: (id: number, text: string, owner: string | null = null, due: string | null = null) => invoke<void>("track_edit_action", { id, text, owner, due }),
  trackDeleteAction: (id: number) => invoke<void>("track_delete_action", { id }),
  tracksDeleteMany: (ids: number[]) => invoke<void>("tracks_delete_many", { ids }),
  tracksMergeMany: (from: number[], into: number) => invoke<void>("tracks_merge_many", { from, into }),
  tracksSetPriorityMany: (ids: number[], priority: string) => invoke<void>("tracks_set_priority_many", { ids, priority }),
  actionsSetDoneMany: (ids: number[], done: boolean) => invoke<void>("actions_set_done_many", { ids, done }),
  actionsDeleteMany: (ids: number[]) => invoke<void>("actions_delete_many", { ids }),
  tracksUndo: () => invoke<boolean>("tracks_undo"),
  tracksCanUndo: () => invoke<boolean>("tracks_can_undo"),
  onTracksChanged: (cb: () => void) => listen("tracks-changed", () => cb()),
  listMeetings: () => invoke<Meeting[]>("list_meetings"),
  createMeeting: (title?: string) => invoke<Meeting>("create_meeting", { title }),
  renameMeeting: (id: number, title: string) => invoke<Meeting>("rename_meeting", { id, title }),
  deleteMeeting: (id: number) => invoke<void>("delete_meeting", { id }),
  meetingSetStarred: (id: number, starred: boolean) => invoke<Meeting>("meeting_set_starred", { id, starred }),
  meetingSetCategory: (id: number, category: string) => invoke<Meeting>("meeting_set_category", { id, category }),
  meetingAddLabel: (id: number, label: string) => invoke<Meeting>("meeting_add_label", { id, label }),
  meetingRemoveLabel: (id: number, label: string) => invoke<Meeting>("meeting_remove_label", { id, label }),
  meetingsSetStarred: (ids: number[], starred: boolean) => invoke<void>("meetings_set_starred", { ids, starred }),
  pendingCategorySuggestion: (id: number) => invoke<CategorySuggestion | null>("pending_category_suggestion", { id }),
  answerCategorySuggestion: (id: number, accept: boolean) => invoke<Meeting>("answer_category_suggestion", { id, accept }),
  suggestCategories: () => invoke<CategorySuggestion[]>("suggest_categories"),
  meetingFacets: () => invoke<MeetingFacets[]>("meeting_facets"),
  meetingsSetCategory: (ids: number[], category: string) => invoke<void>("meetings_set_category", { ids, category }),
  meetingsAddLabel: (ids: number[], label: string) => invoke<void>("meetings_add_label", { ids, label }),
  meetingCategories: () => invoke<string[]>("meeting_categories"),
  meetingLabels: () => invoke<string[]>("meeting_labels"),
  deleteMeetings: (ids: number[]) => invoke<void>("delete_meetings", { ids }),
  searchMeetings: (query: string) => invoke<SearchResult[]>("search_meetings", { query }),
  meetingMarkdown: (id: number) => invoke<string>("meeting_markdown", { id }),
  exportMarkdown: (id: number) => invoke<string>("export_markdown", { id }),
  listInputDevices: () => invoke<InputDevice[]>("list_input_devices"),
  activeRecording: () => invoke<number | null>("active_recording"),
  /** How long the meeting being recorded has been going, in ms (null when nothing is recorded). */
  recordingElapsed: () => invoke<number | null>("recording_elapsed"),
  systemAudioSupport: () => invoke<SystemAudioSupport>("system_audio_support"),
  resumeRecording: (meetingId: number, device?: string, systemAudio?: boolean) =>
    invoke<StartedRecording>("resume_recording", { meetingId, device, systemAudio }),
  startRecording: (meetingId: number, device?: string, systemAudio?: boolean) =>
    invoke<StartedRecording>("start_recording", { meetingId, device, systemAudio }),
  stopRecording: () => invoke<Meeting>("stop_recording"),
  exportAudio: (id: number) => invoke<string>("export_audio", { id }),
  listModels: () => invoke<ModelInfo[]>("list_models"),
  modelSelection: () => invoke<ModelSelection>("model_selection"),
  /** `id` "" with slot "summary" means "same as hints". */
  selectModel: (slot: ModelSlot, id: string) => invoke<ModelSelection>("select_model", { slot, id }),
  /** The language speech is expected in: "auto", "en", "hi", "te", "zh" or "fr". */
  speechLanguage: () => invoke<string>("speech_language"),
  setSpeechLanguage: (code: string) => invoke<string>("set_speech_language", { code }),
  downloadModel: (id: string) => invoke<void>("download_model", { id }),
  cancelDownload: () => invoke<void>("cancel_download"),
  deleteModel: (id: string) => invoke<void>("delete_model", { id }),
  discardDownload: (id: string) => invoke<void>("discard_download", { id }),
  modelRuntime: () => invoke<ModelLoadEvent[]>("model_runtime"),
  retryModelLoad: (id: string) => invoke<void>("retry_model_load", { id }),
  logDir: () => invoke<string | null>("log_dir"),
  onModelLoad: (cb: (e: ModelLoadEvent) => void) => listen<ModelLoadEvent>("model-load", (e) => cb(e.payload)),
  getTranscript: (id: number) => invoke<TranscriptSegment[]>("get_transcript", { id }),
  transcribeMeeting: (id: number, modelId: string | null = null, language: string | null = null) => invoke<void>("transcribe_meeting", { id, modelId, language }),
  cancelTranscription: () => invoke<void>("cancel_transcription"),
  activeTranscription: () => invoke<number | null>("active_transcription"),
  onDownload: (cb: (e: DownloadEvent) => void) => listen<DownloadEvent>("model-download", (e) => cb(e.payload)),
  importAudio: (path: string) => invoke<Meeting>("import_audio", { path }),
  onImport: (cb: (e: ImportEvent) => void) => listen<ImportEvent>("import-progress", (e) => cb(e.payload)),
  /** Files dropped on the window (their paths; Tauri only gives paths in the app). */
  onFileDrop: (cb: (paths: string[]) => void) =>
    listen<{ paths: string[] }>("tauri://drag-drop", (e) => cb(e.payload.paths ?? [])),
  onTranscribe: (cb: (e: TranscribeEvent) => void) =>
    listen<TranscribeEvent>("transcribe-progress", (e) => cb(e.payload)),
  onLiveSegments: (cb: (e: LiveSegmentsEvent) => void) =>
    listen<LiveSegmentsEvent>("live-segments", (e) => cb(e.payload)),
  onLiveDone: (cb: (e: LiveDoneEvent) => void) => listen<LiveDoneEvent>("live-done", (e) => cb(e.payload)),
  setAgenda: (id: number, agenda: string) => invoke<Meeting>("set_agenda", { id, agenda }),
  requestHint: (meetingId: number) => invoke<number>("request_hint", { meetingId }),
  cancelHint: () => invoke<void>("cancel_hint"),
  getLivePoints: () => invoke<LivePointsState>("get_live_points"),
  setLivePoints: (enabled: boolean) => invoke<void>("set_live_points", { enabled }),
  onLivePoints: (cb: (e: LivePointsState) => void) => listen<LivePointsState>("live-points", (e) => cb(e.payload)),
  getAutoHints: () => invoke<AutoHintMode>("get_auto_hints"),
  setAutoHints: (mode: AutoHintMode) => invoke<void>("set_auto_hints", { mode }),
  assistReady: () => invoke<boolean>("assist_ready"),
  activeHint: () => invoke<number | null>("active_hint"),
  onHintPiece: (cb: (e: HintPieceEvent) => void) => listen<HintPieceEvent>("hint-piece", (e) => cb(e.payload)),
  onHintDone: (cb: (e: HintDoneEvent) => void) => listen<HintDoneEvent>("hint-done", (e) => cb(e.payload)),
  summarizeMeeting: (id: number) => invoke<void>("summarize_meeting", { id }),
  /** Translate the meeting's transcript lines into English with the on-device model (in the background). */
  translateMeeting: (id: number) => invoke<void>("translate_meeting", { id }),
  clearTranslation: (id: number) => invoke<void>("clear_translation", { id }),
  /** Stop this meeting's notes, or take them out of the line. */
  cancelSummary: (id: number) => invoke<void>("cancel_summary", { id }),
  summaryStatus: (id: number) => invoke<SummaryStatus>("summary_status", { id }),
  clearSummary: (id: number) => invoke<Meeting>("clear_summary", { id }),
  openLink: (id: string) => invoke<void>("open_link", { id }),
  networkSettings: () => invoke<NetworkSettings>("network_settings"),
  setNetworkSettings: (settings: NetworkSettings) => invoke<NetworkSettings>("set_network_settings", { settings }),
  testDownloadAddress: (settings: NetworkSettings) => invoke<string>("test_download_address", { settings }),
  modelsFolder: () => invoke<string>("models_folder"),
  openModelsFolder: () => invoke<void>("open_models_folder"),
  verifyModelFiles: (id: string) => invoke<string[]>("verify_model_files", { id }),
  notesOldNames: (id: number) => invoke<string[]>("notes_old_names", { id }),
  /** Seconds of sound the phone sent late that were put into this meeting after it ended (0 = none, or seen). */
  phoneAddedSecs: (id: number) => invoke<number>("phone_added_secs", { id }),
  phoneAddedClear: (id: number) => invoke<void>("phone_added_clear", { id }),
  meetingSpeakers: (id: number) => invoke<MeetingSpeaker[]>("meeting_speakers", { id }),
  namedSpeakers: () => invoke<NamedSpeaker[]>("named_speakers"),
  renameSpeakerEverywhere: (old: string, name: string) => invoke<number>("rename_speaker_everywhere", { old, new: name }),
  renameSpeaker: (id: number, speaker: number, name: string) => invoke<void>("rename_speaker", { id, speaker, name }),
  phoneAppState: () => invoke<PhoneAppState>("phone_app_state"),
  phoneAppPair: (uri: string) => invoke<PhoneAppState>("phone_app_pair", { uri }),
  phoneAppSetPaused: (paused: boolean) => invoke<PhoneAppState>("phone_app_set_paused", { paused }),
  phoneAppAsk: (text: string) => invoke<PhoneAppState>("phone_app_ask", { text }),
  phoneAppConfirm: (id: number, yes: boolean) => invoke<PhoneAppState>("phone_app_confirm", { id, yes }),
  phoneAppForget: () => invoke<PhoneAppState>("phone_app_forget"),
  onPhoneAppChanged: (cb: () => void) => listen("phone-app-changed", () => cb()),
  phoneInfo: () => invoke<PhoneStatus>("phone_info"),
  setPhoneEnabled: (on: boolean) => invoke<PhoneStatus>("set_phone_enabled", { on }),
  phonePairOffer: () => invoke<PairOffer>("phone_pair_offer"),
  phoneRevoke: (id: number) => invoke<PhoneStatus>("phone_revoke", { id }),
  mcpInfo: () => invoke<McpInfo>("mcp_info"),
  setMcpEnabled: (on: boolean) => invoke<McpInfo>("set_mcp_enabled", { on }),
  setApiEnabled: (on: boolean) => invoke<McpInfo>("set_api_enabled", { on }),
  newApiKey: () => invoke<McpInfo>("new_api_key"),
  peopleState: () => invoke<PeopleState>("people_state"),
  setPeopleEnabled: (on: boolean) => invoke<PeopleState>("set_people_enabled", { on }),
  renamePerson: (id: number, name: string) => invoke<PeopleState>("rename_person", { id, name }),
  deletePerson: (id: number) => invoke<PeopleState>("delete_person", { id }),
  forgetVoices: () => invoke<PeopleState>("forget_voices"),
  speakerSuggestions: (id: number) => invoke<Suggestion[]>("speaker_suggestions", { id }),
  confirmVoice: (id: number, speaker: number, personId: number) => invoke<void>("confirm_voice", { id, speaker, personId }),
  dismissVoice: (id: number, speaker: number, personId: number) => invoke<void>("dismiss_voice", { id, speaker, personId }),
  rememberVoice: (id: number, speaker: number, name: string) => invoke<PeopleState>("remember_voice", { id, speaker, name }),
  meetingVoiceSpeakers: (id: number) => invoke<number[]>("meeting_voice_speakers", { id }),
  labelSpeakers: (id: number) => invoke<void>("label_speakers", { id }),
  onSpeakers: (cb: (e: SpeakersEvent) => void) => listen<SpeakersEvent>("speakers-progress", (e) => cb(e.payload)),
  getAudioRetention: () => invoke<string>("get_audio_retention"),
  setAudioRetention: (policy: string) => invoke<string>("set_audio_retention", { policy }),
  audioPinned: (id: number) => invoke<boolean>("audio_pinned", { id }),
  setAudioPinned: (id: number, pinned: boolean) => invoke<void>("set_audio_pinned", { id, pinned }),
  getListenState: () => invoke<ListenState>("get_listen_state"),
  setListening: (enabled: boolean, consent: boolean, device?: string) => invoke<void>("set_listening", { enabled, consent, device: device ?? null }),
  pauseListening: (minutes: number | null) => invoke<void>("pause_listening", { minutes }),
  resumeListening: () => invoke<void>("resume_listening"),
  onTrayNewRecording: (cb: () => void) => listen("tray-new-recording", () => cb()),
  onTrayOpenMeeting: (cb: (id: number) => void) => listen<number>("tray-open-meeting", (e) => cb(e.payload)),
  onTraySettings: (cb: () => void) => listen("tray-settings", () => cb()),
  onRecordingChanged: (cb: () => void) => listen("recording-changed", () => cb()),
  onListenState: (cb: (e: ListenState) => void) => listen<ListenState>("listen-state", (e) => cb(e.payload)),
  listFeatures: () => invoke<Feature[]>("list_features"),
  setFeature: (id: string, on: boolean) => invoke<Feature[]>("set_feature", { id, on }),
  listPermissions: () => invoke<Permission[]>("list_permissions"),
  requestPermission: (id: string) => invoke<void>("request_permission", { id }),
  openSystemSettings: (id: string) => invoke<void>("open_system_settings", { id }),
  setPermissionSwitch: (id: string, on: boolean) => invoke<Permission[]>("set_permission_switch", { id, on }),
  onlineStatus: () => invoke<OnlineStatus>("online_status"),
  saveOnline: (settings: OnlineSettings, consent: boolean) => invoke<OnlineStatus>("save_online", { settings, consent }),
  setOnlineKey: (key: string) => invoke<OnlineStatus>("set_online_key", { key }),
  clearOnlineKey: () => invoke<OnlineStatus>("clear_online_key"),
  testOnline: (settings: OnlineSettings) => invoke<void>("test_online", { settings }),
  listOnlineModels: (settings: OnlineSettings) => invoke<string[]>("list_online_models", { settings }),
  onTranslation: (cb: (e: SummaryEvent) => void) => listen<SummaryEvent>("translation-progress", (e) => cb(e.payload)),
  onSummary: (cb: (e: SummaryEvent) => void) => listen<SummaryEvent>("summary-progress", (e) => cb(e.payload)),
  /** The recording moved to another microphone: its name, or null while none is connected. */
  onMicrophone: (cb: (name: string | null) => void) => listen<string | null>("recording-microphone", (e) => cb(e.payload)),
  /** The sound of the recording cannot be saved (why), or null when it is saved again. */
  onNotSaved: (cb: (why: string | null) => void) => listen<string | null>("recording-not-saved", (e) => cb(e.payload)),
  onLevel: (cb: (level: number) => void) => listen<number>("recording-level", (e) => cb(e.payload)),
};
