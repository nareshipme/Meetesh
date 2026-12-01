import { createContext, ReactNode, useCallback, useContext, useEffect, useMemo, useState } from "react";
import { api, Feature } from "../api";
import { errorText } from "../lib/format";

/** Fired after a feature switch changes, so parts of the app that keep their own copy re-read it. */
export const FEATURES_CHANGED = "meetesh:features-changed";

interface Ctx {
  features: Feature[];
  /** Is the feature working (switched on, and what it needs is too)? Unknown until loaded: true, so nothing flickers. */
  isActive: (id: string) => boolean;
  set: (id: string, on: boolean) => Promise<string | null>;
  refresh: () => Promise<void>;
}

const FeaturesContext = createContext<Ctx>({ features: [], isActive: () => true, set: async () => null, refresh: async () => {} });

export function FeaturesProvider({ children }: { children: ReactNode }) {
  const [features, setFeatures] = useState<Feature[]>([]);

  const refresh = useCallback(async () => {
    try {
      setFeatures(await api.listFeatures());
    } catch {
      /* the list is a convenience; the app works without it */
    }
  }, []);

  useEffect(() => {
    refresh();
    window.addEventListener(FEATURES_CHANGED, refresh);
    window.addEventListener("focus", refresh);
    return () => {
      window.removeEventListener(FEATURES_CHANGED, refresh);
      window.removeEventListener("focus", refresh);
    };
  }, [refresh]);

  /** Returns an error message, or null when it worked. */
  const set = useCallback(async (id: string, on: boolean) => {
    try {
      setFeatures(await api.setFeature(id, on));
      window.dispatchEvent(new Event(FEATURES_CHANGED));
      return null;
    } catch (e) {
      return errorText(e);
    }
  }, []);

  const value = useMemo<Ctx>(
    () => ({ features, isActive: (id) => features.find((f) => f.id === id)?.active ?? true, set, refresh }),
    [features, set, refresh],
  );
  return <FeaturesContext.Provider value={value}>{children}</FeaturesContext.Provider>;
}

export const useFeatures = () => useContext(FeaturesContext);
