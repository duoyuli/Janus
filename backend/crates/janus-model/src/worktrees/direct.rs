//! Committing what a run changed in the person's folder itself, where it worked without a copy: one
//! commit on the branch it started on, with the run's own files and nothing else. What the person
//! staged stays staged, their hooks do not run, and the commit is theirs in name and signature. What
//! stands in the way leaves everything as it was (`NotCommitted`).

use super::{BroughtBack, GitOp, Stop, current_branch, rev, unfinished};
use janus_base::files;
use janus_base::git::{complaint, read, write};
use janus_base::lang::Lang;
use janus_base::process::Start;
use janus_base::tr;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long another git in the folder (the person's) has to finish with the index.
const INDEX_FREE: Duration = Duration::from_secs(5);
/// How long signing may take: a program that asks for a passphrase waits for somebody.
const SIGNED_WITHIN: Duration = Duration::from_secs(60);
/// The most files named on one command line.
const AT_ONCE: usize = 500;

/// What `commit_own` came to.
#[derive(Debug, PartialEq)]
pub struct Committed {
    pub back: BroughtBack,
    /// Submodules and repositories inside this one the run changed: no part of the commit.
    pub left_out: Vec<String>,
}

/// Why a run's changes in the person's folder were not committed. They are all still there.
#[derive(Debug, Clone, PartialEq)]
pub enum NotCommitted {
    /// The repository is gone.
    Gone,
    /// The folder is on another branch now, or on none.
    Elsewhere {
        was: String,
        now: Option<String>,
    },
    /// The repository is in the middle of something.
    Halfway(GitOp),
    /// Somebody else changed these files of the run's too.
    Shared(Vec<String>),
    /// Too many files changed to tell whose each is.
    TooMany,
    /// These files of the run's are staged in another version than they have now.
    Staged(Vec<String>),
    /// The files or the branch changed while they were being committed.
    Moved,
    /// Another git keeps the index.
    Busy,
    /// Git does not know who commits.
    NoIdentity,
    /// The commit could not be signed as the person set it.
    Unsigned(String),
    Git(String),
}

/// `files` for the person, the first few by name.
pub fn named(files: &[String], l: Lang) -> String {
    let shown = files.iter().take(5).cloned().collect::<Vec<_>>().join(l.list_sep());
    match files.len() {
        n if n > 5 => tr!(l, "{shown} 等 {n} 个文件", "{shown} and others, {n} files in all"),
        _ => shown,
    }
}

impl NotCommitted {
    /// Why, for the person, a sentence.
    pub fn words(&self, l: Lang) -> String {
        let list = |files: &[String]| named(files, l);
        match self {
            NotCommitted::Gone => l.pick("仓库不在了", "the repository is gone").into(),
            NotCommitted::Elsewhere { was, now: Some(now) } => tr!(
                l,
                "任务开始时在分支 {was}，现在文件夹切到了 {now}",
                "the run started on branch {was}, and the folder is on {now} now"
            ),
            NotCommitted::Elsewhere { was, now: None } => tr!(
                l,
                "任务开始时在分支 {was}，现在文件夹没有检出分支",
                "the run started on branch {was}, and the folder is on no branch now"
            ),
            NotCommitted::Halfway(what) => {
                let what = what.label(l);
                tr!(l, "仓库里有没做完的{what}", "the repository is in the middle of a {what}")
            }
            NotCommitted::Shared(files) => {
                let files = list(files);
                tr!(
                    l,
                    "任务改过的文件里，这些在任务之外也被改过，分不清哪些是任务改的：{files}",
                    "these files of the run's were also changed outside it, so whose changes are whose cannot be told: {files}"
                )
            }
            NotCommitted::TooMany => l
                .pick(
                    "改动的文件太多，分不清哪些是任务改的",
                    "too many files changed to tell which ones the run changed",
                )
                .into(),
            NotCommitted::Staged(files) => {
                let files = list(files);
                tr!(
                    l,
                    "这些文件在暂存区里的版本和现在的不一样：{files}",
                    "these files are staged in another version than they have now: {files}"
                )
            }
            NotCommitted::Moved => l
                .pick("提交的时候文件或分支又变了", "the files or the branch changed while they were being committed")
                .into(),
            NotCommitted::Busy => {
                l.pick("另一个 git 命令正占着仓库", "another git command is using the repository").into()
            }
            NotCommitted::NoIdentity => {
                l.pick("git 没有设置提交用的名字和邮箱", "git has no name and email to commit with").into()
            }
            NotCommitted::Unsigned(err) => {
                let err = one_line(err);
                tr!(
                    l,
                    "你设置了提交要签名，但没能签上：{err}",
                    "your commits are to be signed, and signing failed: {err}"
                )
            }
            NotCommitted::Git(err) => {
                let err = one_line(err);
                tr!(l, "git 出错：{err}", "git failed: {err}")
            }
        }
    }
}

/// What git said, in one line: each line of the note about a delivery is a sentence of its own.
fn one_line(said: &str) -> String {
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

type Done<T> = Result<T, NotCommitted>;

fn git<T>(done: anyhow::Result<T>) -> Done<T> {
    done.map_err(|err| NotCommitted::Git(format!("{err:#}")))
}

/// Commit `own`, files from the top of the repository at `top` each with what it held when it was
/// told to be the run's (`files::differing`), on `branch`, where the run started, as `message`.
/// Nothing is committed when they are as the last commit has them. The caller holds `WorktreeWrites`.
// @project-doc docs/decisions/20261228-where_work_happens.md#one_space
pub fn commit_own(top: &Path, branch: &str, own: &BTreeMap<String, String>, message: &str) -> Done<Committed> {
    let head = still_there(top, branch)?;
    let modules = git(submodules(top, |f| own.contains_key(f)))?;
    let (left_out, files): (Vec<&String>, Vec<&String>) =
        own.keys().partition(|f| f.ends_with('/') || modules.contains(f.as_str()));
    let left_out = left_out.into_iter().cloned().collect();
    let done = |result: String, brought| {
        let back = BroughtBack { result, onto: head.clone(), brought, set_aside: None };
        Ok(Committed { back, left_out })
    };
    let index_free = || !index_lock(top).is_some_and(|lock| lock.exists());
    if !wait_for(INDEX_FREE, index_free) {
        return Err(NotCommitted::Busy);
    }
    let tree = git(janus_base::git::tree_apart(top, &head, &files))?;
    if Some(&tree) == read(top, &["rev-parse", &format!("{head}^{{tree}}")]).map(|t| t.trim().to_string()).as_ref() {
        return done(head.clone(), false);
    }
    let apart = staged_apart(top, &head, &tree, &files)?;
    if !apart.is_empty() {
        return Err(NotCommitted::Staged(apart));
    }
    let commit = commit_tree(top, &tree, &head, message)?;
    // Written into the commit is what was judged to be the run's, on the branch it was judged on.
    if files.iter().any(|f| files::state_of(top, f) != own[*f]) || still_there(top, branch)? != head {
        return Err(NotCommitted::Moved);
    }
    let title = message.lines().next().unwrap_or_default();
    let ref_name = format!("refs/heads/{branch}");
    write(top, &["update-ref", "-m", &format!("commit: {title}"), &ref_name, &commit, &head])
        .map_err(|_| NotCommitted::Moved)?;
    // The index still has these files as the commit before; the rest of it is the person's.
    let unstaged = files.chunks(AT_ONCE).all(|some| {
        let mut args = vec!["--literal-pathspecs", "reset", "-q", "--"];
        args.extend(some.iter().map(|f| f.as_str()));
        wait_for(INDEX_FREE, || write(top, &args).is_ok())
    });
    if !unstaged {
        janus_base::config::log(format!("could not bring the index of {} up to {commit}", top.display()));
    }
    done(commit, true)
}

/// The commit `branch` is at, when the repository is there with that branch checked out and not in
/// the middle of anything.
fn still_there(top: &Path, branch: &str) -> Done<String> {
    if !top.is_dir() || read(top, &["rev-parse", "--git-dir"]).is_none() {
        return Err(NotCommitted::Gone);
    }
    if let Some(Stop::Unfinished { what, .. }) = unfinished(top) {
        return Err(NotCommitted::Halfway(what));
    }
    let now = current_branch(top);
    if now.as_deref() != Some(branch) {
        return Err(NotCommitted::Elsewhere { was: branch.to_string(), now });
    }
    rev(top, "HEAD").ok_or(NotCommitted::Gone)
}

/// The submodules of the repository at `top` among the files `of` picks.
pub(super) fn submodules(top: &Path, of: impl Fn(&str) -> bool) -> anyhow::Result<BTreeSet<String>> {
    if !top.join(".gitmodules").exists() {
        return Ok(BTreeSet::new());
    }
    let listed = janus_base::git::query_here(top, &["ls-files", "-s", "-z"])?;
    let links = listed.split('\0').filter(|l| l.starts_with("160000 "));
    Ok(links.filter_map(|l| l.split_once('\t')).map(|(_, f)| f.to_string()).filter(|f| of(f)).collect())
}

fn index_lock(top: &Path) -> Option<std::path::PathBuf> {
    read(top, &["rev-parse", "--git-path", "index.lock"]).map(|p| top.join(p.trim_end()))
}

fn wait_for(limit: Duration, ok: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !ok() {
        if start.elapsed() > limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

fn ran(cmd: &mut Command) -> Done<String> {
    let out = cmd.start_output().map_err(|e| NotCommitted::Git(e.to_string()))?;
    match out.status.success() {
        true => Ok(String::from_utf8_lossy(&out.stdout).trim().to_string()),
        false => Err(NotCommitted::Git(complaint(&out))),
    }
}

/// Those of `files` the index has neither as commit `head` does nor as `tree` does: the person
/// staged a version of their own.
fn staged_apart(top: &Path, head: &str, tree: &str, files: &[&String]) -> Done<Vec<String>> {
    let differ = |from: &str| -> Done<BTreeSet<String>> {
        let args = ["diff-index", "--cached", "--name-only", "--no-renames", "-z", from];
        let listed = git(janus_base::git::query_here(top, &args))?;
        Ok(listed.split('\0').filter(|f| !f.is_empty()).map(str::to_owned).collect())
    };
    let (staged, other) = (differ(head)?, differ(tree)?);
    Ok(files
        .iter()
        .filter(|f| staged.contains(f.as_str()) && other.contains(f.as_str()))
        .map(|f| f.to_string())
        .collect())
}

/// A commit of `tree` on `head`, by the person's own name and signed when they have theirs signed.
fn commit_tree(top: &Path, tree: &str, head: &str, message: &str) -> Done<String> {
    if read(top, &["var", "GIT_COMMITTER_IDENT"]).is_none() || read(top, &["var", "GIT_AUTHOR_IDENT"]).is_none() {
        return Err(NotCommitted::NoIdentity);
    }
    let signed = read(top, &["config", "--type=bool", "commit.gpgsign"]).is_some_and(|v| v.trim() == "true");
    let mut args = vec!["commit-tree", tree, "-p", head, "-m", message];
    if signed {
        args.push("-S");
    }
    let mut cmd = janus_base::git::command(top);
    cmd.args(["-c", "core.hooksPath=/dev/null"]).args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    if !signed {
        return ran(&mut cmd);
    }
    let failed = |e: std::io::Error| NotCommitted::Unsigned(e.to_string());
    let (mut child, family) = cmd.start_family().map_err(failed)?;
    let start = Instant::now();
    let status = loop {
        match child.try_wait().map_err(failed)? {
            Some(status) => break status,
            None if start.elapsed() > SIGNED_WITHIN => {
                family.stop();
                let _ = child.wait();
                return Err(NotCommitted::Unsigned("timed out".into()));
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    family.let_go();
    // Either is a line or a few: neither fills its pipe before the end.
    let (mut out, mut err) = (vec![], vec![]);
    let _ = child.stdout.take().map(|mut o| o.read_to_end(&mut out));
    if status.success() {
        return Ok(String::from_utf8_lossy(&out).trim().to_string());
    }
    let _ = child.stderr.take().map(|mut e| e.read_to_end(&mut err));
    Err(NotCommitted::Unsigned(complaint(&std::process::Output { status, stdout: out, stderr: err })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::testkit::{git_as, scratch, write as put};
    use std::path::PathBuf;

    fn git(dir: &Path, args: &[&str]) -> String {
        git_as(dir, args, &[])
    }

    /// A repository with a.txt and b.txt committed, and who commits in it.
    fn repo(name: &str) -> (PathBuf, String) {
        let dir = scratch::dir(&format!("direct-{name}"));
        git(&dir, &["init", "-q"]);
        git(&dir, &["config", "user.name", "Person"]);
        git(&dir, &["config", "user.email", "p@example.com"]);
        put(&dir.join("a.txt"), "a\n");
        put(&dir.join("b.txt"), "b\n");
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-q", "-m", "init"]);
        let branch = current_branch(&dir).unwrap();
        (dir, branch)
    }

    fn own(dir: &Path, files: &[&str]) -> BTreeMap<String, String> {
        files.iter().map(|f| (f.to_string(), files::state_of(dir, f))).collect()
    }

    fn commit(dir: &Path, branch: &str, files: &[&str]) -> Done<Committed> {
        commit_own(dir, branch, &own(dir, files), "改首页\n\nJanus 任务 r1")
    }

    /// Nothing moved: the branch, what is staged, the files.
    fn untouched<T>(dir: &Path, act: impl FnOnce() -> T) -> T {
        let look = || {
            (git(dir, &["rev-parse", "HEAD"]), git(dir, &["status", "--porcelain"]), git(dir, &["diff", "--cached"]))
        };
        let before = look();
        let out = act();
        assert_eq!(look(), before);
        out
    }

    /// One commit by the person with the run's files alone: changed, new, with an odd name, deleted
    /// and made a folder. What they staged and what they left unstaged stay so, and no hook runs.
    #[test]
    fn only_the_runs_files_are_committed_and_the_index_stays_the_persons() {
        let (dir, branch) = repo("own");
        for hook in ["pre-commit", "commit-msg", "post-commit", "reference-transaction", "post-index-change"] {
            let at = dir.join(".git/hooks").join(hook);
            put(&at, &format!("#!/bin/sh\necho x > '{}/.git/{hook}-ran'\nexit 1\n", dir.display()));
            janus_base::sys::make_executable(&at).unwrap();
        }
        for f in ["gone.txt", "file", "theirs.txt"] {
            put(&dir.join(f), "x\n");
        }
        git_as(&dir, &["-c", "core.hooksPath=/dev/null", "add", "-A"], &[]);
        git_as(&dir, &["-c", "core.hooksPath=/dev/null", "commit", "-q", "-m", "more"], &[]);
        let start = git(&dir, &["rev-parse", "HEAD"]);

        put(&dir.join("a.txt"), "by the run\n");
        put(&dir.join("新 增.md"), "new\n");
        std::fs::remove_file(dir.join("gone.txt")).unwrap();
        std::fs::remove_file(dir.join("file")).unwrap();
        put(&dir.join("file/inside"), "in\n");
        put(&dir.join("theirs.txt"), "staged by the person\n");
        git_as(&dir, &["-c", "core.hooksPath=/dev/null", "add", "theirs.txt"], &[]);
        put(&dir.join("b.txt"), "not staged\n");
        put(&dir.join("draft.md"), "a draft\n");

        let made = commit(&dir, &branch, &["a.txt", "新 增.md", "gone.txt", "file", "file/inside"]).unwrap();
        assert!(made.back.brought && made.left_out.is_empty() && made.back.onto == start);
        assert_eq!(git(&dir, &["rev-parse", "HEAD"]), made.back.result);
        assert_eq!(git(&dir, &["rev-parse", "HEAD^"]), start);
        assert_eq!(git(&dir, &["log", "-1", "--format=%an <%ae> %s"]), "Person <p@example.com> 改首页");
        let files = git(&dir, &["-c", "core.quotePath=false", "show", "--name-status", "--no-renames", "--format="]);
        assert_eq!(files, "M\ta.txt\nD\tfile\nA\tfile/inside\nD\tgone.txt\nA\t新 增.md");
        for hook in ["pre-commit", "commit-msg", "post-commit", "reference-transaction", "post-index-change"] {
            assert!(!dir.join(format!(".git/{hook}-ran")).exists(), "{hook} ran");
        }
        assert_eq!(git(&dir, &["status", "--porcelain"]), "M b.txt\nM  theirs.txt\n?? draft.md");
        assert_eq!(std::fs::read_to_string(dir.join("b.txt")).unwrap(), "not staged\n");
        // As the last commit has them, there is nothing to commit.
        let again = untouched(&dir, || commit(&dir, &branch, &["a.txt"])).unwrap();
        assert!(!again.back.brought && again.back.result == made.back.result);
    }

    /// Staged as it is now, or as it was, a file of the run's goes into the commit; another version
    /// staged of it is somebody's, and nothing is committed.
    #[test]
    fn a_version_staged_apart_stops_it() {
        let (dir, branch) = repo("staged");
        put(&dir.join("a.txt"), "half\n");
        git(&dir, &["add", "a.txt"]);
        put(&dir.join("a.txt"), "whole\n");
        let stopped = untouched(&dir, || commit(&dir, &branch, &["a.txt"]));
        assert_eq!(stopped, Err(NotCommitted::Staged(vec!["a.txt".into()])));
        git(&dir, &["add", "a.txt"]);
        assert!(commit(&dir, &branch, &["a.txt"]).unwrap().back.brought);
        assert_eq!(git(&dir, &["status", "--porcelain"]), "");
        git(&dir, &["rm", "-q", "--cached", "b.txt"]);
        put(&dir.join("b.txt"), "changed\n");
        assert_eq!(commit(&dir, &branch, &["b.txt"]), Err(NotCommitted::Staged(vec!["b.txt".into()])));
    }

    /// Another branch, none, a merge halfway, the index in use, no name to commit with, the repository
    /// gone: each leaves all as it is and says which.
    #[test]
    fn what_stands_in_the_way_leaves_everything_as_it_was() {
        let (dir, branch) = repo("way");
        put(&dir.join("a.txt"), "by the run\n");
        let stopped = |why: NotCommitted| {
            assert_eq!(untouched(&dir, || commit(&dir, &branch, &["a.txt"])), Err(why));
        };
        git(&dir, &["checkout", "-q", "-b", "other"]);
        stopped(NotCommitted::Elsewhere { was: branch.clone(), now: Some("other".into()) });
        git(&dir, &["checkout", "-q", "--detach"]);
        stopped(NotCommitted::Elsewhere { was: branch.clone(), now: None });
        git(&dir, &["checkout", "-q", &branch]);

        let head = git(&dir, &["rev-parse", "HEAD"]);
        put(&dir.join(".git/MERGE_HEAD"), &format!("{head}\n"));
        stopped(NotCommitted::Halfway(GitOp::Merge));
        std::fs::remove_file(dir.join(".git/MERGE_HEAD")).unwrap();
        std::fs::create_dir(dir.join(".git/rebase-merge")).unwrap();
        stopped(NotCommitted::Halfway(GitOp::Rebase));
        std::fs::remove_dir(dir.join(".git/rebase-merge")).unwrap();

        put(&dir.join(".git/index.lock"), "");
        assert_eq!(commit(&dir, &branch, &["a.txt"]), Err(NotCommitted::Busy));
        std::fs::remove_file(dir.join(".git/index.lock")).unwrap();

        git(&dir, &["config", "user.name", ""]);
        stopped(NotCommitted::NoIdentity);
        git(&dir, &["config", "user.name", "Person"]);

        // Changed after it was judged to be the run's.
        let judged = own(&dir, &["a.txt"]);
        put(&dir.join("a.txt"), "and the person\n");
        let late = untouched(&dir, || commit_own(&dir, &branch, &judged, "x"));
        assert_eq!(late, Err(NotCommitted::Moved));
        assert_eq!(commit(&dir.join("nowhere"), &branch, &[]), Err(NotCommitted::Gone));
    }

    /// Signed as the person set it, or not committed at all.
    #[test]
    fn a_commit_is_signed_as_the_person_set_it_or_not_made() {
        let (dir, branch) = repo("signed");
        let signer = |body: &str| {
            let at = dir.join(".git/signer");
            put(&at, &format!("#!/bin/sh\n{body}\n"));
            janus_base::sys::make_executable(&at).unwrap();
            git(&dir, &["config", "gpg.program", at.to_str().unwrap()]);
        };
        git(&dir, &["config", "commit.gpgsign", "true"]);
        put(&dir.join("a.txt"), "by the run\n");
        signer("echo 'no secret key' >&2; exit 2");
        let stopped = untouched(&dir, || commit(&dir, &branch, &["a.txt"]));
        assert!(matches!(&stopped, Err(NotCommitted::Unsigned(why)) if why.contains("no secret key")), "{stopped:?}");
        assert_eq!(stopped.unwrap_err().words(Lang::Zh).lines().count(), 1);
        signer(
            "cat >/dev/null; echo '[GNUPG:] SIG_CREATED D' >&2; echo '-----BEGIN PGP SIGNATURE-----'; echo x; echo '-----END PGP SIGNATURE-----'",
        );
        assert!(commit(&dir, &branch, &["a.txt"]).unwrap().back.brought);
        assert!(git(&dir, &["cat-file", "commit", "HEAD"]).contains("gpgsig -----BEGIN PGP SIGNATURE-----"));
    }

    /// A submodule the run moved, and a repository it made inside this one, are left out and named.
    #[test]
    fn repositories_inside_are_left_out() {
        let (dir, branch) = repo("modules");
        let (inner, _) = repo("modules-inner");
        git(&dir, &["-c", "protocol.file.allow=always", "submodule", "add", "-q", inner.to_str().unwrap(), "lib"]);
        git(&dir, &["commit", "-q", "-m", "lib"]);
        git(
            &dir.join("lib"),
            &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "moved"],
        );
        git(&dir, &["init", "-q", "made"]);
        put(&dir.join("made/x"), "x");
        put(&dir.join("a.txt"), "by the run\n");
        let changed = files::differing(&dir).unwrap();
        assert_eq!(changed.keys().map(String::as_str).collect::<Vec<_>>(), ["a.txt", "lib", "made/"]);
        let made = commit_own(&dir, &branch, &changed, "x").unwrap();
        assert_eq!(made.left_out, ["lib", "made/"]);
        assert_eq!(git(&dir, &["show", "--name-only", "--format="]), "a.txt");
        assert_eq!(git(&dir, &["status", "--porcelain"]), "M lib\n?? made/");
    }
}
