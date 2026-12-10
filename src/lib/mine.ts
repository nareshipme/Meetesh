import type { TrackAction } from "../api";

/** The words the app uses for the person who recorded (the microphone). */
export const ME = "You";

/** An action the recording person took on or was given. */
export const isMine = (a: TrackAction) => a.owner === ME;

/** An action the recording person asked someone else to do. */
export const isWaitingOn = (a: TrackAction) => a.asker === ME && a.owner !== "" && a.owner !== ME;

/** Mine first, then the ones I am waiting on, then the rest (original order kept inside each). */
export function mineFirst<T extends TrackAction>(list: T[]): T[] {
  const rank = (a: TrackAction) => (isMine(a) ? 0 : isWaitingOn(a) ? 1 : 2);
  return list.map((a, i) => ({ a, i })).sort((x, y) => rank(x.a) - rank(y.a) || x.i - y.i).map((x) => x.a);
}
