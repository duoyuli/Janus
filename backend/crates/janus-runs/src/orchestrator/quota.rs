//! A goal run one of whose Agents is out of quota: its members stop, the others go on with what
//! they have; when the lead is one of them the whole run stops. Settling it lets them go on. Who
//! may take over and how a session comes along is `janus_session::quota`.

use super::*;
use janus_model::record::quota::RanOut;
use janus_model::run::event_data::LeadNext;
use janus_session::SendTo;
use janus_session::quota::{Answer, go_on_words};

impl Run {
    /// The Agent the lead is on now.
    pub fn lead_agent(&self) -> String {
        self.hub.lead().map(|m| m.agent.clone()).unwrap_or_default()
    }

    /// The members who start nothing now: their Agent is out of quota.
    pub fn out_of_quota(&self, st: &RunSt) -> HashSet<String> {
        if st.quota.is_empty() {
            return HashSet::new();
        }
        let stopped = |m: &Arc<janus_session::Member>| st.quota.iter().any(|w| w.agent == m.agent);
        self.hub.members().iter().filter(|m| stopped(m)).map(|m| m.id.clone()).collect()
    }

    /// The lead is stopped for its Agent's quota, and the run with it.
    pub fn lead_out_of_quota(&self, st: &RunSt) -> bool {
        !st.quota.is_empty() && self.hub.lead().is_ok_and(|lead| st.quota.iter().any(|w| w.agent == lead.agent))
    }
}

impl Runs {
    /// Agent `agent` failed a session of `run` for its quota, and `wait` is what its members wait
    /// for now, if any is still on it: kept on the Agent, and settled at once when the person set
    /// who stands in for it. Without the run's lock.
    pub fn after_quota(&self, run: &Run, agent: &str, wait: Option<&RanOut>) {
        self.sessions.out_of_quota(&self.registry, &run.hub.id, agent, wait);
        self.go_on_after_quota(run);
    }

    /// Who waits for quota in `run` changed: the scheduler and the lead look again, the lists show
    /// it, and the slot of a run that stopped whole goes to the queue.
    pub fn go_on_after_quota(&self, run: &Run) {
        let lead_stopped = run.lead_out_of_quota(&run.hub.st.lock().unwrap());
        if lead_stopped {
            self.lead_quota_approvals(run);
        }
        run.wake.notify_one();
        run.unpaused.notify_waiters();
        self.k.tell(Happened::Relisted(&run.hub.id));
        self.pump();
    }

    /// Wait until the lead's Agent is not one `run` waits for: false when it was stopped meanwhile.
    pub async fn until_quota(&self, run: &Run) -> bool {
        loop {
            let notified = run.unpaused.notified();
            {
                let st = run.hub.st.lock().unwrap();
                if st.cancelled() {
                    return false;
                }
                if !run.lead_out_of_quota(&st) {
                    return true;
                }
            }
            notified.await;
        }
    }

    /// The lead's conversation after delivery, on Agent `agent`, broke off with `error`. Out of quota, that waits
    /// for the person like in a goal, one wait though every turn that ran out is on record; with a stand-in it goes
    /// on by itself. For any other reason they are told when something they said came to nothing with it
    /// (`unanswered`).
    pub fn conversation_broke_off(&self, run: &Arc<Run>, agent: &str, error: &str, unanswered: bool) {
        self.sessions.agents.broke_off(agent, error);
        if !janus_base::problem::agent::out_of_quota(error) {
            if unanswered {
                self.say_lead_failed(run, LeadNext::Person, error, None);
            }
            return;
        }
        let id = run.hub.id.as_str();
        let wait = self.sessions.stop_record_for_quota(&self.registry, id, agent, error);
        let wait = janus_base::config::logged(wait, "recording that a lead's Agent is out of quota").flatten();
        if wait.is_some() {
            self.say_lead_failed(run, LeadNext::Quota, error, None);
        }
        let settled = self.sessions.out_of_quota(&self.registry, id, agent, wait.as_ref());
        self.k.tell(Happened::Relisted(id));
        if settled && let Some(runs) = self.me.upgrade() {
            let run = run.clone();
            tokio::spawn(async move {
                // The session that broke off leaves memory first, and the next one opens anew: one the person
                // opened meanwhile stays.
                runs.forget_once_idle(&run).await;
                janus_base::config::logged(
                    runs.converse_on(&run.hub.id).await.map(drop),
                    "going on on the stand-in Agent",
                );
            });
        }
    }

    /// Open delivered run `id`'s conversation again, telling the lead to go on with what broke off.
    async fn converse_on(self: &Arc<Self>, id: &str) -> Result<Arc<Run>> {
        self.resume_run_with(id, |run| {
            let m = self.sessions.post_go_on(&**run, go_on_words(run.hub.lang));
            self.sessions.send_steer(&**run, SendTo::LEAD, Steer::Message(m))
        })
        .await
    }

    /// The person settles wait `key` of run `id`: its members go on on Agent `to`, or on the same
    /// one, which has quota again. A run the service does not hold is opened again for it.
    pub(super) async fn answer_quota(
        self: &Arc<Self>,
        id: &str,
        key: &str,
        to: Option<&str>,
        always: bool,
    ) -> Result<(), Refused> {
        let settled = {
            // Nothing brings the run back halfway through its members changing.
            let _turn = self.registry.revival(id).await;
            self.sessions.settle_quota(&self.registry, id, Answer { key, to, always, automatic: false })?
        };
        let delivered = |s: RecordStatus| s == RecordStatus::Delivered;
        let live = self.run(id);
        if let Some(run) = &live {
            self.go_on_after_quota(run);
            self.ensure_driver(run);
        }
        let status = match &live {
            Some(run) => run.hub.st.lock().unwrap().status,
            None => self.k.db.record(id)?.context("run not found")?.status,
        };
        // Before its delivery a goal's driver takes the lead back; after it, only a message does.
        if delivered(status) && settled.members.iter().any(|m| m == "lead") {
            self.converse_on(id).await?;
        } else if live.is_none() {
            self.resume_run(id).await?;
        }
        Ok(())
    }
}
