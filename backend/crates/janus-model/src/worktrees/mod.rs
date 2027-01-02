//! Worktrees on the person's git repositories, for the goal runs and the project Loops that work in
//! them. Each run on a git repository works in its own worktree under `<Janus home>/work/goals`, so runs
//! on one repository do not write over each other. The worktree starts from the person's `HEAD`,
//! detached, and each delivery brings the run's result back (`bring_back`, called by
//! `orchestrator/merge.rs`; what a delivery held back, the lead brings with git once the person asks, and
//! `found_on` finds it there): one commit, after any
//! the run made itself, fast-forwarded onto the branch the person was on (or the run's own new
//! branch). Janus never leaves a half-done merge in the person's checkout and never loses their
//! uncommitted changes: changes that merge cleanly with the result are set aside and put back on
//! it; when they would not, nothing is merged, the result stays in the run's commit and the lead
//! deals with it (`Stop`). Nothing is pushed by Janus and the
//! repository's hooks never run on Janus's writes.

use anyhow::{Context, Result, bail};
use janus_base::git::{read, write};
use janus_base::lang::Lang;
use janus_base::paths::{self, Written};
use janus_base::process::Start;
use janus_base::sys::RealPath;
use janus_base::text::short_sha;
use janus_base::turn::Turns;
use janus_base::{tr, wire_enum};
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;

mod copy;
mod direct;
mod found;
mod place;
mod turn;
pub use copy::{CARRIED, Carried, Left, brought_in, commit_uncommitted, left, tip_of};
pub use direct::{Committed, NotCommitted, commit_all, named};
pub use found::{OnBranch, branches_with, came, found_on, go_on_from, just_made};
pub use place::{PlaceWhy, Placed, StartedBy, judge};
pub use turn::{CopyThen, TurnGit, TurnStart};

/// Taken around every write to worktrees and the repositories they belong to (adding, rebuilding,
/// bringing back, removing, repairing, a Loop's worktree moving to the latest commit): adding one
/// reads every worktree the repository has, and one being added at the same moment is half
/// written (two runs created together failed with `failed to read
/// .git/worktrees/<run>/commondir`); two results brought to one branch would race for its tip. Held
/// from judging where work is done (`judge`) to having it on record, too: of two that start at once
/// the second finds the first in the folder.
#[derive(Default)]
pub struct WorktreeWrites(Turns);

impl WorktreeWrites {
    pub fn take(&self) -> MutexGuard<'_, ()> {
        self.0.take()
    }
}

/// Where a project directory stands in git, read once while `WorktreeWrites` is held: whoever had it before
/// may have moved the branch.
pub struct Checkout {
    /// The repository's top folder.
    pub top: PathBuf,
    /// The commit checked out; empty before the first commit, when there is nothing to make a
    /// worktree from.
    pub head: String,
    /// The branch it is on (`current_branch`), read together with `head`.
    pub branch: Option<String>,
    /// The project's folder inside the repository (`apps/client`), empty at its top.
    prefix: String,
}

impl Checkout {
    /// `dir` in a git repository, or `None` outside one. A bare repository counts as outside: it
    /// has no files to work on.
    pub fn of(dir: &Path) -> Result<Option<Checkout>> {
        if !janus_base::git::in_repo(dir) {
            return Ok(None);
        }
        if read(dir, &["rev-parse", "--is-inside-work-tree"]).is_none_or(|o| o.trim() != "true") {
            return Ok(None);
        }
        // Both of one git: the commit, then the branch in full (`HEAD` when none is checked out).
        let at = read(dir, &["rev-parse", "HEAD", "--symbolic-full-name", "HEAD"]).unwrap_or_default();
        let mut at = at.lines();
        let head = at.next().unwrap_or_default().to_string();
        let branch = at.next().and_then(|b| b.strip_prefix("refs/heads/")).map(str::to_owned);
        let top =
            PathBuf::from(paths::read(janus_base::git::query_here(dir, &["rev-parse", "--show-toplevel"])?.trim()));
        let prefix = read(dir, &["rev-parse", "--show-prefix"]).unwrap_or_default();
        Ok(Some(Checkout { top, head, branch, prefix: prefix.trim().trim_end_matches('/').to_string() }))
    }

    /// Where a session starts in a worktree (at `root`) of the whole repository: the same folder
    /// the project is in the repository (FL-09).
    pub fn start_in(&self, root: PathBuf) -> PathBuf {
        if self.prefix.is_empty() { root } else { root.at(&self.prefix) }
    }
}

/// The branch checked out in `repo` (`main` for `refs/heads/main`); `None` on a detached `HEAD`.
/// A run started there brings its result back to it.
pub fn current_branch(repo: &Path) -> Option<String> {
    read(repo, &["symbolic-ref", "-q", "HEAD"])?.trim().strip_prefix("refs/heads/").map(str::to_owned)
}

/// Make the worktree at `path` from `base` (detached, no branch) and lock it while the run owns
/// it. Returns the ignored files `.worktreeinclude` brought along. A step that fails takes back
/// what the ones before it made.
// @project-doc docs/domains/20261206-run_workdir.md#workdir_model
pub fn create(repo: &Path, path: &Path, base: &str, run_id: &str) -> Result<Vec<String>> {
    add(repo, path, base, run_id).context("创建独立副本失败")
}

/// Bring back the worktree of a run that is working again after it was removed, at
/// `from`: the commit holding its last result brought back, otherwise where it started. Returns
/// whether it had to be made.
pub fn ensure(repo: &Path, path: &Path, from: &str, run_id: &str) -> Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    if !repo.is_dir() {
        bail!("没法重建独立副本：仓库 {} 不在了（移动或删除了）", repo.display());
    }
    // A worktree directory removed by hand leaves its entry (locked) behind; git would refuse the
    // path until that one entry goes.
    drop_worktree(repo, path).context("重建独立副本失败")?;
    add(repo, path, from, run_id).context("重建独立副本失败")?;
    Ok(true)
}

/// The copy at `path` with what a chat did in it is there to go on in: repaired when git cannot read it, and
/// made again when somebody removed it, at the commit it was on as far as the repository still knows, else
/// at the first of `from` there is.
pub fn again(repo: &Path, path: &Path, from: &[&str], id: &str) -> Result<()> {
    janus_base::git::heal_worktree(repo, path);
    if path.exists() {
        return Ok(());
    }
    let known = from.iter().find_map(|c| rev(repo, c));
    let at = last_head(repo, path).or(known).unwrap_or_else(|| "HEAD".to_string());
    ensure(repo, path, &at, id).map(drop)
}

/// Bring the person's uncommitted changes in `repo` into the new worktree at `path`, leaving theirs
/// as they are: tracked changes through a commit of them made without touching anything (`git
/// stash create`), applied in the worktree; files not tracked and not ignored copied over (regular
/// files only, nothing there overwritten). Returns the files it brought. When the run's result
/// comes back, the same changes still in the person's checkout merge with it cleanly
/// (`set_aside`).
pub fn carry(repo: &Path, path: &Path) -> Result<Vec<String>> {
    let files = uncommitted(repo);
    if files.is_empty() {
        return Ok(files);
    }
    let saved = write(repo, &["stash", "create"])?.trim().to_string();
    if !saved.is_empty() {
        write(path, &["stash", "apply", "-q", &saved]).context("把还没提交的改动带进任务的副本失败")?;
    }
    let untracked = read(repo, &["ls-files", "--others", "--exclude-standard", "-z"]).unwrap_or_default();
    for f in untracked.split('\0').filter(|f| !f.is_empty()) {
        let (from, to) = (repo.join(f), path.join(f));
        if !std::fs::symlink_metadata(&from).is_ok_and(|m| m.is_file()) || to.exists() {
            continue;
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&from, &to).with_context(|| format!("复制 {f} 失败"))?;
    }
    Ok(files)
}

/// `git worktree add --detach`, lock it for the run and bring the `.worktreeinclude` files; when a
/// later step fails, the worktree goes again.
fn add(repo: &Path, path: &Path, from: &str, run_id: &str) -> Result<Vec<String>> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        // Spotlight leaves the copies alone: searching the Mac finds the person's files once.
        let marker = parent.join(".metadata_never_index");
        if !marker.exists() {
            std::fs::write(&marker, "")?;
        }
    }
    let p = path.written();
    // Quiet: a large checkout's progress meters would bury the reason it failed.
    write(repo, &["worktree", "add", "--quiet", "--detach", &p, from])?;
    let rest = write(repo, &["worktree", "lock", "--reason", &format!("Janus 任务 {run_id}"), &p])
        .and_then(|_| copy_included(repo, path));
    // Nothing of the work hangs on it (`made_from`).
    janus_base::config::logged(note_origin(repo, path), "noting whose folder a copy is of");
    if rest.is_err()
        && let Err(err) = drop_worktree(repo, path)
    {
        janus_base::config::log(format!("could not take back the worktree {}: {err:#}", path.display()));
    }
    rest
}

/// The file beside Git's own on a worktree (`.git/worktrees/<name>`, which goes with it) that says whose
/// folder it was made from. Git itself knows only the repository's first checkout.
const ORIGIN: &str = "janus-origin";

fn note_origin(repo: &Path, path: &Path) -> Result<()> {
    let kept = git_folder(path).context("新建的副本没有 .git")?;
    Ok(std::fs::write(kept.join(ORIGIN), repo.real_path()?.written())?)
}

/// Where Git keeps what it knows of the worktree at `root`; `None` of anything else.
fn git_folder(root: &Path) -> Option<PathBuf> {
    let said = std::fs::read_to_string(root.join(".git")).ok()?;
    Some(root.join(paths::read(said.strip_prefix("gitdir:")?.trim())))
}

/// The folder of the person's that `dir`, in a copy Janus made, is the copy of; `None` elsewhere, of a copy
/// made before this was noted, and when that folder is not there.
pub fn made_from(dir: &Path) -> Option<PathBuf> {
    let root = dir.ancestors().find(|up| up.join(".git").exists())?;
    let origin = std::fs::read_to_string(git_folder(root)?.join(ORIGIN)).ok()?;
    Path::new(&origin).at(&dir.name_from(root)?).real_path().ok()
}

/// The commit `name` (a branch, `HEAD`) is at in `dir`; `None` when there is none.
pub fn rev(dir: &Path, name: &str) -> Option<String> {
    read(dir, &["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")]).map(|s| s.trim().to_string())
}

pub fn is_ancestor(dir: &Path, older: &str, newer: &str) -> bool {
    read(dir, &["merge-base", "--is-ancestor", older, newer]).is_some()
}

/// The run's own new branch, where its result goes when there is no branch of the person's to bring
/// it back to (it started on a detached `HEAD`, or that branch is gone), or when they choose so.
pub fn own_branch(run_id: &str) -> String {
    format!("janus/{run_id}")
}

/// Whether the branch `name` is in `repo`.
pub fn has_branch(repo: &Path, name: &str) -> bool {
    rev(repo, &format!("refs/heads/{name}")).is_some()
}

/// Why a new branch cannot be made under a name (`check_new_branch`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BranchRefused {
    /// Not a name git takes for a branch.
    Invalid(String),
    /// A branch of that name is there; `0` as it is spelled (a Mac's disk tells no `Main` from
    /// `main`, so another case is the same branch).
    Exists(String),
    /// Git keeps branches as files and folders: branch `by` and branch `name` cannot both be there
    /// when one is the folder of the other.
    InTheWay { name: String, by: String },
}

impl BranchRefused {
    pub fn text(&self, lang: janus_base::lang::Lang) -> String {
        match self {
            BranchRefused::Invalid(name) if name.is_empty() => {
                lang.pick("新分支要有名字", "The new branch needs a name").into()
            }
            BranchRefused::Invalid(name) => janus_base::tr!(
                lang,
                "「{name}」不能用作分支名：git 不接受空格、~ ^ : ? * [ 这些字符，也不接受以 - 或 / 开头、以 / 或 .lock 结尾的名字",
                "“{name}” is not a branch name git takes: no spaces, no ~ ^ : ? * [, no - or / at the start, no / or .lock at the end"
            ),
            BranchRefused::Exists(name) => janus_base::tr!(
                lang,
                "已经有分支 {name} 了，换一个名字。Janus 不改你已有的分支",
                "There is a branch {name} already; choose another name. Janus leaves the branches you have as they are"
            ),
            BranchRefused::InTheWay { name, by } => janus_base::tr!(
                lang,
                "已经有分支 {by}，git 不能同时有分支 {name}，换一个名字",
                "There is a branch {by}, and git cannot have {name} beside it; choose another name"
            ),
        }
    }
}

/// The command that shows branch `name` in the person's checkout, quoted for a shell where its
/// name needs it.
pub fn look_at(name: &str) -> String {
    let plain = name.chars().all(|c| c.is_alphanumeric() || "/._-+@".contains(c));
    match plain {
        true => format!("git switch {name}"),
        false => format!("git switch '{}'", name.replace('\'', "'\\''")),
    }
}

/// Whether branch `name` can be made in `repo`: a name git takes, and no branch there has it or
/// stands in its way. Nothing is changed.
pub fn check_new_branch(repo: &Path, name: &str) -> std::result::Result<(), BranchRefused> {
    // `check-ref-format` reads a whole ref: `git branch` itself also refuses these two.
    let taken = !name.starts_with('-') && name != "HEAD";
    if !taken || read(repo, &["check-ref-format", &format!("refs/heads/{name}")]).is_none() {
        return Err(BranchRefused::Invalid(name.to_string()));
    }
    let all = read(repo, &["for-each-ref", "--format=%(refname:strip=2)", "refs/heads/"]).unwrap_or_default();
    let new = name.to_lowercase();
    for branch in all.lines() {
        let old = branch.to_lowercase();
        if old == new {
            return Err(BranchRefused::Exists(branch.to_string()));
        }
        if old.starts_with(&format!("{new}/")) || new.starts_with(&format!("{old}/")) {
            return Err(BranchRefused::InTheWay { name: name.to_string(), by: branch.to_string() });
        }
    }
    Ok(())
}

/// Where a result goes: the branch's tip it builds on, and what moves to bring it there.
struct Source {
    branch: String,
    tip: String,
    at: Place,
}

enum Place {
    /// A checkout that has it checked out: its files move with it.
    Checkout(PathBuf),
    /// A branch checked out nowhere: only the ref moves.
    Ref,
}

impl Source {
    /// The branch `name` as it is now; `None` when there is no such branch.
    fn of(repo: &Path, name: &str) -> Option<Source> {
        let tip = rev(repo, &format!("refs/heads/{name}"))?;
        let at = match checked_out_at(repo, name) {
            Some(dir) => Place::Checkout(dir),
            None => Place::Ref,
        };
        Some(Source { branch: name.to_string(), tip, at })
    }

    /// Move the branch forward to `head`, which has its tip in its history. A checked-out branch
    /// moves with its files: the person's uncommitted changes stay as they are, merged with the
    /// result where they touch the same files when that merges cleanly (`carry_over`); what would
    /// not, and a file there that is not tracked and differs from the result's (git replaces
    /// ignored ones without a word), stop it with nothing changed ([`Stop`]).
    fn advance(&self, repo: &Path, head: &str) -> Result<Option<SetAside>> {
        let dir = match &self.at {
            Place::Checkout(dir) => dir,
            Place::Ref => {
                write(repo, &["update-ref", &format!("refs/heads/{}", self.branch), head, &self.tip])?;
                return Ok(None);
            }
        };
        let (same, differ) = untracked_in_the_way(dir, &self.tip, head);
        if !differ.is_empty() {
            return Err(Stop::Untracked { dir: dir.clone(), files: differ }.into());
        }
        let touched = janus_base::git::files(dir, &["diff", "--name-only", &self.tip, head]).unwrap_or_default();
        let overlap: Vec<String> =
            uncommitted(dir).into_iter().filter(|f| touched.contains(f) && !same.contains(f)).collect();
        let saved = if overlap.is_empty() { None } else { set_aside(dir, head, overlap)? };
        let moved = fast_forward(dir, head, &same);
        // Whatever came of it, what was set aside goes back; what could not stays in the stash
        // list, and the person hears where.
        let left = saved.and_then(|saved| put_back(dir, &saved).err());
        match moved {
            Ok(()) => Ok(left),
            Err(err) => {
                let err = err.context(format!("没有合并到分支 {}，任务的结果在提交 {}", self.branch, short_sha(head)));
                Err(match left {
                    Some(left) => err.context(left.words(Lang::Zh)),
                    None => err,
                })
            }
        }
    }
}

/// Fast-forward the checkout `dir` to `head`. `same` are untracked files there with the result's
/// content: they go first, for the fast-forward to write them again; when it does not come to
/// that, those that went are written back from `head`, as Git
/// writes a file there (its line endings, for one).
fn fast_forward(dir: &Path, head: &str, same: &[String]) -> Result<()> {
    let mut gone = vec![];
    let mut moved = || -> Result<()> {
        for f in same {
            janus_base::sys::remove_file(dir.join(f)).with_context(|| format!("移走 {f} 失败"))?;
            gone.push(f);
        }
        write(dir, &["merge", "--ff-only", "-q", head]).map(|_| ())
    };
    let moved = moved();
    if moved.is_err() {
        for f in gone {
            let shown = janus_base::git::read_bytes(dir, &["cat-file", "--filters", &format!("{head}:{f}")]);
            let put = shown
                .ok_or_else(|| "git show failed".to_string())
                .and_then(|bytes| std::fs::write(dir.join(f), bytes).map_err(|e| e.to_string()));
            if let Err(err) = put {
                janus_base::config::log(format!("could not put back {f} in {}: {err}", dir.display()));
            }
        }
    }
    moved
}

/// The person's uncommitted changes that `set_aside` put away and that could not be put back:
/// they stay in the stash list of `dir` as `stash`.
#[derive(Debug, Clone, PartialEq)]
pub struct SetAside {
    pub dir: PathBuf,
    pub stash: String,
}

impl SetAside {
    /// Where the changes are and how to take them back.
    pub fn words(&self, lang: Lang) -> String {
        let (dir, short) = (self.dir.display(), short_sha(&self.stash));
        tr!(
            lang,
            "{dir} 里你没提交的改动在合并前暂存了起来，但没能放回去，还在 git 的 stash 列表里（{short}）：在那个目录运行 git stash apply {short} 取回。",
            "Your uncommitted changes in {dir} were put away before the merge and could not be put back; they are in git's stash list ({short}): run git stash apply {short} there to take them back."
        )
    }
}

/// The person's uncommitted changes in `dir` touch `files`, which the result changes too: when
/// they merge cleanly with it (`git merge-tree` over the stash of them, nothing written), they
/// are put in the stash list (so a crash leaves them there, named) and the checkout is clean for
/// the fast-forward; otherwise nothing changes and it stops. Returns the stash commit; `None`
/// when there is nothing to put away (only untracked files, which the fast-forward leaves be).
///
/// The merge's base is the one git finds: the stash builds on the checkout's `HEAD`, the branch's
/// tip, which `head` has in its history, so it is that tip. Not named with `--merge-base`, which
/// Git 2.39 (the one macOS's command line tools bring) does not know.
fn set_aside(dir: &Path, head: &str, files: Vec<String>) -> Result<Option<String>> {
    let saved = write(dir, &["stash", "create"])?.trim().to_string();
    if saved.is_empty() {
        return Ok(None);
    }
    let conflicts = janus_base::git::command(dir)
        .args(["merge-tree", "--write-tree", "-z", "--name-only", "--no-messages", head])
        .arg(&saved)
        .start_output()
        .context("运行 git 失败")?;
    match conflicts.status.code() {
        Some(0) => {}
        Some(1) => {
            // The tree, then the files in conflict.
            let out = String::from_utf8_lossy(&conflicts.stdout);
            let mut lines = out.split('\0').skip(1).filter(|l| !l.is_empty()).map(str::to_owned).collect::<Vec<_>>();
            lines.dedup();
            return Err(
                Stop::Uncommitted { dir: dir.into(), files: if lines.is_empty() { files } else { lines } }.into()
            );
        }
        _ => bail!("合并前核对未提交的改动失败：{}", janus_base::git::complaint(&conflicts)),
    }
    write(dir, &["stash", "store", "-m", &format!("Janus：合并 {} 前暂存的改动", short_sha(head)), &saved])?;
    write(dir, &["reset", "-q", "--hard"])?;
    Ok(Some(saved))
}

/// The changes `set_aside` put away go back, staged as they were where that still applies; once
/// back, out of the stash list. Failing that, they stay there: the error says where.
fn put_back(dir: &Path, saved: &str) -> std::result::Result<(), SetAside> {
    let back = write(dir, &["stash", "apply", "-q", "--index", saved])
        .or_else(|_| write(dir, &["stash", "apply", "-q", saved]));
    if let Err(err) = back {
        janus_base::config::log(format!(
            "could not put back the changes set aside in {} (stash {saved}): {err:#}",
            dir.display()
        ));
        return Err(SetAside { dir: dir.to_path_buf(), stash: saved.to_string() });
    }
    let list = read(dir, &["stash", "list", "--format=%H"]).unwrap_or_default();
    if let Some(n) = list.lines().position(|h| h.trim() == saved)
        && let Err(err) = write(dir, &["stash", "drop", "-q", &format!("stash@{{{n}}}")])
    {
        janus_base::config::log(format!("could not drop the stash {saved} in {}: {err:#}", dir.display()));
    }
    Ok(())
}

/// The checkout (the person's directory or another worktree of theirs) that has `branch` checked
/// out. Janus's own worktrees are detached, so never one of them; a worktree whose directory is
/// gone (removed by hand, not pruned) has nothing checked out.
pub fn checked_out_at(repo: &Path, branch: &str) -> Option<PathBuf> {
    let list = read(repo, &["worktree", "list", "--porcelain"])?;
    let want = format!("branch refs/heads/{branch}");
    list.split("\n\n").find_map(|entry| {
        let mut lines = entry.lines();
        let path = PathBuf::from(paths::read(lines.next()?.strip_prefix("worktree ")?));
        (lines.any(|l| l == want) && path.is_dir()).then_some(path)
    })
}

/// The files `head` adds over `tip` that are in `dir` already without being tracked there: those
/// the same as the result's, and those that differ.
fn untracked_in_the_way(dir: &Path, tip: &str, head: &str) -> (Vec<String>, Vec<String>) {
    read(dir, &["diff", "--name-only", "-z", "--no-renames", "--diff-filter=A", tip, head])
        .unwrap_or_default()
        .split('\0')
        .filter(|f| !f.is_empty() && std::fs::symlink_metadata(dir.join(f)).is_ok())
        .map(str::to_owned)
        .partition(|f| {
            let theirs = read(dir, &["hash-object", "--", f]);
            let ours = read(dir, &["rev-parse", &format!("{head}:{f}")]);
            theirs.is_some() && theirs == ours
        })
}

/// Bringing the result back stopped on something that takes judgement: nothing changed on the
/// person's side, and the run's result is committed in its worktree. The run's lead deals with it
/// there (`orchestrator::prompts::merge_handback`), asking the person when the choice is theirs,
/// and its next delivery brings the result back.
#[derive(Debug)]
pub enum Stop {
    /// The branch moved on with commits that conflict with the run's: replay the run's own commits
    /// onto `onto` (`git rebase <onto>`) and resolve it.
    Conflict { branch: String, onto: String, head: String, files: Vec<String> },
    /// git is in the middle of something in the worktree: a rebase, merge, cherry-pick or revert
    /// left unfinished, or files still in conflict (the lead resolving a conflict was cut off, or
    /// stopped halfway). Committing now would record half of it, so nothing was committed.
    Unfinished { what: GitOp, files: Vec<String> },
    /// The branch no longer has where the run's last merge-back (or its start) left it: reset,
    /// force-pushed or made again. The run's own commits since `since` go onto `onto` (`git rebase
    /// --onto <onto> <since>`), unless the person dropped that work on purpose.
    Rewritten { branch: String, onto: String, since: String, head: String },
    /// The worktree's history no longer has where the run started (or last merged): its commits
    /// were reset or rewritten there. They go onto the branch (`git rebase <onto>`).
    WorktreeRewritten { branch: String, onto: String, since: String, head: String },
    /// The person's uncommitted changes in `dir` and the result conflict on these files.
    Uncommitted { dir: PathBuf, files: Vec<String> },
    /// Files the result adds are in `dir` already, not tracked and different (ignored ones too).
    Untracked { dir: PathBuf, files: Vec<String> },
}

impl Stop {
    /// What tells one stop from another: a delivery that stops on the same one again after the
    /// lead's turn is not handed back once more.
    pub fn key(&self) -> String {
        match self {
            Stop::Conflict { onto, head, files, .. } => format!("conflict {onto} {head} {}", files.join(",")),
            Stop::Unfinished { what, files } => format!("unfinished {what:?} {}", files.join(",")),
            Stop::Rewritten { onto, since, head, .. } => format!("rewritten {onto} {since} {head}"),
            Stop::WorktreeRewritten { onto, since, head, .. } => format!("worktree {onto} {since} {head}"),
            Stop::Uncommitted { files, .. } => format!("uncommitted {}", files.join(",")),
            Stop::Untracked { files, .. } => format!("untracked {}", files.join(",")),
        }
    }
}

impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Stop::Conflict { branch, head, files, .. } => write!(
                f,
                "没有合并：分支 {branch} 在任务开始后有了新的提交，和任务的改动冲突{}。任务的结果在提交 {}。",
                listed(files),
                short_sha(head)
            ),
            Stop::Unfinished { what, files } => write!(
                f,
                "没有合并：任务的副本里还有没做完的{}{}，Janus 没有提交，也没有动用户的目录和分支。",
                what.label(janus_base::lang::Lang::Zh),
                listed(files)
            ),
            Stop::Rewritten { branch, since, head, .. } => write!(
                f,
                "没有合并：分支 {branch} 被改写过（回退、强推或重新建过），不再包含上次合并到的提交 {}。任务的结果在提交 {}。",
                short_sha(since),
                short_sha(head)
            ),
            Stop::WorktreeRewritten { since, head, .. } => write!(
                f,
                "没有合并：任务副本里的历史被改写过，不再包含任务开始时（或上次合并时）的提交 {}。任务的结果在提交 {}。",
                short_sha(since),
                short_sha(head)
            ),
            Stop::Uncommitted { dir, files } => write!(
                f,
                "没有合并：{} 里这些文件有还没提交的改动，和任务的改动冲突：{}。",
                dir.display(),
                files.join("、")
            ),
            Stop::Untracked { dir, files } => write!(
                f,
                "没有合并：{} 里有这些没纳入版本管理的文件（包括被忽略的），任务也新建了它们，内容不同：{}。",
                dir.display(),
                files.join("、")
            ),
        }
    }
}

impl std::error::Error for Stop {}

wire_enum! {
    /// A git operation left halfway in a worktree.
    pub enum GitOp {
        Rebase = "rebase",
        Merge = "merge",
        CherryPick = "cherry_pick",
        Revert = "revert",
        /// No operation, but files still in conflict.
        Conflicts = "conflicts",
    }
}

impl GitOp {
    pub fn label(self, lang: janus_base::lang::Lang) -> &'static str {
        match self {
            GitOp::Rebase => lang.pick("变基", "rebase"),
            GitOp::Merge => lang.pick("合并", "merge"),
            GitOp::CherryPick => lang.pick("拣选（cherry-pick）", "cherry-pick"),
            GitOp::Revert => lang.pick("还原（revert）", "revert"),
            GitOp::Conflicts => lang.pick("冲突解决", "conflict resolution"),
        }
    }
}

fn listed(files: &[String]) -> String {
    if files.is_empty() { String::new() } else { format!("（{}）", files.join("、")) }
}

/// The files with unresolved conflicts in `dir`.
fn conflicted(dir: &Path) -> Vec<String> {
    read(dir, &["diff", "--name-only", "-z", "--diff-filter=U"])
        .unwrap_or_default()
        .split('\0')
        .filter(|f| !f.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The operation git is in the middle of in the worktree at `path`, if any.
fn unfinished(path: &Path) -> Option<Stop> {
    let there = |name: &str| {
        read(path, &["rev-parse", "--path-format=absolute", "--git-path", name])
            .is_some_and(|p| Path::new(p.trim()).exists())
    };
    let files = conflicted(path);
    let what = if there("rebase-merge") || there("rebase-apply") {
        GitOp::Rebase
    } else if there("MERGE_HEAD") {
        GitOp::Merge
    } else if there("CHERRY_PICK_HEAD") {
        GitOp::CherryPick
    } else if there("REVERT_HEAD") {
        GitOp::Revert
    } else if !files.is_empty() {
        GitOp::Conflicts
    } else {
        return None;
    };
    Some(Stop::Unfinished { what, files })
}

/// What bringing a run's result back came to.
#[derive(Debug, PartialEq)]
pub struct BroughtBack {
    /// The commit holding the run's result, which the branch has now: where its worktree comes
    /// back from, and where the branch must still be (or have moved on from) next time.
    pub result: String,
    /// Where the run's commits on the branch start: the branch's tip it was brought onto, or
    /// `since` for a branch made at the result. `onto..result` are the commits the run put there
    /// (its own, the one Janus made of what it left uncommitted, merges of the branch it took in);
    /// the commits a consolidation is told leave them out.
    pub onto: String,
    /// Whether that moved the branch to it (or made the branch); `false` when the branch had
    /// it already.
    pub brought: bool,
    /// The person's uncommitted changes set aside for the fast-forward that could not go back.
    pub set_aside: Option<SetAside>,
}

/// Bring a run's result back: commit everything it changed in its worktree, and put it on
/// `branch` as one fast-forward, making the branch at the result when there is none (a run's own
/// new branch). `since` is where the run started, or the result it last brought to this branch:
/// commits from there on are the run's. When the branch moved on, those commits of the worktree
/// the branch does not have are replayed onto it first, so history stays linear; commits of the
/// branch the worktree took in meanwhile (a conflict the lead resolved, the branch merged or
/// rebased onto at the person's request) are not replayed again. What takes judgement stops it
/// with the person's side as it was and the result kept in the worktree ([`Stop`]): a conflict
/// there, an operation left unfinished in the worktree, a branch or worktree history rewritten
/// behind the run, the person's uncommitted changes or untracked files at odds with the result.
/// A worktree that is gone is not "nothing new": it fails.
// @project-doc docs/operations/20261031-security.md#workdir_access
pub fn bring_back(repo: &Path, path: &Path, branch: &str, since: &str, message: &str) -> Result<BroughtBack> {
    if !path.exists() {
        bail!(
            "没有合并：这个任务的独立副本不在了，无法核对它的结果。删除任务时还没合并回分支的改动存在 Janus 目录下的 data/deleted-runs/。"
        );
    }
    if let Some(stop) = unfinished(path) {
        return Err(stop.into());
    }
    write(path, &["add", "-A"])?;
    leave_agent_settings(path)?;
    let staged = !janus_base::git::command(path)
        .args(["diff", "--cached", "--quiet"])
        .start_status()
        .context("运行 git 失败")?
        .success();
    if staged {
        write(path, &["commit", "-q", "-m", message]).context("提交失败：请确认 git 配置了 user.name 和 user.email")?;
    }
    let mut head = rev(path, "HEAD").context("读取任务副本的提交失败")?;
    let done = |result: String, onto: &str, brought: bool, set_aside: Option<SetAside>| BroughtBack {
        result,
        onto: onto.to_string(),
        brought,
        set_aside,
    };
    let Some(source) = Source::of(repo, branch) else {
        if head == since {
            // Nothing to put on a branch of its own.
            return Ok(done(head, since, false, None));
        }
        write(repo, &["update-ref", &format!("refs/heads/{branch}"), &head, ""])?;
        return Ok(done(head, since, true, None));
    };
    let tip = source.tip.clone();
    if is_ancestor(path, &head, &tip) {
        // Nothing the branch does not have already.
        return Ok(done(head, &tip, false, None));
    }
    let since_in_head = is_ancestor(path, since, &head);
    let tip_in_head = is_ancestor(path, &tip, &head);
    if !is_ancestor(path, since, &tip) {
        // The branch lost where the run last left it. Moving it forward is safe only once the
        // run's commits were put onto it as it is now (the lead did, `Stop::Rewritten`): then
        // they no longer build on that commit, and the branch's tip is under them.
        if since_in_head || !tip_in_head {
            return Err(Stop::Rewritten { branch: branch.into(), onto: tip, since: since.into(), head }.into());
        }
    } else if !tip_in_head {
        if !since_in_head {
            return Err(Stop::WorktreeRewritten { branch: branch.into(), onto: tip, since: since.into(), head }.into());
        }
        // Only what the branch does not have: `since` is in both, so this is the run's own work,
        // without the branch's commits the worktree took in meanwhile.
        if let Err(err) = write(path, &["rebase", "-q", &tip]) {
            let files = conflicted(path);
            if let Err(abort) = write(path, &["rebase", "--abort"]) {
                janus_base::config::log(format!("could not abort the replay in {}: {abort:#}", path.display()));
            }
            janus_base::config::log(format!("replaying {} onto {branch} failed: {err:#}", short_sha(&head)));
            return Err(Stop::Conflict { branch: branch.into(), onto: tip, head, files }.into());
        }
        head = rev(path, "HEAD").context("读取任务副本的提交失败")?;
        // A replay finds nothing new when the person already brought the same change over.
        if head == tip {
            return Ok(done(head, &tip, false, None));
        }
    }
    let set_aside = source.advance(repo, &head)?;
    Ok(done(head, &tip, true, set_aside))
}

/// Remove a run's worktree because the run is deleted. Its changes from commit `from` (where
/// the branch has its result: commits made after it are on no branch once the worktree goes)
/// and those not committed yet are kept as a patch under `kept` first (ignored files, such as a
/// copied `.env`, are not: a patch would carry credentials); returns its path. A `from` the
/// worktree does not have counts from its `HEAD`. When the repository is gone (moved or
/// deleted), git cannot read the worktree any more: its directory is moved under `kept` as it is.
pub fn remove(repo: &Path, path: &Path, kept: &Path, run_id: &str, from: &str) -> Result<Option<PathBuf>> {
    if !repo.is_dir() || (path.exists() && read(path, &["rev-parse", "--git-dir"]).is_none()) {
        if !path.exists() {
            return Ok(None);
        }
        std::fs::create_dir_all(kept).context("创建保留目录失败，副本保留，没有删除")?;
        let to = kept.join(run_id);
        janus_base::sys::rename(path, &to).context("移走副本失败，副本保留，没有删除")?;
        return Ok(Some(to));
    }
    if !path.exists() {
        // Removed by hand: its entry (locked) is still in the repository.
        drop_worktree(repo, path)?;
        return Ok(None);
    }
    // Nothing goes before the changes are safe: a step that fails leaves the worktree in place.
    write(path, &["add", "-A"]).context("暂存副本里的改动失败，副本保留，没有删除")?;
    let from = if rev(path, from).is_some() { from } else { "HEAD" };
    let patch = write(path, &["diff", "--cached", "--binary", from])
        .context("读取副本里还没合并回分支的改动失败，副本保留，没有删除")?;
    let mut saved = None;
    if !patch.trim().is_empty() {
        std::fs::create_dir_all(kept).context("创建补丁目录失败，副本保留，没有删除")?;
        let file = kept.join(format!("{run_id}.patch"));
        std::fs::write(&file, patch).context("保存补丁失败，副本保留，没有删除")?;
        saved = Some(file);
    }
    drop_worktree(repo, path)?;
    Ok(saved)
}

/// Remove the versions of run `run_id`'s result an earlier Janus kept in the person's repository
/// (`refs/janus/<run>/`), one before each critique; none are kept any more. Nothing in a repository that
/// is gone.
pub fn drop_versions(repo: &Path, run_id: &str) -> Result<()> {
    let kept =
        read(repo, &["for-each-ref", "--format=%(refname)", &format!("refs/janus/{run_id}/")]).unwrap_or_default();
    for at in kept.lines() {
        write(repo, &["update-ref", "-d", at]).context("删除任务留下的版本失败")?;
    }
    Ok(())
}

/// Remove the worktree at `path` and its entry in the repository, locked or not, with its
/// directory there or already gone; only that entry, never other worktrees of the person. Fails
/// when either is still there afterwards.
fn drop_worktree(repo: &Path, path: &Path) -> Result<()> {
    let p = path.written();
    if path.is_dir() {
        // Git would take what it can and leave the rest.
        janus_base::sys::wait_until_free(path).context("删除副本失败")?;
    }
    if let Err(err) = write(repo, &["worktree", "remove", "--force", "--force", &p])
        && registered(repo, path)
    {
        return Err(err.context("删除副本失败"));
    }
    if path.exists() {
        janus_base::sys::remove_dir_all(path).with_context(|| format!("删除 {} 失败", path.display()))?;
    }
    Ok(())
}

/// Remove the worktree at `path`, keeping nothing of it: all of it is somewhere else.
pub fn discard(repo: &Path, path: &Path) -> Result<()> {
    drop_worktree(repo, path)
}

/// Move the worktree at `from` to `to`, where nothing is yet, and tell its repository. It stays where it was
/// when it cannot be moved.
pub fn move_copy(repo: &Path, from: &Path, to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    janus_base::sys::rename(from, to).with_context(|| format!("副本没能移到 {}", to.display()))?;
    janus_base::git::repair_worktree(repo, to);
    Ok(())
}

/// The newest commit the worktree at `path` and commit `tip` both have.
pub fn fork(path: &Path, tip: &str) -> Option<String> {
    read(path, &["merge-base", "HEAD", tip]).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// The commit the worktree at `path` was on when its directory went (removed by hand): its entry still
/// says so.
pub fn last_head(repo: &Path, path: &Path) -> Option<String> {
    let list = read(repo, &["worktree", "list", "--porcelain"])?;
    let entry = list.split("\n\n").find(|e| e.lines().next().is_some_and(|l| is_entry(l, path)))?;
    let head = entry.lines().find_map(|l| l.strip_prefix("HEAD "))?;
    rev(repo, head)
}

/// Whether the repository has a worktree entry for `path`.
fn registered(repo: &Path, path: &Path) -> bool {
    read(repo, &["worktree", "list", "--porcelain"]).unwrap_or_default().lines().any(|l| is_entry(l, path))
}

/// Whether `line` of `git worktree list --porcelain` begins the entry of the worktree at `path`.
fn is_entry(line: &str, path: &Path) -> bool {
    let place = |p: &Path| p.real_path().ok().or_else(|| Some(p.parent()?.real_path().ok()?.join(p.file_name()?)));
    line.strip_prefix("worktree ").is_some_and(|w| {
        let want = place(path);
        Path::new(w) == path || (want.is_some() && place(Path::new(w)) == want)
    })
}

/// Take an Agent's own settings (`git::agent_settings`) out of what is staged at `path`, where they
/// are not tracked yet.
fn leave_agent_settings(path: &Path) -> Result<()> {
    let added = janus_base::git::files(path, &["diff", "--cached", "--name-only", "--no-renames", "--diff-filter=A"]);
    for file in added.into_iter().flatten().filter(|f| janus_base::git::agent_settings(f)) {
        write(path, &["reset", "-q", "--", &format!(":(top,literal){file}")])?;
    }
    Ok(())
}

/// Move a Loop's worktree to `commit`, dropping whatever was changed or committed there since:
/// tracked changes, new files and commits go; ignored files (the `.worktreeinclude` ones) stay.
pub fn move_to(path: &Path, commit: &str) -> Result<()> {
    write(path, &["reset", "-q", "--hard", commit]).context("把值班的副本移到最新提交失败")?;
    write(path, &["clean", "-q", "-fd"]).context("清理值班的副本失败")?;
    Ok(())
}

/// Files changed in `dir` since `base`: uncommitted ones and those in commits made after it.
pub fn changed_since(dir: &Path, base: &str) -> Option<Vec<String>> {
    let mut files = changed_files(dir)?;
    let committed = read(dir, &["diff", "--name-only", "-z", base, "HEAD"]).unwrap_or_default();
    files.extend(committed.split('\0').filter(|f| !f.is_empty()).map(str::to_owned));
    files.sort();
    files.dedup();
    Some(files)
}

/// The files that differ between commits `from` and `to`; none when git cannot tell.
pub fn changed_between(repo: &Path, from: &str, to: &str) -> Vec<String> {
    janus_base::git::files(repo, &["diff-tree", "-r", "--name-only", from, to]).unwrap_or_default()
}

/// Whether the worktree at `path` has work its last merge-back does not: changes not committed,
/// or a `HEAD` other than `result`, the commit that merge-back left (or the run's start before
/// any), so commits the lead made after it count too. A worktree git cannot read has none.
pub fn moved_on(path: &Path, result: &str) -> bool {
    !uncommitted(path).is_empty() || head_of(path).is_some_and(|h| h != result)
}

/// Where the run's own changes in the worktree at `path` start: the newest commit both it and
/// `branch` have, when that is `since` (where the run started, or its last merge-back) or after
/// it; otherwise `since`. Commits of the branch the worktree took in (resolving a conflict,
/// rebasing onto it) are not the run's: what a merge would bring is the diff from here.
pub fn fork_point(path: &Path, branch: &str, since: &str) -> String {
    read(path, &["merge-base", "HEAD", &format!("refs/heads/{branch}")])
        .map(|m| m.trim().to_string())
        .filter(|m| is_ancestor(path, since, m))
        .unwrap_or_else(|| since.to_string())
}

/// The commit a worktree is on.
pub fn head_of(path: &Path) -> Option<String> {
    rev(path, "HEAD")
}

/// The repository a worktree belongs to, while git can still read it.
pub fn repo_of(path: &Path) -> Option<PathBuf> {
    let common = read(path, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
    let common = PathBuf::from(paths::read(common.trim()));
    if common.file_name().is_some_and(|n| n == ".git") { common.parent().map(Path::to_path_buf) } else { Some(common) }
}

/// Files with changes not committed in the person's checkout: a new run starts from `HEAD`
/// without them, which the person is reminded of.
pub fn uncommitted(repo: &Path) -> Vec<String> {
    changed_files(repo).unwrap_or_default()
}

/// Files with changes not committed in `dir`; `None` outside a git repository (or when git
/// fails), where changes cannot be seen.
pub fn changed_files(dir: &Path) -> Option<Vec<String>> {
    janus_base::git::changes(dir)
}

/// Copy the ignored files `.worktreeinclude` names from the checkout into the worktree, the way
/// Claude Code and Codex do: `.gitignore` syntax, only files that are also ignored (tracked ones
/// are in the worktree already), no symbolic links, nothing already there overwritten.
fn copy_included(repo: &Path, path: &Path) -> Result<Vec<String>> {
    let include = repo.join(".worktreeinclude");
    if !include.is_file() {
        return Ok(vec![]);
    }
    // NUL-separated: a name outside ASCII (`配置.env`) would otherwise come quoted and escaped.
    let listed =
        read(repo, &["ls-files", "-z", "--others", "--ignored", &format!("--exclude-from={}", include.written())])
            .unwrap_or_default();
    let candidates: Vec<&str> = listed.split('\0').filter(|l| !l.is_empty()).collect();
    if candidates.is_empty() {
        return Ok(vec![]);
    }
    let ignored = ignored_of(repo, &candidates);
    let mut copied = vec![];
    for rel in candidates.into_iter().filter(|r| ignored.iter().any(|i| i == r)) {
        let from = repo.join(rel);
        let to = path.join(rel);
        let Ok(meta) = std::fs::symlink_metadata(&from) else { continue };
        if !meta.is_file() || to.exists() {
            continue;
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&from, &to).with_context(|| format!("复制 {rel} 失败"))?;
        copied.push(rel.to_string());
    }
    Ok(copied)
}

/// Which of `paths` the repository's own ignore rules ignore (`git check-ignore`).
fn ignored_of(repo: &Path, paths: &[&str]) -> Vec<String> {
    // check-ignore exits 1 when it ignores none of them: what it printed is the answer.
    janus_base::git::read_with_input(repo, &["check-ignore", "-z", "--stdin"], paths.join("\0").into_bytes())
        .map(|o| String::from_utf8_lossy(&o.stdout).split('\0').filter(|p| !p.is_empty()).map(str::to_owned).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::process::Command;

    fn repo(name: &str) -> PathBuf {
        let dir = janus_base::testkit::scratch::dir(&format!("worktrees-{name}"));
        std::fs::create_dir_all(dir.join("repo")).unwrap();
        let r = dir.join("repo");
        let git = |args: &[&str]| janus_base::testkit::git_as(&r, args, &[]);
        git(&["init", "-q"]);
        git(&["config", "user.name", "t"]);
        git(&["config", "user.email", "t@t"]);
        std::fs::write(r.join(".gitignore"), ".env\nnode_modules/\n.secret\n").unwrap();
        std::fs::write(r.join(".worktreeinclude"), ".env\nREADME.md\n").unwrap();
        std::fs::write(r.join("README.md"), "tracked\n").unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "init"]);
        std::fs::write(r.join(".env"), "KEY=1\n").unwrap();
        std::fs::write(r.join(".secret"), "no\n").unwrap();
        std::fs::create_dir_all(r.join("node_modules/x")).unwrap();
        std::fs::write(r.join("node_modules/x/i.js"), "x\n").unwrap();
        dir
    }

    fn head(dir: &Path) -> String {
        read(dir, &["rev-parse", "HEAD"]).unwrap().trim().to_string()
    }

    /// A copy knows the folder it was made from, also a folder in the repository, when that is a worktree of
    /// the person's own, and once it was moved; no other folder is a copy of any.
    #[test]
    fn a_copy_knows_whose_folder_it_is_of() {
        let dir = repo("origin");
        let (r, own) = (dir.join("repo"), dir.join("own"));
        write(&r, &["worktree", "add", "-q", "--detach", &own.written()]).unwrap();
        std::fs::create_dir_all(own.join("apps/client")).unwrap();
        let (copy, moved) = (dir.join("copies/r1"), dir.join("moved/r1"));
        create(&own, &copy, "HEAD", "r1").unwrap();
        std::fs::create_dir_all(copy.join("apps/client")).unwrap();
        let real = |p: &Path| p.real_path().ok();
        assert_eq!(made_from(&copy), real(&own));
        assert_eq!(made_from(&copy.join("apps/client")), real(&own.join("apps/client")));
        move_copy(&own, &copy, &moved).unwrap();
        assert_eq!(made_from(&moved), real(&own));
        assert_eq!((made_from(&own), made_from(&r), made_from(&dir)), (None, None, None));
        std::fs::rename(&own, dir.join("gone")).unwrap();
        assert_eq!(made_from(&moved), None, "the folder is not there");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The versions an earlier Janus kept of a run go with it, and no other ref does.
    #[test]
    fn what_was_kept_of_a_run_goes_with_it() {
        let dir = repo("version");
        let r = dir.join("repo");
        for at in ["refs/janus/r7/C1", "refs/janus/r7/C2", "refs/janus/r71/C1", "refs/heads/r7"] {
            write(&r, &["update-ref", at, "HEAD"]).unwrap();
        }
        drop_versions(&r, "r7").unwrap();
        let left = |of: &str| read(&r, &["for-each-ref", "--format=%(refname)", of]).unwrap().trim().to_string();
        assert_eq!(
            (left("refs/janus").as_str(), left("refs/heads/r7").as_str()),
            ("refs/janus/r71/C1", "refs/heads/r7")
        );
        drop_versions(&dir.join("gone"), "r7").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Only ignored files `.worktreeinclude` names come along: not the ignored ones it leaves out,
    /// not tracked ones (already there), and the person's checkout is untouched.
    #[test]
    fn a_worktree_has_the_code_and_the_included_ignored_files_only() {
        let dir = repo("create");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/r1"));
        std::fs::write(r.join("README.md"), "edited, not committed\n").unwrap();
        let copied = create(&r, &w, &head(&r), "r1").unwrap();
        assert_eq!(copied, vec![".env"]);
        assert_eq!(std::fs::read_to_string(w.join(".env")).unwrap(), "KEY=1\n");
        assert_eq!(std::fs::read_to_string(w.join("README.md")).unwrap(), "tracked\n", "from HEAD, not the edit");
        assert!(!w.join(".secret").exists() && !w.join("node_modules").exists());
        assert_eq!(uncommitted(&r), vec!["README.md"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    const HOOKS: [&str; 5] = ["pre-commit", "post-commit", "post-merge", "post-checkout", "post-rewrite"];

    fn git(dir: &Path, args: &[&str]) {
        janus_base::testkit::git_as(dir, args, &[]);
    }

    fn file(dir: &Path, name: &str) -> Option<String> {
        std::fs::read_to_string(dir.join(name)).ok()
    }

    /// The run's result comes back to the branch the person is on as one commit, with the files
    /// in their checkout; their uncommitted change to another file stays, and no hook runs.
    #[test]
    fn bringing_back_fast_forwards_the_branch_the_person_is_on() {
        let dir = repo("accept");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/r2"));
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        // The repository's hooks are its own code; none runs on Janus's writes.
        for hook in HOOKS {
            let h = r.join(".git/hooks").join(hook);
            std::fs::write(&h, format!("#!/bin/sh\ntouch \"{}/{hook}-ran\"\n", dir.display())).unwrap();
            janus_base::sys::make_executable(&h).unwrap();
        }
        create(&r, &w, &base, "r2").unwrap();
        std::fs::write(w.join("new.txt"), "from the run\n").unwrap();
        std::fs::write(r.join("README.md"), "the person's own edit\n").unwrap();
        let commit = bring_back(&r, &w, &branch, &base, "Janus 任务 r2").unwrap();
        assert!(commit.brought);
        let commit = commit.result;
        assert_eq!(head(&r), commit, "the branch moved forward");
        assert_eq!(read(&r, &["rev-parse", "HEAD^"]).unwrap().trim(), base, "one commit on top, no merge");
        assert_eq!(file(&r, "new.txt").as_deref(), Some("from the run\n"), "the checkout has the result");
        assert_eq!(file(&r, "README.md").as_deref(), Some("the person's own edit\n"), "their change stays");
        assert_eq!(current_branch(&r).as_deref(), Some(branch.as_str()));
        assert!(read(&w, &["symbolic-ref", "-q", "HEAD"]).is_none(), "the worktree stays detached");
        for hook in HOOKS {
            assert!(!dir.join(format!("{hook}-ran")).exists(), "{hook} ran");
        }
        assert!(read(&r, &["branch", "--list", "janus/*"]).unwrap().trim().is_empty(), "no branch of its own");

        // Nothing new: nothing to bring back. More work later is one more commit on the branch.
        let again = bring_back(&r, &w, &branch, &commit, "Janus 任务 r2").unwrap();
        assert_eq!(
            again,
            BroughtBack { result: commit.clone(), onto: commit.clone(), brought: false, set_aside: None }
        );
        std::fs::write(w.join("second.txt"), "more work\n").unwrap();
        let second = bring_back(&r, &w, &branch, &commit, "Janus 任务 r2").unwrap().result;
        drop_worktree(&r, &w).unwrap();
        assert_eq!(read(&r, &["rev-parse", "HEAD^"]).unwrap().trim(), commit);
        // Working again brings the worktree back where the last merge-back left the result.
        assert!(ensure(&r, &w, &second, "r2").unwrap());
        assert_eq!(file(&w, "second.txt").as_deref(), Some("more work\n"));
        assert!(!ensure(&r, &w, &second, "r2").unwrap(), "already there");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The branch moved on while the run worked: the run's commit is replayed on top of it
    /// (linear history). A conflicting replay leaves the branch and the checkout as they were and
    /// says what the lead needs to resolve it; once it has, bringing back fast-forwards.
    #[test]
    fn a_branch_that_moved_on_gets_the_result_replayed_on_top_or_nothing() {
        let dir = repo("moved");
        let (r, w1, w2) = (dir.join("repo"), dir.join("home/work/goals/a"), dir.join("home/work/goals/b"));
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        create(&r, &w1, &base, "a").unwrap();
        create(&r, &w2, &base, "b").unwrap();
        std::fs::write(w1.join("a.txt"), "run a\n").unwrap();
        std::fs::write(w2.join("a.txt"), "run b\n").unwrap();
        std::fs::write(r.join("mine.txt"), "the person's commit\n").unwrap();
        git(&r, &["add", "mine.txt"]);
        git(&r, &["commit", "-q", "-m", "mine"]);
        let mine = head(&r);

        let back = bring_back(&r, &w1, &branch, &base, "a").unwrap();
        let a = back.result.clone();
        assert_eq!(head(&r), a);
        assert_eq!(read(&r, &["rev-parse", "HEAD^"]).unwrap().trim(), mine, "replayed on the person's commit");
        // The run's commits on the branch start at the person's commit, which is not among them.
        assert_eq!(back.onto, mine);
        assert_eq!(read(&r, &["rev-list", "--merges", "--count", "HEAD"]).unwrap().trim(), "0");
        assert_eq!(head(&w1), a, "the worktree holds what the branch has");

        let err = bring_back(&r, &w2, &branch, &base, "b").unwrap_err();
        assert!(err.to_string().contains("冲突"), "{err}");
        // What the run's lead needs to replay its commits there itself.
        let Some(Stop::Conflict { branch: b, onto, head: result, files }) = err.downcast_ref::<Stop>() else {
            panic!("a conflict: {err}")
        };
        assert_eq!((b.as_str(), onto.as_str()), (branch.as_str(), a.as_str()));
        assert_eq!(files, &["a.txt"]);
        assert_eq!(result, &head(&w2), "the run's result, committed in its worktree");
        let onto = onto.clone();
        assert_eq!(head(&r), a, "the branch did not move");
        assert_eq!(file(&r, "a.txt").as_deref(), Some("run a\n"));
        assert!(read(&r, &["status", "--porcelain"]).unwrap().trim().is_empty(), "nothing half-merged");
        assert!(w2.exists(), "kept with its result: a failed merge changes nothing");
        assert_eq!(read(&w2, &["show", "HEAD:a.txt"]).unwrap(), "run b\n", "the result is committed there");
        // The lead replays the run's commits onto the branch and resolves the conflict.
        assert!(
            Command::new("git").args(["rebase", "-q", &onto]).current_dir(&w2).start_status().unwrap().code()
                != Some(0)
        );
        std::fs::write(w2.join("a.txt"), "run a\nrun b\n").unwrap();
        git(&w2, &["add", "a.txt"]);
        git(&w2, &["-c", "core.editor=true", "rebase", "--continue"]);
        let b = bring_back(&r, &w2, &branch, &base, "b").unwrap();
        assert!(b.brought);
        assert_eq!(read(&r, &["rev-parse", "HEAD^"]).unwrap().trim(), a, "on top of run a");
        assert_eq!(file(&r, "a.txt").as_deref(), Some("run a\nrun b\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The lead resolved a conflict by replaying the run onto the branch, and the branch moved on
    /// again before the next delivery: only the run's own commit is replayed, not the branch's
    /// commit the worktree took in while resolving (replaying that one would conflict with the
    /// branch's newer change to it). Bringing back while the lead's replay is still halfway is refused
    /// without committing anything.
    #[test]
    fn a_resolved_conflict_is_not_replayed_again_and_a_halfway_replay_is_refused() {
        let dir = repo("resolved");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/e"));
        std::fs::write(r.join("a.txt"), "a0\n").unwrap();
        std::fs::write(r.join("c.txt"), "c0\n").unwrap();
        git(&r, &["add", "-A"]);
        git(&r, &["commit", "-q", "-m", "files"]);
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        create(&r, &w, &base, "e").unwrap();
        std::fs::write(w.join("a.txt"), "run\n").unwrap();
        std::fs::write(r.join("a.txt"), "mine\n").unwrap();
        std::fs::write(r.join("c.txt"), "c1\n").unwrap();
        git(&r, &["commit", "-q", "-am", "x"]);
        let x = head(&r);

        let err = bring_back(&r, &w, &branch, &base, "e").unwrap_err();
        let Some(Stop::Conflict { onto, .. }) = err.downcast_ref::<Stop>() else { panic!("a conflict: {err}") };
        assert_eq!(onto, &x);
        // The lead starts the replay and stops halfway: bringing back now commits nothing.
        let halfway = head(&w);
        assert!(!Command::new("git").args(["rebase", "-q", &x]).current_dir(&w).start_status().unwrap().success());
        let err = bring_back(&r, &w, &branch, &base, "e").unwrap_err();
        let Some(Stop::Unfinished { what, files }) = err.downcast_ref::<Stop>() else { panic!("unfinished: {err}") };
        assert_eq!((*what, files.as_slice()), (GitOp::Rebase, ["a.txt".to_string()].as_slice()), "{err}");
        assert_eq!(head(&r), x, "the branch did not move");
        assert!(
            read(&w, &["rev-parse", "--verify", "-q", "REBASE_HEAD"]).is_some(),
            "the replay is still there to finish"
        );
        assert_ne!(head(&w), halfway, "on the branch's commit, nothing committed on top");
        std::fs::write(w.join("a.txt"), "mine\nrun\n").unwrap();
        git(&w, &["add", "a.txt"]);
        git(&w, &["-c", "core.editor=true", "rebase", "--continue"]);
        assert_eq!(fork_point(&w, &branch, &base), x, "the run's own changes start at the branch's commit");

        // The branch changes the file of its own commit again before the next delivery.
        std::fs::write(r.join("c.txt"), "c2\n").unwrap();
        git(&r, &["commit", "-q", "-am", "y"]);
        let y = head(&r);
        let done = bring_back(&r, &w, &branch, &base, "e").unwrap();
        assert!(done.brought);
        assert_eq!(read(&r, &["rev-parse", "HEAD^"]).unwrap().trim(), y, "the run's commit alone, on top");
        assert_eq!((file(&r, "a.txt").as_deref(), file(&r, "c.txt").as_deref()), (Some("mine\nrun\n"), Some("c2\n")));
        assert!(!moved_on(&w, &done.result), "nothing since");
        std::fs::write(w.join("later.txt"), "after\n").unwrap();
        git(&w, &["add", "later.txt"]);
        git(&w, &["commit", "-q", "-m", "later"]);
        assert!(moved_on(&w, &done.result), "a commit made after it is new work");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Commits the run made itself (the user asked for them) come back with what it left
    /// uncommitted, replayed in order onto a branch that moved on; Janus adds one commit for the
    /// rest.
    #[test]
    fn the_runs_own_commits_come_back_with_the_rest() {
        let dir = repo("own-commits");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/c"));
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        create(&r, &w, &base, "c").unwrap();
        std::fs::write(w.join("one.txt"), "committed by the agent\n").unwrap();
        git(&w, &["add", "one.txt"]);
        git(&w, &["commit", "-q", "-m", "agent: one"]);
        std::fs::write(w.join("two.txt"), "left uncommitted\n").unwrap();
        std::fs::write(r.join("mine.txt"), "the person's commit\n").unwrap();
        git(&r, &["add", "mine.txt"]);
        git(&r, &["commit", "-q", "-m", "mine"]);
        let mine = head(&r);

        let result = bring_back(&r, &w, &branch, &base, "Janus 任务 c").unwrap();
        assert!(result.brought);
        assert_eq!(head(&r), result.result);
        let log = read(&r, &["log", "--format=%s", &format!("{mine}..HEAD")]).unwrap();
        assert_eq!(log.lines().collect::<Vec<_>>(), ["Janus 任务 c", "agent: one"], "both, in order, on top");
        assert_eq!(file(&r, "one.txt").as_deref(), Some("committed by the agent\n"));
        assert_eq!(file(&r, "two.txt").as_deref(), Some("left uncommitted\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The person's uncommitted change to a file the run also changed is never overwritten. A
    /// branch checked out nowhere just moves.
    #[test]
    fn uncommitted_changes_in_the_way_stop_it_and_a_branch_checked_out_nowhere_just_moves() {
        let dir = repo("dirty");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/d"));
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        create(&r, &w, &base, "d").unwrap();
        std::fs::write(w.join("README.md"), "from the run\n").unwrap();
        std::fs::write(r.join("README.md"), "the person's draft\n").unwrap();
        let err = bring_back(&r, &w, &branch, &base, "d").unwrap_err();
        let Some(Stop::Uncommitted { dir: at, files }) = err.downcast_ref::<Stop>() else { panic!("{err}") };
        assert_eq!(
            (at.real_path().unwrap(), files.as_slice()),
            (r.real_path().unwrap(), ["README.md".to_string()].as_slice())
        );
        assert_eq!(head(&r), base);
        assert_eq!(file(&r, "README.md").as_deref(), Some("the person's draft\n"));
        assert!(read(&r, &["stash", "list"]).unwrap().trim().is_empty(), "nothing set aside");

        // The person moves to another branch: theirs is checked out nowhere, so only it moves.
        git(&r, &["checkout", "-q", "-b", "elsewhere"]);
        let commit = bring_back(&r, &w, &branch, &base, "d").unwrap().result;
        assert_eq!(read(&r, &["rev-parse", &branch]).unwrap().trim(), commit);
        assert_eq!(head(&r), base, "the checkout on the other branch did not move");
        assert_eq!(file(&r, "README.md").as_deref(), Some("the person's draft\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The person's uncommitted changes to files the result changes too, when they merge cleanly
    /// with it, are set aside and put back on top: their edits stay, uncommitted and staged as they
    /// were, next to the run's, and nothing is left in the stash list. A file the result adds that
    /// is in their checkout untracked with the same content comes back with it.
    #[test]
    fn uncommitted_changes_that_merge_cleanly_stay_on_top_of_the_result() {
        let dir = repo("clean-overlap");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/o"));
        std::fs::write(r.join("notes.txt"), "one\ntwo\nthree\nfour\nfive\n").unwrap();
        git(&r, &["add", "notes.txt"]);
        git(&r, &["commit", "-q", "-m", "notes"]);
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        create(&r, &w, &base, "o").unwrap();
        std::fs::write(w.join("notes.txt"), "one\ntwo\nthree\nfour\nFIVE by the run\n").unwrap();
        std::fs::write(w.join("same.txt"), "same\n").unwrap();
        std::fs::write(r.join("notes.txt"), "ONE by the person\ntwo\nthree\nfour\nfive\n").unwrap();
        std::fs::write(r.join("README.md"), "staged by the person\n").unwrap();
        git(&r, &["add", "README.md"]);
        std::fs::write(r.join("same.txt"), "same\n").unwrap();

        let done = bring_back(&r, &w, &branch, &base, "o").unwrap();
        assert!(done.brought);
        assert_eq!(head(&r), done.result, "the branch and the checkout moved");
        assert_eq!(
            file(&r, "notes.txt").as_deref(),
            Some("ONE by the person\ntwo\nthree\nfour\nFIVE by the run\n"),
            "both edits"
        );
        assert_eq!(read(&r, &["diff", "--cached", "--name-only"]).unwrap().trim(), "README.md", "still staged");
        assert_eq!(read(&r, &["diff", "--name-only"]).unwrap().trim(), "notes.txt", "still not committed");
        assert_eq!(file(&r, "same.txt").as_deref(), Some("same\n"));
        assert!(read(&r, &["stash", "list"]).unwrap().trim().is_empty(), "nothing left in the stash list");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same with names git would quote: the changes that merge cleanly come through, and those
    /// that do not are named as they are.
    #[test]
    fn uncommitted_changes_are_told_by_names_as_they_are() {
        let dir = repo("odd-names");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/n"));
        let odd = ["预算.py", "a b.txt", "q\"t.txt", "new\nline.txt"].map(janus_base::testkit::system::odd);
        for name in &odd {
            std::fs::write(r.join(name), "one\ntwo\nthree\nfour\nfive\n").unwrap();
        }
        git(&r, &["add", "-A"]);
        git(&r, &["commit", "-q", "-m", "odd"]);
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        create(&r, &w, &base, "n").unwrap();
        std::fs::write(w.join("预算.py"), "one\ntwo\nthree\nfour\nFIVE\n").unwrap();
        std::fs::write(r.join("预算.py"), "ONE\ntwo\nthree\nfour\nfive\n").unwrap();
        let done = bring_back(&r, &w, &branch, &base, "n").unwrap();
        assert_eq!(file(&r, "预算.py").as_deref(), Some("ONE\ntwo\nthree\nfour\nFIVE\n"), "both edits");
        for name in &odd {
            std::fs::write(w.join(name), "one\ntwo\nthree\nfour\nagain\n").unwrap();
            std::fs::write(r.join(name), "one\ntwo\nthree\nfour\nmine\n").unwrap();
        }
        let err = bring_back(&r, &w, &branch, &done.result, "n").unwrap_err();
        let Some(Stop::Uncommitted { files, .. }) = err.downcast_ref::<Stop>() else { panic!("{err:#}") };
        assert_eq!(files.iter().map(String::as_str).collect::<BTreeSet<_>>(), odd.iter().map(String::as_str).collect());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Files whose whole path is longer than the 260 characters Windows programs take by themselves, and more
    /// so in a worktree in Janus home, are checked out, compared, brought back and removed like any other.
    #[test]
    fn long_paths_go_through_a_worktree() {
        let dir = repo("long");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/l"));
        let folder = ["很长的 文件夹".repeat(8), "b".repeat(90), "c".repeat(90)].join("/");
        let (old, new) = (format!("{folder}/旧.md"), format!("{folder}/新 的.md"));
        assert!(r.at(&old).written().chars().count() > 260);
        std::fs::create_dir_all(r.at(&folder)).unwrap();
        std::fs::write(r.at(&old), "one\n").unwrap();
        write(&r, &["add", "--", &old]).unwrap();
        write(&r, &["commit", "-q", "-m", "long"]).unwrap();
        let (base, branch) = (head(&r), current_branch(&r).unwrap());
        create(&r, &w, &base, "l").unwrap();
        assert_eq!(file(&w, &old).as_deref(), Some("one\n"));
        std::fs::write(w.at(&old), "two\n").unwrap();
        std::fs::write(w.at(&new), "new\n").unwrap();

        let tree = crate::run::tree::Tree::of(&w, Some(&w));
        let changed: Vec<String> = tree.changed(&base).iter().map(|p| p.as_str().to_string()).collect();
        assert_eq!(changed.iter().collect::<BTreeSet<_>>(), BTreeSet::from([&old, &new]));
        let diff = tree.diff(&base, &[]);
        assert!(diff.contains("-one\n+two\n") && diff.contains("+new\n"), "{diff}");
        let done = bring_back(&r, &w, &branch, &base, "l").unwrap();
        assert_eq!((file(&r, &old).as_deref(), file(&r, &new).as_deref()), (Some("two\n"), Some("new\n")));
        assert_eq!(remove(&r, &w, &dir.join("kept"), "l", &done.result).unwrap(), None, "nothing left behind");
        assert!(!w.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The fast-forward does not come about after the person's uncommitted changes were set aside
    /// (an untracked file the same as the result's cannot be moved away): they go back all the
    /// same, the file too, and nothing moved.
    #[test]
    fn uncommitted_changes_go_back_when_the_fast_forward_does_not_happen() {
        let dir = repo("set-aside-back");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/s"));
        std::fs::write(r.join("notes.txt"), "one\ntwo\nthree\nfour\nfive\n").unwrap();
        git(&r, &["add", "notes.txt"]);
        git(&r, &["commit", "-q", "-m", "notes"]);
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        create(&r, &w, &base, "s").unwrap();
        std::fs::write(w.join("notes.txt"), "one\ntwo\nthree\nfour\nFIVE by the run\n").unwrap();
        std::fs::create_dir_all(w.join("sub")).unwrap();
        std::fs::write(w.join("sub/same.txt"), "same\n").unwrap();
        std::fs::write(r.join("notes.txt"), "ONE by the person\ntwo\nthree\nfour\nfive\n").unwrap();
        std::fs::create_dir_all(r.join("sub")).unwrap();
        std::fs::write(r.join("sub/same.txt"), "same\n").unwrap();
        janus_base::testkit::system::set_writable(&r.join("sub"), false);

        let err = bring_back(&r, &w, &branch, &base, "s").unwrap_err();
        janus_base::testkit::system::set_writable(&r.join("sub"), true);
        assert!(format!("{err:#}").contains("没有合并到分支"), "{err:#}");
        assert_eq!(head(&r), base, "nothing moved");
        assert_eq!(file(&r, "notes.txt").as_deref(), Some("ONE by the person\ntwo\nthree\nfour\nfive\n"), "back");
        assert_eq!(file(&r, "sub/same.txt").as_deref(), Some("same\n"));
        assert!(read(&r, &["stash", "list"]).unwrap().trim().is_empty(), "nothing left in the stash list");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The person's uncommitted changes set aside for the fast-forward cannot go back (here a
    /// filter fails on writing the file the third time): the result is on the branch, and what
    /// the bringing back came to says where their changes are, still in the stash list.
    #[test]
    fn uncommitted_changes_that_cannot_go_back_are_named_with_the_result() {
        let dir = repo("set-aside-left");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/l"));
        std::fs::write(r.join("notes.txt"), "one\ntwo\nthree\nfour\nfive\n").unwrap();
        git(&r, &["add", "notes.txt"]);
        git(&r, &["commit", "-q", "-m", "notes"]);
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        create(&r, &w, &base, "l").unwrap();
        std::fs::write(w.join("notes.txt"), "one\ntwo\nthree\nfour\nFIVE by the run\n").unwrap();
        std::fs::write(r.join("notes.txt"), "ONE by the person\ntwo\nthree\nfour\nfive\n").unwrap();
        // Setting aside writes the file once, the fast-forward once more; putting back fails.
        let count = dir.join("smudged");
        let smudge = format!(
            "sh -c 'n=$(cat \"{0}\" 2>/dev/null || echo 0); n=$((n+1)); echo $n > \"{0}\"; [ $n -le 2 ] && cat'",
            count.display()
        );
        git(&r, &["config", "filter.twice.clean", "cat"]);
        git(&r, &["config", "filter.twice.smudge", &smudge]);
        git(&r, &["config", "filter.twice.required", "true"]);
        std::fs::write(r.join(".git/info/attributes"), "notes.txt filter=twice\n").unwrap();

        let done = bring_back(&r, &w, &branch, &base, "l").unwrap();
        assert!(done.brought);
        assert_eq!(head(&r), done.result, "the result is on the branch");
        let left = done.set_aside.expect("the changes did not go back");
        assert_eq!(read(&r, &["stash", "list", "--format=%H"]).unwrap().trim(), left.stash, "still in the stash list");
        let text = left.words(Lang::Zh);
        assert!(text.contains(&format!("git stash apply {}", short_sha(&left.stash))), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A result for a branch that is not there (the run's own, `janus/<run>`) makes it at the
    /// result, leaving the person's checkout as it is, and later results move it forward; a run
    /// that changed nothing makes none. A worktree that is gone fails instead of passing as
    /// "nothing new".
    #[test]
    fn a_branch_that_is_not_there_is_made_at_the_result() {
        let dir = repo("own-branch");
        let (r, w, idle) = (dir.join("repo"), dir.join("home/work/goals/x"), dir.join("home/work/goals/y"));
        git(&r, &["checkout", "-q", "--detach"]);
        let base = head(&r);
        create(&r, &w, &base, "x").unwrap();
        create(&r, &idle, &base, "y").unwrap();
        assert!(!bring_back(&r, &idle, "janus/y", &base, "y").unwrap().brought);
        assert!(read(&r, &["rev-parse", "--verify", "-q", "refs/heads/janus/y"]).is_none(), "nothing to put there");

        std::fs::write(w.join("x.txt"), "x\n").unwrap();
        let x = bring_back(&r, &w, "janus/x", &base, "x").unwrap();
        assert!(x.brought);
        assert_eq!(read(&r, &["rev-parse", "janus/x"]).unwrap().trim(), x.result);
        assert_eq!(head(&r), base, "the person's checkout did not move");
        assert!(current_branch(&r).is_none() && file(&r, "x.txt").is_none());
        std::fs::write(w.join("x.txt"), "x2\n").unwrap();
        let again = bring_back(&r, &w, "janus/x", &x.result, "x").unwrap();
        assert_eq!(read(&r, &["rev-parse", "janus/x^"]).unwrap().trim(), x.result, "moved forward");
        assert!(again.brought);

        drop_worktree(&r, &w).unwrap();
        let err = bring_back(&r, &w, "janus/x", &again.result, "x").unwrap_err().to_string();
        assert!(err.contains("不在了"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// When the changes cannot be saved as a patch (git's index is locked), deleting fails and the
    /// worktree with its files stays; once the lock is gone it goes, with the patch.
    #[test]
    fn deleting_keeps_the_worktree_when_its_changes_cannot_be_saved() {
        let dir = repo("locked");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/r4"));
        let base = head(&r);
        create(&r, &w, &base, "r4").unwrap();
        std::fs::write(w.join("only-here.txt"), "work\n").unwrap();
        let git_dir = PathBuf::from(read(&w, &["rev-parse", "--absolute-git-dir"]).unwrap().trim());
        std::fs::write(git_dir.join("index.lock"), "").unwrap();
        let kept = dir.join("home/data/deleted-runs");
        assert!(remove(&r, &w, &kept, "r4", "HEAD").is_err());
        assert!(w.join("only-here.txt").exists(), "the file is still there");
        std::fs::remove_file(git_dir.join("index.lock")).unwrap();
        let patch = remove(&r, &w, &kept, "r4", "HEAD").unwrap().unwrap();
        assert!(std::fs::read_to_string(patch).unwrap().contains("work"));
        assert!(!w.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Deleting keeps uncommitted changes as a patch; a run that changed nothing brings nothing.
    #[test]
    fn deleting_keeps_a_patch_and_nothing_changed_brings_nothing() {
        let dir = repo("nothing");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/r3"));
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        create(&r, &w, &base, "r3").unwrap();
        assert!(!bring_back(&r, &w, &branch, &base, "r3").unwrap().brought);
        assert_eq!(head(&r), base);
        std::fs::write(w.join("more.txt"), "unfinished\n").unwrap();
        let kept = remove(&r, &w, &dir.join("home/data/deleted-runs"), "r3", "HEAD").unwrap().unwrap();
        assert!(std::fs::read_to_string(kept).unwrap().contains("unfinished"));
        assert!(!w.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A worktree whose directory was removed by hand stays in the repository, locked: rebuilding
    /// it, deleting the run and making one at that path again all work, and only that entry goes.
    #[test]
    fn a_worktree_removed_by_hand_is_rebuilt_and_deleted_cleanly() {
        let dir = repo("by-hand");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/h"));
        let base = head(&r);
        create(&r, &w, &base, "h").unwrap();
        // One of the person's own worktrees, gone too but not Janus's to clean.
        let theirs = dir.join("theirs");
        git(&r, &["worktree", "add", "-q", "--detach", &theirs.written()]);
        std::fs::remove_dir_all(&theirs).unwrap();
        std::fs::remove_dir_all(&w).unwrap();
        assert!(ensure(&r, &w, &base, "h").unwrap(), "rebuilt although its entry was locked");
        assert_eq!(file(&w, "README.md").as_deref(), Some("tracked\n"));
        std::fs::remove_dir_all(&w).unwrap();
        assert_eq!(remove(&r, &w, &dir.join("kept"), "h", "HEAD").unwrap(), None);
        assert!(!registered(&r, &w), "its entry went with it");
        assert!(registered(&r, &theirs), "the person's stale worktree is theirs to prune");
        create(&r, &w, &base, "h").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A step after `git worktree add` that fails (an included file cannot be read) takes the
    /// worktree back: no directory, no entry.
    #[test]
    fn a_worktree_that_cannot_be_finished_is_taken_back() {
        let dir = repo("half");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/f"));
        janus_base::testkit::system::set_readable(&r.join(".env"), false);
        assert!(create(&r, &w, &head(&r), "f").is_err());
        assert!(!w.exists() && !registered(&r, &w));
        janus_base::testkit::system::set_readable(&r.join(".env"), true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Bringing back moves the branch only forward from where the run started: a branch the person
    /// reset (or rewrote) behind it stops it, so history they removed does not come back, until
    /// the run's own commits are put onto the branch as it is now.
    #[test]
    fn a_branch_rewritten_behind_the_run_takes_only_the_runs_commits_on_top() {
        let dir = repo("rewritten");
        let r = dir.join("repo");
        let first = head(&r);
        std::fs::write(r.join("b.txt"), "b\n").unwrap();
        git(&r, &["add", "b.txt"]);
        git(&r, &["commit", "-q", "-m", "b"]);
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        let w = dir.join("home/work/goals/rw");
        create(&r, &w, &base, "rw").unwrap();
        std::fs::write(w.join("run.txt"), "run\n").unwrap();
        git(&r, &["reset", "-q", "--hard", &first]);
        let err = bring_back(&r, &w, &branch, &base, "rw").unwrap_err();
        let Some(Stop::Rewritten { onto, since, .. }) = err.downcast_ref::<Stop>() else { panic!("{err}") };
        assert_eq!((onto, since), (&first, &base));
        assert_eq!(head(&r), first, "what the person removed stays removed");
        assert!(file(&r, "b.txt").is_none());
        // The lead puts the run's own commits onto the branch as it is now; then it goes back,
        // without what the person removed.
        git(&w, &["rebase", "-q", "--onto", &first, &base]);
        let done = bring_back(&r, &w, &branch, &base, "rw").unwrap();
        assert!(done.brought);
        assert_eq!(read(&r, &["rev-parse", "HEAD^"]).unwrap().trim(), first);
        assert!(file(&r, "run.txt").is_some() && file(&r, "b.txt").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file the result adds that the person's checkout has untracked, ignored ones included, is
    /// not overwritten: bringing back fails and names it.
    #[test]
    fn an_ignored_file_in_the_way_is_not_overwritten() {
        let dir = repo("ignored");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/i"));
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        create(&r, &w, &base, "i").unwrap();
        std::fs::write(w.join(".secret"), "from the run\n").unwrap();
        git(&w, &["add", "-f", ".secret"]);
        let err = bring_back(&r, &w, &branch, &base, "i").unwrap_err().to_string();
        assert!(err.contains(".secret") && err.contains("没纳入版本管理"), "{err}");
        assert_eq!(file(&r, ".secret").as_deref(), Some("no\n"));
        assert_eq!(head(&r), base);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The person brought the result over already: bringing back brings nothing, and records the commit
    /// that holds it, so the worktree comes back with it.
    #[test]
    fn a_result_already_on_the_branch_is_recorded() {
        let dir = repo("integrated");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/g"));
        let base = head(&r);
        let branch = current_branch(&r).unwrap();
        create(&r, &w, &base, "g").unwrap();
        std::fs::write(w.join("g.txt"), "g\n").unwrap();
        git(&w, &["add", "-A"]);
        git(&w, &["commit", "-q", "-m", "g"]);
        let result = head(&w);
        git(&r, &["merge", "-q", "--ff-only", &result]);
        assert_eq!(
            bring_back(&r, &w, &branch, &base, "g").unwrap(),
            BroughtBack { result: result.clone(), onto: result.clone(), brought: false, set_aside: None }
        );
        drop_worktree(&r, &w).unwrap();
        assert!(ensure(&r, &w, &result, "g").unwrap());
        assert_eq!(file(&w, "g.txt").as_deref(), Some("g\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The branch's other worktree was removed by hand (not pruned): the branch is checked out
    /// nowhere, so bringing the result back moves only it.
    #[test]
    fn a_branch_whose_checkout_is_gone_just_moves() {
        let dir = repo("stale");
        let r = dir.join("repo");
        let other = dir.join("other");
        git(&r, &["worktree", "add", "-q", "-b", "feat", &other.written()]);
        let base = head(&other);
        let w = dir.join("home/work/goals/s");
        create(&r, &w, &base, "s").unwrap();
        std::fs::write(w.join("s.txt"), "s\n").unwrap();
        std::fs::remove_dir_all(&other).unwrap();
        let got = bring_back(&r, &w, "feat", &base, "s").unwrap();
        assert!(got.brought);
        assert_eq!(read(&r, &["rev-parse", "feat"]).unwrap().trim(), got.result);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The repository moved or was deleted: git cannot read the worktree, so deleting the run moves
    /// its directory, with its files, under the kept folder.
    #[test]
    fn a_worktree_whose_repository_is_gone_is_kept_as_it_is() {
        let dir = repo("gone");
        let (r, w) = (dir.join("repo"), dir.join("home/work/goals/o"));
        create(&r, &w, &head(&r), "o").unwrap();
        std::fs::write(w.join("work.txt"), "work\n").unwrap();
        std::fs::rename(&r, dir.join("moved")).unwrap();
        let kept = remove(&r, &w, &dir.join("kept"), "o", "HEAD").unwrap().unwrap();
        assert_eq!(file(&kept, "work.txt").as_deref(), Some("work\n"));
        assert!(!w.exists());
        assert!(ensure(&r, &w, "HEAD", "o").unwrap_err().to_string().contains("不在了"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Names outside ASCII come along through `.worktreeinclude`, and a rename counts both names
    /// as changed.
    #[test]
    fn names_outside_ascii_and_renames_are_read_as_they_are() {
        let dir = repo("names");
        let r = dir.join("repo");
        std::fs::write(r.join(".gitignore"), ".env\nnode_modules/\n.secret\n配置.env\n").unwrap();
        std::fs::write(r.join(".worktreeinclude"), ".env\n配置.env\n").unwrap();
        git(&r, &["add", "-A"]);
        git(&r, &["commit", "-q", "-m", "names"]);
        std::fs::write(r.join("配置.env"), "k=v\n").unwrap();
        let w = dir.join("home/work/goals/n");
        let mut copied = create(&r, &w, &head(&r), "n").unwrap();
        copied.sort();
        assert_eq!(copied, vec![".env", "配置.env"]);
        git(&r, &["mv", "README.md", "说明.md"]);
        let mut changed = uncommitted(&r);
        changed.sort();
        assert_eq!(changed, vec!["README.md", "说明.md"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A new branch needs a name git takes that no branch has or stands in the way of; asking
    /// changes nothing.
    #[test]
    fn a_new_branch_is_refused_a_name_it_cannot_have() {
        use janus_base::lang::Lang;
        let dir = repo("new-branch");
        let r = dir.join("repo");
        git(&r, &["branch", "topic/one"]);
        git(&r, &["branch", "taken"]);
        for ok in ["janus/run-1", "支付页", "topic/two", "a.b_c"] {
            assert_eq!(check_new_branch(&r, ok), Ok(()), "{ok}");
        }
        for bad in ["", " ", "a b", "-x", "HEAD", "a..b", "/a", "a/", "x.lock", "a~1", "a:b", "@{-1}", "a\nb"] {
            assert_eq!(check_new_branch(&r, bad), Err(BranchRefused::Invalid(bad.into())), "{bad}");
        }
        assert_eq!(check_new_branch(&r, "taken"), Err(BranchRefused::Exists("taken".into())));
        assert_eq!(check_new_branch(&r, "Taken"), Err(BranchRefused::Exists("taken".into())), "one file on a Mac");
        let by = |name: &str, by: &str| Err(BranchRefused::InTheWay { name: name.into(), by: by.into() });
        assert_eq!(check_new_branch(&r, "topic"), by("topic", "topic/one"));
        assert_eq!(check_new_branch(&r, "taken/more"), by("taken/more", "taken"));
        assert!(BranchRefused::Exists("taken".into()).text(Lang::Zh).contains("已经有分支 taken"));
        assert_eq!(read(&r, &["branch", "--list", "janus/*"]).unwrap().trim(), "", "nothing was made");
        assert_eq!(look_at("janus/run-1"), "git switch janus/run-1");
        assert_eq!(look_at("it's&co"), r"git switch 'it'\''s&co'");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
