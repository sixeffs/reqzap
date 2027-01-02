// Servers on this computer for modules-test.mjs. They answer only with made-up data.
import { createServer } from "node:http";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import grpc from "@grpc/grpc-js";
import loader from "@grpc/proto-loader";
import reflection from "@grpc/reflection";
import { WebSocketServer } from "ws";

const listen = (server) => new Promise((done) => server.listen(0, "127.0.0.1", () => done(server.address().port)));
const read = async (request) => { const parts = []; for await (const part of request) parts.push(part); return Buffer.concat(parts).toString(); };

/** Serves a folder of packed modules, like a release does. `use` changes the folder, as a newer release would. */
export async function registry(folder) {
  const server = createServer((request, reply) => {
    const file = join(folder, decodeURIComponent(request.url).replace(/[^\w.-]/g, ""));
    if (request.url === "/" || !existsSync(file)) reply.writeHead(404).end();
    else reply.end(readFileSync(file));
  });
  // The app gets this address through REQZAP_REGISTRY before the test starts, so it is always the same.
  await new Promise((done) => server.listen(8787, "127.0.0.1", done));
  return { use: (other) => { folder = other; } };
}

export async function web() {
  const server = createServer(async (request, reply) => {
    const body = await read(request);
    if (request.url === "/ask") {
      // Like an AI service: it streams only when asked with a body.
      if (request.method !== "POST") return reply.writeHead(405, { "content-type": "application/json" }).end('{"error":"POST only"}');
      reply.writeHead(200, { "content-type": "text/event-stream" });
      for (const word of JSON.parse(body).words) reply.write(`data: {"word":"${word}"}\n\n`);
      return reply.end("data: [DONE]\n\n");
    }
    if (request.url === "/breaks") {
      reply.writeHead(200, { "content-type": "text/event-stream" });
      reply.write("data: first\n\ndata: second\n\n");
      return setTimeout(() => request.socket.destroy(), 300);
    }
    reply.writeHead(200, { "content-type": "application/json" });
    reply.end(JSON.stringify({ method: request.method, url: request.url, headers: request.headers, body }));
  });
  new WebSocketServer({ server, path: "/talk" }).on("connection", (socket) => {
    socket.on("message", (data) => { socket.send(`echo ${data}`); if (`${data}` === "bye") socket.close(); });
  });
  return `127.0.0.1:${await listen(server)}`;
}

export async function rpc(describes) {
  const folder = join(import.meta.dirname, "protos");
  const definition = loader.loadSync("orders.proto", { includeDirs: [folder], keepCase: true, defaults: true });
  const server = new grpc.Server();
  server.addService(grpc.loadPackageDefinition(definition).shop.Orders.service, {
    Get: (call, done) => done(null, call.request),
    Total: (call, done) => {
      let cents = 0;
      call.on("data", (order) => { cents += order.price.cents; }).on("end", () => done(null, { item: "all", price: { cents } }));
    },
    Each: (call) => call.on("data", (order) => call.write({ item: `${order.item}!` })).on("end", () => call.end()),
    Break: (call) => {
      call.write({ item: "one" });
      call.write({ item: "two" });
      call.emit("error", { code: grpc.status.UNAVAILABLE, details: "sold out" });
    },
  });
  if (describes) new reflection.ReflectionService(definition).addToServer(server);
  const port = await new Promise((done, fail) =>
    server.bindAsync("127.0.0.1:0", grpc.ServerCredentials.createInsecure(), (error, port) => (error ? fail(error) : done(port))));
  return `http://127.0.0.1:${port}`;
}
