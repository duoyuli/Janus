//! Bringing what changed in the person's Git repository into the wiki (`remote` fetches it): a
//! fast-forward when only the repository moved, else a merge commit by `Author::Sync`. Where both
//! sides changed the same lines of a page, the code decides when it can: the person's side over
//! the steward's (the steward never changes what the person wrote). When both sides are the
//! steward's, or both the person's, the steward picks, in a wake of its own (`Job::Merge`), only
//! among the words already there: this side, that side, or both. A private page, or a steward
//! that cannot be asked, keeps both. So every line stays with whoever wrote it.

use super::page::{self, Lines};
use super::store::{Author, INDEX, Store, title};
use crate::app::App;
use crate::base::lang::{Lang, tr};
use crate::base::wire::wire_enum;
use crate::steward::store::activity::{ActivityData, WikiLog};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::collections::HashMap;

/// More pages than this taken out by the repository at once wait for the person to say so.
pub const REMOVES_ASK: usize = 3;
/// How many wakes may try to settle the same conflicts before both sides are kept.
pub const MERGE_TRIES: u32 = 2;
/// The line of a merge commit's message naming a page whose both sides were kept, for the person
/// to tidy (`kept_both`).
const BOTH_KEPT: &str = "Both-kept: ";

wire_enum! {
    /// What a place both sides changed keeps.
    pub enum Keep {
        /// This Mac's lines.
        Local = "local",
        /// The repository's.
        Remote = "remote",
        /// Both, this Mac's first.
        Both = "both",
    }
}

/// One place where both sides changed the same lines of a file: what it was, and each side's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub base: Vec<String>,
    pub local: Vec<String>,
    pub remote: Vec<String>,
}

/// A file git left with conflict markers (`merge.conflictStyle=diff3`): what both sides agree on,
/// and the places they do not.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Same(Vec<String>),
    Both(Hunk),
}

/// The parts of `text` as git marked them; none when it has no complete conflict.
fn parts(text: &str) -> Option<Vec<Part>> {
    let mut out = vec![];
    let mut same: Vec<String> = vec![];
    let mut hunk: Option<(u8, Hunk)> = None;
    let marker = |l: &str, m: &str| l == m || l.starts_with(&format!("{m} "));
    for l in text.split_inclusive('\n') {
        let bare = l.trim_end_matches(['\n', '\r']);
        match &mut hunk {
            None if marker(bare, "<<<<<<<") => {
                out.push(Part::Same(std::mem::take(&mut same)));
                hunk = Some((0, Hunk { base: vec![], local: vec![], remote: vec![] }));
            }
            None => same.push(l.to_string()),
            Some((at, h)) => match (*at, bare) {
                (0, b) if marker(b, "|||||||") => *at = 1,
                (0 | 1, "=======") => *at = 2,
                (2, b) if marker(b, ">>>>>>>") => {
                    out.push(Part::Both(h.clone()));
                    hunk = None;
                }
                (0, _) => h.local.push(l.to_string()),
                (1, _) => h.base.push(l.to_string()),
                _ => h.remote.push(l.to_string()),
            },
        }
    }
    if hunk.is_some() || !out.iter().any(|p| matches!(p, Part::Both(_))) {
        return None;
    }
    out.push(Part::Same(same));
    out.retain(|p| !matches!(p, Part::Same(s) if s.is_empty()));
    Some(out)
}

/// The places both sides changed, in order.
fn hunks(parts: &[Part]) -> Vec<Hunk> {
    parts
        .iter()
        .filter_map(|p| match p {
            Part::Both(h) => Some(h.clone()),
            Part::Same(_) => None,
        })
        .collect()
}

/// `parts` written out, the `n`th place keeping what `keep(n)` says. A line that does not end
/// the file ends with a newline, so two sides kept together never run into one line.
fn render(parts: &[Part], keep: impl Fn(usize) -> Keep) -> String {
    let mut out = String::new();
    let mut n = 0;
    let add = |lines: &[String], out: &mut String| {
        for l in lines {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(l);
        }
    };
    for p in parts {
        match p {
            Part::Same(lines) => add(lines, &mut out),
            Part::Both(h) => {
                match keep(n) {
                    Keep::Local => add(&h.local, &mut out),
                    Keep::Remote => add(&h.remote, &mut out),
                    Keep::Both => {
                        add(&h.local, &mut out);
                        add(&h.remote, &mut out);
                    }
                }
                n += 1;
            }
        }
    }
    out
}

/// A page both sides changed in the same places: who changed it on each side since they parted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageConflict {
    /// Its path without `.md`.
    pub page: String,
    pub private: bool,
    pub hunks: Vec<Hunk>,
    /// Whether the person's changes are among this Mac's, and among the repository's.
    pub local_person: bool,
    pub remote_person: bool,
}

impl PageConflict {
    /// The side the code takes without asking: the one only the person changed, against one only
    /// the steward did.
    fn decided(&self) -> Option<Keep> {
        match (self.local_person, self.remote_person) {
            (true, false) => Some(Keep::Local),
            (false, true) => Some(Keep::Remote),
            _ => None,
        }
    }
}

/// The steward's picks for the conflicts it was shown: for each page, a pick and why for each
/// place, in order.
#[derive(Clone, Debug, Default)]
pub struct Picks(pub HashMap<String, Vec<Option<(Keep, String)>>>);

/// What the steward is shown and picks in a merge wake.
#[derive(Clone, Debug)]
pub struct Merging {
    pub conflicts: Vec<PageConflict>,
    pub picks: Picks,
}

impl Merging {
    pub fn new(conflicts: Vec<PageConflict>) -> Merging {
        let picks = conflicts.iter().map(|c| (c.page.clone(), vec![None; c.hunks.len()])).collect();
        Merging { conflicts, picks: Picks(picks) }
    }

    /// The places not picked yet, as `「页」#n`.
    pub fn missing(&self) -> Vec<String> {
        let mut out = vec![];
        for c in &self.conflicts {
            for (i, p) in self.picks.0[&c.page].iter().enumerate() {
                if p.is_none() {
                    out.push(format!("「{}」#{}", c.page, i + 1));
                }
            }
        }
        out
    }

    /// Take the picks of `resolve_conflicts` (`[{page, n, keep, why}]`); a page or place it was
    /// not shown, or a pick without its reason, refuses the whole call.
    pub fn take(&mut self, args: &Value, l: Lang) -> Result<String> {
        let picks = args["picks"].as_array().context("picks 要是一个列表")?;
        let mut taken = self.picks.clone();
        for p in picks {
            let page = p["page"].as_str().unwrap_or_default().trim();
            let slots = taken.0.get_mut(page).with_context(|| format!("「{page}」不在要合并的页里"))?;
            let n = p["n"].as_u64().unwrap_or(0) as usize;
            let slot =
                n.checked_sub(1).and_then(|i| slots.get_mut(i)).with_context(|| format!("「{page}」没有第 {n} 处"))?;
            let keep =
                Keep::parse(p["keep"].as_str().unwrap_or_default()).context("keep 只能是 local、remote 或 both")?;
            let why = p["why"].as_str().unwrap_or_default().trim();
            if why.is_empty() {
                bail!("「{page}」第 {n} 处要写 why：为什么这样选");
            }
            *slot = Some((keep, crate::base::text::clip(why, 200)));
        }
        self.picks = taken;
        let missing = self.missing();
        Ok(match missing.is_empty() {
            true => tr!(l, "都定了。", "All decided."),
            false => tr!(l, "记下了。还差：{}", "Noted. Still to decide: {}", missing.join("、")),
        })
    }

    /// Whether every place has a pick.
    pub fn done(&self) -> bool {
        self.missing().is_empty()
    }
}

/// What bringing the repository's changes in came to.
#[derive(Debug)]
pub enum Merged {
    /// Nothing came in that this Mac does not have.
    Same,
    /// The person is writing a page now (`pending`): tried again later.
    Busy,
    /// Brought in.
    Done,
    /// The repository took out these pages, more than may go without the person.
    Removes(Vec<String>),
    /// The steward is to pick for these.
    Ask(Vec<PageConflict>),
}

/// The two sides of a merge: this Mac's commit, the repository's, and where they parted (none when
/// they never shared a commit).
#[derive(Clone, Copy)]
struct Sides<'a> {
    base: Option<&'a str>,
    head: &'a str,
    theirs: &'a str,
}

/// What bringing changes in goes by besides the commits: what the person and the steward said.
#[derive(Default)]
pub struct Answers<'a> {
    /// The person's word on the pages the repository took out: keep them (`true`) or let them go.
    pub removes: Option<bool>,
    /// The steward's picks, for the conflicts it was shown.
    pub picks: Option<&'a Merging>,
    /// Whether the steward may be asked at all; when not, both sides are kept.
    pub steward: bool,
}

impl App {
    /// Bring commit `theirs` (the repository's) into the wiki, under the wiki's lock. See the
    /// module's comment for who decides what.
    // @project-doc docs/domains/20261206-steward_wiki.md#remote
    pub(crate) fn merge_in(&self, store: &Store, theirs: &str, a: &Answers) -> Result<Merged> {
        let l = self.language();
        let dir = &store.dir;
        let is_ancestor =
            |a: &str, b: &str| crate::base::git::read(dir, &["merge-base", "--is-ancestor", a, b]).is_some();
        let head =
            crate::base::git::query_here(dir, &["rev-parse", "HEAD"]).context("Wiki 还没有提交")?.trim().to_string();
        if is_ancestor(theirs, &head) {
            return Ok(Merged::Same);
        }
        if !store.pending()?.is_empty() {
            return Ok(Merged::Busy);
        }
        let base = crate::base::git::read(dir, &["merge-base", &head, theirs]).map(|s| s.trim().to_string());
        let removed = self.removed_pages(store, base.as_deref(), &head, theirs);
        if removed.len() > REMOVES_ASK && a.removes.is_none() {
            return Ok(Merged::Removes(removed));
        }
        let keep_removed = a.removes == Some(true);
        if is_ancestor(&head, theirs) && !(keep_removed && !removed.is_empty()) {
            crate::base::git::write_as(
                dir,
                &["merge", "-q", "--ff-only", theirs],
                Author::Sync.commit_name(),
                Author::Sync.as_str(),
            )?;
            let changed = changed_pages(dir, &head, theirs);
            self.number_pages(store, &changed)?;
            let paths: Vec<String> = changed.iter().map(|p| format!("{p}.md")).collect();
            if !paths.is_empty() {
                let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
                store.commit(&paths, Author::Sync, &tr!(l, "给同步来的条目编号", "Number the items synced in"))?;
            }
            self.pages_went(store, &removed)?;
            return Ok(Merged::Done);
        }
        // The merge is made in a worktree of its own: the wiki's files (which the app, Obsidian
        // and the steward read meanwhile) never hold conflict marks, and only move to the merge
        // once it is whole.
        let at = self.cfg.layout.wiki_merge_tmp();
        let path = at.to_string_lossy().into_owned();
        let _ = std::fs::remove_dir_all(&at);
        crate::base::git::write(dir, &["worktree", "prune"])?;
        crate::base::git::write(dir, &["worktree", "add", "-q", "--detach", &path, &head])?;
        let work = Store { dir: at.clone(), lang: store.lang };
        let sides = Sides { base: base.as_deref(), head: &head, theirs };
        let made = self.merge_apart(&work, &sides, a, keep_removed, &removed);
        let _ = crate::base::git::write(dir, &["worktree", "remove", "-f", "-f", &path]);
        let _ = std::fs::remove_dir_all(&at);
        let _ = crate::base::git::write(dir, &["worktree", "prune"]);
        match made? {
            Err(ask) => Ok(Merged::Ask(ask)),
            Ok(merge) => {
                crate::base::git::write_as(
                    dir,
                    &["merge", "-q", "--ff-only", &merge],
                    Author::Sync.commit_name(),
                    Author::Sync.as_str(),
                )?;
                if !keep_removed {
                    self.pages_went(store, &removed)?;
                }
                Ok(Merged::Done)
            }
        }
    }

    /// Merge `theirs` in the worktree `work`: the merge commit made there, or the conflicts the
    /// steward is to pick for (nothing committed then).
    fn merge_apart(
        &self,
        work: &Store,
        sides: &Sides,
        a: &Answers,
        keep_removed: bool,
        removed: &[String],
    ) -> Result<std::result::Result<String, Vec<PageConflict>>> {
        let dir = &work.dir;
        let out = crate::base::git::command(dir)
            .args(crate::base::git::IN_HOME)
            .args(["-c", "core.hooksPath=/dev/null", "-c", "merge.conflictStyle=diff3", "-c", "core.quotepath=false"])
            .args(["merge", "-q", "--no-ff", "--no-commit", "--allow-unrelated-histories", sides.theirs])
            // Git asks who merges even before the commit: the sync, never the Mac's own settings
            // (there may be none).
            .envs([("GIT_AUTHOR_NAME", Author::Sync.commit_name()), ("GIT_COMMITTER_NAME", Author::Sync.commit_name())])
            .envs([("GIT_AUTHOR_EMAIL", Author::Sync.as_str()), ("GIT_COMMITTER_EMAIL", Author::Sync.as_str())])
            .output()
            .context("运行 git 失败")?;
        if crate::base::git::read(dir, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_none() {
            bail!("没能合并仓库里的改动：{}", crate::base::git::complaint(&out));
        }
        if let Some(ask) = self.settle(work, sides, a, keep_removed, removed)? {
            return Ok(Err(ask));
        }
        Ok(Ok(crate::base::git::query_here(dir, &["rev-parse", "HEAD"]).context("合并没有提交")?.trim().to_string()))
    }

    /// With git's merge under way in the worktree `store`: settle each file it could not, then
    /// commit the merge as `Author::Sync`. The conflicts the steward is to pick for, when there are any (nothing is
    /// committed then).
    fn settle(
        &self,
        store: &Store,
        sides: &Sides,
        a: &Answers,
        keep_removed: bool,
        removed: &[String],
    ) -> Result<Option<Vec<PageConflict>>> {
        let Sides { base, head, theirs } = *sides;
        let l = self.language();
        let dir = &store.dir;
        let unmerged =
            crate::base::git::output(dir, &["-c", "core.quotepath=false", "diff", "--name-only", "--diff-filter=U"]);
        let mut ask: Vec<PageConflict> = vec![];
        // What the log says of each page settled here: the steward's picks, or both kept.
        let mut picked: Vec<(String, String)> = vec![];
        let mut both: Vec<String> = vec![];
        for path in unmerged.lines().map(str::trim).filter(|p| !p.is_empty()) {
            let stages = crate::base::git::output(dir, &["ls-files", "-u", "--", path]);
            let has = |n: &str| stages.lines().any(|l| l.split_whitespace().nth(2) == Some(n));
            let name = path.strip_suffix(".md").filter(|n| page::valid_path(n) && !page::RESERVED.contains(n));
            if path == INDEX {
                // Written again from the pages before the commit.
            } else if !(has("2") && has("3")) {
                // Changed on one side, taken out on the other: what was changed stays.
                let side = if has("2") { "--ours" } else { "--theirs" };
                crate::base::git::write(dir, &["checkout", side, "--", path])?;
            } else {
                let text = std::fs::read_to_string(dir.join(path)).unwrap_or_default();
                match (parts(&text), name) {
                    (None, _) => {
                        crate::base::git::write(dir, &["checkout", "--ours", "--", path])?;
                    }
                    (Some(parts), None) => std::fs::write(dir.join(path), render(&parts, |_| Keep::Both))?,
                    (Some(parts), Some(name)) => {
                        let shown = |n: &str| {
                            crate::base::git::read(dir, &["show", &format!(":{n}:{path}")]).unwrap_or_default()
                        };
                        let c = PageConflict {
                            page: name.to_string(),
                            private: page::parse(&shown("2")).private || page::parse(&shown("3")).private,
                            hunks: hunks(&parts),
                            local_person: side_has_person(dir, base, head, path),
                            remote_person: side_has_person(dir, base, theirs, path),
                        };
                        let picks = a.picks.filter(|m| m.conflicts.contains(&c)).map(|m| &m.picks.0[name]);
                        let keep: Vec<Keep> = match (c.decided(), picks) {
                            _ if c.private || !a.steward => {
                                both.push(name.to_string());
                                vec![Keep::Both; c.hunks.len()]
                            }
                            (Some(k), _) => vec![k; c.hunks.len()],
                            (None, Some(picks)) if picks.iter().all(Option::is_some) => {
                                let why: Vec<String> = picks
                                    .iter()
                                    .flatten()
                                    .enumerate()
                                    .map(|(i, (k, why))| {
                                        tr!(l, "第 {} 处{}（{why}）", "place {}: {} ({why})", i + 1, keep_label(*k, l))
                                    })
                                    .collect();
                                picked.push((name.to_string(), why.join("；")));
                                picks.iter().flatten().map(|(k, _)| *k).collect()
                            }
                            (None, _) => {
                                ask.push(c);
                                continue;
                            }
                        };
                        std::fs::write(dir.join(path), render(&parts, |n| keep[n]))?;
                    }
                }
            }
            crate::base::git::write(dir, &["add", "--", path])?;
        }
        if !ask.is_empty() {
            return Ok(Some(ask));
        }
        if keep_removed && !removed.is_empty() {
            let mut back = vec!["checkout", head, "--"];
            let paths: Vec<String> = removed.iter().map(|p| format!("{p}.md")).collect();
            back.extend(paths.iter().map(String::as_str));
            crate::base::git::write(dir, &back)?;
        }
        let changed = changed_pages(dir, head, "MERGE_HEAD");
        self.number_pages(store, &changed)?;
        store.refresh_index()?;
        crate::base::git::write(dir, &["add", "-A"])?;
        let mut message = tr!(l, "合并了仓库里的改动", "Brought in the repository's changes");
        if !both.is_empty() {
            message.push('\n');
            for p in &both {
                message.push_str(&format!("\n{BOTH_KEPT}{p}"));
            }
        }
        crate::base::git::write_as(
            dir,
            &["commit", "-q", "-m", &message],
            Author::Sync.commit_name(),
            Author::Sync.as_str(),
        )?;
        let sha = crate::base::git::read(dir, &["rev-parse", "HEAD"]).unwrap_or_default().trim().to_string();
        for (page, why) in picked {
            let line = tr!(l, "合并了和仓库里的冲突：{why}", "Merged the conflict with the repository: {why}");
            let change = WikiLog { page, commit: sha.clone(), author: Author::Steward, line };
            crate::steward::agent::tools::log_by(self, ActivityData::Wiki(change), None)?;
        }
        for page in both {
            let line = tr!(
                l,
                "这一页在两边都改了，两边的内容都留着了，请你自己合并",
                "Both sides changed this page; both are kept for you to tidy"
            );
            let change = WikiLog { page, commit: sha.clone(), author: Author::Sync, line };
            crate::steward::agent::tools::log_by(self, ActivityData::Wiki(change), None)?;
        }
        Ok(None)
    }

    /// The pages `theirs` took out since the sides parted (all of `head`'s that it lacks when they
    /// never shared a commit) that this Mac still has.
    fn removed_pages(&self, store: &Store, base: Option<&str>, head: &str, theirs: &str) -> Vec<String> {
        let gone = match base {
            Some(base) => crate::base::git::output(
                &store.dir,
                &["-c", "core.quotepath=false", "diff", "--no-renames", "--name-only", "--diff-filter=D", base, theirs],
            ),
            None => String::new(),
        };
        gone.lines()
            .filter_map(|p| p.trim().strip_suffix(".md"))
            .filter(|n| page::valid_path(n) && !page::RESERVED.contains(n))
            .filter(|n| crate::base::git::read(&store.dir, &["cat-file", "-e", &format!("{head}:{n}.md")]).is_some())
            .map(str::to_string)
            .collect()
    }

    /// Give the items of `pages` that have no id, or one another item has, ids of their own.
    fn number_pages(&self, store: &Store, pages: &[String]) -> Result<()> {
        for name in pages {
            if let Some(p) = store.read(name)? {
                let mut lines = Lines::of(&p.text);
                if lines.number_bullets(store.next_id(name, &p.parsed)) {
                    store.write(name, &lines.text())?;
                }
            }
        }
        Ok(())
    }

    /// Pages that went: what named them is let go.
    fn pages_went(&self, store: &Store, pages: &[String]) -> Result<()> {
        for p in pages {
            if store.read(p)?.is_none() {
                self.wiki_page_gone(store, p)?;
            }
        }
        Ok(())
    }

    /// The pages whose both sides a merge kept for the person to tidy, and that nothing changed
    /// since: the latest commit of each is that merge.
    pub(crate) fn kept_both(&self, store: &Store) -> Vec<String> {
        let out = crate::base::git::output(
            &store.dir,
            &[
                "log",
                "--first-parent",
                "--merges",
                "-n20",
                &format!("--author={}", Author::Sync.as_str()),
                "--format=%x1e%H%n%b",
            ],
        );
        let latest = store.latest_commits();
        let mut pages = vec![];
        for block in out.split('\u{1e}') {
            let mut lines = block.lines();
            let Some(sha) = lines.next().map(str::trim).filter(|s| !s.is_empty()) else { continue };
            for p in lines.filter_map(|l| l.trim().strip_prefix(BOTH_KEPT)) {
                if latest.get(p).map(String::as_str) == Some(sha) && !pages.iter().any(|x| x == p) {
                    pages.push(p.to_string());
                }
            }
        }
        pages
    }

    /// What the steward is shown in a merge wake: each page's places, numbered, with what it was
    /// and each side.
    pub(crate) fn conflicts_text(&self, m: &Merging, l: Lang) -> String {
        let block = |tag: &str, lines: &[String]| format!("<{tag}>\n{}</{tag}>", lines.concat());
        let mut out = String::new();
        for c in &m.conflicts {
            out.push_str(&tr!(l, "\n\n「{}」（{}）", "\n\n{} ({})", title(&c.page), c.page));
            for (i, h) in c.hunks.iter().enumerate() {
                out.push_str(&format!(
                    "\n<conflict page=\"{}\" n=\"{}\">\n{}\n{}\n{}\n</conflict>",
                    c.page,
                    i + 1,
                    block("base", &h.base),
                    block("local", &h.local),
                    block("remote", &h.remote)
                ));
            }
        }
        out
    }
}

/// The tool of a merge wake, as the model reads it.
pub(in crate::steward) fn definitions(l: Lang) -> Vec<Value> {
    vec![crate::steward::agent::tools::tool(
        crate::steward::agent::tools::Tool::ResolveConflicts,
        tr!(
            l,
            "给要合并的冲突选边：picks 里每一项写页（page，和提示里的一样）、第几处（n，从 1 开始）、选哪边（keep：local 本机的、remote 仓库里的、both 两边都留）和为什么（why）。可以分几次给，每一处都要选。",
            "Pick a side for the conflicts to merge: each of `picks` names the page (`page`, as the prompt has it), which place (`n`, from 1), the side (`keep`: local for this Mac's, remote for the repository's, both for both) and why (`why`). You may give them over several calls; every place needs one."
        ),
        serde_json::json!({ "picks": { "type": "array", "items": { "type": "object", "properties": {
            "page": { "type": "string" },
            "n": { "type": "integer", "minimum": 1 },
            "keep": { "type": "string", "enum": ["local", "remote", "both"] },
            "why": { "type": "string" },
        }, "required": ["page", "n", "keep", "why"] } } }),
        &["picks"],
    )]
}

/// What a pick is called in the log.
fn keep_label(k: Keep, l: Lang) -> String {
    match k {
        Keep::Local => tr!(l, "用本机的", "this Mac's"),
        Keep::Remote => tr!(l, "用仓库里的", "the repository's"),
        Keep::Both => tr!(l, "两边都留", "both"),
    }
}

/// Whether any commit on one side since the sides parted (`base`; all of the side's when they
/// never shared one) that changed `path` is the person's: not the steward's. A merge's own lines
/// are left out; what it brought in is counted on its side.
fn side_has_person(dir: &std::path::Path, base: Option<&str>, side: &str, path: &str) -> bool {
    let range = match base {
        Some(base) => format!("{base}..{side}"),
        None => side.to_string(),
    };
    crate::base::git::output(dir, &["log", "--no-merges", "--format=%ae", &range, "--", path])
        .lines()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .any(|m| Author::parse(m).is_none_or(Author::persons))
}

/// The pages that differ between `from` and `to`.
fn changed_pages(dir: &std::path::Path, from: &str, to: &str) -> Vec<String> {
    crate::base::git::output(dir, &["-c", "core.quotepath=false", "diff", "--no-renames", "--name-only", from, to])
        .lines()
        .filter_map(|p| p.trim().strip_suffix(".md"))
        .filter(|n| page::valid_path(n) && !page::RESERVED.contains(n))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflict_markers_read_into_parts_and_back() {
        let text = "# 张三\n<<<<<<< HEAD\n- 本机 ^i1\n||||||| base\n- 原来 ^i1\n=======\n- 仓库 ^i1\n>>>>>>> sync/main\n尾巴\n";
        let p = parts(text).unwrap();
        assert_eq!(hunks(&p).len(), 1);
        assert_eq!(render(&p, |_| Keep::Local), "# 张三\n- 本机 ^i1\n尾巴\n");
        assert_eq!(render(&p, |_| Keep::Remote), "# 张三\n- 仓库 ^i1\n尾巴\n");
        assert_eq!(render(&p, |_| Keep::Both), "# 张三\n- 本机 ^i1\n- 仓库 ^i1\n尾巴\n");
        assert!(parts("no markers\n").is_none());
        assert!(parts("<<<<<<< HEAD\nhalf\n").is_none(), "an unfinished conflict is not read");
    }

    #[test]
    fn a_side_without_its_last_newline_does_not_run_into_the_next() {
        let text = "<<<<<<< HEAD\na\n=======\nb\n>>>>>>> x\n";
        let mut p = parts(text).unwrap();
        if let Part::Both(h) = &mut p[0] {
            h.local = vec!["a".into()];
        }
        assert_eq!(render(&p, |_| Keep::Both), "a\nb\n");
    }

    #[test]
    fn picks_need_every_place_and_a_reason() {
        let c = PageConflict {
            page: "人/张三".into(),
            private: false,
            hunks: vec![Hunk { base: vec![], local: vec!["a\n".into()], remote: vec!["b\n".into()] }; 2],
            local_person: false,
            remote_person: false,
        };
        let mut m = Merging::new(vec![c]);
        let l = Lang::Zh;
        assert!(m.take(&serde_json::json!({"picks": [{"page": "人/张三", "n": 1, "keep": "local"}]}), l).is_err());
        assert!(
            m.take(&serde_json::json!({"picks": [{"page": "人/李四", "n": 1, "keep": "local", "why": "x"}]}), l)
                .is_err()
        );
        assert!(
            m.take(&serde_json::json!({"picks": [{"page": "人/张三", "n": 3, "keep": "local", "why": "x"}]}), l)
                .is_err()
        );
        let said = m
            .take(&serde_json::json!({"picks": [{"page": "人/张三", "n": 1, "keep": "both", "why": "都对"}]}), l)
            .unwrap();
        assert!(said.contains("「人/张三」#2") && !m.done(), "{said}");
        m.take(&serde_json::json!({"picks": [{"page": "人/张三", "n": 2, "keep": "remote", "why": "新的"}]}), l)
            .unwrap();
        assert!(m.done());
    }
}
