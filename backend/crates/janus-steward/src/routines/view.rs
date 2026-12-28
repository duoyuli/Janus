//! The routines as the app shows them and as the conversation's agent is told of them: when each is
//! done, when next, what came of the last time, and the times before it with the drafts whole.

use super::*;
use crate::store::routines::{RoutineOutcome, RoutineRun, RoutineRuns};
use janus_base::here;
use janus_base::problem::Problem;
use janus_base::text::Clock;

/// How many of its times a routine's history shows.
const HISTORY: usize = 20;

impl Steward {
    /// When a routine by the clock is done next: 「下次：明天 17:00」; none for one by items.
    pub(crate) fn routine_next_words(&self, t: &Trigger, l: Lang) -> Option<String> {
        let Trigger::Schedule { cron } = t else { return None };
        let next = Schedule { cron: cron.clone() }.upcoming(now_ms(), 1, &self.k.time_zone());
        let at = self.k.clock().date_time(*next.first()?, l);
        Some(tr!(l, "下次：{at}", "Next: {at}"))
    }

    /// The routines and the proposals waiting, as the conversation's agent is told of them before
    /// each message; that there are none too, so it does not go by what was said before.
    pub(crate) fn routines_text(&self, l: Lang) -> Result<String> {
        let all = self.k.db.routines()?;
        if all.is_empty() {
            return Ok(tr!(l, "\n\n例行：没有。", "\n\nRoutines: none."));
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
                "- 编号 {}「{name}」（{state}）：{when}；看什么：{look}；交什么：{deliver}",
                "- Number {} \"{name}\" ({state}): {when}; looks at: {look}; writes: {deliver}",
                r.n
            ));
        }
        Ok(tr!(l, "\n\n例行：\n{}", "\n\nRoutines:\n{}", lines.join("\n")))
    }

    /// The app's 「例行」 page: the routines, the proposals waiting, and what a change of one picks
    /// from.
    pub(crate) fn routines_view(&self, sources: &[Source], c: &Clock, l: Lang) -> Result<Value> {
        let (mut list, mut proposals) = (vec![], vec![]);
        for r in self.k.db.routines()? {
            if r.state == RoutineState::Proposed {
                proposals.push(self.proposal_row(&r, c, l)?);
            } else {
                list.push(self.routine_row(&r, c, l)?);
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
            "empty": tr!(
                l,
                "还没有例行。在对话里告诉管家以后都要做的事，比如「每周五帮我把这周合并的改动写成周报草稿」「有新的 GitHub issue 提到登录就起草一份回复」。",
                "No routines yet. Tell the steward in the conversation what to do from now on, as in \"every Friday, draft a weekly report of what was merged\" or \"when a new GitHub issue mentions signing in, draft a reply\"."
            ),
            "note": tr!(
                l,
                "你交代一次，管家到时候起草好，放进对话。它只写草稿，不发送，也不派活；没有值得写的就不打扰你。",
                "Ask once, and the steward drafts when the time comes and puts it into the conversation. It only drafts: it sends nothing and dispatches nothing, and with nothing worth writing it leaves you alone."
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

    fn routine_row(&self, r: &Routine, c: &Clock, l: Lang) -> Result<Value> {
        let stands = self.k.db.routine_stands(r.n, r.since)?;
        let under_way = self.routine_queued(r.n);
        let doing = under_way.map(|begun| match begun {
            true => tr!(l, "正在做…", "Working on it…"),
            false => tr!(l, "排着，就要做了…", "In line…"),
        });
        let last = match &stands.last {
            // The one under way is `doing`, not what came of the last.
            Some(run) if run.end.is_none() && under_way == Some(true) => None,
            Some(run) => Some(json!({
                "text": self.last_words(r, run, &stands, c, l),
                "ok": run.end.as_ref().is_some_and(|e| e.outcome != RoutineOutcome::Failed),
            })),
            None => None,
        };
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
                RoutineState::Paused => Some(tr!(l, "已暂停", "Paused")),
                _ => self.routine_next_words(&r.terms.trigger, l),
            },
            "last": last,
            "doing": doing,
        }))
    }

    /// What came of `run`, the last time `r` was done, and when it is tried again if it went wrong.
    fn last_words(&self, r: &Routine, run: &RoutineRun, stands: &RoutineRuns, c: &Clock, l: Lang) -> String {
        let at = c.date_time(run.at, l);
        let came = came_of(run, l);
        let failed = run.end.as_ref().is_none_or(|e| e.outcome == RoutineOutcome::Failed);
        let again = self.again_words(r, run, stands, l).filter(|_| failed);
        let first = tr!(l, "上次：{at}，{came}", "Last: {at}, {came}");
        match again {
            Some(again) => tr!(l, "{first}。{again}", "{first}. {again}"),
            None => first,
        }
    }

    /// When a time that came to nothing is made up for (`janus_kernel::when`); none for a paused
    /// routine.
    fn again_words(&self, r: &Routine, run: &RoutineRun, stands: &RoutineRuns, l: Lang) -> Option<String> {
        if r.state != RoutineState::Active {
            return None;
        }
        let Some(slot) = run.slot else {
            return Some(tr!(l, "可以再点「现在做一次」。", "Click Do It Now to try again."));
        };
        let done = match r.terms.trigger {
            Trigger::Schedule { .. } => stands.done_at,
            Trigger::Items { .. } => None,
        };
        Some(match (self.k.opening.would_be_due(slot, done, stands.failed.as_ref()), &r.terms.trigger) {
            (true, _) => here!(
                l,
                "下次打开 Janus，或 Mac 从睡眠中醒来时，会补做一次。",
                "It is done once more the next time you open Janus or the Mac wakes."
            ),
            (false, Trigger::Schedule { .. }) => tr!(l, "到下次的时间照常做。", "It is done again at its next time."),
            (false, Trigger::Items { .. }) => tr!(
                l,
                "再收进符合的内容时，连这次的一起做。",
                "It is done with these too when something more that fits comes in."
            ),
        })
    }

    /// The times routine `n` was done, newest first: when, why then, what came of it, and the
    /// draft whole.
    pub fn routine_history(&self, n: i64, l: Lang) -> Result<Value> {
        self.kept_routine(n)?;
        let c = self.k.clock();
        let runs = self.k.db.routine_runs(n, false, HISTORY)?;
        let under_way = self.routine_queued(n) == Some(true);
        let rows: Vec<Value> = runs
            .iter()
            .enumerate()
            .filter(|(i, run)| !(*i == 0 && under_way && run.end.is_none()))
            .map(|(_, run)| {
                let how = match (run.slot, run.made_up) {
                    (None, _) => tr!(l, "你点的", "You asked"),
                    (Some(_), true) => tr!(l, "补做", "Made up"),
                    (Some(_), false) => tr!(l, "自动", "On its own"),
                };
                let draft = run.end.as_ref().filter(|e| e.outcome == RoutineOutcome::Drafted).map(|e| &e.words);
                json!({
                    "id": run.id,
                    "at": c.date_time(run.at, l),
                    "how": how,
                    "text": came_of(run, l),
                    "ok": run.end.as_ref().is_some_and(|e| e.outcome != RoutineOutcome::Failed),
                    "draft": draft,
                })
            })
            .collect();
        Ok(json!({ "runs": rows, "empty": tr!(l, "还没做过", "Not done yet") }))
    }
}

/// What came of one time, in a line.
fn came_of(run: &RoutineRun, l: Lang) -> String {
    let Some(end) = &run.end else {
        return tr!(l, "做到一半，Janus 退出了", "Janus quit halfway");
    };
    match end.outcome {
        RoutineOutcome::Drafted => tr!(l, "写了草稿", "wrote a draft"),
        RoutineOutcome::Noted => {
            let noted = end.words.lines().collect::<Vec<_>>().join(l.pick("、", "; "));
            tr!(l, "没写草稿，记了跟进：{noted}", "no draft, follow-ups noted: {noted}")
        }
        RoutineOutcome::Nothing => tr!(l, "没有要写的：{}", "nothing to write: {}", end.words.trim_end_matches('。')),
        RoutineOutcome::Failed => {
            let why = Problem::failure(&end.words, l).title;
            tr!(l, "没做成：{}", "failed: {}", why.trim_end_matches(['。', '.']))
        }
        RoutineOutcome::Stopped => tr!(l, "中途停下了", "stopped midway"),
    }
}
