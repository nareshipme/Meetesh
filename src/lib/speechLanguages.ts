/** The languages speech can be set to (Whisper multilingual models). Same list as the core's `asr::languages`. */
export const SPEECH_LANGUAGES: Array<{ code: string; name: string; own: string }> = [
  { code: "auto", name: "Detect automatically", own: "" },
  { code: "en", name: "English", own: "English" },
  { code: "hi", name: "Hindi", own: "हिन्दी" },
  { code: "te", name: "Telugu", own: "తెలుగు" },
  { code: "zh", name: "Chinese", own: "中文" },
  { code: "fr", name: "French", own: "Français" },
];

export const languageLabel = (l: { name: string; own: string }) => (l.own && l.own !== l.name ? `${l.name} (${l.own})` : l.name);
