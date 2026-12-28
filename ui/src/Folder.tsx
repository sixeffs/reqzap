import { useState } from "react";
import { api, type Library } from "./api";
import { Dialog } from "./Dialog";

type Props = {
  library: Library;
  onClose: () => void;
  /** Fails with the reason, and then nothing has changed. */
  onChange: (folder: string, bring: boolean) => Promise<void>;
};

/** Chooses where requests are saved. */
export function FolderDialog({ library, onClose, onChange }: Props) {
  const [folder, setFolder] = useState(library.folder);
  const [bring, setBring] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const count = library.collections.length;
  const them = count === 1 ? "collection" : `${count} collections`;

  async function attempt(work: () => Promise<void>) {
    setError("");
    setBusy(true);
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog title="Change folder" onClose={() => busy || onClose()}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void attempt(() => onChange(folder, bring && count > 0));
        }}
      >
        <label className="field">
          Save requests in
          <span className="browse">
            <input id="folder" spellCheck={false} value={folder} onChange={(e) => setFolder(e.target.value)} />
            <button
              type="button"
              disabled={busy}
              onClick={() => void attempt(async () => setFolder((await api.pickFolder()) ?? folder))}
            >
              Browse
            </button>
          </span>
        </label>
        {folder !== library.standard && (
          <button type="button" className="standard" onClick={() => setFolder(library.standard)}>
            Use the standard folder
          </button>
        )}
        {count > 0 && (
          <fieldset className="choices" disabled={busy}>
            <legend>Your {them}</legend>
            <label>
              <input type="radio" name="bring" checked={bring} onChange={() => setBring(true)} />
              <span>
                <b>Move to the new folder</b>
                <small>Other files in the old folder stay there.</small>
              </span>
            </label>
            <label>
              <input type="radio" name="bring" checked={!bring} onChange={() => setBring(false)} />
              <span>
                <b>Leave in the old folder</b>
                <small>Reqzap shows them again when you change back to that folder.</small>
              </span>
            </label>
          </fieldset>
        )}
        {error && (
          <p className="warning" role="alert">
            {error}
          </p>
        )}
        <footer>
          <button type="button" disabled={busy} onClick={onClose}>
            Cancel
          </button>
          <button className="primary" disabled={busy || !folder.trim() || folder === library.folder}>
            {busy ? "Please wait" : "Use this folder"}
          </button>
        </footer>
      </form>
    </Dialog>
  );
}
