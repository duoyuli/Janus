//! What the person does to a goal run: its own actions and accepting an archived delivery. Resuming a run and
//! recovering after a restart are in `recovery`.

use super::*;
use crate::lead;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::record::RecordKind;
use janus_model::run::event_data::PauseReason;
use janus_model::session::withdrawal::Withdrawal;
use janus_session::SendTo;
use janus_session::action::{By, Reply, Said, SessionTarget};

impl Runs {
    /// Accepting stopped on something that takes judgement (`janus_model::worktrees::Stop`). Nothing
    /// changed on the person's side, so the run stays delivered and its lead deals with it
    /// (`hand_merge_to_lead`), as often as the person accepts.
    // @project-doc docs/domains/20261206-run_workdir.md#workdir_handback
    async fn hand_back_to_lead(self: &Arc<Self>, run_id: &str, hand: &HandBack) -> Result<(), Refused> {
        let run = self.resume_run(run_id).await?;
        self.hand_merge_to_lead(&run, hand)?;
        Ok(())
    }

    /// Bringing the result back stopped on something that takes judgement: the lead deals with it
    /// (`hand.prompt` says how), asking the person where the choice is theirs, and each of its
    /// turns delivers the run again until one merges (`merge_stop`).
    pub(super) fn hand_merge_to_lead(&self, run: &Run, hand: &HandBack) -> Result<()> {
        self.sessions.emit(run, handed_back(hand));
        let m = self.sessions.post_message(run, Sender::Janus, "lead", "", &hand.prompt, &[]);
        self.sessions.send_steer(run, SendTo::LEAD, Steer::Message(m))
    }

    /// What stopped bringing the result back that the lead was handed and no delivery has merged
    /// since (`janus_model::worktrees::Stop::key`). Until a delivery merges, each of the lead's turns
    /// delivers the run again, and a delivery that stops on the same thing is not handed over once
    /// more: the lead's turn left it as it was, so the person says what to do instead of the lead
    /// going round in circles. Read from the events, so a parked or restarted run keeps it.
    pub fn merge_stop(&self, run_id: &str) -> Option<String> {
        self.handed_back_since_merge(run_id).pop().map(|(stop, _)| stop)
    }

    /// Whether the person accepted the run since its result was last brought back, and bringing it
    /// back stopped and went to the lead: the person said the result may go on their branch, so
    /// the delivery after the lead's turn brings it back rather than holding it for what was left
    /// unfinished (`bring_at_delivery`).
    pub fn accepted_unmerged(&self, run_id: &str) -> bool {
        self.handed_back_since_merge(run_id).iter().any(|(_, at)| *at == MergeAt::Acceptance)
    }

    /// The stops handed to the lead (`run.merge_handed_back`) since the result was last brought
    /// back (`run.merged`, `run.accepted`) or a delivery found nothing new, oldest first, with
    /// where each stopped.
    fn handed_back_since_merge(&self, run_id: &str) -> Vec<(String, MergeAt)> {
        use janus_model::run::status::MergeState;
        let kinds =
            [EventKind::RunMergeHandedBack, EventKind::RunDelivered, EventKind::RunMerged, EventKind::RunAccepted];
        let Some(events) =
            janus_base::config::logged(self.k.db.events_of_kinds(run_id, &kinds), "reading the last merge stop")
        else {
            return vec![];
        };
        let brought = |e: &Event| {
            matches!(e.kind(), EventKind::RunMerged | EventKind::RunAccepted)
                || e.kind() == EventKind::RunDelivered
                    && e.data
                        .as_ref()
                        .and_then(MergeState::of_delivery)
                        .is_some_and(|s| matches!(s, MergeState::Merged | MergeState::Nothing))
        };
        let from = events.iter().rposition(brought).map_or(0, |i| i + 1);
        events[from..]
            .iter()
            .filter(|e| e.kind() == EventKind::RunMergeHandedBack)
            .filter_map(|e| {
                let d = e.data.as_ref()?;
                Some((d["stop"].as_str()?.to_owned(), MergeAt::parse(d["at"].as_str()?)?))
            })
            .collect()
    }

    /// A person's action on goal run `run_id` (`Holding::request_action` has checked the request).
    /// One that is not live can be accepted, resumed, or talked to (which resumes it). Accepting
    /// that stops on something in the run's worktree (the branch's new commits conflict, an
    /// operation left unfinished there) goes to the lead: it resolves that, not the person.
    pub async fn act_on_run(self: &Arc<Self>, run_id: &str, action: &RecordAction) -> Result<(), Refused> {
        match self.run_action(run_id, action).await {
            Err(Refused::Invalid(err)) => match merge_handback(&err, MergeAt::Acceptance, self.k.run_lang(run_id)) {
                Some(hand) => self.hand_back_to_lead(run_id, &hand).await,
                None => Err(Refused::Invalid(err)),
            },
            done => done,
        }
    }

    async fn run_action(self: &Arc<Self>, run_id: &str, action: &RecordAction) -> Result<(), Refused> {
        // Only a record of where the result goes: the run needs no session for it.
        if let RecordAction::MergeTarget { branch, now } = action {
            return match now {
                true => self.put_on_branch(run_id, branch).await,
                false => Ok(self.set_merge_target(run_id, branch)?),
            };
        }
        if let RecordAction::Open = action {
            return Err(Refused::Invalid(anyhow!("只有对话在打开时连上会话")));
        }
        // A title is the record's, whether the run is live or not; the lead never hears of it.
        if let RecordAction::Rename { title } = action {
            let Some(row) = self.k.db.record(run_id)? else { return Err(Refused::NotFound) };
            return Ok(self.sessions.rename(&self.registry, &row, title)?);
        }
        // Settled on the record whether the run is live or not; one that is not is opened again then.
        if let RecordAction::Quota { key, to, always } = action {
            return self.answer_quota(run_id, key, to.as_deref(), *always).await;
        }
        // So is its team: the run goes on, or waits, as it did.
        if let RecordAction::Crew { team } = action {
            return self.change_crew(run_id, team).await;
        }
        let run = match self.run(run_id) {
            // The service holds it: `action` asks the rule with what the service knows.
            Some(run) => run,
            None => {
                let Some(row) = self.k.db.record(run_id)? else { return Err(Refused::NotFound) };
                let facts = self.stored_goal_facts(&row);
                if let Some(op) = action.op() {
                    facts.allowed(op)?;
                }
                match action {
                    RecordAction::Start => return self.start_now(run_id),
                    RecordAction::Cancel => return self.cancel_queued(run_id),
                    // One that could not start has no snapshot to continue from: it queues again.
                    RecordAction::ResumeRun if facts.never_started => {
                        self.requeue(run_id, "重新排队：上次没能开始")?;
                        self.pump();
                        return Ok(());
                    }
                    RecordAction::ResumeRun => return Ok(self.resume_run(run_id).await.map(|_| ())?),
                    // Acceptance needs no live agents, so it also works for runs delivered before a
                    // restart. Under the registry's revival turn, so no message brings it back
                    // halfway; one that did meanwhile is accepted as a live run.
                    RecordAction::Accept => {
                        let _turn = self.registry.revival().await;
                        match self.run(run_id) {
                            Some(run) => run,
                            None => return Ok(self.accept(run_id, None)?),
                        }
                    }
                    _ => {
                        facts.gate()?;
                        match action {
                            // Nothing has to run to take a message back: on record, it never
                            // reaches the agent, or its next message says to go by the new one.
                            RecordAction::Session(SessionAction::Retract { id, to }) => {
                                return Ok(self.sessions.retract_stored(&self.registry, run_id, id, to).await?);
                            }
                            // Talking to an agent brings an interrupted run back first, and so does
                            // answering the lead's question, the one kind of card that outlives the
                            // session that asked (`Pending::outlives_session`).
                            // A new goal is on record before the lead's session opens again, so
                            // the lead takes it up instead of waiting for the person who held it;
                            // `/goal …` typed to the lead is the same new goal.
                            RecordAction::Goal { .. } => {
                                self.resume_run_with(run_id, |run| self.action(run, action)).await?;
                                return Ok(());
                            }
                            RecordAction::Message { text, to, .. } if goal_for_lead(to, text) => {
                                self.resume_run_with(run_id, |run| self.action(run, action)).await?;
                                return Ok(());
                            }
                            RecordAction::Message { .. } | RecordAction::Answer { .. } => {
                                self.resume_run(run_id).await?
                            }
                            _ => return Err(Why::from(Common::not_going(facts.status)).into()),
                        }
                    }
                }
            }
        };
        Ok(self.action(&run, action)?)
    }

    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_action_types
    pub fn action(self: &Arc<Self>, run: &Arc<Run>, action: &RecordAction) -> Result<()> {
        // Cancelling asks the rule itself, under the lock it changes the status in.
        if let Some(op) = action.op().filter(|op| *op != RecordOp::Cancel) {
            self.live_facts(run).allowed(op)?;
        }
        match action {
            RecordAction::Answer { key, subtask, answer, note, by } => {
                self.answer(run, key, subtask, Reply { answer, note, by: *by })
            }
            RecordAction::Pause | RecordAction::Resume => self.pause(run, matches!(action, RecordAction::Pause)),
            RecordAction::Cancel => self.cancel(run),
            RecordAction::Message { text, images, to, by } => {
                let recipient = if to.member.is_empty() { self.assignee(run, &to.subtask) } else { to.member.clone() };
                if run.hub.everyone().iter().any(|m| m.left && m.id == recipient) {
                    let name = run.hub.member_name(&recipient);
                    bail!(tr!(
                        self.k.language(),
                        "{name} 已经离开这个任务的队伍，收不到消息：要说的告诉负责人",
                        "{name} left this run's team and gets no messages; tell the lead instead"
                    ));
                }
                let said = Said { text, images, by: *by, unmerged: self.unmerged(run) };
                self.sessions.message(run, said, to, &recipient, |text| Ok(goal_for_lead(to, text)))
            }
            // The lead's own command for a goal, in a message to it: it stops the lead's running
            // turn and goes in at once (`Steer::Goal`), and the view reads the goal from it
            // (`RunInfo::goal_now`).
            RecordAction::Goal { text } => {
                let text = text.trim();
                if text.is_empty() {
                    bail!("目标不能为空");
                }
                let m = self.sessions.post_message(
                    run,
                    Sender::User,
                    "lead",
                    "",
                    &format!("/goal {}", lead::goal_condition(text)),
                    &[],
                );
                self.sessions.send_steer(&**run, SendTo::LEAD, Steer::Goal(m))
            }
            RecordAction::Accept => self.accept(&run.hub.id, Some(run)),
            // The rule above refuses both for a live run.
            RecordAction::Start | RecordAction::ResumeRun => unreachable!("a live run neither starts nor resumes"),
            // Refused before a run is chosen (`run_action`), or by the rule above.
            RecordAction::Open
            | RecordAction::Rename { .. }
            | RecordAction::MergeTarget { .. }
            | RecordAction::Project { .. }
            | RecordAction::Crew { .. }
            | RecordAction::Quota { .. } => {
                unreachable!("{} does not go through a live run", action.name())
            }
            RecordAction::Session(a) => self.sessions.session_action(&**run, a, &self.assignee(run, a.subtask())),
        }
    }

    /// The agent that works on `subtask`; empty when the board has no such subtask.
    pub fn assignee(&self, run: &Run, subtask: &str) -> String {
        run.hub
            .st
            .lock()
            .unwrap()
            .subtasks
            .iter()
            .find(|t| t.def.id == subtask)
            .map(|t| t.member.clone())
            .unwrap_or_default()
    }

    /// The person answers a question: a subtask's agent's, or the lead's (`ask_user`, no subtask). A
    /// goal's lead reads the answer on the board while it works on its goal or a message; off
    /// duty, nobody reads the board, so the answer goes to it as a message, which opens a turn of
    /// its conversation, and the board leaves it out (`asMessage`).
    // @project-doc docs/domains/20261031-goal_mode.md#question_routing
    fn answer(&self, run: &Run, key: &str, subtask: &str, reply: Reply<'_>) -> Result<()> {
        let owner = self.sessions.pending_owner(run, key)?;
        let member = match &owner.session {
            SessionKey::Lead => "lead".to_string(),
            SessionKey::Subtask(t) => self.assignee(run, t),
        };
        let as_message = owner.session == SessionKey::Lead && !run.lead_on_duty(&run.hub.st.lock().unwrap());
        let data = self.sessions.answered(run, key, (subtask, &member), reply, as_message)?;
        if subtask.is_empty() {
            if as_message {
                let question = self.asked_question(&run.hub.id, key);
                let mut told = answer_for_lead(run.hub.lang, &question, &data);
                if reply.by == By::Person && self.unmerged(run) {
                    told.push_str(&janus_session::messages::goes_by(key, run.hub.lang));
                }
                let m = self.sessions.post_message(run, Sender::Janus, "lead", "", &told, &[]);
                self.sessions.send_steer(run, SendTo::LEAD, Steer::Message(m))?;
            }
            return Ok(());
        }
        self.sessions.emit(
            run,
            ev(EventKind::AnswerDelivered, Actor::Janus, format!("通过 ACP 将回答发回 {subtask} 的会话"))
                .subtask(subtask)
                .to(Actor::of(&member))
                .data(json!({ "key": key })),
        );
        Ok(())
    }

    /// What the lead's question `key` asked the person (`question.escalated`).
    fn asked_question(&self, run_id: &str, key: &str) -> String {
        let asked = janus_base::config::logged(
            self.k.db.events_of(run_id, EventKind::QuestionEscalated, 0),
            "reading a question",
        );
        asked
            .unwrap_or_default()
            .iter()
            .filter_map(|e| e.data.as_ref())
            .find(|d| d["key"] == key)
            .and_then(|d| d["question"].as_str())
            .unwrap_or_default()
            .to_string()
    }

    fn pause(self: &Arc<Self>, run: &Arc<Run>, pause: bool) -> Result<()> {
        let (kind, text) = if pause {
            (EventKind::RunPaused, "暂停任务：进行中的尝试会继续完成，不再启动新子任务")
        } else {
            (EventKind::RunResumed, "继续任务")
        };
        {
            // Changed and recorded under one lock, as Janus's own pause is (`janus_pause`): the
            // events come in the order the run's memory changed (A8).
            let mut st = run.hub.st.lock().unwrap();
            st.set_paused(pause)?;
            self.sessions.emit(run, ev(kind, Actor::User, text));
        }
        self.ensure_driver(run);
        run.wake.notify_one();
        run.unpaused.notify_waiters();
        // The lists show it paused or at work again while its status stays (D1).
        self.k.tell(Happened::Relisted(&run.hub.id));
        // A paused run gives its slot to the queue; resuming takes one again.
        self.pump();
        Ok(())
    }

    /// Janus pauses the run itself, under the run's lock `st` the caller holds: an automatic
    /// reopen of `member`'s session (for `subtask`, or the lead's) broke off again with nothing
    /// done, so trying once more would only fail the same way. The person hears of it with what
    /// broke it off and continues the run once that is dealt with. A run Janus has paused already
    /// is not paused again: the failure on record (`attempt.failed`, `lead.failed`) adds this
    /// session to that pause (A7). False when the run's status holds no pause. The caller then
    /// calls `after_janus_pause` without the lock.
    // @project-doc docs/domains/20261031-run_lifecycle.md#retry
    pub fn janus_pause(&self, run: &Run, st: &mut RunSt, subtask: Option<&str>, member: &str, error: &str) -> bool {
        let Ok(news) = st.pause_by_janus() else { return false };
        if !news {
            return true;
        }
        let who = match subtask {
            Some(id) => format!("{}（{id}）", run.hub.member_name(member)),
            None => run.hub.member_name("lead").to_string(),
        };
        let mut data = json!({ "reason": PauseReason::NoProgress, "member": member, "error": error });
        if let Some(id) = subtask {
            data["subtask"] = json!(id);
        }
        self.sessions.emit(
            run,
            ev(
                EventKind::RunPaused,
                Actor::Janus,
                format!(
                    "{who}重新打开会话后没有任何进展又断了，暂停任务等你处理：{}",
                    janus_base::text::clip(error, 120)
                ),
            )
            .to(Actor::User)
            .data(data),
        );
        true
    }

    /// After `janus_pause`, without the run's lock: the driver looks again, the lists show it
    /// paused, and the slot goes to the queue meanwhile, as with the person's pause.
    pub fn after_janus_pause(&self, run: &Run) {
        run.wake.notify_one();
        self.k.tell(Happened::Relisted(&run.hub.id));
        self.pump();
    }

    /// Wait until the person continues paused run `run`: false when it was stopped meanwhile.
    pub async fn until_continued(&self, run: &Run) -> bool {
        loop {
            let notified = run.unpaused.notified();
            {
                let st = run.hub.st.lock().unwrap();
                if st.cancelled() {
                    return false;
                }
                if !st.paused() {
                    return true;
                }
            }
            notified.await;
        }
    }

    /// Stop a live run the rule lets stop (`GoalFacts::allowed`).
    fn cancel(&self, run: &Run) -> Result<()> {
        let on_branch = self.result_brought(&run.hub.id, run.worktree.is_some());
        let (conns, moved) = {
            // Asked and changed under one lock: a driver's own move (failed, interrupted,
            // delivered) comes wholly before, and the rule sees it, or after, and is dropped.
            // Stored first: a cancel that could not be stored stops nothing, so a restart does
            // not find the run unfinished and carry on with it.
            let mut st = run.hub.st.lock().unwrap();
            facts_in(&st, on_branch).allowed(RecordOp::Cancel)?;
            let moved = self.sessions.move_status(run, &mut st, RecordStatus::Cancelled)?;
            st.pending.clear();
            let conns: Vec<Arc<AcpConn>> = st.sessions.drain().map(|(_, s)| s.conn).collect();
            self.sessions.emit(run, ev(EventKind::RunCancelled, Actor::User, "取消这个目标"));
            (conns, moved)
        };
        for c in conns {
            tokio::spawn(async move { c.kill().await });
        }
        self.sessions.status_moved(run, RecordStatus::Cancelled, moved);
        run.board_wake.notify_waiters();
        run.unpaused.notify_waiters();
        run.lead_nudge.notify_one();
        run.wake.notify_one();
        Ok(())
    }

    /// The person accepts delivered run `run_id`, `live` when the service holds it (the rule let
    /// it: delivered, its lead resting and nothing waiting on the person). Its result is brought
    /// back if the delivery could not, `run.accepted` recorded, and the lead's questions left with
    /// the delivery withdrawn. A live run's lead keeps its conversation open in the worktree, so
    /// the worktree stays; the next start removes it once nothing works there (`recover`).
    fn accept(&self, run_id: &str, live: Option<&Run>) -> Result<()> {
        let row = self.k.db.record(run_id)?.context("run not found")?;
        if row.status != RecordStatus::Delivered {
            bail!("只有已交付的任务 可以验收");
        }
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let worktree = WorktreeOf::of_snapshot(&snapshot);
        let (text, data) =
            self.accept_worktree(run_id, worktree.as_ref(), &snapshot.base_ref, row.goal.as_str(), live.is_none())?;
        self.sessions.note(&self.registry, run_id, ev(EventKind::RunAccepted, Actor::User, text).data(data))?;
        match live {
            Some(run) => self.sessions.set_status(run, RecordStatus::Accepted)?,
            None => self.set_stored_status(run_id, RecordStatus::Accepted)?,
        }
        for (key, _) in janus_session::history::open_lead_questions(&self.k.db.events(run_id, 0)?) {
            if let Some(run) = live {
                run.hub.st.lock().unwrap().pending.remove(&key);
            }
            self.sessions.note(&self.registry, run_id, Withdrawal::Accepted.event(&key))?;
        }
        Ok(())
    }

    /// Whether goal run `id` is paused now (by the person or by Janus): the service's memory, as
    /// its run card says; a run it does not hold is not.
    pub fn paused(&self, id: &str) -> bool {
        self.run(id).is_some_and(|r| r.hub.st.lock().unwrap().paused())
    }

    /// What the run-action rule reads about a run the service holds: its memory of it.
    pub fn live_facts(&self, run: &Run) -> GoalFacts {
        let on_branch = self.result_brought(&run.hub.id, run.worktree.is_some());
        facts_in(&run.hub.st.lock().unwrap(), on_branch)
    }

    /// What the run-action rule reads about a goal run the service does not hold: its record.
    pub fn stored_goal_facts(&self, row: &RecordRow) -> GoalFacts {
        GoalFacts {
            status: row.status,
            live: false,
            on_branch: self.result_brought(
                &row.id,
                RecordSnapshot::of(&row.snapshot).ok().and_then(|s| WorktreeOf::of_snapshot(&s)).is_some(),
            ),
            never_started: never_started(row),
            lead_busy: false,
            asking: false,
            // A pause lives in the service's memory; a run it does not hold is not at work.
            paused: false,
        }
    }
}

/// `run.merge_handed_back`: what stopped bringing the result back, for the lead to deal with.
pub(super) fn handed_back(hand: &HandBack) -> janus_model::record::log::Ev {
    ev(EventKind::RunMergeHandedBack, Actor::Janus, format!("把结果带回时停下，交给负责人处理：{}", hand.why))
        .to(Actor::Lead)
        .data(json!({ "stop": hand.key, "at": hand.at.as_str() }))
}

/// A goal run that left the queue but never got its snapshot: setup writes the whole snapshot
/// (members included) in one update once the worktree and the members' bundle are ready
/// (`Db::start_run`), so a goal run's snapshot without members is one whose setup did not finish.
pub fn never_started(row: &RecordRow) -> bool {
    row.kind == RecordKind::Goal && RecordSnapshot::of(&row.snapshot).is_ok_and(|s| !s.set_up())
}

/// What the run-action rule reads about a run the service holds, from its state `st`, held by
/// the caller.
pub(super) fn facts_in(st: &RunSt, on_branch: bool) -> GoalFacts {
    GoalFacts {
        status: st.status,
        live: true,
        on_branch,
        never_started: false,
        lead_busy: st.main.in_turn(),
        asking: st.pending.values().any(|p| !p.outlives_session()),
        paused: st.paused(),
    }
}

/// `/goal …` typed to a goal's lead is a new goal, as the goal action gives it: it stops the
/// running turn instead of waiting for it, and is on record before an interrupted run's lead opens.
fn goal_for_lead(to: &SessionTarget, text: &str) -> bool {
    to.subtask.is_empty()
        && Actor::of(&to.member) == Actor::Lead
        && janus_model::session::goal_settle::starts_goal(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An action is recorded by the name its request spelled as `type`.
    #[test]
    fn an_action_is_named_as_its_request_spells_it() {
        let names = [
            "answer",
            "approve",
            "input",
            "message",
            "goal",
            "control",
            "retract",
            "interrupt",
            "takeOver",
            "handBack",
            "finish",
            "pause",
            "resume",
            "start",
            "cancel",
            "accept",
            "resumeRun",
            "open",
            "mergeTarget",
        ];
        for name in names {
            let request = json!({ "type": name, "key": "k", "action": "accept", "id": "m", "branch": "main" });
            let action: RecordAction = serde_json::from_value(request).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(action.name(), name);
        }
    }
}
