//! Moving a file to the Trash: the system's own (`sys::trash`); a folder of its own when `JANUS_TRASH_DIR` names one (the tests, so
//! nothing reaches the person's Trash).

use super::ops::Bin;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// Where a plan's files go to the Trash.
pub enum Trash {
    /// The person's own Trash.
    System,
    /// A folder standing in for it.
    Folder(PathBuf),
}

impl Bin for Trash {
    fn put(&self, path: &Path) -> Result<PathBuf> {
        match self {
            Trash::System => janus_base::sys::trash(path),
            Trash::Folder(dir) => {
                std::fs::create_dir_all(dir)?;
                let name = path.file_name().context("没有名字")?.to_string_lossy().into_owned();
                // As the Finder does: a name already there gets a number.
                let to = (1..)
                    .map(|n| if n == 1 { dir.join(&name) } else { dir.join(format!("{name} {n}")) })
                    .find(|p| std::fs::symlink_metadata(p).is_err())
                    .context("废纸篓里没有空的名字")?;
                janus_base::sys::rename(path, &to)?;
                Ok(to)
            }
        }
    }
}

/// The Trash `trash_dir` (Janus's setting) names: a folder of its own, else the system's.
pub fn of(trash_dir: &str) -> Trash {
    match trash_dir {
        "" => Trash::System,
        dir => Trash::Folder(PathBuf::from(dir)),
    }
}
