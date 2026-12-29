//! Where a piece of work changes files: in the person's folder itself, or in a copy (a worktree).
//! It is judged once, as the work starts, while `WorktreeWrites` is held, so that what it is judged
//! by (whether something else works in the folder) still holds when the answer is on record.

use super::{Checkout, GitOp, Stop, changed_files, unfinished};
use crate::employee::fixed::Fixed;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::{tr, wire_enum};
use serde::{Deserialize, Serialize};

/// Who the work is started for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartedBy {
    /// The person, themselves or through the steward.
    Person,
    /// A Loop, or a chat whose digital employee hands work out: nobody watches it.
    Dispatch,
    /// A chat others were brought into, whose changes are in the folder already.
    Chat,
    /// The person, for a chat whose digital employee hands out what needs changing: it changes nothing.
    Dispatcher,
}

impl StartedBy {
    /// The person, for work with one who hands work out (`Fixed::dispatches`), or with anyone else.
    pub fn person(with: Option<Fixed>) -> StartedBy {
        if with.is_some_and(Fixed::dispatches) { StartedBy::Dispatcher } else { StartedBy::Person }
    }
}

wire_enum! {
    /// Why work is done where it is (`run.created` `place.why`).
    pub enum PlaceWhy {
        /// Not a Git repository: there is no copy to make.
        NoGit = "no_git",
        /// A repository without a commit: nothing to make a copy from.
        NoCommit = "no_commit",
        /// Nothing uncommitted, and nobody else at work there.
        Clean = "clean",
        /// Files with changes not committed (`files`).
        Uncommitted = "uncommitted",
        /// Something else works in the folder itself (`other`).
        AtWork = "at_work",
        /// Nobody watches it.
        Dispatched = "dispatched",
        /// It changes nothing itself: what needs changing it hands out.
        Dispatcher = "dispatcher",
        /// It takes over a chat's changes.
        FromChat = "from_chat",
        /// No branch is checked out to commit to.
        NoBranch = "no_branch",
        /// The repository is in the middle of a rebase, a merge, … (`doing`).
        Halfway = "halfway",
        /// From when every team worked in a copy.
        Team = "team",
    }
}

/// Where a piece of work is done and why, as judged when it started.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placed {
    pub why: PlaceWhy,
    /// How many files have changes not committed, when that is why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<usize>,
    /// What else works there, by its title, when that is why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
    /// What the repository is in the middle of, when that is why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<GitOp>,
}

impl From<PlaceWhy> for Placed {
    fn from(why: PlaceWhy) -> Placed {
        Placed { why, files: None, other: None, doing: None }
    }
}

impl Placed {
    /// Whether the work gets a copy of its own; otherwise it changes the person's folder itself.
    pub fn in_copy(&self) -> bool {
        !matches!(self.why, PlaceWhy::NoGit | PlaceWhy::NoCommit | PlaceWhy::Clean | PlaceWhy::Dispatcher)
    }

    /// Whether it changes the folder of a repository itself, and commits there what it did.
    pub fn commits_there(&self) -> bool {
        self.why == PlaceWhy::Clean
    }

    /// Where it is done and why, for the person.
    pub fn words(&self, l: Lang) -> String {
        let n = self.files.unwrap_or_default();
        let because = match self.why {
            PlaceWhy::NoGit => {
                return l
                    .pick(
                        "直接改这个文件夹，因为不是 Git 仓库",
                        "Works in this folder itself, because it is not a Git repository",
                    )
                    .into();
            }
            PlaceWhy::NoCommit => {
                return l
                    .pick(
                        "直接改这个文件夹，因为仓库里还没有提交",
                        "Works in this folder itself, because the repository has no commit yet",
                    )
                    .into();
            }
            PlaceWhy::Clean => return l.pick("直接改这个文件夹", "Works in this folder itself").into(),
            PlaceWhy::Dispatcher => {
                return l
                    .pick("只看不改，要改的派出去", "Looks but changes nothing; what needs changing is dispatched")
                    .into();
            }
            PlaceWhy::Team => return l.pick("在副本里改", "Works in a copy").into(),
            PlaceWhy::Uncommitted if n == 1 => l.pick("有 1 个文件没提交", "1 file is not committed").to_string(),
            PlaceWhy::Uncommitted => tr!(l, "有 {n} 个文件没提交", "{n} files are not committed"),
            PlaceWhy::AtWork => {
                let other = self.other.as_deref().unwrap_or_default();
                tr!(l, "「{other}」正在直接改", "“{other}” is working in this folder")
            }
            PlaceWhy::Dispatched => l.pick("是派出去的活", "it was dispatched").into(),
            PlaceWhy::FromChat => l.pick("是从对话接着做的", "it goes on from a chat").into(),
            PlaceWhy::NoBranch => l.pick("没有检出分支", "no branch is checked out").into(),
            PlaceWhy::Halfway => {
                let what = self.doing.unwrap_or(GitOp::Conflicts).label(l);
                tr!(l, "仓库里有没做完的{what}", "the repository is in the middle of a {what}")
            }
        };
        tr!(l, "在副本里改，因为{because}", "Works in a copy, because {because}")
    }
}

/// Where work `by` starts in `checkout` (`None` outside Git) is done; `other` is the title of what
/// works in the folder itself now. Read, asked and put on record while `WorktreeWrites` is held.
// @project-doc docs/decisions/20261228-where_work_happens.md#where
pub fn judge(checkout: Option<&Checkout>, by: StartedBy, other: Option<String>) -> Result<Placed> {
    if by == StartedBy::Dispatcher {
        return Ok(PlaceWhy::Dispatcher.into());
    }
    let Some(checkout) = checkout else { return Ok(PlaceWhy::NoGit.into()) };
    if checkout.head.is_empty() {
        return Ok(PlaceWhy::NoCommit.into());
    }
    match by {
        StartedBy::Dispatch => return Ok(PlaceWhy::Dispatched.into()),
        StartedBy::Chat => return Ok(PlaceWhy::FromChat.into()),
        StartedBy::Person | StartedBy::Dispatcher => {}
    }
    let top = &checkout.top;
    if let Some(Stop::Unfinished { what, .. }) = unfinished(top) {
        return Ok(Placed { doing: Some(what), ..PlaceWhy::Halfway.into() });
    }
    if checkout.branch.is_none() {
        return Ok(PlaceWhy::NoBranch.into());
    }
    if let Some(other) = other {
        return Ok(Placed { other: Some(other), ..PlaceWhy::AtWork.into() });
    }
    // One that cannot be told is no clean folder.
    let changed = changed_files(top).context("读取仓库里没提交的改动失败")?;
    if !changed.is_empty() {
        return Ok(Placed { files: Some(changed.len()), ..PlaceWhy::Uncommitted.into() });
    }
    Ok(PlaceWhy::Clean.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::testkit::{git, scratch, write};
    use std::path::Path;

    fn asked(dir: &Path, by: StartedBy, other: Option<&str>) -> Placed {
        let checkout = Checkout::of(dir).unwrap();
        judge(checkout.as_ref(), by, other.map(str::to_owned)).unwrap()
    }

    /// Each row of the rule, as the folder goes from one to the next.
    #[test]
    fn where_work_is_done_follows_the_folder_it_starts_in() {
        use StartedBy::*;
        let dir = scratch::dir("place-rule");
        for by in [Person, Dispatch, Chat] {
            assert_eq!(asked(&dir, by, None).why, PlaceWhy::NoGit);
        }
        assert!(!dir.join(".git").exists());
        git(&dir, &["init", "-q"]);
        write(&dir.join("sub/a.txt"), "a\n");
        assert_eq!(asked(&dir, Dispatch, None).why, PlaceWhy::NoCommit);
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-q", "-m", "init"]);

        let clean = asked(&dir, Person, None);
        assert!(clean.why == PlaceWhy::Clean && !clean.in_copy() && clean.commits_there());
        assert_eq!(asked(&dir.join("sub"), Person, None).why, PlaceWhy::Clean);
        assert_eq!(asked(&dir, Dispatch, None).why, PlaceWhy::Dispatched);
        assert_eq!(asked(&dir, Chat, None).why, PlaceWhy::FromChat);
        let looks = asked(&dir, Dispatcher, Some("改首页"));
        assert!(!looks.in_copy() && !looks.commits_there());
        let busy = asked(&dir, Person, Some("改首页"));
        assert!(busy.in_copy());
        assert_eq!(busy.words(Lang::Zh), "在副本里改，因为「改首页」正在直接改");

        // Ignored files do not count; a new one does, also beside the project's folder.
        write(&dir.join(".git/info/exclude"), "made/\n");
        write(&dir.join("made/x"), "x");
        assert_eq!(asked(&dir, Person, None).why, PlaceWhy::Clean);
        write(&dir.join("draft.md"), "x");
        // Its half-done files are what is not committed: the person hears who is at it.
        assert_eq!(asked(&dir, Person, Some("改首页")).why, PlaceWhy::AtWork);
        let left = asked(&dir.join("sub"), Person, None);
        assert_eq!((left.why, left.files), (PlaceWhy::Uncommitted, Some(1)));
        assert_eq!(left.words(Lang::Zh), "在副本里改，因为有 1 个文件没提交");
        std::fs::remove_file(dir.join("draft.md")).unwrap();

        // What Claude Code notes of the person's answers is nobody's work until it is tracked.
        git(&dir, &["config", "core.excludesFile", "/dev/null"]);
        let settings = dir.join("sub/.claude/settings.local.json");
        write(&settings, "{}");
        assert_eq!(asked(&dir, Person, None).why, PlaceWhy::Clean);
        write(&dir.join("sub/.claude/agents.md"), "x");
        assert_eq!(asked(&dir, Person, None).files, Some(1));
        std::fs::remove_file(dir.join("sub/.claude/agents.md")).unwrap();
        git(&dir, &["add", "-f", "sub/.claude/settings.local.json"]);
        assert_eq!(asked(&dir, Person, None).files, Some(1), "staged");
        git(&dir, &["commit", "-q", "-m", "settings"]);
        write(&settings, "{ }");
        assert_eq!(asked(&dir, Person, None).files, Some(1), "tracked and changed");
        git(&dir, &["checkout", "-q", "."]);

        let branch = Checkout::of(&dir).unwrap().unwrap().branch.unwrap();
        assert_eq!(Some(&branch), super::super::current_branch(&dir).as_ref());
        git(&dir, &["checkout", "-q", "--detach"]);
        assert_eq!(asked(&dir, Person, None).why, PlaceWhy::NoBranch);
        git(&dir, &["checkout", "-q", &branch]);
        write(&dir.join(".git/MERGE_HEAD"), &git(&dir, &["rev-parse", "HEAD"]));
        let halfway = asked(&dir, Person, None);
        assert_eq!((halfway.why, halfway.doing), (PlaceWhy::Halfway, Some(GitOp::Merge)));
        assert_eq!(halfway.words(Lang::Zh), "在副本里改，因为仓库里有没做完的合并");
        let read = serde_json::from_value::<Placed>(serde_json::to_value(&halfway).unwrap()).unwrap();
        assert_eq!(read, halfway);
    }
}
