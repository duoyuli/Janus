//! What git shows of one turn of a chat: the repository as the turn found it against how it left it. It
//! tells what became different meanwhile, never who did it.

use super::{Checkout, current_branch, is_ancestor, rev};
use anyhow::{Context, Result};
use janus_base::git::{Scratch, names};
use janus_base::lang::Lang;
use janus_base::tr;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A repository as a turn found it. Its files are kept in a folder of its own until this is dropped;
/// nothing of the person's is written.
pub struct TurnStart {
    git: Scratch,
    top: PathBuf,
    tree: String,
    head: Option<String>,
    branch: Option<String>,
}

/// What became different in a repository during a turn (the `git` of the event that ends it).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnGit {
    /// The files that are not as they were, committed or not; ignored ones are not seen.
    pub files: usize,
    /// The commits added to what was checked out; `None` when the history was changed or another branch
    /// checked out, where a count would take in others.
    pub commits: Option<usize>,
    /// The branch checked out now.
    pub branch: Option<String>,
    /// Another branch was checked out as it began.
    pub switched: bool,
    /// How its copy stands; `None` when it works in the person's folder itself.
    pub copy: Option<CopyThen>,
}

/// What of a copy is not on the person's branch as a turn ends, all turns together (`ChatChanges`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyThen {
    pub files: usize,
    /// The branch it goes to; `None` when the person had none checked out.
    pub branch: Option<String>,
    /// Some were not there as the turn began.
    pub before: bool,
}

impl TurnStart {
    /// The repository `dir` is in as it is now; `None` outside one.
    pub fn of(dir: &Path) -> Result<Option<TurnStart>> {
        let Some(Checkout { top, branch, .. }) = Checkout::of(dir)? else { return Ok(None) };
        let git = Scratch::of(&top)?;
        let tree = git.tree(&[janus_base::git::no_agent_settings()])?;
        Ok(Some(TurnStart { head: rev(&top, "HEAD"), git, top, tree, branch }))
    }

    /// What is different since.
    pub fn since(&self) -> Result<TurnGit> {
        let now = self.git.tree(&[janus_base::git::no_agent_settings()])?;
        let args = ["diff-tree", "-r", "-z", "--no-renames", "--name-only", &self.tree, &now];
        let files = names(&self.git.run(&args)?).len();
        let branch = current_branch(&self.top);
        let switched = branch != self.branch;
        let commits = match (&self.head, rev(&self.top, "HEAD")) {
            (Some(from), Some(to)) if !switched && is_ancestor(&self.top, from, &to) => {
                let n = self.git.run(&["rev-list", "--count", &format!("{from}..{to}")])?;
                Some(n.trim().parse().context("git rev-list")?)
            }
            _ => None,
        };
        Ok(TurnGit { files, commits, branch, switched, copy: None })
    }
}

impl TurnGit {
    /// The one line that says it, to the person and to the steward's model alike: only what git shows, not
    /// whether that is right or enough, and in the person's own folder that it may be anyone's.
    // @project-doc docs/domains/20261206-steward_projects.md#chats
    pub fn line(&self, l: Lang) -> String {
        let n = self.files;
        let mut said = match (&self.copy, n) {
            (None, 0) => tr!(l, "这一轮期间仓库里没有文件变化", "no file in the repository changed during this turn"),
            (Some(_), 0) => tr!(l, "这一轮期间副本里没有文件变化", "no file in the copy changed during this turn"),
            (None, n) => tr!(
                l,
                "这一轮期间仓库里有 {n} 个文件变了（分不清是谁改的）",
                "files in the repository that changed during this turn, by whoever did it: {n}"
            ),
            (Some(_), n) => {
                tr!(l, "这一轮期间副本里有 {n} 个文件变了", "files in the copy that changed during this turn: {n}")
            }
        };
        let branch = self.branch.as_deref().filter(|_| self.copy.is_none());
        let commits = match (self.commits, branch) {
            (Some(0), _) if n == 0 => Some(tr!(l, "，也没有新提交", ", and there are no new commits")),
            (Some(0), _) => Some(tr!(l, "，没有新提交", "; no new commits")),
            (Some(c), Some(b)) => Some(tr!(l, "，{b} 上多了 {c} 个提交", "; new commits on {b}: {c}")),
            (Some(c), None) => Some(tr!(l, "，多了 {c} 个提交", "; new commits: {c}")),
            (None, _) => None,
        };
        said.extend(commits);
        if let Some(b) = self.branch.as_deref().filter(|_| self.switched) {
            said.push_str(&tr!(l, "，现在检出的分支是 {b}", "; the branch checked out now is {b}"));
        }
        if let Some(copy) = &self.copy {
            let into = copy.branch.as_deref();
            let left = crate::chat::still_in_copy(copy.files, into, l);
            let none_left = || {
                let into = into.unwrap_or(l.pick("你的文件夹", "your folder"));
                tr!(l, "副本里的改动 {into} 都有了", "{into} has all the changes in the copy")
            };
            // A copy nothing was ever changed in has nothing to say of it.
            let there = left.or_else(|| (copy.before || n > 0).then(none_left));
            if let Some(there) = there {
                said.push_str(l.pick("；", "; "));
                said.push_str(&there);
            }
        }
        tr!(l, "Git 里看到的：{said}。", "What git shows: {said}.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::testkit::{git, scratch, write};

    fn repo(name: &str) -> PathBuf {
        let repo = scratch::dir(&format!("turn-{name}")).join("repo");
        write(&repo.join("a.txt"), "a\n");
        write(&repo.join("b.txt"), "b\n");
        write(&repo.join(".gitignore"), "made/\n");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Person"]);
        git(&repo, &["config", "user.email", "p@example.com"]);
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "init"]);
        repo
    }

    /// What was there before the turn is none of it, what git does not see is none of it, and the person's
    /// files, index and history are as they were.
    #[test]
    fn only_what_became_different_meanwhile_counts() {
        let repo = repo("meanwhile");
        write(&repo.join("a.txt"), "the person's, half done\n");
        write(&repo.join("new.txt"), "theirs too\n");
        git(&repo, &["add", "new.txt"]);
        let theirs =
            || [&["status", "--porcelain"][..], &["diff", "--cached"], &["for-each-ref"]].map(|a| git(&repo, a));
        let before = theirs();
        let start = TurnStart::of(&repo).unwrap().unwrap();
        write(&repo.join("made/x"), "ignored");
        write(&repo.join("sub/.claude/settings.local.json"), "{}");
        let nothing = start.since().unwrap();
        assert_eq!((nothing.files, nothing.commits), (0, Some(0)));
        std::fs::remove_dir_all(repo.join("sub")).unwrap();
        assert_eq!(theirs(), before);
        assert_eq!(nothing.line(Lang::Zh), "Git 里看到的：这一轮期间仓库里没有文件变化，也没有新提交。");

        write(&repo.join("new.txt"), "changed again\n");
        std::fs::remove_file(repo.join("b.txt")).unwrap();
        let some = start.since().unwrap();
        assert_eq!(
            some.line(Lang::Zh),
            "Git 里看到的：这一轮期间仓库里有 2 个文件变了（分不清是谁改的），没有新提交。"
        );
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "all"]);
        let committed = start.since().unwrap();
        assert_eq!((committed.files, committed.commits), (2, Some(1)));
        assert!(committed.line(Lang::Zh).ends_with("，main 上多了 1 个提交。"), "{}", committed.line(Lang::Zh));
    }

    /// Commits that were there already are not told as new: another branch, or a history written anew.
    #[test]
    fn commits_are_not_counted_where_others_would_be() {
        let repo = repo("switched");
        git(&repo, &["checkout", "-q", "-b", "other"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "long ago"]);
        git(&repo, &["checkout", "-q", "main"]);
        let start = TurnStart::of(&repo).unwrap().unwrap();
        git(&repo, &["checkout", "-q", "other"]);
        let other = start.since().unwrap();
        assert_eq!((other.commits, other.switched), (None, true));
        assert_eq!(other.line(Lang::Zh), "Git 里看到的：这一轮期间仓库里没有文件变化，现在检出的分支是 other。");
        git(&repo, &["checkout", "-q", "main"]);
        git(&repo, &["commit", "-q", "--amend", "-m", "anew"]);
        let amended = start.since().unwrap();
        assert_eq!((amended.commits, amended.switched), (None, false));
        assert_eq!(amended.line(Lang::Zh), "Git 里看到的：这一轮期间仓库里没有文件变化。");
    }

    #[test]
    fn outside_a_repository_there_is_nothing_to_see() {
        let dir = scratch::dir("turn-outside").join("plain");
        write(&dir.join("a.txt"), "a\n");
        assert!(TurnStart::of(&dir).unwrap().is_none());
    }

    /// What of a copy is not on the branch is said with it, and that all of it is only where there was some.
    #[test]
    fn a_copy_says_what_has_not_reached_the_branch() {
        let turn = |files, left, before| TurnGit {
            files,
            commits: Some(0),
            copy: Some(CopyThen { files: left, branch: Some("main".into()), before }),
            ..TurnGit::default()
        };
        let line = |t: TurnGit| t.line(Lang::Zh).trim_start_matches("Git 里看到的：这一轮期间副本里").to_string();
        assert_eq!(line(turn(2, 3, true)), "有 2 个文件变了，没有新提交；3 个文件还在副本里，没进 main。");
        assert_eq!(line(turn(0, 3, true)), "没有文件变化，也没有新提交；3 个文件还在副本里，没进 main。");
        assert_eq!(line(turn(0, 0, true)), "没有文件变化，也没有新提交；副本里的改动 main 都有了。");
        assert_eq!(line(turn(0, 0, false)), "没有文件变化，也没有新提交。", "a question and its answer");
    }
}
