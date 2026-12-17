import { useCallback, useEffect, useState } from "react";
import { api, Nudge } from "../api";

/** Things worth a look (a thread gone quiet, an action of yours due soon). Only offered; each can be dismissed for good. */
export function useNudges(enabled: boolean, refreshKey: unknown) {
  const [items, setItems] = useState<Nudge[]>([]);
  useEffect(() => {
    if (!enabled) {
      setItems([]);
      return;
    }
    let live = true;
    api.homeNudges().then((n) => live && setItems(n)).catch(() => live && setItems([]));
    return () => {
      live = false;
    };
  }, [enabled, refreshKey]);
  const dismiss = useCallback(async (key: string) => {
    await api.dismissNudge(key);
    setItems((x) => x.filter((n) => n.key !== key));
  }, []);
  return { items, dismiss };
}
