//! What the steward sees with `status`: with no id how everything stands (`overview`), with a project's how
//! that one does (`one_project`), and with a run's or a chat's, whoever started it, that one: where it
//! stands, what it dispatched, and what was said in it, read straight from Janus's log
//! (`sessions::said`): the outline first, then one entry in full with those around it. What was said goes
//! to the conversation's agent only; a background wake gets where it stands and the last words. What
//! an agent wrote is quoted (`quote`), so that none of it reads as the person's.

use super::runs::{Held, Whose};
use super::*;
use crate::agent::tools::Purpose;
use crate::sessions;
use janus_base::text::one_line;

/// How much of a goal, how many of a board's subtasks and how much of what each handed in it shows.
const GOAL_SHOWN: usize = 600;
const BOARD_SHOWN: usize = 20;
const RESULT_SHOWN: usize = 200;
/// How many of what a chat dispatched it lists, the newest.
const DISPATCHED_SHOWN: usize = 20;
/// How much it shows of what was said last, and of a delivery.
const LAST_SHOWN: usize = 1500;

/// What an agent wrote, set under the line it is of.
pub(super) fn under(words: &str, indent: &str) -> String {
    quote::quoted(words).lines().map(|line| format!("\n{indent}{line}")).collect()
}

impl Steward {
    /// That `wake` may read what chats and runs hold: the conversation's agent alone, once the person
    /// was told that it does.
    // @project-doc docs/operations/20261206-security_steward.md#steward_reads
    pub(crate) fn may_read_chats(&self, wake: &Wake) -> Result<bool> {
        if !wake.job().may_use(Purpose::Conversation) {
            return Ok(false);
        }
        self.tell_chats_read()?;
        let s = self.steward_settings()?;
        Ok(s.consented_at.is_some() && !s.chats_untold)
    }

    /// What `ask` looks at, as `wake` may see it.
    pub(super) fn status(&self, wake: &Wake, ask: &StatusArgs, l: Lang) -> Result<String> {
        let id = ask.id.as_deref().map(str::trim).unwrap_or_default();
        let only_of_one = || {
            tr!(
                l,
                "entry 是一个任务或对话里的条目：把它的编号写进 id",
                "entry is of one run or chat: give that one's id in id"
            )
        };
        if id.is_empty() {
            return if ask.entry.is_some() { bail!(only_of_one()) } else { self.overview(l) };
        }
        if self.k.db.record(id)?.is_some() {
            return self.run_status(wake, &self.held(id)?, ask.entry, l);
        }
        if let Some(def) = self.loop_called(id)? {
            return self.run_status(wake, &self.held(&def.solo)?, ask.entry, l);
        }
        match ask.entry {
            Some(_) => bail!(only_of_one()),
            None => self.project_overview(wake, &self.project_named(id)?, l),
        }
    }

    /// Where run or chat `h` stands: its state; of a goal run its goal and board; what it dispatched;
    /// what waits on the person and the latest delivery; and the outline of what was said in it, or
    /// `entry` of it. A background wake gets the last words, and of a chat the person started nothing
    /// else.
    fn run_status(&self, wake: &Wake, h: &Held, entry: Option<i64>, l: Lang) -> Result<String> {
        let row = &h.row;
        let whole = self.may_read_chats(wake)?;
        if entry.is_some() && !whole {
            bail!(tr!(
                l,
                "里面的内容只有在和用户的对话里才能看：这里只有状态和最后说的话",
                "What is in it is read only in the conversation with the person: here there is its state and last words"
            ));
        }
        let c = self.k.clock();
        let mut out = vec![self.status_head(h, l)?];
        if entry.is_some() {
            out.push(sessions::said(&self.k.db, row, entry, &c, l)?);
            return Ok(out.join("\n"));
        }
        out.push(quote::quoted_note(l).into());
        if row.kind == RecordKind::Goal {
            out.extend(self.goal_lines(row, whole, l)?);
        }
        if whole {
            out.extend(self.dispatched_lines(row, l)?);
            out.extend(self.artifacts_line(row, l));
        }
        let asks = match whole || !matches!(h.whose, Whose::PersonChat) {
            true => self.ports.records.asks(row, l)?,
            false => Default::default(),
        };
        for o in &asks.pending {
            let text = under(&clip(&o.text, 300), "");
            out.push(tr!(l, "等用户处理：{}{text}", "Waits on the person: {}{text}", o.title));
            out.extend(messages::lettered(&messages::choices(o, l)).into_iter().map(|c| format!("  {c}")));
        }
        if let Some(d) = &asks.delivered {
            let said = under(&clip(&janus_model::run::merge::delivery_text(d), LAST_SHOWN), "");
            out.push(tr!(l, "交付：{said}", "Delivered:{said}"));
        }
        if whole {
            out.push(sessions::said(&self.k.db, row, None, &c, l)?);
        } else if row.kind != RecordKind::Goal
            && let Some(said) = self.chat_last_words(&row.id, i64::MAX)?
        {
            let said = under(&clip(&said, LAST_SHOWN), "");
            out.push(tr!(l, "最后说的：{said}", "Said last:{said}"));
        }
        Ok(out.join("\n"))
    }

    /// Whose run or chat `h` is, its title and state, and what the steward may do with it.
    fn status_head(&self, h: &Held, l: Lang) -> Result<String> {
        let row = &h.row;
        let (to, only_seen) = match &h.whose {
            Whose::Project { name, there } => {
                let off = match *there && row.kind == RecordKind::Goal {
                    true => String::new(),
                    false => tr!(l, "（只能看，不能替用户处理）", " (seen only; not yours to act on)"),
                };
                (self.team_of(row, name.clone()).words(l), off)
            }
            Whose::StewardChat(d) => (self.passed(d, l).words(l), String::new()),
            Whose::Below(d) => {
                (tr!(l, "{}派出的对话", "a chat dispatched by {}", self.passed(d, l).words(l)), String::new())
            }
            Whose::PersonChat => (
                tr!(l, "用户自己开的对话", "a chat the person started"),
                tr!(l, "（只能看，不能在里面说话）", " (seen only; not yours to speak in)"),
            ),
        };
        let mut head = format!("{to} · {} · {}{only_seen}", title(row, l), self.state_line(row, l)?);
        if let Whose::StewardChat(d) = &h.whose
            && self.chat_taken_over(d, &row.id)?
        {
            head.push_str(&tr!(l, "\n用户已经在对话里接手。", "\nThe person took the chat over."));
        }
        Ok(head)
    }

    /// What goal run `row`'s page shows of where it is: the goal it works toward now and each subtask
    /// of its board with its state; with what each person handed in when `whole`, else what its lead
    /// said last.
    fn goal_lines(&self, row: &RecordRow, whole: bool, l: Lang) -> Result<Vec<String>> {
        let Some(glance) = self.ports.views.goal_glance(&row.id, l)? else { return Ok(vec![]) };
        let goal = clip(glance.goal.trim(), GOAL_SHOWN);
        // The person's own words when they dispatched it.
        let goal = match row.origin.chat_id().is_some() || row.origin.loop_id().is_some() {
            true => under(&goal, ""),
            false => goal,
        };
        let mut out = vec![tr!(l, "目标：{goal}", "Goal: {goal}")];
        let tasks = &glance.subtasks;
        if tasks.is_empty() {
            out.push(tr!(l, "看板：还没有子任务", "Board: no subtasks yet"));
        } else {
            out.push(tr!(l, "看板（{} 个子任务）：", "Board ({} subtasks):", tasks.len()));
            out.extend(tasks.iter().take(BOARD_SHOWN).map(|t| {
                let line = format!("  - {} · {}", t.title, t.state);
                match (whole, one_line(&t.result, RESULT_SHOWN)) {
                    (true, said) if !said.is_empty() => {
                        let said = under(&said, "    ");
                        tr!(l, "{line} · {} 的结果：{said}", "{line} · {}'s result:{said}", t.who)
                    }
                    (true, _) if !t.who.is_empty() => format!("{line} · {}", t.who),
                    _ => line,
                }
            }));
            if tasks.len() > BOARD_SHOWN {
                out.push(tr!(l, "  ……还有 {} 个", "  … and {} more", tasks.len() - BOARD_SHOWN));
            }
        }
        if let Some(said) = glance.lead_said.as_ref().filter(|_| !whole) {
            let said = under(&clip(said.trim(), 800), "");
            out.push(tr!(l, "负责人最近说的：{said}", "What the lead said last:{said}"));
        }
        Ok(out)
    }

    /// The runs and chats chat `row` dispatched, the newest `DISPATCHED_SHOWN`, each to look into by
    /// its id.
    fn dispatched_lines(&self, row: &RecordRow, l: Lang) -> Result<Vec<String>> {
        let all = self.k.db.dispatched_by_chat(&row.id)?;
        if all.is_empty() {
            return Ok(vec![]);
        }
        let mut out = vec![tr!(
            l,
            "它派出去的活（{} 件，用编号接着看）：",
            "The work it dispatched ({}; look into each by its id):",
            all.len()
        )];
        let left = all.len().saturating_sub(DISPATCHED_SHOWN);
        if left > 0 {
            out.push(tr!(l, "  （更早的 {left} 件没列）", "  ({left} earlier ones are not listed)"));
        }
        for r in &all[left..] {
            out.push(format!("  - {}", self.record_line(r, l)?));
        }
        Ok(out)
    }

    /// Run or chat `row` in a line: its id, whom it is with, its title and state.
    pub(super) fn record_line(&self, row: &RecordRow, l: Lang) -> Result<String> {
        let with = sessions::with_whom(row);
        let kind = match row.kind {
            RecordKind::Goal => tr!(l, "任务", "a run"),
            RecordKind::Solo(_) => tr!(l, "对话", "a chat"),
        };
        let with = if with.is_empty() { kind } else { format!("{kind}（{with}）") };
        Ok(format!("{} · {with} · {} · {}", row.id, title(row, l), self.state_line(row, l)?))
    }
}
