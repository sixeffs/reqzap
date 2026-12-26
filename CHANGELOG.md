# Changelog

Every version of Reqzap, newest first. Each one also has a
[release on GitHub](https://github.com/sixeffs/reqzap/releases) with these notes and its installers.

- **New**: things you couldn't do before
- **Changed**: things that work differently now
- **Fixed**: problems that are gone
- **Removed**: things that are no longer there
- **Known limits**: what to watch out for in that version

## Unreleased

## 0.1.0 - 2026-12-26

Saved requests, variables, and five more modules.

### New

- **Saved requests.** Requests are kept in collections, as one text file each in `Documents/Reqzap`, ready for Git. Set `REQZAP_LIBRARY` to use another folder.
- **Variables.** Write `{{name}}` in an address, header or body to fill in a value from the collection.
- **Secrets stay out of files.** Values of headers such as `Authorization` are left out unless they are variables, and secret variables are kept in memory only until you close the app.
- **Live events module.** Listen to server-sent events (SSE).
- **SOAP module.** Send SOAP 1.1 and 1.2 requests.
- **gRPC module.** Make calls with a single answer or a server stream, from a pasted .proto file.
- **Import from Postman.** A module to bring in 2.0 and 2.1 collections, with their folders, variables and sign-in.
- **Import from cURL.** A module to turn a cURL command from Bash, Windows or PowerShell into a request.
- **For module makers:** modules can be importers, which get no network access at all. Request types can read streamed answers, start fields with text, and be listen-only. Single-line fields sit above the tabs.

### Changed

- The install window for a module that needs no permissions now says plainly that it can't use the network, your files or your requests.

### Fixed

- A long-lived module connection is no longer stopped once its computing time adds up to ten seconds. The limit now restarts each time the server sends something.

### Known limits

- This is still an early prototype. The app window has only been tried by hand on Linux; the Windows and macOS versions pass the automatic tests.
- The installers aren't signed, so Windows and macOS may warn you.
- The macOS version is for Apple silicon Macs only.
- Reqzap can't recognize a secret typed into an address or a body, so use a secret variable there.
- GraphQL subscriptions, gRPC client streams and reflection, and WSDL files aren't supported.
- Postman scripts, environments, and form or file bodies aren't imported. Neither are cURL forms and files.

## 0.0.1 - 2026-12-26

The first prototype.

### New

- **HTTP requests.** Send a request and read the answer, headers and timing.
- **Modules.** Install, update and remove request types from a reviewed list, a GitHub repository or a file.
- **GraphQL module.** Send queries with variables.
- **WebSocket module.** Open a live connection and send messages both ways.
- **Sandbox.** A module can't read files, open its own connections, or reach any server except the one whose address you type. The app shows what a module can do before you install it.
- **License check.** The build stops if a dependency's license isn't approved, and the app ships with every required notice.

### Known limits

- This is an early prototype. The app window has only been tried by hand on Linux; the Windows and macOS versions pass the automatic tests.
- Requests aren't saved, so closing the app clears them.
- The installers aren't signed, so Windows and macOS may warn you.
- The macOS version is for Apple silicon Macs only.
