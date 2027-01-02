// Updates the modules in an app that is already installed, and then tries everything that is new in them.
// OLD and NEW are folders with packed modules and their index.json. Everything else runs on this computer.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { CTRL, btn, click, el, field, files, finish, go, has, js, labelled, LIB, open, close, press, send, shot, short, sleep, test, type, visible, want } from "./window.mjs";
import { registry, rpc, web } from "./servers.mjs";

const { OLD, NEW } = process.env;
const list = await registry(OLD);
const [host, describing, silent] = await Promise.all([web(), rpc(true), rpc(false)]);
const DIALOG = "//dialog[@open]";
const tab = (name) => click(`//section[@class="compose"]//nav//button[starts-with(normalize-space(.),"${name}")]`);
const row = (name, state) => `(//li[.//h3[.="${name}"]])[last()]//button[normalize-space(.)="${state}"]`;
const version = (folder) => Object.fromEntries(JSON.parse(readFileSync(join(folder, "index.json"), "utf8")).modules.map((m) => [m.name, m.version]));
const fill = async (name, text) => { await tab(name); await type(field(name), text); };
const address = (url) => type(field("Address"), url);
const discard = async () => { if (await has(btn("Discard"), 500)) await click(btn("Discard")); };
const openSaved = async (name) => { await go("HTTP"); await click(`//aside//button[@class="open"][contains(.,"${name}")]`); await discard(); await sleep(400); };
async function save(name) {
  await press(CTRL, "s");
  await type('//input[@id="save-name"]', name);
  if (await has('//input[@id="save-new-collection"]')) await type('//input[@id="save-new-collection"]', "Before");
  await click(`${DIALOG}//footer//button[@class="primary"]`);
  await sleep(600);
}
async function connect(until) {
  await click('//form[@class="address"]//button[@class="primary"]');
  await el(`//section[@class="log"]//li[contains(.,"${until}")]`, 20000).catch(async () => { throw new Error(short(await visible(".result"))); });
  return visible(".log ol");
}
/** What the app says when a request fails. */
const refusal = async (url) => { try { const a = await send(url); return `no error: ${a.body}`; } catch (e) { return e.message; } };

/** The tour comes back at each start until someone finishes or skips it. */
const start = async () => { await open(); if (await has('//dialog[@open][@class="tour"]', 5000)) await press("\uE00C"); await sleep(400); };
await start();

await test("before: install the earlier modules and save requests with them", async () => {
  await click('//button[@class="add"]');
  await el(btn("Install"), 20000);
  for (const name of Object.keys(version(OLD))) {
    await click(row(name, "Install"), 20000);
    await click(`${DIALOG}//footer//button[@class="primary"]`, 60000);
    await el(row(name, "Installed"), 20000);
    await sleep(300);
  }
  await go("gRPC");
  await address(silent);
  await type(labelled("Method"), "Get");
  await fill("Message", '{"item":"vase"}');
  await tab("Proto file");
  await type(field("Proto file"), 'syntax = "proto3"; package shop; service Orders { rpc Get (Order) returns (Order); } message Order { string item = 1; }');
  await save("Old gRPC");
  await go("WebSocket");
  await address(`ws://${host}/talk`);
  await save("Old socket");
  await go("Events");
  await address(`http://${host}/breaks`);
  await click('//form[@class="address"]//button[@class="primary"]');
  await el('//div[@class="result"]//*[contains(@class,"error")]', 15000);
  return "and the earlier Live events hides what arrived when a connection breaks, as expected";
});
await test("update: every module offers it and installs it", async () => {
  list.use(NEW);
  await go("HTTP");
  await click('//button[@class="add"]');
  await el(btn("Update"), 20000);
  await shot("updates");
  const wanted = version(NEW);
  for (const name of Object.keys(wanted)) {
    await click(row(name, "Update"), 20000);
    await el(`${DIALOG}//*[contains(.,"to ${wanted[name]}?")]`, 60000);
    want(!(await visible("dialog[open]")).includes("(new)"), `${name} asks for more than before`);
    if (name === "gRPC") await shot("update-window");
    await click(`${DIALOG}//footer//button[@class="primary"]`);
    await el(row(name, "Installed"), 20000);
    await sleep(300);
  }
  want(!(await has(btn("Update"))) && !(await has(btn("Install"))), "Something isn't updated");
  const shown = await js(`return [...document.querySelector('.shelf').querySelectorAll('li')].map(n => n.querySelector('small').innerText)`);
  want(shown.length === 7 && shown.every((t) => t.includes("official")), shown.join("; "));
  await shot("updated");
  return shown.join("; ");
});
await test("requests saved with the earlier modules still work", async () => {
  await openSaved("Old gRPC");
  const a = await send();
  want(a.body.includes('"vase"'), short(a.body));
  await openSaved("Old socket");
  await connect("Connected");
  await type('//input[@id="message"]', "plum");
  await press("\uE007");
  await el('//li[@class="received"][contains(.,"echo plum")]');
  await click(`//form[@class="address"]${btn("Disconnect")}`);
});

await test("websocket: saved messages go out on connecting", async () => {
  await fill("On connect", '{"join":"room"}\n---\nsecond');
  const log = await connect("echo second");
  want(log.includes('echo {"join":"room"}'), log);
  await shot("websocket");
  await click(`//form[@class="address"]${btn("Disconnect")}`);
  await press(CTRL, "s");
  await sleep(800);
  want(files(LIB).some((f) => readFileSync(f, "utf8").includes("second")), "The messages aren't saved with the request");
  return short(log);
});
await test("live events: a body makes it a POST", async () => {
  await go("Events");
  await address(`http://${host}/ask`);
  await fill("Body", '{"words":["plum","fig"]}');
  const log = await connect("The server ended the stream");
  want(log.includes('{"word":"plum"}') && log.includes("[DONE]"), log);
  await shot("events-body");
  await type(field("Body"), "");
  await click('//form[@class="address"]//button[@class="primary"]');
  await el('//strong[contains(.,"405")]', 15000);
  return short(log);
});
await test("live events: what arrived stays when the connection breaks", async () => {
  await address(`http://${host}/breaks`);
  const log = await connect("The connection broke");
  want(log.includes("first") && log.includes("second"), log);
  await shot("events-broken");
  return short(log);
});
await test("graphql: operation name", async () => {
  await go("GraphQL");
  await fill("Query", "query A { a } query B { b }");
  await type(labelled("Operation name"), "B");
  const a = await send(`http://${host}/graphql`);
  want(a.body.includes('\\"operationName\\":\\"B\\"'), short(a.body));
  await shot("graphql");
  await type(labelled("Operation name"), "");
  want(!(await send()).body.includes("operationName"), "An empty name is sent");
});
await test("soap: only a bare message is wrapped", async () => {
  await go("SOAP");
  await fill("Message", '<?xml version="1.0"?><GetEnvelopeStatus/>');
  const { body } = await send(`http://${host}/soap`);
  want(/<soap:Body>\\n<GetEnvelopeStatus\/>/.test(body) && body.split("<?xml").length === 2, short(body));
  await shot("soap");
});
await test("grpc: the server describes its methods", async () => {
  await go("gRPC");
  await click('//button[@aria-label="New request"]');
  await discard();
  await address(describing);
  const methods = await refusal();
  want(["Get", "Total", "Each", "Break"].every((m) => methods.includes(`shop.Orders/${m}`)), methods);
  await shot("grpc-methods");
  await type(labelled("Method"), "Get");
  await fill("Message", '{"item":"vase","price":{"cents":5}}');
  const a = await send();
  want(a.body.includes('"vase"') && a.body.includes('"cents": 5'), short(a.body));
  await shot("grpc-described");
  return short(methods);
});
await test("grpc: streams in both directions", async () => {
  await fill("Message", '[{"item":"a","price":{"cents":2}},{"item":"b","price":{"cents":3}}]');
  await type(labelled("Method"), "Total");
  want((await send()).body.includes('"cents": 5'), "Total is wrong");
  await type(labelled("Method"), "Each");
  const each = await send();
  want(each.body.includes('"a!"') && each.body.includes('"b!"'), short(each.body));
  await shot("grpc-stream");
});
await test("grpc: answers before an error stay", async () => {
  await type(labelled("Method"), "Break");
  await fill("Message", "{}");
  const { body } = await send();
  want(body.includes("Unavailable: sold out") && body.includes('"one"') && body.includes('"two"'), short(body));
  await shot("grpc-error");
});
await test("grpc: several .proto files for a server that stays silent", async () => {
  await go("gRPC");
  await address(silent);
  const error = await refusal();
  want(error.includes("Paste its .proto file"), error);
  const proto = (name) => readFileSync(join(import.meta.dirname, "protos", name), "utf8");
  await type(labelled("Method"), "Get");
  await fill("Message", '{"item":"vase","price":{"cents":5}}');
  await fill("Proto files", `${proto("orders.proto")}// file: money.proto\n${proto("shop/money.proto")}`);
  const a = await send();
  want(a.body.includes('"cents": 5'), short(a.body));
  await shot("grpc-files");
  return short(error);
});

// The cases that people try by hand, with the same public services.
if (process.env.PUBLIC) {
  const fresh = async (name) => { await go(name); await click('//button[@aria-label="New request"]'); await discard(); };
  await test("public grpc: servers describe themselves over an encrypted connection", async () => {
    await fresh("gRPC");
    const notes = [];
    const ask = async (url, method, message, expected) => {
      await address(url);
      const methods = await refusal();
      want(methods.includes("Enter one of these methods"), methods);
      await type(labelled("Method"), method);
      await fill("Message", message);
      const a = await send();
      want(a.body.includes(expected), short(a.status + a.body));
      notes.push(short(a.body));
      await type(labelled("Method"), "");
    };
    for (const one of [
      ["https://grpcb.in:9001", "SayHello", '{"greeting":"Ada"}', "Ada"],
      ["https://grpcb.in:9001", "LotsOfGreetings", '[{"greeting":"Ada"},{"greeting":"Grace"}]', "Grace"],
      ["https://demo.connectrpc.com:443", "Say", '{"sentence":"I feel calm"}', "sentence"],
      ["https://demo.connectrpc.com:443", "Converse", '[{"sentence":"Hello"},{"sentence":"I feel calm"}]', "sentence"],
    ]) await ask(...one).catch((e) => notes.push(`FAILED ${one[0]} ${one[1]}: ${e.message}`));
    await shot("public-grpc");
    want(!notes.join().includes("FAILED"), notes.join(" ;; "));
    return notes.join(" ;; ");
  });
  await test("public live events: POST", async () => {
    await fresh("Events");
    await address("https://postman-echo.com/post");
    await fill("Body", '{"question":"plum?"}');
    await click('//form[@class="address"]//button[@class="primary"]');
    await el('//strong[contains(.,"200")]', 20000);
    const body = await visible(".answer .editor .cm-content");
    want(body.includes('"question": "plum?"'), short(body));
  });
  await test("public websocket: messages on connecting", async () => {
    await fresh("WebSocket");
    await address("wss://ws.postman-echo.com/raw");
    await fill("On connect", "first plum\n---\nsecond plum");
    await click('//form[@class="address"]//button[@class="primary"]');
    await el('//li[@class="received"][contains(.,"second plum")]', 20000).catch(async () => { throw new Error(short(await visible(".result"))); });
    await click(`//form[@class="address"]${btn("Disconnect")}`);
  });
  await test("public graphql: one of two queries", async () => {
    await fresh("GraphQL");
    await fill("Query", 'query Iceland { country(code: "IS") { name } }\nquery Japan { country(code: "JP") { name } }');
    await type(labelled("Operation name"), "Japan");
    const a = await send("https://countries.trevorblades.com/graphql");
    want(a.body.includes('"Japan"') && !a.body.includes("Iceland"), short(a.status + a.body));
  });
  await test("public soap: a bare message after an XML declaration", async () => {
    await fresh("SOAP");
    await type(labelled("SOAP action"), "http://tempuri.org/Add");
    await fill("Message", '<?xml version="1.0"?><Add xmlns="http://tempuri.org/"><intA>40</intA><intB>2</intB></Add>');
    const a = await send("http://www.dneonline.com/calculator.asmx");
    want(a.body.includes("<AddResult>42<"), short(a.status + a.body));
  });
}

async function convert(kind, text) {
  await go("HTTP");
  await click('//aside//button[@aria-label="Import requests"]');
  await click(`${DIALOG}//nav//button[.="${kind}"]`);
  await type('//textarea[@id="import-text"]', text);
  await click(`${DIALOG}${btn("Continue")}`);
  await el('//input[@id="import-name"]');
  return visible("dialog[open]");
}
const now = () => js(`const e = [...document.querySelectorAll('#address')].find(n => n.getClientRects().length); return e.value`);
await test("curl: what Chrome copies, and options written together", async () => {
  const text = `curl -sX PUT --proxy http://127.0.0.1:1 'http://${host}/put' -H 'content-type: application/json' --data-raw $'{"t":"it\\'s \\u0021"}'`;
  const found = await convert("cURL", text);
  want(found.includes("Skipped --proxy"), found);
  await shot("curl");
  await click(`${DIALOG}${btn("Open without saving")}`);
  await discard();
  await sleep(400);
  want((await now()) === `http://${host}/put`, await now());
  const { body } = await send();
  want(body.includes('"method": "PUT"') && body.includes("it's !"), short(body));
});
await test("postman: address in parts, saved token, automatic values", async () => {
  const text = JSON.stringify({ info: { name: "Parts" }, variable: [{ key: "base", value: `http://${host}` }], item: [
    { name: "In parts", request: { method: "GET", url: { host: ["{{base}}"], path: ["pets", "7"], query: [{ key: "q", value: "1" }] },
      auth: { type: "oauth2", oauth2: [{ key: "accessToken", value: "made-up" }, { key: "addTokenTo", value: "header" }] } } },
    { name: "Made up", request: { method: "GET", url: "{{base}}/{{$guid}}" } }] });
  const found = await convert("Postman", text);
  want(found.includes("{{$guid}}") && found.includes("by itself"), found);
  await shot("postman");
  await click(`${DIALOG}${btn("Save")}`);
  await sleep(1000);
  await openSaved("In parts");
  want((await now()) === "{{base}}/pets/7?q=1", await now());
  const names = files(LIB).map((f) => readFileSync(f, "utf8")).join("\n");
  want(!names.includes("made-up"), "THE TOKEN IS ON DISK");
  return short(found);
});
await test("restart keeps the updated modules", async () => {
  await close();
  await sleep(1500);
  await start();
  await go("gRPC");
  want(await has(`//nav//button[.="Proto files"]`, 5000), "The earlier gRPC module is back");
});
await finish();
