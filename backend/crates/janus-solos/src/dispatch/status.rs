//! How the work handed out stands (`status`), and what a merge is decided by: read off the records' own logs
//! and git as it is asked, and kept nowhere else. A Loop's wake lists it the same way (`project_work`).

use super::Hands;
use super::ends::{End, READ, end_of};
use super::work::named;
use crate::Solos;
use crate::solo::Solo;
use crate::solo::copy::ChatCopy;
use anyhow::{Result, bail};
use janus_base::lang::Lang;
use janus_base::text::{clip, one_line, short_sha};
use janus_base::tr;
use janus_kernel::records::{RecordOrigin, RecordRow, RecordsDb};
use janus_library::loops::LoopDef;
use janus_model::chat::ChatChanges;
use janus_model::dispatch::{HandedWhy, WorkStopped};
use janus_model::json::list;
use janus_model::pending::{LoggedPause, PendingKind};
use janus_model::quote::{quoted, quoted_note};
use janus_model::record::events::EventKind;
use janus_model::record::status::RecordStatus;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::run::issues::Issue;
use janus_model::run::status::MergeState;
use janus_model::run::unfinished::NotDone;
use janus_model::tools::common::StatusArgs;
use janus_model::worktrees::{self, Checkout};
use janus_session::{RecordSnapshot, row_title};
use serde::Deserialize;

/// How much of a piece of work's own words whoever handed it out is told.
pub(super) const SAID_SHOWN: usize = 6000;

/// How much of them the list of all work says.
const SAID_LISTED: usize = 200;

/// How many of a copy's files are named.
const FILES_NAMED: usize = 100;

/// Of the work in a project, how much of the latest is looked at, and how many pieces that are over are
/// listed beside all that are not.
const LOOKED_AT: usize = 200;
const OVER_LISTED: usize = 20;

/// Where a piece of dispatched work stands.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum WorkState {
    Queued,
    Working,
    /// It asked the person something and goes on once they answered.
    WaitsForUser,
    /// Its Agent is out of quota, and the person says how it goes on.
    OutOfQuota,
    Done,
    Stopped,
    Failed,
}

impl WorkState {
    /// Whether it may still change files without being told anything more.
    pub(super) fn goes_on(self) -> bool {
        matches!(self, WorkState::Queued | WorkState::Working | WorkState::WaitsForUser | WorkState::OutOfQuota)
    }
}

impl Solos {
    /// `status`: all the work there is to see, or one piece (`id`) with what it came to and what was said in
    /// it, or one entry of that in full.
    pub(super) fn work_status(&self, solo: &Solo, by: &Hands, args: StatusArgs) -> Result<String> {
        let l = by.lang;
        let id = args.id.as_deref().map(str::trim).filter(|id| !id.is_empty());
        let mut told = match (id, args.entry) {
            (None, Some(_)) => bail!(l.pick("entry 要和 id 一起写", "entry goes with id")),
            (Some(id), Some(n)) => return self.conversations.said(&self.work_of(by, id)?, Some(n), l),
            (Some(id), None) => self.one_piece(by, id)?,
            (None, None) => {
                let work = self.project_work(by)?;
                let work = if work.is_empty() {
                    l.pick("还没有派出过活。", "No work was handed out yet.").into()
                } else {
                    work
                };
                let roster = self.library.roster(l);
                tr!(l, "{work}\n\n可以派给：\n{roster}", "{work}\n\nWho work can go to:\n{roster}")
            }
        };
        if let Some(other) = self.folder_busy(solo) {
            told.push_str(&tr!(
                l,
                "\n\n「{other}」正在直接改用户的文件夹：等它结束再合并。",
                "\n\n“{other}” is changing the user's folder itself: wait for it to end before you merge."
            ));
        }
        Ok(told)
    }

    /// The work of the project `by` can see, a line or two each, the newest first: all of what is not over,
    /// and the latest of the rest. Empty when there is none.
    pub(crate) fn project_work(&self, by: &Hands) -> Result<String> {
        let l = by.lang;
        let mut rows = match &by.of_loop {
            Some(id) => self.k.db.dispatched_by(id, 0, LOOKED_AT)?,
            None => self.k.db.dispatched_by_chat(&by.place)?,
        };
        let others = self.k.db.handed_out_in(&by.project, LOOKED_AT)?;
        rows.extend(others.into_iter().filter(|row| self.others_work(by, row)));
        rows.sort_by(|a, b| (b.created_at, &b.id).cmp(&(a.created_at, &a.id)));
        let (mut lines, mut over) = (vec![], 0);
        for row in &rows {
            if !self.state_of(row, l)?.goes_on() {
                over += 1;
                if over > OVER_LISTED {
                    continue;
                }
            }
            lines.push(self.work_line(by, row)?);
        }
        if over > OVER_LISTED {
            let more = over - OVER_LISTED;
            lines.push(tr!(l, "（更早结束的 {more} 件没有列）", "({more} that ended earlier are not listed)"));
        }
        Ok(lines.join("\n"))
    }

    /// Whether `by`, who did not hand `row` out, still sees how it stands: what the person had their steward
    /// hand out in the project directly, and for a Loop, which wakes with nobody there to ask, all that
    /// anyone did.
    pub(super) fn others_work(&self, by: &Hands, row: &RecordRow) -> bool {
        let here = row.snapshot["project"]["id"] == by.project.as_str() && !row.dispatches() && !by.handed_out(row);
        here && matches!(row.kind, RecordKind::Goal | RecordKind::Solo(SoloKind::Chat))
            && match row.origin {
                RecordOrigin::Steward { .. } => true,
                RecordOrigin::Loop { .. } | RecordOrigin::Chat { .. } => by.of_loop.is_some(),
                RecordOrigin::User => false,
            }
    }

    /// `row` as a list says it: what it is called, who does it, who else handed it out, how it stands and what
    /// it said last.
    fn work_line(&self, by: &Hands, row: &RecordRow) -> Result<String> {
        let l = by.lang;
        let who = self.library.who_does(row, l)?;
        let who = match row.kind {
            RecordKind::Goal => tr!(l, "团队「{who}」", "the team “{who}”"),
            RecordKind::Solo(_) => who,
        };
        let from = match &row.origin {
            _ if by.handed_out(row) => String::new(),
            RecordOrigin::Steward { .. } => l.pick("管家派的，只能看；", "from the steward, only to look at; ").into(),
            RecordOrigin::Loop { loop_id, .. } => {
                let title = self.k.db.get::<LoopDef>(loop_id)?.map(|def| def.title()).unwrap_or_default();
                tr!(l, "值班「{title}」派的，只能看；", "from the Loop “{title}”, only to look at; ")
            }
            RecordOrigin::Chat { .. } | RecordOrigin::User => {
                l.pick("接口人派的，只能看；", "from the liaison, only to look at; ").into()
            }
        };
        let (title, id, stands) = (one_line(&row_title(row, l), 80), &row.id, self.stands(by, row)?);
        let mut line =
            tr!(l, "- 「{title}」（{id}，{who}）：{from}{stands}", "- “{title}” ({id}, {who}): {from}{stands}");
        if let Some(left) = self.left_of(row)?.filter(|left| left.files > 0) {
            let n = left.files;
            line.push_str(&tr!(l, "；{n} 个文件不在用户的分支上", "; files not on the user's branch: {n}"));
        }
        let said = self.end_of_work(row, l)?.map(|end| one_line(&end.said, SAID_LISTED)).filter(|s| !s.is_empty());
        if let Some(said) = said {
            line.push_str(&format!("\n  {}", quoted(&said)));
        }
        Ok(line)
    }

    /// How `row` stands, in words.
    fn stands(&self, by: &Hands, row: &RecordRow) -> Result<String> {
        let l = by.lang;
        let mut said = match self.state_of(row, l)? {
            WorkState::Queued => l.pick("排队中", "queued").to_string(),
            WorkState::Working => l.pick("在做", "at work").into(),
            WorkState::WaitsForUser => {
                let asks = self.asks_of_work(row, l).join(l.pick("；", "; "));
                tr!(
                    l,
                    "在等用户处理（{asks}），之后自己接着做，不要因此再派",
                    "waits for the user ({asks}) and goes on by itself then, so do not hand it out again"
                )
            }
            WorkState::OutOfQuota => l
                .pick(
                    "Agent 的额度用完了，等用户决定怎么接着做，不要因此再派",
                    "its Agent is out of quota and it waits for the user to say how it goes on, so do not hand it out again",
                )
                .into(),
            WorkState::Done => l.pick("做完了", "done").into(),
            WorkState::Failed => l.pick("中断了", "broke off").into(),
            WorkState::Stopped if self.stopped_by_dispatcher(row)? => {
                l.pick("派它的一方停掉的", "stopped by whoever handed it out").into()
            }
            WorkState::Stopped => l
                .pick(
                    "用户停掉的，用户没让你接着做就不要再派",
                    "stopped by the user: do not hand it out again unless they ask",
                )
                .into(),
        };
        let more = [self.paused_words(row, l), self.not_merged(row, l)?];
        for more in more.into_iter().flatten() {
            said.push_str(&format!("{}{more}", l.pick("；", "; ")));
        }
        if self.k.db.taken_over(&row.id)? {
            said.push_str(l.pick(
                "；用户自己接手了，结果不会送来，没让你管就不要动它",
                "; the user took it over: what comes of it is not sent to you, and it is theirs unless they ask",
            ));
        }
        Ok(said)
    }

    /// Piece `id` alone.
    fn one_piece(&self, by: &Hands, id: &str) -> Result<String> {
        let l = by.lang;
        let row = match self.k.db.record(id)?.filter(|row| self.others_work(by, row)) {
            Some(row) => return self.work_line(by, &row),
            None => self.work_of(by, id)?,
        };
        let mut told = format!("{}{}{}", named(&row, l), l.pick("：", ": "), self.stands(by, &row)?);
        let end = self.end_of_work(&row, l)?;
        if let Some(said) = end.map(|end| end.said).filter(|said| !said.trim().is_empty()) {
            let said = quoted(&clip(said.trim(), SAID_SHOWN));
            told.push_str(&tr!(
                l,
                "\n\n它的回复（{note}）：\n{said}",
                "\n\nIts reply ({note})\n{said}",
                note = quoted_note(l)
            ));
        }
        let checks = match row.kind {
            RecordKind::Goal => self.team_work(&row, l)?,
            RecordKind::Solo(_) => self.copy_of_work(&row, l)?,
        };
        if !checks.is_empty() {
            told.push_str(&format!("\n\n{checks}"));
        }
        let talk = self.conversations.said(&row, None, l)?;
        Ok(tr!(l, "{told}\n\n对话：\n{talk}", "{told}\n\nThe conversation:\n{talk}"))
    }

    /// Where a team's run is: each subtask, and what its last delivery left open.
    fn team_work(&self, row: &RecordRow, l: Lang) -> Result<String> {
        let mut out = vec![];
        if let Some(glance) = self.views.goal_glance(&row.id, l)?.filter(|g| !g.subtasks.is_empty()) {
            out.push(l.pick("子任务：", "Its subtasks:").to_string());
            out.extend(glance.subtasks.iter().map(|s| {
                let (title, who, state) = (one_line(&s.title, 80), &s.who, &s.state);
                tr!(l, "- 「{title}」（{who}）：{state}", "- “{title}” ({who}): {state}")
            }));
        }
        out.extend(self.left_open(row, l)?);
        Ok(out.join("\n"))
    }

    /// What the last delivery of goal run `row` left open, a line each after what that means.
    pub(super) fn left_open(&self, row: &RecordRow, l: Lang) -> Result<Vec<String>> {
        let delivery = self.k.db.last_delivery(&row.id)?.and_then(|e| e.data).unwrap_or_default();
        let issues = list(&delivery["issues"]);
        let issues = issues.iter().filter_map(|i| Issue::deserialize(i).ok()).filter(|i| !i.known_gap());
        let not_done = NotDone::of(&delivery).into_iter().filter(NotDone::holds).map(|n| format!("- {}", n.words(l)));
        let mut open: Vec<String> =
            issues.map(|i| format!("- {} {}", i.id, one_line(&i.what, 200))).chain(not_done).collect();
        if !open.is_empty() {
            let what = l.pick(
                "还没解决的，要不要就这样合并由用户在那个任务里说，不归你定：",
                "Still open; whether to merge it as it is the user says in that run, not you:",
            );
            open.insert(0, what.into());
        }
        Ok(open)
    }

    /// Where the result of delivered goal run `row` is, when it is not on the project's branch.
    fn not_merged(&self, row: &RecordRow, l: Lang) -> Result<Option<String>> {
        if row.kind != RecordKind::Goal || row.status != RecordStatus::Delivered {
            return Ok(None);
        }
        let delivery = self.k.db.last_delivery(&row.id)?.and_then(|e| e.data).unwrap_or_default();
        let said = match MergeState::of_delivery(&delivery) {
            Some(MergeState::Held) => l.pick(
                "它有没做完的部分，结果没有合并，用户在那个任务里要求了才合并，不要因此再派",
                "it left work unfinished, so its result is not merged until the user asks for it in that run; no reason to hand it out again",
            ),
            Some(MergeState::Resolving | MergeState::Conflict | MergeState::Blocked) => l.pick(
                "结果还没合并进去，等它的负责人或用户处理，不要因此再派",
                "its result is not merged yet; its lead or the user deals with that, so do not hand it out again",
            ),
            Some(MergeState::Waiting) => l.pick(
                "另一个任务正在直接改用户的文件夹，它的结果等那个结束后自动合并，不要因此再派",
                "another run is changing the user's folder itself, and its result is merged by itself once that one is over; do not hand it out again",
            ),
            Some(MergeState::Merged | MergeState::Nothing | MergeState::InPlace) | None => return Ok(None),
        };
        Ok(Some(said.into()))
    }

    /// Who paused goal run `row`, which goes on once the person says so.
    fn paused_words(&self, row: &RecordRow, l: Lang) -> Option<String> {
        let said = match janus_base::config::logged(self.views.pause(&row.id), "reading why a run is paused").flatten()
        {
            Some(LoggedPause::Janus(_)) => l.pick(
                "Janus 暂停了它，等用户处理，不要因此再派",
                "Janus paused it, and it waits for the user; do not hand it out again because of that",
            ),
            _ if self.runs.paused(&row.id) => {
                l.pick("用户暂停了它，等用户继续", "the user paused it, and it waits for them")
            }
            _ => return None,
        };
        Some(said.into())
    }

    /// What the copy one Agent works in holds, for whoever checks and merges it; empty for work done elsewhere.
    pub(super) fn copy_of_work(&self, row: &RecordRow, l: Lang) -> Result<String> {
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let Some(copy) = ChatCopy::of(&snapshot).filter(|_| row.kind != RecordKind::Goal) else {
            return Ok(String::new());
        };
        let root = self.copy_root(&row.id);
        let tip = copy.tip();
        let left = self.left_in(&row.id, &copy, &tip).unwrap_or_default();
        let commit = worktrees::head_of(&root).unwrap_or_default();
        let mut out = vec![tr!(l, "它的副本：{}", "Its copy: {}", root.display())];
        let on_top = worktrees::is_ancestor(&root, &tip, &commit);
        let there = match &copy.snap.branch {
            Some(b) => tr!(l, "派活时记下的分支 {b}", "the branch noted when it was handed out, {b}"),
            None => l.pick("用户文件夹里检出的提交", "the commit checked out in the user's folder").to_string(),
        };
        let stands = match on_top {
            true => l.pick(
                "在它的最新提交之上，可以用 --ff-only 合并",
                "on top of its latest commit, so --ff-only can merge it",
            ),
            false => l.pick(
                "不在它的最新提交之上：要合并，先发回去让它跟上",
                "not on top of its latest commit: before a merge, send it back to catch up",
            ),
        };
        out.push(tr!(
            l,
            "要核对的提交：{commit}。合进的是{there}：{stands}。",
            "The commit to check: {commit}. It goes into {there}: {stands}."
        ));
        let now = Checkout::of(&copy.snap.repo)?.and_then(|c| c.branch);
        if copy.snap.branch.is_some() && now != copy.snap.branch {
            let now = now.unwrap_or_else(|| l.pick("没有分支的提交", "no branch").into());
            out.push(tr!(
                l,
                "用户的文件夹现在检出的是 {now}，不是那个分支：不要合，也不要替他切换。",
                "The user's folder has {now} checked out now, not that branch: do not merge, and do not switch it for them."
            ));
        }
        if !worktrees::uncommitted(&root).is_empty() {
            out.push(l.pick("副本里还有没提交的改动。", "The copy still has changes not committed.").into());
        }
        out.push(match &left.own[..] {
            [] => l.pick("没有要合并的改动。", "There is nothing to merge.").into(),
            files => {
                let n = files.len();
                let mut names = files[..n.min(FILES_NAMED)].join(l.list_sep());
                if n > FILES_NAMED {
                    names.push_str(l.pick("……", " …"));
                }
                tr!(l, "它改了 {n} 个文件：{names}", "Files it changed ({n}): {names}")
            }
        });
        if let Some(offered) = &copy.snap.offered {
            let (c, files) = (short_sha(&offered.commit), offered.files.join(l.list_sep()));
            out.push(match copy.brought_in(&root) {
                true => tr!(
                    l,
                    "用户原来没提交的 {files} 也在里面，是单独的提交 {c}：合并时告诉用户。它们挡住合并时，和 {c} 里一模一样的可以换成提交里的版本再合，不一样的不要动。",
                    "What the user had not committed ({files}) is in it too, first set apart as commit {c}: tell them when you merge. When those files stand in the way, one exactly as it is in {c} may be replaced with the committed version; leave any other alone."
                ),
                false => tr!(
                    l,
                    "派活时用户还没提交的 {files} 没有带进来。",
                    "What the user had not committed then ({files}) was not brought in."
                ),
            });
        }
        Ok(out.join("\n"))
    }

    /// What else changes the folder of the repository itself now, by its title.
    fn folder_busy(&self, solo: &Solo) -> Option<String> {
        let id = &solo.hub.id;
        let folder = match self.loop_of(id) {
            Some(def) => self.library.project(&def.project).ok()?.path.into(),
            None => solo.hub.workdir.clone(),
        };
        let top = Checkout::of(&folder).ok().flatten()?.top;
        self.runs.run_in_folder(&top).or_else(|| self.chat_there(&top, id))
    }

    /// How `row` ended, when it did, and what it said.
    pub(super) fn end_of_work(&self, row: &RecordRow, l: Lang) -> Result<Option<End>> {
        let events = self.k.db.events_of_kinds(&row.id, &READ)?;
        Ok(end_of(&events, row.kind, l))
    }

    /// Whether whoever handed `row` out stopped it last, not the person.
    fn stopped_by_dispatcher(&self, row: &RecordRow) -> Result<bool> {
        let place = match row.origin.loop_id() {
            Some(id) => self.k.db.get::<LoopDef>(id)?.map(|def| def.solo),
            None => row.origin.chat_id().map(str::to_owned),
        };
        let Some(place) = place else { return Ok(false) };
        let events = self.k.db.events_of_kinds(&row.id, &READ)?;
        let asked = super::ends::last_told(&events).map_or(0, |i| events[i].seq);
        let stops = self.k.db.events_of_kinds(&place, &[EventKind::WorkStopped])?;
        let mut stops = stops.into_iter().filter_map(|e| WorkStopped::deserialize(e.data?).ok());
        Ok(stops.any(|s| s.id == row.id && s.until >= asked))
    }

    pub(super) fn state_of(&self, row: &RecordRow, l: Lang) -> Result<WorkState> {
        if row.status == RecordStatus::Queued {
            return Ok(WorkState::Queued);
        }
        if !self.asks_of_work(row, l).is_empty() {
            return Ok(WorkState::WaitsForUser);
        }
        // Told more meanwhile, it still waits: its session reads that once the person has said how.
        if row.kind != RecordKind::Goal && row.status != RecordStatus::Cancelled && self.waits_for_quota_of(&row.id)? {
            return Ok(WorkState::OutOfQuota);
        }
        Ok(match self.end_of_work(row, l)?.map(|end| end.why) {
            None => WorkState::Working,
            Some(HandedWhy::Done | HandedWhy::Asked) => WorkState::Done,
            Some(HandedWhy::Stopped) => WorkState::Stopped,
            Some(HandedWhy::Failed) => WorkState::Failed,
            Some(HandedWhy::OutOfQuota) => WorkState::OutOfQuota,
        })
    }

    /// What `row` waits on the person for, each in a line.
    fn asks_of_work(&self, row: &RecordRow, l: Lang) -> Vec<String> {
        if row.status == RecordStatus::Cancelled {
            return vec![];
        }
        let live = self.solo(&row.id).is_some();
        let asks = janus_base::config::logged(self.views.asks(row, live, l), "reading what a piece of work asks");
        let asks = asks.map(|a| a.pending).unwrap_or_default();
        asks.into_iter()
            .filter(|p| p.you && matches!(p.kind, PendingKind::Question | PendingKind::Approval | PendingKind::Input))
            .map(
                |p| if p.text.trim().is_empty() { p.title } else { format!("{}: {}", p.title, one_line(&p.text, 120)) },
            )
            .collect()
    }

    /// What the copy of chat `row` has that the person's branch does not, as last looked at.
    fn left_of(&self, row: &RecordRow) -> Result<Option<ChatChanges>> {
        let last = self.k.db.latest_event(&row.id, EventKind::ChatChanges)?.and_then(|e| e.data);
        Ok(last.and_then(|d| serde_json::from_value(d).ok()))
    }
}
