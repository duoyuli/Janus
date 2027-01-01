//! What the person does to a goal run. Resuming a run and recovering after a restart are in `recovery`.

use super::*;
use crate::lead;
use janus_base::text::{clip, joined_zh};
use janus_base::tr;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_model::dispatch::{Stopped, Stopper};
use janus_model::record::RecordKind;
use janus_model::run::event_data::PauseReason;
use janus_session::SendTo;
use janus_session::action::{By, Reply, Said, SessionTarget};

/// How long stopping a run waits for its setup, which may copy a large repository.
const SETUP_WAIT: Duration = Duration::from_secs(60);

impl Runs {
    /// Bringing the result back stopped on something that takes judgement: the lead deals with it
    /// (`hand.prompt` says how), asking the person where the choice is theirs, and each of its
    /// turns delivers the run again until one merges (`merge_stop`).
    /// `merge` is what its delivery says of the merge from now on, when that was something else.
    pub(super) fn hand_merge_to_lead(&self, run: &Run, hand: &HandBack, merge: Option<Value>) -> Result<()> {
        self.sessions.emit(run, handed_back(hand, merge));
        let m = self.sessions.post_message(run, Sender::Janus, "lead", "", &hand.prompt, &[]);
        self.sessions.send_steer(run, SendTo::LEAD, Steer::Message(m))
    }

    /// What stopped bringing the result back that the lead was handed and no delivery has merged
    /// since (`janus_model::worktrees::Stop::key`). Until a delivery merges, each of the lead's turns
    /// delivers the run again, and a delivery that stops on the same thing is not handed over once
    /// more: the lead's turn left it as it was, so the person says what to do instead of the lead
    /// going round in circles. Read from the events, so a parked or restarted run keeps it.
    pub fn merge_stop(&self, run_id: &str) -> Option<String> {
        self.handed_back_since_merge(run_id).pop()
    }

    /// The stops handed to the lead (`run.merge_handed_back`) since the result was last brought
    /// back (`run.merged`) or a delivery found nothing new, oldest first.
    fn handed_back_since_merge(&self, run_id: &str) -> Vec<String> {
        use janus_model::run::status::MergeState;
        let kinds = [EventKind::RunMergeHandedBack, EventKind::RunDelivered, EventKind::RunMerged];
        let Some(events) =
            janus_base::config::logged(self.k.db.events_of_kinds(run_id, &kinds), "reading the last merge stop")
        else {
            return vec![];
        };
        let brought = |e: &Event| {
            e.kind() == EventKind::RunMerged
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
            .filter_map(|e| e.data.as_ref()?["stop"].as_str().map(str::to_owned))
            .collect()
    }

    /// A person's action on goal run `run_id` (`Holding::request_action` has checked the request).
    /// One that is not live can be resumed, or talked to (which resumes it).
    pub async fn act_on_run(self: &Arc<Self>, run_id: &str, action: &RecordAction) -> Result<(), Refused> {
        // Only a record of where the result goes: the run needs no session for it.
        if let RecordAction::MergeTarget { branch } = action {
            return Ok(self.set_merge_target(run_id, branch)?);
        }
        if let RecordAction::Open = action {
            return Err(Refused::Invalid(anyhow!("只有对话在打开时连上会话")));
        }
        // A title is the record's, whether the run is live or not; the lead never hears of it.
        if let RecordAction::Rename { title } = action {
            let Some(row) = self.k.db.record(run_id)? else { return Err(Refused::NotFound) };
            return Ok(self.sessions.rename(&self.registry, &row, title)?);
        }
        // A message that waits is its session's to give back, or the log's when there is none.
        if let Some((what, id, to)) = action.on_waiting() {
            return Ok(self.sessions.on_waiting(&self.registry, run_id, what, id, to).await?);
        }
        // Settled on the record whether the run is live or not; one that is not is opened again then.
        if let RecordAction::Quota { key, to, always } = action {
            return self.answer_quota(run_id, key, to.as_deref(), *always).await;
        }
        // So is its team: the run goes on, or waits, as it did.
        if let RecordAction::Crew { team } = action {
            return self.change_crew(run_id, team).await;
        }
        // What a chat, a Loop or the steward dispatched is stopped at any time: once it was delivered, that is what it
        // does since.
        if let RecordAction::Cancel { by } = action
            && self.k.db.record(run_id)?.is_some_and(|row| row.origin != RecordOrigin::User)
            && self.goes_on_delivered(run_id)
        {
            return Ok(self.stop_round(run_id, by.as_ref()).await?);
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
                    RecordAction::Cancel { by } => return self.cancel_queued(run_id, by.as_ref()),
                    // One that could not start has no snapshot to continue from: it queues again.
                    RecordAction::ResumeRun if facts.never_started => return Ok(self.start_again(run_id)?),
                    // So does one an Agent tells something for the person, which its lead reads as it starts.
                    RecordAction::Message { text, images, by, passed, .. }
                        if facts.never_started
                            && facts.status == RecordStatus::Failed
                            && !matches!(by, By::Person | By::Page) =>
                    {
                        let dirs = RecordKind::Goal.dirs(&self.k.cfg.layout, run_id);
                        let said = Said { text, images, by: *by, passed: passed.as_ref(), comments: None };
                        self.sessions.record_from_person(run_id, &dirs, said)?;
                        return Ok(self.start_again(run_id)?);
                    }
                    RecordAction::ResumeRun => return Ok(self.resume_run(run_id).await.map(|_| ())?),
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
                            _ => return Err(facts.not_going().into()),
                        }
                    }
                }
            }
        };
        Ok(self.action(&run, action)?)
    }

    /// Queue run `run_id` again, which could not start.
    pub(crate) fn start_again(&self, run_id: &str) -> Result<()> {
        self.requeue(run_id, "重新排队：上次没能开始")?;
        self.pump();
        Ok(())
    }

    /// Stop what run `run_id` does for the Agent that dispatched it or keeps an eye on it: the whole run, or, once it
    /// was delivered, the round it is in, whose earlier result stands. One being set up is stopped once it is: told to
    /// try again, the Agent would leave it to start all the same.
    pub(crate) async fn stop_for_agent(self: &Arc<Self>, run_id: &str, by: Option<&Stopper>) -> Result<(), Refused> {
        self.until_set_up(run_id).await?;
        match self.goes_on_delivered(run_id) {
            true => Ok(self.stop_round(run_id, by).await?),
            false => self.act_on_run(run_id, &RecordAction::Cancel { by: by.cloned() }).await,
        }
    }

    /// Wait while run `run_id`, off the queue, is being set up: the service then holds it, or it could not start. A
    /// setup that takes longer than `SETUP_WAIT` is not waited for.
    async fn until_set_up(&self, run_id: &str) -> Result<()> {
        let by = std::time::Instant::now() + SETUP_WAIT;
        while self.run(run_id).is_none()
            && self.k.db.record(run_id)?.is_some_and(|row| row.status == RecordStatus::Starting)
            && std::time::Instant::now() < by
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Ok(())
    }

    /// Run `run_id` is live after a delivery: stopping it stops the round since.
    fn goes_on_delivered(&self, run_id: &str) -> bool {
        self.run(run_id).is_some() && self.last_delivery_seq(run_id) > 0
    }

    pub fn action(self: &Arc<Self>, run: &Arc<Run>, action: &RecordAction) -> Result<()> {
        // Cancelling asks the rule itself, under the lock it changes the status in.
        if let Some(op) = action.op().filter(|op| *op != RecordOp::Cancel) {
            self.live_facts(run).allowed(op)?;
        }
        match action {
            RecordAction::Answer { key, subtask, answer, note, by } => {
                self.answer(run, key, subtask, Reply { answer, note, by: *by })?;
                if !by.agent() {
                    self.answered_by_person(&run.hub.id, key);
                }
                Ok(())
            }
            RecordAction::Pause | RecordAction::Resume => self.pause(run, matches!(action, RecordAction::Pause)),
            RecordAction::Cancel { by } => self.cancel(run, by.as_ref()),
            RecordAction::Message { text, images, to, by, passed, comments } => {
                let recipient = if to.member.is_empty() { self.assignee(run, &to.subtask) } else { to.member.clone() };
                if run.hub.everyone().iter().any(|m| m.left && m.id == recipient) {
                    let name = run.hub.member_name(&recipient);
                    bail!(tr!(
                        self.k.language(),
                        "{name} 已经离开这个任务的队伍，收不到消息：要说的告诉负责人",
                        "{name} left this run's team and gets no messages; tell the lead instead"
                    ));
                }
                let said = Said { text, images, by: *by, passed: passed.as_ref(), comments: comments.as_ref() };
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
            // The rule above refuses both for a live run.
            RecordAction::Start | RecordAction::ResumeRun => unreachable!("a live run neither starts nor resumes"),
            // Refused before a run is chosen (`act_on_run`), or by the rule above.
            RecordAction::Open
            | RecordAction::Rename { .. }
            | RecordAction::MergeTarget { .. }
            | RecordAction::Project { .. }
            | RecordAction::Crew { .. }
            | RecordAction::Unsend { .. }
            | RecordAction::SendNow { .. }
            | RecordAction::Quota { .. } => {
                unreachable!("{} does not go through a live run", action.name())
            }
            RecordAction::Session(a) => {
                self.sessions.session_action(&**run, a, &self.assignee(run, a.subtask()))?;
                if let SessionAction::Approve { key, decided, .. } = a
                    && !decided.by.agent()
                {
                    self.answered_by_person(&run.hub.id, key);
                }
                Ok(())
            }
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

    /// The person answers a question: a subtask's agent's, or the lead's (`ask`, no subtask). A
    /// goal's lead reads the answer on the board while it works on its goal or a message; off
    /// duty, nobody reads the board, so the answer goes to it as a message, which opens a turn of
    /// its conversation, and the board leaves it out (`asMessage`).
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
                let told = answer_for_lead(run.hub.lang, &question, &data);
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
                    "{}：{}",
                    joined_zh(&[&who, "重新打开会话后没有任何进展又断了，暂停任务等你处理"]),
                    clip(error, 120)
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
    fn cancel(&self, run: &Run, by: Option<&Stopper>) -> Result<()> {
        let on_branch = self.result_brought(&run.hub.id, run.commits());
        for c in self.end_at_once(run, by, |st| Ok(facts_in(st, on_branch).allowed(RecordOp::Cancel)?))? {
            tokio::spawn(async move { c.kill().await });
        }
        Ok(())
    }

    /// Stop what live run `run_id` does since its delivery, all of it: its lead's turn, its members' work and
    /// critiques. What it delivered stands, and it is a delivered run again, out of memory: the next
    /// message opens it as such.
    async fn stop_round(&self, run_id: &str, by: Option<&Stopper>) -> Result<()> {
        let idle = || anyhow!(self.k.language().pick("它现在没有在做", "It is not at work now").to_string());
        let _turn = self.registry.revival(run_id).await;
        let run = self.run(run_id).ok_or_else(idle)?;
        {
            // A delivery on its way is let finish first; then nothing may be left to stop.
            let _deciding = run.delivering.lock().unwrap();
            let since = self.last_delivery_seq(run_id);
            let asked = janus_session::history::open_lead_questions(&self.k.db.events(run_id, since)?);
            let mut st = run.hub.st.lock().unwrap();
            if !self.at_work(&run, &st, since)? {
                return Err(idle());
            }
            let moved = self.sessions.move_status(&*run, &mut st, RecordStatus::Delivered)?;
            st.round_stopped = true;
            let still_open = |t: &&mut Subtask| !t.status().terminal();
            let dropped: Vec<String> = st
                .subtasks
                .iter_mut()
                .filter(still_open)
                .map(|t| {
                    t.set_phase(SubtaskPhase::SkippedByDecision { because: None });
                    t.def.id.clone()
                })
                .collect();
            drop(st);
            let reason = run.hub.lang.pick("这一轮停下了", "this round was stopped");
            for id in dropped {
                let e = ev(EventKind::SubtaskSkippedByDecision, Actor::User, format!("停下这一轮，不再做 {id}"));
                self.sessions.emit(&*run, e.subtask(&id).data(json!({ "reason": reason })));
            }
            for (key, _) in asked {
                let e = ev(EventKind::DecisionWithdrawn, Actor::Janus, "这一轮停下了，不再等这个回答");
                self.sessions.emit(&*run, e.data(json!({ "key": key })));
            }
            self.sessions.emit(&*run, Stopper::event(by, Stopped::Round));
            self.sessions.status_moved(&*run, RecordStatus::Delivered, moved);
        }
        run.board_wake.notify_waiters();
        run.unpaused.notify_waiters();
        run.lead_nudge.notify_one();
        run.wake.notify_one();
        self.sessions.take_out(&self.registry, run_id).await;
        janus_base::config::logged(self.round_cut_off(run_id), "looking what a stopped round left");
        self.k.tell(Happened::Relisted(run_id));
        // Its slot, if it had one again, goes to the queue.
        self.pump();
        Ok(())
    }

    /// Whether anything goes on in `run`, delivered at `since`, whose state `st` its caller holds: work on
    /// the board or a critique, a turn of its lead's, or a message it has yet to begin one with.
    fn at_work(&self, run: &Run, st: &RunSt, since: i64) -> Result<bool> {
        if run.hub.driving.active() || st.main.in_turn() || st.lead.answering() || st.about_to_begin() {
            return Ok(true);
        }
        let kinds = [EventKind::UserMessage, EventKind::MemberStatus, EventKind::RunRoundStopped];
        let events = self.k.db.events_of_kinds(&run.hub.id, &kinds)?;
        let of_lead = |e: &&Event| {
            e.seq > since && e.subtask.is_none() && (e.to() == Some(Actor::Lead) || e.actor() == Actor::Lead)
        };
        Ok(events.iter().rfind(of_lead).is_some_and(|e| e.kind() == EventKind::UserMessage))
    }

    /// End a live run at work because its project is deleted, whatever the rule says (one whose
    /// result is on the branch goes on and could not be stopped), and wait for its agents to go.
    pub(super) async fn end_for_project(&self, run: &Run) -> Result<()> {
        if !run.hub.st.lock().unwrap().status.is_active() {
            return Ok(());
        }
        for c in self.end_at_once(run, None, |_| Ok(()))? {
            c.kill().await;
        }
        Ok(())
    }

    /// Put live run `run` in `cancelled`, if `may` lets it go there, and wake everyone who waits on
    /// it; the connections of its sessions come back, to be closed.
    fn end_at_once(
        &self,
        run: &Run,
        by: Option<&Stopper>,
        may: impl FnOnce(&RunSt) -> Result<()>,
    ) -> Result<Vec<Arc<AcpConn>>> {
        let (conns, moved) = {
            // Asked and changed under one lock: a driver's own move (failed, interrupted,
            // delivered) comes wholly before, and the rule sees it, or after, and is dropped.
            // Stored first: a cancel that could not be stored stops nothing, so a restart does
            // not find the run unfinished and carry on with it.
            let mut st = run.hub.st.lock().unwrap();
            may(&st)?;
            let moved = self.sessions.move_status(run, &mut st, RecordStatus::Cancelled)?;
            st.pending.clear();
            let conns: Vec<Arc<AcpConn>> = st.sessions.drain().map(|(_, s)| s.conn).collect();
            self.sessions.emit(run, Stopper::event(by, Stopped::Run));
            (conns, moved)
        };
        self.sessions.status_moved(run, RecordStatus::Cancelled, moved);
        run.board_wake.notify_waiters();
        run.unpaused.notify_waiters();
        run.lead_nudge.notify_one();
        run.wake.notify_one();
        Ok(conns)
    }

    /// Whether goal run `id` is paused now (by the person or by Janus): the service's memory, as
    /// its run card says; a run it does not hold is not.
    pub fn paused(&self, id: &str) -> bool {
        self.run(id).is_some_and(|r| r.hub.st.lock().unwrap().paused())
    }

    /// What the run-action rule reads about a run the service holds: its memory of it.
    pub fn live_facts(&self, run: &Run) -> GoalFacts {
        let on_branch = self.result_brought(&run.hub.id, run.commits());
        facts_in(&run.hub.st.lock().unwrap(), on_branch)
    }

    /// What the run-action rule reads about a goal run the service does not hold: its record.
    pub fn stored_goal_facts(&self, row: &RecordRow) -> GoalFacts {
        let snapshot = RecordSnapshot::of(&row.snapshot).ok();
        GoalFacts {
            status: row.status,
            live: false,
            on_branch: self
                .result_brought(&row.id, snapshot.as_ref().is_some_and(|s| s.worktree.is_some() || s.direct.is_some())),
            never_started: never_started(row),
            // A pause lives in the service's memory; a run it does not hold is not at work.
            paused: false,
            cannot_lead: snapshot.and_then(|s| s.cannot_lead()),
        }
    }
}

/// `run.merge_handed_back`: what stopped bringing the result back, for the lead to deal with.
pub(super) fn handed_back(hand: &HandBack, merge: Option<Value>) -> janus_model::record::log::Ev {
    let mut data = json!({ "stop": hand.key });
    if let Some(merge) = merge {
        data["merge"] = merge;
    }
    ev(EventKind::RunMergeHandedBack, Actor::Janus, format!("把结果带回时停下，交给负责人处理：{}", hand.why))
        .to(Actor::Lead)
        .data(data)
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
    let paused = st.paused();
    GoalFacts { status: st.status, live: true, on_branch, never_started: false, paused, cannot_lead: None }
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
