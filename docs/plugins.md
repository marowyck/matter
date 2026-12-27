# Plugins: design notes

Nothing here is implemented. This records the intended shape, so the engine does not grow in a way that prevents it.

## What a plugin may add

- **Reader:** turns a file format into text and metadata.
- **Strategy:** adds evidence between objects.

Interface extensions are out of scope. They would need the window to run code that Matter did not ship.

## Shape

The reader boundary already exists: `crates/matter-core/src/extract.rs` sends one request line to a separate process and receives one answer line. A plugin would be a program that speaks the same protocol, described by a manifest:

```json
{ "id": "epub", "name": "EPUB", "protocol": 1, "kind": "reader", "extensions": ["epub"], "run": "epub-reader.exe" }
```

It would run under the same time and memory limits and be replaced when it fails.

A strategy would receive terms and metadata of an object and of candidates that the engine picked, and answer with evidence: a sentence and a weight. The engine keeps combining evidence and honouring what the user decided. A plugin could not write connections by itself.

## Open questions

- A separate process does not stop a program from reading other files or using the network. Limits on time and memory are not a sandbox. Windows AppContainer is the candidate, and it must be solved before any plugin is loaded.
- Installation should be an explicit choice of a local file, with the declared formats shown first.
