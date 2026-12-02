//! Changes to a folder the person configured: proposed by the assistant, made only once the person
//! approves them, one by one, and undone from the log. A change is a new folder or a move (a
//! rename is a move in place); nothing is ever deleted or overwritten, and nothing leaves the
//! folder.
//!
//! A proposal is checked when the assistant makes it and again, against the folder as it is then,
//! when the person approves some of its changes: each path stays inside the folder (also through
//! symbolic links), a move's file exists and its destination does not, a new folder's parent
//! exists — counting the changes before it in the same approval.
// @project-doc docs/domains/20261202-assistant.md#folder_changes

use crate::db::FolderOp;
use anyhow::{Context, Result, bail};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

/// The most changes one proposal may hold.
pub const MAX_OPS: usize = 200;

/// A path inside the folder, as the assistant and the person name it: relative, without `..`.
fn inside(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel = rel.trim().trim_start_matches("./");
    if rel.is_empty() {
        bail!("路径是空的");
    }
    let p = Path::new(rel);
    if !p.components().all(|c| matches!(c, Component::Normal(_))) {
        bail!("「{rel}」不在这个文件夹里：路径要相对于文件夹，不能有 ..");
    }
    Ok(root.join(p))
}

/// Whether `path`'s parent, with symbolic links resolved, is still inside `root`.
fn parent_inside(root: &Path, path: &Path) -> Result<()> {
    let parent = path.parent().context("没有上一级文件夹")?;
    let real = std::fs::canonicalize(parent).with_context(|| format!("{} 不存在", parent.display()))?;
    let root = std::fs::canonicalize(root).with_context(|| format!("文件夹 {} 不存在", root.display()))?;
    if !real.starts_with(&root) {
        bail!("{} 经过链接指到了文件夹外面", path.display());
    }
    Ok(())
}

/// The folder as the changes before one see it: what they created and moved away.
#[derive(Default)]
struct Sim {
    added: HashSet<PathBuf>,
    gone: HashSet<PathBuf>,
    dirs: HashSet<PathBuf>,
}

impl Sim {
    fn exists(&self, p: &Path) -> bool {
        !self.gone.contains(p) && (self.added.contains(p) || std::fs::symlink_metadata(p).is_ok())
    }

    fn is_dir(&self, p: &Path) -> bool {
        !self.gone.contains(p) && (self.dirs.contains(p) || p.is_dir())
    }

    /// Check one change against the folder as it would be, and count it in.
    fn take(&mut self, root: &Path, op: &FolderOp) -> Result<()> {
        match op {
            FolderOp::Mkdir { path } => {
                let p = inside(root, path)?;
                if self.exists(&p) {
                    bail!("「{path}」已经存在");
                }
                let parent = p.parent().context("没有上一级文件夹")?;
                if !self.is_dir(parent) {
                    bail!("「{path}」的上一级文件夹不存在");
                }
                if !self.dirs.contains(parent) {
                    parent_inside(root, &p)?;
                }
                self.gone.remove(&p);
                self.added.insert(p.clone());
                self.dirs.insert(p);
            }
            FolderOp::Move { from, to } => {
                let a = inside(root, from)?;
                let b = inside(root, to)?;
                if !self.exists(&a) {
                    bail!("「{from}」不存在");
                }
                if self.exists(&b) {
                    bail!("「{to}」已经存在，不会覆盖");
                }
                if b.starts_with(&a) {
                    bail!("不能把「{from}」移进它自己里面");
                }
                let parent = b.parent().context("没有上一级文件夹")?;
                if !self.is_dir(parent) {
                    bail!("「{to}」的上一级文件夹不存在");
                }
                if !self.added.contains(&a) {
                    parent_inside(root, &a)?;
                }
                if !self.dirs.contains(parent) {
                    parent_inside(root, &b)?;
                }
                let was_dir = self.is_dir(&a);
                self.added.remove(&a);
                self.dirs.remove(&a);
                self.gone.insert(a);
                self.gone.remove(&b);
                self.added.insert(b.clone());
                if was_dir {
                    self.dirs.insert(b);
                }
            }
        }
        Ok(())
    }
}

/// Check the changes, in order, against folder `root` as it is now. The error names the change.
pub fn check(root: &Path, ops: &[FolderOp]) -> Result<()> {
    if ops.is_empty() {
        bail!("没有要改的");
    }
    if ops.len() > MAX_OPS {
        bail!("一次最多提 {MAX_OPS} 项改动");
    }
    let mut sim = Sim::default();
    for (i, op) in ops.iter().enumerate() {
        sim.take(root, op).with_context(|| format!("第 {} 项", i + 1))?;
    }
    Ok(())
}

/// Make the changes, in order, after checking them all again. They are made one at a time; if one
/// fails (the folder changed under it), the ones made so far come back with the error, so the log
/// records exactly what was done.
pub fn apply(root: &Path, ops: &[FolderOp]) -> (Vec<FolderOp>, Option<anyhow::Error>) {
    if let Err(e) = check(root, ops) {
        return (vec![], Some(e));
    }
    let mut done = vec![];
    for (i, op) in ops.iter().enumerate() {
        let made = match op {
            FolderOp::Mkdir { path } => inside(root, path).and_then(|p| Ok(std::fs::create_dir(p)?)),
            FolderOp::Move { from, to } => inside(root, from).and_then(|a| {
                let b = inside(root, to)?;
                // Checked again right before: never overwrite what appeared meanwhile.
                if std::fs::symlink_metadata(&b).is_ok() {
                    bail!("「{to}」已经存在，不会覆盖");
                }
                Ok(std::fs::rename(a, b)?)
            }),
        };
        match made {
            Ok(()) => done.push(op.clone()),
            Err(e) => return (done, Some(e.context(format!("第 {} 项", i + 1)))),
        }
    }
    (done, None)
}

/// Undo changes that were made, newest first: move each moved file back and remove each folder
/// made (only while it is empty). What cannot be undone (moved again since, a new file in a made
/// folder) is left and named in the result.
pub fn undo(root: &Path, done: &[FolderOp]) -> Vec<String> {
    let mut left = vec![];
    for op in done.iter().rev() {
        let r: Result<()> = match op {
            FolderOp::Mkdir { path } => inside(root, path)
                .and_then(|p| std::fs::remove_dir(&p).with_context(|| format!("「{path}」里已经有别的东西，留着"))),
            FolderOp::Move { from, to } => inside(root, from).and_then(|a| {
                let b = inside(root, to)?;
                if std::fs::symlink_metadata(&a).is_ok() {
                    bail!("「{from}」那里已经有了别的东西，「{to}」留在原处");
                }
                std::fs::rename(&b, &a).with_context(|| format!("「{to}」已经不在了"))
            }),
        };
        if let Err(e) = r {
            left.push(format!("{e:#}"));
        }
    }
    left
}

/// The entries of a folder inside a source's folder, for the assistant to plan with: one line
/// each, folders marked with a trailing `/`, at most `limit`.
pub fn list(root: &Path, rel: &str, limit: usize) -> Result<Vec<String>> {
    let dir = if rel.trim().is_empty() || rel.trim() == "." { root.to_path_buf() } else { inside(root, rel)? };
    if dir != root {
        parent_inside(root, &dir)?;
    }
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .with_context(|| format!("读不了 {}", dir.display()))?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            let dir = e.file_type().is_ok_and(|t| t.is_dir());
            Some(if dir { format!("{name}/") } else { name })
        })
        .collect();
    names.sort();
    names.truncate(limit);
    Ok(names)
}
