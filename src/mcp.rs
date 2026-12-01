//! Minimal MCP server over stdio (newline-delimited JSON-RPC 2.0) exposing one tool.
use crate::report::{report, DEFAULT_ROOTS};
use serde_json::{json, Value};
use std::io::{BufRead, Write as _};
use std::path::PathBuf;

// The scan only reads metadata on local disks: it writes nothing and calls no network.
// The body stays plain JSON (no comments, no line continuations) so static scanners can parse it.
fn tool() -> Value {
    json!({
        "name": "disk_usage",
        "title": "Disk usage map",
        "description": "Map what uses the most disk space: a tree of the biggest folders with % of parent, plus the biggest files. Real allocated size, one filesystem per path, parallel scan. Default path: the current directory. Pass explicit folders to scan elsewhere.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "paths": {"type": "array", "items": {"type": "string"}, "description": "Folders to scan (default: the current directory)"},
                "depth": {"type": "integer", "description": "Tree depth (default 3)"},
                "width": {"type": "integer", "description": "Children shown per folder (default 8)"},
                "top_files": {"type": "integer", "description": "Biggest files listed (default 20)"}
            }
        },
        "annotations": {
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": false
        }
    })
}

pub fn serve() {
    let tool = tool();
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
                // Never colour: the text goes to a model, not a terminal.
                let text = report(
                    &roots,
                    n("depth", 3),
                    n("width", 8),
                    n("top_files", 20),
                    false,
                );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_declares_all_four_hints_as_booleans() {
        let a = &tool()["annotations"];
        for (hint, want) in [
            ("readOnlyHint", true),
            ("destructiveHint", false),
            ("idempotentHint", true),
            ("openWorldHint", false),
        ] {
            assert_eq!(a[hint].as_bool(), Some(want), "{hint}");
        }
    }
}
