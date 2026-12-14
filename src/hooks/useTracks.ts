import { useCallback, useEffect, useState } from "react";
import { api, Track, TrackDetail } from "../api";
import type { Notify } from "./useToasts";
import { errorText } from "../lib/format";

/** The tracks of work, the one that is open, and the corrections (each can be undone). */
export function useTracks(notify: Notify, open: boolean) {
  const [tracks, setTracks] = useState<Track[]>([]);
  const [selected, setSelected] = useState<number | null>(null);
  const [detail, setDetail] = useState<TrackDetail | null>(null);
  const [canUndo, setCanUndo] = useState(false);
  const [loaded, setLoaded] = useState(false);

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
    return () => {
      un.then((f) => f());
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
    editAction: (id: number, text: string) => act(() => api.trackEditAction(id, text)),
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
    undo: () => act(() => api.tracksUndo()),
  };
}
