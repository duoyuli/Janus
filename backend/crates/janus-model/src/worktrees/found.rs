//! What a run's copy has, found on a branch that Janus did not put it on: the lead brought it over with
//! git when the person asked, or the person did themselves. Told from git alone, whichever way it went
//! (fast-forward, merge, picks, squash), and which commits of the branch it came in is read from the
//! branch's reflog.

use super::copy::{Left, left};
use super::{is_ancestor, rev, unfinished};
use anyhow::{Context, Result};
use janus_base::git::{read, write};
use std::path::Path;

/// The most places a branch was at that are looked back through.
const LOOKED_BACK: usize = 20;

/// A copy's result on a branch.
#[derive(Clone, Debug, PartialEq)]
pub struct OnBranch {
    pub branch: String,
    /// The first commit of the branch that has all of it.
    pub result: String,
    /// Where the branch was before any of it came: `onto..result` is what came.
    pub onto: String,
    /// How many files that changed.
    pub files: usize,
    /// How many commits that is, without a merge commit.
    pub commits: usize,
    /// `result` is a commit that merged the copy into the branch.
    pub merge_commit: bool,
    /// `onto..result` may hold commits that are not the copy's, or cannot be taken back as they are.
    pub mixed: bool,
}

/// Somewhere a branch was.
struct Place {
    at: String,
    /// A commit was made on the branch to get there, rather than brought to it.
    made_there: bool,
}

/// Whether all that the copy at `copy` changed, committed or not, is on `branch` of `repo`, and since
/// when. `since` is where the copy started or was last brought back from. `None` when something is
/// missing there or conflicts, when an operation is under way in the copy, or when the copy has
/// nothing of its own.
// @project-doc docs/domains/20261206-run_workdir.md#workdir_found
pub fn found_on(repo: &Path, copy: &Path, branch: &str, since: &str) -> Result<Option<OnBranch>> {
    let name = format!("refs/heads/{branch}");
    let Some(tip) = rev(repo, &name).filter(|tip| tip != since) else { return Ok(None) };
    if unfinished(copy).is_some() || !left(copy, &tip, None)?.own.is_empty() {
        return Ok(None);
    }
    let all = left(copy, since, None)?.own.len();
    let (places, whole) = was_at(repo, &name, since);
    let in_copy = |at: &str| is_ancestor(copy, at, "HEAD");
    // Where it is now comes first, unless its reflog is gone.
    let made_there = places.iter().any(|p| p.at == tip && p.made_there);
    let mut result = Place { at: tip.clone(), made_there };
    let mut before: Option<(String, Left)> = None;
    // Commits picked one by one came over more than one place, and others may have come between them.
    let (mut between, mut mixed) = (false, false);
    for place in places.into_iter().skip_while(|p| p.at == tip) {
        let missing = left(copy, &place.at, None)?;
        let more = |had: &Left| (missing.own.len(), missing.diff.len()) > (had.own.len(), had.diff.len());
        // What the copy took in and builds on is where the branch was before it came.
        let last = missing.own.len() >= all || in_copy(&place.at);
        match &before {
            None if missing.own.is_empty() => {
                result = place;
                continue;
            }
            Some((_, had)) if !more(had) => between = true,
            None | Some(_) => {
                mixed = between;
                before = Some((place.at, missing));
            }
        }
        if last {
            break;
        }
    }
    let Some((onto, _)) = before else { return Ok(None) };
    // The copy caught up with what somebody committed on the branch, and has nothing of its own.
    if result.made_there && in_copy(&result.at) {
        return Ok(None);
    }
    let result = result.at;
    let parent = |n: u8| rev(repo, &format!("{result}^{n}"));
    let merge_commit = parent(2).is_some() && parent(1).as_ref() == Some(&onto);
    let (files, commits) = came(repo, &onto, &result);
    let merges = count(repo, "--merges", &onto, &result);
    Ok(Some(OnBranch {
        branch: branch.to_string(),
        files,
        commits: commits.context("读取分支上的提交失败")?,
        // One range takes back no merge inside it.
        mixed: mixed || (!whole && onto == since) || (!merge_commit && merges != Some(0)),
        merge_commit,
        result,
        onto,
    }))
}

/// How many files and commits, without the merge commits, `onto..result` changed and is.
pub fn came(repo: &Path, onto: &str, result: &str) -> (usize, Option<usize>) {
    (super::changed_between(repo, onto, result).len(), count(repo, "--no-merges", onto, result))
}

fn count(repo: &Path, which: &str, onto: &str, result: &str) -> Option<usize> {
    read(repo, &["rev-list", "--count", which, &format!("{onto}..{result}")])?.trim().parse().ok()
}

/// Where branch `name` was, the latest first, back to `since`, which comes last; and whether that is all of
/// it since then.
fn was_at(repo: &Path, name: &str, since: &str) -> (Vec<Place>, bool) {
    let log = read(repo, &["reflog", "show", "--format=%H %gs", name]).unwrap_or_default();
    let mut places: Vec<Place> = vec![];
    let mut whole = false;
    for line in log.lines().take(LOOKED_BACK) {
        let (at, how) = line.split_once(' ').unwrap_or((line, ""));
        whole = is_ancestor(repo, at, since) || how.starts_with("branch: Created");
        if is_ancestor(repo, at, since) {
            break;
        }
        places.push(Place { at: at.to_string(), made_there: how.starts_with("commit") });
    }
    places.push(Place { at: since.to_string(), made_there: false });
    (places, whole)
}

/// The branches of `repo`, `but` aside, that have the commit the copy at `copy` is on, when nothing in it
/// is uncommitted. Not one checked out in the copy: that is where it works, not where it was put.
pub fn branches_with(copy: &Path, but: &str) -> Vec<String> {
    if !super::uncommitted(copy).is_empty() {
        return vec![];
    }
    let own = super::current_branch(copy);
    let all = read(copy, &["for-each-ref", "--contains", "HEAD", "--format=%(refname:lstrip=2)", "refs/heads"]);
    let all = all.unwrap_or_default();
    all.lines().filter(|b| *b != but && own.as_deref() != Some(b)).map(str::to_owned).collect()
}

/// Whether `branch` was made where it is now and never moved.
pub fn just_made(repo: &Path, branch: &str) -> bool {
    read(repo, &["reflog", "show", "--format=%H", &format!("refs/heads/{branch}")])
        .is_some_and(|log| log.lines().count() == 1)
}

/// The copy at `copy`, all of whose changes are in `commit`, goes on from there. An Agent's own settings
/// in it stay.
pub fn go_on_from(copy: &Path, commit: &str) -> Result<()> {
    write(copy, &["checkout", "-q", "--detach"]).context("让副本离开分支失败")?;
    write(copy, &["reset", "-q", "--hard", commit]).context("把副本移到分支的最新提交失败")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{create, current_branch, moved_on};
    use super::*;
    use janus_base::testkit::{git, scratch, write};
    use std::path::PathBuf;

    /// A repository on `main`, a copy of it with two commits, and the commit both started from.
    fn worked(name: &str) -> (PathBuf, PathBuf, String) {
        let dir = scratch::dir(&format!("found-{name}"));
        let (repo, copy) = (dir.join("repo"), dir.join("copy"));
        write(&repo.join("a.txt"), "a\n");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Person"]);
        git(&repo, &["config", "user.email", "p@example.com"]);
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "init"]);
        let base = git(&repo, &["rev-parse", "HEAD"]);
        create(&repo, &copy, &base, "r1").unwrap();
        for (file, text) in [("a.txt", "a\nmore\n"), ("new.txt", "new\n")] {
            write(&copy.join(file), text);
            commit(&copy, file);
        }
        (repo, copy, base)
    }

    fn commit(at: &Path, message: &str) {
        git(at, &["add", "-A"]);
        git(at, &["commit", "-q", "-m", message]);
    }

    /// The person commits something of their own.
    fn theirs(repo: &Path, file: &str) -> String {
        write(&repo.join(file), "theirs\n");
        commit(repo, file);
        git(repo, &["rev-parse", "HEAD"])
    }

    fn found(repo: &Path, copy: &Path, since: &str) -> Option<OnBranch> {
        found_on(repo, copy, "main", since).unwrap()
    }

    #[test]
    fn a_fast_forward_is_found() {
        let (repo, copy, base) = worked("ff");
        assert_eq!(found(&repo, &copy, &base), None, "nobody brought it over");
        let tip = git(&copy, &["rev-parse", "HEAD"]);
        git(&repo, &["merge", "-q", "--ff-only", &tip]);
        let there = found(&repo, &copy, &base).unwrap();
        assert_eq!((&there.result, &there.onto), (&tip, &base));
        assert_eq!((there.files, there.commits, there.merge_commit), (2, 2, false));
        // What the person commits after it is not the run's.
        theirs(&repo, "later.txt");
        assert_eq!(found(&repo, &copy, &base).unwrap(), there);
    }

    /// The branch had gone on, and the copy caught up with it first: only what came is counted.
    #[test]
    fn what_was_on_the_branch_before_is_not_counted() {
        let (repo, copy, base) = worked("caught-up");
        let before = theirs(&repo, "b.txt");
        git(&copy, &["rebase", "-q", "main"]);
        assert_eq!(found(&repo, &copy, &base), None, "only caught up");
        git(&repo, &["merge", "-q", "--ff-only", &git(&copy, &["rev-parse", "HEAD"])]);
        let there = found(&repo, &copy, &base).unwrap();
        assert_eq!((there.onto, there.files, there.commits, there.merge_commit), (before, 2, 2, false));
    }

    #[test]
    fn a_merge_commit_is_found_also_with_a_conflict_resolved_in_it() {
        let (repo, copy, base) = worked("merge");
        write(&repo.join("a.txt"), "a\ntheirs\n");
        commit(&repo, "theirs");
        let before = git(&repo, &["rev-parse", "HEAD"]);
        let tip = git(&copy, &["rev-parse", "HEAD"]);
        assert!(janus_base::git::write(&repo, &["merge", "-q", "--no-edit", &tip]).is_err(), "it conflicts");
        assert_eq!(found(&repo, &copy, &base), None, "halfway");
        write(&repo.join("a.txt"), "a\ntheirs\nmore\n");
        commit(&repo, "merged");
        let there = found(&repo, &copy, &base).unwrap();
        assert_eq!((there.result, there.onto), (git(&repo, &["rev-parse", "HEAD"]), before));
        assert_eq!((there.files, there.commits, there.merge_commit), (2, 2, true));
    }

    #[test]
    fn a_squash_is_found_and_so_are_picks() {
        let (repo, copy, base) = worked("squash");
        let before = theirs(&repo, "b.txt");
        let tip = git(&copy, &["rev-parse", "HEAD"]);
        git(&repo, &["merge", "-q", "--squash", &tip]);
        assert_eq!(found(&repo, &copy, &base), None, "not committed yet");
        commit(&repo, "squashed");
        let there = found(&repo, &copy, &base).unwrap();
        assert_eq!((there.onto, there.files, there.commits, there.merge_commit), (before, 2, 1, false));

        let (repo, copy, base) = worked("picks");
        let before = theirs(&repo, "b.txt");
        git(&repo, &["cherry-pick", &format!("{base}..{}", git(&copy, &["rev-parse", "HEAD"]))]);
        let there = found(&repo, &copy, &base).unwrap();
        assert_eq!((there.onto, there.files, there.commits, there.mixed), (before, 2, 2, false));
    }

    /// What cannot be taken back by its range alone says so: a commit of somebody else's came between, the copy
    /// took the branch in with a merge, or the branch's reflog does not reach back.
    #[test]
    fn what_came_with_others_is_mixed() {
        let (repo, copy, base) = worked("between");
        let before = theirs(&repo, "b.txt");
        git(&repo, &["cherry-pick", &git(&copy, &["rev-parse", "HEAD~1"])]);
        theirs(&repo, "c.txt");
        git(&repo, &["cherry-pick", &git(&copy, &["rev-parse", "HEAD"])]);
        let there = found(&repo, &copy, &base).unwrap();
        assert_eq!((there.onto, there.commits, there.mixed), (before, 3, true));

        let (repo, copy, base) = worked("merged-in");
        let before = theirs(&repo, "b.txt");
        git(&copy, &["merge", "-q", "--no-edit", "main"]);
        git(&repo, &["merge", "-q", "--ff-only", &git(&copy, &["rev-parse", "HEAD"])]);
        let there = found(&repo, &copy, &base).unwrap();
        assert_eq!((there.onto, there.files, there.merge_commit, there.mixed), (before, 2, false, true));

        let (repo, copy, base) = worked("no-reflog");
        theirs(&repo, "b.txt");
        git(&repo, &["merge", "-q", "--squash", &git(&copy, &["rev-parse", "HEAD"])]);
        commit(&repo, "squashed");
        git(&repo, &["reflog", "expire", "--expire=now", "--all"]);
        assert!(found(&repo, &copy, &base).unwrap().mixed);
    }

    /// One of its commits is not all of it, and neither is a squash whose conflict was resolved on the branch.
    #[test]
    fn a_part_is_not_the_result() {
        let (repo, copy, base) = worked("part");
        git(&repo, &["cherry-pick", &git(&copy, &["rev-parse", "HEAD~1"])]);
        assert_eq!(found(&repo, &copy, &base), None);

        let (repo, copy, base) = worked("reworded");
        write(&repo.join("a.txt"), "a\ntheirs\n");
        commit(&repo, "theirs");
        let _ = janus_base::git::write(&repo, &["merge", "-q", "--squash", &git(&copy, &["rev-parse", "HEAD"])]);
        write(&repo.join("a.txt"), "a\ntheirs\nmore\n");
        commit(&repo, "squashed");
        assert_eq!(found(&repo, &copy, &base), None, "nothing in git says that this is it");
    }

    /// What is not committed in the copy counts; nothing of its own is nothing found, whatever the branch has.
    #[test]
    fn only_what_the_copy_has_of_its_own_is_found() {
        let (repo, copy, base) = worked("own");
        git(&repo, &["merge", "-q", "--ff-only", &git(&copy, &["rev-parse", "HEAD"])]);
        write(&copy.join("a.txt"), "a\nmore\nand more\n");
        assert_eq!(found(&repo, &copy, &base), None, "the last change is on no branch");

        let (repo, copy, base) = worked("none");
        git(&copy, &["reset", "-q", "--hard", &base]);
        theirs(&repo, "b.txt");
        assert_eq!(found(&repo, &copy, &base), None);
        git(&copy, &["rebase", "-q", "main"]);
        assert_eq!(found(&repo, &copy, &base), None, "caught up with nothing of its own");
    }

    /// A branch made for the result, told from one the copy works on and from one that went on before.
    #[test]
    fn a_branch_made_for_the_result_is_found() {
        let (repo, copy, base) = worked("new-branch");
        git(&copy, &["switch", "-q", "-c", "work"]);
        assert_eq!(branches_with(&copy, "main"), Vec::<String>::new());
        let tip = git(&copy, &["rev-parse", "HEAD"]);
        git(&repo, &["branch", "for-review", &tip]);
        assert_eq!(branches_with(&copy, "main"), ["for-review"]);
        let there = found_on(&repo, &copy, "for-review", &base).unwrap().unwrap();
        assert_eq!((there.onto, there.commits, there.mixed, just_made(&repo, "for-review")), (base, 2, false, true));
        theirs(&repo, "b.txt");
        assert!(!just_made(&repo, "main"));
    }

    /// Going on from the branch leaves nothing to bring, whichever way it went, and keeps an Agent's settings.
    #[test]
    fn a_copy_goes_on_from_the_branch() {
        let (repo, copy, _) = worked("goes-on");
        git(&copy, &["switch", "-q", "-c", "work"]);
        let work = git(&copy, &["rev-parse", "HEAD"]);
        write(&copy.join(".claude/settings.local.json"), "{}");
        git(&repo, &["merge", "-q", "--squash", &work]);
        commit(&repo, "squashed");
        let tip = git(&repo, &["rev-parse", "HEAD"]);
        assert!(moved_on(&copy, &tip));
        go_on_from(&copy, &tip).unwrap();
        assert!(!moved_on(&copy, &tip) && current_branch(&copy).is_none());
        assert_eq!(git(&repo, &["rev-parse", "work"]), work, "the branch it worked on is as it was");
        assert!(copy.join(".claude/settings.local.json").exists());
    }
}
