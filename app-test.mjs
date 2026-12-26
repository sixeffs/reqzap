// Uses the installed app through its own window, against public test services. Only made-up data is sent.
import { mkdirSync, writeFileSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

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
const click = async (xpath, wait) => s("POST", `/element/${await el(xpath, wait)}/click`, {});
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
    results.push(["FAIL", name, e.message]);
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

const open = async () => {
  session = (await wd("POST", "/session", { capabilities: { alwaysMatch: { "tauri:options": { application: APP } } } })).sessionId;
  await el('//nav[@class="rail"]', 30000);
};
const close = () => wd("DELETE", `/session/${session}`);
const files = (dir) => readdirSync(dir).flatMap((f) => (statSync(join(dir, f)).isDirectory() ? files(join(dir, f)) : [join(dir, f)]));

await open();
const ECHO = process.env.ECHO ?? "https://postman-echo.com";
const NAMES = { "Live events": "Events", GraphQL: "GraphQL", gRPC: "gRPC", SOAP: "SOAP", WebSocket: "WebSocket", "Import from cURL": "", "Import from Postman": "" };

await test("modules: list and install all seven", async () => {
  await click('//button[@class="add"]');
  await el(btn("Install"), 40000);
  await shot("modules-before");
  const seen = [];
  for (let i = 0; i < 7; i++) {
    await click(btn("Install"), 40000);
    await el("//dialog[@open]", 60000);
    seen.push((await visible("dialog[open] h2")).trim());
    if (i === 0) await shot("module-window");
    await click(`//dialog[@open]//footer//button[@class="primary"]`);
    for (let t = 0; t < 100 && (await has("//dialog[@open]")); t++) await sleep(200);
  }
  await shot("modules-after");
  const rail = await visible("nav.rail");
  for (const label of Object.values(NAMES).filter(Boolean)) want(rail.includes(label), `${label} isn't in the side bar`);
  want(!(await has(btn("Install"))), "Something is still not installed");
  return seen.join(", ");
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
  try { await send("https://no-such-host.invalid/"); } catch (e) { want(e.message.startsWith("App says"), e.message); return short(e.message); }
  throw new Error("No error was shown");
});

await test("library: save, variables, secret, reopen", async () => {
  await get();
  await type(field("Address"), "{{base}}/get?who={{who}}&key={{api_key}}");
  await press(CTRL, "s");
  await type('//input[@id="save-name"]', "Echo with variables");
  await type('//input[@id="save-new-collection"]', "Live test");
  await click('//dialog[@open]//footer//button[@class="primary"]');
  await click(field("Variables for Live test"));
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
await test("look: light, dark, system and side bar", async () => {
  const seen = [];
  for (let i = 0; i < 3; i++) {
    seen.push(await js(`return document.documentElement.dataset.theme`));
    await shot(`theme-${seen.at(-1)}`);
    await click('//nav[@class="rail"]/button[@class="icon"]');
    await sleep(200);
  }
  want(new Set(seen).size === 3, seen.join());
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
    ["grpc.postman-echo.com", () => call(process.env.GRPC ?? "https://grpc.postman-echo.com:443", "", "HelloService")],
    ["grpcb.in", () => call("https://grpcb.in:9001", "package hello; ", "hello.HelloService")],
  );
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

await test("restart keeps modules and requests, not the secret", async () => {
  await close();
  await sleep(1500);
  await open();
  const rail = await visible("nav.rail");
  want(["GraphQL", "WebSocket", "SOAP", "gRPC", "Events"].every((n) => rail.includes(n)), `modules are gone: ${rail}`);
  await openSaved("Echo with variables");
  await sleep(500);
  await click(field("Variables for Live test"));
  const rows = await js(`return [...document.querySelectorAll('dialog[open] .row')].map(r => [...r.querySelectorAll('input')].map(i => i.type === 'checkbox' ? i.checked : i.value))`);
  const key = rows.find((r) => r[0] === "api_key");
  want(key && key[1] === "" && key[2] === true, JSON.stringify(rows));
  await press("\uE00C");
});
await test("modules: remove one", async () => {
  await click('//button[@class="add"]');
  await click('//li[.//h3[.="GraphQL"]]//button[normalize-space(.)="Remove"]', 20000);
  await el('//li[.//h3[.="GraphQL"]]//button[normalize-space(.)="Install"]', 20000);
  want(!(await visible("nav.rail")).includes("GraphQL"), "GraphQL is still in the side bar");
  await shot("modules-removed");
});

await close().catch(() => {});
writeFileSync(join(OUT, "results.json"), JSON.stringify(results, null, 1));
const failed = results.filter((r) => r[0] === "FAIL").length;
console.log(`${results.length - failed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
