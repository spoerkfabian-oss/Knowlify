//! `knowlify-cli`: Knowlify's notes from the command line, and the MCP server with which Claude
//! Code reads and writes them.

mod mcp;
mod notes;
mod tools;

use std::io::Read as _;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use anyhow::{bail, Context as _};
use serde_json::{Map, Value};

use crate::tools::{schema, tools, Session, Tool};

const HELP: &str = "\
knowlify-cli - Knowlify's notes from the command line

  knowlify-cli tools [name]               all tools, or the arguments of one
  knowlify-cli <tool> [name=value ...]    runs a tool, for example
                                            knowlify-cli search_notes \"query=#idea game\"
  knowlify-cli <tool> '<JSON>'            the same with arguments as JSON (- reads them from the input)
  knowlify-cli connect-claude             adds Knowlify to Claude Code on this computer
  knowlify-cli mcp                        runs as an MCP server (Claude Code starts this itself)

  --vault <folder>                        the notes folder; otherwise the one opened last in Knowlify
";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> anyhow::Result<()> {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    let mut vault = None;
    if let Some(at) = args.iter().position(|a| a == "--vault") {
        if at + 1 >= args.len() {
            bail!("--vault needs a folder");
        }
        vault = args.drain(at..at + 2).nth(1).map(PathBuf::from);
    }
    let words: Vec<String> = args
        .into_iter()
        .map(|a| {
            a.into_string()
                .ok()
                .context("an argument is not valid text")
        })
        .collect::<Result<_, _>>()?;
    let Some((command, rest)) = words.split_first() else {
        print!("{HELP}");
        return Ok(());
    };
    let known = tools();
    let find = |name: &str| known.iter().find(|t| t.name == name);
    match (command.as_str(), rest) {
        ("help" | "--help" | "-h", _) => print!("{HELP}"),
        ("mcp", []) => {
            let mut session = Session::new(vault);
            mcp::serve(std::io::stdin().lock(), std::io::stdout(), &mut session)?;
        }
        ("connect-claude", []) => connect_claude(vault)?,
        ("tools", []) => {
            for tool in &known {
                println!("{:<16} {}", tool.name, tool.about);
            }
        }
        ("tools", [name]) => {
            let tool = find(name).with_context(|| format!("There is no tool {name:?}."))?;
            println!("{}\n{:#}", tool.about, schema(tool));
        }
        (name, rest) => {
            let tool = find(name)
                .with_context(|| format!("Unknown command {name:?} (see: knowlify-cli help)"))?;
            let result = Session::new(vault).call(name, arguments(tool, rest)?)?;
            println!("{result:#}");
        }
    }
    Ok(())
}

/// `name=value` words, or one JSON object, as a tool's arguments.
fn arguments(tool: &Tool, words: &[String]) -> anyhow::Result<Map<String, Value>> {
    if let [word] = words {
        let mut json = word.clone();
        if word == "-" {
            json.clear();
            std::io::stdin().read_to_string(&mut json)?;
        }
        if word == "-" || word.starts_with('{') {
            return serde_json::from_str(&json).context("The arguments are not a JSON object");
        }
    }
    let mut arguments = Map::new();
    for word in words {
        let (name, value) = word
            .split_once('=')
            .with_context(|| format!("Expected name=value, not {word:?}"))?;
        let kind = tool.properties[name]["type"].as_str().with_context(|| {
            format!(
                "{0} has no argument {name:?} (see: knowlify-cli tools {0})",
                tool.name
            )
        })?;
        let value = match (kind, serde_json::from_str(value)) {
            ("string", _) | (_, Err(_)) => Value::from(value),
            (_, Ok(json)) => json,
        };
        // A single note needs no brackets.
        let value = match value {
            Value::String(_) if kind == "array" => Value::Array(vec![value]),
            other => other,
        };
        arguments.insert(name.to_owned(), value);
    }
    Ok(arguments)
}

/// Runs `claude mcp <args>`. On Windows Claude Code may be a script instead of a program.
fn claude(args: &[&std::ffi::OsStr]) -> anyhow::Result<std::process::Output> {
    let mut names: Vec<PathBuf> = vec!["claude".into()];
    if cfg!(windows) {
        names.push("claude.cmd".into());
    }
    // Its own installer puts it here. Programs started from a menu may not have that in their PATH.
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    if let Some(home) = home {
        let name = format!("claude{}", std::env::consts::EXE_SUFFIX);
        names.push(PathBuf::from(home).join(".local/bin").join(name));
    }
    for name in names {
        match Command::new(name).arg("mcp").args(args).output() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            result => return result.context("Claude Code could not be started"),
        }
    }
    bail!("Claude Code was not found on this computer. Install it, then try again.")
}

/// Adds this program to Claude Code for all of the user's projects.
fn connect_claude(vault: Option<PathBuf>) -> anyhow::Result<()> {
    let program = std::env::current_exe()?;
    // Replaces an older entry, e.g. after Knowlify moved. Without one this fails, which is fine.
    claude(&["remove", "--scope", "user", "knowlify"].map(AsRef::as_ref))?;
    let mut args = ["add", "--scope", "user", "knowlify", "--"]
        .map(AsRef::as_ref)
        .to_vec();
    args.push(program.as_os_str());
    args.push("mcp".as_ref());
    let vault = vault.map(std::path::absolute).transpose()?;
    if let Some(vault) = &vault {
        args.extend(["--vault".as_ref(), vault.as_os_str()]);
    }
    let output = claude(&args)?;
    if !output.status.success() {
        bail!(
            "Claude Code refused, so Knowlify is not connected now. Please try again. Its message: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    println!("Claude Code can use your notes now. Start a new Claude Code session and ask it about them.");
    Ok(())
}
