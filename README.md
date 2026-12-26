# Reqzap

A small, offline API client. HTTP is built in, and every other request type is a module you choose.
This is an early prototype: it proves the risky parts and is not ready for daily use.

## What works

- Send HTTP requests and read the answer, headers and timing.
- Save requests as text files in `Documents/Reqzap`, one per request, ready for Git. Set
  `REQZAP_LIBRARY` to use another folder.
- Use `{{variables}}` in addresses, headers and bodies.
- Install, update and remove modules from a reviewed list, a GitHub repository or a file.

Passwords and tokens are never written to those files. Reqzap leaves out the value of headers
such as `Authorization` unless it is a variable, and keeps secret variables in memory until you
close the app. It can't recognize a secret typed into an address or a body.

## Modules

| Module | What it does | Not supported yet |
| --- | --- | --- |
| GraphQL | Queries with variables | Subscriptions |
| WebSocket | Live connection, both ways | Sending binary messages |
| Live events | Server-sent events (SSE) | Reconnecting by itself |
| SOAP | SOAP 1.1 and 1.2 | Reading a WSDL file |
| gRPC | Single answers and server streams, from a pasted .proto file | Client streams, reflection, imports of your own .proto files |
| Import from Postman | Collections 2.0 and 2.1, with folders, variables and sign-in | Scripts, form and file bodies, environments |
| Import from cURL | One command from Bash, Windows or PowerShell | Forms and files |

HTTP requests are saved in the OpenCollection layout that Bruno uses. Opening them in Bruno
hasn't been tested.

## Run it

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 22 or newer, and the
[Tauri system packages](https://v2.tauri.app/start/prerequisites/) for your system.

    rustup target add wasm32-wasip2
    npm install
    npm run licenses   # check licenses and write the notices the app ships
    npm run modules    # build and pack the modules into registry/
    npm run app        # start the app
    npm run bundle     # make an installer

`cargo test -p reqzap-core` tests the engine and tries to break out of the sandbox.
Run `npm run modules` first, and also build the test module:
`cd modules && cargo build --release --target wasm32-wasip2`.

## Layout

| Folder | What it holds |
| --- | --- |
| `crates/core` | The engine: requests, module installs and the sandbox |
| `src-tauri` | The desktop window |
| `ui` | The interface |
| `wit` | The contract between the app and its modules |
| `modules` | The official modules |
| `registry` | Packed modules and the module list, `index.json` |

## Make a module

A module adds a request type or an importer. Importers get no network access at all.

1. Copy `modules/graphql` or `modules/import-curl`, then change `module.json` and the code. Any language that builds a
   WebAssembly component from `wit/module.wit` works.
2. Pack `module.json` and `module.wasm` into a zip named `module.reqzap`.
3. Attach it to a release in a public GitHub repository. People can then enter
   `owner/repository` in the app.

A module can't read files, see environment variables or open its own connections. A request type can only ask
the app to contact the server whose address the person typed.

## Publish the module list

`npm run modules` writes a list that links to this version's release.
`npm run modules -- DOWNLOAD_ADDRESS REPOSITORY` writes one for another place. Upload the files
to that address, then build the app with `REQZAP_REGISTRY` set to the address of `index.json`.

## Release a version

Every version has a GitHub release, with that version's part of [CHANGELOG.md](CHANGELOG.md) as its
notes and the installers and modules attached.

1. While you work, list each change under "Unreleased" in `CHANGELOG.md`, as New, Changed, Fixed,
   Removed or Known limits.
2. To release, rename that section to the version and date, and add an empty "Unreleased" above it.
3. Set the same version in `package.json` and `Cargo.toml`, then run `npm install` and `cargo check`
   to update the lock files. `npm run changelog` checks that everything matches.
4. Push it to a branch called `release/VERSION`. That builds and tests it on Windows, macOS and Linux,
   and makes a draft release. If one system fails, re-run only that part.
5. Try the draft, then merge the branch into `master`. That publishes the draft as it is, without
   building again, and stops if `master` has any other code.

## Contribute

Ideas, bug reports and changes are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) and the
[code of conduct](CODE_OF_CONDUCT.md). Report security problems [privately](SECURITY.md), not in an issue.

## Privacy

Reqzap has no account, tracking or ads. It contacts only the addresses you send requests to, and GitHub
or the address you choose when you look for modules.

## Trademarks

GraphQL, gRPC, Postman, cURL, Bruno and other product names mentioned here may be trademarks of their
owners. Reqzap uses them only to say what it works with. Reqzap is an independent project, and is not
affiliated with, sponsored by or endorsed by any of them.

## License

Apache 2.0, see [LICENSE](LICENSE). It comes as it is, without any warranty. See [DEPENDENCIES.md](DEPENDENCIES.md) for everything the app is built from.
On Linux, the app uses the WebKitGTK already on the system (LGPL) and does not ship a copy of it.
