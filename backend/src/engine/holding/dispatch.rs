//! Where a person's action on a record goes: the request is checked once (settled already, sent
//! twice, the log moved on), then the goal run (`Runs::act_on_run`) or the Solo
//! (`App::act_on_solo`) does it.

use crate::app::App;
use anyhow::anyhow;
use janus_base::util::now_ms;
use janus_kernel::records::RecordRow;
use janus_kernel::records::RecordsDb;
use janus_model::record::LogOwner;
use janus_model::record::events::EventKind;
use janus_model::record::status::CommandState;
use janus_session::action::store::CommandsDb;
use janus_session::action::{ActionReply, ActionRequest, Refused, Settled};
use serde_json::json;
use std::sync::Arc;

impl App {
    /// A person's action on a record, a goal run or a Solo, as the HTTP API receives it. With a `commandId` it acts at most
    /// once: the id is claimed before anything happens and marked done once the action took
    /// effect. A later request with the id is a duplicate when the action is done, and refused
    /// while it is still running or when a restart cut it off, because then nobody knows yet
    /// whether it took effect. An action that fails gives the id back so it can be retried.
    /// `expectedSequence`, when given, must still be the record's last event. The rest is the run's
    /// (`act_on_run`) or the Solo's (`act_on_solo`).
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_action_request
    pub async fn request_action(
        self: &Arc<Self>,
        record_id: &str,
        req: &ActionRequest,
    ) -> Result<ActionReply, Refused> {
        let Some(row) = self.k.db.record(record_id)? else { return Err(Refused::NotFound) };
        // Answered twice, from two places: the second one is told what became of it, not refused.
        if let Some(how) = self.request_settled(record_id, req)? {
            return Ok(ActionReply::Settled(how));
        }
        let command = req.command_id.as_deref().filter(|s| !s.trim().is_empty());
        if let Some(id) = command {
            match self.k.db.claim_command(record_id, id, &json!({ "type": req.action.name() }), now_ms())? {
                None => {}
                Some(CommandState::Done) => return Ok(ActionReply::Duplicate),
                Some(CommandState::Running) => {
                    return Err(Refused::Conflict(anyhow!("commandId {id} 的操作还在执行，结束前无法确认是否生效")));
                }
                Some(CommandState::Interrupted) => {
                    return Err(Refused::Conflict(anyhow!(
                        "commandId {id} 的操作在服务重启时中断，无法确认是否生效：先查看任务的事件，需要时换一个 commandId 重试"
                    )));
                }
            }
        }
        let done = self.act(&row, req).await;
        if let Some(id) = command {
            let recorded = if done.is_ok() {
                self.k.db.finish_command(record_id, id)
            } else {
                self.k.db.release_command(record_id, id)
            };
            if let Err(err) = recorded {
                janus_base::config::log(format!("could not record command {id} of {record_id}: {err:#}"));
            }
        }
        // Answered from two places at the same moment: the one that came second is told so too.
        if done.is_err()
            && let Some(how) = self.request_settled(record_id, req)?
        {
            return Ok(ActionReply::Settled(how));
        }
        done.map(|()| ActionReply::Done)
    }

    /// What became of the request `req` answers, once it is settled: answered, or withdrawn.
    fn request_settled(&self, record_id: &str, req: &ActionRequest) -> Result<Option<Settled>, Refused> {
        let Some(key) = req.action.request_key() else { return Ok(None) };
        Ok(self
            .k
            .db
            .request_settled(record_id, key)?
            .map(|kind| if kind == EventKind::DecisionWithdrawn { Settled::Withdrawn } else { Settled::Answered }))
    }

    async fn act(self: &Arc<Self>, row: &RecordRow, req: &ActionRequest) -> Result<(), Refused> {
        if let Some(expected) = req.expected_sequence {
            let actual = self.k.db.max_seq(&row.id)?;
            if expected != actual {
                return Err(Refused::Conflict(anyhow!("状态已变化：expectedSequence={expected}，当前为 {actual}")));
            }
        }
        match row.kind.owner() {
            LogOwner::Run => self.runs.act_on_run(&row.id, &req.action).await,
            LogOwner::Solo => self.act_on_solo(row, &req.action).await,
        }
    }
}
