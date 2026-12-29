//! What a directory's files are at one moment, so that two moments can be compared: whether the
//! work in it changed (`print`), and which files did (`Files`). Nothing is written to it, nor to
//! the repository it is in.

use crate::git;
use crate::paths::Written;
use crate::process::Start;
use crate::sys::RealPath;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The most changed files (in a repository) or files (outside one) that are told apart by name.
const NAMED: usize = 2000;
/// The most files outside a repository a print is made of.
const WALKED: usize = 50_000;
/// Folders tools fill as the work is run and tested, no part of it even where Git is not told to
/// ignore them.
const CACHES: [&str; 3] = ["node_modules", "__pycache__", ".pytest_cache"];
/// Folders of what is built of the work, left out where there is no Git to say so.
const BUILT: [&str; 3] = ["target", "dist", "build"];

/// Absolute `path` relative to `dir` when it lies there once both are resolved: the same directory
/// spelled another way (`/tmp` for `/private/tmp`, a symlink). A file that is gone is resolved
/// through its parent.
pub fn resolved_within(path: &Path, dir: &Path) -> Option<String> {
    if !path.is_absolute() {
        return None;
    }
    let dir = dir.real_path().ok()?;
    let real = match path.real_path() {
        Ok(p) => p,
        Err(_) => path.parent()?.real_path().ok()?.join(path.file_name()?),
    };
    real.name_from(&dir)
}

/// A print of the files in `dir`: two equal ones are the same files. In a repository (`repo`) it is
/// the tree Git would commit of them, ignored files left out, whatever is committed already; else,
/// or when Git cannot tell, it is made of every file's path, size and time. Those of `edited`, paths
/// in `dir` somebody is on record as having edited, count there wherever they are: work handed over
/// in a folder of what is built is no less work.
pub fn print(dir: &Path, repo: bool, edited: &BTreeSet<String>) -> String {
    if let Some(tree) = repo.then(|| tree(dir)).flatten() {
        return format!("git:{tree}");
    }
    let mut files = walk(dir);
    for path in edited.iter().filter(|p| !cached(p)) {
        if !files.contains_key(path)
            && let Some(meta) = dir.join(path).symlink_metadata().ok().filter(|m| !m.is_dir())
        {
            files.insert(path.clone(), state(&meta));
        }
    }
    walked_print(&files)
}

/// Whether the file at `path` is in a folder of `CACHES`.
fn cached(path: &str) -> bool {
    path.split('/').any(|part| CACHES.contains(&part))
}

/// The print the files of commit `commit` have, checked out with nothing changed.
pub fn print_of_commit(dir: &Path, commit: &str) -> Option<String> {
    let tree = git::read(dir, &["rev-parse", "--verify", "--quiet", &format!("{commit}^{{tree}}")])?;
    Some(format!("git:{}", tree.trim()))
}

fn git_path(dir: &Path, name: &str) -> Option<PathBuf> {
    git::read(dir, &["rev-parse", "--git-path", name]).map(|p| dir.join(p.trim_end()))
}

/// The tree of `dir`'s files. Git writes the objects it makes and the index it stages them in to a
/// folder of their own, gone afterwards.
fn tree(dir: &Path) -> Option<String> {
    let own = tempfile::tempdir().ok()?;
    let (index, objects) = (own.path().join("index"), own.path().join("objects"));
    std::fs::create_dir(&objects).ok()?;
    let shared = git_path(dir, "objects")?;
    // Its times let Git skip the files it has read before; a repository without one has none.
    let _ = std::fs::copy(git_path(dir, "index")?, &index);
    // Every file counts as a big one, which Git puts in one pack: a file of its own for each of thousands
    // takes seconds.
    let quick = ["-c", "core.compression=0", "-c", "core.bigFileThreshold=1"];
    let run = |args: &[&str]| -> Option<String> {
        let out = git::command(dir)
            .args(["-c", "core.hooksPath=/dev/null", "-c", "advice.addEmbeddedRepo=false"])
            .args(quick)
            .args(args)
            .env("GIT_INDEX_FILE", &index)
            .env("GIT_OBJECT_DIRECTORY", &objects)
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &shared)
            .start_output()
            .ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let caches = CACHES.map(|c| format!(":(top,exclude,glob)**/{c}/**"));
    let add = ["add", "-A", "--", ":/"].into_iter().chain(caches.iter().map(String::as_str)).collect::<Vec<_>>();
    // A file an agent removes while it is read fails the first try.
    run(&add).or_else(|| run(&add))?;
    run(&["write-tree"])
}

/// Every file under `dir` with its size and time, hidden, cache and build folders left out.
fn walk(dir: &Path) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let mut todo: Vec<PathBuf> = vec![dir.to_path_buf()];
    while let Some(at) = todo.pop() {
        for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(meta) = entry.path().symlink_metadata() else { continue };
            if meta.is_dir() {
                if !name.starts_with('.') && !CACHES.contains(&name.as_str()) && !BUILT.contains(&name.as_str()) {
                    todo.push(entry.path());
                }
                continue;
            }
            if name == ".DS_Store" {
                continue;
            }
            if files.len() >= WALKED {
                return files;
            }
            let path = entry.path();
            let rel = path.name_from(dir).unwrap_or_else(|| path.written());
            files.insert(rel, state(&meta));
        }
    }
    files
}

/// A file's size and time.
fn state(meta: &std::fs::Metadata) -> String {
    let time = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    format!("{}:{}", meta.len(), time.map_or(0, |t| t.as_nanos()))
}

fn walked_print(files: &BTreeMap<String, String>) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for (path, state) in files {
        hash.update(format!("{path}\0{state}\0"));
    }
    format!("dir:{}", crate::util::hex(&hash.finalize()))
}

/// The files in a directory at one moment, told apart by name.
#[derive(Debug)]
pub struct Files {
    print: String,
    /// The commit checked out; empty outside a repository.
    head: String,
    /// In a repository, a hash of each file that differs from `head`; outside one, every file.
    /// None when there are too many to name.
    files: Option<BTreeMap<String, String>>,
}

impl Files {
    pub fn of(dir: &Path, repo: bool) -> Files {
        let head = repo.then(|| git::read(dir, &["rev-parse", "HEAD"])).flatten().unwrap_or_default();
        let files = if repo { differing(dir) } else { Some(walk(dir)).filter(|f| f.len() <= NAMED) };
        Files { print: print(dir, repo, &BTreeSet::new()), head: head.trim().to_string(), files }
    }

    pub fn print(&self) -> &str {
        &self.print
    }

    /// The files of `dir` that are not now, in `self`, what they were in `earlier`; `None` when
    /// they are the same. Empty when they changed but there are too many to tell which.
    pub fn changed_since(&self, earlier: &Files, dir: &Path) -> Option<Vec<String>> {
        if self.print == earlier.print {
            return None;
        }
        let (Some(files), Some(were)) = (&self.files, &earlier.files) else { return Some(vec![]) };
        let now = files.iter().filter(|(p, h)| were.get(*p) != Some(*h)).map(|(p, _)| p.clone());
        let gone = were.keys().filter(|p| !files.contains_key(*p)).cloned();
        let mut paths: Vec<String> = now.chain(gone).collect();
        if self.head != earlier.head {
            let listed = git::read(dir, &["diff", "--name-only", "--relative", "-z", &earlier.head, &self.head]);
            paths.extend(listed.iter().flat_map(|l| l.split('\0')).filter(|p| !p.is_empty()).map(str::to_owned));
        }
        paths.retain(|p| !cached(p));
        paths.sort();
        paths.dedup();
        Some(paths)
    }
}

/// A hash of every file that differs from the commit checked out or is not tracked (`state_of`), an
/// Agent's own untracked settings aside (`git::agent_settings`); none
/// when there are too many to name, or git cannot tell.
pub fn differing(dir: &Path) -> Option<BTreeMap<String, String>> {
    let changed = git::read(dir, &["ls-files", "-z", "--modified", "--deleted"])?;
    let new = git::read(dir, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    let new = new.split('\0').filter(|p| !git::agent_settings(p));
    let staged = git::read(dir, &["diff-index", "-z", "--name-only", "--relative", "--cached", "HEAD"]);
    let paths: BTreeSet<&str> = changed
        .split('\0')
        .chain(new)
        .chain(staged.iter().flat_map(|s| s.split('\0')))
        .filter(|p| !p.is_empty())
        .collect();
    if paths.len() > NAMED {
        return None;
    }
    Some(paths.into_iter().map(|p| (p.to_string(), state_of(dir, p))).collect())
}

/// What file `path` of `dir` holds, as `differing` tells it; every file that is gone, and every folder,
/// the same.
pub fn state_of(dir: &Path, path: &str) -> String {
    git::file_hash(&dir.join(path)).unwrap_or_else(|| "deleted".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, text: &str) {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The print is of the files, not of what is committed or staged; making it writes nothing to
    /// the repository, and ignored files are no part of it.
    #[test]
    fn a_repositorys_print_is_its_files() {
        let dir = crate::testkit::scratch::dir("files-git");
        let git = |args: &[&str]| crate::testkit::git(&dir, args);
        git(&["init", "-q"]);
        write(&dir, "a.txt", "a\n");
        write(&dir, ".gitignore", "made.log\n");
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "init"]);
        let none = BTreeSet::new();
        let clean = print(&dir, true, &none);
        assert_eq!(print_of_commit(&dir, "HEAD"), Some(clean.clone()));

        write(&dir, "made.log", "x");
        write(&dir, "sub/__pycache__/a.pyc", "x");
        assert_eq!(print(&dir, true, &none), clean, "ignored, and a cache nobody ignores");
        std::fs::remove_dir_all(dir.join("sub")).unwrap();
        let objects = || walk(&dir.join(".git/objects")).len();
        let (index, before) = (std::fs::read(dir.join(".git/index")).unwrap(), objects());
        write(&dir, "sub/new.txt", "n\n");
        let changed = print(&dir, true, &none);
        assert!(changed != clean && changed.starts_with("git:"), "{changed}");
        assert_eq!((std::fs::read(dir.join(".git/index")).unwrap(), objects()), (index, before), "nothing written");

        git(&["add", "-A"]);
        assert_eq!(print(&dir, true, &none), changed, "staged");
        git(&["commit", "-q", "-m", "more"]);
        assert_eq!(print(&dir, true, &none), changed, "committed");
        std::fs::remove_file(dir.join("sub/new.txt")).unwrap();
        assert_eq!(print(&dir, true, &none), clean, "taken back");
    }

    /// The print takes the files in as big ones, `git add` here as what they are: the tree is the same, for an
    /// empty file and for one whose line endings Git turns too.
    #[test]
    fn a_print_is_the_tree_git_makes_by_itself() {
        let dir = crate::testkit::scratch::dir("files-tree");
        let git = |args: &[&str]| crate::testkit::git(&dir, args);
        git(&["init", "-q"]);
        write(&dir, ".gitattributes", "*.txt text\n*.raw -text\n");
        write(&dir, "plain.md", "a\n");
        write(&dir, "empty.md", "");
        write(&dir, "turned.txt", "a\r\nb\r\n");
        write(&dir, "kept.raw", "a\r\nb\r\n");
        let taken = print(&dir, true, &BTreeSet::new());
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "all"]);
        assert_eq!(print_of_commit(&dir, "HEAD"), Some(taken));
        let stored = |name: &str| git::read(&dir, &["cat-file", "blob", &format!("HEAD:{name}")]);
        assert_eq!(stored("turned.txt").as_deref(), Some("a\nb\n"), "turned on the way in");
        assert_eq!(stored("kept.raw").as_deref(), Some("a\r\nb\r\n"));
    }

    /// Which files changed is told by name, also when they were staged or committed meanwhile.
    #[test]
    fn what_changed_is_named() {
        let dir = crate::testkit::scratch::dir("files-named");
        let git = |args: &[&str]| crate::testkit::git(&dir, args);
        git(&["init", "-q"]);
        for name in ["a.txt", "b.txt", "c.txt"] {
            write(&dir, name, "1\n");
        }
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "init"]);
        write(&dir, "a.txt", "changed before\n");
        let before = Files::of(&dir, true);
        assert_eq!(Files::of(&dir, true).changed_since(&before, &dir), None);
        write(&dir, "b.txt", "2\n");
        write(&dir, "node_modules/x/i.js", "x");
        std::fs::remove_file(dir.join("c.txt")).unwrap();
        assert_eq!(Files::of(&dir, true).changed_since(&before, &dir).unwrap(), ["b.txt", "c.txt"]);
        git(&["add", "b.txt"]);
        git(&["commit", "-q", "-m", "b"]);
        assert_eq!(Files::of(&dir, true).changed_since(&before, &dir).unwrap(), ["b.txt", "c.txt"]);
    }

    /// Outside a repository the files' sizes and times tell, what tools make left out.
    #[test]
    fn a_plain_folder_is_told_by_its_files() {
        let dir = crate::testkit::scratch::dir("files-plain");
        write(&dir, "notes/a.md", "a");
        let before = Files::of(&dir, false);
        assert!(before.print().starts_with("dir:"));
        write(&dir, "node_modules/x/i.js", "x");
        write(&dir, ".cache/y", "y");
        assert_eq!(Files::of(&dir, false).changed_since(&before, &dir), None);
        write(&dir, "notes/b.md", "b");
        assert_eq!(Files::of(&dir, false).changed_since(&before, &dir).unwrap(), ["notes/b.md"]);

        // Past what is named on either side, none is: not every file there was.
        for i in 0..NAMED {
            write(&dir, &format!("made/{i}"), "");
        }
        let many = Files::of(&dir, false);
        assert_eq!(many.changed_since(&before, &dir).unwrap(), Vec::<String>::new());
        assert_eq!(before.changed_since(&many, &dir).unwrap(), Vec::<String>::new());
    }

    /// Outside a repository what somebody edited counts where the walk does not look, but not in a
    /// cache; with nothing there, the print is the one of the walk.
    #[test]
    fn what_was_edited_counts_in_any_folder() {
        let dir = crate::testkit::scratch::dir("files-edited");
        write(&dir, "a.md", "a");
        write(&dir, "dist/built.js", "x");
        write(&dir, "node_modules/x/i.js", "x");
        let print = |edited: &[&str]| print(&dir, false, &edited.iter().map(|p| p.to_string()).collect());
        let walked = print(&[]);
        assert_eq!(print(&["a.md", "node_modules/x/i.js", "dist/gone.js", "dist"]), walked);
        let edited = print(&["dist/built.js"]);
        assert_ne!(edited, walked);
        write(&dir, "dist/built.js", "longer");
        assert_eq!(print(&[]), walked, "nobody is on record as having edited it");
        assert_ne!(print(&["dist/built.js"]), edited);
    }
}
