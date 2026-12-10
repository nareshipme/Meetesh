import { useEffect, useRef, useState } from "react";

interface Props {
  busy: boolean;
  onImport: (path: string) => void;
  onClose: () => void;
}

/** Ask for the path of an audio file. Dropping a file on the window does the same without this dialog. */
export default function ImportDialog({ busy, onImport, onClose }: Props) {
  const [path, setPath] = useState("");
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    ref.current?.focus();
    const key = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [onClose]);
  return (
    <div className="modal-backdrop">
      <form
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-label="Import an audio file"
        onSubmit={(e) => {
          e.preventDefault();
          if (path.trim() && !busy) onImport(path.trim());
        }}
      >
        <h2>Import an audio file</h2>
        <p>
          Turn a recording you already have (voice memo, call recording) into a meeting. WAV, MP3, M4A/AAC, FLAC and Ogg work. It is read on this computer
          and never uploaded. You can also drop the file onto this window.
        </p>
        <label>
          Path to the file
          <input ref={ref} type="text" value={path} onChange={(e) => setPath(e.target.value)} placeholder="/home/you/voice-memo.m4a" />
        </label>
        <div className="modal-actions">
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={!path.trim() || busy}>
            {busy ? "Importing…" : "Import"}
          </button>
        </div>
      </form>
    </div>
  );
}
