<div align="center">

<img src="docs/images/icon.png" width="96" alt="">

# Matter

**See how your files are connected, and why.**

A local-first desktop program for Windows. It reads the folders you choose and maps what links to what.

<a href="https://github.com/marowyck/matter/actions/workflows/ci.yml"><img alt="CI status" src="https://github.com/marowyck/matter/actions/workflows/ci.yml/badge.svg?branch=main"></a> <img alt="Version 0.1.0" src="https://img.shields.io/badge/version-0.1.0-2f8f6b?style=flat-square&labelColor=26332f"> <img alt="Windows 10 and 11" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-2f8f6b?style=flat-square&labelColor=26332f"> <a href="LICENSE"><img alt="License Apache 2.0" src="https://img.shields.io/badge/license-Apache--2.0-2f8f6b?style=flat-square&labelColor=26332f"></a>

<img alt="Works offline" src="https://img.shields.io/badge/network-none-2f8f6b?style=flat-square&labelColor=26332f"> <img alt="No telemetry" src="https://img.shields.io/badge/telemetry-none-2f8f6b?style=flat-square&labelColor=26332f"> <img alt="No AI" src="https://img.shields.io/badge/AI-none-2f8f6b?style=flat-square&labelColor=26332f"> <img alt="Files are only read" src="https://img.shields.io/badge/your%20files-read--only-2f8f6b?style=flat-square&labelColor=26332f">

[Features](#features) · [Install](#install) · [Search](#search) · [How it works](#how-it-connects-files) · [Privacy](#privacy) · [Performance](#performance) · [Build](#build)

</div>

![Explore: the map of the sample files, with one note selected and its connections listed on the right](docs/images/explore.png)

The note selected above has an exact copy in another folder, is linked from a README and is mentioned in a meeting review. Matter found each of these by reading the files, and says so beside every connection.

- **Your files stay as they are.** Matter never moves, renames or changes them.
- **Everything stays on your computer.** No account, no cloud, no telemetry.
- **No AI.** Connections come from fixed rules, and you can read the evidence for each one.

## Features

| Feature | What it does |
|---|---|
| **Explore** | Walk the map. Well connected areas rise like terrain. Expand a file, focus on it, filter by type or strength, or switch to a hierarchy or radial layout. |
| **Correct** | Confirm a connection, reject it, change its type or add your own. A rejected connection does not come back. |
| **Spaces** | Group files from different folders around one subject. |
| **Collections** | Fill them by hand, or with rules such as "PDFs modified this month". |
| **Timeline** | See what was created, modified, moved or connected, by day, week or month. |
| **Backups** | The index is saved once a day, the last seven are kept, and any of them can be restored. |

<table>
<tr>
<td width="50%"><img src="docs/images/overview.png" alt="Overview: projects and folders sized by their files, with recent activity"></td>
<td width="50%"><img src="docs/images/timeline.png" alt="Timeline: a month of created and modified files"></td>
</tr>
<tr>
<td align="center">Overview</td>
<td align="center">Timeline</td>
</tr>
</table>

All pictures show the sample that comes with the program. Its files are invented.

## Install

There is no download yet: [build the installer](#build) and run it. It needs Windows 10 or 11, installs for your user only and does not ask for an administrator. It is not signed, so Windows shows a warning first.

At the first start, add a folder of yours or choose **Try the sample** to look around. The sample has its own database, apart from your files.

## Search

`Ctrl+K` searches names, contents and tags from anywhere.

![Search for "pool": matches in names first, then inside files, with the words highlighted](docs/images/search.png)

Combine words and filters. Everything you type must match.

| Type | To find |
|---|---|
| `postgres "connection pool"` | A word and a phrase |
| `type:pdf,docx` | Files with these extensions |
| `modified:last-30-days` | Also `today`, `this-week`, `2026-12` or `2026-12-27` |
| `size:>5mb` | Larger files, or smaller with `<` |
| `content:invoice` | Only inside files |
| `name:report` | Only in names |
| `tag:urgent` `space:Thesis` | Files you organized |
| `project:atlas-web` | Files of a project or repository |
| `related:budget-2027.csv` | Files connected to this one |
| `-draft` `-type:zip` | Leave these out |

<details>
<summary><b>Keyboard</b></summary>

<br>

| Keys | Action |
|---|---|
| `Ctrl+K` | Search |
| `Ctrl+1` to `Ctrl+8` | Go to a section |
| `Ctrl+B` | Show or hide section names |
| `Ctrl+I` | Show or hide the details panel |
| Arrows | Move between files, in lists and on the map |
| `Enter` | Open the file in a list, expand it on the map |
| `+` `-` `0` | Zoom the map, or fit it to the window |

</details>

## How it connects files

| Evidence | Weight |
|---|---|
| Identical contents | 1.00 |
| Imported by code | 0.95 |
| Same repository | 0.90 |
| Linked in a document | 0.90 |
| Same project | 0.85 |
| Mentioned by file name | 0.75 |
| Named like a version, such as `report v2` | 0.70 |
| Shared vocabulary | 0.65 |
| Same address, link or code | 0.50 |
| Similar names | 0.40 |
| Same folder | 0.40 |
| Modified together | 0.15 |

Several pieces of evidence make a connection stronger. Being modified together only adds to other evidence and never connects two files alone. You can change every weight in Settings.

### What it reads

| Files | Read |
|---|---|
| PDF, DOCX, XLSX, PPTX, RTF, HTML, Markdown, CSV, plain text, source code | Text |
| Images | Dimensions |
| ZIP | Names of the files inside |
| Everything else | Name, size, dates and hash |

## Privacy

- Matter makes no network requests, and the window has no permission to make them.
- It only reads folders you add. Symbolic links and junctions are not followed.
- OneDrive files that exist only in the cloud are not read, because reading would download them.
- Documents are read in a separate process with limits on time and memory, so a damaged file cannot take the program down.
- Programs and scripts ask for confirmation before they open.

The index and its backups are in `%LOCALAPPDATA%\dev.marowyck.matter`. They hold the text of your files and are not encrypted.

## Performance

One machine: Windows 10, 6 threads, NVMe disk, 16 GB of memory. `crates/matter-core/examples/scale.rs` generated the files and measured the engine at full speed.

| 50,200 small generated files (63 MB of text) | Result |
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

- Windows only.
- Scanned PDFs have no text to read.
- Old `.doc`, `.xls` and `.ppt` files are listed without their text.
- Text is read from files up to 64 MB, and the first 2 MB of text in each.
- No automatic update.

## Build

You need Node 22 or newer, pnpm 10, Rust stable and the Visual Studio C++ build tools.

```sh
pnpm install
pnpm tauri dev      # run while developing
pnpm tauri build    # installer in target/release/bundle/nsis
```

<details>
<summary><b>Checks</b></summary>

<br>

```sh
pnpm typecheck
pnpm test
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p matter-core
pnpm tauri build --debug --no-bundle
node e2e/milestone.mjs
```

The last one drives the real program: it indexes a temporary folder, follows changes, restarts, restores a backup and confirms that no file was touched.

</details>

## Built with

<img alt="Tauri 2" src="https://img.shields.io/badge/Tauri%202-24C8DB?style=flat-square&labelColor=26332f&logo=tauri&logoColor=white"> <img alt="Rust" src="https://img.shields.io/badge/Rust-B7410E?style=flat-square&labelColor=26332f&logo=rust&logoColor=white"> <img alt="React 19" src="https://img.shields.io/badge/React%2019-087EA4?style=flat-square&labelColor=26332f&logo=react&logoColor=white"> <img alt="TypeScript 6" src="https://img.shields.io/badge/TypeScript%206-3178C6?style=flat-square&labelColor=26332f&logo=typescript&logoColor=white"> <img alt="SQLite" src="https://img.shields.io/badge/SQLite-003B57?style=flat-square&labelColor=26332f&logo=sqlite&logoColor=white"> <img alt="Vite 8" src="https://img.shields.io/badge/Vite%208-646CFF?style=flat-square&labelColor=26332f&logo=vite&logoColor=white">

The [architecture](docs/architecture.md) explains how the parts fit, and the [plugin notes](docs/plugins.md) describe an idea that is not built yet.

## License

[Apache-2.0](LICENSE)
