import { useCallback, useEffect, useState } from "react";
import { api, Meeting, Track, TrackAction } from "../api";

export interface HomeGroup {
  track: Track;
  actions: TrackAction[];
}

/** What the Home page shows: open actions grouped by track, and which tracks each recent meeting touched. */
export function useHome(meetings: Meeting[], enabled: boolean) {
  const [groups, setGroups] = useState<HomeGroup[]>([]);
  const [tracks, setTracks] = useState<Track[]>([]);
  const [chips, setChips] = useState<Record<number, string[]>>({});
  const recentIds = meetings
    .filter((m) => m.status !== "recording")
    .slice(0, 5)
    .map((m) => m.id)
    .join(",");

  const load = useCallback(async () => {
    if (!enabled) return;
    try {
      const tracks = await api.tracksList();
      setTracks(tracks);
      const details = await Promise.all(tracks.filter((t) => t.open_actions > 0).map((t) => api.trackDetail(t.id)));
      const rank = (p: Track["priority"]) => ({ now: 0, next: 1, later: 2, none: 3 })[p] ?? 3;
      setGroups(
        details
          .map((d) => ({ track: d.track, actions: d.actions.filter((a) => !a.done) }))
          .filter((g) => g.actions.length > 0)
          .sort((a, b) => rank(a.track.priority) - rank(b.track.priority)),
      );
      const next: Record<number, string[]> = {};
      for (const id of recentIds ? recentIds.split(",").map(Number) : []) {
        const segs = await api.meetingTracks(id);
        const names = new Map<number, string>();
        for (const s of segs) {
          const t = s.track_id !== null && s.state === "assigned" ? tracks.find((x) => x.id === s.track_id) : undefined;
          if (t) names.set(t.id, t.name);
        }
        next[id] = [...names.values()];
      }
      setChips(next);
    } catch {
      // Home is a convenience: the meeting list still works without it.
      setGroups([]);
      setTracks([]);
      setChips({});
    }
  }, [enabled, recentIds]);

  useEffect(() => {
    void load();
    const un = api.onTracksChanged(() => void load());
    return () => {
      un.then((f) => f());
    };
  }, [load]);

  const setDone = useCallback(
    async (id: number, done: boolean) => {
      await api.trackSetActionDone(id, done);
      await load();
    },
    [load],
  );
  const removeAction = useCallback(
    async (id: number) => {
      await api.trackDeleteAction(id);
      await load();
    },
    [load],
  );
  return { groups, tracks, chips, setDone, removeAction, reload: load };
}
