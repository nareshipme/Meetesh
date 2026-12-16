import { useCallback, useEffect, useRef, useState } from "react";
import { api, ChatEntry, ChatFormat, ChatSource } from "../api";
import type { Notify } from "./useToasts";
import { errorText } from "../lib/format";

/** The conversation with Meetesh: saved messages, the answer being written, and the places it is based on. */
export function useChat(notify: Notify) {
  const [messages, setMessages] = useState<ChatEntry[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [draft, setDraft] = useState("");
  const [error, setError] = useState<string | null>(null);
  const busyRef = useRef(false);

  const reload = useCallback(async () => {
    try {
      setMessages(await api.chatHistory());
    } catch (e) {
      notify("error", errorText(e));
    }
    setLoaded(true);
  }, [notify]);

  useEffect(() => {
    reload();
    const piece = api.onChatPiece((p) => setDraft(p.restart ? "" : p.text));
    const done = api.onChatDone((d) => {
      busyRef.current = false;
      setBusy(false);
      setDraft("");
      if (d.error) setError(d.error);
      reload();
    });
    return () => {
      piece.then((f) => f());
      done.then((f) => f());
    };
  }, [reload]);

  const send = useCallback(
    async (question: string, format?: ChatFormat) => {
      const q = question.trim();
      if (!q || busyRef.current) return false;
      busyRef.current = true;
      setBusy(true);
      setError(null);
      setDraft("");
      try {
        const asked = await api.chatSend(q, format);
        setMessages((m) => [...m, asked]);
        return true;
      } catch (e) {
        busyRef.current = false;
        setBusy(false);
        setError(errorText(e));
        return false;
      }
    },
    [],
  );

  const stop = useCallback(() => {
    api.chatCancel().catch(() => {});
  }, []);

  const clear = useCallback(async () => {
    try {
      await api.chatClear();
      setMessages([]);
      setError(null);
    } catch (e) {
      notify("error", errorText(e));
    }
  }, [notify]);

  const remove = useCallback(
    async (id: number) => {
      try {
        await api.chatDelete(id);
        setMessages((m) => m.filter((x) => x.id !== id));
      } catch (e) {
        notify("error", errorText(e));
      }
    },
    [notify],
  );

  return { messages, loaded, busy, draft, error, send, stop, clear, remove };
}

export type { ChatSource };
