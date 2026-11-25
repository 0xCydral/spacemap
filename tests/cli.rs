use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn help_documents_current_directory_as_default() {
    let output = Command::new(env!("CARGO_BIN_EXE_spacemap"))
        .arg("--help")
        .output()
        .expect("run spacemap");

    assert!(output.status.success(), "spacemap --help failed");
    let stdout = String::from_utf8(output.stdout).expect("help output is UTF-8");
    assert!(
        stdout.contains("default path: .\n"),
        "unexpected help output:\n{stdout}"
    );
}

#[test]
fn no_path_scans_only_the_current_directory() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is after the Unix epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("spacemap-default-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir).expect("create test directory");
    fs::write(dir.join("sample"), b"sample").expect("create test file");

    let output = Command::new(env!("CARGO_BIN_EXE_spacemap"))
        .current_dir(&dir)
        .output()
        .expect("run spacemap without a path");
    fs::remove_dir_all(&dir).expect("remove test directory");

    assert!(output.status.success(), "spacemap failed");
    let stdout = String::from_utf8(output.stdout).expect("report output is UTF-8");
    let roots: Vec<&str> = stdout
        .lines()
        .filter(|line| line.starts_with("== "))
        .collect();
    assert_eq!(roots.len(), 1, "unexpected scan roots:\n{stdout}");
    assert!(
        roots[0].starts_with("== .  "),
        "wrong default scan root:\n{stdout}"
    );
    assert!(stdout.contains("sample"), "missing test file:\n{stdout}");
}

#[test]
fn mcp_call_without_paths_scans_current_directory() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is after the Unix epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("spacemap-mcp-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir).expect("create test directory");
    fs::write(dir.join("sample"), b"sample").expect("create test file");

    let mut child = Command::new(env!("CARGO_BIN_EXE_spacemap"))
        .arg("mcp")
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start spacemap MCP server");
    let mut stdin = child.stdin.take().expect("MCP server has stdin");
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"disk_usage\",\"arguments\":{}}}\n")
        .expect("write MCP request");
    drop(stdin);

    let output = child.wait_with_output().expect("stop spacemap MCP server");
    fs::remove_dir_all(&dir).expect("remove test directory");
    assert!(output.status.success(), "spacemap mcp failed");
    let stdout = String::from_utf8(output.stdout).expect("MCP output is UTF-8");
    assert!(
        stdout.contains("== .  "),
        "wrong default scan root:\n{stdout}"
    );
    assert!(stdout.contains("sample"), "missing test file:\n{stdout}");
}

#[test]
fn mcp_tool_documents_current_directory_as_default() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_spacemap"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start spacemap MCP server");
    let mut stdin = child.stdin.take().expect("MCP server has stdin");
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n")
        .expect("write MCP request");
    drop(stdin);

    let output = child.wait_with_output().expect("stop spacemap MCP server");
    assert!(output.status.success(), "spacemap mcp failed");
    let stdout = String::from_utf8(output.stdout).expect("MCP output is UTF-8");
    assert!(
        stdout.contains("Default path: the current directory"),
        "unexpected MCP tool description:\n{stdout}"
    );
}
