import { useCallback, useEffect, useState } from "react";
import { api, FindProgress, GatherSuggestion, Track, TrackDetail, TitleProgress } from "../api";
import type { Notify } from "./useToasts";
import { errorText } from "../lib/format";

/** The tracks of work, the one that is open, and the corrections (each can be undone). */
export function useTracks(notify: Notify, open: boolean) {
  const [tracks, setTracks] = useState<Track[]>([]);
  const [selected, setSelected] = useState<number | null>(null);
  const [detail, setDetail] = useState<TrackDetail | null>(null);
  const [canUndo, setCanUndo] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const [finding, setFinding] = useState<FindProgress | null>(null);
  const [titling, setTitling] = useState<TitleProgress | null>(null);

  const reload = useCallback(async () => {
    try {
      const list = await api.tracksList();
      setTracks(list);
      setCanUndo(await api.tracksCanUndo());
      setSelected((cur) => (cur !== null && list.some((t) => t.id === cur) ? cur : list[0]?.id ?? null));
    } catch (e) {
      notify("error", errorText(e));
    }
    setLoaded(true);
  }, [notify]);

  useEffect(() => {
    if (!open) return;
    reload();
    const un = api.onTracksChanged(reload);
    const unp = api.onTracksFindProgress((p) => setFinding(p.running ? p : null));
    const unt = api.onTracksTitlesProgress((p) => {
      setTitling(p.running ? p : null);
      if (p.error) notify("error", p.error);
    });
    return () => {
      un.then((f) => f());
      unp.then((f) => f());
      unt.then((f) => f());
    };
  }, [open, reload]);

  useEffect(() => {
    if (selected === null) {
      setDetail(null);
      return;
    }
    let stale = false;
    api
      .trackDetail(selected)
      .then((d) => !stale && setDetail(d))
      .catch(() => !stale && setDetail(null)); // the track went away (undo, merge); the list read picks another
    return () => {
      stale = true;
    };
  }, [selected, tracks, notify]);

  /** Run a correction; the list is read again when the app says the tracks changed. */
  const act = useCallback(
    async (f: () => Promise<unknown>) => {
      try {
        await f();
        await reload();
      } catch (e) {
        notify("error", errorText(e));
      }
    },
    [notify, reload],
  );

  return {
    tracks,
    loaded,
    selected,
    select: setSelected,
    detail: detail && detail.track.id === selected ? detail : null,
    canUndo,
    rename: (id: number, name: string) => act(() => api.trackRename(id, name)),
    merge: (from: number, into: number) =>
      act(async () => {
        await api.trackMerge(from, into);
        setSelected(into);
      }),
    setPriority: (id: number, p: Track["priority"]) => act(() => api.trackSetPriority(id, p)),
    remove: (id: number) => act(() => api.trackDelete(id)),
    split: (id: number, segmentIds: number[], name: string) =>
      act(async () => {
        setSelected(await api.trackSplit(id, segmentIds, name));
      }),
    reject: (segmentId: number) => act(() => api.trackRejectSegment(segmentId)),
    setActionDone: (id: number, done: boolean) => act(() => api.trackSetActionDone(id, done)),
    editAction: (id: number, text: string, owner: string | null = null, due: string | null = null) => act(() => api.trackEditAction(id, text, owner, due)),
    removeAction: (id: number) => act(() => api.trackDeleteAction(id)),
    removeMany: (ids: number[]) => act(() => api.tracksDeleteMany(ids)),
    mergeMany: (from: number[], into: number) =>
      act(async () => {
        await api.tracksMergeMany(from, into);
        setSelected(into);
      }),
    setPriorityMany: (ids: number[], p: Track["priority"]) => act(() => api.tracksSetPriorityMany(ids, p)),
    setActionsDone: (ids: number[], done: boolean) => act(() => api.actionsSetDoneMany(ids, done)),
    removeActions: (ids: number[]) => act(() => api.actionsDeleteMany(ids)),
    finding,
    titling,
    /** Ask the notes model for clearer titles: for these tracks, or (no ids) every track named by the app's word counting. */
    writeTitles: async (ids: number[] | null) => {
      try {
        const n = await api.tracksWriteTitles(ids);
        if (n === 0) notify("info", "Nothing to title (every track already has a title, or a search for titles is running).");
        else setTitling({ done: 0, total: n, running: true, error: null });
      } catch (e) {
        notify("error", errorText(e));
      }
    },
    gather: (id: number) => api.trackGather(id),
    acceptGathered: (id: number, s: GatherSuggestion) => act(() => api.trackGatherAccept(id, s)),
    rejectGathered: (id: number, s: GatherSuggestion) => act(() => api.trackGatherReject(id, s)),
    /** Look for tracks in every meeting not looked at yet (or, with `redo`, in all of them). Says how many it will look at. */
    find: async (redo: boolean) => {
      try {
        const n = await api.tracksFind(null, redo);
        if (n === 0) notify("info", redo ? "No meeting has a transcript to look at (or a search is already running)." : "Every meeting has been looked at already (or a search is already running).");
        else setFinding({ done: 0, total: n, running: true });
        return n;
      } catch (e) {
        notify("error", errorText(e));
        return 0;
      }
    },
    create: (name: string, description: string) =>
      act(async () => {
        setSelected(await api.trackCreate(name, description));
      }),
    setDescription: (id: number, description: string) => act(() => api.trackSetDescription(id, description)),
    undo: () => act(() => api.tracksUndo()),
  };
}
