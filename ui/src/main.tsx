import "@fontsource-variable/martian-mono";
import "@fontsource-variable/schibsted-grotesk";
import "./styles.css";

import { StrictMode, useCallback, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { api, type Installed } from "./api";
import { ModulesScreen } from "./Modules";
import { Tile } from "./Tile";
import { Workbench } from "./Workbench";

function App() {
  const [installed, setInstalled] = useState<Installed[]>([]);
  const [screen, setScreen] = useState("http");
  const [problem, setProblem] = useState("");

  const refresh = useCallback(async () => {
    try {
      setInstalled(await api.installed());
    } catch (e) {
      setProblem(String(e));
    }
  }, []);
  useEffect(() => void refresh(), [refresh]);

  const types = [
    { id: "http", label: "HTTP", module: undefined },
    ...installed.map((m) => ({ id: m.manifest.id, label: m.manifest.requestType.label, module: m })),
  ];

  return (
    <>
      <nav className="rail" aria-label="Request types">
        {types.map((t) => (
          <button key={t.id} aria-pressed={screen === t.id} onClick={() => setScreen(t.id)}>
            <Tile id={t.id} />
            {t.label}
          </button>
        ))}
        <button className="add" aria-pressed={screen === "modules"} onClick={() => setScreen("modules")}>
          <svg className="tile" viewBox="0 0 21 21" aria-hidden="true">
            <path d="M10.5 5v11M5 10.5h11" />
          </svg>
          Modules
        </button>
      </nav>
      {problem && (
        <p className="error" role="alert">
          {problem}
        </p>
      )}
      {/* Every request screen stays alive, so switching never loses typing or drops a connection. */}
      {types.map((t) => (
        <div key={`${t.id} ${t.module?.sha256}`} className="screen" hidden={screen !== t.id}>
          <Workbench module={t.module} />
        </div>
      ))}
      {screen === "modules" && (
        <div className="screen">
          <ModulesScreen installed={installed} onChange={refresh} />
        </div>
      )}
    </>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
