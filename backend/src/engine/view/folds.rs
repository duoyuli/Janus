//! A record's fold read from its log, now or at a replayed position, and its usage ledger: what
//! the views, a retracted message and the run's usage are read from, for a goal run and a Solo
//! alike.

use super::{Fold, fold};
use crate::app::App;
use anyhow::Result;
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::session::message::LastSaid;

impl App {
    /// Run `id`'s usage ledger, up to and including seq `until` (all of it without); `None` when
    /// there is no such run. The whole log is read only for a replayed position, or when the
    /// running ledger must be made again (`usage::Running`). A live page asks with `until` its
    /// newest event: that is the kept fold's position, and its running ledger answers.
    pub fn usage_ledger(&self, id: &str, until: Option<i64>) -> Result<Option<janus_agents::usage::Ledger>> {
        if self.k.db.record(id)?.is_none() {
            return Ok(None);
        }
        let ledger = self.views.current_mut(
            id,
            |after| self.k.db.events(id, after),
            |f| -> Result<Option<janus_agents::usage::Ledger>> {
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
                f.usage = janus_agents::usage::Running::of(&self.k.db.events_until(id, f.seq())?);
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

    /// Run `id`'s fold up to and including seq `until`.
    pub(crate) fn fold_until(&self, id: &str, until: i64) -> Result<Fold> {
        Ok(fold(&self.k.db.events_until(id, until)?))
    }

    /// `with` over run `id`'s fold now, or at seq `until`; `None` when there is no such run.
    pub fn with_fold<R>(&self, id: &str, until: Option<i64>, with: impl FnOnce(&Fold) -> R) -> Result<Option<R>> {
        if self.k.db.record(id)?.is_none() {
            return Ok(None);
        }
        Ok(Some(match until {
            Some(until) => with(&self.fold_until(id, until)?),
            None => self.views.current(id, |after| self.k.db.events(id, after), with)?,
        }))
    }
}

/// The record view as the session layer asks it what the person said last in a conversation
/// (`janus_session::SaidSource`), to take it back.
pub(crate) struct ViewsOf(pub(crate) std::sync::Weak<App>);

impl janus_session::SaidSource for ViewsOf {
    fn last_said(&self, record_id: &str, subtask: Option<&str>, member: Option<&str>) -> Result<Option<LastSaid>> {
        let Some(app) = self.0.upgrade() else { return Ok(None) };
        let said = app.with_fold(record_id, None, |f| {
            let msg = super::last_from_person(&f.state, subtask, member)?.clone();
            let retractable = super::retractable(&f.state, subtask, member).is_some();
            // What titles a chat is the first message the person did not take back.
            let first = f.state.msgs.iter().all(|x| x.by != Actor::User || x.seq >= msg.seq || x.retracted.is_some());
            Some(LastSaid { msg, retractable, first })
        })?;
        Ok(said.flatten())
    }
}
