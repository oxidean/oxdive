//! Wire-level smoke for `oxdive mcp-serve` — real stdio JSON-RPC against
//! the built binary: initialize → tools/list → tools/call computer.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn rpc(
    child: &mut std::process::Child,
    reader: &mut BufReader<std::process::ChildStdout>,
    req: &Value,
) -> Value {
    let stdin = child.stdin.as_mut().unwrap();
    writeln!(stdin, "{}", serde_json::to_string(req).unwrap()).unwrap();
    stdin.flush().unwrap();
    let mut line = String::new();
    loop {
        line.clear();
        reader.read_line(&mut line).unwrap();
        if line.trim().is_empty() {
            continue;
        }
        let v: Value = serde_json::from_str(&line).unwrap();
        if v.get("id") == req.get("id") {
            return v;
        }
    }
}

#[test]
fn mcp_serve_list_and_call() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_oxdive"))
        .args(["mcp-serve"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn oxdive mcp-serve");
    let mut reader = BufReader::new(child.stdout.take().unwrap());

    let init = rpc(
        &mut child,
        &mut reader,
        &json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": {"name": "smoke", "version": "0.0.0"}
            }
        }),
    );
    assert!(
        init["result"]["serverInfo"]["name"].as_str().is_some(),
        "{init}"
    );

    // notifications/initialized — no response expected
    {
        let stdin = child.stdin.as_mut().unwrap();
        let n = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        writeln!(stdin, "{n}").unwrap();
        stdin.flush().unwrap();
    }

    let list = rpc(
        &mut child,
        &mut reader,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
    );
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"computer"), "{names:?}");
    assert!(names.contains(&"screenshot"), "{names:?}");
    assert!(names.contains(&"ax_tree"), "{names:?}");

    let call = rpc(
        &mut child,
        &mut reader,
        &json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {
                "name": "computer",
                "arguments": {"actions": [{"action": "wait", "ms": 1}]}
            }
        }),
    );
    let text = call["result"]["content"][0]["text"].as_str().unwrap_or("");
    assert!(text.starts_with("#0:"), "{call}");

    let _ = child.kill();
}
