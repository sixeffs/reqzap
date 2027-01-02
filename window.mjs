// Steers the installed app through its own window. Each test file imports these helpers.
import { existsSync, mkdirSync, renameSync, writeFileSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { spawn } from "node:child_process";

export const APP = process.env.APP;
export const OUT = process.env.OUT ?? "out";
export const LIB = process.env.REQZAP_LIBRARY;
const DRIVER = "http://127.0.0.1:4444";
const only = process.env.ONLY?.split(",");
mkdirSync(OUT, { recursive: true });

let session;
async function wd(method, path, body) {
  const reply = await fetch(`${DRIVER}${path}`, { method, body: body && JSON.stringify(body), headers: { "content-type": "application/json" } });
  const { value } = await reply.json();
  if (!reply.ok) throw new Error(`${value.error}: ${value.message?.split("\n")[0]}`);
  return value;
}
const s = (method, path, body) => wd(method, `/session/${session}${path}`, body);
export const ID = "element-6066-11e4-a52e-4f735466cecf";
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const js = (script, ...args) => s("POST", "/execute/sync", { script, args });
/** Finds what a person would see: elements in hidden screens don't count. */
export async function el(xpath, wait = 10000) {
  const end = Date.now() + wait;
  for (;;) {
    const found = await js(
      `const r = document.evaluate(arguments[0], document, null, 7, null);
       for (let i = 0; i < r.snapshotLength; i++) { const n = r.snapshotItem(i); if (n.getClientRects().length) return n; } return null;`, xpath);
    if (found) return found[ID];
    if (Date.now() > end) throw new Error(`Not on screen: ${xpath}`);
    await sleep(150);
  }
}
export const has = (xpath, wait = 0) => el(xpath, wait).then(() => true, () => false);
export const click = async (xpath, wait) => {
  const id = await el(xpath, wait);
  // Buttons are off for a moment while the app loads something.
  for (let i = 0; i < 200 && (await js("return arguments[0].disabled === true", { [ID]: id })); i++) await sleep(150);
  // The driver on Linux refuses a button that is half outside the scrolled area.
  await js("const b = arguments[0].getBoundingClientRect(); if (b.top < 0 || b.bottom > innerHeight - 20) arguments[0].scrollIntoView({ block: 'center', behavior: 'instant' })", { [ID]: id });
  await s("POST", `/element/${id}/click`, {});
};
export const keys = async (id, text) => s("POST", `/element/${id}/value`, { text });
export const CTRL = "\uE009", NULL = "\uE000";
export async function type(xpath, text) {
  const id = await el(xpath);
  await s("POST", `/element/${id}/click`, {});
  await keys(id, `${CTRL}a${NULL}`);
  await keys(id, "\uE017");
  // A line break typed as text gets lost in an editor, so press Enter as a person would.
  if (text) await keys(id, text.replaceAll("\n", "\uE007"));
}
export async function press(...list) {
  const down = list.map((value) => ({ type: "keyDown", value }));
  const up = [...list].reverse().map((value) => ({ type: "keyUp", value }));
  await s("POST", "/actions", { actions: [{ type: "key", id: "k", actions: [...down, ...up] }] });
}
export const btn = (name) => `//button[normalize-space(.)="${name}"]`;
export const field = (label) => `//*[@aria-label="${label}"]`;
export const labelled = (label) => `//label[contains(@class,"field")][starts-with(normalize-space(.),"${label}")]//input`;
export const go = (label) => click(`//nav[@class="rail"]//button[normalize-space(.)="${label}"]`);
export const visible = (css) => js(`return [...document.querySelectorAll(arguments[0])].filter(n => n.getClientRects().length).map(n => n.innerText).join("\\n")`, css);
export const shot = async (name) => { await sleep(600); writeFileSync(join(OUT, `${name}.png`), Buffer.from(await s("GET", "/screenshot"), "base64")); };

export async function send(url) {
  if (url) await type(field("Address"), url);
  await click('//form[@class="address"]//button[@class="primary"]');
  await sleep(200);
  const end = Date.now() + 60000;
  for (;;) {
    const state = await js(`const b=[...document.querySelectorAll('form.address .primary')].find(n=>n.getClientRects().length); return b.innerText`);
    if (state === "Send") break;
    if (Date.now() > end) throw new Error("No answer within a minute");
    await sleep(200);
  }
  const error = await visible(".result .error");
  if (error) throw new Error(`App says: ${error}`);
  return { status: await visible(".verdict strong"), body: await visible(".answer .editor .cm-content") };
}
export const want = (condition, what) => { if (!condition) throw new Error(what); };
export const short = (text) => text.replace(/\s+/g, " ").slice(0, 200);

export const results = [];
export async function test(name, work) {
  if (only && !only.some((o) => name.startsWith(o))) return;
  try {
    const note = await work();
    results.push(["PASS", name, note ?? ""]);
  } catch (e) {
    const seen = await visible("dialog[open], .error, .toast, .important, .warning").catch((x) => x.message);
    results.push(["FAIL", name, `${e.message} [on screen: ${short(seen)}]`]);
    await shot(`failed-${name.replace(/\W+/g, "-")}`).catch(() => {});
    await press("\uE00C").catch(() => {});
    await sleep(300);
  }
  console.log(results.at(-1).join(" | "));
}
/** Public services come and go, so each kind of request has a second one. */
export async function first(...tries) {
  const notes = [];
  for (const [name, work] of tries) {
    try { return `${name}: ${await work()}${notes.length ? ` (after ${notes.join("; ")})` : ""}`; }
    catch (e) { notes.push(`${name} failed: ${e.message}`); }
  }
  throw new Error(notes.join("; "));
}

const WINDOWS = process.platform === "win32";
let running;
export const open = async () => {
  let wanted = { "tauri:options": { application: APP } };
  if (WINDOWS) {
    running = spawn(APP, { stdio: "inherit" });
    running.on("exit", (code) => console.log(`The app closed with code ${code}`));
    for (let i = 0; ; i++) {
      if (await fetch("http://127.0.0.1:9222/json/version").then((r) => r.ok, () => false)) break;
      if (i > 60) throw new Error("The app's window never answered");
      await sleep(500);
    }
    wanted = { browserName: "webview2", "ms:edgeOptions": { debuggerAddress: "127.0.0.1:9222" } };
  }
  session = (await wd("POST", "/session", { capabilities: { alwaysMatch: wanted } })).sessionId;
  await el('//nav[@class="rail"]', 30000);
};
export const close = async () => {
  await wd("DELETE", `/session/${session}`).catch(() => {});
  running?.kill();
};
export const files = (dir) => readdirSync(dir).flatMap((f) => (statSync(join(dir, f)).isDirectory() ? files(join(dir, f)) : [join(dir, f)]));

/** Writes down the results and ends the run. */
export async function finish() {
  await close().catch(() => {});
  writeFileSync(join(OUT, "results.json"), JSON.stringify(results, null, 1));
  const failed = results.filter((r) => r[0] === "FAIL").length;
  console.log(`${results.length - failed} passed, ${failed} failed`);
  process.exit(failed ? 1 : 0);
}
