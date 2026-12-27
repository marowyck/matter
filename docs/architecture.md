# Architecture

Matter is one desktop program with two parts and a helper process.

```
src/                 React interface. Shows and asks, decides nothing about files.
  lib/ipc.ts         Every command the interface can call, with types.
  app/store.tsx      View, selection, panels, messages and the data hook.
  graph/             Canvas renderer, layouts and contour lines.
  micrographics/     Small drawings bound to real values.
src-tauri/           Window, commands, session (own index or sample), installer.
crates/matter-core/  The engine. Knows nothing about Tauri and can run without a window.
```

## Indexing

1. **Scan** walks a folder the user chose and records names, sizes, dates and the Windows file identity. A file whose size and date did not change is not read again.
2. **Read** hashes the file (BLAKE3) and extracts its text. Documents are parsed in a separate process with limits on time and memory. A damaged file can only take that process down, and it is replaced.
3. **Connect** compares the file with others and stores the connections with their evidence.
4. **Watch** receives changes from Windows and queues only what changed. A complete scan at start covers what happened while Matter was closed.

The queue lives in the database, so work that was interrupted continues at the next start.

A file that moves or is renamed keeps its identity, and with it its tags, spaces and connections.

## Connections

Each strategy adds evidence with a weight from 0 to 1. Evidence for the same pair and type combines as `1 - (1-a)(1-b)...`.

| Evidence | Becomes |
|---|---|
| Enclosing repository, project or folder | `belongs_to` |
| Imports, links, file names in the text | `references` |
| Same hash | `duplicate_of` |
| Names such as `report v2.md` beside `report.md` | `derived_from` |
| Vocabulary (TF-IDF), shared addresses or codes, similar names | `similar_to` |
| Modified within ten minutes | Added to a pair that already has other evidence, never alone |

Repositories, projects and folders are objects of their own. Files connect to them and not to every sibling, so the number of connections grows with the number of files.

Candidates for comparison come from the inverted index of terms. No step compares all pairs.

A connection that the user rejects is remembered and does not come back. One that the user adds is never removed by the engine.

## Database

SQLite with WAL, one writer and a pool of read-only connections. Migrations are numbered files in `crates/matter-core/migrations` and run once, in order. A database from a newer version is refused instead of being damaged.

SQLite plans without statistics here, so queries that start from one object write `+type`. Without the plus it walks every connection of that type.

A backup is made each day, and the last seven are kept. If the database is damaged at start, Matter moves it aside and restores the newest healthy backup.

## Safety

- The interface sends object ids, never paths. The engine resolves the id, follows the real path and checks that it is inside a folder the user added.
- Folders are only added through the Windows folder dialog.
- Files are opened for reading. Nothing in the engine writes, moves or deletes inside an indexed folder.
- Links and junctions are not followed.
- Files that exist only in the cloud are listed but not read, since reading would download them.
- Programs and scripts open only after a confirmation.
- The content policy blocks every address outside the program. There is no telemetry and no update check.

## Sample environment

It writes invented files to Matter's own data folder and indexes them into a second database. The banner stays visible while it is open.
