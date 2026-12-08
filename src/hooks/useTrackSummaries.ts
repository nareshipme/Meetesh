import { useCallback, useEffect, useState } from "react";
import { api, Track } from "../api";

/** The list of tracks for the sidebar (counts and the ones marked Now or Next); read again when they change. */
export function useTrackSummaries() {
  const [tracks, setTracks] = useState<Track[]>([]);
  const reload = useCallback(() => {
    api
      .tracksList()
      .then(setTracks)
      .catch(() => setTracks([])); // the sidebar must never get in the way; the Tracks page shows real errors
  }, []);
  useEffect(() => {
    reload();
    const un = api.onTracksChanged(reload);
    return () => {
      un.then((f) => f());
    };
  }, [reload]);
  return tracks;
}
