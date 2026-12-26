// Keeps CHANGELOG.md and the version numbers in step, and writes release notes.
//   npm run changelog                              check them
//   npm run --silent changelog -- notes [version]  print one version's release notes
import { readFileSync } from "node:fs";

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

const [, unreleased, ...sections] = read("CHANGELOG.md").split(/^## /m);
if (!unreleased?.startsWith("Unreleased\n")) fail('CHANGELOG.md must start with an "## Unreleased" section.');
const releases = sections.map((section) => {
  const [title, ...lines] = section.split("\n");
  const parts = title.match(/^(\d+\.\d+\.\d+) - \d{4}-\d{2}-\d{2}$/);
  if (!parts) fail(`"## ${title}" in CHANGELOG.md should look like "## 1.2.3 - 2026-01-31".`);
  return { version: parts[1], notes: lines.join("\n").trim() };
});

for (const { version, notes } of [{ version: "Unreleased", notes: unreleased }, ...releases]) {
  const [, ...groups] = notes.split(/^### /m);
  if (version !== "Unreleased" && !groups.length) fail(`${version} has no changes listed in CHANGELOG.md.`);
  for (const group of groups) {
    const heading = group.split("\n")[0];
    if (!HEADINGS.includes(heading)) fail(`${version}: "${heading}" isn't one of ${HEADINGS.join(", ")}.`);
    if (!/^- /m.test(group)) fail(`${version}: "${heading}" is empty.`);
  }
}
if (releases[0]?.version !== version) {
  fail(`The app is version ${version}, but the newest version in CHANGELOG.md is ${releases[0]?.version}.`);
}

const [command, wanted = version] = process.argv.slice(2);
if (command === "notes") {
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
