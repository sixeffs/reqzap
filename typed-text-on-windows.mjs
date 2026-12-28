// Types made-up text, removes the app with its data, installs it again, and looks whether any of that text is still there.
//   node typed-text-on-windows.mjs INSTALLER...
import { spawn, execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, copyFileSync, mkdirSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";

const LOCAL = process.env.LOCALAPPDATA;
const HOME = join(LOCAL, "Reqzap");
const DATA = [join(LOCAL, "io.github.sixeffs.reqzap"), join(process.env.APPDATA, "io.github.sixeffs.reqzap")];
const MARK = "zqplum";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ps = (script) => execFileSync("powershell", ["-NoProfile", "-Command", `${script}; exit 0`], { encoding: "utf8" });
const wd = async (method, path, body) => {
  const r = await fetch(`http://127.0.0.1:4444${path}`, { method, body: body && JSON.stringify(body) });
  const { value } = await r.json();
  if (!r.ok) throw new Error(`${value.error}: ${value.message?.split("\n")[0]}`);
  return value;
};
let session;
const s = (method, path, body) => wd(method, `/session/${session}${path}`, body);
const js = (script, ...args) => s("POST", "/execute/sync", { script, args });
async function el(xpath, wait = 20000) {
  for (const end = Date.now() + wait; ; await sleep(200)) {
    const found = await js(`const r = document.evaluate(arguments[0], document, null, 7, null);
      for (let i = 0; i < r.snapshotLength; i++) { const n = r.snapshotItem(i); if (n.getClientRects().length && !n.disabled) return n; } return null;`, xpath);
    if (found) return Object.values(found)[0];
    if (Date.now() > end) throw new Error(`Not on screen: ${xpath}`);
  }
}
const click = async (xpath) => s("POST", `/element/${await el(xpath)}/click`, {});
const type = async (xpath, text) => { const id = await el(xpath); await s("POST", `/element/${id}/click`, {}); await s("POST", `/element/${id}/value`, { text }); };
const field = (label) => `//*[@aria-label="${label}"]`;
const btn = (name) => `//button[normalize-space(.)="${name}"]`;

async function start() {
  spawn(join(HOME, "reqzap.exe"), { stdio: "ignore" });
  for (let i = 0; !(await fetch("http://127.0.0.1:9222/json/version").then((r) => r.ok, () => false)); i++) {
    if (i > 80) throw new Error("The app's window never answered");
    await sleep(500);
  }
  session = (await wd("POST", "/session", { capabilities: { alwaysMatch: { browserName: "webview2", "ms:edgeOptions": { debuggerAddress: "127.0.0.1:9222" } } } })).sessionId;
  await el('//nav[@class="rail"]');
  await sleep(1500);
  if (await js(`return !!document.querySelector("dialog.tour")`)) await click(btn("Skip tour"));
}
/** Closes the window the way a person does, so that the web view saves what it wants to save. */
async function stop() {
  await wd("DELETE", `/session/${session}`).catch(() => {});
  ps(`$p = Get-Process reqzap -ErrorAction SilentlyContinue; if ($p) { $p.CloseMainWindow() | Out-Null; $p | Wait-Process -Timeout 20 -ErrorAction SilentlyContinue }`);
}
async function remove() {
  spawn(join(HOME, "uninstall.exe"), ["/S", "/DELETEAPPDATA"], { stdio: "ignore" });
  await sleep(2000);
  const busy = () => ps(`(Get-Process | Where-Object { $_.Name -match '^(uninstall|Un|Un_[A-Z]|Au_)$' }).Count`).trim();
  for (let i = 0; i < 60 && (existsSync(join(HOME, "reqzap.exe")) || !["", "0"].includes(busy())); i++) await sleep(500);
}
const files = (dir) => existsSync(dir) ? readdirSync(dir, { withFileTypes: true }).flatMap((f) => (f.isDirectory() ? files(join(dir, f.name)) : [join(dir, f.name)])) : [];
/** What the web view remembers for suggestions, and every file with the typed text in it. */
function remembered() {
  const all = DATA.flatMap(files);
  const suggestions = all.filter((f) => f.endsWith("Web Data")).flatMap((f) => {
    rmSync("copy", { recursive: true, force: true });
    mkdirSync("copy");
    copyFileSync(f, "copy/web.db");
    for (const extra of ["-wal", "-journal"]) if (existsSync(f + extra)) copyFileSync(f + extra, `copy/web.db${extra}`);
    const db = new DatabaseSync("copy/web.db");
    // Edge has a few tables for this, all named alike.
    const tables = db.prepare("select name from sqlite_master where type = 'table' and name like 'autofill%'").all();
    const rows = tables.flatMap(({ name }) => db.prepare(`select * from "${name}"`).all().map((r) => `${name}: ${Object.values(r).join(",")}`)).filter((r) => r.toLowerCase().includes(MARK));
    db.close();
    return rows;
  });
  const holding = all.filter((f) => { try { const b = readFileSync(f); return b.includes(MARK) || b.includes(Buffer.from(MARK, "utf16le")); } catch { return false; } });
  return { suggestions, holding: holding.map((f) => f.replace(LOCAL, "").replace(process.env.APPDATA, "")) };
}

let failed = 0;
const installers = process.argv.slice(2).map((f) => resolve(f));
for (const installer of installers) {
  console.log(`== ${installer}`);
  try {
    if (existsSync(join(HOME, "uninstall.exe"))) await remove();
    for (const d of DATA) rmSync(d, { recursive: true, force: true, maxRetries: 20, retryDelay: 500 });
    execFileSync(installer, ["/S"]);
    await start();
    await click('//button[@class="add"]');
    const row = (name, state) => `(//li[.//h3[.="${name}"]])[last()]//button[normalize-space(.)="${state}"]`;
    for (const name of ["SOAP", "gRPC"]) {
      await click(row(name, "Install"));
      await click(`//dialog[@open]//footer//button[@class="primary"]`);
      await el(`//nav[@class="rail"]//button[normalize-space(.)="${name}"]`);
      await sleep(500);
    }
    for (const name of ["SOAP", "gRPC", "HTTP"]) {
      await click(`//nav[@class="rail"]//button[normalize-space(.)="${name}"]`);
      await click(`//section[@class="compose"]//button[starts-with(normalize-space(.),"Headers")]`);
      await type(field("Header 1 name"), `X-${MARK}-${name}`);
      await type(field("Header 1 value"), `${MARK}-value-${name}`);
      if (name !== "HTTP") {
        await click(`//section[@class="compose"]${btn("Message")}`);
        await type(field("Message"), `${MARK}-message`);
      }
      await type(field("Address"), `https://postman-echo.com/post?${MARK}=${name}`);
      await click('//form[@class="address"]//button[@class="primary"]');
      await sleep(5000);
    }
    await stop();
    await sleep(3000);
    const before = remembered();
    console.log(`   after use: ${before.suggestions.length} remembered for suggestions: ${before.suggestions.join(" | ") || "none"}; in files: ${before.holding.join(" | ") || "none"}`);
    await remove();
    const left = DATA.filter((d) => existsSync(d));
    console.log(`   after uninstalling with its data: ${left.join(" | ") || "both folders are gone"}`);
    if (left.length) {
      console.log(`   files left: ${left.flatMap(files).slice(0, 20).join(" | ")}`);
      console.log(`   web view still running: ${ps("(Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | Where-Object { $_.CommandLine -match 'reqzap' }).Count").trim() || 0}`);
    }
    execFileSync(installer, ["/S"]);
    await start();
    const shown = await js(`return [...document.querySelectorAll("input,textarea,.cm-content")].map(n => n.value ?? n.innerText).join("|") + JSON.stringify(localStorage)`);
    const rail = await js(`return document.querySelector("nav.rail").innerText.replace(/\\s+/g, " ")`);
    await stop();
    await sleep(3000);
    const after = remembered();
    console.log(`   after reinstalling: side bar "${rail}"; ${after.suggestions.length} remembered: ${after.suggestions.join(" | ") || "none"}; in files: ${after.holding.join(" | ") || "none"}`);
    const bad = shown.includes(MARK) || after.suggestions.some((r) => r.includes(MARK)) || after.holding.length || left.length || before.suggestions.some((r) => r.includes(MARK));
    console.log(`${bad ? "FAIL" : "PASS"} | typed text is gone after reinstalling, and never remembered for suggestions`);
    // Only the newest installer has to pass. An older one shows whether this test can see the problem.
    if (installer === installers.at(-1)) failed = bad ? 1 : 0;
  } catch (e) {
    console.log(`FAIL | ${e.message} [on screen: ${await js("return document.body.innerText").then((t) => t.replace(/\s+/g, " ").slice(0, 400), () => "nothing")}]`);
    if (installer === installers.at(-1)) failed = 1;
    await stop();
  }
}
process.exit(failed);
