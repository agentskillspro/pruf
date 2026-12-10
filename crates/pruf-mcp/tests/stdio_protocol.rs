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
    let mut msgs: Vec<Value> = lines
        .iter()
        .map(|l| serde_json::from_str(l).expect("stdout carries only JSON-RPC"))
        .collect();
    // Tool calls run concurrently, so replies may arrive out of order.
    msgs.sort_by_key(|m| m["id"].as_u64());
    for (i, m) in msgs.iter().enumerate() {
        assert_eq!(m["jsonrpc"], "2.0");
        assert_eq!(m["id"], json!(i as u64 + 1));
        assert!(m.get("error").is_none(), "{m}");
    }

    assert_eq!(msgs[0]["result"]["serverInfo"]["name"], "pruf-mcp");
    assert_eq!(msgs[0]["result"]["protocolVersion"], "2024-11-05");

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

    // Offline tools declare themselves read-only so MCP clients (Codex in
    // `codex exec`, for one) can run them without an approval prompt; tools
    // that launch an agent don't.
    let hint = |name: &str, key: &str| {
        tools.iter().find(|t| t["name"] == name).unwrap()["annotations"][key].clone()
    };
    for name in ["skill_audit", "skill_diagnose"] {
        assert_eq!(hint(name, "readOnlyHint"), json!(true), "{name}");
        assert_eq!(hint(name, "openWorldHint"), json!(false), "{name}");
    }
    for name in ["skill_trace", "skill_compare"] {
        assert_eq!(hint(name, "readOnlyHint"), json!(false), "{name}");
        assert_eq!(hint(name, "openWorldHint"), json!(true), "{name}");
    }

    let text = msgs[2]["result"]["content"][0]["text"].as_str().unwrap();
    let diagnosis: Value = serde_json::from_str(text).unwrap();
    assert_eq!(diagnosis["skill_name"], "code-review");
    assert!(diagnosis["overlap_score"].as_f64().unwrap() > 0.0);
    assert!(diagnosis["missing_terms"].is_array());
}

#[test]
fn negotiates_the_protocol_version() {
    for (asked, answered) in [
        ("2025-06-18", "2025-06-18"),
        ("2025-03-26", "2025-03-26"),
        ("2099-01-01", "2025-06-18"),
    ] {
        let lines = exchange(&[request(
            1,
            "initialize",
            json!({ "protocolVersion": asked, "capabilities": {}, "clientInfo": { "name": "t", "version": "0" } }),
        )]);
        let reply: Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(
            reply["result"]["protocolVersion"], answered,
            "asked {asked}"
        );
    }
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

#[test]
fn compare_is_static_without_prompts_and_bounds_prompt_count() {
    let path = fixture("review.skill.md");
    let other = fixture("minimal.skill.md");
    let too_many: Vec<String> = (0..21).map(|i| format!("prompt {i}")).collect();
    let mut msgs: Vec<Value> = exchange(&[
        request(
            1,
            "tools/call",
            json!({ "name": "skill_compare", "arguments": { "skill_v1_path": path, "skill_v2_path": other } }),
        ),
        request(
            2,
            "tools/call",
            json!({ "name": "skill_compare", "arguments": { "skill_v1_path": path, "skill_v2_path": other, "test_prompts": too_many } }),
        ),
    ])
    .iter()
    .map(|l| serde_json::from_str(l).unwrap())
    .collect();
    msgs.sort_by_key(|m| m["id"].as_u64());

    let text = msgs[0]["result"]["content"][0]["text"].as_str().unwrap();
    let r: Value = serde_json::from_str(text).unwrap();
    assert_eq!(r["v1"]["runs"], 0, "{r}");
    assert!(r["comparison"]["trigger_rate_delta"].is_null(), "{r}");
    assert!(r["comparison"]["skill_tokens_delta"].is_i64(), "{r}");

    assert_eq!(msgs[1]["error"]["code"], -32602, "{}", msgs[1]);
}

/// A stand-in `claude` that hangs on every run, so a tool call stays busy.
#[cfg(unix)]
fn slow_agent(dir: &std::path::Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("claude");
    std::fs::write(
        &bin,
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo '9.9.9 (Claude Code)'; exit 0; fi\nexec sleep 30\n",
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

#[cfg(unix)]
#[test]
fn ping_answers_during_a_slow_call_and_cancel_stops_it() {
    use std::io::{BufRead, BufReader};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_pruf-mcp"))
        .env("PRUF_CLAUDE_BIN", slow_agent(dir.path()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let (tx, rx) = mpsc::channel::<Value>();
    let stdout = child.stdout.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let _ = tx.send(serde_json::from_str(&line.unwrap()).unwrap());
        }
    });
    let next = |what: &str| {
        rx.recv_timeout(Duration::from_secs(10))
            .unwrap_or_else(|_| panic!("no reply for {what}"))
    };

    let path = fixture("review.skill.md");
    let call = request(
        2,
        "tools/call",
        json!({ "name": "skill_compare", "arguments": { "skill_v1_path": path, "skill_v2_path": path, "test_prompts": ["review my PR"] } }),
    );
    writeln!(stdin, "{call}").unwrap();
    std::thread::sleep(Duration::from_millis(300));

    // The compare is stuck in the agent, but ping still answers.
    writeln!(stdin, "{}", request(3, "ping", json!({}))).unwrap();
    assert_eq!(next("ping")["id"], 3);

    // Cancel it; other requests keep working and the call never replies.
    writeln!(
        stdin,
        "{}",
        json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 2 } })
    )
    .unwrap();
    writeln!(stdin, "{}", request(4, "tools/list", json!({}))).unwrap();
    assert_eq!(next("tools/list")["id"], 4);

    let started = Instant::now();
    drop(stdin);
    assert!(child.wait().unwrap().success());
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "server waited for the cancelled call"
    );
    let rest: Vec<Value> = rx.try_iter().collect();
    assert!(rest.iter().all(|m| m["id"] != 2), "{rest:?}");
}
