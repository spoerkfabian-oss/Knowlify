//! Lets Timesaver, the owner's profiler, watch how long Knowlify's work takes.
//!
//! While it is on, a thread looks once a second for Timesaver on this computer (`127.0.0.1`). Nothing
//! is recorded until it is open. The names of the measured stretches are fixed: no titles, texts or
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

/// Starts or stops the measuring. Returns at once.
pub fn set(on: bool) {
    let old = {
        let mut session = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
        if session.is_some() == on {
            return;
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
