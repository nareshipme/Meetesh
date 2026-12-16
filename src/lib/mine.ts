import { useSyncExternalStore } from "react";
import type { TrackAction } from "../api";

/** The words the app uses for the person who recorded (the microphone). */
export const ME = "You";

// The names the person gave in Settings > Profile (lower case): an action for "Priya" is theirs too.
let myNames: string[] = [];
const listeners = new Set<() => void>();
export function setMyNames(names: string[]) {
  myNames = names.map((n) => n.trim().toLowerCase()).filter(Boolean);
  listeners.forEach((l) => l());
}
/** Re-render when the profile's names change. */
export function useMyNames(): string[] {
  return useSyncExternalStore(
    (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    () => myNames,
  );
}
const isMe = (name: string) => name === ME || myNames.includes(name.trim().toLowerCase());

/** An action the recording person took on or was given. */
export const isMine = (a: TrackAction) => isMe(a.owner);

/** An action the recording person asked someone else to do. */
export const isWaitingOn = (a: TrackAction) => isMe(a.asker) && a.owner !== "" && !isMe(a.owner);

/** Mine first, then the ones I am waiting on, then the rest (original order kept inside each). */
export function mineFirst<T extends TrackAction>(list: T[]): T[] {
  const rank = (a: TrackAction) => (isMine(a) ? 0 : isWaitingOn(a) ? 1 : 2);
  return list.map((a, i) => ({ a, i })).sort((x, y) => rank(x.a) - rank(y.a) || x.i - y.i).map((x) => x.a);
}
