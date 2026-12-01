<div align="center">

<h1><picture>
  <source media="(prefers-color-scheme: dark) and (max-width: 600px)" srcset="docs/assets/banner-mobile-dark.svg">
  <source media="(max-width: 600px)" srcset="docs/assets/banner-mobile.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/banner-dark.svg">
  <img src="docs/assets/banner.svg" alt="Illustrative spacemap banner with nested allocated blocks" width="1600" style="width:100%;max-width:1600px;height:auto">
</picture></h1>

**Where your disk space went: a parallel scan that ranks folders and files by allocated size, in your terminal or from an AI agent.**

<a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue?style=for-the-badge" alt="License MIT"></a>
<img src="https://img.shields.io/badge/Rust-1.88%2B-DEA584?style=for-the-badge&logo=rust&logoColor=white" alt="Rust 1.88 or newer">
<img src="https://img.shields.io/badge/Platform-Linux%20%7C%20macOS-FCC624?style=for-the-badge" alt="Platform: Linux and macOS, both run in CI">
<a href="https://github.com/0xCydral/spacemap/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/0xCydral/spacemap/ci.yml?style=for-the-badge&label=CI" alt="CI status"></a>
<img src="https://img.shields.io/badge/version-1.0.0-blue?style=for-the-badge" alt="Version 1.0.0">

</div>

**Users:** [What this is](#what-this-is) · [Status](#status) · [How it works](#how-it-works) · [What you need](#what-you-need) · [Install](#install) · [Run it](#run-it) · [Interactive mode](#interactive-mode) · [Use it from an AI agent (MCP)](#use-it-from-an-ai-agent-mcp) · [Troubleshooting and FAQ](#troubleshooting-and-faq) · [Contributing](#contributing) · [Legal](#legal)

**Developers:** [For developers](#for-developers)

### Trusted by

[![M8ven Score](https://m8ven.ai/badge/mcp/0xcydral-spacemap-9syfxz)](https://m8ven.ai/mcp/0xcydral-spacemap-9syfxz?s=readme)


## What this is

You point spacemap at one or more folders. It scans them in parallel and prints a size-ranked tree plus the largest files. Each folder shows its share of its parent, so the biggest consumers are at the top of every level.

It reports allocated disk blocks, the space a file really takes on disk, and not the length a file claims to have. Sparse files, compressed files and files that share blocks read differently under the two measures. spacemap stays on one filesystem per folder you pass and counts a hard-linked file once.

Three ways to read the result: the text tree, an interactive browser (`--tui`), and a local MCP server (`spacemap mcp`) that lets an AI agent ask the same question over standard input and output.

<p align="center"><a href="docs/assets/demo.gif"><picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/demo-poster.png">
  <img src="docs/assets/demo.gif" alt="Terminal recording of spacemap scanning a checkout of the ratatui repository: the coloured size tree, then the interactive browser opening ratatui-widgets and its src folder, with size bars, file counts and the five largest files" width="1040">
</picture></a></p>

The recording runs `spacemap -d 2 -n 5 ratatui`, then `spacemap --tui ratatui`, against a public checkout of [ratatui](https://github.com/ratatui/ratatui). It is a [vhs](https://github.com/charmbracelet/vhs) recording of the real binary, made with `vhs docs/demo.tape`. Nothing in it is scripted output. Your sizes will differ, because they depend on your files and your filesystem.

## Status

Version 1.0.0. The scanner, the text tree and the browser run end to end and have tests. The MCP server is deliberately small. Windows is not supported.

| Area | State |
|---|---|
| Text tree | Works. Covered by unit tests and CLI tests. |
| Interactive browser (`--tui`) | Works. Navigation and rendering have tests. |
| MCP stdio server | Minimal. One tool, no authentication. Try it with your client before you rely on it. |
| Platforms | Linux and macOS. CI builds and tests both on every push. Windows is not supported. |

## How it works

<p align="center"><img src="docs/how-it-works.svg" alt="Flow diagram: paths go through a parallel rayon walk, allocated disk blocks are counted instead of apparent length, and the result is a size-ranked tree shown as a text tree, an interactive browser or an MCP stdio reply." width="880"></p>

1. **Walk in parallel.** spacemap reads one folder, then scans its subfolders on a [rayon](https://github.com/rayon-rs/rayon) thread pool.
2. **Count allocated space.** Each entry adds its block count times 512 bytes. A hard-linked file counts once per scan root, other filesystems are skipped, and symlinks are measured as links and never followed.
3. **Build the tree.** Subfolders sort biggest first and the largest 50 per folder stay. Totals still include every entry. Each folder also remembers its five largest files.
4. **Show it.** The text tree and the MCP server print the same report. The browser reads the tree directly.

## What you need

| | |
|---|---|
| **OS** | Linux or macOS. CI tests both, on Ubuntu and on macOS. Other Unix-like systems use the same Unix metadata calls, but CI does not run them. |
| **Toolchain** | A current stable Rust toolchain with Cargo, to build from source. The browser dependency, ratatui 0.30, declares Rust 1.88 as its minimum. |
| **Permissions** | Read access to every folder you want counted. Unreadable entries are counted and reported, not hidden. |
| **Terminal** | Needed for `--tui` only. The text tree and the MCP server work without one. |
| **Disk** | None. There is no configuration file, environment file or saved state. |

## Install

There is no release yet. Build from a source checkout:

```sh
cargo install --path . --locked
```

This puts `spacemap` in Cargo's binary directory. Make sure that directory is on your `PATH`.

To build without installing:

```sh
cargo build --release
./target/release/spacemap --help
```

## Run it

```text
spacemap [-d DEPTH] [-w CHILDREN] [-n TOPFILES] [PATH...]
spacemap --tui [PATH]
spacemap mcp
spacemap --help
```

```sh
# Scan the current directory.
spacemap

# Scan an explicit folder.
spacemap ./Documents

# Scan several folders with a deeper, wider tree and 50 listed files.
spacemap -d 5 -w 12 -n 50 ./Documents ./Downloads

# Inspect a mounted filesystem. Each mount is its own root.
spacemap /mnt/archive
```

With no `PATH`, spacemap scans only the current directory (`.`). There is no machine-wide default on purpose. Relative and absolute paths both work.

| Flag | Default | Meaning |
|---|---:|---|
| `-d`, `--depth` | 3 | Tree levels below the root. |
| `-w`, `--width` | 8 | Children shown per folder. |
| `-n`, `--files` | 20 | Largest files listed. |
| `-i`, `--tui` | | Interactive browser for one `PATH` (default `.`). |
| `-h`, `--help` | | Show usage. |

### Reading the report

Each root gets a summary line: its allocated size, the number of non-directory entries counted, the elapsed time and the number of unreadable entries. The tree below it shows each folder's size, a 20-cell bar, its share of its parent and its name. In a terminal, a bar turns yellow when a folder holds half or more of its parent.

Folders under 1% of their parent are hidden from the display but stay in the totals. Only the 50 largest children per folder are kept, so a width above 50 has no effect. After the tree comes the `Biggest files:` list.

## Interactive mode

`spacemap --tui [PATH]` (or `-i`) opens a read-only browser. It scans first, with a progress screen, then shows one folder at a time: its path, total size and file count, a row per subfolder with a size bar, its share of the parent and its file count, and the five largest files in the folder. Files that sit directly in the folder appear as one `(files in this folder)` row.

| Key | Action |
|---|---|
| `j`, `↓` | Move down |
| `k`, `↑` | Move up |
| `Enter`, `l`, `→` | Open the selected folder |
| `h`, `←`, `Backspace` | Go up one level |
| `g`, `Home` | Jump to the top |
| `G`, `End` | Jump to the bottom |
| `q`, `Esc`, `Ctrl+C` | Quit |

While the scan runs, `q` or `Esc` cancels it. The browser takes one `PATH`, `.` by default, and ignores `-d`, `-w` and `-n`.

## Use it from an AI agent (MCP)

`spacemap mcp` starts a local [Model Context Protocol](https://modelcontextprotocol.io) server on standard input and output. It reads one JSON-RPC 2.0 request per line and writes one response per line. A request with no `id` is a notification and gets no reply. It supports `initialize`, `ping`, `tools/list` and `tools/call` for one tool, `disk_usage`.

Register it in an MCP client as a local stdio server whose command is `spacemap` and whose only argument is `mcp`. The usual configuration shape is:

```json
{
  "mcpServers": {
    "spacemap": {
      "command": "spacemap",
      "args": ["mcp"]
    }
  }
}
```

Syntax differs between clients. If `spacemap` is not on the client's `PATH`, use the absolute path of the binary.

`disk_usage` takes four optional arguments:

| Argument | Type | Default | Meaning |
|---|---|---:|---|
| `paths` | array of strings | the server's current directory | Folders to scan. An empty array means the same default. |
| `depth` | integer | 3 | Tree levels below each root. |
| `width` | integer | 8 | Children shown per folder. |
| `top_files` | integer | 20 | Largest files listed. |

A tool call looks like this:

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"disk_usage","arguments":{"paths":["."],"depth":3,"width":8,"top_files":20}}}
```

The reply carries the same text report as the CLI, in `result.content[0].text`, without colour. An unknown method or tool returns the JSON-RPC error `-32601`. A line that is not valid JSON is ignored. The server has no authentication and no network transport, so only the process that launches it can talk to it.

## Troubleshooting and FAQ

> [!TIP]
> When a size looks wrong, run `spacemap PATH` and `du -sx PATH` and compare the two. The [wrong size form](https://github.com/0xCydral/spacemap/issues/new?template=wrong-size.yml) asks for both.

<details>
<summary><b>The summary says <code>unreadable</code> and suggests <code>sudo</code>.</b></summary>

spacemap could not list a folder or read an entry's metadata, usually because of permissions, and it counted the failure. The hint `(run with sudo to include them)` appears only when that count is above zero. The count is folders and entries, not files. Those entries are missing from the totals. Run the scan with enough rights to read them, or accept the gap.

</details>

<details>
<summary><b>The sizes differ from <code>du --apparent-size</code>.</b></summary>

They should. `--apparent-size` adds up file lengths, and spacemap adds up allocated blocks. Plain GNU `du` also reports allocated blocks, so compare with `du -sx PATH`, where `-x` keeps `du` on one filesystem as spacemap does. Small differences remain: spacemap does not add the scan root's own directory blocks, and it counts a hard-linked file once per root.

</details>

<details>
<summary><b>There are no colours, or the output is plain text.</b></summary>

The text tree is coloured only when standard output is a terminal, `TERM` is not `dumb` and `NO_COLOR` is unset or empty. Piped or redirected output is always plain. A non-empty `NO_COLOR` also turns off colour in `--tui`, while bold and dim text stay. The MCP reply is never coloured.

</details>

<details>
<summary><b>My terminal looks broken after <code>--tui</code>.</b></summary>

The browser restores the terminal when you quit, when it hits an error and when it panics. If a hard kill left the terminal in raw mode anyway, run `reset`.

</details>

<details>
<summary><b>It prints <code>skip X: cannot read (not mounted?)</code> or <code>--tui takes exactly one PATH</code>.</b></summary>

Every argument that is not a known flag is read as a path, so a mistyped flag shows up as a skipped path. spacemap has no version flag, and asking for one gives the same message. `--tui` accepts one path, `.` by default, and exits with code 2 when it gets several. A flag that needs a number, such as `-d`, exits with code 2 and `needs a number` when the value is missing or not a number.

</details>

<details>
<summary><b>A folder I expect is missing from the tree.</b></summary>

The tree hides folders under 1% of their parent, shows only `-w` children per folder and keeps at most 50. Hidden folders still count toward every total. Raise `-d` and `-w`, or open the folder in `--tui`, which does not hide small folders.

</details>

<details>
<summary><b>Another drive does not show up under <code>/</code>.</b></summary>

A scan stays on the filesystem of each root you pass and skips mounted filesystems inside it. Pass the mount point as its own root.

</details>

<details>
<summary><b>The same file seems to be counted twice.</b></summary>

Hard links are counted once per scan root. Two roots that overlap, or a folder passed twice, are scanned separately and can count the same file in each.

</details>

<details>
<summary><b>What leaves my machine?</b></summary>

Nothing leaves it by spacemap itself. The scan only lists folders and reads file metadata, writes nothing and contains no network code. In MCP mode the report, which includes file paths, goes to the program that launched the server, and that client decides what it sends on.

</details>

## Contributing

The most useful help is a report where a size looks wrong. Use the [wrong size form](https://github.com/0xCydral/spacemap/issues/new?template=wrong-size.yml) for that and the [bug report form](https://github.com/0xCydral/spacemap/issues/new?template=bug-report.yml) for crashes and errors.

For code changes, read [CONTRIBUTING.md](CONTRIBUTING.md). In short: keep a pull request to one change, add a test, run the four CI commands, and use Conventional Commits.

## Legal

spacemap is read-only. It reads folder listings and file metadata, changes nothing on disk and sends nothing over a network. See the [privacy policy](PRIVACY.md).

The demo scans a public checkout of the ratatui repository. spacemap is not affiliated with that project.

spacemap is licensed under the MIT license. See [LICENSE](LICENSE).

---

## For developers

Everything below is reference material: settings, the repository layout, the tests, the demo build and the known limits. Users do not need it.

### Settings

spacemap has no configuration file. Flags and MCP tool arguments control a run, and two environment variables affect colour.

| Setting | Default | Effect |
|---|---|---|
| `-d`, `--depth` | `3` | Tree levels below the root. |
| `-w`, `--width` | `8` | Children shown per folder. |
| `-n`, `--files` | `20` | Largest files listed. |
| `-i`, `--tui` | Off | Interactive browser. Takes one path, `.` by default. |
| `mcp` | Off | Run the MCP stdio server. |
| MCP `paths`, `depth`, `width`, `top_files` | As above | The same controls as tool arguments. |
| `NO_COLOR` | Unset | A non-empty value turns off colour in the text tree and in `--tui`. |
| `TERM` | Set by the terminal | The value `dumb` turns off colour in the text tree. |

### Repository layout

| Path | What it holds |
|---|---|
| `src/main.rs` | Argument parsing and the choice between text tree, browser and MCP. |
| `src/scan.rs` | The parallel walk, allocated-size accounting, hard-link set and filesystem boundary. |
| `src/report.rs` | The text report, the size formatter and the colour rules. |
| `src/tui.rs` | The ratatui browser: rows, navigation, drawing and the scan progress screen. |
| `src/mcp.rs` | The newline-delimited JSON-RPC server and the `disk_usage` tool. |
| `tests/cli.rs` | CLI and MCP tests that run the built binary. |
| `docs/` | The banners, the how-it-works diagram and the demo tape. |
| `.github/` | The CI workflow, the issue forms and the pull request template. |

The CLI and the MCP server share `report()`. The browser walks the scan tree itself and does not go through the text report.

### Tests

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

[CI](.github/workflows/ci.yml) runs those four commands on Ubuntu. The tests cover report formatting, scan totals, largest-file selection, filesystem boundaries, hard-link deduplication, symlink handling, the current-directory default in CLI and MCP modes, the MCP tool description and the browser's rows, keys and rendering.

### Rebuilding the demo

The demo needs [vhs](https://github.com/charmbracelet/vhs). From the repository root:

```sh
cargo build --release
git clone --depth 1 https://github.com/ratatui/ratatui /tmp/spacemap-demo/ratatui
vhs docs/demo.tape
```

`vhs` writes `docs/assets/demo.gif` and the reduced-motion poster `docs/assets/demo-poster.png`. See [`docs/demo.tape`](docs/demo.tape) for the recording settings.

### Known limits

- Treat a change to the output format or the MCP schema as a breaking change for whatever parses it, and pin the version if that matters.
- Directory-read and metadata failures are counted as unreadable. Concurrent file changes make counts approximate, and a result is not a transactional snapshot.
- Allocated size can differ from logical file size, especially for sparse, compressed, encrypted or copy-on-write files.
- Directory metadata is included for child folders. The scan root's own directory blocks are not added.
- Symlinks are measured as links and are not followed. They are not listed as regular files.
- Hard links are counted once per root. Separate or overlapping roots can count the same file more than once.
- Mounted filesystems inside a root are skipped. Pass a mount point separately to scan it.
- The MCP implementation is minimal. Test it with the target client before you rely on it.
- Windows is not supported. The scanner uses Unix metadata for allocated blocks, device IDs, inodes and link counts.

### Credits and licenses

spacemap is MIT licensed. See [LICENSE](LICENSE). It builds on [rayon](https://github.com/rayon-rs/rayon) for the parallel walk, [ratatui](https://github.com/ratatui/ratatui) and [crossterm](https://github.com/crossterm-rs/crossterm) for the browser, and [serde_json](https://github.com/serde-rs/json) for the MCP server. `Cargo.lock` pins their versions.
