import { useCallback, useEffect, useRef, useState } from "react";
import { api, ListenState } from "../api";
import { errorText } from "../lib/format";
import { FEATURES_CHANGED } from "./useFeatures";
import type { Notify } from "./useToasts";

const OFF: ListenState = { mode: "off", meeting_id: null, paused_until: null, system: false, error: null, discarded: 0 };

/**
 * Listening for meetings by itself. `onMeeting` is called when a meeting starts or ends without the person
 * pressing anything, so the list can be read again.
 */
export function useListening(notify: Notify, onMeeting: (id: number | null) => void) {
  const [state, setState] = useState<ListenState>(OFF);
  const last = useRef<ListenState>(OFF);
  const cb = useRef(onMeeting);
  cb.current = onMeeting;

  useEffect(() => {
    const apply = (s: ListenState) => {
      const prev = last.current;
      last.current = s;
      setState(s);
      if (prev.meeting_id !== s.meeting_id) cb.current(s.meeting_id);
      // switching it off from the Features list also shows here, and the other way round
      if ((prev.mode === "off") !== (s.mode === "off")) window.dispatchEvent(new Event(FEATURES_CHANGED));
    };
    api.getListenState().then(apply).catch(() => {});
    const un = api.onListenState(apply);
    // A switch in Settings > Features can turn it off; read the state again then.
    const reread = () => api.getListenState().then(apply).catch(() => {});
    window.addEventListener(FEATURES_CHANGED, reread);
    return () => {
      un.then((f) => f());
      window.removeEventListener(FEATURES_CHANGED, reread);
    };
  }, []);

  const run = useCallback(
    async (f: () => Promise<unknown>) => {
      try {
        await f();
        setState(await api.getListenState());
        window.dispatchEvent(new Event(FEATURES_CHANGED));
      } catch (e) {
        notify("error", errorText(e));
      }
    },
    [notify],
  );

  return {
    state,
    turnOn: (device?: string) => run(() => api.setListening(true, true, device)),
    turnOff: () => run(() => api.setListening(false, false)),
    pause: (minutes: number | null) => run(() => api.pauseListening(minutes)),
    resume: () => run(() => api.resumeListening()),
  };
}
