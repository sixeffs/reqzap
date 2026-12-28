import { Monitor, Moon, Sun } from "lucide-react";
import { Dialog } from "./Dialog";
import { themes, type Theme } from "./prefs";
import { SecretsChoice } from "./Secrets";

export const themeIcons: Record<Theme, typeof Sun> = { system: Monitor, light: Sun, dark: Moon };
const themeNames: Record<Theme, string> = { system: "Same as system", light: "Light", dark: "Dark" };

type Props = {
  theme: Theme;
  onTheme: (theme: Theme) => void;
  secretsSaved: boolean;
  onSaveSecrets: (on: boolean) => Promise<void>;
  folder: string;
  onFolder: () => void;
  onTour: () => void;
  onClose: () => void;
};

export function SettingsDialog(props: Props) {
  const { theme, onTheme, secretsSaved, onSaveSecrets, folder, onFolder, onTour, onClose } = props;
  return (
    <Dialog title="Settings" onClose={onClose}>
      <div className="settings">
        <section>
          <h3>Colors</h3>
          <div className="segments" role="group" aria-label="Colors">
            {themes.map((t) => {
              const Icon = themeIcons[t];
              return (
                <button key={t} aria-pressed={t === theme} onClick={() => onTheme(t)}>
                  <Icon />
                  {themeNames[t]}
                </button>
              );
            })}
          </div>
        </section>
        <section>
          <h3>Secret variables, when you close Reqzap</h3>
          <SecretsChoice saved={secretsSaved} onChange={onSaveSecrets} />
        </section>
        <section>
          <h3>Your files</h3>
          <p>
            Requests and normal variables are readable text files in <code className="path">{folder}</code>
          </p>
          <button onClick={onFolder}>Change folder</button>
        </section>
        <section>
          <h3>Welcome tour</h3>
          <button onClick={onTour}>Show the tour again</button>
        </section>
      </div>
    </Dialog>
  );
}
