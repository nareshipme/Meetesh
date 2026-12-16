import type { TranscriptSegment } from "../api";

/** The name shown for a line: "You" / "Others" when both sides of a call were recorded, "Speaker N" once speakers are told apart. */
export function who(s: TranscriptSegment, twoSided: boolean): string | null {
  if (s.speaker !== undefined && s.speaker !== null) return s.speaker_name?.trim() || `Speaker ${s.speaker + 1}`;
  if (!twoSided) return null;
  return s.source === "system" ? s.speaker_name?.trim() || "Others" : "You";
}

/** What renaming a line's speaker needs: 0.. for Speaker N, 200 for "Others" (one other side, not told apart); null for You or unknown. */
export function speakerKey(s: TranscriptSegment, twoSided: boolean): number | null {
  if (s.speaker !== undefined && s.speaker !== null) return s.speaker;
  return twoSided && s.source === "system" ? OTHERS_KEY : null;
}

export const OTHERS_KEY = 200;

/** The longest name a speaker can be given (the same limit as in the database). */
export const MAX_SPEAKER_NAME = 60;

/** The colour class of a name in the transcript. */
export function whoClass(s: TranscriptSegment): string {
  if (s.speaker !== undefined && s.speaker !== null) return `who-s${Math.min(s.speaker, 7)}`;
  return s.source === "system" ? "who-others" : "who-you";
}

/** Both the microphone and the other participants were recorded (so lines say You and Others). */
export function isTwoSided(hasSystemAudio: boolean, segments: TranscriptSegment[]): boolean {
  return hasSystemAudio || segments.some((s) => s.source === "system");
}

/** Some lines say who spoke, so the transcript is labelled. */
export function hasSpeakers(segments: TranscriptSegment[]): boolean {
  return segments.some((s) => s.speaker !== undefined && s.speaker !== null);
}

/** "Speaker 3" for the zero-based speaker number. */
export function speakerLabel(speaker: number): string {
  return `Speaker ${speaker + 1}`;
}
