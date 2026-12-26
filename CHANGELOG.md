# Changelog

Every version of Reqzap, newest first. Each one also has a
[release on GitHub](https://github.com/sixeffs/reqzap/releases) with these notes and its installers.

- **New**: things you couldn't do before
- **Changed**: things that work differently now
- **Fixed**: problems that are gone
- **Removed**: things that are no longer there
- **Known limits**: what to watch out for in that version

## Unreleased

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
