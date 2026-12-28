import { useState } from "react";
import { mac } from "./prefs";

const windows = /Windows/.test(navigator.userAgent);
const keeper = windows ? "Windows Credential Manager" : mac ? "your Mac's Keychain" : "your system's password store";

type Props = {
  saved: boolean;
  /** Turns saving on or off. Fails with the reason. */
  onChange: (on: boolean) => Promise<void>;
};

/** The choice between forgetting secrets and saving them encrypted. Settings and the tour both show it. */
export function SecretsChoice({ saved, onChange }: Props) {
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [error, setError] = useState("");

  async function change(on: boolean) {
    setConfirming(false);
    setError("");
    setBusy(true);
    try {
      await onChange(on);
    } catch (e) {
      setError(`${on ? "Secrets can't be saved on this computer, so they are still forgotten when you close Reqzap." : "The saved secrets couldn't be deleted."} ${e}`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <fieldset className="choices" disabled={busy}>
      <legend className="sr-only">When you close Reqzap</legend>
      <label>
        <input type="radio" name="secrets" checked={!saved} onChange={() => setConfirming(true)} />
        <span>
          <b>Forget them</b>
          <small>You type secret values again the next time. This is the safest choice.</small>
        </span>
      </label>
      <label>
        <input type="radio" name="secrets" checked={saved} onChange={() => void change(true)} />
        <span>
          <b>Save them encrypted on this computer</b>
          <small>
            They go into a locked file outside your collections. Its key stays in {keeper}. Someone using your computer
            account could still reach them.
          </small>
        </span>
      </label>
      {confirming && (
        <div className="warning">
          <p>This deletes the saved copies of all your secrets. You'll have to type them again.</p>
          <button type="button" onClick={() => setConfirming(false)}>
            Keep saving
          </button>
          <button type="button" className="danger" onClick={() => void change(false)}>
            Delete saved secrets
          </button>
        </div>
      )}
      {error && (
        <p className="warning" role="alert">
          {error}
        </p>
      )}
    </fieldset>
  );
}
