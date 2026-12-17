import { useCallback, useEffect, useState } from "react";
import { api, ThreadSuggestion } from "../api";

/** Threads the app thinks matter to you but you have not placed (Now / Next / Later). Only suggestions: nothing changes until you act. */
export function useThreadSuggestions(enabled: boolean, refreshKey: unknown) {
  const [items, setItems] = useState<ThreadSuggestion[]>([]);
  const load = useCallback(async () => {
    if (!enabled) return setItems([]);
    try {
      setItems(await api.threadSuggestions());
    } catch {
      setItems([]);
    }
  }, [enabled]);
  useEffect(() => {
    void load();
  }, [load, refreshKey]);
  const hide = useCallback(
    async (id: number) => {
      await api.hideThreadSuggestion(id);
      setItems((x) => x.filter((s) => s.track_id !== id));
    },
    [],
  );
  return { items, reload: load, hide };
}
