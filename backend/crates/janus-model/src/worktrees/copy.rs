//! A chat's copy of the person's repository: what the person had not committed goes in as a commit of its
//! own, which their folder, their index and their branch know nothing of; and what is in the copy that
//! the branch does not have is told from git alone, whoever brought the rest over and however (merged,
//! picked, squashed, by hand).

use super::direct::not_committed;
use super::rev;
use anyhow::{Context, Result};
use janus_base::git::{Scratch, commit_tree_apart, names, tree_apart};
use janus_base::lang::Lang;
use janus_base::tr;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

/// Who commits what the person left uncommitted when git does not know the person.
const JANUS: (&str, &str) = ("Janus", "janus@localhost");
/// The most files named on one command line.
const AT_ONCE: usize = 500;

/// What the person had not committed when a chat's copy was made of their repository, brought into it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Carried {
    /// The commit that holds it, on the one the copy was made of.
    pub commit: String,
    pub files: Vec<String>,
    /// Submodules and repositories inside this one with changes: they are no files of its.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
}

/// Commit what is not committed in the repository at `top` on `head`, the commit checked out, without
/// touching a file, the index or a branch: files not tracked too, ignored ones and an Agent's own
/// settings not. `None` when there is nothing. The commit is written to the repository, reachable
/// only from the copy made of it.
// @project-doc docs/decisions/20261228-where_work_happens.md#carried
pub fn commit_uncommitted(top: &Path, head: &str, l: Lang) -> Result<Option<Carried>> {
    let (files, left_out) = not_committed(top).context("读取仓库里没提交的改动失败")?;
    let tree = tree_apart(top, head, &files.iter().collect::<Vec<_>>()).context("没能带上你还没提交的改动")?;
    let before = janus_base::git::query_here(top, &["rev-parse", &format!("{head}^{{tree}}")])?;
    if tree == before.trim() {
        return Ok((!left_out.is_empty()).then(|| Carried { left_out, ..Carried::default() }));
    }
    let n = files.len();
    let message =
        tr!(l, "对话开始前还没提交的改动（{n} 个文件）", "Changes not committed before the chat began ({n} files)");
    let commit = commit_tree_apart(top, &tree, head, &message, JANUS).context("没能带上你还没提交的改动")?;
    Ok(Some(Carried { commit, files, left_out }))
}

/// Whether `commit` (`commit_uncommitted`) was brought into the copy at `copy`: it is there itself, or its
/// change is, as when it was put on other commits.
pub fn brought_in(copy: &Path, commit: &str) -> bool {
    let picked = || {
        let said = janus_base::git::query_here(copy, &["cherry", "HEAD", commit, &format!("{commit}^")]);
        said.is_ok_and(|s| s.starts_with('-'))
    };
    super::is_ancestor(copy, commit, "HEAD") || picked()
}

/// What a copy has that the person's branch does not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Left {
    /// The files merging the copy would change on the branch, or conflict on.
    pub files: Vec<String>,
    /// Those of them changed in the copy.
    pub own: Vec<String>,
    /// Those of them the person had changed before it was made, some of them changed in it since.
    pub carried: Vec<String>,
    /// `own` as they were changed in the copy, then `carried` as the person had changed them, after `CARRIED`.
    pub diff: String,
}

/// Where the diff of a copy goes on with what the person had changed before it was made (`Left::diff`).
pub const CARRIED: &str = "# 你原来没提交、带进来的";

/// Where the copy's result goes: the tip of `branch` in `repo`, or what is checked out there when the person was on
/// no branch; where the copy started (`base`) when the branch is gone.
pub fn tip_of(repo: &Path, branch: Option<&str>, base: &str) -> String {
    let at = branch.map_or_else(|| "HEAD".to_string(), |b| format!("refs/heads/{b}"));
    rev(repo, &at).unwrap_or_else(|| base.to_string())
}

/// What the copy at `copy` has, committed or not, that commit `tip` does not: tried by merging the two
/// apart from the repository, so that what reached the branch in another commit counts as there. A
/// change that conflicts with the branch counts as not there. `carried` is the commit of what the
/// person had not committed. Nothing when the copy itself changed none of it.
// @project-doc docs/decisions/20261228-where_work_happens.md#left
pub fn left(copy: &Path, tip: &str, carried: Option<&str>) -> Result<Left> {
    let git = Scratch::of(copy)?;
    let all = git.tree(&[janus_base::git::no_agent_settings()])?;
    let who = ["-c", "user.name=Janus", "-c", "user.email=janus@localhost", "commit-tree", "--no-gpg-sign"];
    let now = git.run(&[&who[..], &[&all, "-p", "HEAD", "-m", "now"]].concat())?;
    let now = now.trim();
    let (fork, code) = git.tried(&["merge-base", now, tip])?;
    // Nothing in common: a branch made anew under the same name.
    let fork =
        if code == 0 { fork.trim().to_string() } else { rev(copy, "HEAD").context("读取副本的提交失败")? };
    let differ = |from: &str, to: &str| -> Result<BTreeSet<String>> {
        let args = ["diff-tree", "-r", "-z", "--no-renames", "--name-only", from, to];
        Ok(names(&git.run(&args)?).into_iter().collect())
    };
    let files = match merged(&git, tip, now)? {
        Some((tree, conflicts)) => differ(tip, &tree)?.into_iter().chain(conflicts).collect(),
        // A git that cannot try it: what is on the branch in the very same words is there.
        None => &differ(&fork, now)? & &differ(tip, now)?,
    };
    // The person's own changes, on the commits the copy has taken in since: what it differs from is its own.
    let theirs = match carried.filter(|c| rev(copy, c).is_some()) {
        Some(commit) => put_on(&git, commit, &fork)?,
        None => fork.clone(),
    };
    let own: Vec<String> = differ(&theirs, now)?.intersection(&files).cloned().collect();
    if own.is_empty() {
        return Ok(Left::default());
    }
    let carried: Vec<String> = differ(&fork, &theirs)?.intersection(&files).cloned().collect();
    let diff = |from: &str, to: &str, files: &[String]| -> Result<String> {
        let shown = files.chunks(AT_ONCE).map(|some| {
            let mut args = vec!["--literal-pathspecs", "diff-tree", "-r", "-p", "--no-renames", from, to, "--"];
            args.extend(some.iter().map(String::as_str));
            git.run(&args)
        });
        shown.collect()
    };
    let mut both = diff(&theirs, now, &own)?;
    if !carried.is_empty() {
        both.push_str(&format!("{CARRIED}\n{}", diff(&fork, &theirs, &carried)?));
    }
    Ok(Left { files: files.into_iter().collect(), own, carried, diff: both })
}

/// The tree of commits `ours` and `theirs` merged, and the files that conflict; `None` when this git
/// cannot tell without a working tree (before 2.38).
fn merged(git: &Scratch, ours: &str, theirs: &str) -> Result<Option<(String, Vec<String>)>> {
    let args = ["merge-tree", "--write-tree", "--allow-unrelated-histories", "--no-messages", "--name-only", "-z"];
    let (said, code) = git.tried(&[&args[..], &[ours, theirs]].concat())?;
    if !matches!(code, 0 | 1) {
        return Ok(None);
    }
    let mut parts = names(&said).into_iter();
    Ok(parts.next().map(|tree| (tree, parts.collect())))
}

/// The tree of commit `on` with what commit `change` changed; a file both changed at odds is as in `change`.
fn put_on(git: &Scratch, change: &str, on: &str) -> Result<String> {
    let (start, files) = match merged(git, on, change)? {
        Some((tree, conflicts)) if conflicts.is_empty() => return Ok(tree),
        Some((tree, conflicts)) => (tree, conflicts),
        None => {
            let args = ["diff-tree", "-r", "-z", "--no-renames", "--name-only", &format!("{change}^"), change];
            (on.to_string(), names(&git.run(&args)?))
        }
    };
    git.run(&["read-tree", &start])?;
    for file in files {
        let entry = git.run(&["--literal-pathspecs", "ls-tree", "-z", change, "--", &file])?;
        let held = entry.split_once('\t').and_then(|(what, _)| {
            let mut what = what.split(' ');
            Some((what.next()?.to_string(), what.nth(1)?.to_string()))
        });
        match held {
            Some((mode, blob)) => {
                git.run(&["update-index", "--add", "--replace", "--cacheinfo", &format!("{mode},{blob},{file}")])?
            }
            None => git.run(&["update-index", "--force-remove", "--", &file])?,
        };
    }
    Ok(git.run(&["write-tree"])?.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::super::{Checkout, create, remove};
    use super::*;
    use janus_base::testkit::{git, git_as, scratch, write};
    use std::path::PathBuf;

    /// A repository with a.txt (ten lines) and b.txt committed, and where a copy of it goes.
    fn repo(name: &str) -> (PathBuf, PathBuf) {
        let dir = scratch::dir(&format!("copy-{name}"));
        let repo = dir.join("repo");
        write(&repo.join("a.txt"), &ten("a"));
        write(&repo.join("b.txt"), "b\n");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Person"]);
        git(&repo, &["config", "user.email", "p@example.com"]);
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "init"]);
        (repo, dir.join("copy"))
    }

    fn ten(first: &str) -> String {
        std::iter::once(first).chain(["2", "3", "4", "5", "6", "7", "8", "9", "10"]).map(|l| format!("{l}\n")).collect()
    }

    /// What of the person's a copy must not change: the branch, what is staged, the files as git sees them.
    fn theirs(repo: &Path) -> [String; 4] {
        [&["rev-parse", "HEAD"][..], &["for-each-ref"], &["status", "--porcelain", "-uall"], &["diff", "--cached"]]
            .map(|args| git(repo, args))
    }

    /// Copy `repo` as a chat's: with what is not committed.
    fn copied(repo: &Path, copy: &Path) -> (String, Option<Carried>) {
        let head = Checkout::of(repo).unwrap().unwrap().head;
        let carried = commit_uncommitted(repo, &head, Lang::Zh).unwrap();
        let from = carried.as_ref().map(|c| c.commit.clone()).filter(|c| !c.is_empty()).unwrap_or(head.clone());
        create(repo, copy, &from, "r1").unwrap();
        (head, carried)
    }

    fn left_of(repo: &Path, copy: &Path, base: &str, carried: &Option<Carried>) -> Left {
        left(copy, &tip_of(repo, Some("main"), base), carried.as_ref().map(|c| c.commit.as_str())).unwrap()
    }

    /// What the person had not committed is in a copy made without it once it was fast-forwarded to or picked
    /// onto other commits there, and not before, nor when only some of it was typed again.
    #[test]
    fn what_was_offered_is_in_the_copy_once_it_was_brought_in() {
        let (repo, copy) = repo("offered");
        write(&repo.join("b.txt"), "theirs\n");
        write(&repo.join("new.txt"), "new\n");
        let head = Checkout::of(&repo).unwrap().unwrap().head;
        let offered = commit_uncommitted(&repo, &head, Lang::Zh).unwrap().unwrap().commit;
        create(&repo, &copy, &head, "r1").unwrap();
        assert!(!brought_in(&copy, &offered));
        write(&copy.join("b.txt"), "theirs\n");
        git(&copy, &["commit", "-qam", "typed again"]);
        assert!(!brought_in(&copy, &offered));
        git(&copy, &["reset", "-q", "--hard", &head]);
        git(&copy, &["cherry-pick", "--ff", &offered]);
        assert_eq!(git(&copy, &["rev-parse", "HEAD"]).trim(), offered, "the commit itself");
        assert!(brought_in(&copy, &offered));
        git(&copy, &["reset", "-q", "--hard", &head]);
        write(&copy.join("a.txt"), &ten("mine"));
        git(&copy, &["commit", "-qam", "work"]);
        git(&copy, &["cherry-pick", &offered]);
        assert_ne!(git(&copy, &["rev-parse", "HEAD"]).trim(), offered);
        assert!(brought_in(&copy, &offered), "as another commit");
    }

    /// Staged, not staged, new, deleted, a link, an odd name: all of it is in the copy as one commit by the
    /// person, and the person's folder, index and branch are as they were. Ignored files and an Agent's own
    /// settings are not.
    #[test]
    fn what_is_not_committed_goes_in_as_a_commit_of_its_own() {
        let (repo, copy) = repo("carried");
        write(&repo.join(".git/info/exclude"), "made/\n");
        git(&repo, &["config", "core.excludesFile", "/dev/null"]);
        for (file, text) in [
            ("a.txt", "staged\n"),
            ("new/deep/新 增.md", "new\n"),
            ("made/x", "x"),
            ("sub/.claude/settings.local.json", "{}"),
            (".git/hooks/pre-commit", "#!/bin/sh\nexit 1\n"),
        ] {
            write(&repo.join(file), text);
        }
        git(&repo, &["add", "a.txt"]);
        write(&repo.join("a.txt"), "then changed\n");
        std::fs::remove_file(repo.join("b.txt")).unwrap();
        #[cfg(unix)]
        janus_base::sys::link("a.txt", repo.join("link")).unwrap();
        let before = theirs(&repo);
        let (head, carried) = copied(&repo, &copy);
        let carried = carried.unwrap();
        assert_eq!(theirs(&repo), before);
        let link: &[&str] = if cfg!(unix) { &["link"] } else { &[] };
        let brought = [&["a.txt", "b.txt"], link, &["new/deep/新 增.md"]].concat();
        assert_eq!((carried.files.iter().map(String::as_str).collect::<Vec<_>>(), carried.left_out), (brought, vec![]));
        assert_eq!(std::fs::read_to_string(copy.join("a.txt")).unwrap(), "then changed\n");
        assert_eq!(std::fs::read_to_string(copy.join("new/deep/新 增.md")).unwrap(), "new\n");
        assert!(!copy.join("b.txt").exists() && !copy.join("made").exists() && !copy.join("sub").exists());
        #[cfg(unix)]
        assert_eq!(std::fs::read_link(copy.join("link")).unwrap(), Path::new("a.txt"));
        assert_eq!(git(&copy, &["status", "--porcelain"]), "");
        assert_eq!(
            git(&copy, &["log", "-1", "--format=%an %p"]),
            format!("Person {}", git(&repo, &["rev-parse", "--short", &head]))
        );
        // Nothing to bring is no commit.
        let (repo, _) = self::repo("clean");
        assert_eq!(commit_uncommitted(&repo, "HEAD", Lang::Zh).unwrap(), None);
    }

    /// In the middle of a merge, with conflicts not resolved, the files go in as they are; without a name to
    /// commit with, Janus's stands for it.
    #[test]
    fn a_merge_halfway_goes_in_as_the_files_are() {
        let (repo, copy) = repo("halfway");
        git(&repo, &["checkout", "-q", "-b", "side"]);
        write(&repo.join("a.txt"), &ten("side"));
        git(&repo, &["commit", "-q", "-am", "side"]);
        git(&repo, &["checkout", "-q", "main"]);
        write(&repo.join("a.txt"), &ten("main"));
        git(&repo, &["commit", "-q", "-am", "main"]);
        assert!(janus_base::git::write(&repo, &["merge", "side"]).is_err(), "it conflicts");
        for key in ["user.name", "user.email"] {
            git(&repo, &["config", key, ""]);
        }
        let look = || (git_as(&repo, &["ls-files", "-u"], &[]), std::fs::read_to_string(repo.join("a.txt")).unwrap());
        let before = look();
        let (_, carried) = copied(&repo, &copy);
        assert_eq!(carried.unwrap().files, ["a.txt"]);
        assert_eq!(look(), before);
        assert!(repo.join(".git/MERGE_HEAD").exists());
        assert_eq!(std::fs::read_to_string(copy.join("a.txt")).unwrap(), before.1);
        assert_eq!(git(&copy, &["log", "-1", "--format=%an"]), "Janus");
    }

    /// A submodule that moved and a repository inside this one stay behind, by name; a file of some size does not.
    #[test]
    fn repositories_inside_stay_behind_and_a_large_file_comes() {
        let (repo, copy) = repo("modules");
        let (inner, _) = self::repo("modules-inner");
        git(&repo, &["-c", "protocol.file.allow=always", "submodule", "add", "-q", inner.to_str().unwrap(), "lib"]);
        git(&repo, &["commit", "-q", "-m", "lib"]);
        git(&repo.join("lib"), &["commit", "-q", "--allow-empty", "-m", "moved"]);
        git(&repo, &["init", "-q", "made"]);
        write(&repo.join("made/x"), "x");
        let head = git(&repo, &["rev-parse", "HEAD"]);
        let only = commit_uncommitted(&repo, &head, Lang::Zh).unwrap().unwrap();
        assert_eq!((only.commit.as_str(), only.left_out.len()), ("", 2), "nothing to commit but what stays behind");
        let large: Vec<u8> = (0..30_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
        std::fs::write(repo.join("large.bin"), &large).unwrap();
        let (_, carried) = copied(&repo, &copy);
        let carried = carried.unwrap();
        assert_eq!(
            (carried.files, carried.left_out),
            (vec!["large.bin".to_string()], vec!["lib".into(), "made/".into()])
        );
        assert!(std::fs::read(copy.join("large.bin")).unwrap() == large);
    }

    /// Nothing is left before the copy changes anything. What it changes counts, committed or not, with what
    /// the person had not committed; the two are told apart, also once it took in the branch's commits.
    #[test]
    fn what_the_copy_changed_is_told_from_what_came_with_it() {
        let (repo, copy) = repo("groups");
        write(&repo.join("draft.md"), "draft\n");
        write(&repo.join("b.txt"), "b\nmine\n");
        let (base, carried) = copied(&repo, &copy);
        assert_eq!(left_of(&repo, &copy, &base, &carried), Left::default());
        let objects = || git(&repo, &["count-objects"]);
        let before = (theirs(&repo), objects());
        write(&copy.join("a.txt"), &ten("agent"));
        write(&copy.join("draft.md"), "draft\nagent\n");
        let check = |left: Left| {
            assert_eq!(left.files, ["a.txt", "b.txt", "draft.md"]);
            assert_eq!(
                (left.own.join(" "), left.carried.join(" ")),
                ("a.txt draft.md".into(), "b.txt draft.md".into())
            );
            let (own, carried) = left.diff.split_once(CARRIED).unwrap();
            assert!(own.contains("+agent") && !own.contains("+mine") && !own.contains("+draft"), "{own}");
            assert!(carried.contains("+mine") && carried.contains("+draft") && !carried.contains("agent"), "{carried}");
        };
        check(left_of(&repo, &copy, &base, &carried));
        assert_eq!((theirs(&repo), objects()), before, "looking writes nothing");
        git(&copy, &["add", "-A"]);
        git(&copy, &["commit", "-q", "-m", "agent"]);
        check(left_of(&repo, &copy, &base, &carried));

        // The branch goes on, and the copy takes that in.
        write(&repo.join("c.txt"), "c\n");
        git(&repo, &["add", "c.txt"]);
        git(&repo, &["commit", "-q", "-m", "c", "c.txt"]);
        check(left_of(&repo, &copy, &base, &carried));
        git(&copy, &["rebase", "-q", "main"]);
        check(left_of(&repo, &copy, &base, &carried));
    }

    /// Whoever brought it over and however, it is on the branch: merged, picked, squashed, and the branch gone
    /// on since. What is changed after that is left again; a branch that took it back does not have it.
    #[test]
    fn what_reached_the_branch_is_not_left_however_it_did() {
        let ways: [(&str, &[&[&str]]); 3] = [
            ("merge", &[&["merge", "-q", "--ff-only", "COPY"]]),
            ("pick", &[&["cherry-pick", "HEAD..COPY"]]),
            ("squash", &[&["merge", "-q", "--squash", "COPY"], &["commit", "-q", "-m", "squashed"]]),
        ];
        for (name, way) in ways {
            let (repo, copy) = repo(name);
            write(&repo.join("mine.md"), "mine\n");
            let (base, carried) = copied(&repo, &copy);
            std::fs::remove_file(repo.join("mine.md")).unwrap();
            write(&copy.join("a.txt"), &ten("agent"));
            git(&copy, &["commit", "-q", "-am", "agent"]);
            write(&copy.join("a.txt"), &(ten("agent") + "more\n"));
            git(&copy, &["commit", "-q", "-am", "more"]);
            let tip = git(&copy, &["rev-parse", "HEAD"]);
            for args in way {
                let args: Vec<String> = args.iter().map(|a| a.replace("COPY", &tip)).collect();
                git(&repo, &args.iter().map(String::as_str).collect::<Vec<_>>());
            }
            assert_eq!(left_of(&repo, &copy, &base, &carried), Left::default(), "{name}");
            // The branch goes on in the same file, away from it.
            write(&repo.join("a.txt"), &(ten("agent").replace("5\n", "five\n") + "more\n"));
            git(&repo, &["commit", "-q", "-am", "five"]);
            assert_eq!(left_of(&repo, &copy, &base, &carried), Left::default(), "{name}, gone on");

            write(&copy.join("b.txt"), "again\n");
            assert_eq!(left_of(&repo, &copy, &base, &carried).files, ["b.txt"], "{name}, changed after");
            git(&copy, &["checkout", "-q", "b.txt"]);
            // Changed on the branch where the copy changed it: no telling, so it is said to be left.
            write(&repo.join("a.txt"), &ten("someone"));
            git(&repo, &["commit", "-q", "-am", "someone"]);
            let after = left_of(&repo, &copy, &base, &carried).files;
            assert_eq!(after.is_empty(), name == "merge", "{name}: {after:?}");
        }
    }

    /// A conflict, a deletion among them, is left; so is all of it when the branch is gone. Without a git that
    /// tries merges it goes by what the files hold.
    #[test]
    fn what_cannot_be_told_is_left() {
        let (repo, copy) = repo("unsure");
        let (base, carried) = copied(&repo, &copy);
        std::fs::remove_file(copy.join("b.txt")).unwrap();
        write(&copy.join("a.txt"), &ten("agent"));
        write(&repo.join("a.txt"), &ten("person"));
        write(&repo.join("b.txt"), "person\n");
        git(&repo, &["commit", "-q", "-am", "person"]);
        assert_eq!(left_of(&repo, &copy, &base, &carried).files, ["a.txt", "b.txt"]);
        git(&repo, &["checkout", "-q", "-b", "other"]);
        git(&repo, &["branch", "-q", "-D", "main"]);
        assert_eq!(left_of(&repo, &copy, &base, &carried).files, ["a.txt", "b.txt"]);
        // Brought over by hand, in the very same words.
        write(&repo.join("a.txt"), &ten("agent"));
        git(&repo, &["rm", "-q", "b.txt"]);
        git(&repo, &["commit", "-q", "-am", "by hand"]);
        assert_eq!(left(&copy, &git(&repo, &["rev-parse", "HEAD"]), None).unwrap(), Left::default());
        assert_eq!(tip_of(&repo, None, &base), git(&repo, &["rev-parse", "HEAD"]), "on no branch, what is checked out");

        // Deleted, it is kept as a patch that makes it again.
        let kept = repo.parent().unwrap().join("kept");
        let patch = remove(&repo, &copy, &kept, "r1", &base).unwrap().unwrap();
        assert!(!copy.exists());
        git(&repo, &["checkout", "-q", "--detach", &base]);
        git(&repo, &["apply", patch.to_str().unwrap()]);
        assert_eq!(std::fs::read_to_string(repo.join("a.txt")).unwrap(), ten("agent"));
    }

    /// The person's own change of a file the branch changed too is still theirs once the copy resolved it.
    #[test]
    fn a_file_both_changed_stays_told_apart() {
        let (repo, copy) = repo("both");
        write(&repo.join("a.txt"), &ten("mine"));
        let (base, carried) = copied(&repo, &copy);
        git(&repo, &["checkout", "-q", "a.txt"]);
        write(&repo.join("a.txt"), &ten("branch"));
        git(&repo, &["commit", "-q", "-am", "branch"]);
        assert!(janus_base::git::write(&copy, &["merge", "-q", "main"]).is_err(), "it conflicts");
        write(&copy.join("a.txt"), &ten("both"));
        git(&copy, &["commit", "-q", "-am", "resolved"]);
        let left = left_of(&repo, &copy, &base, &carried);
        assert_eq!(
            (left.own.as_slice(), left.carried.as_slice()),
            (&["a.txt".to_string()][..], &["a.txt".to_string()][..])
        );
        assert!(left.diff.contains("-mine\n+both\n") && left.diff.contains("-branch\n+mine\n"), "{}", left.diff);
    }
}
