//! Where a run's files are counted from. Git counts from the top of the working tree; agents, and
//! what a subtask owns, from the folder their sessions start in, which is another one when the
//! project is a folder of its repository (`apps/client`). `Tree` is the one place that turns either
//! into a `TreePath`; what is compared, and what git is asked about, takes nothing else.

use crate::run::subtasks::{SubtaskDef, covers, overlaps};
use janus_base::files::Files;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// A file of the working tree, or a folder of it, from its top. Only `Tree` makes one.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TreePath(String);

impl TreePath {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where a path an agent wrote lies: in the working tree, or outside it (as it was written). Only
/// the first is part of the work the delivery brings back.
#[derive(Debug, PartialEq, Eq)]
pub enum Place {
    Inside(TreePath),
    Outside(String),
}

/// The files a run works on: the top of its worktree and the project's folder in it.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    root: PathBuf,
    /// The project's folder from `root` (`apps/client`), empty when it is `root` itself.
    project: String,
}

impl Tree {
    /// The tree of a run whose sessions start in `workdir`, in the worktree at `worktree`. Without
    /// a worktree (work in place), or when `workdir` is not in it, it is `workdir` alone.
    pub fn of(workdir: &Path, worktree: Option<&Path>) -> Tree {
        let real = workdir.real_path().unwrap_or_default();
        let project = |root: &Path| {
            let inside = workdir.strip_prefix(root).or_else(|_| real.strip_prefix(root)).ok()?;
            Some(inside.written())
        };
        match worktree.and_then(|root| Some((root, project(root)?))) {
            Some((root, project)) => Tree { root: root.to_path_buf(), project },
            None => Tree { root: workdir.to_path_buf(), project: String::new() },
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `path` as a tool call gave it (`edited_paths`: from the project's folder when it was in
    /// there, absolute when not). A file beside the project's folder is in the tree like any other.
    /// None for the project's folder itself, and for the top.
    pub fn place(&self, path: &str) -> Option<Place> {
        let written = Path::new(path);
        // Rooted, not absolute: on Windows `/tmp/a`, as Git Bash has it, names no drive.
        let from_top = match (written.has_root(), written.strip_prefix(&self.root)) {
            (false, _) => Path::new(&self.project).join(written),
            (true, Ok(inside)) => inside.to_path_buf(),
            (true, Err(_)) => match janus_base::files::resolved_within(written, &self.root) {
                Some(inside) => PathBuf::from(inside),
                None => return Some(Place::Outside(path.to_string())),
            },
        };
        let mut parts: Vec<&str> = vec![];
        for c in from_top.components() {
            match c {
                Component::Normal(x) => parts.push(x.to_str()?),
                Component::ParentDir if parts.pop().is_none() => return Some(Place::Outside(path.to_string())),
                _ => {}
            }
        }
        let path = parts.join("/");
        (!path.is_empty() && path != self.project).then_some(Place::Inside(TreePath(path)))
    }

    /// `path` from the project's folder, normalized already.
    fn in_project(&self, path: &str) -> TreePath {
        TreePath(if self.project.is_empty() { path.to_string() } else { format!("{}/{path}", self.project) })
    }

    /// What `def` owns.
    pub fn owned(&self, def: &SubtaskDef) -> Vec<TreePath> {
        def.owns.iter().map(|o| self.in_project(o)).collect()
    }

    /// Whether `def` owns `path`, or a folder it is in.
    pub fn owns(&self, def: &SubtaskDef, path: &TreePath) -> bool {
        self.owned(def).iter().any(|o| covers(&o.0, &path.0))
    }

    /// Whether changing `path` touches something `def` owns: a folder an agent's tool names holds
    /// the files in it.
    pub fn touches_owned(&self, def: &SubtaskDef, path: &TreePath) -> bool {
        self.owned(def).iter().any(|o| overlaps(&o.0, &path.0))
    }

    /// What the files are now, to compare with later (`changed_since`); `repo`: they are in Git.
    pub fn files(&self, repo: bool) -> Files {
        Files::of(&self.root, repo)
    }

    /// The files that are not now what they were in `earlier`; `None` when all are the same. Empty
    /// when they changed but there are too many to tell which.
    pub fn changed_since(&self, earlier: &Files, repo: bool) -> Option<Vec<TreePath>> {
        let changed = self.files(repo).changed_since(earlier, &self.root)?;
        Some(changed.into_iter().map(TreePath).collect())
    }

    /// The files changed against commit `against`, new ones not tracked yet included.
    pub fn changed(&self, against: &str) -> BTreeSet<TreePath> {
        // `--relative`: work in place may be in a folder of a repository too, where git would list
        // these from the repository's top and the new ones from here.
        // `--numstat`, not `--name-only`: that one also names a file written again as it was, or with the other
        // line endings, whose diff is empty.
        let counted = janus_base::git::files(&self.root, &["diff-index", "--numstat", "--relative", against]);
        let named = |line: String| line.splitn(3, '\t').nth(2).map(|p| TreePath(p.to_owned()));
        counted.into_iter().flatten().filter_map(named).chain(self.untracked(&[])).collect()
    }

    /// The files within `scope` (everything when empty) git does not track yet, ignored ones left out.
    pub fn untracked(&self, scope: &[TreePath]) -> Vec<TreePath> {
        let scope = pathspecs(scope);
        let listed = janus_base::git::scoped_files(&self.root, &["ls-files", "--others", "--exclude-standard"], &scope);
        listed.into_iter().flatten().map(TreePath).collect()
    }

    /// `git diff --shortstat` against `against` within `scope`.
    pub fn stat(&self, against: &str, scope: &[TreePath]) -> String {
        let args = ["diff-index", "--shortstat", "--relative", against];
        janus_base::git::scoped_output(&self.root, &args, &pathspecs(scope))
    }

    /// What the files differ from the commit `against` by within `scope` (everything when empty),
    /// untracked files included as diffs against an empty file.
    pub fn diff(&self, against: &str, scope: &[TreePath]) -> String {
        // `diff-index`, not `diff`: porcelain `git diff` refreshes the index even with optional locks
        // off.
        let args = ["diff-index", "-p", "--relative", against];
        let mut diff = janus_base::git::scoped_output(&self.root, &args, &pathspecs(scope));
        // Untracked files have no `diff-index` entry. Each is a diff against an empty file so the
        // output carries its content, then they are listed so a review can mark them as new files.
        let new = self.untracked(scope);
        let names: Vec<&str> = new.iter().map(TreePath::as_str).collect();
        diff.push_str(&janus_base::git::new_file_diffs(&self.root, &names));
        if !new.is_empty() {
            // One a line, quoted as in the headers above where a name needs it.
            let lines: String = names.iter().map(|p| janus_base::git::quoted(p) + "\n").collect();
            diff.push_str(&format!("\n# 未跟踪的新文件\n{lines}"));
        }
        diff
    }

    /// `path` as agents and the people reading them write it: from the project's folder, like what
    /// a subtask owns (`budget.py`, `../../lib/util.py`).
    pub fn said(&self, path: &TreePath) -> String {
        let (mut at, mut path) = (self.project.split('/').filter(|x| !x.is_empty()).peekable(), path.as_str());
        while let Some(folder) = at.peek() {
            let Some(rest) = path.strip_prefix(*folder).and_then(|r| r.strip_prefix('/')) else { break };
            path = rest;
            at.next();
        }
        "../".repeat(at.count()) + path
    }

    /// `said` for a file a saved diff names, as `diff` wrote it.
    pub fn said_of_diff(&self, path: &str) -> String {
        self.said(&TreePath(path.to_string()))
    }

    /// `said` for each of `paths`.
    pub fn all_said<'a>(&self, paths: impl IntoIterator<Item = &'a TreePath>) -> Vec<String> {
        paths.into_iter().map(|p| self.said(p)).collect()
    }
}

/// A file as an agent names it, known to be in the tree.
#[cfg(test)]
impl Tree {
    pub fn file(&self, path: &str) -> TreePath {
        match self.place(path) {
            Some(Place::Inside(p)) => p,
            other => panic!("{path} is not in the tree: {other:?}"),
        }
    }
}

fn pathspecs(scope: &[TreePath]) -> Vec<String> {
    scope.iter().map(|p| p.0.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A repository with `files` committed, resolved as an agent's tools report it.
    fn repo(name: &str, files: &[&str]) -> PathBuf {
        let dir = janus_base::testkit::scratch::dir(name).real_path().unwrap();
        let git = |args: &[&str]| {
            janus_base::testkit::git(&dir, args);
        };
        git(&["init", "-q"]);
        for f in files {
            write(&dir, f, "a\n");
        }
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "init"]);
        dir
    }

    fn write(dir: &Path, name: &str, text: &str) {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn strs<'a>(paths: impl IntoIterator<Item = &'a TreePath>) -> Vec<&'a str> {
        paths.into_iter().map(TreePath::as_str).collect()
    }

    /// Where git writes files with `\r\n` (`core.autocrlf`, as Git for Windows is installed), only what somebody
    /// changed is a change: not the line endings of a file written again, nor those of a new one.
    #[test]
    fn line_endings_git_changes_are_no_change() {
        let dir = repo("autocrlf", &["same.txt", "edited.txt", "touched.txt", "gone.txt"]);
        janus_base::testkit::git(&dir, &["config", "core.autocrlf", "true"]);
        for f in ["same.txt", "edited.txt", "touched.txt", "gone.txt"] {
            write(&dir, f, "1\n2\n3\n");
        }
        janus_base::testkit::git(&dir, &["commit", "-q", "-m", "three lines", "."]);
        for f in ["same.txt", "edited.txt", "touched.txt", "gone.txt"] {
            std::fs::remove_file(dir.join(f)).unwrap();
        }
        janus_base::testkit::git(&dir, &["checkout", "-q", "--", "."]);
        assert_eq!(std::fs::read(dir.join("same.txt")).unwrap(), b"1\r\n2\r\n3\r\n", "checked out as on Windows");
        let tree = Tree::of(&dir, None);
        assert!(tree.changed("HEAD").is_empty());

        write(&dir, "same.txt", "1\n2\n3\n");
        write(&dir, "touched.txt", "1\r\n2\r\n3\r\n");
        write(&dir, "edited.txt", "1\n2 改\n3\n");
        write(&dir, "新 增.md", "a\r\nb\r\n");
        std::fs::remove_file(dir.join("gone.txt")).unwrap();
        assert_eq!(strs(&tree.changed("HEAD")), ["edited.txt", "gone.txt", "新 增.md"]);
        let diff = tree.diff("HEAD", &[]);
        assert!(!diff.contains('\r') && !diff.contains("same.txt") && !diff.contains("touched.txt"), "{diff:?}");
        assert!(diff.contains(" 1\n-2\n+2 改\n 3\n") && diff.contains("+a\n+b\n"), "{diff}");
    }

    /// Untracked new files are part of a diff, content included, so a review can show them;
    /// the trailing list keeps marking them as new files.
    #[test]
    fn untracked_files_come_with_their_content() {
        let dir = repo("untracked-diff", &["a.txt"]);
        write(&dir, "研究.md", "# 笔记\n内容\n");
        let tree = Tree::of(&dir, None);
        let diff = tree.diff("HEAD", &[]);
        assert!(diff.contains("diff --git a/研究.md b/研究.md"), "{diff}");
        assert!(diff.contains("\n+# 笔记\n"), "{diff}");
        assert!(diff.contains("\n+内容\n"), "{diff}");
        assert!(diff.contains("# 未跟踪的新文件\n研究.md"), "{diff}");

        let scoped = tree.diff("HEAD", &[tree.file("a.txt")]);
        assert!(!scoped.contains("研究.md"), "outside the scope: {scoped}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// In a project that is a folder of its repository, what git says is changed and what an agent
    /// says it changed are one path; the new files beside the folder are listed too.
    #[test]
    fn a_project_in_a_folder_counts_from_the_repositorys_top() {
        let dir = repo("tree-folder", &["apps/client/a.py", "lib/b.py"]);
        for f in ["apps/client/a.py", "apps/client/new.md", "lib/b.py", "lib/new.py"] {
            write(&dir, f, "b\n");
        }
        let tree = Tree::of(&dir.join("apps/client"), Some(&dir));
        let changed = tree.changed("HEAD");
        assert_eq!(strs(&changed), ["apps/client/a.py", "apps/client/new.md", "lib/b.py", "lib/new.py"]);
        assert!(changed.contains(&tree.file("a.py")) && changed.contains(&tree.file("./new.md")));
        assert_eq!(strs(&tree.untracked(&[])), ["apps/client/new.md", "lib/new.py"]);

        let own = [tree.file("a.py"), tree.file("new.md")];
        let diff = tree.diff("HEAD", &own);
        let headers: Vec<&str> = diff.lines().filter(|l| l.starts_with("+++ ")).collect();
        assert_eq!(headers, ["+++ b/apps/client/a.py", "+++ b/apps/client/new.md"]);
        assert!(tree.stat("HEAD", &own).contains("1 file changed"));
        assert_eq!(tree.diff("HEAD", &[]).matches("\n+++ ").count(), 4);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file beside the project's folder is in the tree however a tool call spells it; one that is
    /// in neither the worktree nor the person's folder is outside, as it was written.
    #[test]
    fn a_file_beside_the_projects_folder_is_in_the_tree() {
        let dir = repo("tree-beside", &["apps/client/a.py", "lib/b.py"]);
        let link = dir.with_file_name("tree-beside-link");
        let _ = janus_base::sys::remove_link(&link);
        janus_base::sys::link(&dir, &link).unwrap();
        let tree = Tree::of(&dir.join("apps/client"), Some(&dir));
        let at = |p: &Path| tree.file(&p.written());
        for spelled in [
            tree.file("../../lib/b.py"),
            at(&dir.join("lib/b.py")),
            at(&dir.join("apps/client/../../lib/b.py")),
            at(&link.join("lib/b.py")),
        ] {
            assert_eq!(spelled.as_str(), "lib/b.py");
        }
        for outside in ["../../../x.py", "/tmp/x.py"] {
            assert_eq!(tree.place(outside), Some(Place::Outside(outside.to_string())));
        }
        assert_eq!((tree.place("."), tree.place("../..")), (None, None), "a folder all of it is in");
        // Working in place, there is nothing beside the folder.
        let alone = Tree::of(&dir.join("apps/client"), None);
        assert_eq!(alone.place("../../lib/b.py"), Some(Place::Outside("../../lib/b.py".to_string())));

        let before = tree.files(true);
        write(&dir, "lib/b.py", "b\n");
        assert_eq!(tree.changed_since(&before, true), Some(vec![tree.file("../../lib/b.py")]));
        janus_base::sys::remove_link(&link).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Work in place, in a folder of a repository: only what is in the folder, from there, both
    /// the tracked files and the new ones.
    #[test]
    fn work_in_place_counts_from_its_folder() {
        let dir = repo("tree-in-place", &["apps/client/a.py", "lib/b.py"]);
        for f in ["apps/client/a.py", "apps/client/new.md", "lib/b.py"] {
            write(&dir, f, "b\n");
        }
        let tree = Tree::of(&dir.join("apps/client"), None);
        assert_eq!(strs(&tree.changed("HEAD")), ["a.py", "new.md"]);
        assert!(tree.diff("HEAD", &[tree.file("a.py")]).contains("+++ b/a.py"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The folder is found in the worktree when the record spells it through a symlink.
    #[test]
    fn a_folder_spelled_through_a_symlink_is_the_same_folder() {
        let dir = repo("tree-symlink", &["apps/client/a.py"]);
        let link = dir.with_file_name("tree-symlink-link");
        let _ = janus_base::sys::remove_link(&link);
        janus_base::sys::link(&dir, &link).unwrap();
        let tree = Tree::of(&link.join("apps/client"), Some(&dir));
        assert_eq!(tree.file("a.py").as_str(), "apps/client/a.py");
        janus_base::sys::remove_link(&link).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A path is said as an agent in the project's folder writes it.
    #[test]
    fn a_path_is_said_from_the_projects_folder() {
        let tree = Tree::of(Path::new("/w/apps/client"), Some(Path::new("/w")));
        let said = |p: &str| tree.said(&TreePath(p.to_string()));
        assert_eq!(said("apps/client/src/a.py"), "src/a.py");
        assert_eq!(said("apps/web/a.py"), "../web/a.py");
        assert_eq!(said("lib/a.py"), "../../lib/a.py");
        assert_eq!(said("apps/clients/a.py"), "../clients/a.py");
        assert_eq!(tree.said_of_diff("apps/client/src/a.py"), "src/a.py");
        let top = Tree::of(Path::new("/w"), Some(Path::new("/w")));
        assert_eq!(top.said(&top.file("lib/a.py")), "lib/a.py");
    }
}
