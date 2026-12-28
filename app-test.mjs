// Uses the installed app through its own window, against public test services. Only made-up data is sent.
import { existsSync, mkdirSync, renameSync, writeFileSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { spawn } from "node:child_process";

const APP = process.env.APP;
const OUT = process.env.OUT ?? "out";
const LIB = process.env.REQZAP_LIBRARY;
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
const ID = "element-6066-11e4-a52e-4f735466cecf";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const js = (script, ...args) => s("POST", "/execute/sync", { script, args });
/** Finds what a person would see: elements in hidden screens don't count. */
async function el(xpath, wait = 10000) {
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
const has = (xpath, wait = 0) => el(xpath, wait).then(() => true, () => false);
const click = async (xpath, wait) => {
  const id = await el(xpath, wait);
  // Buttons are off for a moment while the app loads something.
  for (let i = 0; i < 200 && (await js("return arguments[0].disabled === true", { [ID]: id })); i++) await sleep(150);
  await s("POST", `/element/${id}/click`, {});
};
const keys = async (id, text) => s("POST", `/element/${id}/value`, { text });
const CTRL = "\uE009", NULL = "\uE000";
async function type(xpath, text) {
  const id = await el(xpath);
  await s("POST", `/element/${id}/click`, {});
  await keys(id, `${CTRL}a${NULL}`);
  await keys(id, "\uE017");
  if (text) await keys(id, text);
}
async function press(...list) {
  const down = list.map((value) => ({ type: "keyDown", value }));
  const up = [...list].reverse().map((value) => ({ type: "keyUp", value }));
  await s("POST", "/actions", { actions: [{ type: "key", id: "k", actions: [...down, ...up] }] });
}
const btn = (name) => `//button[normalize-space(.)="${name}"]`;
const field = (label) => `//*[@aria-label="${label}"]`;
const labelled = (label) => `//label[contains(@class,"field")][starts-with(normalize-space(.),"${label}")]//input`;
const go = (label) => click(`//nav[@class="rail"]//button[normalize-space(.)="${label}"]`);
const visible = (css) => js(`return [...document.querySelectorAll(arguments[0])].filter(n => n.getClientRects().length).map(n => n.innerText).join("\\n")`, css);
const shot = async (name) => { await sleep(600); writeFileSync(join(OUT, `${name}.png`), Buffer.from(await s("GET", "/screenshot"), "base64")); };

async function send(url) {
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
const want = (condition, what) => { if (!condition) throw new Error(what); };
const short = (text) => text.replace(/\s+/g, " ").slice(0, 200);

const results = [];
async function test(name, work) {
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
async function first(...tries) {
  const notes = [];
  for (const [name, work] of tries) {
    try { return `${name}: ${await work()}${notes.length ? ` (after ${notes.join("; ")})` : ""}`; }
    catch (e) { notes.push(`${name} failed: ${e.message}`); }
  }
  throw new Error(notes.join("; "));
}

const WINDOWS = process.platform === "win32";
let running;
const open = async () => {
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
const close = async () => {
  await wd("DELETE", `/session/${session}`).catch(() => {});
  running?.kill();
};
const files = (dir) => readdirSync(dir).flatMap((f) => (statSync(join(dir, f)).isDirectory() ? files(join(dir, f)) : [join(dir, f)]));

await open();
const ECHO = process.env.ECHO ?? "https://postman-echo.com";
const openVariables = async () => { await click(field("Variables for Live test")); await el(`//dialog[@open]${field("Variable 1 name")}`); };
const TOUR = '//dialog[@open][@class="tour"]';
await test("tour: comes back until it is skipped", async () => {
  await el(TOUR, 20000);
  await shot("tour-start");
  await press("\uE00C");
  await sleep(500);
  want(!(await has(TOUR)), "Escape didn't close the tour");
  await close();
  await sleep(1500);
  await open();
  await el(TOUR, 20000);
  const titles = [];
  for (;;) {
    titles.push(await js(`return document.querySelector("dialog.tour h2").innerText`));
    if (await has(`${TOUR}${btn("Done")}`)) break;
    want(await has(`${TOUR}${btn("Skip tour")}`), "The tour can't be skipped here");
    if (titles.length === 5) await shot("tour-variables");
    await click(`${TOUR}//button[@class="primary"]`);
    await sleep(250);
  }
  await shot("tour-secrets");
  want(await js(`return document.querySelector('dialog.tour input[name="secrets"]').checked`), "Secrets aren't forgotten by default");
  await click(`${TOUR}${btn("Back")}`);
  await click(`${TOUR}${btn("Skip tour")}`);
  await sleep(300);
  want(!(await has(TOUR)), "Skip didn't close the tour");
  return titles.join(", ");
});
const NAMES = { "Live events": "Events", GraphQL: "GraphQL", gRPC: "gRPC", SOAP: "SOAP", WebSocket: "WebSocket", "Import from cURL": "", "Import from Postman": "" };

await test("modules: list and install all seven", async () => {
  await click('//button[@class="add"]');
  await el(btn("Install"), 40000);
  await shot("modules-before");
  const names = await js(`return [...document.querySelectorAll('.shelf:last-of-type h3')].map(n => n.innerText)`);
  want(names.length === 7, `The list has ${names.join(", ")}`);
  const row = (name, state) => `(//li[.//h3[.="${name}"]])[last()]//button[normalize-space(.)="${state}"]`;
  for (const [i, name] of names.entries()) {
    await click(row(name, "Install"), 20000);
    await el("//dialog[@open]", 60000);
    if (i === 0) await shot("module-window");
    await click(`//dialog[@open]//footer//button[@class="primary"]`);
    await el(row(name, "Installed"), 20000);
    await sleep(300);
  }
  await shot("modules-after");
  const rail = await visible("nav.rail");
  for (const label of Object.values(NAMES).filter(Boolean)) want(rail.includes(label), `${label} isn't in the side bar`);
  want(!(await has(btn("Install"))), "Something is still not installed");
  return names.join(", ");
});

await test("look: only the sheet scrolls, never the whole window", async () => {
  const measure = () => js(`const d = document.scrollingElement; d.scrollTop = 9999; const moved = d.scrollTop; d.scrollTop = 0; return [d.scrollHeight - d.clientHeight, d.scrollWidth - d.clientWidth, moved]`);
  const bad = [];
  const look = async (name) => { const m = await measure(); if (m.some((n) => n > 0)) bad.push(`${name}: ${m.join("/")} px too tall/wide/moved`); };
  await look("Modules");
  for (const name of ["HTTP", ...Object.values(NAMES).filter(Boolean)]) { await go(name); await sleep(200); await look(name); }
  await click(btn("Settings"));
  await look("Settings");
  await press("\uE00C");
  await sleep(200);
  await click('//aside//button[@aria-label="Import requests"]').catch(() => {});
  await look("Import");
  await press("\uE00C");
  want(!bad.length, bad.join("; "));
});

await test("http: GET with query and header", async () => {
  await go("HTTP");
  await type(field("Header 1 name"), "X-Demo");
  await type(field("Header 1 value"), "made-up");
  const a = await send(`${ECHO}/get?color=ember`);
  want(a.status.startsWith("200") && a.body.includes('"color": "ember"') && a.body.includes("made-up"), short(a.status + a.body));
  await shot("http-get");
  return short(a.status);
});
await test("http: answer headers and timing tabs, copy", async () => {
  await click('//section[@class="answer"]//button[starts-with(normalize-space(.),"Headers")]');
  want(/content-type/i.test(await visible(".pairs")), "no content-type");
  await click(`//section[@class="answer"]${btn("Timing")}`);
  const timing = await visible(".timing");
  want(/Waiting/.test(timing) && /Downloading/.test(timing), timing);
  await click(`//section[@class="answer"]${btn("Body")}`);
  await click('//button[@class="copy"]');
  await sleep(300);
  return `${short(timing)}; copy button says "${(await visible("button.copy")).trim()}"`;
});
for (const method of ["POST", "PUT", "PATCH", "DELETE"]) {
  await test(`http: ${method} with a JSON body`, async () => {
    await go("HTTP");
    await click(`${field("Method")}/option[.="${method}"]`).catch(async () => {
      await js(`const e=[...document.querySelectorAll('#method')].find(n=>n.getClientRects().length); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(e,arguments[0]); e.dispatchEvent(new Event('change',{bubbles:true}))`, method);
    });
    want((await js(`return document.querySelector('#method').value`)) === method, "The method didn't change");
    await click(`//section[@class="compose"]${btn("Body")}`);
    await type(field("Request body"), '{"fruit":"plum","count":3}');
    await click('//section[@class="compose"]//button[starts-with(normalize-space(.),"Headers")]');
    await type(field("Header 2 name"), "Content-Type");
    await type(field("Header 2 value"), "application/json");
    const a = await send(`${ECHO}/${method.toLowerCase()}`);
    want(a.status.startsWith("200") && a.body.includes('"fruit": "plum"'), short(a.status + a.body));
    return a.status.trim();
  });
}
async function get() {
  await go("HTTP");
  await js(`const e=document.querySelector('#method'); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(e,'GET'); e.dispatchEvent(new Event('change',{bubbles:true}))`);
}
await test("http: 404 is shown as an answer", async () => { await get(); const a = await send(`${ECHO}/status/404`); want(a.status.startsWith("404"), a.status); return a.status.trim(); });
await test("http: gzip is unpacked", async () => { const a = await send(`${ECHO}/gzip`); want(a.body.includes("gzipped"), short(a.status + a.body)); });
await test("http: wrong address gives a clear error", async () => {
  try { await send("https://no-such-host.invalid/"); } catch (e) {
    want(e.message.includes("This address can't be found") && e.message.includes("no-such-host.invalid"), e.message);
    await shot("error");
    await click('//div[@class="error"]//summary');
    want((await visible(".error")).includes("error sending request"), "The technical details are missing");
    return short(e.message);
  }
  throw new Error("No error was shown");
});

await test("library: save, variables, secret, reopen", async () => {
  await get();
  await type(field("Address"), "{{base}}/get?who={{who}}&key={{api_key}}");
  await press(CTRL, "s");
  await type('//input[@id="save-name"]', "Echo with variables");
  await type('//input[@id="save-new-collection"]', "Live test");
  await click('//dialog[@open]//footer//button[@class="primary"]');
  await openVariables();
  const rows = [["base", ECHO], ["who", "Ada"], ["api_key", "not-a-real-key-123"]];
  for (const [i, [name, value]] of rows.entries()) {
    await type(field(`Variable ${i + 1} name`), name);
    await type(field(`Variable ${i + 1} value`), value);
  }
  await click(field("Variable 3 is secret"));
  await shot("variables");
  await click('//dialog[@open]//footer//button[@class="primary"]');
  await sleep(500);
  const a = await send();
  want(a.body.includes('"who": "Ada"') && a.body.includes("not-a-real-key-123"), short(a.status + a.body));
  const all = files(LIB);
  const text = all.map((f) => readFileSync(f, "utf8")).join("\n");
  want(text.includes("{{who}}") && text.includes("Ada"), "The request or variable isn't on disk");
  want(!text.includes("not-a-real-key-123"), "THE SECRET VALUE IS ON DISK");
  return `${all.length} files; the secret isn't in them`;
});
await test("variables: a missing one is explained and can be added", async () => {
  try { await send("{{base}}/get?x={{missing}}"); throw new Error("It was sent"); } catch (e) { want(e.message.includes("{{missing}} has no value"), e.message); }
  await shot("missing-variable");
  await click(btn("Add its value"));
  await el(`//dialog[@open]${field("Variable 1 name")}`);
  want((await visible("dialog[open]")).includes("Variables for Live test"), await visible("dialog[open]"));
  await click(`//dialog[@open]${btn("Cancel")}`);
  await type(field("Address"), "{{base}}/get?who={{who}}&key={{api_key}}");
});
await test("library: find window and Ctrl Enter", async () => {
  await click('//button[@aria-label="New request"]');
  await press(CTRL, "k");
  await type('//input[@id="find"]', "echo var");
  await shot("find");
  await press("\uE007");
  await sleep(600);
  want((await js(`return document.querySelector('#address').value`)).startsWith("{{base}}"), "The saved request didn't open");
  await press(CTRL, "\uE007");
  await el('//section[@class="answer"]', 30000);
  want((await visible(".verdict strong")).startsWith("200"), await visible(".result"));
});
async function saveAs(name, url) {
  await click('//button[@aria-label="New request"]');
  if (await has(btn("Discard"), 500)) await click(btn("Discard"));
  await type(field("Address"), url);
  await press(CTRL, "s");
  await type('//input[@id="save-name"]', name);
}
const DIALOG = "//dialog[@open]";
const saved = (name) => has(`//aside//button[@class="open"][normalize-space(span)="${name}"]`);
await test("library: a used name is asked about", async () => {
  await saveAs("echo WITH variables", `${ECHO}/get`);
  await click(`${DIALOG}//footer//button[@class="primary"]`);
  want((await visible("dialog[open]")).includes("already exists"), await visible("dialog[open]"));
  await shot("same-name");
  await click(`${DIALOG}${btn("Use another name")}`);
  await click(`${DIALOG}//footer//button[@class="primary"]`);
  await sleep(500);
  const list = await visible("aside.library");
  want(/echo WITH variables 2/i.test(list), list);
});
await test("library: a secret header is left out with a notice", async () => {
  await saveAs("Secret header", `${ECHO}/get`);
  await click(`${DIALOG}${btn("Cancel")}`);
  await click('//section[@class="compose"]//button[starts-with(normalize-space(.),"Headers")]');
  await type(field("Header 1 name"), "Authorization");
  await type(field("Header 1 value"), "Bearer not-a-real-token");
  await press(CTRL, "s");
  await type('//input[@id="save-name"]', "Secret header");
  await click(`${DIALOG}//footer//button[@class="primary"]`);
  await el('//section[@class="important"]');
  want((await visible(".important")).includes("The value of Authorization was not saved"), await visible(".important"));
  await shot("secret-notice");
  await click(btn("Add a variable"));
  await el(`${DIALOG}//*[contains(.,"filled in below")]`);
  const row = await js(`return [...document.querySelectorAll('dialog[open] .row')].map(r => [...r.querySelectorAll('input')].map(i => i.type === 'checkbox' ? i.checked : i.value)).find(r => r[1] === "not-a-real-token")`);
  want(row && row[0] === "token" && row[2] === true, `The variable isn't filled in: ${JSON.stringify(row)}`);
  await shot("offered-variable");
  await click(`${DIALOG}${btn("Save")}`);
  await sleep(800);
  want(!(await has('//section[@class="important"]')), "The notice is still there");
  const header = await js("return arguments[0].value", { [ID]: await el(field("Header 1 value")) });
  want(header === "Bearer {{token}}", `The header is ${header}`);
  want(files(LIB).some((f) => readFileSync(f, "utf8").includes("Bearer {{token}}")), "The header with the variable isn't saved");
  const answer = await send();
  want(answer.body.includes("Bearer not-a-real-token"), short(answer.body));
  want(!files(LIB).some((f) => readFileSync(f, "utf8").includes("not-a-real-token")), "THE TOKEN IS ON DISK");
});
await test("look: settings, light, dark, system and side bar", async () => {
  const seen = [];
  await click(btn("Settings"));
  for (const name of ["Light", "Dark", "Same as system"]) {
    await click(`${DIALOG}${btn(name)}`);
    await sleep(200);
    seen.push(await js(`return document.documentElement.dataset.theme`));
    await shot(`theme-${seen.at(-1)}`);
  }
  want(seen.join() === "light,dark,system", seen.join());
  want((await visible("dialog[open]")).includes("Show the tour again"), "The tour can't be started again");
  await press("\uE00C");
  await sleep(300);
  await click(field("Show or hide saved requests"));
  want(!(await has('//aside[@class="library"]')), "The list didn't hide");
  await click(field("Show or hide saved requests"));
  want(await has('//aside[@class="library"]', 2000), "The list didn't come back");
});

await test("graphql", async () => {
  await go("GraphQL");
  const ask = async (url, query, variables, expect) => {
    await click(`//section[@class="compose"]${btn("Query")}`);
    await type(field("Query"), query);
    await click(`//section[@class="compose"]${btn("Variables")}`);
    await type(field("Variables"), variables);
    const a = await send(url);
    want(a.status.startsWith("200") && a.body.includes(expect), short(a.status + a.body));
    await shot("graphql");
    return short(a.body);
  };
  const custom = process.env.GRAPHQL;
  return first(
    ["countries.trevorblades.com", () => ask(custom ?? "https://countries.trevorblades.com/graphql", "query($c: ID!) { country(code: $c) { name capital } }", '{"c":"IS"}', "Iceland")],
    ["graphql.postman-echo.com", () => ask("https://graphql.postman-echo.com/graphql", "query { hello }", "{}", '"hello"')],
  );
});
await test("websocket", async () => {
  await go("WebSocket");
  const talk = async (url) => {
    await type(field("Address"), url);
    await click('//form[@class="address"]//button[@class="primary"]');
    await el('//input[@id="message" and not(@disabled)]', 25000).catch(async () => { throw new Error((await visible(".result")) || "no connection"); });
    for (const text of ["hello plum", "second message"]) {
      await type('//input[@id="message"]', text);
      await press("\uE007");
      await el(`//li[@class="received"][contains(.,"${text}")]`, 20000).catch(async () => { throw new Error(short(await visible(".log"))); });
    }
    await shot("websocket");
    await click(`//form[@class="address"]${btn("Disconnect")}`);
    await el(`//li[contains(.,"Disconnected")]`);
    return "two messages came back, then disconnected";
  };
  return first(["ws.postman-echo.com", () => talk(process.env.WS ?? "wss://ws.postman-echo.com/raw")], ["echo.websocket.org", () => talk("wss://echo.websocket.org")]);
});
await test("live events", async () => {
  await go("Events");
  const listen = async (url) => {
    await type(field("Address"), url);
    await click('//form[@class="address"]//button[@class="primary"]');
    await el('(//li[@class="received"])[2]', 30000).catch(async () => { throw new Error(short(await visible(".result"))); });
    await shot("events");
    if (await has(`//form[@class="address"]${btn("Disconnect")}`)) await click(`//form[@class="address"]${btn("Disconnect")}`).catch(() => {});
    await el(`//form[@class="address"]${btn("Connect")}`, 15000);
    return short(await visible(".log"));
  };
  return first(["postman-echo.com", () => listen(process.env.SSE ?? "https://postman-echo.com/server-events/3")], ["httpbingo.org", () => listen("https://httpbingo.org/sse?count=3&duration=3s")], ["sse.dev", () => listen("https://sse.dev/test")]);
});
const words = (v) => `<soap:Envelope xmlns:soap="${v === 1 ? "http://schemas.xmlsoap.org/soap/envelope/" : "http://www.w3.org/2003/05/soap-envelope"}"><soap:Body><NumberToWords xmlns="http://www.dataaccess.com/webservicesserver/"><ubiNum>42</ubiNum></NumberToWords></soap:Body></soap:Envelope>`;
const hello = `<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><HelloRequest xmlns="http://learnwebservices.com/services/hello"><Name>Ada</Name></HelloRequest></soap:Body></soap:Envelope>`;
const add = (v) => `<soap:Envelope xmlns:soap="${v === 1 ? "http://schemas.xmlsoap.org/soap/envelope/" : "http://www.w3.org/2003/05/soap-envelope"}"><soap:Body><Add xmlns="http://tempuri.org/"><intA>40</intA><intB>2</intB></Add></soap:Body></soap:Envelope>`;
for (const v of [1, 2]) {
  await test(`soap 1.${v}`, async () => {
    await go("SOAP");
    const ask = async (url, action, message, expect) => {
      await type(labelled("SOAP action"), action);
      await type(field("Message"), message);
      const a = await send(url);
      want(a.status.startsWith("200") && a.body.includes(expect), short(a.status + a.body));
      await shot("soap");
      return short(a.body);
    };
    return first(
      ...(v === 1 ? [["learnwebservices.com", () => ask(process.env.SOAP ?? "https://apps.learnwebservices.com/services/hello", "", hello, process.env.SOAP ? "" : "Hello Ada!")]] : []),
      ["dataaccess.com", () => ask(process.env.SOAP ?? "https://www.dataaccess.com/webservicesserver/NumberConversion.wso", "", words(v), "forty two")],
      ["dneonline.com", () => ask("http://www.dneonline.com/calculator.asmx", "http://tempuri.org/Add", add(v), "<AddResult>42<")],
    );
  });
}
await test("grpc: one answer and a server stream", async () => {
  await go("gRPC");
  const service = (pkg) => `syntax = "proto3"; ${pkg}service HelloService { rpc SayHello(HelloRequest) returns (HelloResponse); rpc LotsOfReplies(HelloRequest) returns (stream HelloResponse); } message HelloRequest { string greeting = 1; } message HelloResponse { string reply = 1; }`;
  const call = async (url, pkg, name) => {
    await click(`//section[@class="compose"]${btn("Proto file")}`);
    await type(field("Proto file"), service(pkg));
    await click(`//section[@class="compose"]${btn("Message")}`);
    await type(field("Message"), '{"greeting":"Ada"}');
    const notes = [];
    for (const method of ["SayHello", "LotsOfReplies"]) {
      await type(labelled("Method"), `${name}/${method}`);
      const a = await send(url);
      want(/Ada|hello/i.test(a.body), short(a.status + a.body));
      notes.push(`${method} ${short(a.body).slice(0, 80)}`);
      await shot(`grpc-${method}`);
    }
    return notes.join("; ");
  };
  return first(
    ["grpc.postman-echo.com", () => call(process.env.GRPC ?? "http://grpc.postman-echo.com:443", "", "HelloService")],
    ["grpcb.in", () => call("http://grpcb.in:9000", "package hello; ", "hello.HelloService")],
  );
});
await test("grpc over an encrypted connection", async () => {
  await go("gRPC");
  await click(`//section[@class="compose"]${btn("Proto file")}`);
  await type(field("Proto file"), 'syntax = "proto3"; package connectrpc.eliza.v1; service ElizaService { rpc Say(SayRequest) returns (SayResponse); rpc Introduce(IntroduceRequest) returns (stream IntroduceResponse); } message SayRequest { string sentence = 1; } message SayResponse { string sentence = 1; } message IntroduceRequest { string name = 1; } message IntroduceResponse { string sentence = 1; }');
  const notes = [];
  for (const [method, message] of [["Say", '{"sentence":"I feel calm"}'], ["Introduce", '{"name":"Ada"}']]) {
    await click(`//section[@class="compose"]${btn("Message")}`);
    await type(field("Message"), message);
    await type(labelled("Method"), `connectrpc.eliza.v1.ElizaService/${method}`);
    const a = await send("https://demo.connectrpc.com:443");
    want(a.body.includes('"sentence"'), short(a.status + a.body));
    notes.push(`${method} ${short(a.body).slice(0, 90)}`);
  }
  return notes.join("; ");
});

async function importText(tab, text, name) {
  await click('//aside//button[@aria-label="Import requests"]');
  await click(`//dialog[@open]//nav//button[.="${tab}"]`);
  await type('//textarea[@id="import-text"]', text);
  await click(`//dialog[@open]${btn("Continue")}`);
  await type('//input[@id="import-name"]', name);
  await shot(`import-${tab}`);
  const found = short(await visible("dialog[open]"));
  await click(`//dialog[@open]${btn("Save")}`);
  await sleep(800);
  return found;
}
const openSaved = (name) => click(`//aside//button[@class="open"][contains(.,"${name}")]`);
await test("import from cURL, then send", async () => {
  await go("HTTP");
  const found = await importText("cURL", `curl -X POST '${ECHO}/post' -H 'Content-Type: application/json' -H 'X-Demo: made-up' --data '{"from":"curl"}'`, "From curl");
  await openSaved("post");
  if (await has(btn("Discard"), 800)) await click(btn("Discard"));
  await sleep(400);
  const a = await send();
  want(a.status.startsWith("200") && a.body.includes('"from": "curl"') && a.body.includes("made-up"), short(a.status + a.body));
  return found;
});
await test("import from Postman, then send", async () => {
  await go("HTTP");
  const collection = {
    info: { name: "Demo", schema: "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
    variable: [{ key: "base", value: ECHO }, { key: "color", value: "citron" }],
    item: [{ name: "Folder", item: [{ name: "Imported colors", request: { method: "GET", header: [{ key: "X-Demo", value: "made-up" }], url: { raw: "{{base}}/get?color={{color}}", host: ["{{base}}"], path: ["get"], query: [{ key: "color", value: "{{color}}" }] } } }] },
      { name: "Imported sign-in", request: { method: "GET", auth: { type: "basic", basic: [{ key: "username", value: "postman" }, { key: "password", value: "{{pass}}" }] }, url: "{{base}}/basic-auth" } }],
  };
  const found = await importText("Postman", JSON.stringify(collection), "Demo");
  await openSaved("Imported colors");
  if (await has(btn("Discard"), 800)) await click(btn("Discard"));
  await sleep(400);
  const a = await send();
  want(a.status.startsWith("200") && a.body.includes('"color": "citron"'), short(a.status + a.body));
  return found;
});

await test("import: the same collection twice doesn't make a duplicate", async () => {
  await go("HTTP");
  await click('//aside//button[@aria-label="Import requests"]');
  await click(`${DIALOG}//nav//button[.="cURL"]`);
  await type('//textarea[@id="import-text"]', `curl '${ECHO}/get'`);
  await click(`${DIALOG}${btn("Continue")}`);
  await type('//input[@id="import-name"]', "from CURL");
  await click(`${DIALOG}${btn("Save")}`);
  await el(`${DIALOG}${btn("Save into it")}`);
  await shot("same-collection");
  await click(`${DIALOG}${btn("Save into it")}`);
  await sleep(800);
  const names = await js(`return [...document.querySelectorAll("aside.library summary")].map(n => n.innerText.trim())`);
  want(names.filter((n) => /from curl/i.test(n)).length === 1, names.join(", "));
  return names.join(", ");
});
await test("library: deleting the last request asks about the collection", async () => {
  const inside = '//aside//details[contains(summary,"From curl")]';
  const labels = await js(`return [...document.querySelectorAll("aside.library details")].find(d => /From curl/.test(d.querySelector("summary").innerText)).querySelectorAll("li").length`);
  for (let left = labels; left > 0; left--) {
    await click(`(${inside}//button[starts-with(@aria-label,"Delete ")])[1]`);
    const text = await visible("dialog[open]");
    if (left > 1) await click(`${DIALOG}${btn("Delete")}`);
    else {
      want(text.includes("Keep collection") && text.includes("Delete both"), text);
      await shot("last-request");
      await click(`${DIALOG}${btn("Delete both")}`);
    }
    await sleep(600);
  }
  want(!(await visible("aside.library")).includes("From curl"), await visible("aside.library"));
});
await test("library: requests removed in the folder are noticed at the start", async () => {
  await close();
  await sleep(1500);
  mkdirSync(join(LIB, "Emptied"));
  writeFileSync(join(LIB, "Emptied", "opencollection.yml"), "opencollection: 1.0.0\ninfo:\n  name: Emptied\n");
  await open();
  await el(`${DIALOG}${btn("Delete it")}`, 20000);
  want((await visible("dialog[open]")).includes("Emptied is empty"), await visible("dialog[open]"));
  await shot("empty-at-start");
  await click(`${DIALOG}${btn("Delete it")}`);
  await sleep(600);
  want(!readdirSync(LIB).includes("Emptied"), "The folder is still there");
});

await test("restart keeps modules and requests, not the secret", async () => {
  await close();
  await sleep(1500);
  await open();
  await sleep(1500);
  want(!(await has(TOUR)), "The tour came back after it was skipped");
  const rail = await visible("nav.rail");
  want(["GraphQL", "WebSocket", "SOAP", "gRPC", "Events"].every((n) => rail.includes(n)), `modules are gone: ${rail}`);
  await openSaved("Echo with variables");
  await sleep(500);
  await openVariables();
  const rows = await js(`return [...document.querySelectorAll('dialog[open] .row')].map(r => [...r.querySelectorAll('input')].map(i => i.type === 'checkbox' ? i.checked : i.value))`);
  const key = rows.find((r) => r[0] === "api_key");
  want(key && key[1] === "" && key[2] === true, JSON.stringify(rows));
  await press("\uE00C");
});
await test("secrets: saved encrypted, then deleted", async () => {
  const choose = async (label) => { await click(btn("Settings")); await click(`${DIALOG}//label[contains(.,"${label}")]//input`); await sleep(1500); };
  const secret = async () => {
    await openSaved("Echo with variables");
    if (await has(btn("Discard"), 500)) await click(btn("Discard"));
    await sleep(500);
    await openVariables();
    const value = await js(`return document.querySelector('dialog[open] input[aria-label="Variable 3 value"]').value`);
    return value;
  };
  await choose("Save them encrypted on this computer");
  const on = await js(`return document.querySelectorAll('dialog[open] input[name="secrets"]')[1].checked`);
  await shot("secrets-on");
  const said = await visible("dialog[open] .warning");
  await press("\uE00C");
  await sleep(300);
  if (!on) {
    want(process.platform === "linux" && !process.env.KEYRING && said.includes("can't be saved on this computer"), `It didn't turn on: ${said}`);
    return `no password store here, and the app says so: ${short(said)}`;
  }
  want((await secret()) === "", "The secret was there before it was typed");
  await type(field("Variable 3 value"), "plum-secret-7319");
  await click(`${DIALOG}//footer//button[@class="primary"]`);
  await sleep(800);
  await close();
  await sleep(1500);
  await open();
  await sleep(1500);
  want((await secret()) === "plum-secret-7319", "The secret didn't come back after a restart");
  await press("\uE00C");
  const places = [LIB, ...(process.env.APP_FOLDERS ?? "").split(";").filter(Boolean)];
  const app = places.flatMap((f) => { try { return files(f); } catch { return []; } });
  let checked = 0;
  for (const f of app) {
    let bytes;
    try { bytes = readFileSync(f); } catch { continue; }
    checked++;
    want(!bytes.includes("plum-secret-7319"), `THE SECRET IS READABLE IN ${f}`);
  }
  await sleep(300);
  await choose("Forget them");
  await click(`${DIALOG}${btn("Delete saved secrets")}`);
  await sleep(800);
  await press("\uE00C");
  await close();
  await sleep(1500);
  await open();
  await sleep(1500);
  want((await secret()) === "", "The secret is still there after it was deleted");
  await press("\uE00C");
  return `back after a restart, not readable in ${checked} files, gone after turning it off`;
});
await test("modules: remove one", async () => {
  await click('//button[@class="add"]');
  // The buttons are off while the list loads, so a click just then does nothing.
  await el('//li[.//h3[.="GraphQL"]]//button[normalize-space(.)="Installed"]', 40000);
  await click('//li[.//h3[.="GraphQL"]]//button[normalize-space(.)="Remove"]', 20000);
  await el('//li[.//h3[.="GraphQL"]]//button[normalize-space(.)="Install"]', 20000);
  want(!(await visible("nav.rail")).includes("GraphQL"), "GraphQL is still in the side bar");
  await shot("modules-removed");
});

await test("modules: one that is installed again starts empty", async () => {
  const row = '//li[.//h3[.="SOAP"]]';
  await go("SOAP");
  if (await has(btn("Discard"), 300)) await click(btn("Discard"));
  await type(field("Address"), "https://left.behind.example/");
  await click('//button[@class="add"]');
  await el(`${row}${btn("Installed")}`, 40000);
  await click(`${row}${btn("Remove")}`);
  await el(`${DIALOG}${btn("Discard")}`);
  want((await visible("dialog[open]")).includes("your open SOAP request"), await visible("dialog[open]"));
  await click(`${DIALOG}${btn("Keep editing")}`);
  await sleep(300);
  want((await visible("nav.rail")).includes("SOAP"), "SOAP was removed although the answer was no");
  await click(`${row}${btn("Remove")}`);
  await click(`${DIALOG}${btn("Discard")}`);
  await click(`${row}${btn("Install")}`, 20000);
  await click(`${DIALOG}${btn("Install")}`, 40000);
  await el(`//nav[@class="rail"]${btn("SOAP")}`, 40000);
  await go("SOAP");
  const address = await js("return arguments[0].value", { [ID]: await el(field("Address")) });
  want(address === "", `The old address is still there: ${address}`);
});
await test("folder: move, leave, and come back", async () => {
  const [work, other] = ["Chosen folder & 日本", "Second folder"].map((n) => join(dirname(LIB), n));
  const has1 = (dir) => existsSync(join(dir, "Live test", "opencollection.yml"));
  const NOTICE = '//*[contains(@class,"toast") or contains(@class,"important")]';
  const change = async (to, how) => {
    await click(btn("Settings"));
    await click(`${DIALOG}${btn("Change folder")}`);
    if (to) await type('//input[@id="folder"]', to);
    else await click(`${DIALOG}${btn("Use the standard folder")}`);
    if (how) await click(`${DIALOG}//label[contains(.,"${how}")]//input`);
    await sleep(300);
    if (how === "Move") await shot("change-folder");
    await click(`${DIALOG}${btn("Use this folder")}`);
    await sleep(1500);
  };
  want(has1(LIB), "There is no collection to move");
  writeFileSync(join(LIB, "mine.txt"), "made-up");
  await go("HTTP");
  await change("not a full path");
  want((await visible("dialog[open] .warning")).includes("full path"), "A wrong path is accepted");
  await press("\uE00C");
  await change(work, "Move");
  want(!(await has("//dialog[@open]")), await visible("dialog[open]"));
  want(has1(work) && !has1(LIB) && existsSync(join(LIB, "mine.txt")), "The files aren't where they should be");
  want((await visible("aside.library")).includes("Chosen folder"), await visible("aside.library"));
  const app = (process.env.APP_FOLDERS ?? "").split(";").filter((f) => f && existsSync(f)).flatMap(files);
  const note = app.filter((f) => f.endsWith("library-folder.txt"));
  want(note.length === 1 && readFileSync(note[0]).equals(Buffer.from(`\ufeff${work}`, "utf16le")), `The folder isn't written down as the uninstaller expects: ${note}`);
  await close();
  await sleep(1500);
  renameSync(work, `${work} away`);
  await open();
  await el(`${NOTICE}${btn("Change folder")}`, 20000);
  want((await visible(".toast, .important")).includes("can't be found"), "It doesn't say that the folder is missing");
  await shot("folder-missing");
  await close();
  await sleep(1500);
  renameSync(`${work} away`, work);
  await open();
  await sleep(1000);
  await openSaved("Echo with variables");
  await change(other, "Leave");
  want(has1(work) && !has1(other), "Collections moved although they should stay");
  want(!(await visible("aside.library")).includes("Live test"), "The old folder is still shown");
  await change(work);
  await openSaved("Echo with variables");
  await change("", "Move");
  want(has1(LIB) && !has1(work), "They didn't move back to the standard folder");
  want(!existsSync(note[0]), "The chosen folder is still written down");
});

await close().catch(() => {});
writeFileSync(join(OUT, "results.json"), JSON.stringify(results, null, 1));
const failed = results.filter((r) => r[0] === "FAIL").length;
console.log(`${results.length - failed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
