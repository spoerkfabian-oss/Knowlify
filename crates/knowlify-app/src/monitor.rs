//! Lets Timesaver, the owner's profiler, watch how long Knowlify's work takes.
//!
//! While it is on, a thread looks once a second for Timesaver on this computer (`127.0.0.1`). Apart
//! from the last seconds, kept on this computer for the case of a crash, nothing is recorded until it is open. The names of the measured stretches are fixed: no titles, texts or
//! paths of notes are ever sent.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use trace_client::Session;

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
/// Goes up whenever a session starts or stops; 0 = there never was one.
static CHANGES: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// The value of `CHANGES` this thread is registered for.
    static KNOWN: Cell<u64> = const { Cell::new(0) };
}

/// Tells Timesaver whose numbers these are. Call it once, before the first [`set`].
pub fn introduce() {
    let program = std::env::current_exe().ok();
    let build = program.and_then(|p| std::fs::read_to_string(p.with_file_name("build.txt")).ok());
    trace_client::set_program("Knowlify", build_of(build.as_deref()));
}

/// The number in `build.txt`, which only installed versions have beside them.
fn build_of(file: Option<&str>) -> &str {
    let number = file.unwrap_or_default().trim();
    let is_number = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    if is_number {
        number
    } else {
        "own"
    }
}

/// Starts or stops the measuring. Returns at once.
pub fn set(on: bool) {
    let old = {
        let mut session = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
        if session.is_some() == on {
            return;
        }
        // The last seconds before a crash stay on this computer, in Timesaver's folder.
        if on {
            trace_client::enable_crash_memory();
        } else {
            trace_client::disable_crash_memory();
        }
        // Without it Knowlify works all the same.
        let new = on.then(|| Session::live().ok()).flatten();
        let old = std::mem::replace(&mut *session, new);
        CHANGES.fetch_add(1, Ordering::Release);
        old
    };
    if let Some(old) = old {
        // Can wait a second for Timesaver.
        std::thread::spawn(move || drop(old));
    }
}

/// Ends the measuring when the program ends, which otherwise looks like a crash. Can wait a second.
pub fn finish() {
    let old = SESSION
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    drop(old);
}

/// Whether Timesaver can watch.
pub fn is_on() -> bool {
    let session = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
    session.is_some()
}

/// Has the current thread measured under `name`. Costs next to nothing if it is already.
pub fn thread(name: &str) {
    let changes = CHANGES.load(Ordering::Acquire);
    if KNOWN.replace(changes) != changes {
        let session = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(session) = &*session {
            session.handle().register_thread(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_build_is_a_number_or_our_own() {
        assert_eq!(build_of(Some("11\n")), "11");
        for file in [None, Some(""), Some("not a number")] {
            assert_eq!(build_of(file), "own");
        }
    }
}
