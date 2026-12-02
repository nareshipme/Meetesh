import type { TranscriptSegment } from "../api";

/** The name shown for a line: "You" / "Others" when both sides of a call were recorded, "Speaker N" once speakers are told apart. */
export function who(s: TranscriptSegment, twoSided: boolean): string | null {
  if (s.speaker !== undefined && s.speaker !== null) return `Speaker ${s.speaker + 1}`;
  if (!twoSided) return null;
  return s.source === "system" ? "Others" : "You";
}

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
