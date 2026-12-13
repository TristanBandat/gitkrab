//! What the program remembers between starts, in `~/.config/gitkrab`
//! (`%LOCALAPPDATA%\gitkrab` on Windows).

use std::path::{Path, PathBuf};

use anyhow::Result;
use gtk::glib::{self, KeyFile, KeyFileFlags};

const GROUP: &str = "gitkrab";
const COPY_ID: &str = "copy-commit-id";
const DARK_MODE: &str = "dark-mode";
const TEXT_SIZE: &str = "text-size";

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

/// In percent of the normal size; `None` if it was never changed.
pub fn load_text_size() -> Option<i32> {
    read(&path(), TEXT_SIZE)
}

pub fn save_text_size(percent: i32) -> Result<()> {
    write(&path(), TEXT_SIZE, percent)
}

/// The kinds of values in the file.
trait Value: Sized {
    fn get(file: &KeyFile, key: &str) -> Option<Self>;
    fn set(file: &KeyFile, key: &str, value: Self);
}

impl Value for bool {
    fn get(file: &KeyFile, key: &str) -> Option<Self> {
        file.boolean(GROUP, key).ok()
    }
    fn set(file: &KeyFile, key: &str, value: Self) {
        file.set_boolean(GROUP, key, value);
    }
}

impl Value for i32 {
    fn get(file: &KeyFile, key: &str) -> Option<Self> {
        file.integer(GROUP, key).ok()
    }
    fn set(file: &KeyFile, key: &str, value: Self) {
        file.set_integer(GROUP, key, value);
    }
}

fn path() -> PathBuf {
    glib::user_config_dir().join("gitkrab").join("settings.ini")
}

/// `None` if the file or the value is missing or unreadable.
fn read<T: Value>(path: &Path, key: &str) -> Option<T> {
    T::get(&load(path), key)
}

/// Changes one value and keeps the others.
fn write<T: Value>(path: &Path, key: &str, value: T) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = load(path);
    T::set(&file, key, value);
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
        assert_eq!(read::<bool>(&path, COPY_ID), None);
        write(&path, COPY_ID, false).unwrap();
        assert_eq!(read(&path, COPY_ID), Some(false));
        write(&path, DARK_MODE, true).unwrap();
        assert_eq!(read(&path, DARK_MODE), Some(true));
        assert_eq!(read(&path, COPY_ID), Some(false), "writing one value keeps the other");
        write(&path, COPY_ID, true).unwrap();
        assert_eq!(read(&path, COPY_ID), Some(true));
        write(&path, TEXT_SIZE, 125).unwrap();
        assert_eq!(read(&path, TEXT_SIZE), Some(125));
        assert_eq!(read(&path, DARK_MODE), Some(true));
        assert_eq!(read::<i32>(&path, COPY_ID), None, "a yes/no is not a number");
    }
}
