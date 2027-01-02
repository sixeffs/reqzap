# Changelog of the modules

Every release of Reqzap's own modules, newest first. They can be newer than the app, whose changes are in
[its own changelog](../CHANGELOG.md). Up to 0.1.0, changes to the modules are listed there too.

- **New**: things you couldn't do before
- **Changed**: things that work differently now
- **Fixed**: problems that are gone
- **Removed**: things that are no longer there
- **Known limits**: what to watch out for in that version

## Unreleased

## 0.2.0 - 2027-01-02

An update for all seven modules. The app stays at 0.2.0.

### New

- **gRPC: no .proto file needed for many servers.** Leave "Proto files" empty, and the module asks the server to describe its methods. The server has to support this, which gRPC calls reflection.
- **gRPC: send a stream of messages.** Write them as a JSON list, for methods that take a stream or work both ways.
- **gRPC: several .proto files.** Paste them below each other, with a line such as `// file: money.proto` above each one. They can import each other.
- **Live events: send a body.** Fill in "Body" and the request goes out as POST, which many AI services need before they stream an answer.
- **WebSocket: messages on connecting.** What you write under "On connect" is saved with the request and sent as soon as the connection is open. A line with only `---` separates several messages.
- **GraphQL: operation name.** Choose which one to run when your text holds several queries.
- **Import from Postman: OAuth 2 tokens.** A token saved in the collection comes along as a header, or in the address if Postman had it there.
- **Import from Postman: a warning about automatic values.** Postman fills in values such as `{{$guid}}` by itself, and Reqzap doesn't. The import now lists the requests that use them.
- **Import from cURL:** `--oauth2-bearer` becomes an `Authorization` header.

### Changed

- gRPC: the "Proto file" tab is now called "Proto files".
- gRPC: when a stream ends with an error, you see the error together with the answers that arrived before it.

### Fixed

- Import from cURL: commands with text written as `$'...'` failed or came in wrong. Chrome copies requests like that when they contain a quote, a line break or an exclamation mark.
- Import from cURL: options written together, as in `curl -sX POST`, made the import take the wrong address and method.
- Import from cURL: the value of an option such as `--proxy` or `--cacert` was taken for the address.
- Import from Postman: a request whose address is stored only in parts came in without an address.
- Live events: when the connection broke, an error replaced the events that had already arrived.
- WebSocket: when a message couldn't be sent, an error replaced the list of messages.
- SOAP: a message without an envelope wasn't wrapped if it had the word "Envelope" anywhere in it.
- SOAP: a message without an envelope that started with an XML declaration became invalid.

### Known limits

- gRPC answers appear together when the call ends, also those of a stream. Compressed answers aren't supported.
- Live events doesn't reconnect by itself, and WebSocket can't send binary messages.
- The importers leave out form and file bodies. Postman environments and scripts aren't imported.
- GraphQL subscriptions and WSDL files aren't supported.
