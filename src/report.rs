//! The text report: a size-ranked tree plus the biggest files.
use crate::scan::{scan, Ctx, Node};
use std::fmt::Write as _;
use std::fs;
use std::io::IsTerminal;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Instant;

pub const DEFAULT_ROOTS: &[&str] = &["."];

/// Width of the proportional bar in the text tree.
const BAR_WIDTH: usize = 20;
/// A child holding at least this share of its parent gets the highlight colour.
pub const HEAVY_SHARE: f64 = 0.5;

pub fn human(b: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1} {}", UNITS[i])
}

/// Filled and empty cell counts of a bar `width` cells wide for a share `frac` (0..=1).
pub fn bar_cells(frac: f64, width: usize) -> (usize, usize) {
    let filled = ((frac * width as f64).round() as usize).min(width);
    (filled, width - filled)
}

/// Colour only a real terminal, and honour NO_COLOR (https://no-color.org).
pub fn color_enabled() -> bool {
    std::io::stdout().is_terminal()
        && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
        && std::env::var_os("TERM").is_none_or(|v| v != "dumb")
}

fn paint(text: String, code: &str, on: bool) -> String {
    if on {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text
    }
}

struct TreeStyle {
    max_depth: usize,
    width: usize,
    color: bool,
}

fn write_tree(
    out: &mut String,
    node: &Node,
    parent: u64,
    prefix: &str,
    depth: usize,
    style: &TreeStyle,
) {
    let on = style.color;
    let frac = if parent == 0 {
        0.0
    } else {
        node.size as f64 / parent as f64
    };
    let (filled, empty) = bar_cells(frac, BAR_WIDTH);
    let fill_code = if frac >= HEAVY_SHARE { "33" } else { "0" };
    let _ = writeln!(
        out,
        "{}  {}{}  {:>5.1}%  {}{}",
        paint(format!("{:>10}", human(node.size)), "1", on),
        paint("█".repeat(filled), fill_code, on),
        paint("·".repeat(empty), "2", on),
        frac * 100.0,
        paint(prefix.to_string(), "2", on),
        node.name
    );
    if depth >= style.max_depth {
        return;
    }
    // Show the top `width` children, skipping anything under 1% of this folder.
    let shown: Vec<&Node> = node
        .children
        .iter()
        .take(style.width)
        .filter(|c| c.size * 100 >= node.size)
        .collect();
    for (i, c) in shown.iter().enumerate() {
        let last = i + 1 == shown.len();
        let child_prefix = format!(
            "{}{}",
            prefix.replace("├─ ", "│  ").replace("└─ ", "   "),
            if last { "└─ " } else { "├─ " }
        );
        write_tree(out, c, node.size, &child_prefix, depth + 1, style);
    }
}

/// Scans each root and returns the full text report (tree + biggest files).
/// `color` adds ANSI styling; pass false for anything that is not a terminal.
pub fn report(roots: &[PathBuf], depth: usize, width: usize, top_n: usize, color: bool) -> String {
    let mut out = String::new();
    let style = TreeStyle {
        max_depth: depth,
        width,
        color,
    };
    for root in roots {
        let Ok(meta) = fs::metadata(root) else {
            let _ = writeln!(out, "skip {}: cannot read (not mounted?)", root.display());
            continue;
        };
        let ctx = Ctx::new(meta.dev(), top_n);
        let t = Instant::now();
        let tree = scan(root, root.display().to_string(), &ctx);
        let errors = ctx.errors.load(Ordering::Relaxed);
        let hint = if errors > 0 {
            " (run with sudo to include them)"
        } else {
            ""
        };
        let header = format!(
            "== {}  {} in {} files, {:.1}s, {} unreadable{} ==",
            root.display(),
            human(tree.size),
            ctx.files.load(Ordering::Relaxed),
            t.elapsed().as_secs_f64(),
            errors,
            hint
        );
        let _ = writeln!(out, "\n{}\n", paint(header, "1", color));
        write_tree(&mut out, &tree, tree.size, "", 0, &style);
        let top = ctx.top_files.lock().unwrap();
        if !top.is_empty() {
            let _ = writeln!(out, "\n{}", paint("Biggest files:".into(), "1", color));
        }
        for (s, p) in top.iter() {
            let _ = writeln!(
                out,
                "{}  {}",
                paint(format!("{:>10}", human(*s)), "1", color),
                p.display()
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Node {
        Node {
            name: "root".into(),
            size: 2048,
            children: vec![Node {
                name: "child".into(),
                size: 1536,
                ..Node::default()
            }],
            ..Node::default()
        }
    }

    fn render(color: bool) -> String {
        let mut out = String::new();
        let style = TreeStyle {
            max_depth: 3,
            width: 8,
            color,
        };
        write_tree(&mut out, &sample(), 2048, "", 0, &style);
        out
    }

    #[test]
    fn human_scales_units() {
        assert_eq!(human(1536), "1.5 KiB");
        assert_eq!(human(0), "0.0 B");
    }

    #[test]
    fn bar_cells_split_the_width_and_clamp() {
        assert_eq!(bar_cells(0.5, 20), (10, 10));
        assert_eq!(bar_cells(0.0, 20), (0, 20));
        assert_eq!(bar_cells(1.5, 8), (8, 0));
    }

    #[test]
    fn plain_tree_has_no_escape_bytes() {
        let text = render(false);
        assert!(!text.contains('\x1b'), "{text:?}");
        assert!(text.contains("└─ child"), "{text}");
    }

    #[test]
    fn colored_tree_adds_escapes_and_keeps_the_same_text() {
        let colored = render(true);
        assert!(colored.contains("\x1b[1m"), "{colored:?}");
        // Strip ANSI sequences: the visible text must equal the plain tree.
        let mut visible = String::new();
        let mut chars = colored.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                for e in chars.by_ref() {
                    if e == 'm' {
                        break;
                    }
                }
            } else {
                visible.push(c);
            }
        }
        assert_eq!(visible, render(false));
    }
}
