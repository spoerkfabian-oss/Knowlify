//! The finished program: commands and MCP messages in, files and answers out.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

fn program(vault: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_knowlify-cli"));
    command.arg("--vault").arg(vault);
    command
}

fn run(vault: &Path, args: &[&str]) -> Output {
    program(vault).args(args).output().unwrap()
}

/// The result of a tool that must succeed.
fn ok(vault: &Path, tool: &str, arguments: &Value) -> Value {
    let output = run(vault, &[tool, &arguments.to_string()]);
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{tool}: {error}");
    serde_json::from_slice(&output.stdout).unwrap()
}

/// The message of a tool that must fail.
fn fails(vault: &Path, tool: &str, arguments: &Value) -> String {
    let output = run(vault, &[tool, &arguments.to_string()]);
    assert!(!output.status.success(), "{tool} should fail");
    String::from_utf8(output.stderr).unwrap()
}

fn vault(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

#[test]
fn notes_are_found_read_and_linked() {
    let dir = vault(&[
        (
            "Plan.md",
            "# Plan\nBau eine Brücke #spiel\n[[idee]] [[Nichts]]\n",
        ),
        (
            "Games/Idee.md",
            "Rennen #Spiel/auto\n[[Plan#Ziele|der Plan]]\n",
        ),
        ("Rest.md", "leer"),
    ]);
    let v = dir.path();
    assert_eq!(ok(v, "get_status", &json!({}))["notes"], 3);
    let found = ok(v, "search_notes", &json!({"query": "BRÜCKE #spiel"}));
    assert_eq!(found["found"], 1);
    assert_eq!(found["notes"][0]["note"], "Plan.md");
    assert_eq!(found["notes"][0]["lines"][0], "2: Bau eine Brücke #spiel");
    let below = ok(v, "search_notes", &json!({"folder": "Games/"}));
    assert_eq!(below["notes"][0]["note"], "Games/Idee.md");
    assert_eq!(below["found"], 1);
    let page = ok(v, "search_notes", &json!({"limit": 1, "offset": 1}));
    assert_eq!(
        (
            page["found"].as_u64(),
            page["notes"].as_array().unwrap().len()
        ),
        (Some(3), 1)
    );

    let tags = ok(v, "list_tags", &json!({}));
    assert_eq!(tags["tags"], json!({"Spiel/auto": 1, "spiel": 1}));
    let links = ok(v, "list_links", &json!({"note": "Plan"}));
    assert_eq!(links["links_to"], json!(["Games/Idee.md"]));
    assert_eq!(links["without_note"], json!(["Nichts"]));
    assert_eq!(links["linked_from"], json!(["Games/Idee.md"]));

    let read = ok(
        v,
        "read_notes",
        &json!({"notes": ["Rest.md", "weg.md", "../x.md"]}),
    );
    assert_eq!(read["notes"][0]["text"], "leer");
    assert_eq!(read["notes"][1]["error"], "The note no longer exists.");
    assert!(read["notes"][2]["error"]
        .as_str()
        .unwrap()
        .contains("inside the vault"));
    // The short form.
    let short = run(v, &["read_notes", "notes=Rest.md"]);
    assert!(String::from_utf8_lossy(&short.stdout).contains("leer"));
    assert!(!run(v, &["read_notes", "note=Rest.md"]).status.success());
}

#[test]
fn changes_keep_line_endings_and_never_overwrite() {
    let dir = vault(&[("a.md", "\u{feff}eins\r\nzwei\r\nzwei\r\n")]);
    let v = dir.path();
    let file = || fs::read_to_string(v.join("a.md")).unwrap();
    let edit = |old: &str, new: &str| json!({"note": "a.md", "old_text": old, "new_text": new});
    assert!(fails(v, "edit_note", &edit("zwei", "drei")).contains("2 times"));
    assert!(fails(v, "edit_note", &edit("vier", "drei")).contains("not in the note"));
    assert!(fails(v, "edit_note", &edit("", "drei")).contains("empty"));
    ok(v, "edit_note", &edit("eins\nzwei", "eins\nneu"));
    assert_eq!(file(), "\u{feff}eins\r\nneu\r\nzwei\r\n");
    ok(
        v,
        "append_to_note",
        &json!({"note": "a.md", "text": "Ende"}),
    );
    assert_eq!(file(), "\u{feff}eins\r\nneu\r\nzwei\r\nEnde\r\n");

    let version = ok(v, "read_notes", &json!({"notes": ["a.md"]}))["notes"][0]["version"].clone();
    let replace = |version: &Value| json!({"note": "a.md", "text": "x\n", "version": version});
    fs::write(v.join("a.md"), "theirs").unwrap();
    assert!(fails(v, "replace_note", &replace(&version)).contains("read it again"));
    assert_eq!(file(), "theirs");
    let version = ok(v, "read_notes", &json!({"notes": ["a.md"]}))["notes"][0]["version"].clone();
    ok(v, "replace_note", &replace(&version));
    assert_eq!(file(), "x\n");

    assert!(fails(v, "create_note", &json!({"note": "a", "text": "y"})).contains("already exists"));
    assert!(
        fails(v, "create_note", &json!({"note": "../b", "text": "y"})).contains("inside the vault")
    );
    assert!(
        fails(v, "append_to_note", &json!({"note": "b.md", "text": "y"}))
            .contains("no longer exists")
    );
    ok(v, "create_note", &json!({"note": "New/b", "text": "y"}));
    assert_eq!(fs::read_to_string(v.join("New/b.md")).unwrap(), "y");
    assert_eq!(file(), "x\n");
}

#[test]
fn pen_notes_are_listed_but_never_touched_as_text() {
    let dir = vault(&[
        ("Skizze.knowlify", "no text"),
        ("a.md", "[[Skizze.KNOWLIFY]]"),
    ]);
    let v = dir.path();
    let found = ok(v, "search_notes", &json!({"query": "skizze"}));
    assert_eq!(found["notes"][0]["note"], "Skizze.knowlify");
    let links = ok(v, "list_links", &json!({"note": "a"}));
    assert_eq!(links["links_to"], json!(["Skizze.knowlify"]));
    let read = ok(v, "read_notes", &json!({"notes": ["Skizze.knowlify"]}));
    assert!(read["notes"][0]["error"]
        .as_str()
        .unwrap()
        .contains("handwritten"));
    let add = json!({"note": "Skizze.knowlify", "text": "x"});
    assert!(fails(v, "append_to_note", &add).contains("handwritten"));
    assert_eq!(
        fs::read_to_string(v.join("Skizze.knowlify")).unwrap(),
        "no text"
    );
}

#[test]
fn long_notes_come_in_parts() {
    let long = "ä".repeat(60_000);
    let dir = vault(&[("a.md", &format!("{long}\n{long}\nend"))]);
    let read = |from: usize| {
        ok(
            dir.path(),
            "read_notes",
            &json!({"notes": ["a.md"], "from_line": from}),
        )["notes"][0]
            .clone()
    };
    let first = read(1);
    assert_eq!(first["text"].as_str().unwrap().chars().count(), 60_001);
    assert!(first["cut"].as_str().unwrap().ends_with("from_line 2"));
    let second = read(2);
    assert!(second["text"].as_str().unwrap().ends_with("\nend"));
    // A short rest is not cut in the middle of a line.
    fs::write(dir.path().join("b.md"), "b".repeat(50_000)).unwrap();
    let both = ok(
        dir.path(),
        "read_notes",
        &json!({"notes": ["a.md", "b.md"]}),
    );
    assert_eq!(both["notes"][1]["text"], "");
    assert!(both["notes"][1]["cut"]
        .as_str()
        .unwrap()
        .ends_with("from_line 1"));
    // Adding to a note does not give the right to replace what was not read.
    let added = ok(
        dir.path(),
        "append_to_note",
        &json!({"note": "a.md", "text": "x"}),
    );
    assert_eq!(added["version"], Value::Null);
    // One endless line says that its rest is missing.
    fs::write(dir.path().join("a.md"), "c".repeat(150_000)).unwrap();
    assert!(read(1)["cut"].as_str().unwrap().contains("rest of line 1"));
    assert_eq!(read(1)["version"], Value::Null);
    // Neither saw the whole note, so neither may replace it.
    assert_eq!(
        (&first["version"], &second["version"]),
        (&Value::Null, &Value::Null)
    );
}

#[test]
fn it_speaks_mcp() {
    let dir = vault(&[("a.md", "hallo")]);
    let mut child = program(dir.path())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let call = |id: u32, name: &str, arguments: Value| {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
               "params": {"name": name, "arguments": arguments}})
    };
    let messages = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18"}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        call(3, "search_notes", json!({"query": "neu"})),
        call(4, "create_note", json!({"note": "b", "text": "ganz neu"})),
        call(5, "search_notes", json!({"query": "neu"})),
        call(6, "read_notes", json!({"wrong": 1})),
        json!({"jsonrpc": "2.0", "id": "x", "method": "nothing"}),
    ];
    let mut input = child.stdin.take().unwrap();
    for message in &messages {
        writeln!(input, "{message}\r").unwrap();
    }
    input.write_all(b"\n\xff{\n").unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let answers: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(answers.len(), 8);
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
    let tools = answers[1]["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().all(|t| t["inputSchema"]["type"] == "object"));
    let text = |i: usize| answers[i]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text(2).contains("\"found\":0"));
    assert!(text(4).contains("b.md"));
    assert_eq!(answers[5]["result"]["isError"], true);
    assert_eq!(
        (&answers[6]["id"], &answers[6]["error"]["code"]),
        (&json!("x"), &json!(-32601))
    );
    assert_eq!(answers[7]["error"]["code"], -32700);
}

#[test]
fn programs_that_write_at_the_same_time_lose_nothing() {
    let dir = vault(&[("Log.md", "")]);
    let one = |name: usize| {
        let mut child = program(dir.path())
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        for n in 0..40 {
            let arguments = json!({"note": "Log", "text": format!("{name}-{n}")});
            let call = json!({"jsonrpc": "2.0", "id": n, "method": "tools/call",
                "params": {"name": "append_to_note", "arguments": arguments}});
            writeln!(input, "{call}").unwrap();
        }
        drop(input);
        child
    };
    let all = [0, 1, 2, 3].map(one);
    let mut saved = Vec::new();
    for (name, child) in all.into_iter().enumerate() {
        let output = child.wait_with_output().unwrap();
        for line in String::from_utf8(output.stdout).unwrap().lines() {
            let answer: Value = serde_json::from_str(line).unwrap();
            if answer["result"]["isError"] != json!(true) {
                saved.push(format!("{name}-{}", answer["id"]));
            }
        }
    }
    let text = fs::read_to_string(dir.path().join("Log.md")).unwrap();
    let there: Vec<&str> = text.lines().collect();
    assert!(saved.len() >= 40, "{}", saved.len());
    for line in saved {
        assert!(there.contains(&line.as_str()), "{line} is lost");
    }
}

#[test]
fn replacing_cannot_fill_the_memory() {
    let dir = vault(&[("a.md", &"a".repeat(100_000))]);
    let new = "x".repeat(20_000);
    let edit = json!({"note": "a", "old_text": "a", "new_text": new, "all": true});
    let mut child = program(dir.path())
        .args(["edit_note", "-"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = child.stdin.take();
    input
        .unwrap()
        .write_all(edit.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("would get too large"), "{error}");
}
