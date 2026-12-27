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
    let engine = Engine::start(vault, Path::new(memory), name.clone(), move |status| {
        let _ = tx.send(status);
    })?;
    match rest {
        [show] if show == "show" => engine.show_code()?,
        [code, at @ ..] => engine.enter_code(code, at.first().map(String::as_str)),
        [] => {}
    }
    loop {
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(status) => println!("{status:?}"),
            // Looks at the folder now and then, as if the user had saved something.
            Err(_) => engine.note_changed(),
        }
    }
}
