//! One run or chat as the steward looks at it (`run_status`), whoever started it: where it stands, what
//! it dispatched, and what was said in it, read straight from Janus's log (`sessions::Whole`): the
//! outline first, then on from a number, then one entry in full. What was said goes to the
//! conversation's agent only; a background wake gets where it stands and the last words.

use super::runs::{Held, Whose};
use super::*;
use crate::agent::tools::Purpose;
use crate::sessions::{self, Listing, Whole};
use janus_base::numbered::{self, Record};
use janus_base::text::one_line;

/// What is in a run or a chat, as its parts name it.
const RECORD: Record = Record { what: ("记录", "record"), latest: ("只传 run", "give run alone") };
/// How much of a goal, how many of a board's subtasks and how much of what each handed in it shows.
const GOAL_SHOWN: usize = 600;
const BOARD_SHOWN: usize = 20;
const RESULT_SHOWN: usize = 200;
/// How many of what a chat dispatched it lists, the newest.
const DISPATCHED_SHOWN: usize = 20;
/// How much it shows of what was said last, and of a delivery.
const LAST_SHOWN: usize = 1500;

/// What a call asks to read of a run or a chat.
struct Asked {
    part: numbered::Asked,
    every: bool,
    words: Option<String>,
}

impl Asked {
    fn of(args: &Value, l: Lang) -> Result<Asked> {
        let every = args["every"] == true || args["every"].as_str().is_some_and(|s| s.eq_ignore_ascii_case("true"));
        let words = args["words"].as_str().map(str::trim).filter(|w| !w.is_empty()).map(str::to_string);
        let part = RECORD.asked(args, words.is_some(), l).map_err(|wrong| anyhow!(wrong))?;
        Ok(Asked { part, every, words })
    }

    /// It asks for more than where it stands.
    fn reads(&self) -> bool {
        self.every || self.part.after.is_some() || self.part.entry.is_some()
    }
}

/// The arguments `run_status` takes to read what is in one, for the conversation's agent.
pub(super) fn arguments(l: Lang) -> Value {
    json!({
        "after": { "type": "integer", "minimum": 0, "description": tr!(
            l, "接着往后看：只列这个编号之后的，0 是从头看", "Read on: only the entries after this number; 0 reads from the start") },
        "entry": { "type": "integer", "minimum": 1, "description": tr!(
            l, "看这一条的全文", "One entry in full, by its number") },
        "every": { "type": "boolean", "description": tr!(
            l,
            "true 是不只看骨架：调用、失败、思考和任务里各人做的也逐条列",
            "true for every entry, not only the outline: calls, failures, thoughts and what each person of a run did") },
        "words": { "type": "string", "description": tr!(
            l, "和 entry 一起传：很长的一条，列出提到它的那一段", "With entry, for a very long one: the part that mentions them") },
    })
}

impl Steward {
    /// That `wake` may read what chats and runs hold: the conversation's agent alone, once the person
    /// was told that it does.
    // @project-doc docs/operations/20261206-security_steward.md#steward_reads
    pub(super) fn may_read_chats(&self, wake: &Wake) -> Result<bool> {
        if !wake.job().may_use(Purpose::Conversation) {
            return Ok(false);
        }
        self.tell_chats_read()?;
        let s = self.steward_settings()?;
        Ok(s.consented_at.is_some() && !s.chats_untold)
    }

    /// Where run or chat `h` stands: its state; of a goal run its goal and board; what it dispatched;
    /// what waits on the person and the latest delivery; and what was said in it, the part `args` asks
    /// for. A background wake gets the last words, and of a chat the person started nothing else.
    pub(super) fn run_status(&self, wake: &Wake, h: &Held, args: &Value, l: Lang) -> Result<String> {
        let row = &h.row;
        let whole = self.may_read_chats(wake)?;
        let asked = Asked::of(args, l)?;
        if asked.reads() && !whole {
            bail!(tr!(
                l,
                "里面的内容只有在和用户的对话里才能看：这里只有状态和最后说的话",
                "What is in it is read only in the conversation with the person: here there is its state and last words"
            ));
        }
        let mut out = vec![self.status_head(h, l)?];
        if asked.reads() {
            out.push(self.said_in(row, &asked, l)?);
            return Ok(out.join("\n"));
        }
        if row.kind == RecordKind::Goal {
            out.extend(self.goal_lines(row, whole, l)?);
        }
        if whole {
            out.extend(self.dispatched_lines(row, l)?);
        }
        let asks = match whole || !matches!(h.whose, Whose::PersonChat) {
            true => self.ports.records.asks(row, l)?,
            false => Default::default(),
        };
        for o in &asks.pending {
            out.push(tr!(l, "等用户处理：{} · {}", "Waits on the person: {} · {}", o.title, clip(&o.text, 300)));
            out.extend(messages::lettered(&messages::choices(o, l)).into_iter().map(|c| format!("  {c}")));
        }
        if let Some(d) = &asks.delivered {
            let said = janus_model::run::merge::delivery_text(d);
            out.push(tr!(l, "交付：{}", "Delivered: {}", clip(&said, LAST_SHOWN)));
        }
        if whole {
            out.push(self.said_in(row, &asked, l)?);
        } else if row.kind != RecordKind::Goal
            && let Some(said) = self.chat_last_words(&row.id, i64::MAX)?
        {
            out.push(tr!(l, "最后说的：{}", "Said last: {}", clip(&said, LAST_SHOWN)));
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
                (PassedTo::Team { project: name.clone() }.words(l), off)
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
        let mut head = format!("{to} · {} · {}{only_seen}", title(row, l), self.state_line(row, l));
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
        let mut out = vec![tr!(l, "目标：{}", "Goal: {}", clip(glance.goal.trim(), GOAL_SHOWN))];
        let tasks = &glance.subtasks;
        if tasks.is_empty() {
            out.push(tr!(l, "看板：还没有子任务", "Board: no subtasks yet"));
        } else {
            out.push(tr!(l, "看板（{} 个子任务）：", "Board ({} subtasks):", tasks.len()));
            out.extend(tasks.iter().take(BOARD_SHOWN).map(|t| {
                let line = format!("  - {} · {}", t.title, t.state);
                match (whole, one_line(&t.result, RESULT_SHOWN)) {
                    (true, said) if !said.is_empty() => {
                        tr!(l, "{line} · {} 的结果：{said}", "{line} · {}'s result: {said}", t.who)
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
            out.push(tr!(l, "负责人最近说的：{}", "What the lead said last: {}", clip(said.trim(), 800)));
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
            "它派出去的活（{} 件，用 run_status 接着看）：",
            "The work it dispatched ({}; look into each with run_status):",
            all.len()
        )];
        let left = all.len().saturating_sub(DISPATCHED_SHOWN);
        if left > 0 {
            out.push(tr!(l, "  （更早的 {left} 件没列）", "  ({left} earlier ones are not listed)"));
        }
        out.extend(all[left..].iter().map(|r| format!("  - {}", self.record_line(r, l))));
        Ok(out)
    }

    /// Run or chat `row` in a line: its id, whom it is with, its title and state.
    pub(super) fn record_line(&self, row: &RecordRow, l: Lang) -> String {
        let with = sessions::with_whom(row);
        let kind = match row.kind {
            RecordKind::Goal => tr!(l, "任务", "a run"),
            RecordKind::Solo(_) => tr!(l, "对话", "a chat"),
        };
        let with = if with.is_empty() { kind } else { format!("{kind}（{with}）") };
        format!("{} · {with} · {} · {}", row.id, title(row, l), self.state_line(row, l))
    }

    /// What was said in run or chat `row`: the part `asked` asks for.
    fn said_in(&self, row: &RecordRow, asked: &Asked, l: Lang) -> Result<String> {
        let whole = Whole::of(&self.k.db, row)?;
        let c = self.k.clock();
        if let Some(n) = asked.part.entry {
            let entry = whole.entry(n, asked.words.as_deref(), &c, l).with_context(|| {
                tr!(
                    l,
                    "里面没有 #{n}：只传 run 看有哪些编号",
                    "There is no #{n} in it: give run alone to see the numbers"
                )
            })?;
            return Ok(format!("{}\n{entry}", sessions::told(l)));
        }
        Ok(match whole.listed(&RECORD, asked.every, asked.part.after, &c, l)? {
            Listing::Nothing(why) => why,
            Listing::Part(lines) => format!("{}\n{}", sessions::told(l), lines.join("\n")),
        })
    }
}
