//! The MCP server (Model Context Protocol): JSON-RPC over standard input and output, one message
//! per line. Claude Code starts it by itself.

use std::io::{self, BufRead, Write};

use serde_json::{json, Map, Value};

use crate::tools::{schema, tools, Effect, Session, GUIDE};

/// Protocol versions we speak, newest first. Not 2025-03-26: only that one has message batches.
const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2024-11-05"];

/// Answers messages until the input ends.
pub fn serve(input: impl BufRead, mut output: impl Write, session: &mut Session) -> io::Result<()> {
    for line in input.split(b'\n') {
        let line = line?;
        if line.trim_ascii().is_empty() {
            continue;
        }
        let answer = match serde_json::from_slice::<Value>(&line) {
            Ok(message) => answer(&message, session),
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
        };
        if let Some(answer) = answer {
            writeln!(output, "{answer}")?;
            output.flush()?;
        }
    }
    Ok(())
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The answer to one message; `None` for notifications and for answers (we never ask).
fn answer(message: &Value, session: &mut Session) -> Option<Value> {
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        let is_answer = message.get("result").or(message.get("error")).is_some();
        return (!is_answer).then(|| error(&Value::Null, -32600, "Invalid request"));
    };
    let id = message.get("id")?;
    let params = message.get("params").unwrap_or(&Value::Null);
    let result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str();
            let version = VERSIONS.iter().find(|v| Some(**v) == asked);
            json!({
                "protocolVersion": version.unwrap_or(&VERSIONS[0]),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "knowlify", "version": env!("CARGO_PKG_VERSION")},
                "instructions": GUIDE
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tool_list()}),
        "tools/call" => call(params, session),
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn tool_list() -> Vec<Value> {
    tools()
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.about,
                "inputSchema": schema(tool),
                "annotations": {
                    "readOnlyHint": tool.effect == Effect::Reads,
                    "destructiveHint": tool.effect == Effect::Changes,
                    "openWorldHint": false
                }
            })
        })
        .collect()
}

fn call(params: &Value, session: &mut Session) -> Value {
    let name = params["name"].as_str().unwrap_or_default();
    let result = match params.get("arguments") {
        None | Some(Value::Null) => session.call(name, Map::new()),
        Some(Value::Object(arguments)) => session.call(name, arguments.clone()),
        Some(_) => Err(anyhow::anyhow!("The arguments must be an object.")),
    };
    let (text, failed) = match result {
        Ok(value) => (value.to_string(), false),
        Err(e) => (format!("{e:#}"), true),
    };
    json!({"content": [{"type": "text", "text": text}], "isError": failed})
}
