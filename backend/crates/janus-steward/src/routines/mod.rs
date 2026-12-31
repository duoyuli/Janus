//! Routines, which the person finds on the briefs page under their own names: what they ask once and the steward does from then on, by the clock or
//! when what came in fits. The steward proposes one from what they said (`propose`), the person
//! agrees with the app's button or in their own words (「同意3」), which Janus reads before the model
//! wakes; the model has no tool for it. Done (`doing`), it only reads and drafts
//! (`Job::Routine`): what it writes is a message of the conversation, sent nowhere.

mod doing;
mod prompts;
mod propose;
mod view;

pub(crate) use doing::Drafting;
pub(crate) use prompts::conversation as conversation_prompt;
pub(crate) use propose::{bare_yes, definitions, to_routines};
pub(crate) use view::Stands;

use crate::Steward;
use crate::agent::back::BackJob;
use crate::store::routines::{Routine, RoutineDb, RoutineState, RoutineTerms, Trigger};
use crate::{Reads, Source};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_base::wire_enum;
use janus_model::schedule::{Schedule, words};
use serde_json::{Value, json};
use std::sync::Arc;

/// The longest name, and the longest words on what to look at and what to write.
const NAME_MAX: usize = 40;
const WORDS_MAX: usize = 1000;
/// The most words items are picked by, and the longest of them.
const PICKED_BY_MAX: usize = 20;
const PICK_MAX: usize = 40;
/// The least time between two times of a routine: each asks the person's model.
const EVERY_MIN: i64 = 15 * 60 * 1000;
/// How many of its next times are looked at for that.
const TIMES_CHECKED: usize = 100;

wire_enum! {
    /// What the person does with a routine or a proposal
    /// (`POST /api/steward/routines/{n}/{act}`).
    pub enum RoutineAct {
        Agree = "agree",
        Decline = "decline",
        Pause = "pause",
        Resume = "resume",
        Delete = "delete",
        /// Do it once now, whatever its time.
        Run = "run",
    }
}

/// What the person or the steward asked for cannot be done: the routine is not there.
pub(crate) fn gone(n: i64) -> String {
    format!("没有编号 {n} 的这一份")
}

impl Steward {
    /// `terms` as they are kept: trimmed, each part there and not too long, the schedule one that
    /// comes round, the sources ones that collect.
    fn checked_terms(&self, terms: RoutineTerms) -> Result<RoutineTerms> {
        let part = |what: &str, text: &str, max: usize| -> Result<String> {
            let text = text.trim();
            if text.is_empty() {
                bail!("{what}要写");
            }
            if text.chars().count() > max {
                bail!("{what}最多 {max} 字");
            }
            Ok(text.to_string())
        };
        let trigger = match terms.trigger {
            Trigger::Schedule { cron } => {
                let zone = self.k.time_zone();
                let s = Schedule::new(&cron, &zone)?;
                let times = s.upcoming(now_ms(), TIMES_CHECKED, &zone);
                if times.windows(2).any(|t| t[1] - t[0] < EVERY_MIN) {
                    bail!("两次之间至少隔 {} 分钟：每次都会用你的模型", EVERY_MIN / 60_000);
                }
                Trigger::Schedule { cron: s.cron }
            }
            Trigger::Items { sources, words } => {
                let mut ids = vec![];
                for name in sources.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    let id = self.collecting_source(name)?.id;
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                let mut picked: Vec<String> = vec![];
                for w in words.iter().map(|w| w.trim()).filter(|w| !w.is_empty()) {
                    if w.chars().count() > PICK_MAX {
                        bail!("一个关键词最多 {PICK_MAX} 字：「{w}」");
                    }
                    if !picked.iter().any(|p| p.eq_ignore_ascii_case(w)) {
                        picked.push(w.to_string());
                    }
                }
                if picked.len() > PICKED_BY_MAX {
                    bail!("关键词最多 {PICKED_BY_MAX} 个");
                }
                if ids.is_empty() && picked.is_empty() {
                    bail!("信息源和关键词至少写一样：不然每条新内容都会触发");
                }
                Trigger::Items { sources: ids, words: picked }
            }
        };
        Ok(RoutineTerms {
            name: part("名字", &terms.name, NAME_MAX)?,
            trigger,
            look: part("看什么", &terms.look, WORDS_MAX)?,
            deliver: part("写成什么", &terms.deliver, WORDS_MAX)?,
        })
    }

    /// The source `name` names, by its id or as either language calls it, when it collects.
    fn collecting_source(&self, name: &str) -> Result<Source> {
        let all = self.k.db.list::<Source>()?;
        let is =
            |s: &Source| s.id == name || [Lang::Zh, Lang::En].iter().any(|&l| s.label(l).eq_ignore_ascii_case(name));
        let s = all.into_iter().find(is).with_context(|| format!("没有这个信息源：「{name}」"))?;
        if !collects(&s) {
            bail!("「{}」只查不收，不会有新内容进来：改成按时间做，或先在信息源里让它收", s.label(self.k.language()));
        }
        Ok(s)
    }

    /// The kept routine `n`.
    fn kept_routine(&self, n: i64) -> Result<Routine> {
        self.k.db.routine(n)?.filter(|r| r.state.kept()).with_context(|| gone(n))
    }

    /// When a routine is done, in words: 「每周五 17:00」, 「「GitHub」收进提到「登录」的内容时」.
    pub(crate) fn routine_when(&self, t: &Trigger, l: Lang) -> Result<String> {
        Ok(match t {
            Trigger::Schedule { cron } => words::words(&words::shape(cron), l),
            Trigger::Items { sources, words } => {
                let all = self.k.db.list::<Source>()?;
                let names: Vec<String> = sources
                    .iter()
                    .map(|id| match all.iter().find(|s| s.id == *id) {
                        Some(s) => tr!(l, "「{}」", "{}", s.label(l)),
                        None => tr!(l, "（删掉的信息源）", "(a deleted source)"),
                    })
                    .collect();
                let from = match names.is_empty() {
                    true => tr!(l, "任何信息源", "Any source"),
                    false => names.join(l.pick("、", ", ")),
                };
                let said: Vec<String> = words.iter().map(|w| tr!(l, "「{w}」", "\"{w}\"")).collect();
                match said.is_empty() {
                    true => tr!(l, "{from}收进新内容时", "When {from} brings in something new"),
                    false => tr!(
                        l,
                        "{from}收进提到{}的内容时",
                        "When {from} brings in something mentioning {}",
                        said.join(l.pick("或", " or "))
                    ),
                }
            }
        })
    }

    /// The person does `act` with routine or proposal `n` from the app.
    pub fn act_on_routine(self: &Arc<Self>, n: i64, act: RoutineAct) -> Result<Value> {
        match act {
            RoutineAct::Agree => {
                self.agree_to_routine(n)?;
            }
            RoutineAct::Decline => {
                let _acting = self.state.acting.lock().unwrap();
                if !self.k.db.set_routine(n, RoutineState::Proposed, RoutineState::Declined, now_ms())? {
                    bail!("这个提议已经处理过了");
                }
            }
            RoutineAct::Pause => {
                self.move_routine(n, RoutineState::Paused)?;
            }
            RoutineAct::Resume => {
                self.move_routine(n, RoutineState::Active)?;
            }
            RoutineAct::Delete => {
                self.move_routine(n, RoutineState::Deleted)?;
            }
            RoutineAct::Run => self.run_routine_now(n)?,
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person changes routine `n` in the app: it holds at once, they wrote it themselves.
    pub fn save_routine(&self, n: i64, terms: RoutineTerms) -> Result<Value> {
        let terms = self.checked_terms(terms)?;
        {
            let _acting = self.state.acting.lock().unwrap();
            if !self.k.db.change_routine(n, &terms, now_ms())? {
                bail!(gone(n));
            }
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Kept routine `n` goes on as `to`; what is queued or under way of it ends unless it stays
    /// active. The state it was in; an error when it was in `to` already. Not under `acting`: a
    /// tool that calls it holds that.
    fn move_routine(&self, n: i64, to: RoutineState) -> Result<Routine> {
        let was = self.kept_routine(n)?;
        if was.state == to || !self.k.db.set_routine(n, was.state, to, now_ms())? {
            bail!("这一份已经是这样了");
        }
        if to != RoutineState::Active {
            self.stop_routine(n);
        }
        Ok(was)
    }

    /// Do routine `n` once now, for the person: a paused one too.
    fn run_routine_now(self: &Arc<Self>, n: i64) -> Result<()> {
        self.steward_set_up()?;
        self.kept_routine(n)?;
        self.queue_back_now(BackJob::Routine { n });
        Ok(())
    }

    /// Why what the steward did to routine `n` (made it `to`) cannot be undone now.
    pub(crate) fn routine_undo_blocked(&self, n: i64, to: RoutineState) -> Result<Option<String>> {
        Ok(match self.k.db.routine(n)? {
            Some(r) if r.state == to => None,
            _ => Some("这一份之后又变过".into()),
        })
    }

    /// Put routine `n` back from `to` to `from`.
    pub(crate) fn undo_routine_change(&self, n: i64, from: RoutineState, to: RoutineState) -> Result<()> {
        if !self.k.db.set_routine(n, to, from, now_ms())? {
            bail!("这一份之后又变过");
        }
        if from != RoutineState::Active {
            self.stop_routine(n);
        }
        Ok(())
    }
}

/// Whether `s` brings in items: one only looked into does not.
fn collects(s: &Source) -> bool {
    !matches!(&s.reads, Reads::Connector(c) if c.uses == crate::connectors::Use::Lookup)
}
