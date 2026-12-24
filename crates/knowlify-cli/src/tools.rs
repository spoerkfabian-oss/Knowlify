//! The tools, the same for the command line and for MCP.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{bail, Context as _};
use knowlify_core::path::{NoteKind, NotePath};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::notes::{vault_folder, Notes};

/// Most characters `read_notes` returns per call.
const MAX_READ: usize = 100_000;

/// What a tool does to the notes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Nothing.
    Reads,
    /// Only adds.
    Adds,
    /// May replace text.
    Changes,
}

/// One tool.
pub struct Tool {
    /// Its name.
    pub name: &'static str,
    /// What it does.
    pub about: &'static str,
    /// What it does to the notes.
    pub effect: Effect,
    /// JSON schema of the arguments' `properties`.
    pub properties: Value,
    /// Arguments that must be there.
    pub required: &'static [&'static str],
}

/// What an assistant should know before it starts.
pub const GUIDE: &str = "\
Knowlify keeps notes as Markdown files in one folder. Name notes by their path inside it, for example \
Projects/Idea.md. Notes use #tags and [[links]] to other notes (name without .md). Search before you \
create a note. For small changes use edit_note or append_to_note; replace_note is for rewriting a whole \
note. Handwritten notes (.knowlify) are listed, but their content cannot be read yet. Notes cannot be deleted or renamed here: ask the user to do that. If a note is open in Knowlify \
with unsaved text, Knowlify asks the user which version to keep.";

/// All tools.
pub fn tools() -> Vec<Tool> {
    let note = json!({"type": "string", "description": "Path inside the notes folder, e.g. Projects/Idea.md"});
    let tool = |name, about, effect, properties, required| Tool {
        name,
        about,
        effect,
        properties,
        required,
    };
    vec![
        tool("get_status", "The notes folder and the number of notes.", Effect::Reads, json!({}), &[]),
        tool(
            "search_notes",
            "Finds notes that contain every word and #tag of the query (case does not matter, parts of words \
             count), with the matching lines. Without a query: all notes.",
            Effect::Reads,
            json!({
                "query": {"type": "string", "description": "Words and #tags, separated by spaces"},
                "folder": {"type": "string", "description": "Only notes below this folder"},
                "limit": {"type": "integer", "default": 50},
                "offset": {"type": "integer", "default": 0}
            }),
            &[],
        ),
        tool(
            "read_notes",
            "The text of one or more notes.",
            Effect::Reads,
            json!({
                "notes": {"type": "array", "items": note, "description": "Paths of the notes"},
                "from_line": {"type": "integer", "default": 1, "description": "To go on in a long note"}
            }),
            &["notes"],
        ),
        tool("list_tags", "All #tags with the number of notes that have them.", Effect::Reads, json!({}), &[]),
        tool(
            "list_links",
            "The notes a note links to, its links without a note, and the notes that link to it.",
            Effect::Reads,
            json!({"note": note}),
            &["note"],
        ),
        tool(
            "create_note",
            "Creates a note, with its folders. Never replaces an existing one.",
            Effect::Adds,
            json!({"note": note, "text": {"type": "string", "description": "Markdown"}}),
            &["note", "text"],
        ),
        tool(
            "append_to_note",
            "Adds text at the end of a note.",
            Effect::Adds,
            json!({"note": note, "text": {"type": "string", "description": "Markdown"}}),
            &["note", "text"],
        ),
        tool(
            "edit_note",
            "Replaces a passage of a note.",
            Effect::Changes,
            json!({
                "note": note,
                "old_text": {"type": "string", "description": "Copied exactly; must occur once unless all is set"},
                "new_text": {"type": "string"},
                "all": {"type": "boolean", "default": false}
            }),
            &["note", "old_text", "new_text"],
        ),
        tool(
            "replace_note",
            "Replaces the whole text of a note that was read before.",
            Effect::Changes,
            json!({
                "note": note,
                "text": {"type": "string", "description": "Markdown"},
                "version": {"type": "string", "description": "From read_notes; refused if the note changed since"}
            }),
            &["note", "text", "version"],
        ),
        tool(
            "show_note",
            "Opens a note in a new Knowlify window for the user.",
            Effect::Reads,
            json!({"note": note}),
            &["note"],
        ),
    ]
}

/// The JSON schema of a tool's arguments.
pub fn schema(tool: &Tool) -> Value {
    json!({
        "type": "object",
        "properties": tool.properties,
        "required": tool.required,
        "additionalProperties": false
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    #[serde(default)]
    query: String,
    #[serde(default)]
    folder: String,
    #[serde(default = "fifty")]
    limit: usize,
    #[serde(default)]
    offset: usize,
}

fn fifty() -> usize {
    50
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    notes: Vec<String>,
    #[serde(default = "one")]
    from_line: usize,
}

fn one() -> usize {
    1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OneNote {
    note: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Write {
    note: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    note: String,
    old_text: String,
    new_text: String,
    #[serde(default)]
    all: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replace {
    note: String,
    text: String,
    version: String,
}

fn arguments<T: DeserializeOwned>(arguments: Map<String, Value>) -> anyhow::Result<T> {
    serde_json::from_value(Value::Object(arguments)).context("Wrong arguments")
}

/// An existing note; `.md` may be left out.
fn existing(name: &str) -> anyhow::Result<NotePath> {
    NotePath::existing(name)
        .or_else(|_| NotePath::existing(&format!("{name}.md")))
        .with_context(|| format!("{name:?} is no note"))
}

/// An existing text note.
fn text_note(name: &str) -> anyhow::Result<NotePath> {
    let note = existing(name)?;
    if note.kind() == NoteKind::Pen {
        bail!("{note} is handwritten; only its name can be used here so far.");
    }
    Ok(note)
}

fn paths(notes: &[NotePath]) -> Vec<&str> {
    notes.iter().map(NotePath::as_str).collect()
}

/// Carries out tools in one vault.
pub struct Session {
    /// The folder given on the command line.
    vault: Option<PathBuf>,
    notes: Option<Notes>,
}

impl Session {
    /// Works in `vault`, or else in the folder that is open last in Knowlify at each call.
    pub fn new(vault: Option<PathBuf>) -> Self {
        Session { vault, notes: None }
    }

    fn notes(&mut self) -> anyhow::Result<&mut Notes> {
        let root = std::path::absolute(vault_folder(self.vault.as_deref())?)?;
        if self.notes.as_ref().is_none_or(|n| n.root() != root) {
            self.notes = Some(Notes::open(&root)?);
        }
        self.notes.as_mut().context("the notes are open")
    }

    /// The vault as it is on disk now.
    fn fresh(&mut self) -> anyhow::Result<&Notes> {
        let notes = self.notes()?;
        notes.refresh();
        Ok(notes)
    }

    /// Runs the tool `name`.
    pub fn call(&mut self, name: &str, args: Map<String, Value>) -> anyhow::Result<Value> {
        match name {
            "get_status" => {
                let Nothing {} = arguments(args)?;
                let notes = self.fresh()?;
                Ok(json!({
                    "folder": notes.root().display().to_string(),
                    "notes": notes.len(),
                    "unreadable": notes.unreadable
                }))
            }
            "search_notes" => {
                let a: Search = arguments(args)?;
                let notes = self.fresh()?;
                let hits = notes.search(&a.query, &a.folder);
                let list: Vec<Value> = hits
                    .iter()
                    .skip(a.offset)
                    .take(a.limit)
                    .map(|hit| {
                        let mut entry = json!({"note": hit.note.as_str()});
                        if !hit.tags.is_empty() {
                            entry["tags"] = json!(hit.tags);
                        }
                        if !hit.lines.is_empty() {
                            let lines = hit.lines.iter().map(|(n, line)| format!("{n}: {line}"));
                            entry["lines"] = lines.collect();
                        }
                        entry
                    })
                    .collect();
                let mut result = json!({"found": hits.len(), "notes": list});
                if notes.unreadable > 0 {
                    result["unreadable"] = json!(notes.unreadable);
                }
                Ok(result)
            }
            "read_notes" => self.read(&arguments(args)?),
            "list_tags" => {
                let Nothing {} = arguments(args)?;
                Ok(json!({"tags": self.fresh()?.tags()}))
            }
            "list_links" => {
                let a: OneNote = arguments(args)?;
                let links = self.fresh()?.links(&existing(&a.note)?)?;
                Ok(json!({
                    "links_to": paths(&links.to),
                    "without_note": links.missing,
                    "linked_from": paths(&links.from)
                }))
            }
            "create_note" => {
                let a: Write = arguments(args)?;
                let note = NotePath::for_new(&a.note, NoteKind::Text)?;
                self.notes()?.create(&note, &a.text)?;
                Ok(json!({"created": note.as_str()}))
            }
            "append_to_note" => {
                let a: Write = arguments(args)?;
                let note = text_note(&a.note)?;
                self.notes()?.append(&note, &a.text)?;
                Ok(json!({"saved": note.as_str()}))
            }
            "edit_note" => {
                let a: Edit = arguments(args)?;
                let note = text_note(&a.note)?;
                self.notes()?.edit(&note, &a.old_text, &a.new_text, a.all)?;
                Ok(json!({"saved": note.as_str()}))
            }
            "replace_note" => {
                let a: Replace = arguments(args)?;
                let note = text_note(&a.note)?;
                self.notes()?.replace(&note, &a.text, &a.version)?;
                Ok(json!({"saved": note.as_str()}))
            }
            "show_note" => {
                let a: OneNote = arguments(args)?;
                let note = existing(&a.note)?;
                let notes = self.notes()?;
                notes.read(&note)?;
                show(notes, &note)?;
                Ok(json!({"shown": note.as_str()}))
            }
            _ => bail!("There is no tool {name:?}."),
        }
    }

    fn read(&mut self, a: &Read) -> anyhow::Result<Value> {
        let notes = self.notes()?;
        let mut left = MAX_READ;
        let mut list = Vec::new();
        for name in &a.notes {
            let entry = text_note(name).and_then(|note| Ok((notes.read(&note)?, note)));
            // One wrong name does not hide the other notes.
            let ((text, version), note) = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    list.push(json!({"note": name, "error": format!("{e:#}")}));
                    continue;
                }
            };
            let first = a.from_line.max(1);
            let mut shown = String::new();
            let mut cut = None;
            for (i, line) in text.split_inclusive('\n').enumerate().skip(first - 1) {
                let length = line.chars().count();
                if length > MAX_READ && left == MAX_READ {
                    shown.extend(line.chars().take(MAX_READ));
                    left = 0;
                    cut = Some(format!(
                        "the rest of line {} is too long to be shown; go on with from_line {}",
                        i + 1,
                        i + 2
                    ));
                    break;
                }
                if length > left {
                    cut = Some(format!("too long; go on with from_line {}", i + 1));
                    break;
                }
                shown.push_str(line);
                left -= length;
            }
            let mut entry = json!({"note": note.as_str(), "text": shown});
            match cut {
                Some(cut) => entry["cut"] = json!(cut),
                // Only who saw the whole text may replace it.
                None if first == 1 => entry["version"] = json!(version),
                None => {}
            }
            list.push(entry);
        }
        Ok(json!({"notes": list}))
    }
}

/// Starts the window with this note.
fn show(notes: &Notes, note: &NotePath) -> anyhow::Result<()> {
    let name = format!("knowlify{}", std::env::consts::EXE_SUFFIX);
    let program = std::env::current_exe()?.with_file_name(name);
    if !program.is_file() {
        bail!("Knowlify was not found next to this program.");
    }
    let mut child = Command::new(program)
        .arg("--vault")
        .arg(notes.root())
        .args(["--open", note.as_str()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Knowlify could not be started")?;
    // Collects the finished process on Linux.
    std::thread::spawn(move || child.wait());
    Ok(())
}
