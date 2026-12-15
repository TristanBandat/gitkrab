//! What the program remembers between starts, in `~/.config/gitkrab`
//! (`%LOCALAPPDATA%\gitkrab` on Windows).

use std::path::{Path, PathBuf};

use anyhow::Result;
use gtk::glib::{self, KeyFile, KeyFileFlags};

const GROUP: &str = "gitkrab";
const COPY_ID: &str = "copy-commit-id";
const DARK_MODE: &str = "dark-mode";
const TEXT_SIZE: &str = "text-size";
/// One color for each repository, keyed by the path of its top directory.
const COLORS: &str = "colors";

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

/// The color of the header for this repository, such as `#3070f0`; `None`
/// if it was never chosen.
pub fn load_color(repo: &Path) -> Option<String> {
    read_in(&path(), COLORS, &color_key(repo))
}

pub fn save_color(repo: &Path, color: &str) -> Result<()> {
    write_in(&path(), COLORS, &color_key(repo), color.to_string())
}

/// `[` and `]` in a key would be read as a language, as in `name[de]`.
fn color_key(repo: &Path) -> String {
    repo.to_string_lossy().replace('[', "(").replace(']', ")")
}

/// The kinds of values in the file.
trait Value: Sized {
    fn get(file: &KeyFile, group: &str, key: &str) -> Option<Self>;
    fn set(file: &KeyFile, group: &str, key: &str, value: Self);
}

impl Value for bool {
    fn get(file: &KeyFile, group: &str, key: &str) -> Option<Self> {
        file.boolean(group, key).ok()
    }
    fn set(file: &KeyFile, group: &str, key: &str, value: Self) {
        file.set_boolean(group, key, value);
    }
}

impl Value for i32 {
    fn get(file: &KeyFile, group: &str, key: &str) -> Option<Self> {
        file.integer(group, key).ok()
    }
    fn set(file: &KeyFile, group: &str, key: &str, value: Self) {
        file.set_integer(group, key, value);
    }
}

impl Value for String {
    fn get(file: &KeyFile, group: &str, key: &str) -> Option<Self> {
        file.string(group, key).ok().map(String::from)
    }
    fn set(file: &KeyFile, group: &str, key: &str, value: Self) {
        file.set_string(group, key, &value);
    }
}

fn path() -> PathBuf {
    glib::user_config_dir().join("gitkrab").join("settings.ini")
}

/// `None` if the file or the value is missing or unreadable.
fn read<T: Value>(path: &Path, key: &str) -> Option<T> {
    read_in(path, GROUP, key)
}

fn read_in<T: Value>(path: &Path, group: &str, key: &str) -> Option<T> {
    T::get(&load(path), group, key)
}

/// Changes one value and keeps the others.
fn write<T: Value>(path: &Path, key: &str, value: T) -> Result<()> {
    write_in(path, GROUP, key, value)
}

fn write_in<T: Value>(path: &Path, group: &str, key: &str, value: T) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = load(path);
    T::set(&file, group, key, value);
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

    #[test]
    fn remembers_a_color_for_each_repository() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("settings.ini");
        let (one, two) = (color_key(Path::new("/a/one")), color_key(Path::new("/a/two [x]")));
        write(&path, DARK_MODE, true).unwrap();
        write_in(&path, COLORS, &one, "#3070f0".to_string()).unwrap();
        write_in(&path, COLORS, &two, "#00a0a0".to_string()).unwrap();
        assert_eq!(read_in(&path, COLORS, &one), Some("#3070f0".to_string()));
        assert_eq!(read_in(&path, COLORS, &two), Some("#00a0a0".to_string()));
        assert_eq!(read_in::<String>(&path, COLORS, &color_key(Path::new("/b"))), None);
        assert_eq!(read(&path, DARK_MODE), Some(true), "the other values stay");
    }
}
