//! spacemap: parallel disk usage map. Shows the biggest folders as a tree and the biggest files.
mod mcp;
mod report;
mod scan;
mod tui;

use report::{color_enabled, report, DEFAULT_ROOTS};
use std::path::PathBuf;

fn main() {
    let mut depth = 3;
    let mut width = 8;
    let mut top_n = 20;
    let mut interactive = false;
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
            "mcp" => return mcp::serve(),
            "-d" | "--depth" => depth = num(&a),
            "-w" | "--width" => width = num(&a),
            "-n" | "--files" => top_n = num(&a),
            "-i" | "--tui" => interactive = true,
            "-h" | "--help" => {
                println!("usage: spacemap [-d DEPTH=3] [-w CHILDREN=8] [-n TOPFILES=20] [PATH...]\n       \
                          spacemap --tui [PATH]    (interactive browser, alias -i)\n       \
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
    if interactive {
        if roots.len() != 1 {
            eprintln!("--tui takes exactly one PATH");
            std::process::exit(2);
        }
        if let Err(e) = tui::run(&roots[0]) {
            eprintln!("spacemap: {}: {e}", roots[0].display());
            std::process::exit(1);
        }
        return;
    }
    print!("{}", report(&roots, depth, width, top_n, color_enabled()));
}
