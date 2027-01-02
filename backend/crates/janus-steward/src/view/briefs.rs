//! The list of the briefs page: the daily brief, what the steward proposes to write besides, waiting for the
//! person, and what they agreed to, each with when it is written and how it stands.

use super::*;
use crate::store::routines::{Routine, RoutineState};
use janus_base::wire_enum;

wire_enum! {
    /// What a row of the list is.
    pub enum BriefKind {
        Daily = "daily",
        /// A routine proposed, or a change of one, which waits for the person.
        Proposal = "proposal",
        Routine = "routine",
    }
}

/// How a row stands, as its small line begins or ends with it.
struct Row<'a> {
    kind: BriefKind,
    n: Option<i64>,
    name: &'a str,
    when: String,
    on: bool,
    fresh: bool,
    can_write: bool,
    stands: Option<crate::routines::Stands>,
}

impl Row<'_> {
    fn view(self, l: Lang) -> Value {
        let Row { kind, n, name, when, on, fresh, can_write, stands } = self;
        let failed = stands.as_ref().is_some_and(|s| s.failed);
        let line = match &stands {
            _ if kind == BriefKind::Proposal => tr!(l, "等你同意", "Waiting for your OK"),
            Some(s) if s.busy => s.text.clone(),
            _ => {
                let failed = failed.then(|| tr!(l, "上次没写成", "The last one failed"));
                let off = (!on).then(|| tr!(l, "已暂停", "Paused"));
                [failed, Some(when.clone()), off].into_iter().flatten().collect::<Vec<_>>().join(" · ")
            }
        };
        json!({
            "kind": kind,
            "n": n,
            "name": name,
            "when": when,
            "line": line,
            "on": on,
            // Something of it the person has not looked at.
            "fresh": fresh,
            "failed": failed,
            "canWrite": can_write,
            "note": stands.map(|s| json!({ "text": s.text, "ok": !s.failed, "busy": s.busy })),
        })
    }
}

impl Steward {
    /// The rows, in the order the page lists them.
    pub(super) fn brief_rows(
        &self,
        s: &crate::Settings,
        routines: &[Routine],
        sources: bool,
        c: &Clock,
        l: Lang,
    ) -> Result<Vec<Value>> {
        let (daily, unseen) = self.k.db.briefs_unseen()?;
        let mut rows = vec![
            Row {
                kind: BriefKind::Daily,
                n: None,
                name: &tr!(l, "每日简报", "Daily Brief"),
                when: tr!(l, "每天 {}", "Daily at {}", s.brief_at.text()),
                on: s.brief_on,
                fresh: daily,
                can_write: sources && !self.state.briefing.is_up(),
                stands: self.daily_stands(c, l)?,
            }
            .view(l),
        ];
        // What waits for the person comes first.
        let (proposed, kept): (Vec<&Routine>, Vec<&Routine>) =
            routines.iter().partition(|r| r.state == RoutineState::Proposed);
        for r in proposed {
            let row = Row {
                kind: BriefKind::Proposal,
                n: Some(r.n),
                name: &r.terms.name,
                when: self.routine_when(&r.terms.trigger, l)?,
                on: true,
                fresh: false,
                can_write: false,
                stands: None,
            };
            rows.push(row.view(l));
        }
        for r in kept {
            let stands = self.routine_stands_words(r, c, l)?;
            let row = Row {
                kind: BriefKind::Routine,
                n: Some(r.n),
                name: &r.terms.name,
                when: self.routine_when(&r.terms.trigger, l)?,
                on: r.state == RoutineState::Active,
                fresh: unseen.contains(&r.n),
                can_write: !stands.as_ref().is_some_and(|s| s.busy),
                stands,
            };
            rows.push(row.view(l));
        }
        Ok(rows)
    }

    /// How today's brief stands: that it is being written or in line, that there was nothing new to write, or
    /// that it went wrong.
    fn daily_stands(&self, c: &Clock, l: Lang) -> Result<Option<crate::routines::Stands>> {
        let front = self.state.doing.lock().unwrap().front_job();
        if self.state.briefing.is_up() {
            let text = match (front, self.state.talking.waits.borrow().fault) {
                (Some(Job::Brief), Some(fault)) => fault.waiting(l).into(),
                (Some(Job::Brief), None) => tr!(l, "正在写…", "Writing…"),
                _ => tr!(l, "排着，就要写了…", "In line…"),
            };
            return Ok(Some(crate::routines::Stands { text, failed: false, busy: true }));
        }
        if let Some(at) = self.brief_left_out()? {
            let at = c.date_time_within(at, l);
            let text = tr!(l, "{at} 看过了，没有新情况", "Looked {at}: nothing new");
            return Ok(Some(crate::routines::Stands { text, failed: false, busy: false }));
        }
        let Some(p) = self.failed_as(&[Job::Brief], |p| self.told_whole(p), c, l) else { return Ok(None) };
        let title = p.title.trim_end_matches(['。', '.']);
        let text = match p.fix.is_empty() {
            true => title.to_string(),
            false => tr!(l, "{title}。{}", "{title}. {}", p.fix),
        };
        Ok(Some(crate::routines::Stands { text, failed: true, busy: false }))
    }
}
