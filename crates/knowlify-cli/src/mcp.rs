//! The MCP server (Model Context Protocol): JSON-RPC over standard input and output, one message
//! per line. Claude Code starts it by itself.

use std::io::{self, BufRead, Read as _, Write};

use serde_json::{json, Map, Value};

use crate::tools::{schema, tools, Effect, Session, GUIDE};

/// Protocol versions we speak, newest first. Not 2025-03-26: only that one has message batches.
const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2024-11-05"];

/// Longest message in bytes, so that a faulty program cannot fill the memory. The largest note still fits.
const MAX_MESSAGE: usize = 128 * 1024 * 1024;

/// Answers messages until the input ends.
pub fn serve(input: impl BufRead, output: impl Write, session: &mut Session) -> io::Result<()> {
    serve_up_to(MAX_MESSAGE, input, output, session)
}

/// The next line without its end, `None` after the last one. A line longer than `max` bytes is skipped.
fn next_line(input: &mut impl BufRead, max: usize) -> io::Result<Option<Result<Vec<u8>, ()>>> {
    let mut line = Vec::new();
    let limit = max as u64 + 1;
    if input.by_ref().take(limit).read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    if line.last() == Some(&b'\n') {
        line.pop();
    } else if line.len() > max {
        input.skip_until(b'\n')?;
        return Ok(Some(Err(())));
    }
    Ok(Some(Ok(line)))
}

fn serve_up_to(
    max: usize,
    mut input: impl BufRead,
    mut output: impl Write,
    session: &mut Session,
) -> io::Result<()> {
    while let Some(line) = next_line(&mut input, max)? {
        let Ok(line) = line else {
            let answer = error(&Value::Null, -32600, "The message is too long");
            writeln!(output, "{answer}")?;
            output.flush()?;
            continue;
        };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_long_messages_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::new(Some(dir.path().to_owned()));
        let ping = r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#;
        let input = format!("{ping}\n{}\n{ping}\n{ping}", "x".repeat(ping.len() + 1));
        let mut output = Vec::new();
        serve_up_to(ping.len(), input.as_bytes(), &mut output, &mut session).unwrap();
        let output = String::from_utf8(output).unwrap();
        let answers: Vec<Value> = output
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(answers.len(), 4);
        assert_eq!(answers[1]["error"]["code"], -32600);
        for n in [0, 2, 3] {
            assert_eq!(answers[n]["id"], 7);
        }
    }
}
