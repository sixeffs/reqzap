// Checks the license of every dependency, direct or not, on every platform.
// Fails if one isn't on the approved list, so a bad one can't slip in later.
// Writes DEPENDENCIES.md (to read), THIRD-PARTY.txt (shipped with the app) and one
// notice file per module, which reqzap-pack puts inside the module's file.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const APPROVED = {
  MIT: "Keep the notice",
  "MIT-0": "No conditions",
  "0BSD": "No conditions",
  "Apache-2.0": "Keep the notice",
  "Apache-2.0 WITH LLVM-exception": "Keep the notice",
  "BSD-2-Clause": "Keep the notice",
  "BSD-3-Clause": "Keep the notice, and don't use the authors' names to promote the app",
  "BSL-1.0": "Keep the notice in source copies",
  ISC: "Keep the notice",
  Zlib: "Don't claim to have written it",
  "CC0-1.0": "No conditions",
  Unlicense: "No conditions",
  "Unicode-3.0": "Keep the notice",
  "CDLA-Permissive-2.0": "Include the license text",
  "MPL-2.0": "If you change these files, publish those changes. The rest of the app is unaffected",
  "OFL-1.1": "Fonts: keep the notice, and don't sell the font on its own",
};

/**
 * License texts for packages that are published without one, copied from their repositories.
 * The first match counts.
 */
const UPSTREAM = [
  [/^(objc2|block2|dispatch2)/, "objc2"],
  [/^webview2-com/, "webview2-com"],
  [/^dlopen2/, "dlopen2"],
  [/^jni-sys/, "jni-sys"],
  [/^jni/, "jni"],
  [/^ndk/, "ndk"],
  [/^(cranelift|pulley|wasmtime)/, "wasmtime"],
  [/^r-efi$/, "r-efi"],
  [/^rustls-platform-verifier/, "rustls-platform-verifier"],
  [/^winapi/, "winapi"],
  [/^libappindicator/, "libappindicator"],
  [/^selectors$/, "mpl-2.0"],
  [/^alloc-stdlib$/, "alloc-no-stdlib"],
  [/^tauri-plugin$/, "tauri"],
];
const upstream = (file) => {
  const text = readFileSync(`licenses/upstream/${file}.txt`, "utf8").trim();
  if (!text) throw new Error(`licenses/upstream/${file}.txt is empty.`);
  return text;
};

/** Returns the licenses to rely on, or null when the expression isn't approved. */
function choose(expression) {
  const tokens = expression.replaceAll("/", " OR ").match(/\(|\)|[^\s()]+/g) ?? [];
  let at = 0;
  const atom = () => {
    if (tokens[at] === "(") {
      at++;
      const inner = either();
      at++;
      return inner;
    }
    let name = tokens[at++];
    if (tokens[at] === "WITH") name += ` WITH ${tokens[(at += 2) - 1]}`;
    return name in APPROVED ? [name] : null;
  };
  const both = () => {
    let left = atom();
    while (tokens[at] === "AND") {
      at++;
      const right = atom();
      left = left && right && [...left, ...right];
    }
    return left;
  };
  // With a choice of licenses, take the first approved one that isn't MPL.
  const either = () => {
    const options = [both()];
    while (tokens[at] === "OR") {
      at++;
      options.push(both());
    }
    const good = options.filter(Boolean);
    return good.find((o) => !o.includes("MPL-2.0")) ?? good[0] ?? null;
  };
  const result = either();
  return at === tokens.length && tokens.length ? result : null;
}

function texts(folder) {
  return readdirSync(folder, { withFileTypes: true })
    .filter((f) => f.isFile() && /^(licen[cs]e|copying|notice|copyright|unlicense)/i.test(f.name))
    .map((f) => readFileSync(join(folder, f.name), "utf8").trim());
}

const found = new Map();
/** A package can turn up twice, such as in the app and in a module. Being chosen directly anywhere counts. */
const add = (p) => {
  const key = `${p.kind} ${p.name} ${p.version}`;
  const seen = found.get(key);
  if (!seen || (p.direct && !seen.direct)) found.set(key, p);
};

/** Every package compiled into each module, by module id. */
const inModule = new Map();

for (const [folder, use] of [
  [".", "app"],
  ["modules", "modules"],
]) {
  const data = JSON.parse(
    execFileSync("cargo", ["metadata", "--format-version", "1", "--locked"], { cwd: folder, maxBuffer: 1 << 28 }),
  );
  const roots = new Set(data.workspace_members);
  const direct = new Set(data.resolve.nodes.filter((n) => roots.has(n.id)).flatMap((n) => n.deps.map((d) => d.pkg)));
  if (use === "modules") {
    const nodes = new Map(data.resolve.nodes.map((n) => [n.id, n]));
    const names = new Map(data.packages.map((p) => [p.id, p]));
    for (const root of roots) {
      const reached = new Set();
      const visit = (id) => {
        if (reached.has(id)) return;
        reached.add(id);
        for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind !== "dev")) visit(d.pkg);
      };
      visit(root);
      reached.delete(root);
      inModule.set(
        names.get(root).name.replace("reqzap-", ""),
        new Set([...reached].map((id) => `Rust ${names.get(id).name} ${names.get(id).version}`)),
      );
    }
  }
  for (const p of data.packages.filter((p) => !roots.has(p.id))) {
    add({
      kind: "Rust",
      name: p.name,
      version: p.version,
      license: p.license ?? "",
      link: p.repository ?? `https://crates.io/crates/${p.name}`,
      folder: dirname(p.manifest_path),
      direct: direct.has(p.id),
      ships: true,
      use,
    });
  }
}

const lock = JSON.parse(readFileSync("package-lock.json", "utf8"));
const wanted = { ...lock.packages[""].dependencies, ...lock.packages[""].devDependencies };
for (const [path, p] of Object.entries(lock.packages)) {
  if (!path) continue;
  const name = path.split("node_modules/").at(-1);
  // "devOptional" marks a build tool that a shipped package can also use, such as type definitions.
  const tool = p.dev || p.devOptional;
  add({
    kind: "npm",
    name,
    version: p.version,
    license: p.license ?? "",
    link: `https://www.npmjs.com/package/${name}`,
    folder: path,
    direct: name in wanted,
    ships: !tool,
    use: tool ? "build tool" : "interface",
  });
}

const all = [...found.values()].sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
const refused = [];
for (const p of all) {
  p.chosen = choose(p.license);
  if (!p.chosen) refused.push(`${p.kind} ${p.name} ${p.version}: ${p.license || "no license stated"}`);
}
if (refused.length) {
  console.error(`Not approved:\n  ${refused.join("\n  ")}`);
  process.exit(1);
}

const counts = new Map();
for (const p of all) for (const l of new Set(p.chosen)) counts.set(l, (counts.get(l) ?? 0) + 1);
const table = (head, rows) => [head, head.map(() => "---"), ...rows].map((r) => `| ${r.join(" | ")} |`).join("\n");

writeFileSync(
  "DEPENDENCIES.md",
  `# Dependencies

All ${all.length} packages allow use, sharing and sale inside an open-source app. This file is
generated by \`npm run licenses\`, which fails if a package has a license that isn't approved.
It covers Windows, macOS and Linux together, including packages only one of them uses.

A few parts are not packages, and \`licenses\` holds their terms: Microsoft's WebView2 loader
(BSD-3-Clause) and nsis-tauri-utils (MIT or Apache-2.0) in the Windows version, the Rust standard
library (MIT or Apache-2.0), and wasi-libc (MIT, with parts under BSD licenses) in the modules.

## Licenses

Where a package offers a choice, this counts the one Reqzap relies on.

${table(
  ["License", "Packages", "What it asks"],
  [...counts].sort((a, b) => b[1] - a[1]).map(([l, n]) => [l, n, APPROVED[l]]),
)}

## Chosen directly

${table(
  ["Package", "Version", "License", "Used for"],
  all.filter((p) => p.direct).map((p) => [`[${p.name}](${p.link})`, p.version, p.license, p.use]),
)}

## Brought in by those

${table(
  ["Package", "Version", "License"],
  all.filter((p) => !p.direct).map((p) => [`[${p.name}](${p.link})`, p.version, p.license]),
)}
`,
);

const rule = "\n\n" + "=".repeat(78) + "\n";

/** Every notice for these packages. Identical texts are printed once, with every package that uses them. */
function notices(opening, packages, extra) {
  const shared = new Map();
  const changed = [];
  const missing = [];
  for (const p of packages) {
    const label = `${p.name} ${p.version} (${p.license})`;
    let own = existsSync(p.folder) ? texts(p.folder) : [];
    if (!own.length) {
      const known = UPSTREAM.find(([name]) => name.test(p.name));
      if (known) own = [upstream(known[1])];
      else missing.push(`${label} ${p.link}`);
    }
    if (p.chosen.includes("MPL-2.0")) changed.push(`${label} https://crates.io/crates/${p.name}/${p.version}`);
    for (const text of own) shared.set(text, [...(shared.get(text) ?? []), label]);
  }
  if (missing.length) {
    console.error(`No license text found. Add one to licenses/upstream:\n  ${missing.join("\n  ")}`);
    process.exit(1);
  }
  for (const [label, text] of extra) shared.set(text, [...(shared.get(text) ?? []), label]);
  const source = changed.length
    ? `${rule}Used unchanged under the Mozilla Public License 2.0. Their source code is at:\n\n${changed.join("\n")}`
    : "";
  const list = [...shared].map(([text, users]) => `Used by:\n  ${users.join("\n  ")}\n\n${text}`);
  return `${opening}${source}${rule}${list.join(rule)}\n`;
}

// Parts that aren't packages of their own, so the scan can't see them.
const rustStd = ["Rust standard library (MIT OR Apache-2.0)", upstream("rust-std")];
const shipped = all.filter((p) => p.ships);
writeFileSync(
  "THIRD-PARTY.txt",
  notices("Reqzap includes the open-source software below. Thank you to its authors.", shipped, [
    rustStd,
    [
      "Microsoft WebView2 loader, Windows only (BSD-3-Clause)",
      readFileSync("licenses/webview2-loader.txt", "utf8").trim(),
    ],
    ["nsis-tauri-utils, in the Windows installer (MIT OR Apache-2.0)", upstream("nsis-tauri-utils")],
  ]),
);

const own = readFileSync("LICENSE", "utf8").trim();
mkdirSync("modules/target/notices", { recursive: true });
for (const [id, keys] of inModule) {
  writeFileSync(
    `modules/target/notices/${id}.txt`,
    notices(
      "This Reqzap module includes the open-source software below. Thank you to its authors.",
      shipped.filter((p) => keys.has(`${p.kind} ${p.name} ${p.version}`)),
      [
        ["This module (Apache-2.0)", own],
        rustStd,
        ["wasi-libc", upstream("wasi-libc")],
      ],
    ),
  );
}

console.log(`${all.length} packages checked, all approved.`);
for (const [l, n] of counts) console.log(`  ${l}: ${n}`);
