import { useCallback, useEffect, useState } from "react";
import { api, AutoHintMode } from "../api";
import { errorText } from "../lib/format";
import type { Notify } from "./useToasts";

/** The "automatic hints" setting (off / on questions / questions and pauses), kept by the backend. */
export function useAutoHints(notify: Notify) {
  const [mode, setMode] = useState<AutoHintMode>("off");
  useEffect(() => {
    const read = () => api.getAutoHints().then(setMode).catch(() => {});
    read();
    // The Features list can switch automatic hints on or off from outside this hook.
    window.addEventListener("meetesh:features-changed", read);
    return () => window.removeEventListener("meetesh:features-changed", read);
  }, []);
  const choose = useCallback(
    async (next: AutoHintMode) => {
      const before = mode;
      setMode(next);
      try {
        await api.setAutoHints(next);
      } catch (e) {
        setMode(before);
        notify("error", errorText(e));
      }
    },
    [mode, notify],
  );
  return { mode, choose };
}
