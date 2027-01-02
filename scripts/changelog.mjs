// Keeps CHANGELOG.md, modules/CHANGELOG.md and the version numbers in step, and writes release notes.
//   npm run changelog                                  check them
//   npm run --silent changelog -- notes [version]      print one version's release notes
//   npm run --silent changelog -- notes modules-1.2.3  the same for a release of the modules
//   npm run --silent changelog -- modules              print the newest version of the modules
import { readdirSync, readFileSync } from "node:fs";

const REPOSITORY = "https://github.com/sixeffs/reqzap";
const HEADINGS = ["New", "Changed", "Fixed", "Removed", "Known limits"];

const read = (path) => readFileSync(path, "utf8").replaceAll("\r\n", "\n");
const fail = (message) => {
  console.error(message);
  process.exit(1);
};

const version = JSON.parse(read("package.json")).version;
const lock = JSON.parse(read("package-lock.json"));
const cargoLock = read("Cargo.lock");
const stated = {
  "Cargo.toml": read("Cargo.toml").match(/^version = "(.+)"$/m)?.[1],
  "package-lock.json": lock.version,
  'package-lock.json, packages[""]': lock.packages[""].version,
  "Cargo.lock, reqzap": cargoLock.match(/name = "reqzap"\nversion = "(.+)"/)?.[1],
  "Cargo.lock, reqzap-core": cargoLock.match(/name = "reqzap-core"\nversion = "(.+)"/)?.[1],
};
for (const [place, found] of Object.entries(stated)) {
  if (found !== version) fail(`package.json says ${version}, but ${place} says ${found}.`);
}

/** Every released version in a changelog, newest first. */
function history(path) {
  const [, unreleased, ...sections] = read(path).split(/^## /m);
  if (!unreleased?.startsWith("Unreleased\n")) fail(`${path} must start with an "## Unreleased" section.`);
  const releases = sections.map((section) => {
    const [title, ...lines] = section.split("\n");
    const parts = title.match(/^(\d+\.\d+\.\d+) - \d{4}-\d{2}-\d{2}$/);
    if (!parts) fail(`"## ${title}" in ${path} should look like "## 1.2.3 - 2026-01-31".`);
    return { version: parts[1], notes: lines.join("\n").trim() };
  });
  for (const { version, notes } of [{ version: "Unreleased", notes: unreleased }, ...releases]) {
    const [, ...groups] = notes.split(/^### /m);
    if (version !== "Unreleased" && !groups.length) fail(`${version} has no changes listed in ${path}.`);
    for (const group of groups) {
      const heading = group.split("\n")[0];
      if (!HEADINGS.includes(heading)) fail(`${path}, ${version}: "${heading}" isn't one of ${HEADINGS.join(", ")}.`);
      if (!/^- /m.test(group)) fail(`${path}, ${version}: "${heading}" is empty.`);
    }
  }
  return releases;
}

const releases = history("CHANGELOG.md");
if (releases[0]?.version !== version) {
  fail(`The app is version ${version}, but the newest version in CHANGELOG.md is ${releases[0]?.version}.`);
}

// A module keeps its version until it changes. The newest one names the release of them all.
const moduleReleases = history("modules/CHANGELOG.md");
const newest = moduleReleases[0]?.version;
const older = (a, b) => a.localeCompare(b, "en", { numeric: true }) < 0;
const modules = [];
for (const entry of readdirSync("modules", { withFileTypes: true }).filter((e) => e.isDirectory())) {
  let manifest;
  try {
    manifest = JSON.parse(read(`modules/${entry.name}/module.json`));
  } catch (error) {
    // Build output and the module for attack tests have no description.
    if (error.code === "ENOENT") continue;
    throw error;
  }
  const code = read(`modules/${entry.name}/Cargo.toml`).match(/^version = "(.+)"$/m)?.[1];
  if (code !== manifest.version) fail(`${entry.name}: module.json says ${manifest.version}, but Cargo.toml says ${code}.`);
  if (older(newest, code)) fail(`${entry.name} is ${code}, but the newest version in modules/CHANGELOG.md is ${newest}.`);
  modules.push(code);
}
if (!modules.includes(newest)) fail(`modules/CHANGELOG.md has version ${newest}, but no module does.`);

const [command, wanted = version] = process.argv.slice(2);
if (command === "modules") {
  console.log(newest);
} else if (command === "notes" && wanted.startsWith("modules-")) {
  const release = moduleReleases.find((r) => `modules-${r.version}` === wanted);
  if (!release) fail(`modules/CHANGELOG.md has no version ${wanted.replace("modules-", "")}.`);
  console.log(`${release.notes}

### How to get them

- **You already have Reqzap ${version}:** open **Modules** at the bottom left and press **Update** beside each module.
- **You don't have it yet:** the installers below are Reqzap ${version}, unchanged.

[All code changes since Reqzap ${version}](${REPOSITORY}/compare/v${version}...${wanted})`);
} else if (command === "notes") {
  const at = releases.findIndex((r) => r.version === wanted);
  if (at < 0) fail(`CHANGELOG.md has no version ${wanted}.`);
  const before = releases[at + 1];
  const link = before
    ? `[All code changes since ${before.version}](${REPOSITORY}/compare/v${before.version}...v${wanted})`
    : `[The code in this version](${REPOSITORY}/tree/v${wanted})`;
  console.log(`${releases[at].notes}\n\n${link}`);
} else {
  console.log(`Version ${version} matches everywhere and is in CHANGELOG.md.`);
}
