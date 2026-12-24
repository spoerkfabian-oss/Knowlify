//! Connecting Claude Code: `knowlify-cli`, which lies beside this program, does the work.

use std::path::Path;
use std::process::{Command, Stdio};

/// How far connecting has got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claude {
    /// The user is asked first.
    Ask,
    /// It is on its way.
    Connecting,
    /// Connected; or why not.
    Done(Result<(), String>),
}

/// Adds the notes to Claude Code. Takes a moment; not for the window's thread. `folder` holds
/// the programs.
pub fn connect(folder: &Path) -> Result<(), String> {
    let program = folder.join(format!("knowlify-cli{}", std::env::consts::EXE_SUFFIX));
    if !program.is_file() {
        return Err(
            "A part of Knowlify is missing (knowlify-cli). Please install it again.".to_owned(),
        );
    }
    let mut command = Command::new(program);
    command.arg("connect-claude").stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}
