//! Changes to a folder the person lets the steward tidy: checked when the steward proposes them,
//! and each made, against the folder as it is then, only once the person runs the plan. A change
//! is a new folder, a move (a rename is a move in place), or a move to the Trash; nothing is ever
//! deleted for good or overwritten, and nothing leaves the folder.

use crate::store::activity::TidyDone;
use crate::store::tidy::{TidyChange, TidyOp};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::sys::{RealPath, Words, words};
use janus_base::tr;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

/// The most changes one plan may hold.
pub const MAX_CHANGES: usize = 200;
/// What was changed within this long is never moved to the Trash: it may still be in use (a
/// download that is not done, a file just opened).
pub const RECENT_MS: i64 = 7 * 24 * 3600 * 1000;
/// The most entries looked at to size a folder or find something recent in it.
const WALK_MAX: usize = 5000;

/// A path inside the folder, as the steward and the person name it: relative, without `..`.
fn inside(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel = janus_base::paths::read(rel.trim());
    let rel = rel.trim_start_matches("./").trim_end_matches('/');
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
    let real = parent.real_path().with_context(|| format!("{} 不存在", parent.display()))?;
    let root = root.real_path().with_context(|| format!("文件夹 {} 不存在", root.display()))?;
    if !real.starts_with(&root) {
        bail!("{} 经过链接指到了文件夹外面", path.display());
    }
    Ok(())
}

/// The newest change of `path` and, for a folder, of what is in it (up to `WALK_MAX` entries; a
/// folder past that counts as changed now, so it is never taken for old).
fn newest(path: &Path, now: i64) -> i64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return now };
    let mut newest = janus_base::util::modified_ms(&meta);
    if meta.is_dir() {
        let mut seen = 0;
        let mut stack = vec![path.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                seen += 1;
                if seen > WALK_MAX {
                    return now;
                }
                let Ok(m) = e.metadata() else { continue };
                newest = newest.max(janus_base::util::modified_ms(&m));
                if m.is_dir() {
                    stack.push(e.path());
                }
            }
        }
    }
    newest
}

/// How big `path` is: a file's size, or everything in a folder (up to `WALK_MAX` entries).
fn size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return 0 };
    if !meta.is_dir() {
        return meta.len();
    }
    let (mut total, mut seen) = (0, 0);
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            seen += 1;
            if seen > WALK_MAX {
                return total;
            }
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                stack.push(e.path());
            } else {
                total += m.len();
            }
        }
    }
    total
}

/// When the file `path` was last changed; none for a folder or what is not there.
fn file_modified(path: &Path) -> Option<i64> {
    std::fs::symlink_metadata(path).ok().filter(|m| !m.is_dir()).map(|m| janus_base::util::modified_ms(&m))
}

/// The folder as the changes before one see it: what they created and took away.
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

    /// What `rel` names, there now: inside the folder, through no link out of it.
    fn there(&self, root: &Path, rel: &str) -> Result<PathBuf> {
        let a = inside(root, rel)?;
        if !self.exists(&a) {
            bail!("「{rel}」不存在");
        }
        if !self.added.contains(&a) {
            parent_inside(root, &a)?;
        }
        Ok(a)
    }

    /// Where something new may go: not there yet, its parent a folder inside this one.
    fn free(&self, root: &Path, rel: &str) -> Result<PathBuf> {
        let b = inside(root, rel)?;
        if self.exists(&b) {
            bail!("「{rel}」已经存在，不会覆盖");
        }
        let parent = b.parent().context("没有上一级文件夹")?;
        if !self.is_dir(parent) {
            bail!("「{rel}」的上一级文件夹不存在");
        }
        if !self.dirs.contains(parent) {
            parent_inside(root, &b)?;
        }
        Ok(b)
    }

    fn take_away(&mut self, a: &Path) {
        self.added.retain(|p| !p.starts_with(a));
        self.dirs.retain(|p| !p.starts_with(a));
        self.gone.insert(a.to_path_buf());
    }

    /// Check one change against the folder as it would be by then, and count it in.
    fn take(&mut self, root: &Path, op: &TidyOp, now: i64) -> Result<()> {
        match op {
            TidyOp::Mkdir { path } => {
                let p = self.free(root, path)?;
                self.gone.remove(&p);
                self.added.insert(p.clone());
                self.dirs.insert(p);
            }
            TidyOp::Move { from, to } => {
                let a = self.there(root, from)?;
                let b = self.free(root, to)?;
                if b.starts_with(&a) {
                    bail!("不能把「{from}」移进它自己里面");
                }
                let was_dir = self.is_dir(&a);
                self.take_away(&a);
                self.gone.remove(&b);
                self.added.insert(b.clone());
                if was_dir {
                    self.dirs.insert(b);
                }
            }
            TidyOp::Trash { path } => {
                let bin = words(Lang::Zh).trash;
                let a = self.there(root, path)?;
                if self.added.contains(&a) {
                    bail!("「{path}」是这份方案里新建或移来的，不能再移到{bin}");
                }
                if now - newest(&a, now) < RECENT_MS {
                    bail!("「{path}」最近 7 天改过，不能移到{bin}");
                }
                self.take_away(&a);
            }
        }
        Ok(())
    }
}

/// Check the changes, in order, against folder `root` as it is now (`now`), and measure each for
/// the plan: what it takes, how big, last changed when. The error names the change.
pub fn check(root: &Path, ops: Vec<(TidyOp, String)>, now: i64) -> Result<Vec<TidyChange>> {
    if ops.is_empty() {
        bail!("没有要改的");
    }
    if ops.len() > MAX_CHANGES {
        bail!("一份方案最多 {MAX_CHANGES} 项改动");
    }
    let mut sim = Sim::default();
    let mut out = vec![];
    for (i, (op, group)) in ops.into_iter().enumerate() {
        let (bytes, modified) = match op.taken().map(|rel| inside(root, rel)) {
            Some(Ok(p)) => (size(&p), file_modified(&p)),
            _ => (0, None),
        };
        sim.take(root, &op, now).with_context(|| format!("第 {} 项", i + 1))?;
        out.push(TidyChange { op, group, bytes, modified });
    }
    Ok(out)
}

/// The Trash Janus moves to (`trash::Trash`).
pub trait Bin {
    /// Move `path` to the Trash; where it went.
    fn put(&self, path: &Path) -> Result<PathBuf>;
}

/// Make one change of a plan on folder `root`, checked against the folder as it is now (`now`):
/// what was done, or why it was left alone, in words.
pub fn make(root: &Path, c: &TidyChange, bin: &dyn Bin, now: i64, l: Lang) -> Result<TidyDone, String> {
    let gone = |rel: &str| tr!(l, "「{rel}」已经不在了", "\"{rel}\" is gone");
    // A file changed since it was proposed may not be what the steward saw: left alone.
    let unchanged = |p: &Path, rel: &str| match (c.modified, file_modified(p)) {
        (Some(was), Some(is)) if was != is => {
            Err(tr!(l, "「{rel}」在提方案之后改过", "\"{rel}\" changed after the plan was made"))
        }
        _ => Ok(()),
    };
    let trash = words(l).trash;
    let sim = Sim::default();
    let done = |trashed: Option<String>| TidyDone { op: c.op.clone(), trashed };
    match &c.op {
        TidyOp::Mkdir { path } => {
            let p = sim.free(root, path).map_err(|_| match inside(root, path) {
                Ok(p) if p.is_dir() => tr!(l, "「{path}」已经有了", "\"{path}\" is there already"),
                _ => tr!(l, "「{path}」建不了", "\"{path}\" cannot be made"),
            })?;
            std::fs::create_dir(&p).map_err(|e| tr!(l, "「{path}」建不了：{e}", "\"{path}\" cannot be made: {e}"))?;
            Ok(done(None))
        }
        TidyOp::Move { from, to } => {
            let a = sim.there(root, from).map_err(|_| gone(from))?;
            unchanged(&a, from)?;
            let b = sim.free(root, to).map_err(|e| match inside(root, to) {
                Ok(b) if std::fs::symlink_metadata(&b).is_ok() => {
                    tr!(l, "「{to}」那里已经有了别的，不覆盖", "\"{to}\" is taken; nothing is overwritten")
                }
                _ => tr!(l, "「{from}」移不过去：{e:#}", "\"{from}\" cannot move: {e:#}"),
            })?;
            if b.starts_with(&a) {
                return Err(tr!(l, "「{from}」不能移进它自己里面", "\"{from}\" cannot move into itself"));
            }
            janus_base::sys::rename(&a, &b)
                .map_err(|e| tr!(l, "「{from}」移不过去：{e}", "\"{from}\" cannot move: {e}"))?;
            Ok(done(None))
        }
        TidyOp::Trash { path } => {
            let a = sim.there(root, path).map_err(|_| gone(path))?;
            unchanged(&a, path)?;
            if now - newest(&a, now) < RECENT_MS {
                return Err(tr!(l, "「{path}」最近 7 天改过", "\"{path}\" changed in the last 7 days"));
            }
            let went = bin
                .put(&a)
                .map_err(|e| tr!(l, "「{path}」移不到{trash}：{e:#}", "\"{path}\" cannot go to the {trash}: {e:#}"))?;
            Ok(done(Some(went.written())))
        }
    }
}

/// Undo changes that were made, newest first: put back what went to the Trash, move each moved
/// file back and remove each folder made (only while it is empty). What cannot be undone is left
/// and named in the result, in words.
pub fn undo(root: &Path, done: &[TidyDone], l: Lang) -> Vec<(TidyDone, String)> {
    let Words { trash, put_back: by_hand, .. } = words(l);
    let mut left = vec![];
    for d in done.iter().rev() {
        let r: Result<(), String> = match &d.op {
            TidyOp::Mkdir { path } => match inside(root, path) {
                Ok(p) if p.is_dir() => std::fs::remove_dir(&p).map_err(|_| {
                    tr!(l, "「{path}」里已经有别的东西，留着", "\"{path}\" holds something else now; it stays")
                }),
                _ => Ok(()),
            },
            TidyOp::Move { from, to } => match (inside(root, from), inside(root, to)) {
                (Ok(a), Ok(b)) => {
                    if std::fs::symlink_metadata(&a).is_ok() {
                        Err(tr!(
                            l,
                            "「{from}」那里已经有了别的，「{to}」留在原处",
                            "\"{from}\" is taken; \"{to}\" stays where it is"
                        ))
                    } else {
                        janus_base::sys::rename(&b, &a).map_err(|_| tr!(l, "「{to}」已经不在了", "\"{to}\" is gone"))
                    }
                }
                _ => Ok(()),
            },
            TidyOp::Trash { path } => match (inside(root, path), &d.trashed) {
                (Ok(a), Some(went)) => {
                    let stuck = tr!(
                        l,
                        "「{path}」从{trash}放不回来，{by_hand}",
                        "\"{path}\" could not come back from the {trash}; {by_hand}"
                    );
                    if std::fs::symlink_metadata(&a).is_ok() {
                        Err(tr!(
                            l,
                            "「{path}」那里已经有了别的，它留在{trash}里",
                            "\"{path}\" is taken; it stays in the {trash}"
                        ))
                    } else if std::fs::symlink_metadata(went).is_err() {
                        Err(tr!(l, "「{path}」已经不在{trash}里了", "\"{path}\" is no longer in the {trash}"))
                    } else {
                        janus_base::sys::put_back(Path::new(went), &a).map_err(|_| stuck)
                    }
                }
                _ => Ok(()),
            },
        };
        if let Err(e) = r {
            left.push((d.clone(), e));
        }
    }
    // In the order they were done, as the row keeps them.
    left.reverse();
    left
}

/// The entries of a folder inside a source's folder, for the steward to plan with: one line
/// each, a folder marked with a trailing `/` and how many entries it holds, a file with its size;
/// each with when it last changed (`when`). Hidden ones are left out; at most `limit`, and a last
/// line says how many more there are.
pub fn list(root: &Path, rel: &str, limit: usize, when: &dyn Fn(i64) -> String, l: Lang) -> Result<Vec<String>> {
    let dir = match rel.trim() {
        "" | "." | "/" => root.to_path_buf(),
        rel => inside(root, rel)?,
    };
    if dir != root {
        parent_inside(root, &dir)?;
    }
    let mut entries: Vec<(String, std::fs::Metadata, PathBuf)> = std::fs::read_dir(&dir)
        .with_context(|| format!("读不了 {}", dir.display()))?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            Some((name, std::fs::symlink_metadata(e.path()).ok()?, e.path()))
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let more = entries.len().saturating_sub(limit);
    let mut out: Vec<String> = entries
        .into_iter()
        .take(limit)
        .map(|(name, meta, path)| {
            let at = when(janus_base::util::modified_ms(&meta));
            if meta.is_dir() {
                let n = std::fs::read_dir(&path).map(|d| d.count()).unwrap_or(0);
                tr!(l, "{name}/ · {n} 项 · {at}", "{name}/ · {n} entries · {at}")
            } else {
                format!("{name} · {} · {at}", janus_base::text::file_size(meta.len()))
            }
        })
        .collect();
    if more > 0 {
        out.push(tr!(l, "……另有 {more} 项没列出", "… {more} more not listed"));
    }
    Ok(out)
}

/// A change in words, as the plan's card and the activity say it.
pub fn line(op: &TidyOp, l: Lang) -> String {
    let trash = words(l).trash;
    match op {
        TidyOp::Mkdir { path } => tr!(l, "新建文件夹 {path}/", "New folder {path}/"),
        TidyOp::Move { from, to } => {
            let (fa, fb) = (Path::new(from), Path::new(to));
            if fa.parent() == fb.parent() {
                let name = fb.file_name().unwrap_or_default().to_string_lossy();
                tr!(l, "{from} 改名为 {name}", "Rename {from} to {name}")
            } else {
                format!("{from} → {to}")
            }
        }
        TidyOp::Trash { path } => tr!(l, "{path} 移到{trash}", "{path} to the {trash}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bin that keeps what it is given in a folder of its own, as the Trash does.
    struct Folder(PathBuf);

    impl Bin for Folder {
        fn put(&self, path: &Path) -> Result<PathBuf> {
            let to = self.0.join(path.file_name().context("a name")?);
            std::fs::rename(path, &to)?;
            Ok(to)
        }
    }

    /// Each change is made only on the folder as it is now: a new folder that is there already, a
    /// file gone, one changed since the plan, a move onto something or into itself, and a file
    /// changed this week are left alone with why; the rest are made.
    #[test]
    fn a_change_is_made_only_on_the_folder_as_it_is() {
        let dir = janus_base::testkit::scratch::dir("tidy-make");
        let (root, trash) = (dir.join("Downloads"), dir.join("Trash"));
        std::fs::create_dir_all(root.join("old")).unwrap();
        std::fs::create_dir_all(&trash).unwrap();
        for f in ["a.dmg", "b.zip", "c.txt"] {
            std::fs::write(root.join(f), f).unwrap();
        }
        let bin = Folder(trash.clone());
        let modified = |f: &str| file_modified(&root.join(f));
        let change = |op: TidyOp, modified: Option<i64>| TidyChange { op, group: String::new(), bytes: 0, modified };
        let s = |x: &str| x.to_string();
        let now = janus_base::util::modified_ms(&std::fs::metadata(root.join("a.dmg")).unwrap());
        // Counted from its own time: on a busy computer it is written a moment after the first one.
        let later = modified("b.zip").unwrap() + RECENT_MS + 1;
        let make = |op: TidyOp, was: Option<i64>, at: i64| make(&root, &change(op, was), &bin, at, Lang::En);

        assert!(make(TidyOp::Mkdir { path: s("Installers") }, None, now).is_ok());
        assert!(root.join("Installers").is_dir());
        assert_eq!(make(TidyOp::Mkdir { path: s("old") }, None, now).unwrap_err(), "\"old\" is there already");
        let mv = |from: &str, to: &str| TidyOp::Move { from: s(from), to: s(to) };
        assert!(make(mv("a.dmg", "Installers/a.dmg"), modified("a.dmg"), now).is_ok());
        assert!(root.join("Installers/a.dmg").is_file());
        assert_eq!(make(mv("a.dmg", "x.dmg"), None, now).unwrap_err(), "\"a.dmg\" is gone");
        assert_eq!(make(mv("b.zip", "c.txt"), None, now).unwrap_err(), "\"c.txt\" is taken; nothing is overwritten");
        assert_eq!(make(mv("old", "old/inner"), None, now).unwrap_err(), "\"old\" cannot move into itself");
        let stale = modified("b.zip").map(|m| m - 1000);
        assert_eq!(make(mv("b.zip", "d.zip"), stale, now).unwrap_err(), "\"b.zip\" changed after the plan was made");

        let trash_it = |path: &str| TidyOp::Trash { path: s(path) };
        assert_eq!(
            make(trash_it("b.zip"), modified("b.zip"), now).unwrap_err(),
            "\"b.zip\" changed in the last 7 days"
        );
        let done = make(trash_it("b.zip"), modified("b.zip"), later).unwrap();
        assert_eq!(done.trashed, Some(trash.join("b.zip").written()));
        assert!(!root.join("b.zip").exists() && trash.join("b.zip").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
