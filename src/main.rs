//! spacemap: parallel disk usage map. Shows the biggest folders as a tree and the biggest files.
use rayon::prelude::*;
use serde_json::{json, Value};
use std::cmp::Reverse;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, Write as _};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

struct Node {
    name: String,
    size: u64,
    children: Vec<Node>,
}

struct Ctx {
    dev: u64,
    seen_links: Mutex<HashSet<(u64, u64)>>,
    top_files: Mutex<Vec<(u64, PathBuf)>>,
    top_n: usize,
    files: AtomicU64,
    errors: AtomicU64,
}

impl Ctx {
    fn offer_file(&self, size: u64, path: &Path) {
        let mut top = self.top_files.lock().unwrap();
        if top.len() < self.top_n || top.last().is_some_and(|l| size > l.0) {
            let at = top.partition_point(|(s, _)| *s >= size);
            top.insert(at, (size, path.to_path_buf()));
            top.truncate(self.top_n);
        }
    }
}

fn scan(path: &Path, name: String, ctx: &Ctx) -> Node {
    let mut size = 0;
    let mut subdirs = Vec::new();
    match fs::read_dir(path) {
        Err(_) => {
            ctx.errors.fetch_add(1, Ordering::Relaxed);
        }
        Ok(entries) => {
            for entry in entries.flatten() {
                let Ok(meta) = entry.metadata() else {
                    ctx.errors.fetch_add(1, Ordering::Relaxed);
                    continue;
                };
                // Stay on one filesystem, so / does not count /proc or other drives.
                if meta.dev() != ctx.dev {
                    continue;
                }
                if meta.is_dir() {
                    size += meta.blocks() * 512;
                    subdirs.push(entry.path());
                    continue;
                }
                // Count a hard-linked file once.
                if meta.nlink() > 1
                    && !ctx
                        .seen_links
                        .lock()
                        .unwrap()
                        .insert((meta.dev(), meta.ino()))
                {
                    continue;
                }
                let bytes = meta.blocks() * 512; // real disk usage, not apparent size
                size += bytes;
                ctx.files.fetch_add(1, Ordering::Relaxed);
                if meta.is_file() {
                    ctx.offer_file(bytes, &entry.path());
                }
            }
        }
    }
    let mut children: Vec<Node> = subdirs
        .par_iter()
        .map(|p| {
            scan(
                p,
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                ctx,
            )
        })
        .collect();
    size += children.iter().map(|c| c.size).sum::<u64>();
    children.sort_unstable_by_key(|node| Reverse(node.size));
    children.truncate(50); // only the biggest are ever printed; frees memory early
    Node {
        name,
        size,
        children,
    }
}

fn human(b: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1} {}", UNITS[i])
}

fn bar(frac: f64) -> String {
    let n = (frac * 20.0).round() as usize;
    format!("{}{}", "█".repeat(n), "·".repeat(20 - n))
}

fn write_tree(
    out: &mut String,
    node: &Node,
    parent: u64,
    prefix: &str,
    depth: usize,
    max_depth: usize,
    width: usize,
) {
    let frac = if parent == 0 {
        0.0
    } else {
        node.size as f64 / parent as f64
    };
    let _ = writeln!(
        out,
        "{:>10}  {}  {:>5.1}%  {prefix}{}",
        human(node.size),
        bar(frac),
        frac * 100.0,
        node.name
    );
    if depth >= max_depth {
        return;
    }
    // Show the top `width` children, skipping anything under 1% of this folder.
    let shown: Vec<&Node> = node
        .children
        .iter()
        .take(width)
        .filter(|c| c.size * 100 >= node.size)
        .collect();
    for (i, c) in shown.iter().enumerate() {
        let last = i + 1 == shown.len();
        let child_prefix = format!(
            "{}{}",
            prefix.replace("├─ ", "│  ").replace("└─ ", "   "),
            if last { "└─ " } else { "├─ " }
        );
        write_tree(
            out,
            c,
            node.size,
            &child_prefix,
            depth + 1,
            max_depth,
            width,
        );
    }
}

const DEFAULT_ROOTS: &[&str] = &["."];

/// Scans each root and returns the full text report (tree + biggest files).
fn report(roots: &[PathBuf], depth: usize, width: usize, top_n: usize) -> String {
    let mut out = String::new();
    for root in roots {
        let Ok(meta) = fs::metadata(root) else {
            let _ = writeln!(out, "skip {}: cannot read (not mounted?)", root.display());
            continue;
        };
        let ctx = Ctx {
            dev: meta.dev(),
            seen_links: Mutex::new(HashSet::new()),
            top_files: Mutex::new(Vec::new()),
            top_n,
            files: AtomicU64::new(0),
            errors: AtomicU64::new(0),
        };
        let t = Instant::now();
        let tree = scan(root, root.display().to_string(), &ctx);
        let _ = writeln!(
            out,
            "\n== {}  {} in {} files, {:.1}s, {} unreadable (run with sudo to include them) ==\n",
            root.display(),
            human(tree.size),
            ctx.files.load(Ordering::Relaxed),
            t.elapsed().as_secs_f64(),
            ctx.errors.load(Ordering::Relaxed)
        );
        write_tree(&mut out, &tree, tree.size, "", 0, depth, width);
        let top = ctx.top_files.lock().unwrap();
        if !top.is_empty() {
            out.push_str("\nBiggest files:\n");
        }
        for (s, p) in top.iter() {
            let _ = writeln!(out, "{:>10}  {}", human(*s), p.display());
        }
    }
    out
}

/// Minimal MCP server over stdio (newline-delimited JSON-RPC 2.0) exposing one tool.
fn mcp() {
    let tool = json!({
        "name": "disk_usage",
        "description": "Map what uses the most disk space: a tree of the biggest folders with % of parent, plus the biggest files. \
                        Real allocated size, one filesystem per path, parallel scan. \
                        Default path: the current directory. Pass explicit folders to scan elsewhere.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "paths": {"type": "array", "items": {"type": "string"}, "description": "Folders to scan (default: the current directory)"},
                "depth": {"type": "integer", "description": "Tree depth (default 3)"},
                "width": {"type": "integer", "description": "Children shown per folder (default 8)"},
                "top_files": {"type": "integer", "description": "Biggest files listed (default 20)"}
            }
        }
    });
    let stdout = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(req) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = req.get("id").cloned() else {
            continue;
        }; // notifications need no reply
        let params = &req["params"];
        let result = match req["method"].as_str().unwrap_or("") {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "spacemap", "version": env!("CARGO_PKG_VERSION")}
            }),
            "ping" => json!({}),
            "tools/list" => json!({"tools": [tool]}),
            "tools/call" if params["name"] == "disk_usage" => {
                let a = &params["arguments"];
                let n = |k: &str, d: usize| a[k].as_u64().map_or(d, |v| v as usize);
                let mut roots: Vec<PathBuf> = a["paths"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|p| p.as_str())
                    .map(PathBuf::from)
                    .collect();
                if roots.is_empty() {
                    roots = DEFAULT_ROOTS.iter().map(PathBuf::from).collect();
                }
                let text = report(&roots, n("depth", 3), n("width", 8), n("top_files", 20));
                json!({"content": [{"type": "text", "text": text}]})
            }
            m => {
                let err = json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unknown method or tool: {m}")}});
                let _ = writeln!(stdout.lock(), "{err}");
                continue;
            }
        };
        let _ = writeln!(
            stdout.lock(),
            "{}",
            json!({"jsonrpc": "2.0", "id": id, "result": result})
        );
    }
}

fn main() {
    let mut depth = 3;
    let mut width = 8;
    let mut top_n = 20;
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut num = |flag: &str| -> usize {
            args.next().and_then(|v| v.parse().ok()).unwrap_or_else(|| {
                eprintln!("{flag} needs a number");
                std::process::exit(2)
            })
        };
        match a.as_str() {
            "mcp" => return mcp(),
            "-d" | "--depth" => depth = num(&a),
            "-w" | "--width" => width = num(&a),
            "-n" | "--files" => top_n = num(&a),
            "-h" | "--help" => {
                println!("usage: spacemap [-d DEPTH=3] [-w CHILDREN=8] [-n TOPFILES=20] [PATH...]\n       \
                          spacemap mcp    (stdio MCP server, tool: disk_usage)\n\
                          default path: {}", DEFAULT_ROOTS.join(" and "));
                return;
            }
            _ => roots.push(PathBuf::from(a)),
        }
    }
    if roots.is_empty() {
        roots = DEFAULT_ROOTS.iter().map(PathBuf::from).collect();
    }
    print!("{}", report(&roots, depth, width, top_n));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_sums_sizes_and_finds_biggest_file() {
        let dir = std::env::temp_dir().join(format!("spacemap-test-{}", std::process::id()));
        fs::create_dir_all(dir.join("a/b")).unwrap();
        fs::write(dir.join("a/b/big"), vec![1u8; 1 << 20]).unwrap();
        fs::write(dir.join("small"), b"x").unwrap();
        let ctx = Ctx {
            dev: fs::metadata(&dir).unwrap().dev(),
            seen_links: Mutex::new(HashSet::new()),
            top_files: Mutex::new(Vec::new()),
            top_n: 1,
            files: AtomicU64::new(0),
            errors: AtomicU64::new(0),
        };
        let tree = scan(&dir, "t".into(), &ctx);
        assert!(tree.size >= 1 << 20);
        assert_eq!(tree.children[0].name, "a");
        assert!(tree.children[0].size >= tree.children[0].children[0].size);
        assert!(ctx.top_files.lock().unwrap()[0].1.ends_with("a/b/big"));
        assert_eq!(ctx.files.load(Ordering::Relaxed), 2);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(human(1536), "1.5 KiB");
    }

    #[cfg(unix)]
    #[test]
    fn scan_counts_hard_link_once_and_does_not_follow_symlink() {
        let dir = std::env::temp_dir().join(format!("spacemap-links-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("file");
        let hard_link = dir.join("hard-link");
        let symlink = dir.join("symlink");
        fs::write(&file, vec![1u8; 1 << 16]).unwrap();
        fs::hard_link(&file, &hard_link).unwrap();
        std::os::unix::fs::symlink(&file, &symlink).unwrap();
        let ctx = Ctx {
            dev: fs::metadata(&dir).unwrap().dev(),
            seen_links: Mutex::new(HashSet::new()),
            top_files: Mutex::new(Vec::new()),
            top_n: 10,
            files: AtomicU64::new(0),
            errors: AtomicU64::new(0),
        };

        let tree = scan(&dir, "t".into(), &ctx);
        let allocated = |path: &Path| fs::symlink_metadata(path).unwrap().blocks() * 512;
        assert_eq!(tree.size, allocated(&file) + allocated(&symlink));
        assert_eq!(ctx.files.load(Ordering::Relaxed), 2);
        assert_eq!(ctx.top_files.lock().unwrap().len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn scan_skips_entries_from_other_filesystems() {
        let dir = std::env::temp_dir().join(format!("spacemap-device-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("file"), b"data").unwrap();
        let ctx = Ctx {
            dev: fs::metadata(&dir).unwrap().dev().wrapping_add(1),
            seen_links: Mutex::new(HashSet::new()),
            top_files: Mutex::new(Vec::new()),
            top_n: 10,
            files: AtomicU64::new(0),
            errors: AtomicU64::new(0),
        };

        let tree = scan(&dir, "t".into(), &ctx);
        assert_eq!(tree.size, 0);
        assert_eq!(ctx.files.load(Ordering::Relaxed), 0);
        assert_eq!(ctx.errors.load(Ordering::Relaxed), 0);
        fs::remove_dir_all(&dir).unwrap();
    }
}
