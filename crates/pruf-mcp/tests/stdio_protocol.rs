//! Drive the real `pruf-mcp` binary over stdio the way an MCP client does.

use serde_json::{Value, json};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn fixture(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

/// Send each message as one line, close stdin, return every stdout line.
fn exchange(messages: &[Value]) -> Vec<String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pruf-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn pruf-mcp");

    let mut stdin = child.stdin.take().unwrap();
    for m in messages {
        writeln!(stdin, "{m}").unwrap();
    }
    drop(stdin);

    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
}

fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

#[test]
fn handshake_list_and_call() {
    let lines = exchange(&[
        request(
            1,
            "initialize",
            json!({ "protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": { "name": "test", "version": "0" } }),
        ),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        request(2, "tools/list", json!({})),
        request(
            3,
            "tools/call",
            json!({ "name": "skill_diagnose", "arguments": { "skill_path": fixture("review.skill.md"), "prompt": "review my pull request" } }),
        ),
        request(4, "ping", json!({})),
    ]);

    // Notifications get no reply: exactly one line per request, all JSON-RPC.
    assert_eq!(lines.len(), 4, "{lines:#?}");
    let msgs: Vec<Value> = lines
        .iter()
        .map(|l| serde_json::from_str(l).expect("stdout carries only JSON-RPC"))
        .collect();
    for (i, m) in msgs.iter().enumerate() {
        assert_eq!(m["jsonrpc"], "2.0");
        assert_eq!(m["id"], json!(i as u64 + 1));
        assert!(m.get("error").is_none(), "{m}");
    }

    assert_eq!(msgs[0]["result"]["serverInfo"]["name"], "pruf-mcp");

    let tools = msgs[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 4);
    for t in tools {
        let name = t["name"].as_str().unwrap();
        assert!(
            name.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "tool name `{name}` must match ^[a-zA-Z0-9_-]+$"
        );
    }

    let text = msgs[2]["result"]["content"][0]["text"].as_str().unwrap();
    let diagnosis: Value = serde_json::from_str(text).unwrap();
    assert_eq!(diagnosis["skill_name"], "code-review");
    assert!(diagnosis["overlap_score"].as_f64().unwrap() > 0.0);
}

#[test]
fn legacy_slash_tool_names_still_work() {
    let lines = exchange(&[request(
        1,
        "tools/call",
        json!({ "name": "skill/audit", "arguments": { "skill_path": fixture("review.skill.md") } }),
    )]);
    let m: Value = serde_json::from_str(&lines[0]).unwrap();
    assert!(m["result"]["content"][0]["text"].is_string(), "{m}");
}

#[test]
fn tool_failure_is_reported_as_is_error_result() {
    let lines = exchange(&[request(
        1,
        "tools/call",
        json!({ "name": "skill_audit", "arguments": { "skill_path": "/no/such/SKILL.md" } }),
    )]);
    let m: Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(m["result"]["isError"], true, "{m}");
    assert!(m.get("error").is_none());
}

#[test]
fn malformed_json_gets_parse_error() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pruf-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{{not json").unwrap();
    let out = child.wait_with_output().unwrap();
    let m: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(m["error"]["code"], -32700);
}
