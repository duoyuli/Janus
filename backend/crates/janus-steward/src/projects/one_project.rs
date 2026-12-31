//! One project at a glance (`status` with its name or id): its folder and shared context; its chats with
//! 项目主控, each with the work it dispatched, the goal runs and the chats besides, each with what was
//! said or delivered last, for the conversation's agent alone; its Loops, and what waits on the person.
//! Each has its id, to look into with `status`.

use super::overview::{Part, loop_line};
use super::status::under;
use super::*;
use crate::store::projects::StewardProjectsDb;
use janus_base::text::one_line;
use janus_model::inbox::InboxEntry;
use janus_model::record::SoloKind;

/// How many chats with 项目主控, how many of what each dispatched, and how many other runs and chats it
/// lists: those at work first, then the newest.
const PROJECT_HUB_SHOWN: usize = 6;
const DISPATCHED_SHOWN: usize = 5;
const OTHERS_SHOWN: usize = 8;
const WAITING_SHOWN: usize = 10;
/// How many goal runs older than those it names in a line each.
const EARLIER_SHOWN: usize = 40;
/// How much of its shared context it shows.
const SHARED_CONTEXT_SHOWN: usize = 600;
/// How many records of each kind it looks through.
const LOOKED: usize = 300;
/// How much it shows of what was said or delivered last.
const SAID: usize = 160;

impl Steward {
    /// How `project` stands: what its 项目主控, its teams and single people are at, and to a wake that may
    /// read what is in chats, what each came to.
    pub(super) fn project_overview(&self, wake: &Wake, project: &Project, l: Lang) -> Result<String> {
        let whole = self.may_read_chats(wake)?;
        let of = |kind: RecordKind| -> Result<(Vec<RecordRow>, bool)> {
            let within = Some(Within::Project(project.id.clone()));
            let page = RecordsPage { kind, within, statuses: None, loop_id: None, before: None, limit: LOOKED };
            self.k.db.records_page(&page)
        };
        let (goals, more_goals) = of(RecordKind::Goal)?;
        let (chats, more_chats) = of(RecordKind::Solo(SoloKind::Chat))?;
        let (project_hub, single): (Vec<RecordRow>, Vec<RecordRow>) =
            chats.into_iter().partition(RecordRow::dispatches);
        let project_hub = at_work_first(project_hub);
        // What a chat listed dispatched is listed under it, and not again.
        let listed: std::collections::HashSet<String> =
            project_hub.iter().take(PROJECT_HUB_SHOWN).map(|r| r.id.clone()).collect();
        let apart = |r: &RecordRow| !r.origin.chat_id().is_some_and(|chat| listed.contains(chat));
        let part = |rows: Vec<RecordRow>, shown: usize, more: bool| -> Result<Part> {
            let lines = rows.iter().take(shown).map(|r| self.project_line(r, whole, l)).collect::<Result<_>>()?;
            Ok(Part { lines, total: rows.len(), more })
        };
        let goals = at_work_first(goals.into_iter().filter(|r| apart(r)).collect());
        let earlier: Vec<&RecordRow> = goals.iter().skip(OTHERS_SHOWN).collect();
        let c = self.k.clock();
        let line = |r: &&RecordRow| -> Result<String> {
            let day = c.format(r.created_at, "%Y-%m-%d");
            Ok(format!("- {} · {day} · {} · {}", r.id, title(r, l), self.state_line(r, l)?))
        };
        let lines = earlier.iter().take(EARLIER_SHOWN).map(line).collect::<Result<_>>()?;
        let earlier = Part { lines, total: earlier.len(), more: more_goals };
        let goals = part(goals, OTHERS_SHOWN, more_goals)?;
        let single = part(at_work_first(single.into_iter().filter(|r| apart(r)).collect()), OTHERS_SHOWN, more_chats)?;
        let project_hub = part(project_hub, PROJECT_HUB_SHOWN, more_chats)?;
        let loops: Vec<String> = self
            .ports
            .solos
            .loops()?
            .into_iter()
            .filter(|d| d.project == project.id)
            .map(|d| loop_line(&d, l))
            .collect();
        let inbox = self.ports.records.inbox(l, now_ms())?;
        let entries: Vec<&InboxEntry> = inbox.pending.iter().filter(|e| e.project == project.id).collect();
        let mut waiting = vec![];
        for e in entries.iter().take(WAITING_SHOWN) {
            let n = self.entry_number(e)?.map(|n| format!(" #{n}")).unwrap_or_default();
            let (run, label, title) = (&e.run, &e.label, &e.title);
            let text = if whole { under(&one_line(&e.text, SAID), "    ") } else { String::new() };
            waiting.push(format!("- {run} · {} · {label} · {title}{n}{text}", e.run_title));
        }
        let waiting = Part { lines: waiting, total: entries.len(), more: false };
        let loops = Part { total: loops.len(), lines: loops, more: false };
        let folder = std::path::Path::new(&project.path).file_name().map(|f| f.to_string_lossy().to_string());
        let goes = match self.steward_settings()?.auto_dispatches(&project.id) {
            true => tr!(l, "派活直接派出", "work goes at once"),
            false => tr!(l, "派活先起草，等用户确认", "work is drafted for the person's go"),
        };
        let mut out = vec![tr!(
            l,
            "「{}」项目（{}）· 文件夹 {} · {goes}。要细看一件，把它的编号写进 id。",
            "The {} project ({}) · folder {} · {goes}. Look into one of these by its id.",
            project.name,
            project.id,
            folder.unwrap_or_default()
        )];
        if whole {
            out[0].push_str(&format!("\n{}", quote::quoted_note(l)));
        }
        let shared = clip(project.shared_context.trim(), SHARED_CONTEXT_SHOWN);
        if !shared.is_empty() {
            out.push(tr!(l, "共享资料：\n{shared}", "Shared context:\n{shared}"));
        }
        out.extend([
            project_hub.text(&tr!(l, "和主控的对话", "Chats with the hub"), l),
            goals.text(&tr!(l, "其他团队任务", "Other team runs"), l),
            single.text(&tr!(l, "其他单人对话", "Other chats with one person"), l),
            loops.text(&tr!(l, "值班", "Loops"), l),
            waiting.text(&tr!(l, "等用户处理的", "Waiting on the person"), l),
        ]);
        if !earlier.lines.is_empty() {
            out.push(earlier.text(&tr!(l, "更早的团队任务", "Earlier team runs"), l));
        }
        Ok(out.join("\n\n"))
    }

    /// Run or chat `row` with who began it, when, and, when `whole`, what it came to; and what it
    /// dispatched, a line each.
    fn project_line(&self, row: &RecordRow, whole: bool, l: Lang) -> Result<String> {
        let day = self.k.clock().format(row.created_at, "%Y-%m-%d %H:%M");
        let by = match (row.origin.chat_id(), row.origin.loop_id()) {
            (Some(chat), _) => tr!(l, "由 {chat} 派出", "dispatched by {chat}"),
            (None, Some(_)) => tr!(l, "值班派出", "dispatched by a Loop"),
            (None, None) if self.k.db.dispatch_of_run(&row.id)?.is_some() => tr!(l, "你开的", "started by you"),
            (None, None) if row.kind == RecordKind::Goal => tr!(l, "用户派的", "dispatched by the person"),
            (None, None) => tr!(l, "用户开的", "started by the person"),
        };
        let came_to = |r: &RecordRow| if whole { self.came_to(r, l) } else { Ok(String::new()) };
        let mut out = vec![format!("- {} · {day} · {by}{}", self.record_line(row, l)?, came_to(row)?)];
        let below = self.k.db.dispatched_by_chat(&row.id)?;
        for r in below.iter().rev().take(DISPATCHED_SHOWN) {
            out.push(format!("  - {}{}", self.record_line(r, l)?, came_to(r)?));
        }
        if below.len() > DISPATCHED_SHOWN {
            let left = below.len() - DISPATCHED_SHOWN;
            out.push(tr!(
                l,
                "  - ……更早派出的还有 {left} 件，用这个对话的编号看",
                "  - … {left} more dispatched earlier: see this chat by its id"
            ));
        }
        Ok(out.join("\n"))
    }

    /// What run or chat `row` delivered or said last, set after its line; empty when nothing.
    fn came_to(&self, row: &RecordRow, l: Lang) -> Result<String> {
        let said = match row.kind {
            RecordKind::Goal => match self.k.db.last_delivery(&row.id)?.and_then(|e| e.data) {
                Some(d) => Some(janus_model::run::merge::delivery_text(&d)),
                None => self.ports.views.goal_glance(&row.id, l)?.and_then(|g| g.lead_said),
            },
            RecordKind::Solo(_) => self.chat_last_words(&row.id, i64::MAX)?,
        };
        let said = one_line(&said.unwrap_or_default(), SAID);
        if said.is_empty() {
            return Ok(said);
        }
        let said = under(&said, "    ");
        Ok(tr!(l, "\n    最后：{said}", "\n    Last:{said}"))
    }
}

/// `rows`, those not at rest first, each part in the order it came (the newest first).
fn at_work_first(rows: Vec<RecordRow>) -> Vec<RecordRow> {
    use RecordStatus::*;
    let (mut first, rest): (Vec<_>, Vec<_>) =
        rows.into_iter().partition(|r| matches!(r.status, Queued | Starting | Running | Interrupted));
    first.extend(rest);
    first
}
