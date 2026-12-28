// Builds every published module, packs it and writes the module list.
//   npm run modules
import { execFileSync } from "node:child_process";

const run = (program, args, cwd = ".") => execFileSync(program, args, { cwd, stdio: "inherit" });

run("cargo", ["build", "--release", "--target", "wasm32-wasip2"], "modules");
run("cargo", [
  ...["run", "--quiet", "-p", "reqzap-core", "--bin", "reqzap-pack", "--"],
  ...[
    "registry",
    ...["events", "graphql", "grpc", "import-curl", "import-postman", "soap", "websocket"].map((m) => `modules/${m}`),
  ],
]);
