import { useEffect, useState } from "react";
import { api, permissionText, type Installed, type Listing, type Proposal } from "./api";
import { Dialog } from "./Dialog";
import { Tile } from "./Tile";

type Props = { installed: Installed[]; onChange: () => Promise<void> };

export function ModulesScreen({ installed, onChange }: Props) {
  const [address, setAddress] = useState("");
  const [listed, setListed] = useState<Listing[]>([]);
  const [link, setLink] = useState("");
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

  const loadList = (from: string) => attempt("list", async () => setListed((await api.listRegistry(from)).modules));

  useEffect(() => {
    void api.defaultRegistry().then((found) => {
      if (!found) return;
      setAddress(found);
      void loadList(found);
    });
  }, []);

  const have = new Map(installed.map((m) => [m.manifest.id, m]));

  return (
    <main className="store">
      <h1>Modules</h1>
      <p className="lead">Add only what you use. Each module runs in a sandbox and can do only what you approve.</p>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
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
                    {manifest.version}, {reviewed ? "from the reviewed list" : "not reviewed"}
                  </small>
                </div>
                <button
                  disabled={!!busy}
                  onClick={() =>
                    attempt(manifest.id, async () => {
                      await api.remove(manifest.id);
                      await onChange();
                    })
                  }
                >
                  Remove
                </button>
              </li>
            ))}
          </ul>
        </>
      )}

      <h2>Reviewed list</h2>
      {listed.length === 0 && (
        <form
          className="line"
          onSubmit={(e) => {
            e.preventDefault();
            void loadList(address);
          }}
        >
          <label>
            Address of a module list
            <input id="list-address" value={address} onChange={(e) => setAddress(e.target.value)} spellCheck={false} />
          </label>
          <button disabled={!address || !!busy}>{busy === "list" ? "Loading…" : "Load list"}</button>
        </form>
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

      <h2>From somewhere else</h2>
      <form
        className="line"
        onSubmit={(e) => {
          e.preventDefault();
          void attempt("github", async () => setProposal(await api.proposeGithub(link)));
        }}
      >
        <label>
          GitHub repository
          <input
            id="github-link"
            value={link}
            onChange={(e) => setLink(e.target.value)}
            placeholder="owner/repository"
            spellCheck={false}
          />
        </label>
        <button disabled={!link || !!busy}>{busy === "github" ? "Fetching…" : "Fetch"}</button>
        <label className="file">
          Open a file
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
      </form>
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
