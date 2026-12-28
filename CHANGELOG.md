# Changelog

Every version of Reqzap, newest first. Each one also has a
[release on GitHub](https://github.com/sixeffs/reqzap/releases) with these notes and its installers.

- **New**: things you couldn't do before
- **Changed**: things that work differently now
- **Fixed**: problems that are gone
- **Removed**: things that are no longer there
- **Known limits**: what to watch out for in that version

## Unreleased

## 0.2.0 - 2026-12-28

A new look, and modules that are ready to pick from one place.

### New

- **A welcome tour.** The first start shows where things are, how variables work and how your secrets are protected. It comes back at every start until you finish or skip it, and Settings can show it again.
- **Save secrets encrypted, if you want to.** Secret variables are still forgotten when you close the app. In the tour or in Settings you can choose to save them in an encrypted file on your computer instead. Its key stays in Windows Credential Manager, the macOS Keychain or your Linux password store.
- **Settings.** One place for colors, secrets, the location of your files and the tour.
- **Choose where requests are saved.** Settings has a "Change folder" button. It can move your collections to the new folder, or leave them where they are.
- **Find anything.** Press Ctrl K (⌘ K on a Mac) to open a saved request, switch request types or run an action by typing part of its name.
- **Choose your colors.** Keep following your system, or pick light or dark yourself, in Settings at the bottom left.
- **More room when you need it.** Drag the line between request and answer, or hide the saved requests. Reqzap remembers both.
- **Send from the keyboard.** Ctrl Enter (⌘ Enter) sends the request from anywhere on the screen, including the body.
- **Copy an answer** with one click.
- **Several modules from one repository.** The Modules screen lists every module in a GitHub repository's newest release, so you can pick the ones you want.
- **Files for more Linux systems.** Next to the .deb for Debian, Ubuntu and Mint there is now an .rpm for Fedora and openSUSE, and a .tar.gz with an install script for Arch and others.
- **Uninstalling asks about your saved requests.** On Windows, the uninstaller shows where they are and asks whether to delete them too. They stay unless you choose Yes, and then they go to the Recycle Bin.
- **No more duplicates.** When a collection or request name is already used, Reqzap asks whether to use the saved one or choose another name. An import into an existing collection can keep what is there or replace it.
- **No forgotten empty collections.** When you delete the last request in a collection, Reqzap asks whether to keep the collection or delete it too. It also asks at the start, if the requests were removed in the folder.

### Changed

- **A new look.** The request and its answer share one calm surface, with finer lines, smaller controls and real icons. The wine, blush, ember and citron colors stay, and now mark what matters: the main button, the result and each method.
- HTTP and the official modules have symbols you can recognize, such as a globe, a plug and a terminal. Modules from elsewhere keep their mosaic.
- The top of a request shows its collection, folder and name, and whether it has changes you haven't saved.
- An answer's timing has its own tab.
- Live messages are a compact list with arrows for sent and received, instead of chat bubbles.
- **Errors you can act on.** An error says in plain words what went wrong and what to check, with the technical text one click away. For a variable without a value, a button takes you straight to it.
- **Important notices stand out.** When a password or token is left out of a saved file, a bright notice above the request says so and stays until you close it. Its button makes a secret variable from the value and puts it in the header for you. Other notices appear in the corner.
- The buttons for choosing a file say what happens with it: "Import from file" for requests, and "Install from file" for modules.
- The button for a collection's variables says "Variables" instead of showing two braces.
- A secret variable that is still empty stops the request when an address or header needs it, instead of being sent empty.
- **Modules are ready to pick.** The Modules screen now starts with Reqzap's own repository, `sixeffs/reqzap`. You can enter another repository, which the app remembers, and go back to the default with one click.
- Modules from any other repository are always marked as not reviewed.

### Fixed

- On Windows, the app's web view could remember text you had typed, such as an address or a message, and suggest it later. That is now turned off.
- On Windows, "Delete the application data" could leave some files behind if the app had only just closed. The uninstaller now waits for them.
- The Modules screen could have a second scroll bar that moved the whole window up and left an empty area below it.
- After you removed a module and installed it again, the last request and its answer were still on its screen. Removing a module now clears its screen, and asks first if the request there isn't saved. Saved requests stay.
- Live connections could blank the whole window on systems with a recent Chromium-based web view, such as Windows.
- The macOS app wasn't sealed properly, so a Mac could call a downloaded copy damaged and refuse to open it.

### Known limits

- Saved secrets are protected by your computer account. Another program running under that account could read them. On Linux, saving them needs a password store such as GNOME Keyring or KWallet.
- Modules can only be downloaded from a public repository.
- This is still an early prototype. The main features were tried through the app window on Linux and Windows. On macOS, only starting the app was tried.
- The installers aren't signed by a registered developer, so Windows and macOS may warn you.
- The macOS version is for Apple silicon Macs only.
- On Linux, Reqzap needs a 64-bit Intel or AMD system with glibc 2.35 or newer and WebKitGTK 4.1. That leaves out Debian 11, Ubuntu 20.04 and Alpine, for example. It doesn't update itself.
- The other limits of 0.1.0 still apply.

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
