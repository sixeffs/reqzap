// Builds every published module, packs it and writes the module list.
//   npm run modules -- [download address] [repository]
import { execFileSync } from "node:child_process";

const RELEASE = "https://github.com/sixeffs/reqzap/releases/download/v0.1.0";
const [download = RELEASE, repository = "sixeffs/reqzap"] = process.argv.slice(2);
const run = (program, args, cwd = ".") => execFileSync(program, args, { cwd, stdio: "inherit" });

run("cargo", ["build", "--release", "--target", "wasm32-wasip2"], "modules");
run("cargo", [
  ...["run", "--quiet", "-p", "reqzap-core", "--bin", "reqzap-pack", "--"],
  ...[
    "registry",
    download,
    repository,
    ...["events", "graphql", "grpc", "import-curl", "import-postman", "soap", "websocket"].map((m) => `modules/${m}`),
  ],
]);
