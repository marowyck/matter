# Matter

A desktop program that shows how your files are connected. It reads the folders you choose, extracts text and metadata, and explains every connection it finds: which file links to which, which are exact copies, which share the same vocabulary.

Your files are never moved, renamed or changed. There is no account, no cloud, no telemetry and no AI. The program makes no network requests.

![The Terrain graph with the sample environment](docs/images/explore.png)

## What it does

- **Explore:** a map of files as terrain, where well connected areas rise. Hierarchy and radial layouts, filters, focus and expansion.
- **Connections with reasons:** each one shows its evidence and strength. Confirm it, reject it, change its type or add your own.
- **Search:** names, contents, tags and spaces from `Ctrl+K`. Supports `type:pdf`, `modified:last-30-days`, `content:postgresql`, `size:>5mb`, `tag:`, `space:`, `related:` and `-word`.
- **Spaces:** groups of files from any folder. The files stay where they are.
- **Collections:** filled by hand or by rules, such as PDFs modified this month.
- **Timeline:** what was created, modified, moved or connected, by day, week or month.
- **Backups** of the index each day, with restore.

Text is read from PDF, DOCX, XLSX, PPTX, RTF, HTML, Markdown, CSV, plain text and source code. Images show their dimensions and ZIP files their contents. Other formats appear with name, size, dates and hash.

## Install

Windows 10 or 11. Build the installer with the steps below; it installs for the current user and needs no administrator. The installer is not signed, so Windows shows a warning before running it.

To look around without adding your own files, choose **Try the sample** at the first start. It uses invented files in a separate database.

## Build

Needs Node 22 or newer, pnpm 10, Rust stable and the Visual Studio C++ build tools.

```
pnpm install
pnpm tauri dev      # run while developing
pnpm tauri build    # installer in target/release/bundle/nsis
```

## Checks

```
pnpm typecheck
pnpm test
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p matter-core
pnpm tauri build --debug --no-bundle && node e2e/milestone.mjs
```

The last one drives the real program: it indexes a temporary folder, follows changes, restarts, restores a backup and confirms that no file was touched.

## Measured

One machine: Windows 10, 6 threads, NVMe disk, 16 GB of memory. `crates/matter-core/examples/scale.rs` generated the files and measured the engine at full speed.

| 50,200 small generated files (63 MB of text) | |
|---|---|
| Scan, read and connect, first time | 4 min 46 s |
| Connections found | 345,708 |
| Peak memory of the engine | 149 MB |
| Size of the index | 404 MB |
| Search | 6 to 60 ms |
| Map of the strongest files | 190 ms |

With that index, a debug build of the program showed its first screen in 2.4 s, and the map moved at 60 frames per second (`e2e/large.mjs`).

Generated text shares more vocabulary than real files do, so real folders have fewer connections and a smaller index. Large documents take longer to read. The default pace rests between files and takes longer than full speed.

## Limits

- Windows only. The engine is separate from the window, but watching and file identity use Windows interfaces.
- Scanned PDFs have no text to read.
- Old `.doc`, `.xls` and `.ppt` files are listed without their text.
- Text is read from files up to 64 MB.
- There is no automatic update.

## More

- [Architecture](docs/architecture.md)
- [Plugins, design notes](docs/plugins.md)

Apache-2.0
