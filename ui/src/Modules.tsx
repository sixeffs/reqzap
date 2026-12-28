import { useEffect, useState } from "react";
import { api, permissionText, type Installed, type Listing, type Proposal } from "./api";
import { Dialog } from "./Dialog";
import { ProblemCard } from "./Problem";
import { Tile } from "./Tile";

/** Where the person's own choice of repository is remembered. */
const SOURCE_KEY = "module-source";

type Props = {
  installed: Installed[];
  onChange: () => Promise<void>;
  /** Runs `go` now, or after asking when a request that isn't saved would be lost. */
  onRemove: (manifest: Installed["manifest"], go: () => void) => void;
};

export function ModulesScreen({ installed, onChange, onRemove }: Props) {
  const [standard, setStandard] = useState("");
  const [source, setSource] = useState("");
  const [listed, setListed] = useState<Listing[]>([]);
  const [listError, setListError] = useState("");
  const [proposal, setProposal] = useState<Proposal | null>(null);
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");

  async function attempt(name: string, work: () => Promise<void>) {
    setBusy(name);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy("");
    }
  }

  async function loadList(from: string) {
    setSource(from);
    setListed([]);
    setListError("");
    setBusy("list");
    try {
      setListed(await api.listModules(from));
      return true;
    } catch (e) {
      setListError(String(e));
      return false;
    } finally {
      setBusy("");
    }
  }

  /** Loads a source the person picked, and keeps using it once it has worked. */
  async function choose(from: string) {
    // The default isn't stored, so a later version of the app can change it.
    if (from === standard) localStorage.removeItem(SOURCE_KEY);
    if ((await loadList(from)) && from !== standard) localStorage.setItem(SOURCE_KEY, from);
  }

  useEffect(() => {
    void api.defaultSource().then((found) => {
      setStandard(found);
      void loadList(localStorage.getItem(SOURCE_KEY) ?? found);
    });
  }, []);

  const have = new Map(installed.map((m) => [m.manifest.id, m]));

  return (
    <main className="store">
      <h1>Modules</h1>
      <p className="lead">Add only what you use. Each module runs in a sandbox and can do only what you approve.</p>
      {error && (
        <ProblemCard error={error} />
      )}

      {installed.length > 0 && (
        <>
          <h2>Installed</h2>
          <ul className="shelf">
            {installed.map(({ manifest, reviewed }) => (
              <li key={manifest.id}>
                <Tile id={manifest.id} />
                <div>
                  <h3>{manifest.name}</h3>
                  <p>{manifest.description}</p>
                  <small>
                    {manifest.version}, {reviewed ? "official" : "not reviewed"}
                  </small>
                </div>
                <button
                  disabled={!!busy}
                  onClick={() =>
                    onRemove(manifest, () =>
                      void attempt(manifest.id, async () => {
                        await api.remove(manifest.id);
                        await onChange();
                      }),
                    )
                  }
                >
                  Remove
                </button>
              </li>
            ))}
          </ul>
        </>
      )}

      <h2>Download modules</h2>
      <form
        className="line"
        onSubmit={(e) => {
          e.preventDefault();
          void choose(source.trim());
        }}
      >
        <label>
          GitHub repository
          <input
            id="module-source"
            value={source}
            onChange={(e) => setSource(e.target.value)}
            placeholder="owner/repository"
            spellCheck={false}
          />
        </label>
        <button disabled={!source.trim() || !!busy}>{busy === "list" ? "Loading…" : "Show modules"}</button>
        {source !== standard && (
          <button type="button" disabled={!!busy} onClick={() => void choose(standard)}>
            Use default
          </button>
        )}
      </form>
      {listError && (
        <ProblemCard error={listError} />
      )}
      <ul className="shelf">
        {listed.map((module) => {
          const current = have.get(module.id)?.manifest.version;
          return (
            <li key={module.id}>
              <Tile id={module.id} />
              <div>
                <h3>{module.name}</h3>
                <p>{module.description}</p>
                <small>
                  {module.version} by {module.publisher}
                </small>
              </div>
              <button
                className="primary"
                disabled={!!busy || current === module.version}
                onClick={() => attempt(module.id, async () => setProposal(await api.proposeListed(module)))}
              >
                {busy === module.id
                  ? "Checking…"
                  : !current
                    ? "Install"
                    : current === module.version
                      ? "Installed"
                      : "Update"}
              </button>
            </li>
          );
        })}
      </ul>

      <h2>From a file</h2>
      <div className="line">
        <label className="file">
          Install from file
          <input
            id="module-file"
            type="file"
            accept=".reqzap"
            onChange={(e) => {
              const file = e.target.files?.[0];
              e.target.value = "";
              if (file) void attempt("file", async () => setProposal(await api.proposeFile(file)));
            }}
          />
        </label>
      </div>
      <p className="legal">
        GraphQL, gRPC, Postman, cURL and other names may be trademarks of their owners. They are used only to say what a
        module works with. Reqzap is not affiliated with or endorsed by them.
      </p>

      {proposal && (
        <Consent
          proposal={proposal}
          onClose={() => {
            void api.discard(proposal.sha256);
            setProposal(null);
          }}
          onAccept={() =>
            attempt("install", async () => {
              setProposal(null);
              await api.confirm(proposal.sha256);
              await onChange();
            })
          }
        />
      )}
    </main>
  );
}

function Consent({ proposal, onClose, onAccept }: { proposal: Proposal; onClose: () => void; onAccept: () => void }) {
  const { manifest } = proposal;
  const title = proposal.replaces ? `Update ${manifest.name} to ${manifest.version}?` : `Install ${manifest.name}?`;
  return (
    <Dialog title={title} mark={manifest.id} onClose={onClose}>
      {manifest.permissions.length > 0 ? (
        <>
          <p>It will be able to:</p>
          <ul>
            {manifest.permissions.map((p) => (
              <li key={p}>
                {permissionText[p]}
                {proposal.replaces && proposal.newPermissions.includes(p) && <b> (new)</b>}
              </li>
            ))}
          </ul>
          <p>It can't read your files or see other requests.</p>
        </>
      ) : (
        <p>It sees only the text you give it. It can't use the network, read your files or see your requests.</p>
      )}
      {!proposal.reviewed && (
        <p className="warning">Nobody has reviewed this module. Install it only if you trust {proposal.source}.</p>
      )}
      <footer>
        <button onClick={onClose}>Cancel</button>
        <button className="primary" onClick={onAccept}>
          {proposal.replaces ? "Update" : "Install"}
        </button>
      </footer>
    </Dialog>
  );
}
