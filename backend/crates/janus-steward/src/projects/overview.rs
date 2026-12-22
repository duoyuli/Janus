//! The steward's overview (`overview`): what is at work across every project and chat, what waits on
//! the person and which runs failed or stopped, each with its id; in plain lines, as WeChat shows
//! them. Each part is what the app's own lists and inbox have (`Records::listed`, `Records::inbox`,
//! the Loops' clocks through `SoloStarts::loops`), not worked out again here.

use super::*;
use crate::store::projects::StewardProjectsDb;
use janus_kernel::records::RecordsDb;
use janus_model::inbox::InboxEntry;
use janus_model::inbox::InboxKind;
use janus_model::record::SoloKind;
use std::collections::HashSet;

/// The most runs, chats and entries each part lists.
const PART_MAX: usize = 30;
/// The most runs or chats at work read for a part, to count them.
const COUNTED_MAX: usize = 500;

/// A part's lines, and how many there are in all: more than the lines when it was cut.
struct Part {
    lines: Vec<String>,
    total: usize,
    /// More were there than `total` counts (the records read stopped at `COUNTED_MAX`).
    more: bool,
}

impl Part {
    /// The part under `title`, with how many there are: of how many when it was cut.
    fn text(&self, title: &str, l: Lang) -> String {
        if self.lines.is_empty() {
            return format!("{title}{}", tr!(l, "：没有", ": none"));
        }
        let plus = if self.more { "+" } else { "" };
        let count = match self.lines.len() < self.total || self.more {
            true => tr!(l, "显示 {} / 共 {}{plus}", "showing {} of {}{plus}", self.lines.len(), self.total),
            false => self.total.to_string(),
        };
        format!("{title}{}\n{}", tr!(l, "（{count}）：", " ({count}):"), self.lines.join("\n"))
    }
}

impl Steward {
    /// What is at work and what waits on the person, across every project and chat.
    // @project-doc docs/domains/20261206-steward_projects.md#teams
    pub(super) fn overview(&self, s: &Settings, l: Lang) -> Result<String> {
        use RecordStatus::*;
        let projects = self.library.projects()?;
        let known: HashSet<&str> = projects.iter().map(|p| p.id.as_str()).collect();
        // A project the steward may move the runs of: there still, and turned on.
        let movable = |project: &str| known.contains(project) && s.open(project);
        // The first `PART_MAX` of the records at work listed, how many there are, and whether
        // there are more than were read.
        let at = |kind: RecordKind, statuses: Vec<RecordStatus>| -> Result<_> {
            let page = RecordsPage {
                kind,
                project: None,
                statuses: Some(statuses),
                loop_id: None,
                before: None,
                limit: COUNTED_MAX,
            };
            let (mut rows, more) = self.k.db.records_page(&page)?;
            let total = rows.len();
            rows.truncate(PART_MAX);
            Ok((self.ports.records.listed(rows, l)?, total, more))
        };
        let (goals, goals_total, more_goals) = at(RecordKind::Goal, vec![Queued, Starting, Running])?;
        let mut runs: Vec<String> = goals
            .iter()
            .map(|r| {
                let open = r.project.as_deref().is_some_and(movable);
                let off = SeenOnly::of(RecordKind::Goal, open).map(|s| s.words(l)).unwrap_or_default();
                let project = project_words(r.project_name.clone().unwrap_or_default(), l);
                format!("- {} · {project}{off} · {} · {}", r.id, r.title, r.label.text)
            })
            .collect();
        let mut runs_total = goals_total;
        for def in self.ports.solos.loops()? {
            if !def.awake {
                continue;
            }
            let name = projects.iter().find(|p| p.id == def.project).map_or(def.project.clone(), |p| p.name.clone());
            // A Loop is woken as its project's switch allows (`wake_loop`); its session is seen only.
            let off = if movable(&def.project) { String::new() } else { SeenOnly::ProjectOff.words(l) };
            let project = project_words(name, l);
            runs_total += 1;
            runs.push(tr!(
                l,
                "- 值班 {} · {project}{off} · {} · 醒着",
                "- Loop {} · {project}{off} · {} · awake",
                def.id,
                def.title
            ));
        }
        let (chat_rows, chats_total, more_chats) = at(RecordKind::Solo(SoloKind::Chat), vec![Starting, Running])?;
        let mut chats = vec![];
        for r in &chat_rows {
            let whose = self.chat_words(self.k.db.dispatch_of_run(&r.id)?.as_ref(), l);
            chats.push(format!("- {} · {whose} · {} · {}", r.id, r.title, r.label.text));
        }
        let inbox = self.ports.records.inbox(l, now_ms())?;
        let (stopped, waiting): (Vec<&InboxEntry>, Vec<&InboxEntry>) = inbox.pending.iter().partition(|e| {
            matches!(e.kind, InboxKind::Failed | InboxKind::Interrupted | InboxKind::ConsolidationFailed)
        });
        let entry = |e: &InboxEntry| -> Result<String> {
            let (place, off) = match e.run_kind {
                RecordKind::Solo(SoloKind::Chat) => {
                    (self.chat_words(self.k.db.dispatch_of_run(&e.run)?.as_ref(), l), String::new())
                }
                kind => {
                    let off = SeenOnly::of(kind, movable(&e.project)).map(|s| s.words(l)).unwrap_or_default();
                    (project_words(e.project_name.clone(), l), off)
                }
            };
            let n = self.entry_number(e)?.map(|n| format!(" #{n}")).unwrap_or_default();
            let text = janus_base::text::one_line(&e.text, 200);
            let text = if text.is_empty() { String::new() } else { format!("：{text}") };
            Ok(format!("- {} · {place}{off} · {} · {}{n} · {}{text}", e.run, e.run_title, e.label, e.title))
        };
        // Only the lines shown are written out: an entry's line reads its #N.
        let listed = |entries: Vec<&InboxEntry>| -> Result<Part> {
            let total = entries.len();
            let lines = entries.into_iter().take(PART_MAX).map(entry).collect::<Result<_>>()?;
            Ok(Part { lines, total, more: false })
        };
        let part = |title: String, p: Part| p.text(&title, l);
        let mut out = vec![
            part(
                tr!(l, "在做的任务和值班", "Runs and Loops at work"),
                Part { lines: runs, total: runs_total, more: more_goals },
            ),
            part(tr!(l, "在做的对话", "Chats at work"), Part { lines: chats, total: chats_total, more: more_chats }),
            part(tr!(l, "等用户处理的", "Waiting on the person"), listed(waiting)?),
            part(tr!(l, "失败或中断的", "Failed or stopped"), listed(stopped)?),
        ];
        if !inbox.later.is_empty() {
            out.push(tr!(l, "用户推迟了 {} 件。", "The person put {} off for later.", inbox.later.len()));
        }
        Ok(out.join("\n\n"))
    }

    /// A chat as the overview names it: whom the steward started it with (`d`, what it wrote for
    /// it), or one the person started, which it only sees.
    fn chat_words(&self, d: Option<&Dispatch>, l: Lang) -> String {
        match d {
            Some(d) => tr!(l, "你开的{}", "{}, started by you", self.passed(d, l).words(l)),
            None => tr!(l, "用户自己开的对话（只能看）", "a chat the person started (seen only)"),
        }
    }

    /// The #N the person answers inbox entry `e` by: the team message still in the conversation
    /// about the request it is; none for anything else.
    pub(super) fn entry_number(&self, e: &InboxEntry) -> Result<Option<i64>> {
        if !matches!(e.kind, InboxKind::Pending(_)) || e.decision.is_empty() {
            return Ok(None);
        }
        self.k.db.team_message_about(&e.run, &e.decision)
    }
}

/// Why the overview marks a project's run or session seen only: the steward does not move it on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SeenOnly {
    /// Its project is turned off (or is gone): nothing of it is the steward's to move on.
    ProjectOff,
    /// A Loop's session or a memory consolidation of a project turned on: Janus runs these, and the
    /// steward only sees them (`Steward::acting_on`).
    NotAGoal(SoloKind),
}

impl SeenOnly {
    /// Why a project's record of `kind` is seen only, its project turned on (`open`) or not; none when the
    /// steward may move it on. As `Steward::acting_on` decides, the kind first.
    fn of(kind: RecordKind, open: bool) -> Option<SeenOnly> {
        match kind {
            RecordKind::Solo(solo) => Some(SeenOnly::NotAGoal(solo)),
            RecordKind::Goal if open => None,
            RecordKind::Goal => Some(SeenOnly::ProjectOff),
        }
    }

    /// The words after the project's name.
    fn words(self, l: Lang) -> String {
        match self {
            SeenOnly::ProjectOff => tr!(l, "（没让你派活：只能看）", " (off to you: seen only)"),
            SeenOnly::NotAGoal(SoloKind::Consolidation) => tr!(
                l,
                "（整理项目记忆的会话：管家只看，不推进）",
                " (a memory consolidation: the steward sees it only and does not move it on)"
            ),
            SeenOnly::NotAGoal(_) => tr!(
                l,
                "（值班的会话：管家只看，不推进）",
                " (a Loop's session: the steward sees it only and does not move it on)"
            ),
        }
    }
}

/// A project as the overview names it, the way the conversation does: 「name」项目, the name project.
fn project_words(name: String, l: Lang) -> String {
    PassedTo::Team { project: name }.words(l)
}

#[cfg(test)]
mod tests {
    use super::{Part, SeenOnly};
    use janus_base::lang::Lang;
    use janus_model::record::{RecordKind, SoloKind};

    /// A goal of a project turned off and a Loop's or consolidation's session of one turned on are
    /// both seen only, for different reasons, each said so.
    #[test]
    fn seen_only_says_why() {
        assert_eq!(SeenOnly::of(RecordKind::Goal, true), None);
        let off = SeenOnly::of(RecordKind::Goal, false).unwrap();
        assert_eq!(off, SeenOnly::ProjectOff);
        assert_eq!(off.words(Lang::Zh), "（没让你派活：只能看）");
        assert_eq!(off.words(Lang::En), " (off to you: seen only)");
        // The Loop session of a project turned on is not "off": the steward just does not move such sessions on.
        let looped = SeenOnly::of(RecordKind::Solo(SoloKind::Loop), true).unwrap();
        assert_eq!(looped, SeenOnly::NotAGoal(SoloKind::Loop));
        assert_eq!(looped.words(Lang::Zh), "（值班的会话：管家只看，不推进）");
        assert!(looped.words(Lang::En).contains("a Loop's session") && !looped.words(Lang::En).contains("off"));
        let tidy = SeenOnly::of(RecordKind::Solo(SoloKind::Consolidation), true).unwrap();
        assert_eq!(tidy.words(Lang::Zh), "（整理项目记忆的会话：管家只看，不推进）");
        assert!(tidy.words(Lang::En).contains("memory consolidation"));
    }

    /// A part says how many there are in all, not how many it shows; cut, it says both.
    #[test]
    fn a_part_counts_all_it_has() {
        let lines = |n: usize| (0..n).map(|i| format!("- {i}")).collect::<Vec<_>>();
        let cut = Part { lines: lines(30), total: 45, more: false }.text("等用户处理的", Lang::Zh);
        assert!(cut.starts_with("等用户处理的（显示 30 / 共 45）：\n- 0"), "{cut}");
        let whole = Part { lines: lines(2), total: 2, more: false }.text("在做的对话", Lang::Zh);
        assert!(whole.starts_with("在做的对话（2）：\n"), "{whole}");
        let read = Part { lines: lines(30), total: 500, more: true }.text("Runs and Loops at work", Lang::En);
        assert!(read.starts_with("Runs and Loops at work (showing 30 of 500+):"), "{read}");
        assert_eq!(Part { lines: vec![], total: 0, more: false }.text("失败或中断的", Lang::Zh), "失败或中断的：没有");
    }
}
