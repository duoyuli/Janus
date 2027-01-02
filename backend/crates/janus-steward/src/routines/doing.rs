//! Doing a routine: when one is due, the batch of items that came in for it, the wake that only
//! reads and drafts, and what it leaves. By the clock, it is due at the last time its schedule came
//! round; by what came in, once a look has read items that fit its sources and words, which code
//! picks, so the model is asked once for a batch and never for each item. Missed or failed, it is
//! made up for once (`janus_kernel::when`), as all Janus does on its own.

use super::*;
use crate::SourceKind;
use crate::agent::tools::Tool;
use crate::agent::work::{Task, Wake};
use crate::sources::Pace;
use crate::store::activity::{Activity, ActivityData, RoutineDraftedLog};
use crate::store::routines::{RoutineEnd, RoutineOutcome, RoutineRun, RoutineRuns};
use crate::store::{Item, Message, MessageKind, StewardDb, Via};
use janus_base::problem::Problem;
use janus_base::util::new_id;
use janus_kernel::when::Try;

/// How many items one time reads; the rest wait for the next minute's check.
const BATCH: usize = 30;
/// Asked for by the person with nothing new: how far back, and how many items, it shows instead.
const TRIED_ON_MS: i64 = 30 * 24 * 3600 * 1000;
const TRIED_ON: usize = 10;
/// The drafts it wrote before that it is shown, and how much of each.
const EARLIER: usize = 3;
const EARLIER_MAX: usize = 1500;
/// The longest draft.
const DRAFT_MAX: usize = 20_000;

/// What a wake doing a routine hands in, written down once it ends.
#[derive(Default)]
pub(crate) struct Drafting {
    /// How many routines had been stopped when it began (`StewardState::routine_stops`): the next
    /// stops it.
    pub(crate) era: u64,
    draft: Option<String>,
    nothing: Option<String>,
    /// The follow-ups it noted; each is kept as it is noted.
    noted: Vec<String>,
}

impl Drafting {
    /// The `write_draft` and `nothing_to_draft` tools.
    pub(crate) fn take(&mut self, tool: Tool, args: &Value, l: Lang) -> Result<String> {
        let s = |k: &str| args[k].as_str().map(str::trim).unwrap_or_default().to_string();
        match tool {
            Tool::WriteDraft => {
                let text = s("text");
                if text.is_empty() {
                    bail!("text 要写草稿全文；没有值得写的就用 nothing_to_draft");
                }
                if text.chars().count() > DRAFT_MAX {
                    bail!("草稿最多 {DRAFT_MAX} 字");
                }
                self.draft = Some(text);
                Ok(tr!(l, "已收下，结束后放进对话。", "Taken; it goes into the conversation once you are done."))
            }
            Tool::NothingToDraft => {
                let why = s("why");
                if why.is_empty() {
                    bail!("why 要写");
                }
                self.nothing = Some(janus_base::text::clip(&why, 300));
                Ok(tr!(l, "记下了。", "Noted."))
            }
            other => bail!("没有这个工具：{other}"),
        }
    }

    /// It noted follow-up `text`.
    pub(crate) fn noted(&mut self, text: &str) {
        self.noted.push(text.trim().to_string());
    }

    /// How the wake ended, by what it handed in: a draft counts before all else.
    fn end(self, l: Lang) -> (RoutineOutcome, String) {
        if let Some(draft) = self.draft {
            (RoutineOutcome::Drafted, draft)
        } else if !self.noted.is_empty() {
            (RoutineOutcome::Noted, self.noted.join("\n"))
        } else if let Some(why) = self.nothing {
            (RoutineOutcome::Nothing, why)
        } else {
            let why = tr!(l, "管家没有交草稿，也没说为什么没有", "The steward handed in no draft and did not say why");
            (RoutineOutcome::Failed, why)
        }
    }
}

/// How a wake doing a routine ended.
enum Woke {
    /// It is over, with what it handed in.
    Over(Drafting),
    /// The person deleted a session it had read (`Wake::lost`), which its draft could repeat: it is
    /// done again without it. The follow-ups it noted before that stay.
    Lost(Vec<String>),
}

/// The items that came in for a routine since it read, each with when, oldest first, and up to when
/// they were looked for.
struct Came {
    fit: Vec<(Item, i64)>,
    to: i64,
}

/// The items one time of a routine reads.
#[derive(Default)]
struct Batch {
    items: Vec<Item>,
    /// Read up to then once it went well.
    until: Option<i64>,
    /// How many more fit and wait.
    more: usize,
}

/// A routine due now.
struct Due {
    t: Try,
    batch: Batch,
}

/// Whether item `it` is what a routine by items is for.
fn fits(it: &Item, sources: &[String], words: &[String]) -> bool {
    if !sources.is_empty() && !sources.contains(&it.source) {
        return false;
    }
    if words.is_empty() {
        return true;
    }
    let text = format!("{}\n{}\n{}", it.title, it.summary, it.body).to_lowercase();
    words.iter().any(|w| text.contains(&w.to_lowercase()))
}

/// The first `BATCH` of what came in, those that came in at the
/// same moment as the last with it; `to` when that is all of them.
fn batch_of(Came { mut fit, to }: Came) -> Batch {
    let all = fit.len();
    if let Some(last) = fit.get(BATCH - 1).map(|(_, at)| *at) {
        let n = fit.iter().take_while(|(_, at)| *at <= last).count();
        fit.truncate(n);
    }
    let more = all - fit.len();
    let until = if more > 0 { fit.last().map(|(_, at)| *at) } else { Some(to) };
    Batch { items: fit.into_iter().map(|(it, _)| it).collect(), until, more }
}

impl Steward {
    /// The routines due now, for the minute's check to queue.
    pub(crate) fn routines_due(&self) -> Result<Vec<i64>> {
        let mut due = vec![];
        for r in self.k.db.routines()? {
            if self.routine_due(&r)?.is_some() {
                due.push(r.n);
            }
        }
        Ok(due)
    }

    /// Routine `r` as it is to be done now, when it is due.
    fn routine_due(&self, r: &Routine) -> Result<Option<Due>> {
        if r.state != RoutineState::Active {
            return Ok(None);
        }
        let stands = self.k.db.routine_stands(r.n, r.since)?;
        match &r.terms.trigger {
            Trigger::Schedule { cron } => {
                let Some(slot) = self.routine_slot(r, cron) else { return Ok(None) };
                let t = self.k.opening.due(slot, stands.done_at, stands.failed.as_ref());
                Ok(t.map(|t| Due { t, batch: Batch::default() }))
            }
            Trigger::Items { sources, words } => {
                let Some(came) = self.routine_items(r, &stands, sources, words)? else { return Ok(None) };
                let Some(newest) = came.fit.last().map(|(_, at)| *at) else { return Ok(None) };
                // Where it read to says what was done; a new item is a new slot, so a batch that
                // failed is tried again with it.
                let t = self.k.opening.due(newest, None, stands.failed.as_ref());
                Ok(t.map(|t| Due { t, batch: batch_of(came) }))
            }
        }
    }

    /// The last time schedule `cron` of `r` came round since it counts.
    fn routine_slot(&self, r: &Routine, cron: &str) -> Option<i64> {
        Schedule { cron: cron.to_string() }.last_between(r.since, now_ms(), &self.k.time_zone())
    }

    /// The items for `r` that a look has read and it has not, each with when it came in, and up to
    /// when that is; none when there is none. A stretch found to hold none is not read again.
    fn routine_items(
        &self,
        r: &Routine,
        stands: &RoutineRuns,
        sources: &[String],
        words: &[String],
    ) -> Result<Option<Came>> {
        let Some(to) = self.organized_until()? else { return Ok(None) };
        let read = stands.until.unwrap_or(r.since).max(r.since);
        let from = self.state.routines_needless.lock().unwrap().get(&r.n).map_or(read, |at| read.max(*at));
        if from >= to {
            return Ok(None);
        }
        let mut fit = self.k.db.items_between(from, to)?;
        fit.retain(|(it, _)| fits(it, sources, words));
        if fit.is_empty() {
            self.state.routines_needless.lock().unwrap().insert(r.n, to);
            return Ok(None);
        }
        Ok(Some(Came { fit, to }))
    }

    /// What routine `r` reads when the person asks for it now: what is new for it, else the newest
    /// that fit, to try it on.
    fn routine_batch_now(&self, r: &Routine) -> Result<Batch> {
        let Trigger::Items { sources, words } = &r.terms.trigger else { return Ok(Batch::default()) };
        let stands = self.k.db.routine_stands(r.n, r.since)?;
        if let Some(came) = self.routine_items(r, &stands, sources, words)? {
            return Ok(batch_of(came));
        }
        let now = now_ms();
        let mut fit = self.k.db.items_between(now - TRIED_ON_MS, now)?;
        fit.retain(|(it, _)| fits(it, sources, words));
        let items = fit.split_off(fit.len().saturating_sub(TRIED_ON)).into_iter().map(|(it, _)| it).collect();
        Ok(Batch { items, until: None, more: 0 })
    }

    /// Do routine `n`: when it is still due, or for the person, who asked for it (`by_person`). It
    /// is on record as begun before anything is asked of the model, so a restart half way counts
    /// as a try.
    pub(crate) async fn do_routine(self: &Arc<Self>, n: i64, by_person: bool) -> Result<()> {
        // Before the routine is read: one paused or deleted after that stops this.
        let stops = self.state.routine_stops.times();
        let Some(r) = self.k.db.routine(n)?.filter(|r| r.state.kept()) else { return Ok(()) };
        let (t, mut batch) = if by_person {
            (None, self.routine_batch_now(&r)?)
        } else {
            let Some(due) = self.routine_due(&r)? else { return Ok(()) };
            (Some(due.t), due.batch)
        };
        let run = RoutineRun {
            id: new_id("a"),
            routine: n,
            slot: t.map(|t| t.slot),
            at: now_ms(),
            made_up: t.is_some_and(|t| t.made_up),
            items: batch.items.iter().map(|it| it.id.clone()).collect(),
            end: None,
        };
        let (l, back) = (self.k.language(), self.back_era());
        {
            let _acting = self.state.acting.lock().unwrap();
            if self.back_stopped(back) || self.state.routine_stops.stopped(stops) {
                return Ok(());
            }
            self.k.db.begin_routine_run(&run)?;
        }
        self.steward_changed();
        let by_items = matches!(r.terms.trigger, Trigger::Items { .. });
        let mut noted = vec![];
        let (outcome, words) = loop {
            let drafting = Drafting { era: stops, noted, ..Drafting::default() };
            if by_items && batch.items.is_empty() {
                let none = tr!(l, "还没有收进符合的内容", "Nothing that fits has come in yet");
                break if drafting.noted.is_empty() { (RoutineOutcome::Nothing, none) } else { drafting.end(l) };
            }
            match self.routine_wake(&r, &run, &batch, drafting).await {
                Ok(Woke::Over(drafting)) => break drafting.end(l),
                Ok(Woke::Lost(kept)) => noted = kept,
                Err(e) => {
                    // The page shows the words alone, with no details to open.
                    let known = e.chain().find_map(|e| e.downcast_ref::<Problem>()).cloned();
                    let words = known.map_or_else(|| format!("{e:#}"), |p| self.told_whole(p).line());
                    break (RoutineOutcome::Failed, words);
                }
            }
            batch.items = self.items_left(batch.items)?;
        };
        // Written as a tool writes, under `acting`: a consent withdrawn, or the routine paused or
        // deleted meanwhile, leaves no draft behind.
        let _acting = self.state.acting.lock().unwrap();
        let stopped = self.back_stopped(back) || self.state.routine_stops.stopped(stops);
        let (outcome, words) = if stopped { (RoutineOutcome::Stopped, String::new()) } else { (outcome, words) };
        let end = RoutineEnd { at: now_ms(), outcome, words, until: batch.until.filter(|_| outcome.done()) };
        let draft = (outcome == RoutineOutcome::Drafted).then(|| self.routine_message(&r, &run, &end));
        // Asked for in the app, it is in the app; asked for in a channel, it goes where what is not
        // asked for right then goes.
        let to = if r.via == Via::App { None } else { self.push_to()? };
        let drafted = RoutineDraftedLog { routine: n, name: r.terms.name.clone() };
        let activity = Activity::new(ActivityData::RoutineDrafted(drafted), None, end.at);
        self.k.db.end_routine_run(&run.id, &end, draft.as_ref().map(|m| (m, to, &activity)))?;
        if draft.is_some()
            && let Some(to) = to
        {
            self.queue_waiting(to)?;
        }
        self.steward_changed();
        Ok(())
    }

    /// The draft of `run` as the conversation keeps it.
    fn routine_message(&self, r: &Routine, run: &RoutineRun, end: &RoutineEnd) -> Message {
        Message {
            id: run.id.clone(),
            kind: MessageKind::Routine,
            text: end.words.clone(),
            at: end.at,
            via: r.via,
            images: vec![],
            files: vec![],
            forwarded: None,
            note: String::new(),
            looked: vec![],
            calls: vec![],
            pages: vec![],
        }
    }

    /// Those of `items` there still are.
    fn items_left(&self, items: Vec<Item>) -> Result<Vec<Item>> {
        let mut left = vec![];
        for it in items {
            if self.k.db.item(&it.id)?.is_some() {
                left.push(it);
            }
        }
        Ok(left)
    }

    /// Wake the agent for `run` of `r` on `batch`, to hand in what `drafting` takes.
    async fn routine_wake(
        self: &Arc<Self>,
        r: &Routine,
        run: &RoutineRun,
        batch: &Batch,
        drafting: Drafting,
    ) -> Result<Woke> {
        // By the clock, what this Mac holds is read first, so a report at five has the afternoon in
        // it; the accounts it looks into with its tools.
        if matches!(r.terms.trigger, Trigger::Schedule { .. }) {
            let collected = self.collect_by_rules(SourceKind::ALL, Pace::Now).await;
            janus_base::config::logged(collected, "collecting before a routine");
        }
        let prompt = self.routine_prompt(r, run, batch)?;
        let one = self.state.busy.lock().await;
        let mut wake = Wake::new(Task::Routine(drafting), Some(run.id.clone()), None);
        wake.note_seen(&batch.items);
        self.wake_held(&one, &mut wake, prompt).await?;
        let lost = wake.lost(&self.k.db)?;
        match wake.task {
            Task::Routine(d) if lost => Ok(Woke::Lost(d.noted)),
            Task::Routine(d) => Ok(Woke::Over(d)),
            _ => bail!("写草稿的唤醒变成了别的"),
        }
    }

    fn routine_prompt(&self, r: &Routine, run: &RoutineRun, batch: &Batch) -> Result<String> {
        let (l, c) = (self.k.language(), self.k.clock());
        let earlier: Vec<(String, String)> = self
            .k
            .db
            .routine_runs(r.n, true, EARLIER)?
            .into_iter()
            .filter_map(|u| {
                u.end.map(|e| (c.format(e.at, "%Y-%m-%d %H:%M"), janus_base::text::clip(&e.words, EARLIER_MAX)))
            })
            .collect();
        let since = self
            .k
            .db
            .routine_runs(r.n, false, 20)?
            .into_iter()
            .find(|u| u.id != run.id && u.done())
            .map(|u| c.format(u.at, "%Y-%m-%d %H:%M"));
        let items = match batch.items.is_empty() {
            true => None,
            false => Some((crate::agent::tools::item_lines(self, &batch.items, l)?, batch.more)),
        };
        Ok(prompts::doing(l, &r.terms, &self.routine_when(&r.terms.trigger, l)?, since.as_deref(), items, &earlier)
            + &self.follow_ups_text(l)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Place;

    fn item(source: &str, title: &str, body: &str) -> Item {
        Item {
            id: title.into(),
            source: source.into(),
            key: title.into(),
            title: title.into(),
            body: body.into(),
            summary: String::new(),
            at: 0,
            link: String::new(),
            place: Place::Whole,
        }
    }

    #[test]
    fn items_are_picked_by_source_and_any_word_whatever_the_case() {
        let it = item("gh", "Login page is blank", "登录之后一片空白");
        let words = |w: &[&str]| w.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert!(fits(&it, &[], &words(&["login"])) && fits(&it, &[], &words(&["注册", "登录"])));
        assert!(!fits(&it, &[], &words(&["注册"])));
        assert!(fits(&it, &["gh".into()], &[]) && !fits(&it, &["mail".into()], &words(&["login"])));
    }

    /// A batch never parts items that came in at the same moment: the next reads on from that
    /// moment and would skip the rest.
    #[test]
    fn a_batch_ends_between_two_moments() {
        let came = |n: usize, at: i64| (item("s", &format!("{n}"), ""), at);
        let few = batch_of(Came { fit: vec![came(1, 5)], to: 9 });
        assert_eq!((few.items.len(), few.until, few.more), (1, Some(9), 0));
        let mut many: Vec<_> = (0..BATCH + 1).map(|n| came(n, if n + 2 < BATCH { 1 } else { 2 })).collect();
        many.push(came(99, 3));
        let first = batch_of(Came { fit: many, to: 9 });
        assert_eq!((first.items.len(), first.until, first.more), (BATCH + 1, Some(2), 1));
    }

    /// What a wake handed in decides how it went: a draft first; nothing handed in is a failure.
    #[test]
    fn a_wake_that_hands_in_nothing_failed() {
        let l = Lang::Zh;
        assert_eq!(Drafting::default().end(l).0, RoutineOutcome::Failed);
        let mut d = Drafting::default();
        d.take(Tool::NothingToDraft, &json!({ "why": "没有新的合并" }), l).unwrap();
        assert!(d.take(Tool::WriteDraft, &json!({ "text": " " }), l).is_err());
        d.noted("回复 Ada");
        d.take(Tool::WriteDraft, &json!({ "text": "本周…" }), l).unwrap();
        assert_eq!(d.end(l), (RoutineOutcome::Drafted, "本周…".to_string()));
        let mut quiet = Drafting::default();
        quiet.take(Tool::NothingToDraft, &json!({ "why": "没有新的合并" }), l).unwrap();
        assert_eq!(quiet.end(l), (RoutineOutcome::Nothing, "没有新的合并".to_string()));
    }
}
