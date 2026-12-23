//! Functions that the Android app calls (`Core.kt`). Each one only translates between Java and
//! [`session`]. Errors and panics become a Java `CoreException` with a text for the user.
//!
//! Open vaults and notes are numbers for Java, looked up in a table here. A wrong or closed number
//! gives an error, never a crash.

pub mod session;

use std::any::Any;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use jni::objects::{JClass, JFloatArray, JLongArray, JString};
use jni::sys::{jbyteArray, jfloat, jint, jlong, jobjectArray, jstring};
use jni::JNIEnv;
use knowlify_core::vault::Vault;

use session::{Error, Session};

/// The Java exception thrown for every failure.
const EXCEPTION: &str = "io/github/spoerkfabian/knowlify/CoreException";

/// Open things by number.
struct Table<T>(Mutex<(jlong, HashMap<jlong, Arc<T>>)>);

impl<T> Table<T> {
    fn new() -> Self {
        Table(Mutex::new((0, HashMap::new())))
    }

    fn add(&self, value: T) -> jlong {
        let mut table = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        table.0 += 1;
        let number = table.0;
        table.1.insert(number, Arc::new(value));
        number
    }

    fn get(&self, number: jlong) -> Result<Arc<T>, Failure> {
        let table = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        table
            .1
            .get(&number)
            .cloned()
            .ok_or(Failure::Core(Error::Closed))
    }

    fn remove(&self, number: jlong) {
        let mut table = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        table.1.remove(&number);
    }
}

static VAULTS: LazyLock<Table<Vault>> = LazyLock::new(Table::new);
static NOTES: LazyLock<Table<Session>> = LazyLock::new(Table::new);

/// Why a call failed.
enum Failure {
    Core(Error),
    Java(jni::errors::Error),
}

impl<E: Into<Error>> From<E> for Failure {
    fn from(e: E) -> Self {
        Failure::Core(e.into())
    }
}

/// Runs `call`; a failure or panic is thrown in Java, and `T`'s default is returned.
fn run<'a, T>(
    env: &mut JNIEnv<'a>,
    otherwise: T,
    call: impl FnOnce(&mut JNIEnv<'a>) -> Result<T, Failure>,
) -> T {
    let message = match catch_unwind(AssertUnwindSafe(|| call(env))) {
        Ok(Ok(value)) => return value,
        Ok(Err(Failure::Core(e))) => e.to_string(),
        // Java has already thrown its own exception.
        Ok(Err(Failure::Java(jni::errors::Error::JavaException))) => return otherwise,
        Ok(Err(Failure::Java(e))) => format!("Internal error: {e}"),
        Err(panic) => format!("Internal error: {}", panic_text(&*panic)),
    };
    // If even this fails, Java is out of memory and has its own exception.
    let _ = env.throw_new(EXCEPTION, message);
    otherwise
}

fn panic_text(panic: &(dyn Any + Send)) -> &str {
    panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("unknown")
}

fn text(env: &mut JNIEnv<'_>, string: &JString<'_>) -> Result<String, Failure> {
    env.get_string(string)
        .map(Into::into)
        .map_err(Failure::Java)
}

fn page_number(page: jint) -> Result<usize, Failure> {
    usize::try_from(page).map_err(|_| Failure::Core(Error::BadStroke))
}

fn as_page(page: Option<usize>) -> jint {
    page.and_then(|p| jint::try_from(p).ok()).unwrap_or(-1)
}

/// Defines a function of the Kotlin object `Core`.
macro_rules! export {
    ($(#[$doc:meta])* fn $name:ident($env:ident $(, $arg:ident: $type:ty)*) -> $ret:ty, $otherwise:expr, $body:block) => {
        $(#[$doc])*
        #[allow(unsafe_code, non_snake_case)] // Java finds the function by this name
        #[no_mangle]
        pub extern "system" fn $name<'a>(mut env: JNIEnv<'a>, _class: JClass<'a> $(, $arg: $type)*) -> $ret {
            run(&mut env, $otherwise, |$env| $body)
        }
    };
}

export! {
    /// Opens the vault folder; returns its number.
    fn Java_io_github_spoerkfabian_knowlify_Core_openVault(env, path: JString<'a>) -> jlong, 0, {
        let path = text(env, &path)?;
        Ok(VAULTS.add(session::open_vault(&path)?))
    }
}

export! {
    /// The pen notes, newest first, each as `<milliseconds>/<path>`.
    fn Java_io_github_spoerkfabian_knowlify_Core_list(env, vault: jlong) -> jobjectArray, std::ptr::null_mut(), {
        let notes = session::list(&*VAULTS.get(vault)?);
        let array = env
            .new_object_array(notes.len() as jint, "java/lang/String", JString::default())
            .map_err(Failure::Java)?;
        for (i, note) in notes.iter().enumerate() {
            let line = env
                .new_string(format!("{}/{}", note.modified, note.path))
                .map_err(Failure::Java)?;
            env.set_object_array_element(&array, i as jint, &line)
                .map_err(Failure::Java)?;
            env.delete_local_ref(line).map_err(Failure::Java)?;
        }
        Ok(array.into_raw())
    }
}

export! {
    /// Creates a pen note; returns its path.
    fn Java_io_github_spoerkfabian_knowlify_Core_create(env, vault: jlong, name: JString<'a>) -> jstring, std::ptr::null_mut(), {
        let name = text(env, &name)?;
        let path = session::create(&*VAULTS.get(vault)?, &name)?;
        Ok(env.new_string(path).map_err(Failure::Java)?.into_raw())
    }
}

export! {
    /// Opens a pen note; returns its number.
    fn Java_io_github_spoerkfabian_knowlify_Core_openNote(env, vault: jlong, path: JString<'a>) -> jlong, 0, {
        let path = text(env, &path)?;
        Ok(NOTES.add(Session::open(&*VAULTS.get(vault)?, &path)?))
    }
}

export! {
    /// Forgets an open note. Save first.
    fn Java_io_github_spoerkfabian_knowlify_Core_closeNote(_env, note: jlong) -> (), (), {
        NOTES.remove(note);
        Ok(())
    }
}

export! {
    /// Number of pages.
    fn Java_io_github_spoerkfabian_knowlify_Core_pageCount(_env, note: jlong) -> jint, 0, {
        Ok(NOTES.get(note)?.page_count() as jint)
    }
}

export! {
    /// See [`Session::page`].
    fn Java_io_github_spoerkfabian_knowlify_Core_page(env, note: jlong, page: jint) -> jbyteArray, std::ptr::null_mut(), {
        let bytes = NOTES.get(note)?.page(page_number(page)?);
        Ok(env.byte_array_from_slice(&bytes).map_err(Failure::Java)?.into_raw())
    }
}

export! {
    /// See [`Session::add_stroke`].
    fn Java_io_github_spoerkfabian_knowlify_Core_addStroke(env, note: jlong, page: jint, tool: jint, argb: jint, width: jfloat, points: JFloatArray<'a>) -> jlong, 0, {
        let len = env.get_array_length(&points).map_err(Failure::Java)?;
        let mut numbers = vec![0.0; len as usize];
        env.get_float_array_region(&points, 0, &mut numbers).map_err(Failure::Java)?;
        Ok(NOTES.get(note)?.add_stroke(page_number(page)?, tool, argb, width, &numbers)?)
    }
}

export! {
    /// Removes strokes as one step.
    fn Java_io_github_spoerkfabian_knowlify_Core_erase(env, note: jlong, page: jint, ids: JLongArray<'a>) -> (), (), {
        let len = env.get_array_length(&ids).map_err(Failure::Java)?;
        let mut numbers = vec![0; len as usize];
        env.get_long_array_region(&ids, 0, &mut numbers).map_err(Failure::Java)?;
        NOTES.get(note)?.erase(page_number(page)?, &numbers);
        Ok(())
    }
}

export! {
    /// Adds an empty page as number `at`.
    fn Java_io_github_spoerkfabian_knowlify_Core_insertPage(_env, note: jlong, at: jint) -> (), (), {
        NOTES.get(note)?.insert_page(page_number(at)?);
        Ok(())
    }
}

export! {
    /// Removes page number `at`, unless it is the only one.
    fn Java_io_github_spoerkfabian_knowlify_Core_removePage(_env, note: jlong, at: jint) -> (), (), {
        NOTES.get(note)?.remove_page(page_number(at)?);
        Ok(())
    }
}

export! {
    /// Takes back the last step; the page to look at, or -1.
    fn Java_io_github_spoerkfabian_knowlify_Core_undo(_env, note: jlong) -> jint, -1, {
        Ok(as_page(NOTES.get(note)?.undo()))
    }
}

export! {
    /// Does the last undone step again; the page to look at, or -1.
    fn Java_io_github_spoerkfabian_knowlify_Core_redo(_env, note: jlong) -> jint, -1, {
        Ok(as_page(NOTES.get(note)?.redo()))
    }
}

export! {
    /// See [`Session::state`].
    fn Java_io_github_spoerkfabian_knowlify_Core_state(_env, note: jlong) -> jint, 0, {
        Ok(NOTES.get(note)?.state())
    }
}

export! {
    /// Saves; returns the note's new path if it had to be saved as a copy, else null.
    fn Java_io_github_spoerkfabian_knowlify_Core_save(env, note: jlong) -> jstring, std::ptr::null_mut(), {
        match NOTES.get(note)?.save()? {
            Some(path) => Ok(env.new_string(path).map_err(Failure::Java)?.into_raw()),
            None => Ok(std::ptr::null_mut()),
        }
    }
}
