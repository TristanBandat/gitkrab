//! What the program remembers between starts, in `~/.config/gitkrab`
//! (`%LOCALAPPDATA%\gitkrab` on Windows).

use std::path::{Path, PathBuf};

use anyhow::Result;
use gtk::glib::{self, KeyFile, KeyFileFlags};

const GROUP: &str = "gitkrab";
const COPY_ID: &str = "copy-commit-id";
const COPY_ID_DEFAULT: bool = true;

pub fn load_copy_id() -> bool {
    read(&path())
}

pub fn save_copy_id(value: bool) -> Result<()> {
    write(&path(), value)
}

fn path() -> PathBuf {
    glib::user_config_dir().join("gitkrab").join("settings.ini")
}

fn read(path: &Path) -> bool {
    let file = KeyFile::new();
    // Without a (readable) file, the value is missing too.
    let _ = file.load_from_file(path, KeyFileFlags::NONE);
    file.boolean(GROUP, COPY_ID).unwrap_or(COPY_ID_DEFAULT)
}

fn write(path: &Path, value: bool) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = KeyFile::new();
    file.set_boolean(GROUP, COPY_ID, value);
    file.save_to_file(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_the_value() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("new/settings.ini");
        assert!(read(&path), "on by default");
        write(&path, false).unwrap();
        assert!(!read(&path));
        write(&path, true).unwrap();
        assert!(read(&path));
    }
}
