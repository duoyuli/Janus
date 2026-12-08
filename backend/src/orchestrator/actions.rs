//! What the person does to a run: actions, accepting an archived delivery, resuming and recovering
//! after a restart.

use super::*;

/// A person's request to act on a run (`POST /api/runs/{id}/actions`): the action, and the
/// optional `commandId` and `expectedSequence` that make it safe to send twice.
#[derive(Deserialize, Debug, Clone)]
pub struct ActionRequest {
    #[serde(rename = "commandId", default)]
    pub command_id: Option<String>,
    #[serde(rename = "expectedSequence", default)]
    pub expected_sequence: Option<i64>,
    #[serde(flatten)]
    pub action: RunAction,
}

/// What a person can do to a run, by `type`.
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_actions
#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum RunAction {
    /// Answer a question a task's agent, or the lead (`ask_user`, no task), is waiting on.
    Answer {
        key: String,
        #[serde(default)]
        task: String,
        #[serde(default)]
        answer: String,
        #[serde(default)]
        note: String,
    },
    /// Decide an agent's approval request; `option` is the agent's own `optionId`.
    Approve {
        key: String,
        #[serde(default)]
        task: String,
        #[serde(default)]
        agent: String,
        #[serde(default)]
        allow: bool,
        #[serde(default)]
        option: Option<String>,
        #[serde(default)]
        label: Option<String>,
    },
    /// Answer an agent's form.
    Input {
        key: String,
        #[serde(default)]
        task: String,
        #[serde(default)]
        agent: String,
        action: InputAction,
        #[serde(default)]
        content: Value,
    },
    /// A message for a session: an agent's (`agent`) or a task's (`task`).
    Message {
        #[serde(default)]
        text: String,
        #[serde(default)]
        images: Vec<Value>,
        #[serde(flatten)]
        to: SessionTarget,
    },
    /// A new goal for a goal run's lead, which it works toward from its next turn (`/goal`).
    Goal {
        #[serde(default)]
        text: String,
    },
    /// Switch one of an open session's controls.
    Control {
        #[serde(default)]
        id: String,
        #[serde(default)]
        value: Value,
        #[serde(default)]
        via: Option<ControlVia>,
        #[serde(flatten)]
        to: SessionTarget,
    },
    /// Take back the person's newest message to a session (`id`), to edit and send again.
    Retract {
        id: String,
        #[serde(flatten)]
        to: SessionTarget,
    },
    Interrupt(SessionTarget),
    Takeover(SessionTarget),
    Release(SessionTarget),
    Finish(SessionTarget),
    Pause,
    Resume,
    /// Start a queued run now, without waiting for a slot.
    Start,
    Cancel,
    Accept,
    /// Continue an interrupted, failed or finished run where it was.
    ResumeRun,
    /// The person opened a chat in the app: its session opens if it is closed (`App::open_chat`).
    Open,
    /// Where the result goes from the next merge-back on (`App::set_merge_target`).
    MergeTarget {
        branch: String,
    },
}

/// The session an action is for: an agent's open session, or a task's.
#[derive(Deserialize, Debug, Clone, Default)]
pub struct SessionTarget {
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub task: String,
}

impl SessionTarget {
    /// The conversation it names in the run's view: a task's, or else an agent's.
    pub fn conversation(&self) -> (Option<&str>, Option<&str>) {
        if self.task.is_empty() { (None, Some(self.agent.as_str())) } else { (Some(self.task.as_str()), None) }
    }
}

wire_enum! {
    /// How the person answered an agent's form.
    pub enum InputAction {
        Accept = "accept",
        Decline = "decline",
        Cancel = "cancel",
    }
}

/// What the person (or the lead) decided on a pending request, for the session waiting on it.
#[derive(Debug, Clone)]
pub(super) enum Decision {
    Answer { answer: String, note: String },
    Approval { allow: bool, option: Option<String> },
    Input { action: InputAction, content: Value },
}

impl RunAction {
    /// The action on the whole run it is, which `run_ops::allowed` answers.
    fn op(&self) -> Option<RunOp> {
        match self {
            RunAction::Pause => Some(RunOp::Pause),
            RunAction::Resume => Some(RunOp::Resume),
            RunAction::Start => Some(RunOp::Start),
            RunAction::Cancel => Some(RunOp::Cancel),
            RunAction::Accept => Some(RunOp::Accept),
            RunAction::ResumeRun => Some(RunOp::ResumeRun),
            _ => None,
        }
    }

    /// The request an answer, an approval or a form's reply settles.
    fn request_key(&self) -> Option<&str> {
        match self {
            RunAction::Answer { key, .. } | RunAction::Approve { key, .. } | RunAction::Input { key, .. } => Some(key),
            _ => None,
        }
    }

    /// The action's name, as `type` spells it, for messages and the command record.
    fn name(&self) -> &'static str {
        match self {
            RunAction::Answer { .. } => "answer",
            RunAction::Approve { .. } => "approve",
            RunAction::Input { .. } => "input",
            RunAction::Message { .. } => "message",
            RunAction::Goal { .. } => "goal",
            RunAction::Control { .. } => "control",
            RunAction::Retract { .. } => "retract",
            RunAction::Interrupt(_) => "interrupt",
            RunAction::Takeover(_) => "takeover",
            RunAction::Release(_) => "release",
            RunAction::Finish(_) => "finish",
            RunAction::Pause => "pause",
            RunAction::Resume => "resume",
            RunAction::Start => "start",
            RunAction::Cancel => "cancel",
            RunAction::Accept => "accept",
            RunAction::ResumeRun => "resumeRun",
            RunAction::Open => "open",
            RunAction::MergeTarget { .. } => "mergeTarget",
        }
    }
}

impl App {
    /// A person's action on a run, as the HTTP API receives it. With a `commandId` it acts at most
    /// once: the id is claimed before anything happens and marked done once the action took
    /// effect. A later request with the id is a duplicate when the action is done, and refused
    /// while it is still running or when a restart cut it off, because then nobody knows yet
    /// whether it took effect. An action that fails gives the id back so it can be retried.
    /// `expectedSequence`, when given, must still be the run's last event. A run that is not live
    /// can be accepted, resumed, or talked to (which resumes it).
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_actions
    pub async fn request_action(self: &Arc<Self>, run_id: &str, req: &ActionRequest) -> Result<ActionReply, Refused> {
        if self.db.run(run_id)?.is_none() {
            return Err(Refused::NotFound);
        }
        // Answered twice, from two places: the second one is told what became of it, not refused.
        if let Some(key) = req.action.request_key()
            && let Some(kind) = self.db.request_settled(run_id, key)?
        {
            let how = if kind == EventKind::DecisionWithdrawn { Settled::Withdrawn } else { Settled::Answered };
            return Ok(ActionReply::Settled(how));
        }
        let command = req.command_id.as_deref().filter(|s| !s.trim().is_empty());
        if let Some(id) = command {
            match self.db.claim_command(run_id, id, &json!({ "type": req.action.name() }), now_ms())? {
                None => {}
                Some(CommandState::Done) => return Ok(ActionReply::Duplicate),
                Some(CommandState::Running) => {
                    return Err(Refused::Conflict(format!("commandId {id} 的操作还在执行，结束前无法确认是否生效")));
                }
                Some(CommandState::Interrupted) => {
                    return Err(Refused::Conflict(format!(
                        "commandId {id} 的操作在服务重启时中断，无法确认是否生效：先查看任务的事件，需要时换一个 commandId 重试"
                    )));
                }
            }
        }
        let done = match self.dispatch_action(run_id, req).await {
            // Accepting stopped on something in the run's worktree (the branch's new commits
            // conflict, an operation left unfinished there): the lead resolves that, not the person.
            Err(Refused::Invalid(err)) => match merge_handback(&err, MergeAt::Acceptance, self.run_lang(run_id)) {
                Some(hand) => self.hand_back_to_lead(run_id, &hand).await,
                None => Err(Refused::Invalid(err)),
            },
            done => done,
        };
        if let Some(id) = command {
            let recorded =
                if done.is_ok() { self.db.finish_command(run_id, id) } else { self.db.release_command(run_id, id) };
            if let Err(err) = recorded {
                crate::config::log(format!("could not record command {id} of {run_id}: {err:#}"));
            }
        }
        done.map(|()| ActionReply::Done)
    }

    /// Accepting stopped on something that takes judgement (`crate::worktrees::Stop`). Nothing
    /// changed on the person's side, so the run stays delivered and its lead deals with it
    /// (`hand_merge_to_lead`), as often as the person accepts.
    // @project-doc docs/domains/20261206-run_workspace.md#workspace_model
    async fn hand_back_to_lead(self: &Arc<Self>, run_id: &str, hand: &HandBack) -> Result<(), Refused> {
        let run = self.resume_run(run_id).await?;
        self.hand_merge_to_lead(&run, hand)?;
        Ok(())
    }

    /// Bringing the result back stopped on something that takes judgement: the lead deals with it
    /// (`hand.prompt` says how), asking the person where the choice is theirs, and each of its
    /// turns delivers the run again until one merges (`lead.merge_stop`).
    pub(super) fn hand_merge_to_lead(&self, run: &Run, hand: &HandBack) -> Result<()> {
        run.st.lock().unwrap().lead.merge_stop = Some(hand.key.clone());
        let m = self.post_message(run, "janus", "lead", "", &hand.prompt, &[]);
        self.send_steer(run, "lead", "", Steer::Message(m))
    }

    async fn dispatch_action(self: &Arc<Self>, run_id: &str, req: &ActionRequest) -> Result<(), Refused> {
        if let Some(expected) = req.expected_sequence {
            let actual = self.db.max_seq(run_id)?;
            if expected != actual {
                return Err(Refused::Conflict(format!("状态已变化：expectedSequence={expected}，当前为 {actual}")));
            }
        }
        let action = &req.action;
        // Only a record of where the result goes: the run needs no session for it.
        if let RunAction::MergeTarget { branch } = action {
            return Ok(self.set_merge_target(run_id, branch)?);
        }
        // Opening a chat looks at its record and its session, live or not.
        if let RunAction::Open = action {
            return self.open_chat(run_id).await;
        }
        let run = match self.run(run_id) {
            // The service holds it: `action` asks the rule with what the service knows.
            Some(run) => run,
            None => {
                let Some(row) = self.db.run(run_id)? else { return Err(Refused::NotFound) };
                let facts = self.stored_facts(&row);
                if let Some(op) = action.op() {
                    run_ops::allowed(&facts, op)?;
                }
                match action {
                    RunAction::Start => return self.start_now(run_id),
                    RunAction::Cancel => return self.cancel_queued(run_id),
                    // One that could not start has no snapshot to continue from: it queues again.
                    RunAction::ResumeRun if facts.never_started => {
                        self.requeue(run_id, "重新排队：上次没能开始")?;
                        self.pump();
                        return Ok(());
                    }
                    RunAction::ResumeRun => return Ok(self.resume_run(run_id).await.map(|_| ())?),
                    // Acceptance needs no live agents, so it also works for runs delivered before a restart.
                    RunAction::Accept => match self.accept_archived(run_id).await? {
                        None => return Ok(()),
                        // A message brought it back meanwhile: it is accepted as a live run.
                        Some(run) => run,
                    },
                    _ => {
                        run_ops::gate(&facts)?;
                        match action {
                            // Nothing has to run to take a message back: on record, it never
                            // reaches the agent, or its next message says to go by the new one.
                            RunAction::Retract { id, to } => return Ok(self.retract_stored(run_id, id, to).await?),
                            // Talking to an agent brings an interrupted run back first, and so does
                            // answering a Loop's question: they outlive its session.
                            RunAction::Message { .. } | RunAction::Goal { .. } => self.resume_run(run_id).await?,
                            RunAction::Answer { .. } if row.kind.questions_outlive_session() => {
                                self.resume_run(run_id).await?
                            }
                            _ => return Err(run_ops::not_going(&facts).into()),
                        }
                    }
                }
            }
        };
        Ok(self.action(&run, action)?)
    }

    /// Hand `cmd` to the open session of `agent` (or of `task`); a message for an agent without an
    /// open session waits for its next one.
    pub(super) fn send_steer(&self, run: &Run, agent: &str, task: &str, cmd: Steer) -> Result<()> {
        // Choosing the open session and leaving the message for the next one happen under one
        // lock, the one a session registers under: a session that opens meanwhile either is
        // chosen, or finds the message among the notes it takes when it starts.
        let left = {
            let mut st = run.st.lock().unwrap();
            match (st.session_for(agent, task), cmd) {
                (Some(tx), cmd) => {
                    tx.send(cmd).map_err(|_| anyhow!("这个会话已经结束"))?;
                    None
                }
                // No open session: keep the message for this agent's next one.
                (None, Steer::Message(m) | Steer::Goal(m)) if !agent.is_empty() => {
                    let id = m.id.clone();
                    st.notes.entry(agent.to_string()).or_default().push(Note::new(m, task));
                    Some(id)
                }
                (None, _) => bail!("{} 现在没有打开的会话", if agent.is_empty() { task } else { agent }),
            }
        };
        if let Some(id) = left {
            self.route_message(run, agent, "", 0, &id, Delivery::Next);
        }
        Ok(())
    }

    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_actions
    pub fn action(self: &Arc<Self>, run: &Arc<Run>, action: &RunAction) -> Result<()> {
        // Cancelling asks the rule itself, under the lock it changes the status in.
        if let Some(op) = action.op().filter(|op| *op != RunOp::Cancel) {
            run_ops::allowed(&self.live_facts(run), op)?;
        }
        match action {
            RunAction::Answer { key, task, answer, note } => self.answer(run, key, task, answer, note),
            RunAction::Approve { key, task, agent, allow, option, label } => {
                let text = match (label.as_deref().filter(|l| !l.is_empty()), allow) {
                    (Some(l), _) => format!("选择：{l}"),
                    (None, true) => "批准执行这一次".into(),
                    (None, false) => "拒绝执行".into(),
                };
                let kind = if *allow { EventKind::ApprovalGranted } else { EventKind::ApprovalDenied };
                let data = json!({ "key": key, "option": option });
                self.decide(
                    run,
                    key,
                    task,
                    agent,
                    ev(kind, "user", text).data(data),
                    Decision::Approval { allow: *allow, option: option.clone() },
                )
            }
            RunAction::Input { key, task, agent, action, content } => {
                let text = match action {
                    InputAction::Accept => "提交了填写的内容",
                    InputAction::Decline => "拒绝填写",
                    InputAction::Cancel => "取消了这个请求",
                };
                let content = if content.is_object() { content.clone() } else { json!({}) };
                let data = json!({ "key": key, "action": action, "content": content });
                self.decide(
                    run,
                    key,
                    task,
                    agent,
                    ev(EventKind::InputAnswered, "user", text).data(data),
                    Decision::Input { action: *action, content },
                )
            }
            RunAction::Pause | RunAction::Resume => self.pause(run, matches!(action, RunAction::Pause)),
            RunAction::Cancel => self.cancel(run),
            RunAction::Message { text, images, to } => {
                let text = crate::text::message(text);
                let text = text.as_str();
                if text.is_empty() && images.is_empty() {
                    bail!("消息不能为空");
                }
                // Pasted images are stored with the run; the text names each one. A message
                // refused here (an image that is not one) does not title a chat.
                let images = crate::attachments::save(&self.dirs(run), images)?;
                self.title_chat(run, text)?;
                let text = crate::attachments::with_lines(text, &images);
                // Shown the moment it is sent; its session routes it once it can.
                let recipient = if to.agent.is_empty() { self.assignee(run, &to.task) } else { to.agent.clone() };
                // After taking back a message the agent read, this one says to go by it instead; a
                // slash command runs on its own, as typed.
                let taken = if crate::text::is_command(&text) { None } else { self.read_and_taken_back(&run.id, to)? };
                let m = match &taken {
                    Some((id, said)) => self.post_retold(run, &recipient, &to.task, &text, &images, (id, said)),
                    None => self.post_message(run, "user", &recipient, &to.task, &text, &images),
                };
                // `/goal …` typed to a goal's lead is a new goal, as the goal action gives it: it
                // stops the running turn instead of waiting for it.
                let goal =
                    run.kind == RunKind::Goal && recipient == "lead" && to.task.is_empty() && lead::starts_goal(&text);
                self.send_steer(run, &to.agent, &to.task, if goal { Steer::Goal(m) } else { Steer::Message(m) })
            }
            // The lead's own command for a goal, in a message to it: it stops the lead's running
            // turn and goes in at once (`Steer::Goal`), and the view reads the goal from it
            // (`RunInfo::goal_now`).
            RunAction::Goal { text } => {
                let text = text.trim();
                if text.is_empty() {
                    bail!("目标不能为空");
                }
                if run.kind != RunKind::Goal {
                    bail!("只有目标任务有目标可改");
                }
                let m =
                    self.post_message(run, "user", "lead", "", &format!("/goal {}", lead::goal_condition(text)), &[]);
                self.send_steer(run, "lead", "", Steer::Goal(m))
            }
            RunAction::Control { id, value, via, to } => {
                let id = id.trim();
                if id.is_empty() || value.is_null() || value.as_str().is_some_and(|v| v.trim().is_empty()) {
                    bail!("切换会话选项要给出 id 和 value");
                }
                let control =
                    SessionControl { id: id.to_string(), value: value.clone(), via: via.unwrap_or(ControlVia::Config) };
                self.send_steer(run, &to.agent, &to.task, Steer::Control(control))
            }
            RunAction::Retract { id, to } => self.retract(run, id, to),
            RunAction::Interrupt(to) => self.send_steer(run, &to.agent, &to.task, Steer::Interrupt),
            RunAction::Takeover(to) => self.send_steer(run, &to.agent, &to.task, Steer::TakeOver),
            RunAction::Release(to) => self.send_steer(run, &to.agent, &to.task, Steer::Release),
            RunAction::Finish(to) => self.send_steer(run, &to.agent, &to.task, Steer::Finish),
            RunAction::Accept => self.accept_live(run),
            // The rule above refuses both for a live run.
            RunAction::Start | RunAction::ResumeRun => unreachable!("a live run neither starts nor resumes"),
            // Answered from the chat's record before a run is chosen (`open_chat`).
            RunAction::Open => unreachable!("opening a chat does not go through a live run"),
            RunAction::MergeTarget { branch } => self.set_merge_target(&run.id, branch),
        }
    }

    /// The agent that works on `task`; empty when the board has no such task.
    fn assignee(&self, run: &Run, task: &str) -> String {
        run.st.lock().unwrap().tasks.iter().find(|t| t.def.id == task).map(|t| t.agent.clone()).unwrap_or_default()
    }

    /// The person answers a question: a task's agent's, or the lead's (`ask_user`, no task).
    fn answer(&self, run: &Run, key: &str, task: &str, answer: &str, note: &str) -> Result<()> {
        let agent = match self.pending_owner(run, key)?.session {
            SessionKey::Lead => "lead".to_string(),
            SessionKey::Task(t) => self.assignee(run, &t),
        };
        self.emit(
            run,
            ev(EventKind::QuestionAnswered, "user", format!("回答：{answer}"))
                .task(task)
                .to(&agent)
                .data(json!({ "key": key, "answer": answer, "note": note })),
        );
        self.resolve(run, key, Decision::Answer { answer: answer.to_string(), note: note.to_string() })?;
        if task.is_empty() {
            // A Loop does not wait for the answer to its question: the answer wakes it.
            if let Some(def) = self.loop_of(&run.id) {
                self.wake_loop_later(&def.id, WakeReason::Answer);
            }
            return Ok(());
        }
        self.emit(
            run,
            ev(EventKind::AnswerDelivered, "janus", format!("通过 ACP 将回答发回 {task} 的会话"))
                .task(task)
                .to(&agent)
                .data(json!({ "key": key })),
        );
        Ok(())
    }

    /// The person decides an agent's approval or form: recorded as `e`, then handed to the
    /// session waiting on `key`.
    fn decide(&self, run: &Run, key: &str, task: &str, agent: &str, e: Ev, decision: Decision) -> Result<()> {
        self.pending_owner(run, key)?;
        let assignee = self.assignee(run, task);
        let to = if !assignee.is_empty() {
            assignee
        } else if agent.is_empty() {
            "lead".to_string()
        } else {
            agent.to_string()
        };
        self.emit(run, e.to(&to).task(task));
        self.resolve(run, key, decision)
    }

    fn pause(self: &Arc<Self>, run: &Arc<Run>, pause: bool) -> Result<()> {
        run.st.lock().unwrap().set_paused(pause)?;
        let (kind, text) = if pause {
            (EventKind::RunPaused, "暂停任务：进行中的尝试会继续完成，不再启动新子任务")
        } else {
            (EventKind::RunResumed, "继续任务")
        };
        self.emit(run, ev(kind, "user", text));
        self.ensure_driver(run);
        run.wake.notify_one();
        // A paused run gives its slot to the queue; resuming takes one again.
        self.pump();
        Ok(())
    }

    /// Stop a live run the rule lets stop (`run_ops::allowed`).
    fn cancel(&self, run: &Run) -> Result<()> {
        let delivered = self.last_delivery_seq(&run.id) > 0;
        let (conns, moved) = {
            // Asked and changed under one lock: a driver's own move (failed, interrupted,
            // delivered) comes wholly before, and the rule sees it, or after, and is dropped.
            let mut st = run.st.lock().unwrap();
            run_ops::allowed(&facts_in(run, &st, delivered), RunOp::Cancel)?;
            st.pending.clear();
            st.live.clear();
            let conns: Vec<Arc<AcpConn>> = st.conns.drain().map(|(_, c)| c).collect();
            self.emit(run, ev(EventKind::RunCancelled, "user", "取消这个目标"));
            (conns, self.move_status(run, &mut st, RunStatus::Cancelled))
        };
        for c in conns {
            tokio::spawn(async move { c.kill().await });
        }
        self.status_moved(run, RunStatus::Cancelled, moved);
        run.board_wake.notify_waiters();
        run.lead_nudge.notify_one();
        run.wake.notify_one();
        Ok(())
    }

    /// The person accepts a run that is live (its lead's conversation open).
    /// Accept a live run the rule lets accept (`run_ops::allowed`): delivered, its lead resting
    /// and nothing waiting on the person.
    fn accept_live(&self, run: &Run) -> Result<()> {
        // The lead's conversation stays open and works in the worktree, so it stays; the next
        // start removes it once nothing works there (`recover`).
        let (text, data) = self.accept_worktree(&run.id, run.worktree.as_ref(), &run.base_ref, &run.goal, false)?;
        self.emit(run, ev(EventKind::RiskAccepted, "user", text).data(data));
        self.set_status(run, RunStatus::Accepted);
        Ok(())
    }

    pub async fn accept_archived(&self, run_id: &str) -> Result<Option<Arc<Run>>> {
        let _turn = self.gates.revival.lock().await;
        if let Some(run) = self.run(run_id) {
            return Ok(Some(run));
        }
        let status = self.db.run(run_id)?.map(|r| r.status).context("run not found")?;
        if status != RunStatus::Delivered {
            bail!("只有已交付的任务 可以验收");
        }
        let row = self.db.run(run_id)?.context("run not found")?;
        let worktree = WorktreeOf::of_config(&row.config);
        let base_ref = row.config["baseRef"].as_str().unwrap_or_default();
        let (text, data) = self.accept_worktree(run_id, worktree.as_ref(), base_ref, row.goal.as_str(), true)?;
        self.record(run_id, ev(EventKind::RiskAccepted, "user", text).data(data))?;
        self.set_stored_status(run_id, RunStatus::Accepted)?;
        Ok(None)
    }

    /// What the run-action rule reads about a run the service holds: its memory of it.
    pub(crate) fn live_facts(&self, run: &Run) -> OpFacts {
        let delivered = self.last_delivery_seq(&run.id) > 0;
        facts_in(run, &run.st.lock().unwrap(), delivered)
    }

    /// What the run-action rule reads about a run the service does not hold: its record.
    pub(crate) fn stored_facts(&self, row: &RunRow) -> OpFacts {
        OpFacts {
            status: row.status,
            kind: row.kind,
            live: false,
            delivered: self.last_delivery_seq(&row.id) > 0,
            // A goal run that left the queue but never got its snapshot (`config.team`).
            never_started: never_started(row),
            lead_busy: false,
            asking: false,
            // A pause lives in the service's memory; a run it does not hold is not at work.
            paused: false,
        }
    }

    /// After a restart nothing is running: close orphaned attempts and mark their runs interrupted.
    /// Bring an interrupted run back from its event log: finished tasks stay finished, unfinished
    /// ones start again (reopening their old session when possible), and the lead goes on in its own
    /// session when its agent can load it, or in a new one told where the board stands.
    // @project-doc docs/domains/20261031-run_lifecycle.md#recovery
    /// Open run `run_id` again for the person (`resume_run_by`).
    pub async fn resume_run(self: &Arc<Self>, run_id: &str) -> Result<Arc<Run>> {
        self.resume_run_by(run_id, Asker::Person).await
    }

    /// Open run `run_id` again, its agents waiting for seats as `asker` (a Loop's timer as a
    /// schedule, the person's message first).
    pub async fn resume_run_by(self: &Arc<Self>, run_id: &str, asker: Asker) -> Result<Arc<Run>> {
        // A session closing to free its seat (`park`) is not reused: wait for its run to leave
        // memory, then open it anew, so nothing sent now goes to the closing session.
        for _ in 0..600 {
            match self.run(run_id) {
                Some(run) if run.st.lock().unwrap().lead.parked => tokio::time::sleep(Duration::from_millis(50)).await,
                _ => break,
            }
        }
        let _turn = self.gates.revival.lock().await;
        if let Some(run) = self.run(run_id) {
            return Ok(run);
        }
        let row = self.db.run(run_id)?.context("run not found")?;
        let previous = row.status;
        let kind = Some(row.kind).context("这个任务的类型无法读取")?;
        // Delivered and accepted runs reopen as a conversation; interrupted and failed runs
        // rebuild the board and continue the goal. A chat (and a Loop's session) is always a
        // conversation: whatever ended its session (a restart, the agent exiting), the next
        // message (or wake) reopens it.
        // @project-doc docs/domains/20261120-chats.md#chat_session
        let conversation = kind.single_session() || matches!(previous, RunStatus::Delivered | RunStatus::Accepted);
        if !kind.resumable(previous).map_err(|why| anyhow!(why))? {
            bail!("只有中断、失败、已交付或已验收的子任务可以继续");
        }
        let events = self.db.events(run_id, 0)?;
        let config = &row.config;
        let mut team: Vec<Member> =
            serde_json::from_value(config["team"].clone()).context("这个子任务的团队记录无法读取")?;
        for m in team.iter_mut() {
            // A conversation only needs the lead. A collaborator's adapter may have changed or
            // been removed since the run; its task will report that if new work uses it.
            if conversation && !m.lead {
                continue;
            }
            self.spec_for(&m.connection)?;
        }
        let base_ref = config["baseRef"].as_str().unwrap_or("").to_string();
        let cwd = PathBuf::from(row.cwd.as_str());
        // An accepted run's worktree was removed; working again brings it back where the last
        // merge-back left the result (or where the run started).
        let worktree = WorktreeOf::of_config(config);
        if let Some(w) = &worktree {
            let merged = self.last_merged(run_id)?;
            let _writing = self.gates.worktree_writes.lock().unwrap_or_else(|p| p.into_inner());
            crate::worktrees::ensure(
                &w.repo,
                &self.worktree_root(run_id),
                merged.as_deref().unwrap_or(&base_ref),
                run_id,
            )?;
        }
        let run = Arc::new(Run::new(RunRecord {
            id: run_id.to_string(),
            kind,
            goal: row.goal.as_str().to_string(),
            cwd,
            worktree,
            team,
            git: config["git"] == true && !base_ref.is_empty(),
            base_ref,
            brief: config["workspace"]["brief"].as_str().unwrap_or("").trim().to_string(),
            goal_images: config["goalImages"].as_array().cloned().unwrap_or_default(),
            lang: crate::lang::Lang::of_config(config),
            last_seq: self.db.max_seq(run_id)?,
            status: if conversation { previous } else { RunStatus::Running },
            asker,
        }));

        // The board's tasks are every orchestration the lead got accepted.
        // Each with the last event before its orchestration: what the lead knew when it planned it.
        let board: Vec<_> = events
            .iter()
            .filter(|e| e.kind() == EventKind::OrchestrationAccepted)
            .filter_map(|e| {
                let d = e.data.as_ref()?;
                Some((e.seq, d["plannedSeq"].as_i64(), d["tasks"].as_array()?))
            })
            .flat_map(|(seq, planned, tasks)| tasks.iter().map(move |t| (seq, planned, t)))
            .collect();
        let (mut done, mut open) = (0, 0);
        let mut tasks = vec![];
        for (accepted_seq, planned, item) in board {
            let (task, reload) = restored_task(&events, accepted_seq, planned, item)?;
            if task.status() == TaskStatus::Succeeded {
                done += 1;
            } else {
                open += 1;
                if let Some(session) = reload {
                    let reload = Reload { session, broke: BrokeOff::Restart };
                    run.st.lock().unwrap().resume_session.insert(task.def.id.clone(), reload);
                }
            }
            tasks.push(task);
        }
        run.st.lock().unwrap().tasks = tasks;
        // What the tasks left in the workspace and what was already reported about it, so peers,
        // conflicts and the out-of-date marks carry on where they were.
        restore_traces(&mut run.st.lock().unwrap(), &events);
        // Messages that were sent, queued or left for an agent but never reached it survive the
        // restart: every message not delivered, not joined into a turn (steer / prompt) and not
        // taken back. One sent after taking back a message the agent read says so again.
        restore_notes(&mut run.st.lock().unwrap(), &events, run.lang);
        if kind.questions_outlive_session() {
            self.restore_loop_questions(&run, &events);
        }
        self.runs.lock().unwrap().insert(run_id.to_string(), run.clone());
        if conversation {
            // No scheduler and no automatic goal: the lead session comes back for a regular
            // conversation, and the message that asked for it is queued as a note.
            self.spawn_conversation(run.clone());
            return Ok(run);
        }
        self.set_status(&run, RunStatus::Running);
        // What each task came back as, so the app rebuilds the same state.
        let restored: Vec<Value> = run
            .st
            .lock()
            .unwrap()
            .tasks
            .iter()
            .map(|t| json!({ "id": t.def.id, "status": t.status(), "blockedBy": t.blocked_by() }))
            .collect();
        // Only a restart continues a goal on a schedule's behalf; the person continues it by hand.
        let auto = asker == Asker::Schedule;
        let (actor, who) = if auto { ("janus", "服务重启后自动") } else { ("user", "") };
        self.emit(
            &run,
            ev(
                EventKind::RunRecovered,
                actor,
                format!("{who}从中断处继续：看板上 {done} 个子任务已完成，{open} 个子任务接着做，负责人接着推进目标"),
            )
            .data(json!({ "phase": "running", "done": done, "open": open, "tasks": restored, "auto": auto })),
        );
        self.launch(run.clone(), Phase::Goal { resumed: true });
        Ok(run)
    }

    /// What happens to unfinished run `run_id` once the restarted service listens. A goal goes on
    /// by itself: nobody may be watching (a Loop dispatched it, the person is away), and work left
    /// interrupted would wait forever. A run the person paused waits for them. So does one that
    /// went on by itself after the last restart and was cut off again before any agent did
    /// anything: continuing it once more might only repeat whatever stopped the service.
    // @project-doc docs/domains/20261031-run_lifecycle.md#recovery
    fn goes_on_after_restart(&self, run_id: &str) -> Result<AfterRestart> {
        let Some(row) = self.db.run(run_id)? else { return Ok(AfterRestart::Person) };
        if !row.kind.delivers() {
            return Ok(AfterRestart::Person);
        }
        // Paused as the run's view replays it: the same rule as the service's memory
        // (`RunStatus::holds_pause`), so a pause the run moved on from (delivered, then a message)
        // or a continue ended does not hold.
        if self.views.current(run_id, |after| self.db.events(run_id, after), |f| f.state.run.paused)? {
            return Ok(AfterRestart::Paused);
        }
        let recovered = self.db.latest_event(run_id, EventKind::RunRecovered)?;
        let since = recovered.as_ref().map(|e| e.seq).unwrap_or(0);
        if recovered.is_some_and(|e| e.data.is_some_and(|d| d["auto"] == true)) {
            let worked = self.db.events(run_id, since)?.iter().any(|e| e.kind().is_agent_progress());
            if !worked {
                return Ok(AfterRestart::NoProgress);
            }
        }
        Ok(AfterRestart::GoesOn)
    }

    /// Continue the goal runs `recover` set aside (`continuing`), one after another, each as if a
    /// schedule started it: they take their slots back before the queue hands out new ones.
    // @project-doc docs/domains/20261031-run_lifecycle.md#recovery
    pub fn continue_after_restart(self: &Arc<Self>) {
        let mut ids: Vec<String> = self.continuing.lock().unwrap().iter().cloned().collect();
        ids.sort();
        let app = self.clone();
        tokio::spawn(async move {
            for id in ids {
                let resumed = app.resume_run_by(&id, Asker::Schedule).await;
                // Working again (it holds its slot as a running run now), or waiting for the person.
                app.continuing.lock().unwrap().remove(&id);
                if let Err(err) = resumed {
                    crate::config::logged(
                        app.record(
                            &id,
                            ev(
                                EventKind::RunInterrupted,
                                "janus",
                                format!("服务重启后没能自动继续：{err:#}。可以从中断处继续"),
                            )
                            .data(json!({ "after": AfterRestart::Person, "error": format!("{err:#}") })),
                        ),
                        "recording that a run did not continue after the restart",
                    );
                    crate::config::log(format!("could not continue run {id} after the restart: {err:#}"));
                }
                app.pump();
            }
        });
    }

    /// Whoever waited on a decision waited in the process that just stopped, so a card still open
    /// in a run's log can no longer be acted on (a delivered run's included, which has no
    /// `run.interrupted` to clear it): it is withdrawn. A Loop's questions wait for their answer
    /// across restarts (`restore_loop_questions`).
    // @project-doc docs/domains/20261031-run_lifecycle.md#recovery
    fn withdraw_stale_requests(&self) -> Result<()> {
        for asked in self.db.open_requests()? {
            let kind = self.db.run(&asked.run_id)?.map(|r| r.kind).unwrap_or_default();
            if asked.kind() == EventKind::QuestionEscalated && kind.questions_outlive_session() {
                continue;
            }
            let Some(key) = asked.data.as_ref().and_then(|d| d["key"].as_str()) else { continue };
            let mut e = ev(EventKind::DecisionWithdrawn, "janus", "服务重启了，没有人再等这个回答，撤回这个请求")
                .data(json!({ "key": key }));
            if let Some(task) = asked.task.as_deref().filter(|t| !t.is_empty()) {
                e = e.task(task).attempt(asked.attempt.unwrap_or_default());
            }
            self.record(&asked.run_id, e)?;
        }
        Ok(())
    }

    pub fn recover(&self) -> Result<()> {
        self.db.interrupt_commands()?;
        for (run_id, task, n) in self.db.orphaned_attempts()? {
            self.db.update_attempt(
                &run_id,
                &task,
                n,
                AttemptStatus::Interrupted,
                AttemptUpdate { error: Some("编排器重启"), ended: Some(now_ms()), ..Default::default() },
            )?;
        }
        for run_id in self.db.unfinished_runs()? {
            // Taken off the queue but not set up yet: it goes back in its place.
            if self.db.run(&run_id)?.is_some_and(|r| never_started(&r)) {
                self.requeue(&run_id, "服务重启时这个任务还在准备，重新排队")?;
                continue;
            }
            let goes_on = self.goes_on_after_restart(&run_id)?;
            let text = match goes_on {
                AfterRestart::GoesOn => "编排器重启，进行中的 Agent 会话已关闭。服务启动后自动从中断处继续",
                AfterRestart::Paused => "编排器重启，进行中的 Agent 会话已关闭。重启前已暂停，等你从中断处继续",
                AfterRestart::NoProgress => {
                    "编排器重启，进行中的 Agent 会话已关闭。上次重启后自动继续，还没有任何进展又中断了，等你决定是否继续"
                }
                AfterRestart::Person => {
                    "编排器重启，进行中的 Agent 会话已关闭。可以从中断处继续，或者直接给某个 Agent 发消息"
                }
            };
            self.record(&run_id, ev(EventKind::RunInterrupted, "janus", text).data(json!({ "after": goes_on })))?;
            self.db.set_run_status(&run_id, RunStatus::Interrupted)?;
            if goes_on == AfterRestart::GoesOn {
                self.continuing.lock().unwrap().insert(run_id);
            }
        }
        self.withdraw_stale_requests()?;
        // An accepted run kept its worktree while its conversation was open; nothing works there
        // after a restart, and the result is back where the run started. One whose conversation
        // worked on files after the acceptance keeps that work and is delivered again, which
        // merges it. Any other worktree git cannot read (Janus home moved and its repair failed
        // then) is repaired.
        for row in self.db.worktree_runs()? {
            let Some(repo) = row.config["worktree"]["repo"].as_str() else { continue };
            let id = row.id.as_str();
            let base_ref = row.config["baseRef"].as_str().unwrap_or_default();
            if row.status == RunStatus::Accepted && self.moved_on_since_merge(id, base_ref) {
                if let Err(err) = self.redeliver_after_restart(id) {
                    crate::config::log(format!("could not deliver accepted run {id} again: {err:#}"));
                }
                continue;
            }
            let _writing = self.gates.worktree_writes.lock().unwrap_or_else(|p| p.into_inner());
            if row.status != RunStatus::Accepted {
                crate::worktrees::heal(Path::new(repo), &self.worktree_root(id));
                continue;
            }
            let kept = self.cfg.layout.deleted_runs();
            if let Err(err) = crate::worktrees::remove(Path::new(repo), &self.worktree_root(id), &kept, id) {
                crate::config::log(format!("could not remove the worktree of accepted run {id}: {err:#}"));
            }
        }
        Ok(())
    }
}

/// Task `item` of the orchestration the lead got accepted at `accepted_seq` (planned at `planned`),
/// as run `events` left it, and the session to reload for it: its last one, when an attempt
/// was still open when Janus stopped.
fn restored_task(
    events: &[Event],
    accepted_seq: i64,
    planned: Option<i64>,
    item: &Value,
) -> Result<(Task, Option<String>)> {
    let mut def: TaskDef = serde_json::from_value(item.clone())?;
    def.assignee = item["agent"].as_str().unwrap_or("").to_string();
    let id = def.id.clone();
    // The lead may have retried it with new instructions or acceptance criteria, and in a
    // chosen session; a verification of reworked work checks it again after it.
    let mut last_reopen_seq = 0i64;
    let mut reopen = None;
    for e in events.iter().filter(|e| e.kind() == EventKind::TaskReopened && e.task.as_deref() == Some(id.as_str())) {
        let d = e.data.clone().unwrap_or_default();
        if let Some(i) = d["instructions"].as_str() {
            def.desc = i.to_string();
        }
        if let Some(a) = d["accept"].as_array() {
            def.accept = a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect();
        }
        reopen = Reopen::of_event(&d);
        if let Some(Reopen::Reverify { target }) = &reopen
            && !def.deps.contains(target)
        {
            def.deps.push(target.clone());
        }
        last_reopen_seq = e.seq;
    }
    let agent = def.assignee.clone();
    let mine = |kind: EventKind| -> Vec<&Event> {
        events.iter().filter(|e| e.kind() == kind && e.task.as_deref() == Some(id.as_str())).collect()
    };
    // An attempt started since took it.
    if mine(EventKind::AttemptStarted).iter().any(|e| e.seq > last_reopen_seq) {
        reopen = None;
    }
    let attempts = mine(EventKind::AttemptStarted).len() as i64;
    // The current retry budget starts at the last user retry.
    let retry_base = events
        .iter()
        .rposition(|e| e.kind() == EventKind::TaskReopened && e.task.as_deref() == Some(id.as_str()))
        .map(|j| {
            events[..j]
                .iter()
                .filter(|e| e.kind() == EventKind::AttemptStarted && e.task.as_deref() == Some(id.as_str()))
                .count() as i64
        })
        .unwrap_or(0);
    // Only an attempt that was still open when the orchestrator stopped is reloaded;
    // a finished one (failed or succeeded) starts a fresh session.
    let interrupted_attempt = events
        .iter()
        .rposition(|e| e.kind() == EventKind::AttemptStarted && e.task.as_deref() == Some(id.as_str()))
        .is_some_and(|j| {
            !events[j + 1..].iter().any(|e| {
                e.task.as_deref() == Some(id.as_str())
                    && matches!(
                        e.kind(),
                        EventKind::AttemptFailed
                            | EventKind::TaskSucceeded
                            | EventKind::TaskReopened
                            | EventKind::AttemptLateResult
                    )
            })
        });
    let succeeded = events
        .iter()
        .rfind(|e| {
            e.task.as_deref() == Some(id.as_str())
                && matches!(e.kind(), EventKind::TaskSucceeded | EventKind::TaskReopened)
        })
        .filter(|e| e.kind() == EventKind::TaskSucceeded);
    // A finished task's conclusion carries its whole result; an unfinished one has the last
    // result it submitted.
    let concluded = succeeded.and_then(|e| e.data.clone());
    let result = concluded
        .as_ref()
        .or_else(|| mine(EventKind::ResultSubmitted).last().and_then(|e| e.data.as_ref()))
        .map(result_from_json);
    let trace_gaps: Vec<String> = concluded
        .as_ref()
        .and_then(|d| d["traceGaps"].as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    let artifacts: Vec<Artifact> =
        mine(EventKind::ArtifactCreated).iter().filter_map(|e| Artifact::of_event(e)).collect();
    let last_session = mine(EventKind::AttemptStarted)
        .last()
        .and_then(|e| e.data.as_ref().and_then(|d| d["session"].as_str().map(str::to_owned)));
    let last_task_event = events
        .iter()
        .filter(|e| e.task.as_deref() == Some(id.as_str()))
        .rfind(|e| {
            matches!(
                e.kind(),
                EventKind::TaskSucceeded
                    | EventKind::TaskFailed
                    | EventKind::TaskBlocked
                    | EventKind::TaskSkippedByDecision
                    | EventKind::TaskReopened
            )
        })
        .map(|e| e.kind());
    // Everything unfinished restarts from `pending`: the sessions and open requests of a
    // restart are gone, so a task that was waiting on a person cannot stay waiting.
    let status = match last_task_event {
        Some(EventKind::TaskSucceeded) => TaskStatus::Succeeded,
        Some(EventKind::TaskFailed) => TaskStatus::Failed,
        Some(EventKind::TaskBlocked) => TaskStatus::Blocked,
        Some(EventKind::TaskSkippedByDecision) => TaskStatus::SkippedByDecision,
        _ => TaskStatus::Pending,
    };
    // What a blocked task waits on: its failed dependency.
    let blocked = events.iter().rfind(|e| e.task.as_deref() == Some(id.as_str()) && e.kind() == EventKind::TaskBlocked);
    let blocked_by = blocked.and_then(|e| e.data.as_ref()?["dependency"].as_str()).map(str::to_owned);
    // Only an attempt still open when Janus stopped goes back into its session.
    let reload = last_session.filter(|_| status == TaskStatus::Pending && interrupted_attempt);
    // A recorded negative gate is evidence of ordering even in logs written before plannedSeq.
    let planned = planned.unwrap_or_else(|| {
        let mut before = accepted_seq - 1;
        if let (TaskStatus::Blocked, Some(block), Some(dep)) = (status, blocked, blocked_by.as_deref())
            && block.data.as_ref().is_some_and(|d| d["verdict"].is_string())
            && let Some(result) = events
                .iter()
                .rfind(|e| e.seq < block.seq && e.kind() == EventKind::TaskSucceeded && e.task.as_deref() == Some(dep))
        {
            before = before.min(result.seq - 1);
        }
        before
    });
    let mut task = Task::new(def, agent, planned);
    // Rebuilding the board, not a transition: the event log already decided this state.
    task.restore(match status {
        TaskStatus::Succeeded => TaskPhase::Succeeded,
        TaskStatus::Failed => TaskPhase::Failed,
        TaskStatus::Blocked => TaskPhase::Blocked { by: blocked_by.unwrap_or_default() },
        TaskStatus::SkippedByDecision => TaskPhase::SkippedByDecision {
            because: mine(EventKind::TaskSkippedByDecision)
                .last()
                .and_then(|e| e.data.as_ref()?["dependency"].as_str().map(str::to_owned)),
        },
        // Everything unfinished restarts from pending (see above).
        _ => TaskPhase::Pending,
    });
    task.attempts = attempts;
    task.result = result;
    task.last_success_seq = succeeded.map(|e| e.seq);
    task.trace_gaps = trace_gaps;
    task.reopen = reopen;
    task.artifacts = artifacts;
    task.retry_base = retry_base;
    let since = events
        .iter()
        .rposition(|e| e.kind() == EventKind::TaskReopened && e.task.as_deref() == Some(id.as_str()))
        .map(|j| events[j].seq)
        .unwrap_or(0);
    task.amendments = mine(EventKind::ResultAmended)
        .iter()
        .filter(|e| e.seq > since)
        .filter_map(|e| e.data.as_ref().and_then(|d| d["text"].as_str().map(str::to_owned)))
        .collect();
    Ok((task, reload))
}

/// What the tasks left in the workspace, and what was already reported about it, from run
/// `events`.
fn restore_traces(st: &mut RunState, events: &[Event]) {
    for e in events {
        let Some(d) = e.data.as_ref() else { continue };
        let paths: Vec<String> =
            d["paths"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
        match (e.kind(), e.task.as_deref()) {
            (EventKind::ToolCall, Some(task)) if !paths.is_empty() => st.traces.record(task, &paths, e.seq),
            (EventKind::ToolCall, None) if e.actor == "lead" && !paths.is_empty() => {
                st.traces.record_lead(&paths, e.seq);
            }
            (EventKind::LeadEdited, None) => {
                st.traces.record_lead_after_plan(&paths);
            }
            (EventKind::LeadRouted, None) => {
                st.traces.record_lead_tool_after_plan(d["tool"].as_str().unwrap_or_default());
            }
            (EventKind::TaskConflict, Some(task)) => {
                let kind = if d["owned"] == true { Overlap::Owned } else { Overlap::Same };
                if d["byLead"] == true {
                    for p in &paths {
                        st.traces.first_actor_report(
                            kind,
                            crate::traces::Actor::Lead,
                            crate::traces::Actor::task(task),
                            p,
                        );
                    }
                } else {
                    let other = d["other"].as_str().unwrap_or_default();
                    for p in &paths {
                        st.traces.first_report(kind, task, other, p);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The messages in run `events` that never reached their agent, queued for it again.
fn restore_notes(st: &mut RunState, events: &[Event], lang: crate::lang::Lang) {
    let taken = taken_back(events);
    let said = |id: &str| {
        events.iter().find_map(|e| {
            let d = e.data.as_ref()?;
            (e.kind() == EventKind::UserMessage && d["id"] == id).then(|| text_of(d))
        })
    };
    for (i, e) in events.iter().enumerate() {
        let Some(agent) = e.to.as_deref() else {
            continue;
        };
        let d = e.data.clone().unwrap_or_default();
        if e.kind() != EventKind::UserMessage {
            continue;
        }
        let Some(id) = d["id"].as_str() else { continue };
        if !reached_agent(id, &events[i + 1..]) && !taken.contains(id) {
            let text = match d["replaces"].as_str().and_then(said) {
                Some(before) => format!("{}{}", super::messages::after_retract(&before, lang), text_of(&d)),
                None => text_of(&d),
            };
            let msg = Msg { id: id.to_string(), text };
            st.notes.entry(agent.to_string()).or_default().push(Note::new(msg, e.task.as_deref().unwrap_or("")));
        }
    }
}

wire_enum! {
    /// What a restart leaves an unfinished run to (`run.interrupted`'s `data.after`).
    pub enum AfterRestart {
        /// A goal: it continues by itself once the service listens.
        GoesOn = "goes_on",
        /// The person paused it before the restart: it waits for them.
        Paused = "paused",
        /// It continued by itself after the last restart and no agent did anything before this
        /// one: it waits for the person.
        NoProgress = "no_progress",
        /// A chat, a Loop's session, a consolidation, or a run that could not be continued: the
        /// next message or wake opens it, or the person continues it.
        Person = "person",
    }
}

/// What a request to act on a run came to.
pub enum ActionReply {
    Done,
    /// A request with a `commandId` whose action already took effect: nothing was done again.
    Duplicate,
    /// An answer to a request somebody already answered or withdrew (on the Mac, on a phone, by
    /// the steward): nothing was done, and there is nothing left to do.
    Settled(Settled),
}

crate::wire::wire_enum! {
    /// How a request the person answers again was settled before.
    pub enum Settled {
        Answered = "answered",
        Withdrawn = "withdrawn",
    }
}

impl Settled {
    /// What the person reads instead of an error.
    pub fn text(self, l: crate::lang::Lang) -> &'static str {
        match self {
            Settled::Answered => l.pick("这个请求已经在别处回答了", "This request was already answered elsewhere"),
            Settled::Withdrawn => {
                l.pick("这个请求已经撤回了，不用再回答", "This request was withdrawn; there is nothing to answer")
            }
        }
    }
}

/// Why a request to act on a run, or to delete it, was turned down.
#[derive(Debug)]
pub enum Refused {
    NotFound,
    /// The run's state does not allow it now (a delete: the run is still working; stop it first).
    Conflict(String),
    Invalid(anyhow::Error),
}

impl From<anyhow::Error> for Refused {
    /// A refusal of the run-action rule keeps its kind: the run's state refuses (409), or the
    /// request does (400).
    fn from(err: anyhow::Error) -> Refused {
        match err.downcast_ref::<run_ops::Why>() {
            Some(why) if why.conflict() => Refused::Conflict(why.to_string()),
            _ => Refused::Invalid(err),
        }
    }
}

impl From<run_ops::Why> for Refused {
    fn from(why: run_ops::Why) -> Refused {
        anyhow::Error::new(why).into()
    }
}

/// A goal run that left the queue but never got its snapshot (`config.team`).
fn never_started(row: &RunRow) -> bool {
    row.kind.delivers() && row.config["team"].is_null()
}

/// The ids of the messages the person took back (`message.retracted`).
pub(super) fn taken_back(events: &[Event]) -> HashSet<&str> {
    events
        .iter()
        .filter(|e| e.kind() == EventKind::MessageRetracted)
        .filter_map(|e| e.data.as_ref().and_then(|d| d["id"].as_str()))
        .collect()
}

fn text_of(d: &Value) -> String {
    d["text"].as_str().unwrap_or_default().to_string()
}

/// Whether the person's message `id` reached its agent according to the events after it: joined
/// into a turn (steer / prompt) or delivered with a session. One that did not is still waiting.
pub(super) fn reached_agent(id: &str, later: &[Event]) -> bool {
    let routed = later
        .iter()
        .rev()
        .find(|x| x.kind() == EventKind::MessageRouted && x.data.as_ref().is_some_and(|x| x["id"] == id));
    let joined =
        routed.is_some_and(|x| x.data.as_ref().unwrap()["delivery"].as_str().is_some_and(Delivery::reached_turn));
    joined
        || later.iter().any(|x| {
            x.kind() == EventKind::MessageDelivered
                && x.data.as_ref().is_some_and(|x| x["ids"].as_array().is_some_and(|ids| ids.iter().any(|v| v == id)))
        })
}

/// What the run-action rule reads about a run the service holds, from its state `st`, held by
/// the caller.
fn facts_in(run: &Run, st: &RunState, delivered: bool) -> OpFacts {
    OpFacts {
        status: st.status,
        kind: run.kind,
        live: true,
        delivered,
        never_started: false,
        lead_busy: st.lead.in_turn,
        asking: !st.pending.is_empty(),
        paused: st.paused(),
    }
}
