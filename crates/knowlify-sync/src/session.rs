//! One round of making two devices alike. One device leads: it compares and decides. The other one only does
//! what it is asked, and checks every time that the note is still in the state the leader knows.

use std::collections::BTreeSet;
use std::sync::Arc;

use knowlify_core::ink::Notebook;
use knowlify_core::path::{NoteKind, NotePath};
use serde::{Deserialize, Serialize};

use crate::channel::{Channel, Stream};
use crate::plan::{plan, Side, Step};
use crate::store::{Index, Print, Store, StoreError};
use crate::version::Version;
use crate::SyncError;

/// Raised when old programs can no longer take part.
const PROTOCOL: u32 = 1;

/// Longest name of a device.
const MAX_NAME: usize = 40;

/// What the devices say to each other. `Put` and `Content` come with the note.
#[derive(Debug, Serialize, Deserialize)]
enum Message {
    Hello {
        protocol: u32,
        name: String,
    },
    Busy,
    List,
    Notes(Index),
    Get {
        path: String,
        print: Print,
    },
    Content,
    Put {
        path: String,
        old: Option<Print>,
        version: Version,
    },
    Delete {
        path: String,
        old: Print,
        version: Version,
    },
    Move {
        from: String,
        to: String,
        print: Print,
        versions: [Version; 2],
    },
    Agree(Vec<(String, Print, Version)>),
    Ok,
    Failed(String),
    Done,
}

/// What a round did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Notes that changed on this device, also those that are gone.
    pub changed: Vec<String>,
    /// How many notes were sent, or changed on the other device in another way.
    pub sent: usize,
    /// What did not work, for the user. The next round tries again.
    pub problems: Vec<String>,
}

fn clean(name: &str) -> String {
    let name = name.trim().chars().filter(|c| !c.is_control());
    name.take(MAX_NAME).collect()
}

/// Says hello and returns the other device's name. Both sides do this first. `is_busy` = this device cannot
/// take part now.
pub fn greet<S: Stream>(
    channel: &mut Channel<S>,
    name: &str,
    is_busy: bool,
) -> Result<String, SyncError> {
    let hello = Message::Hello {
        protocol: PROTOCOL,
        name: clean(name),
    };
    channel.send(if is_busy { &Message::Busy } else { &hello }, &[])?;
    match channel.receive()?.0 {
        Message::Hello { protocol, name } if protocol == PROTOCOL => Ok(clean(&name)),
        Message::Hello { .. } => Err(SyncError::OtherVersion),
        Message::Busy => Err(SyncError::Busy),
        _ => Err(SyncError::Protocol),
    }
}

/// The leader's side of a connection.
struct Leader<'a, S> {
    channel: &'a mut Channel<S>,
    store: &'a mut Store,
    now: i64,
    report: Report,
    /// Contents both have, with the version the other device must learn at the end.
    agreed: Vec<(String, Print, Version)>,
}

/// Why a step did not work: the connection is of no use any more, or only this note is concerned.
enum Trouble {
    Connection(SyncError),
    Note(String),
}

impl From<SyncError> for Trouble {
    fn from(error: SyncError) -> Self {
        Trouble::Connection(error)
    }
}

impl From<StoreError> for Trouble {
    fn from(error: StoreError) -> Self {
        Trouble::Note(error.to_string())
    }
}

/// Makes both devices alike. The other side must run [`follow`].
pub fn lead<S: Stream>(
    channel: &mut Channel<S>,
    store: &mut Store,
    now: i64,
) -> Result<Report, SyncError> {
    channel.send(&Message::List, &[])?;
    let Message::Notes(there) = channel.receive()?.0 else {
        return Err(SyncError::Protocol);
    };
    let steps = plan(store.index(), &there);
    let mut leader = Leader {
        channel,
        store,
        now,
        report: Report::default(),
        agreed: Vec::new(),
    };
    for step in steps {
        match leader.step(step) {
            Ok(()) => {}
            Err(Trouble::Note(problem)) => leader.report.problems.push(problem),
            Err(Trouble::Connection(e)) => return Err(e),
        }
    }
    let agreed = std::mem::take(&mut leader.agreed);
    if !agreed.is_empty() {
        leader.channel.send(&Message::Agree(agreed), &[])?;
        leader.channel.receive::<Message>()?;
    }
    leader.channel.send(&Message::Done, &[])?;
    Ok(leader.report)
}

impl<S: Stream> Leader<'_, S> {
    fn ask(&mut self, message: &Message, body: &[u8]) -> Result<Vec<u8>, Trouble> {
        self.channel.send(message, body)?;
        match self.channel.receive()? {
            (Message::Ok | Message::Content, body) => Ok(body),
            (Message::Failed(problem), _) => Err(Trouble::Note(problem)),
            _ => Err(SyncError::Protocol.into()),
        }
    }

    fn get(&mut self, path: &str, print: &Print) -> Result<Vec<u8>, Trouble> {
        let (path, print) = (path.to_owned(), print.clone());
        let bytes = self.ask(
            &Message::Get {
                path,
                print: print.clone(),
            },
            &[],
        )?;
        if Print::of(&bytes) != print {
            return Err(SyncError::Protocol.into());
        }
        Ok(bytes)
    }

    fn put(
        &mut self,
        path: &str,
        old: Option<Print>,
        bytes: &[u8],
        version: Version,
    ) -> Result<(), Trouble> {
        let path = path.to_owned();
        self.ask(&Message::Put { path, old, version }, bytes)?;
        self.report.sent += 1;
        Ok(())
    }

    fn step(&mut self, step: Step) -> Result<(), Trouble> {
        match step {
            Step::Copy {
                path,
                to: Side::There,
                old,
                new,
                version,
            } => {
                let bytes = self.store.read(&path, &new)?;
                self.put(&path, old, &bytes, version.clone())?;
                // The versions may have been joined.
                self.store.agree(&path, &new, version);
            }
            Step::Copy {
                path,
                to: Side::Here,
                old,
                new,
                version,
            } => {
                let bytes = self.get(&path, &new)?;
                self.store
                    .put(&path, old.as_ref(), &bytes, version.clone())?;
                self.report.changed.push(path.clone());
                self.agreed.push((path, new, version));
            }
            Step::Delete {
                path,
                on: Side::There,
                old,
                version,
            } => {
                self.ask(&Message::Delete { path, old, version }, &[])?;
                self.report.sent += 1;
            }
            Step::Delete {
                path,
                on: Side::Here,
                old,
                version,
            } => {
                self.store.delete(&path, &old, version, self.now)?;
                self.report.changed.push(path);
            }
            Step::Move {
                from,
                to,
                on: Side::There,
                print,
                versions,
            } => {
                let message = Message::Move {
                    from,
                    to,
                    print,
                    versions,
                };
                self.ask(&message, &[])?;
                self.report.sent += 1;
            }
            Step::Move {
                from,
                to,
                on: Side::Here,
                print,
                versions,
            } => {
                self.store.rename(&from, &to, &print, versions)?;
                self.report.changed.extend([from, to]);
            }
            Step::Both {
                path,
                here,
                there,
                version,
            } => self.keep_both(&path, &here, there, version)?,
            Step::Agree {
                path,
                print,
                version,
            } => {
                self.store.agree(&path, &print, version.clone());
                self.agreed.push((path, print, version));
            }
        }
        Ok(())
    }

    /// Both devices changed the note: strokes are put together; of a text both versions stay.
    fn keep_both(
        &mut self,
        path: &str,
        here: &Print,
        there: Print,
        mut version: Version,
    ) -> Result<(), Trouble> {
        let mine = self.store.read(path, here)?;
        let theirs = self.get(path, &there)?;
        version.changed_by(self.store.device(), self.now);
        let result: Arc<[u8]> = match merged(path, &mine, &theirs) {
            Some(both) => both.into(),
            None => {
                // First of all, so that nothing is replaced before its copy is safe.
                // A copy that was there already is exchanged like any other note.
                if let Some(copy) = self.store.put_copy(path, &theirs, self.now)? {
                    self.report.changed.push(copy.clone());
                    if let Some(entry) = self.store.index().get(&copy).cloned() {
                        self.put(&copy, None, &theirs, entry.version)?;
                    }
                }
                mine.clone()
            }
        };
        if result != mine {
            self.store.put(path, Some(here), &result, version.clone())?;
            self.report.changed.push(path.to_owned());
        }
        self.store.agree(path, &Print::of(&result), version.clone());
        self.put(path, Some(there), &result, version)
    }
}

/// Two versions of a pen note in one; `None` if they cannot be put together.
fn merged(path: &str, mine: &[u8], theirs: &[u8]) -> Option<Vec<u8>> {
    if NotePath::existing(path).ok()?.kind() != NoteKind::Pen {
        return None;
    }
    let mut mine = Notebook::from_bytes(mine).ok()?;
    let theirs = Notebook::from_bytes(theirs).ok()?;
    if !mine.is_same_note(&theirs) {
        return None;
    }
    mine.merge(theirs);
    mine.to_bytes().ok()
}

/// Does what the leader asks for until it is done.
pub fn follow<S: Stream>(
    channel: &mut Channel<S>,
    store: &mut Store,
    now: i64,
) -> Result<Report, SyncError> {
    let mut changed = BTreeSet::new();
    let mut report = Report::default();
    loop {
        let (message, body) = channel.receive()?;
        let done = match message {
            Message::Done => break,
            Message::List => {
                channel.send(&Message::Notes(store.index().clone()), &[])?;
                continue;
            }
            Message::Get { path, print } => match store.read(&path, &print) {
                Ok(bytes) => {
                    channel.send(&Message::Content, &bytes)?;
                    report.sent += 1;
                    continue;
                }
                Err(e) => Err(e),
            },
            Message::Put { path, old, version } => {
                let result = store.put(&path, old.as_ref(), &body, version);
                result.map(|()| vec![path])
            }
            Message::Delete { path, old, version } => {
                let result = store.delete(&path, &old, version, now);
                result.map(|()| vec![path])
            }
            Message::Move {
                from,
                to,
                print,
                versions,
            } => {
                let result = store.rename(&from, &to, &print, versions);
                result.map(|()| vec![from, to])
            }
            Message::Agree(notes) => {
                for (path, print, version) in notes {
                    store.agree(&path, &print, version);
                }
                Ok(Vec::new())
            }
            _ => return Err(SyncError::Protocol),
        };
        match done {
            Ok(paths) => {
                changed.extend(paths);
                channel.send(&Message::Ok, &[])?;
            }
            Err(e) => {
                channel.send(&Message::Failed(e.to_string()), &[])?;
                report.problems.push(e.to_string());
            }
        }
    }
    report.changed = changed.into_iter().collect();
    Ok(report)
}

#[cfg(test)]
mod tests;
