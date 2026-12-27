//! A device without a window, to try the sync out by hand:
//! `cargo run -p knowlify-sync --example device -- <notes> <memory> <name> [show | <code> [address]]`

use std::error::Error;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use knowlify_core::vault::Vault;
use knowlify_sync::engine::Engine;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [notes, memory, name, rest @ ..] = &args[..] else {
        return Err("usage: device <notes> <memory> <name> [show | <code> [address]]".into());
    };
    let (tx, rx) = mpsc::channel();
    let vault = Vault::open(Path::new(notes))?;
    let engine = Engine::start(vault, Path::new(memory), name.clone(), move || {
        let _ = tx.send(());
    })?;
    match rest {
        [show] if show == "show" => engine.show_code()?,
        [code, at @ ..] => engine.enter_code(code.clone(), at.first().map(String::as_str)),
        [] => {}
    }
    let mut last = None;
    loop {
        // Also looks at the folder now and then, as if the user had saved something.
        if rx.recv_timeout(Duration::from_secs(1)).is_err() {
            engine.note_changed();
        }
        let status = engine.status();
        if last.as_ref() != Some(&status) {
            println!("{status:?}");
            last = Some(status);
        }
    }
}
