//! The view's service (`Views`): each record's fold, kept at the newest event read and brought up
//! to date on the next ask, or read from the log at a replayed position, and its usage ledger:
//! what the record pages, a retracted message, a run's usage and the other parts' questions
//! through `janus_ports::RecordViews` are read from, for a goal run and a Solo alike.

use super::handed::Seen;
use super::{Fold, Folds, QuotaNow, RunState, Words, fold, last_from_person, retractable};
use anyhow::Result;
use janus_agents::quota::view::resets_line;
use janus_agents::quota::{choices, suggested};
use janus_agents::usage::{Ledger, Running};
use janus_base::lang::Lang;
use janus_kernel::Kernel;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_kernel::told::{Happened, Listener};
use janus_model::inbox::RecordEntries;
use janus_model::pending::{LoggedPause, RecordAsks};
use janus_model::run::glance::{GoalGlance, SubtaskGlance};
use janus_model::session::message::{LastSaid, WaitingSaid};
use janus_session::quota::needs;
use janus_session::{Member, RecordSnapshot};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// What a record's log comes to for the person, kept for the records someone asked about. The
/// service holds it (`app.views`) and hands it to the parts that ask through the ports
/// (`RecordViews`, the session layer's `SaidSource`); it forgets a record when the record is
/// gone (`Happened::Gone`).
pub struct Views {
    pub(crate) k: Arc<Kernel>,
    pub(crate) folds: Folds,
    /// What the steward's conversation shows of the records no longer in memory.
    pub(crate) seen: Mutex<HashMap<String, Seen>>,
}

impl Views {
    pub fn new(k: Arc<Kernel>) -> Arc<Views> {
        Arc::new(Views { k, folds: Folds::default(), seen: Mutex::default() })
    }

    /// `with` over record `id`'s fold, brought up to its newest stored event first. The fold is
    /// not copied.
    pub fn current<R>(&self, id: &str, with: impl FnOnce(&Fold) -> R) -> Result<R> {
        self.folds.current(id, |after| self.k.db.events(id, after), with)
    }

    fn forget(&self, id: &str) {
        self.folds.forget(id);
        self.seen.lock().unwrap().remove(id);
    }

    /// Forget the records `keep` does not name, but for the few last asked about (`Folds::RECENT`):
    /// the inbox keeps the ones it reads.
    pub fn keep_only(&self, keep: &HashSet<String>) {
        self.folds.keep_only(keep);
    }

    /// Run `id`'s usage ledger, up to and including seq `until` (all of it without); `None` when
    /// there is no such run. The whole log is read only for a replayed position, or when the
    /// running ledger must be made again (`usage::Running`). A live page asks with `until` its
    /// newest event: that is the kept fold's position, and its running ledger answers.
    pub fn usage_ledger(&self, id: &str, until: Option<i64>) -> Result<Option<Ledger>> {
        if self.k.db.record(id)?.is_none() {
            return Ok(None);
        }
        let ledger = self.folds.current_mut(
            id,
            |after| self.k.db.events(id, after),
            |f| -> Result<Option<Ledger>> {
                // Events written since the position asked for: the ledger at it is not this one.
                if until.is_some_and(|until| until != f.seq()) {
                    return Ok(None);
                }
                if let Some(l) = f.usage.ledger() {
                    return Ok(Some(l));
                }
                // Made again from the log up to the fold's own position, and kept: exactly the
                // ledger asked for, and the next ask (the live page's always names a position)
                // reads it instead of the whole log again.
                f.usage = Running::of(&self.k.db.events_until(id, f.seq())?);
                Ok(f.usage.ledger())
            },
        )??;
        if let Some(ledger) = ledger {
            return Ok(Some(ledger));
        }
        let events = match until {
            Some(until) => self.k.db.events_until(id, until)?,
            None => self.k.db.events(id, 0)?,
        };
        Ok(Some(janus_agents::usage::ledger(&events)))
    }

    /// Record `id`'s fold up to and including seq `until`.
    pub fn fold_until(&self, id: &str, until: i64) -> Result<Fold> {
        Ok(fold(&self.k.db.events_until(id, until)?))
    }

    /// Fill in `words` how those of record `row` that wait for quota in `state` can go on now
    /// (`Words::quota`).
    pub(crate) fn quota_choices(&self, row: &RecordRow, state: &RunState, words: &mut Words) -> Result<()> {
        if state.quota.is_empty() {
            return Ok(());
        }
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        for wait in &state.quota {
            let on: Vec<&Member> = snapshot.members().iter().filter(|m| wait.members.contains(&m.id)).collect();
            let able = choices(&self.k, &wait.agent, &needs(&on, row.kind.owner()), words.lang)?;
            let best = suggested(&self.k, &wait.agent, &able)?;
            let resets = resets_line(&self.k, &wait.agent, &wait.agent_name, &self.k.clock(), words.lang)?;
            words.quota.insert(wait.key.clone(), QuotaNow { choices: able, suggested: best, resets });
        }
        Ok(())
    }

    /// `with` over record `id`'s fold now, or at seq `until`; `None` when there is no such record.
    pub fn with_fold<R>(&self, id: &str, until: Option<i64>, with: impl FnOnce(&Fold) -> R) -> Result<Option<R>> {
        if self.k.db.record(id)?.is_none() {
            return Ok(None);
        }
        Ok(Some(match until {
            Some(until) => with(&self.fold_until(id, until)?),
            None => self.current(id, with)?,
        }))
    }
}

impl janus_ports::RecordViews for Views {
    /// Its state as its page shows it: the subtasks' states in `l`, the lead's last reply.
    fn goal_glance(&self, id: &str, l: Lang) -> Result<Option<GoalGlance>> {
        let Some(row) = self.k.db.record(id)? else { return Ok(None) };
        let words = Words::of(l, &row.snapshot, self.k.time_zone());
        let state = self.current(id, |f| {
            let mut state = f.state.clone();
            words.pills(&mut state);
            state
        })?;
        let snapshot = janus_session::RecordSnapshot::of(&row.snapshot).unwrap_or_default();
        let name = |id: &str| snapshot.members().iter().find(|m| m.id == id).map(|m| m.name.clone());
        let subtasks = state
            .subtasks
            .into_iter()
            .map(|t| SubtaskGlance {
                state: t.pill.map(|p| p.text).unwrap_or_default(),
                title: t.title,
                who: name(&t.member).unwrap_or_default(),
                result: t.summary,
            })
            .collect();
        Ok(Some(GoalGlance {
            goal: state.run.goal_now.unwrap_or(state.run.goal),
            subtasks,
            lead_said: state.lead_reply.map(|r| r.text),
        }))
    }

    /// The same rule as the service's memory (`RecordStatus::holds_pause`): Janus's own pause
    /// first, as it says for which sessions.
    fn pause(&self, id: &str) -> Result<Option<LoggedPause>> {
        self.current(id, |f| match f.janus_paused() {
            Some(causes) => Some(LoggedPause::Janus(causes)),
            None => f.state.run.paused.then_some(LoggedPause::Person),
        })
    }

    fn usage_ledger(&self, id: &str, until: Option<i64>) -> Result<Option<Ledger>> {
        Views::usage_ledger(self, id, until)
    }

    fn asks(&self, row: &RecordRow, live: bool, l: Lang) -> Result<RecordAsks> {
        let asks = self.asks_of(row, live, l)?;
        Ok(RecordAsks { pending: asks.pending, delivered: asks.result.map(|r| r.d) })
    }

    fn inbox_entries(&self, row: &RecordRow, project_name: String, live: bool, l: Lang) -> Result<RecordEntries> {
        self.record_entries(row, project_name, live, l)
    }

    fn keep_only(&self, keep: &HashSet<String>) {
        Views::keep_only(self, keep);
    }
}

/// What the person said last in a conversation, read off the record's fold, for the session layer
/// to take it back.
impl janus_session::SaidSource for Views {
    fn last_said(&self, record_id: &str, subtask: Option<&str>, member: Option<&str>) -> Result<Option<LastSaid>> {
        let said = self.with_fold(record_id, None, |f| {
            let msg = last_from_person(&f.state, subtask, member)?.clone();
            let retractable = retractable(&f.state, subtask, member).is_some();
            // What titles a chat is the first message the person did not take back.
            let first = super::waiting::first_said(&f.state, &msg);
            Some(LastSaid { msg, retractable, first })
        })?;
        Ok(said.flatten())
    }

    fn waiting(
        &self,
        record_id: &str,
        id: &str,
        subtask: Option<&str>,
        member: Option<&str>,
    ) -> Result<Option<WaitingSaid>> {
        Ok(self.with_fold(record_id, None, |f| super::waiting::said(&f.state, id, subtask, member))?.flatten())
    }
}

/// A record that is gone takes its fold with it; one whose log was rewritten is folded again.
impl Listener for Views {
    fn heard(&self, what: Happened<'_>) {
        match what {
            Happened::Gone(row) => self.forget(&row.id),
            Happened::BecameGoal(id) => self.forget(id),
            _ => {}
        }
    }
}
