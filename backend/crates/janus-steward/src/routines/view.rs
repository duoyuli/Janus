//! The routines as the briefs page shows them (`view/briefs.rs` has its list) and as the conversation's agent
//! is told of them: when each is done, when next, how the last time went, and the drafts it wrote.

use super::*;
use crate::store::StewardDb;
use crate::store::channels::ChannelsDb;
use crate::store::routines::{RoutineOutcome, RoutineRun, RoutineRuns};
use janus_base::here;
use janus_base::problem::Problem;
use janus_base::text::Clock;

/// How many of its drafts the page offers, newest first.
const DRAFTS: usize = 200;

/// How a routine stands, as the page says it over its draft.
pub(crate) struct Stands {
    pub text: String,
    /// The last time went wrong.
    pub failed: bool,
    /// It is being written, or in line for it.
    pub busy: bool,
}

impl Steward {
    /// When a routine by the clock is done next: 「明天 17:00」; none for one by items.
    fn routine_next(&self, t: &Trigger, l: Lang) -> Option<String> {
        let Trigger::Schedule { cron } = t else { return None };
        let next = Schedule { cron: cron.clone() }.upcoming(now_ms(), 1, &self.k.time_zone());
        Some(self.k.clock().date_time(*next.first()?, l))
    }

    /// `routine_next` in words: 「下次：明天 17:00」.
    pub(crate) fn routine_next_words(&self, t: &Trigger, l: Lang) -> Option<String> {
        self.routine_next(t, l).map(|at| tr!(l, "下次：{at}", "Next: {at}"))
    }

    /// The routines and the proposals waiting, as the conversation's agent is told of them before
    /// each message; that there are none too, so it does not go by what was said before.
    pub(crate) fn routines_text(&self, l: Lang) -> Result<String> {
        let all = self.k.db.routines()?;
        if all.is_empty() {
            return Ok(tr!(
                l,
                "\n\n用户让你定期写的：没有。",
                "\n\nWhat the person asked you to keep writing: nothing."
            ));
        }
        let mut lines = vec![];
        for r in &all {
            let RoutineTerms { name, trigger, look, deliver } = &r.terms;
            let when = self.routine_when(trigger, l)?;
            let state = match (r.state, r.replaces) {
                (RoutineState::Proposed, None) => tr!(l, "提议，等用户同意", "proposed, waits for the person"),
                (RoutineState::Proposed, Some(n)) => {
                    tr!(l, "改编号 {n} 的提议，等用户同意", "a change of number {n}, waits for the person")
                }
                (RoutineState::Paused, _) => tr!(l, "已暂停", "paused"),
                _ => match self.routine_next_words(trigger, l) {
                    Some(next) => tr!(l, "有效；{next}", "on; {next}"),
                    None => tr!(l, "有效", "on"),
                },
            };
            lines.push(tr!(
                l,
                "- 编号 {}「{name}」（{state}）：{when}；看什么：{look}；写成：{deliver}",
                "- Number {} \"{name}\" ({state}): {when}; looks at: {look}; writes: {deliver}",
                r.n
            ));
        }
        Ok(tr!(l, "\n\n用户让你定期写的：\n{}", "\n\nWhat the person asked you to keep writing:\n{}", lines.join("\n")))
    }

    /// The routines and the proposals waiting, as the briefs page opens them, and what a change of one
    /// picks from.
    pub(crate) fn routines_view(&self, all: &[Routine], sources: &[Source], c: &Clock, l: Lang) -> Result<Value> {
        let (mut list, mut proposals) = (vec![], vec![]);
        for r in all {
            if r.state == RoutineState::Proposed {
                proposals.push(self.proposal_row(r, c, l)?);
            } else {
                list.push(self.routine_row(r, l)?);
            }
        }
        let picked: Vec<Value> =
            sources.iter().filter(|s| collects(s)).map(|s| json!({ "id": s.id, "label": s.label(l) })).collect();
        Ok(json!({
            "list": list,
            "proposals": proposals,
            // The sources a routine by items may be for.
            "sources": picked,
            // The minutes the form offers for "every few minutes": those not too often.
            "minutes": words::MINUTE_CHOICES.iter().filter(|m| i64::from(**m) * 60_000 >= EVERY_MIN).collect::<Vec<_>>(),
            // How another is asked for: in the conversation, in a sentence of the person's own.
            "add": {
                "title": tr!(l, "想让它定期写什么？", "What should it write for you?"),
                "note": tr!(
                    l,
                    "在对话里用一句话告诉它就行。它写好打算给你看，你同意才开始。比如：",
                    "Tell it in the conversation, in a sentence. It shows you its plan, and starts once you agree. For example:"
                ),
                "examples": [
                    tr!(l, "每周五帮我把这周合并的改动写成周报", "Every Friday, write up what was merged this week"),
                    tr!(l, "有新的 issue 提到登录，就起草一份回复", "When a new issue mentions signing in, draft a reply"),
                    tr!(l, "每月 1 日总结上个月读了什么", "On the 1st of each month, sum up what I read last month"),
                ],
            },
            "note": tr!(
                l,
                "它到时候写好，放在这里和对话里。它只写，不发送，也不派活；没有值得写的就不打扰你。",
                "It writes when the time comes and puts it here and in the conversation. It only writes: it sends nothing and dispatches nothing, and with nothing worth writing it leaves you alone."
            ),
        }))
    }

    fn proposal_row(&self, p: &Routine, c: &Clock, l: Lang) -> Result<Value> {
        let changes = match p.replaces {
            Some(n) => self.k.db.routine(n)?.map(|r| tr!(l, "改「{}」", "Changes \"{}\"", r.terms.name)),
            None => None,
        };
        Ok(json!({
            "n": p.n,
            "name": p.terms.name,
            // The routine it changes, which the page goes on to once the person agrees.
            "replaces": p.replaces,
            "changes": changes,
            "when": self.routine_when(&p.terms.trigger, l)?,
            "look": p.terms.look,
            "deliver": p.terms.deliver,
            "next": self.routine_next_words(&p.terms.trigger, l),
            "at": c.date_time(p.created_at, l),
            // The person's message it was proposed for: the conversation shows it after that.
            "said": p.said,
        }))
    }

    fn routine_row(&self, r: &Routine, l: Lang) -> Result<Value> {
        let shape = match &r.terms.trigger {
            Trigger::Schedule { cron } => Some(words::shape(cron)),
            Trigger::Items { .. } => None,
        };
        Ok(json!({
            "n": r.n,
            "name": r.terms.name,
            "state": r.state,
            "when": self.routine_when(&r.terms.trigger, l)?,
            // What the form changes, sent back whole.
            "trigger": r.terms.trigger,
            "shape": shape,
            "look": r.terms.look,
            "deliver": r.terms.deliver,
            "next": match r.state {
                RoutineState::Paused => None,
                _ => self.routine_next_words(&r.terms.trigger, l),
            },
        }))
    }

    /// How `r` stands: that it is being written, how the last time went unless it wrote a draft, which says
    /// so itself, or when the first comes.
    pub(crate) fn routine_stands_words(&self, r: &Routine, c: &Clock, l: Lang) -> Result<Option<Stands>> {
        let busy = |text: String| Ok(Some(Stands { text, failed: false, busy: true }));
        match self.routine_queued(r.n) {
            Some(true) => return busy(tr!(l, "正在写…", "Writing…")),
            Some(false) => return busy(tr!(l, "排着，就要写了…", "In line…")),
            None => {}
        }
        let stands = self.k.db.routine_stands(r.n, r.since)?;
        let Some(run) = &stands.last else {
            let text = match (r.state, self.routine_next(&r.terms.trigger, l)) {
                (RoutineState::Paused, _) => {
                    tr!(l, "还没写过，打开开关后才会写", "Nothing yet; it writes once turned on")
                }
                (_, Some(at)) => tr!(l, "还没写过，第一次：{at}", "Nothing yet; the first comes {at}"),
                (_, None) => tr!(
                    l,
                    "还没写过，收进符合的内容时写第一份",
                    "Nothing yet; the first comes when something that fits comes in"
                ),
            };
            return Ok(Some(Stands { text, failed: false, busy: false }));
        };
        let at = c.date_time_within(run.at, l);
        let outcome = run.end.as_ref().map(|e| (e.outcome, e.words.as_str()));
        let text = match outcome {
            Some((RoutineOutcome::Drafted, _)) => return Ok(None),
            Some((RoutineOutcome::Noted, words)) => {
                let noted = words.lines().collect::<Vec<_>>().join(l.pick("、", "; "));
                tr!(
                    l,
                    "最近一次（{at}）没写草稿，记了跟进：{noted}",
                    "The last time ({at}): no draft, follow-ups noted: {noted}"
                )
            }
            Some((RoutineOutcome::Nothing, why)) => {
                let why = why.trim_end_matches('。');
                tr!(l, "最近一次（{at}）没有值得写的：{why}", "The last time ({at}): nothing worth writing: {why}")
            }
            Some((RoutineOutcome::Stopped, _)) => {
                tr!(l, "最近一次（{at}）中途停下了", "The last time ({at}): stopped midway")
            }
            Some((RoutineOutcome::Failed, _)) | None => {
                let why = match outcome {
                    Some((_, words)) => Problem::failure(words, l).title,
                    None => tr!(l, "写到一半，Janus 退出了", "Janus quit halfway"),
                };
                let why = why.trim_end_matches(['。', '.']);
                let first = tr!(l, "上次没写成：{at}，{why}", "The last one failed ({at}): {why}");
                match self.again_words(r, run, &stands, l) {
                    Some(again) => tr!(l, "{first}。{again}", "{first}. {again}"),
                    None => first,
                }
            }
        };
        let failed = outcome.is_none_or(|(o, _)| o == RoutineOutcome::Failed);
        Ok(Some(Stands { text, failed, busy: false }))
    }

    /// When a time that came to nothing is made up for (`janus_kernel::when`); none for a paused
    /// routine.
    fn again_words(&self, r: &Routine, run: &RoutineRun, stands: &RoutineRuns, l: Lang) -> Option<String> {
        if r.state != RoutineState::Active {
            return None;
        }
        let Some(slot) = run.slot else {
            return Some(tr!(l, "可以再点「现在写一份」。", "Click Write One Now to try again."));
        };
        let done = match r.terms.trigger {
            Trigger::Schedule { .. } => stands.done_at,
            Trigger::Items { .. } => None,
        };
        Some(match (self.k.opening.would_be_due(slot, done, stands.failed.as_ref()), &r.terms.trigger) {
            (true, _) => here!(
                l,
                "下次打开 Janus，或 Mac 从睡眠中醒来时，会补写一次。",
                "It is written once more the next time you open Janus or the Mac wakes."
            ),
            (false, Trigger::Schedule { .. }) => {
                tr!(l, "到下次的时间照常写。", "It is written again at its next time.")
            }
            (false, Trigger::Items { .. }) => tr!(
                l,
                "再收进符合的内容时，连这次的一起写。",
                "It is written with these too when something more that fits comes in."
            ),
        })
    }

    /// The drafts of routine `n`, newest first, and the one the page shows whole: `picked`, else the newest;
    /// null before the first. None once the routine is gone.
    pub fn routine_drafts_view(&self, n: i64, picked: Option<&str>, l: Lang) -> Result<Option<Value>> {
        let Some(r) = self.k.db.routine(n)?.filter(|r| r.state.kept()) else { return Ok(None) };
        let c = self.k.clock();
        let drafts = self.k.db.routine_drafts(n, DRAFTS)?;
        let day = |at: i64| c.day(at, l);
        let days: Vec<Value> = drafts
            .iter()
            .enumerate()
            .map(|(i, (id, at))| {
                let beside = [i.checked_sub(1), Some(i + 1)].into_iter().flatten().filter_map(|j| drafts.get(j));
                // Two of a day are told apart by their time.
                let label = match beside.into_iter().any(|(_, other)| day(*other) == day(*at)) {
                    true => c.date_time(*at, l),
                    false => day(*at),
                };
                json!({ "id": id, "day": label, "weekday": c.weekday(*at, l) })
            })
            .collect();
        let of = |id: &str| -> Result<Option<RoutineRun>> {
            Ok(self.k.db.routine_draft(id)?.filter(|run| run.routine == n))
        };
        let shown = match picked.map(of).transpose()?.flatten() {
            Some(run) => Some(run),
            None => drafts.first().map(|(id, _)| of(id)).transpose()?.flatten(),
        };
        let draft = shown.map(|run| self.draft_view(&r, &run, &c, l)).transpose()?;
        Ok(Some(json!({ "days": days, "draft": draft })))
    }

    fn draft_view(&self, r: &Routine, run: &RoutineRun, c: &Clock, l: Lang) -> Result<Value> {
        let Some(end) = &run.end else { bail!("还没写完") };
        let mut facts = vec![];
        if run.slot.is_none() {
            facts.push(tr!(l, "你让它写的", "you asked for it"));
        } else if run.made_up {
            facts.push(tr!(l, "补写的", "made up for"));
        }
        if run.slot.is_some() {
            facts.extend(self.came_in(&run.items, l)?);
        }
        // Clearing the conversation takes it from there; it stays here.
        if self.k.db.has_message(&run.id)? {
            facts.push(tr!(l, "也放进了对话", "also in the conversation"));
        }
        if let Some(sent) = self.k.db.outbox(&run.id)? {
            facts.push(crate::view::brief_delivery(sent, l));
        }
        let when = format!("{} {}", c.weekday(end.at, l), c.time(end.at));
        let day = c.day_within(end.at, l);
        Ok(json!({
            "id": run.id,
            "title": tr!(l, "{day}的「{}」", "“{}” of {day}", r.terms.name),
            "meta": match facts.is_empty() {
                true => when,
                false => format!("{when} · {}", facts.join(l.pick("，", ", "))),
            },
            "text": end.words,
        }))
    }

    /// Which items a draft was written for: the first by its title, and how many. None for those that are gone.
    fn came_in(&self, items: &[String], l: Lang) -> Result<Option<String>> {
        let mut titles = vec![];
        for id in items {
            titles.extend(
                self.k.db.item(id)?.map(|it| janus_base::text::one_line(&it.title, 40)).filter(|t| !t.is_empty()),
            );
        }
        Ok(titles.first().map(|first| match titles.len() {
            1 => tr!(l, "因为收到「{first}」", "because “{first}” came in"),
            n => match l {
                Lang::Zh => format!("因为收到「{first}」等 {n} 条"),
                Lang::En => format!("because “{first}” and {} more came in", n - 1),
            },
        }))
    }
}
