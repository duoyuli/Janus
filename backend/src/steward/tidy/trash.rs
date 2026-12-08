//! Moving a file to the Trash: the system's own on macOS (`NSFileManager.trashItem`), so the
//! Finder can put it back; a folder of its own when `JANUS_TRASH_DIR` names one (the tests, so
//! nothing reaches the person's Trash).
// @project-doc docs/domains/20261206-steward_sources.md#tidy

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
            Trash::System => system(path),
            Trash::Folder(dir) => {
                std::fs::create_dir_all(dir)?;
                let name = path.file_name().context("没有名字")?.to_string_lossy().into_owned();
                // As the Finder does: a name already there gets a number.
                let to = (1..)
                    .map(|n| if n == 1 { dir.join(&name) } else { dir.join(format!("{name} {n}")) })
                    .find(|p| std::fs::symlink_metadata(p).is_err())
                    .context("废纸篓里没有空的名字")?;
                std::fs::rename(path, &to)?;
                Ok(to)
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn system(path: &Path) -> Result<PathBuf> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let mut went = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut went))
        .map_err(|e| anyhow::anyhow!("{}", e.localizedDescription()))?;
    let went = went.and_then(|u| u.path()).context("废纸篓没有说放到了哪里")?;
    Ok(PathBuf::from(went.to_string()))
}

#[cfg(not(target_os = "macos"))]
fn system(_: &Path) -> Result<PathBuf> {
    anyhow::bail!("只有 macOS 上能移到废纸篓")
}

/// The Trash `trash_dir` (Janus's setting) names: a folder of its own, else the system's.
pub fn of(trash_dir: &str) -> Trash {
    match trash_dir {
        "" => Trash::System,
        dir => Trash::Folder(PathBuf::from(dir)),
    }
}
