//! Remembering the vault folder between two starts.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Name of the file that holds the last vault's path.
const LAST_VAULT: &str = "last-vault.txt";

/// The user's folder for Knowlify's settings.
pub fn default_folder() -> Option<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Knowlify"));
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|p| p.join("knowlify"))
}

/// The vault that was open last. It may no longer exist.
pub fn last_vault(folder: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(folder.join(LAST_VAULT)).ok()?;
    let path = text.trim_end_matches(['\r', '\n']);
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Remembers `vault`.
pub fn remember_vault(folder: &Path, vault: &Path) -> io::Result<()> {
    let path = vault
        .to_str()
        .ok_or_else(|| io::Error::other("the folder name is not valid text"))?;
    fs::create_dir_all(folder)?;
    fs::write(folder.join(LAST_VAULT), format!("{path}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_vault_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings");
        assert_eq!(last_vault(&settings), None);
        let vault = dir.path().join("Meine Notizen ü");
        remember_vault(&settings, &vault).unwrap();
        assert_eq!(last_vault(&settings), Some(vault));
        fs::write(settings.join(LAST_VAULT), "\n").unwrap();
        assert_eq!(last_vault(&settings), None);
    }
}
