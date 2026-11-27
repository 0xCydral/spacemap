# spacemap

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark) and (max-width: 600px)" srcset="docs/assets/banner-mobile-dark.svg">
  <source media="(max-width: 600px)" srcset="docs/assets/banner-mobile.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/banner-dark.svg">
  <img src="docs/assets/banner.svg" alt="Illustrative spacemap banner with nested allocated blocks" width="1600" style="width:100%;max-width:1600px;height:auto">
</picture></p>

**Alpha:** a parallel disk-usage mapper that shows where allocated space goes.

spacemap scans folders in parallel and prints a size-ranked tree plus the largest files. It reports allocated disk blocks rather than apparent file lengths. It can also run as a local MCP server over standard input and output.

<p align="center"><a href="docs/assets/demo.gif"><picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/demo-poster.png">
  <img src="docs/assets/demo.gif" alt="Animated disk map of a real spacemap scan: 36.4 MiB in 213 files, nested allocation bars for target, release, deps, build and .fingerprint, and the five largest files led by libserde_core at 5.3 MiB" width="1040">
</picture></a></p>

Recorded from a real run of `target/release/spacemap -d 3 -w 4 -n 5 .` on 2026-11-25: 213 files, 36.4 MiB, almost all of it Cargo build output under `target/release`. The animation replays that captured stdout from `scripts/demo_transcript.json` and runs no product code when rendered. Live results can change with the folder's contents and your filesystem. Rebuild with `python3 scripts/render_demo.py` (needs Pillow); `--check` verifies the GIF.

**Outcome:** the scan found 36.4 MiB in 213 files, led by `libserde_core` at 5.3 MiB. [Open the full-size demo](docs/assets/demo.gif). [Read the text equivalent](#text-equivalent). [See known limits](#known-limits).

<details>
<summary>Text equivalent</summary>

```text
$ target/release/spacemap -d 3 -w 4 -n 5 .

== .  36.4 MiB in 213 files, 0.0s, 0 unreadable (run with sudo to include them) ==

  36.4 MiB  ████████████████████  100.0%  .
  36.0 MiB  ████████████████████   99.1%  └─ target
  36.0 MiB  ████████████████████  100.0%     └─ release
  31.4 MiB  █████████████████···   87.1%        ├─ deps
   3.5 MiB  ██··················    9.7%        ├─ build
 464.0 KiB  ····················    1.3%        └─ .fingerprint

Biggest files:
   5.3 MiB  ./target/release/deps/libserde_core-f058e0d710a9cb87.rlib
   5.2 MiB  ./target/release/deps/libserde_core-f058e0d710a9cb87.rmeta
   4.4 MiB  ./target/release/deps/librayon-a4a6a914e9b66868.rlib
   4.4 MiB  ./target/release/deps/librayon-a4a6a914e9b66868.rmeta
   2.0 MiB  ./target/release/deps/libserde_json-cff28b6eee6396fc.rlib
```

</details>

## Features

- Tree output with sizes, parent percentages, and compact bars.
- Largest-file listing with configurable depth, width, and result count.
- Allocated-size accounting from filesystem block metadata.
- One-filesystem scans that skip other mounted filesystems.
- Hard-link deduplication by device and inode within each scan root.
- Symlink accounting without following directory links.
- Minimal newline-delimited JSON-RPC 2.0 MCP stdio server.

## Requirements

- A current stable Rust toolchain, including Cargo, to build from source.
- Linux, macOS, or another Unix-like system.
- Read permission for every folder you want to include.

Windows is not supported yet. The scanner relies on Unix filesystem metadata for allocated blocks, device IDs, inodes, and link counts.

## Install

From this source directory:

```sh
cargo install --path . --locked
```

This installs `spacemap` into Cargo's binary directory. Make sure that directory is on your `PATH`.

To build without installing:

```sh
cargo build --release
./target/release/spacemap --help
```

## CLI

```text
spacemap [-d DEPTH] [-w CHILDREN] [-n TOPFILES] [PATH...]
spacemap mcp
spacemap --help
```

| Flag | Default | Meaning |
| --- | ---: | --- |
| `-d`, `--depth` | 3 | Tree levels below the root. |
| `-w`, `--width` | 8 | Children shown per folder. |
| `-n`, `--files` | 20 | Largest files listed. |
| `-h`, `--help` | | Show usage. |

With no `PATH`, spacemap scans only the current directory (`.`). This is intentional: there is no machine-wide default. Pass one or more explicit folders to scan elsewhere. Relative and absolute paths are accepted.

```sh
# Scan only the current directory.
spacemap

# Scan an explicit folder.
spacemap ./Documents

# Scan several folders with a deeper, wider tree.
spacemap -d 5 -w 12 -n 50 ./Documents ./Downloads

# Inspect a mounted filesystem explicitly.
spacemap /mnt/archive
```

A scan stays on the filesystem of each supplied root. To inspect another mount, pass that mount as its own root.

### Reading the report

Each root has a summary with allocated size, counted non-directory entries, elapsed time, and unreadable-entry count. The tree then shows each folder's share of its parent. Folders under 1% of their parent are hidden from display but remain in totals. Only the largest 50 children per folder are retained, so a width above 50 has no effect.

## MCP stdio mode

Start the server with:

```sh
spacemap mcp
```

The process reads one JSON-RPC 2.0 request per input line. Requests with an `id` receive one JSON-RPC response per output line; notifications receive no response. It supports:

- `initialize`
- `ping`
- `tools/list`
- `tools/call` for the `disk_usage` tool

Example tool request:

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"disk_usage","arguments":{"paths":["."],"depth":3,"width":8,"top_files":20}}}
```

All tool arguments are optional. Omitting `paths`, or supplying an empty array, scans the server's current directory. Pass explicit paths to change the scan target.

To register the server in an MCP client, add a local stdio server whose executable is `spacemap` and whose only argument is `mcp`. A common configuration shape is:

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

Configuration syntax varies by client. If `spacemap` is not on the client's `PATH`, use the installed binary's absolute path. The mode is local-only and has no authentication or network transport.

## Configuration

spacemap has no configuration file, environment file, or persistent state. CLI flags and MCP tool arguments control each run.

## Development

```sh
cargo fmt --check
cargo clippy -- -D warnings
cargo test
cargo build --release
```

The scanner uses a Rayon pool for directory traversal. The CLI and MCP server share the same reporting code.

## Tests

```sh
cargo test
```

Tests cover report formatting, scan totals, largest-file selection, filesystem boundaries, hard-link deduplication, symlink handling, the current-directory default in CLI and MCP modes, and the MCP tool description.

## Known limits

- This is alpha software. Output and MCP schemas may change before 1.0.
- Directory-read and metadata failures are counted as unreadable. Concurrent file changes can make counts approximate; results are not a transactional snapshot.
- Allocated size can differ from logical file size, especially for sparse, compressed, encrypted, or copy-on-write files.
- Directory metadata is included for child folders. The scan root's own directory blocks are not added.
- Symlinks are measured as links and are not followed. They are not listed as regular files.
- Hard links are counted once per root. Separate or overlapping roots can count the same file more than once.
- Mounted filesystems inside a root are skipped. Pass a mount point separately to scan it.
- The MCP implementation is intentionally minimal and should be tested with the target client before relying on it.

## License

MIT. See [LICENSE](LICENSE).
