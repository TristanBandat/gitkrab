//! What the program remembers between starts, in `~/.config/gitkrab`
//! (`%LOCALAPPDATA%\gitkrab` on Windows).

use std::path::{Path, PathBuf};

use anyhow::Result;
use gtk::glib::{self, KeyFile, KeyFileFlags};

const GROUP: &str = "gitkrab";
const COPY_ID: &str = "copy-commit-id";
const DARK_MODE: &str = "dark-mode";

pub fn load_copy_id() -> bool {
    read(&path(), COPY_ID).unwrap_or(true)
}

pub fn save_copy_id(value: bool) -> Result<()> {
    write(&path(), COPY_ID, value)
}

/// `None` until the button is first used: then the system decides.
pub fn load_dark_mode() -> Option<bool> {
    read(&path(), DARK_MODE)
}

pub fn save_dark_mode(value: bool) -> Result<()> {
    write(&path(), DARK_MODE, value)
}

fn path() -> PathBuf {
    glib::user_config_dir().join("gitkrab").join("settings.ini")
}

/// `None` if the file or the value is missing or unreadable.
fn read(path: &Path, key: &str) -> Option<bool> {
    load(path).boolean(GROUP, key).ok()
}

/// Changes one value and keeps the others.
fn write(path: &Path, key: &str, value: bool) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = load(path);
    file.set_boolean(GROUP, key, value);
    file.save_to_file(path)?;
    Ok(())
}

fn load(path: &Path) -> KeyFile {
    let file = KeyFile::new();
    // Without a (readable) file, it stays empty.
    let _ = file.load_from_file(path, KeyFileFlags::KEEP_COMMENTS);
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_the_values() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("new/settings.ini");
        assert_eq!(read(&path, COPY_ID), None);
        write(&path, COPY_ID, false).unwrap();
        assert_eq!(read(&path, COPY_ID), Some(false));
        write(&path, DARK_MODE, true).unwrap();
        assert_eq!(read(&path, DARK_MODE), Some(true));
        assert_eq!(read(&path, COPY_ID), Some(false), "writing one value keeps the other");
        write(&path, COPY_ID, true).unwrap();
        assert_eq!(read(&path, COPY_ID), Some(true));
    }
}
