//! What the session layer puts right after a restart, for every record alike: the commands the
//! previous process was carrying out, and the requests nobody waits on any more. Goal runs and the
//! Solos recover their own records first (`Runs::recover`, `Solos::recover`).

use crate::Sessions;
use crate::action::store::CommandsDb;
use crate::history::is_lead_question;
use anyhow::Result;
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use serde_json::json;

impl Sessions {
    /// After a restart, once goal runs and the Solos have put their records on record as
    /// interrupted: a command still running is marked interrupted (whether it took effect is not
    /// known), and the requests still open are withdrawn.
    // @project-doc docs/domains/20261031-run_lifecycle.md#recovery
    pub fn recover(&self) -> Result<()> {
        self.k.db.interrupt_commands()?;
        self.withdraw_stale_requests()
    }

    /// Whoever waited on a decision waited in the process that just stopped, so a card still open
    /// in a record's log can no longer be acted on (a delivered run's included, which has no
    /// `run.interrupted` to clear it): it is withdrawn. The lead's questions to the person wait
    /// for their answer across restarts (`open_lead_questions`).
    fn withdraw_stale_requests(&self) -> Result<()> {
        for asked in self.k.db.open_requests()? {
            if is_lead_question(&asked) {
                continue;
            }
            let Some(key) = asked.data.as_ref().and_then(|d| d["key"].as_str()) else { continue };
            let mut e = ev(EventKind::DecisionWithdrawn, Actor::Janus, "服务重启了，没有人再等这个回答，撤回这个请求")
                .data(json!({ "key": key }));
            if let Some(subtask) = asked.subtask.as_deref().filter(|t| !t.is_empty()) {
                e = e.subtask(subtask).attempt(asked.attempt.unwrap_or_default());
            }
            janus_base::config::logged(
                self.record(&asked.record_id, e),
                &format!("withdrawing request {key} of {} after the restart", asked.record_id),
            );
        }
        Ok(())
    }
}
