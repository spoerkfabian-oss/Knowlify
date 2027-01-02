use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::mpsc;

use knowlify_core::ink::{Notebook, Point, Stroke, Tool};
use knowlify_core::vault::Vault;

use super::*;
use crate::channel::{name_of, Keys, MAX_HEAD};
use crate::pair::{new_code, pair};

/// One end of a connection that needs no network.
struct End {
    tx: mpsc::Sender<Vec<u8>>,
    rx: mpsc::Receiver<Vec<u8>>,
    rest: Vec<u8>,
    /// Bytes until the connection breaks.
    left: usize,
}

fn line(left: usize) -> [End; 2] {
    let (a, b) = (mpsc::channel(), mpsc::channel());
    let end = |tx, rx| End {
        tx,
        rx,
        rest: Vec::new(),
        left,
    };
    [end(a.0, b.1), end(b.0, a.1)]
}

impl Read for End {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.rest.is_empty() {
            let Ok(next) = self.rx.recv() else {
                return Ok(0);
            };
            self.rest = next;
        }
        let count = self.rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&self.rest[..count]);
        self.rest.drain(..count);
        Ok(count)
    }
}

impl Write for End {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let broken = |_| io::Error::from(io::ErrorKind::BrokenPipe);
        self.left = self
            .left
            .checked_sub(bytes.len())
            .ok_or(())
            .map_err(broken)?;
        let sent = self.tx.send(bytes.to_vec());
        sent.map(|()| bytes.len()).map_err(|_| broken(()))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A device with a folder of notes.
struct Device {
    dir: tempfile::TempDir,
    keys: Keys,
    store: Store,
}

/// The time counts up with every round and look, so a test never needs the clock.
fn device() -> Device {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("notes")).unwrap();
    let keys = Keys::new().unwrap();
    let store = open(dir.path(), &keys);
    Device { dir, keys, store }
}

fn open(dir: &Path, keys: &Keys) -> Store {
    let vault = Vault::open(&dir.join("notes")).unwrap();
    Store::open(vault, name_of(keys.public()), &dir.join("memory"))
}

impl Device {
    fn file(&self, path: &str) -> std::path::PathBuf {
        self.dir.path().join("notes").join(path)
    }

    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        fs::create_dir_all(self.file(path).parent().unwrap()).unwrap();
        fs::write(self.file(path), bytes).unwrap();
    }

    fn delete(&self, path: &str) {
        fs::remove_file(self.file(path)).unwrap();
    }

    fn vault(&self) -> Vault {
        Vault::open(&self.dir.path().join("notes")).unwrap()
    }

    /// All notes and what they contain.
    fn notes(&self) -> BTreeMap<String, String> {
        let notes = self.vault().scan().map(|item| {
            let knowlify_core::vault::ScanItem::Note(note, _) = item else {
                panic!("{item:?}");
            };
            let bytes = self.vault().read(&note).unwrap().0;
            let text = String::from_utf8_lossy(&bytes).into_owned();
            (note.as_str().to_owned(), text)
        });
        notes.collect()
    }

    fn all(&self) -> String {
        let notes = self.notes().into_iter();
        let notes: Vec<_> = notes.map(|(path, text)| format!("{path}={text}")).collect();
        notes.join(" ")
    }

    fn bin(&self) -> Vec<String> {
        let bin = self.vault().deleted_notes().unwrap();
        bin.iter().map(|d| d.was.as_str().to_owned()).collect()
    }
}

use std::collections::BTreeMap;

/// One round over a connection that breaks after `left` bytes from either side.
fn round_with(a: &mut Device, b: &mut Device, left: usize) -> Result<[Report; 2], SyncError> {
    a.store.look(1).unwrap();
    b.store.look(1).unwrap();
    let [here, there] = line(left);
    let results = std::thread::scope(|scope| {
        let other = scope.spawn(move || {
            let mut channel = Channel::open(there, &b.keys, None, false)?;
            greet(&mut channel, "B", false)?;
            follow(&mut channel, &mut b.store, 7)
        });
        let result = (|| {
            let mut channel = Channel::open(here, &a.keys, None, true)?;
            assert_eq!(greet(&mut channel, " A\n", false)?, "B");
            lead(&mut channel, &mut a.store, 7)
        })();
        (result, other.join().unwrap())
    });
    Ok([results.0?, results.1?])
}

/// One round; both devices must be alike afterwards, and stay so.
fn round(a: &mut Device, b: &mut Device) -> [Report; 2] {
    let reports = round_with(a, b, usize::MAX).unwrap();
    assert_eq!(reports[0].problems, Vec::<String>::new());
    assert_eq!(a.notes(), b.notes());
    assert_eq!(a.store.digest(), b.store.digest());
    assert!(!a.store.look(9).unwrap() && !b.store.look(9).unwrap());
    assert!(plan(a.store.index(), b.store.index()).is_empty());
    reports
}

#[test]
fn notes_appear_change_move_and_disappear_on_the_other_device() {
    let (mut a, mut b) = (device(), device());
    a.write("Schule/Mathe.md", "1");
    a.write("same.md", "x");
    b.write("same.md", "x");
    b.write("Einkauf.md", "2");
    let [here, there] = round(&mut a, &mut b);
    assert_eq!(here.changed, ["Einkauf.md"]);
    assert_eq!(there.changed, ["Schule/Mathe.md"]);
    assert_eq!(a.all(), "Einkauf.md=2 Schule/Mathe.md=1 same.md=x");

    b.write("Schule/Mathe.md", "12");
    a.delete("same.md");
    round(&mut b, &mut a);
    assert_eq!(a.all(), "Einkauf.md=2 Schule/Mathe.md=12");
    assert_eq!((a.bin(), b.bin()), (vec![], vec!["same.md".to_owned()]));

    fs::rename(a.file("Schule"), a.file("Uni")).unwrap();
    let [_, there] = round(&mut a, &mut b);
    assert_eq!(there.changed, ["Schule/Mathe.md", "Uni/Mathe.md"]);
    assert_eq!(b.all(), "Einkauf.md=2 Uni/Mathe.md=12");
    assert_eq!(b.bin().len(), 1, "moved, not deleted");
    assert!(!b.file("Schule").exists());

    // Made again after it was deleted.
    b.write("same.md", "y");
    round(&mut a, &mut b);
    assert_eq!(a.notes()["same.md"], "y");
}

#[test]
fn texts_changed_on_both_devices_both_stay() {
    let (mut a, mut b) = (device(), device());
    a.write("a.md", "old");
    round(&mut a, &mut b);
    a.write("a.md", "here");
    b.write("a.md", "there");
    round(&mut a, &mut b);
    assert_eq!(b.all(), "a (copy).md=there a.md=here");
    a.write("a.md", "here!");
    round(&mut b, &mut a);
    assert_eq!(b.all(), "a (copy).md=there a.md=here!");
}

#[test]
fn what_was_written_beats_what_was_deleted() {
    for swap in [false, true] {
        let (mut a, mut b) = (device(), device());
        a.write("a.md", "old");
        round(&mut a, &mut b);
        a.delete("a.md");
        b.write("a.md", "new");
        if swap {
            round(&mut b, &mut a);
        } else {
            round(&mut a, &mut b);
        }
        assert_eq!(a.all(), "a.md=new");
    }
}

fn stroke(x: i32) -> Stroke {
    let point = Point {
        x,
        y: 0,
        pressure: 500,
        time: 0,
    };
    Stroke::new(Tool::Pen, [0, 0, 0, 255], 50, vec![point])
}

fn add(device: &Device, x: i32) {
    let path = device.file("Test.knowlify");
    let mut note = Notebook::from_bytes(&fs::read(&path).unwrap()).unwrap();
    let page = note.pages()[0].id.clone();
    note.add_stroke(&page, stroke(x), 5).unwrap();
    fs::write(path, note.to_bytes().unwrap()).unwrap();
}

#[test]
fn strokes_of_both_devices_are_put_together() {
    let (mut a, mut b) = (device(), device());
    a.write(
        "Test.knowlify",
        Notebook::new().unwrap().to_bytes().unwrap(),
    );
    round(&mut a, &mut b);
    add(&a, 1);
    add(&b, 2);
    add(&b, 3);
    round(&mut a, &mut b);
    let note = Notebook::from_bytes(&fs::read(b.file("Test.knowlify")).unwrap()).unwrap();
    assert_eq!(note.pages()[0].items().count(), 3);
    assert_eq!(a.notes().len(), 1);

    // Two notes that only have the same name.
    a.write("Neu.knowlify", Notebook::new().unwrap().to_bytes().unwrap());
    b.write("Neu.knowlify", Notebook::new().unwrap().to_bytes().unwrap());
    round(&mut a, &mut b);
    assert_eq!(a.notes().len(), 3);
}

#[test]
fn three_devices_agree_without_false_conflicts() {
    let (mut a, mut b, mut c) = (device(), device(), device());
    a.write("a.md", "1");
    a.write("b.md", "1");
    round(&mut a, &mut b);
    round(&mut b, &mut c);
    a.write("a.md", "2");
    a.delete("b.md");
    round(&mut a, &mut b);
    round(&mut c, &mut b);
    a.write("a.md", "3");
    round(&mut a, &mut c);
    assert_eq!(c.all(), "a.md=3");
    round(&mut b, &mut c);
    round(&mut b, &mut a);
    assert_eq!(a.all(), "a.md=3");
}

#[test]
fn a_broken_connection_loses_nothing() {
    let mut finished = 0;
    for left in (200..6000).step_by(130) {
        let (mut a, mut b) = (device(), device());
        a.write("a.md", "old");
        a.write("weg.md", "old");
        a.write("von.md", "move");
        round(&mut a, &mut b);
        a.write("a.md", "here");
        b.write("a.md", "there");
        b.write("neu.md", "neu");
        a.delete("weg.md");
        fs::rename(a.file("von.md"), a.file("nach.md")).unwrap();
        finished += usize::from(round_with(&mut a, &mut b, left).is_ok());
        // One of them forgets the unfinished round, as after a crash.
        a.store = open(a.dir.path(), &a.keys);
        a.store.look(3).unwrap();
        round(&mut b, &mut a);
        let texts: Vec<_> = a.notes().into_values().collect();
        for text in ["here", "there", "neu", "move"] {
            assert!(texts.iter().any(|t| t == text), "{left}: {texts:?}");
        }
    }
    assert!((1..40).contains(&finished), "{finished}");
}

#[test]
fn rounds_that_break_off_do_not_pile_up_copies() {
    let mut had_copy = false;
    for left in (200..3000).step_by(9) {
        let (mut a, mut b) = (device(), device());
        a.write("a.md", "old");
        round(&mut a, &mut b);
        a.write("a.md", "here");
        b.write("a.md", "there");
        for _ in 0..4 {
            if round_with(&mut a, &mut b, left).is_ok() {
                break;
            }
            had_copy |= a.notes().len() == 2 && b.notes().len() == 1;
        }
        round(&mut a, &mut b);
        assert_eq!(b.all(), "a (copy).md=there a.md=here", "{left}");
    }
    assert!(had_copy, "none broke off at the right place");
}

#[test]
fn a_missing_drive_is_no_deletion() {
    let (mut a, mut b) = (device(), device());
    a.write("a.md", "1");
    a.write("Schule/b.md", "2");
    round(&mut a, &mut b);
    // Another, empty drive in the same place.
    fs::rename(a.file(""), a.dir.path().join("unplugged")).unwrap();
    assert!(a.store.look(2).is_err());
    fs::create_dir(a.file("")).unwrap();
    round(&mut a, &mut b);
    assert_eq!(a.all(), "Schule/b.md=2 a.md=1");
    assert!(b.bin().is_empty());
}

#[test]
fn a_note_changed_during_the_round_is_left_alone() {
    let (mut a, mut b) = (device(), device());
    a.write("a.md", "1");
    round(&mut a, &mut b);
    a.store.look(2).unwrap();
    let old = Print::of(b"1");
    a.write("a.md", "typed");
    let version = Version::default();
    let put = a.store.put("a.md", Some(&old), b"2", version.clone());
    assert!(matches!(put, Err(StoreError::Changed(_))));
    assert!(a.store.put("a.md", None, b"2", version.clone()).is_err());
    assert!(a.store.delete("a.md", &old, version.clone(), 3).is_err());
    for bad in [
        "../x.md",
        ".knowlify-bin/1/a.md",
        "/x.md",
        "x.txt",
        "a/.git/x.md",
    ] {
        let put = a.store.put(bad, None, b"2", version.clone());
        assert!(matches!(put, Err(StoreError::BadName(_))), "{bad}");
    }
    assert_eq!(a.all(), "a.md=typed");
}

fn try_pair(typed: &str, shown: &str) -> [Result<Vec<u8>, SyncError>; 2] {
    let (a, b) = (Keys::new().unwrap(), Keys::new().unwrap());
    let [here, there] = line(usize::MAX);
    let connect = |end, keys: &Keys, code: &str, calls| {
        let mut channel = pair(end, keys, code, calls)?;
        greet(&mut channel, "X", false)?;
        Ok(channel.peer.clone())
    };
    let results = std::thread::scope(|scope| {
        let other = scope.spawn(|| connect(there, &b, shown, false));
        [connect(here, &a, typed, true), other.join().unwrap()]
    });
    if let [Ok(x), Ok(y)] = &results {
        assert_eq!((&x[..], &y[..]), (b.public(), a.public()));
    }
    results
}

#[test]
fn only_the_right_code_makes_two_devices_known() {
    assert!(try_pair("123 456", "123456").iter().all(Result::is_ok));
    assert!(try_pair("123457", "123456").iter().all(Result::is_err));
    let code = new_code().unwrap();
    assert!(code.len() == 6 && code.chars().all(|c| c.is_ascii_digit()));
}

#[test]
fn a_busy_device_says_so() {
    let (a, b) = (device(), device());
    let [here, there] = line(usize::MAX);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut channel = Channel::open(there, &b.keys, None, false).unwrap();
            greet(&mut channel, "B", true).unwrap();
        });
        let mut channel = Channel::open(here, &a.keys, None, true).unwrap();
        let result = greet(&mut channel, "A", false);
        assert!(matches!(result, Err(SyncError::Busy)));
    });
}

#[test]
fn far_too_long_messages_are_refused() {
    let (a, b) = (device(), device());
    let [here, there] = line(usize::MAX);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut channel = Channel::open(there, &b.keys, None, false).unwrap();
            let long = "x".repeat(MAX_HEAD);
            let sent = channel.send(&long, &[]);
            assert!(matches!(sent, Err(SyncError::Protocol)));
            // A message that only says how long it is.
            let mut sizes = [0; 16];
            sizes[..8].copy_from_slice(&(MAX_HEAD as u64 + 1).to_be_bytes());
            channel.send_bytes(&sizes).unwrap();
        });
        let mut channel = Channel::open(here, &a.keys, None, true).unwrap();
        let received = channel.receive::<String>();
        assert!(matches!(received, Err(SyncError::Protocol)));
    });
}

/// Random nonsense from a device that is known: nothing may crash or leave the folder of the notes.
#[test]
fn a_hostile_device_cannot_leave_the_folder() {
    let mut dice = 0x2545_f491_4f6c_dd1d_u64;
    let mut roll = |sides: usize| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        (dice % sides as u64) as usize
    };
    let mut b = device();
    fs::write(b.dir.path().join("secret.md"), "secret").unwrap();
    b.write("a.md", "a");
    b.write("F/b.md", "b");
    b.store.look(1).unwrap();
    let paths = [
        "a.md",
        "F/b.md",
        "F",
        "F/c.md",
        "../secret.md",
        "/etc/passwd",
        "F/../../secret.md",
        "",
        "C:\\x.md",
        ".knowlify/x.md",
        ".knowlify/../../x.md",
        "a.md/x.md",
        "x\0.md",
        "NUL.md",
        "..",
        "\\\\host\\share\\x.md",
        "A.MD",
        "F/.md",
        "a.md\n",
        "F//c.md",
        "./a.md",
        "memory",
        "ü.knowlify",
    ];
    for _ in 0..40 {
        let [here, there] = line(usize::MAX);
        let (keys, other) = (Keys::new().unwrap(), &mut b);
        std::thread::scope(|scope| {
            let store = &mut other.store;
            let mine = &other.keys;
            scope.spawn(move || {
                let mut channel = Channel::open(there, mine, None, false)?;
                follow(&mut channel, store, 7)
            });
            let mut channel = Channel::open(here, &keys, None, true).unwrap();
            for _ in 0..30 {
                let (one, two) = (paths[roll(paths.len())], paths[roll(paths.len())]);
                let content: &[u8] = [&b"a"[..], b"b", b"", b"\xff\xfe"][roll(4)];
                let print = Print::of([&b"a"[..], b"b", b""][roll(3)]);
                let mut version = Version::default();
                version.changed_by("x", i64::MAX);
                version.changed_by("x", i64::MAX);
                let message = match roll(8) {
                    0 | 1 => Message::Put {
                        path: one.to_owned(),
                        old: (roll(2) == 0).then_some(print),
                        version,
                    },
                    2 => Message::Delete {
                        path: one.to_owned(),
                        old: print,
                        version,
                    },
                    3 | 4 => Message::Move {
                        from: one.to_owned(),
                        to: two.to_owned(),
                        print,
                        versions: [version.clone(), version],
                    },
                    5 => Message::Agree(vec![(one.to_owned(), print, version)]),
                    6 => Message::Get {
                        path: one.to_owned(),
                        print,
                    },
                    _ => Message::List,
                };
                channel.send(&message, content).unwrap();
                channel.receive::<Message>().unwrap();
            }
            // And one that is none: the round ends.
            let _ = channel.send(&"nonsense", &[0xff; 9]);
            assert!(channel.receive::<Message>().is_err());
        });
        b.store.look(2).unwrap();
    }
    let secret = fs::read_to_string(b.dir.path().join("secret.md")).unwrap();
    assert_eq!(secret, "secret");
    let mut beside: Vec<_> = fs::read_dir(b.dir.path())
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "memory")
        .collect();
    beside.sort();
    assert_eq!(beside, ["notes", "secret.md"]);
}
