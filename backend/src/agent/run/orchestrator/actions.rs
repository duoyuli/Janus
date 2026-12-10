//! What the person does to a run: actions and accepting an archived delivery. Resuming a run and
//! recovering after a restart are in `recovery`.

use super::*;
use crate::agent::record::RecordKind;
use crate::team::goal::lead;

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
    /// Answer a question a subtask's agent, or the lead (`ask_user`, no subtask), is waiting on.
    Answer {
        key: String,
        #[serde(default)]
        subtask: String,
        #[serde(default)]
        answer: String,
        #[serde(default)]
        note: String,
    },
    /// Decide an agent's approval request; `option` is the agent's own `optionId`.
    Approve {
        key: String,
        #[serde(default)]
        subtask: String,
        #[serde(default)]
        member: String,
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
        subtask: String,
        #[serde(default)]
        member: String,
        action: InputAction,
        #[serde(default)]
        content: Value,
    },
    /// A message for a session: a member's (`member`) or a subtask's (`subtask`).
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
    TakeOver(SessionTarget),
    HandBack(SessionTarget),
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

/// The session an action is for: an agent's open session, or a subtask's.
#[derive(Deserialize, Debug, Clone, Default)]
pub struct SessionTarget {
    #[serde(default)]
    pub member: String,
    #[serde(default)]
    pub subtask: String,
}

impl SessionTarget {
    /// The conversation it names in the run's view: a subtask's, or else an agent's.
    pub fn conversation(&self) -> (Option<&str>, Option<&str>) {
        if self.subtask.is_empty() { (None, Some(self.member.as_str())) } else { (Some(self.subtask.as_str()), None) }
    }
}

impl RunAction {
    /// The action on the whole run it is, which `run_ops::allowed` answers.
    pub(crate) fn op(&self) -> Option<RunOp> {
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
    pub(crate) fn name(&self) -> &'static str {
        match self {
            RunAction::Answer { .. } => "answer",
            RunAction::Approve { .. } => "approve",
            RunAction::Input { .. } => "input",
            RunAction::Message { .. } => "message",
            RunAction::Goal { .. } => "goal",
            RunAction::Control { .. } => "control",
            RunAction::Retract { .. } => "retract",
            RunAction::Interrupt(_) => "interrupt",
            RunAction::TakeOver(_) => "takeOver",
            RunAction::HandBack(_) => "handBack",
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
        if self.db.record(run_id)?.is_none() {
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
                    return Err(Refused::Conflict(anyhow!("commandId {id} 的操作还在执行，结束前无法确认是否生效")));
                }
                Some(CommandState::Interrupted) => {
                    return Err(Refused::Conflict(anyhow!(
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
                crate::base::config::log(format!("could not record command {id} of {run_id}: {err:#}"));
            }
        }
        done.map(|()| ActionReply::Done)
    }

    /// Accepting stopped on something that takes judgement (`crate::agent::run::model::worktrees::Stop`). Nothing
    /// changed on the person's side, so the run stays delivered and its lead deals with it
    /// (`hand_merge_to_lead`), as often as the person accepts.
    // @project-doc docs/domains/20261206-run_workdir.md#workdir_model
    async fn hand_back_to_lead(self: &Arc<Self>, run_id: &str, hand: &HandBack) -> Result<(), Refused> {
        let run = self.resume_run(run_id).await?;
        self.hand_merge_to_lead(&run, hand)?;
        Ok(())
    }

    /// Bringing the result back stopped on something that takes judgement: the lead deals with it
    /// (`hand.prompt` says how), asking the person where the choice is theirs, and each of its
    /// turns delivers the run again until one merges (`merge_stop`).
    pub(super) fn hand_merge_to_lead(&self, run: &Run, hand: &HandBack) -> Result<()> {
        self.emit(
            run,
            ev(EventKind::RunMergeHandedBack, "janus", format!("把结果带回时停下，交给负责人处理：{}", hand.why))
                .to("lead")
                .data(json!({ "stop": hand.key })),
        );
        let m = self.post_message(run, Sender::Janus, "lead", "", &hand.prompt, &[]);
        self.send_steer(run, "lead", "", Steer::Message(m))
    }

    /// What stopped bringing the result back that the lead was handed and no delivery has merged
    /// since (`crate::agent::run::model::worktrees::Stop::key`). Until a delivery merges, each of the lead's turns
    /// delivers the run again, and a delivery that stops on the same thing is not handed over once
    /// more: the lead's turn left it as it was, so the person says what to do instead of the lead
    /// going round in circles. Read from the events, so a parked or restarted run keeps it.
    pub(crate) fn merge_stop(&self, run_id: &str) -> Option<String> {
        let kinds = [EventKind::RunMergeHandedBack, EventKind::RunDelivered];
        let events =
            crate::base::config::logged(self.db.events_of_kinds(run_id, &kinds), "reading the last merge stop")?;
        let last = events.iter().rev().find(|e| {
            e.kind() == EventKind::RunMergeHandedBack
                || e.data
                    .as_ref()
                    .and_then(|d| crate::agent::run::model::status::MergeState::parse(d["merge"]["state"].as_str()?))
                    .is_some_and(|s| {
                        matches!(
                            s,
                            crate::agent::run::model::status::MergeState::Merged
                                | crate::agent::run::model::status::MergeState::Nothing
                        )
                    })
        })?;
        (last.kind() == EventKind::RunMergeHandedBack)
            .then(|| last.data.as_ref()?["stop"].as_str().map(str::to_owned))?
    }

    async fn dispatch_action(self: &Arc<Self>, run_id: &str, req: &ActionRequest) -> Result<(), Refused> {
        if let Some(expected) = req.expected_sequence {
            let actual = self.db.max_seq(run_id)?;
            if expected != actual {
                return Err(Refused::Conflict(anyhow!("状态已变化：expectedSequence={expected}，当前为 {actual}")));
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
        let run = match self.holding(run_id) {
            // The service holds it: `action` asks the rule with what the service knows.
            Some(Holding::Run(run)) => run,
            Some(Holding::Solo(solo)) => return Ok(self.solo_action(&solo, action)?),
            None => {
                let Some(row) = self.db.record(run_id)? else { return Err(Refused::NotFound) };
                if row.kind.solo().is_some() {
                    return self.dispatch_stored_solo(&row, action).await;
                }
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
                            // answering the lead's question, the one kind of card that outlives the
                            // session that asked (`Pending::outlives_session`).
                            RunAction::Message { .. } | RunAction::Goal { .. } | RunAction::Answer { .. } => {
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

    /// Hand `cmd` to the open session of `agent` (or of `subtask`); a message for an agent without an
    /// open session waits for its next one.
    pub(crate) fn send_steer<H: Holder + ?Sized>(
        &self,
        run: &H,
        member: &str,
        subtask: &str,
        cmd: Steer,
    ) -> Result<()> {
        // Choosing the open session and leaving the message for the next one happen under one
        // lock, the one a session registers under: a session that opens meanwhile either is
        // chosen, or finds the message among the notes it takes when it starts.
        let left = {
            let mut st = run.hub().st.lock().unwrap();
            match (st.session_for(member, subtask), cmd) {
                (Some(tx), cmd) => {
                    tx.send(cmd).map_err(|_| anyhow!("这个会话已经结束"))?;
                    None
                }
                // No open session: keep the message for this agent's next one.
                (None, Steer::Message(m) | Steer::Goal(m)) if !member.is_empty() => {
                    let id = m.id.clone();
                    st.notes.entry(member.to_string()).or_default().push(Note::new(m, subtask));
                    Some(id)
                }
                (None, _) => bail!("{} 现在没有打开的会话", if member.is_empty() { subtask } else { member }),
            }
        };
        if let Some(id) = left {
            self.route_message(run, member, "", 0, &id, Delivery::Next);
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
            RunAction::Answer { key, subtask, answer, note } => self.answer(run, key, subtask, answer, note),
            RunAction::Pause | RunAction::Resume => self.pause(run, matches!(action, RunAction::Pause)),
            RunAction::Cancel => self.cancel(run),
            RunAction::Message { text, images, to } => {
                let recipient = if to.member.is_empty() { self.assignee(run, &to.subtask) } else { to.member.clone() };
                // `/goal …` typed to a goal's lead is a new goal, as the goal action gives it: it
                // stops the running turn instead of waiting for it.
                let lead = recipient == "lead" && to.subtask.is_empty();
                self.message(run, text, images, to, &recipient, |text| {
                    Ok(lead && crate::agent::session::goal_settle::starts_goal(text))
                })
            }
            // The lead's own command for a goal, in a message to it: it stops the lead's running
            // turn and goes in at once (`Steer::Goal`), and the view reads the goal from it
            // (`RunInfo::goal_now`).
            RunAction::Goal { text } => {
                let text = text.trim();
                if text.is_empty() {
                    bail!("目标不能为空");
                }
                let m = self.post_message(
                    run,
                    Sender::User,
                    "lead",
                    "",
                    &format!("/goal {}", lead::goal_condition(text)),
                    &[],
                );
                self.send_steer(&**run, "lead", "", Steer::Goal(m))
            }
            RunAction::Accept => self.accept_live(run),
            // The rule above refuses both for a live run.
            RunAction::Start | RunAction::ResumeRun => unreachable!("a live run neither starts nor resumes"),
            // Answered from the chat's record before a run is chosen (`open_chat`).
            RunAction::Open => unreachable!("opening a chat does not go through a live run"),
            RunAction::MergeTarget { branch } => self.set_merge_target(&run.hub.id, branch),
            RunAction::Approve { subtask, .. }
            | RunAction::Input { subtask, .. }
            | RunAction::Control { to: SessionTarget { subtask, .. }, .. }
            | RunAction::Retract { to: SessionTarget { subtask, .. }, .. }
            | RunAction::Interrupt(SessionTarget { subtask, .. })
            | RunAction::TakeOver(SessionTarget { subtask, .. })
            | RunAction::HandBack(SessionTarget { subtask, .. })
            | RunAction::Finish(SessionTarget { subtask, .. }) => {
                self.session_action(&**run, action, &self.assignee(run, subtask))
            }
        }
    }

    /// What the person does to one of a holder's sessions the same way for a goal run and a Solo:
    /// decide an approval or a form, switch a control, take a message back, stop or hold the turn.
    /// `assignee` is the agent the named subtask's session is of (none outside a subtask).
    pub(crate) fn session_action<H: Holder + ?Sized>(&self, h: &H, action: &RunAction, assignee: &str) -> Result<()> {
        match action {
            RunAction::Approve { key, subtask, member, allow, option, label } => {
                let text = match (label.as_deref().filter(|l| !l.is_empty()), allow) {
                    (Some(l), _) => format!("选择：{l}"),
                    (None, true) => "批准执行这一次".into(),
                    (None, false) => "拒绝执行".into(),
                };
                let kind = if *allow { EventKind::ApprovalGranted } else { EventKind::ApprovalDenied };
                let data = json!({ "key": key, "option": option });
                self.decide(
                    h,
                    key,
                    subtask,
                    decided_by(assignee, member),
                    ev(kind, "user", text).data(data),
                    Decision::Approval { allow: *allow, option: option.clone() },
                )
            }
            RunAction::Input { key, subtask, member, action, content } => {
                let text = match action {
                    InputAction::Accept => "提交了填写的内容",
                    InputAction::Decline => "拒绝填写",
                    InputAction::Cancel => "取消了这个请求",
                };
                let content = if content.is_object() { content.clone() } else { json!({}) };
                let data = json!({ "key": key, "action": action, "content": content });
                self.decide(
                    h,
                    key,
                    subtask,
                    decided_by(assignee, member),
                    ev(EventKind::InputAnswered, "user", text).data(data),
                    Decision::Input { action: *action, content },
                )
            }
            RunAction::Control { id, value, via, to } => {
                let id = id.trim();
                if id.is_empty() || value.is_null() || value.as_str().is_some_and(|v| v.trim().is_empty()) {
                    bail!("切换会话选项要给出 id 和 value");
                }
                let control =
                    SessionControl { id: id.to_string(), value: value.clone(), via: via.unwrap_or(ControlVia::Config) };
                self.send_steer(h, &to.member, &to.subtask, Steer::Control(control))
            }
            RunAction::Retract { id, to } => self.retract(h, id, to),
            RunAction::Interrupt(to) => self.send_steer(h, &to.member, &to.subtask, Steer::Interrupt),
            RunAction::TakeOver(to) => self.send_steer(h, &to.member, &to.subtask, Steer::TakeOver),
            RunAction::HandBack(to) => self.send_steer(h, &to.member, &to.subtask, Steer::HandBack),
            RunAction::Finish(to) => self.send_steer(h, &to.member, &to.subtask, Steer::Finish),
            other => bail!("{} 不是对会话的操作", other.name()),
        }
    }

    /// A message from the person for `recipient`'s session (`to`), shown the moment it is sent;
    /// its session routes it once it can. `goal` says whether its text is a new goal for the
    /// session (a goal's lead), and may refuse it.
    pub(crate) fn message<H: Holder + ?Sized>(
        &self,
        h: &H,
        text: &str,
        images: &[Value],
        to: &SessionTarget,
        recipient: &str,
        goal: impl FnOnce(&str) -> Result<bool>,
    ) -> Result<()> {
        let text = crate::base::text::message(text);
        let text = text.as_str();
        if text.is_empty() && images.is_empty() {
            bail!("消息不能为空");
        }
        // Pasted images are stored with the holder; the text names each one. A message refused
        // here (an image that is not one) does not title a chat.
        let images = crate::attachments::save(&self.dirs(h), images)?;
        let goal = goal(text)?;
        let text = crate::attachments::with_lines(text, &images);
        // After taking back a message the agent read, this one says to go by it instead; a
        // slash command runs on its own, as typed.
        let taken =
            if crate::base::text::is_command(&text) { None } else { self.read_and_taken_back(&h.hub().id, to)? };
        let m = match &taken {
            Some((id, said)) => self.post_retold(h, recipient, &to.subtask, &text, &images, (id, said)),
            None => self.post_message(h, Sender::User, recipient, &to.subtask, &text, &images),
        };
        self.send_steer(h, &to.member, &to.subtask, if goal { Steer::Goal(m) } else { Steer::Message(m) })
    }

    /// The agent that works on `subtask`; empty when the board has no such subtask.
    fn assignee(&self, run: &Run, subtask: &str) -> String {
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
    fn answer(&self, run: &Run, key: &str, subtask: &str, answer: &str, note: &str) -> Result<()> {
        let owner = self.pending_owner(run, key)?;
        let member = match &owner.session {
            SessionKey::Lead => "lead".to_string(),
            SessionKey::Subtask(t) => self.assignee(run, t),
        };
        let as_message = owner.session == SessionKey::Lead && !run.hub.st.lock().unwrap().lead_on_duty();
        let data = self.answered(run, key, (subtask, &member), answer, note, as_message)?;
        if subtask.is_empty() {
            if as_message {
                let question = self.asked_question(&run.hub.id, key);
                let m = self.post_message(
                    run,
                    Sender::Janus,
                    "lead",
                    "",
                    &answer_for_lead(run.hub.lang, &question, &data),
                    &[],
                );
                self.send_steer(run, "lead", "", Steer::Message(m))?;
            }
            return Ok(());
        }
        self.emit(
            run,
            ev(EventKind::AnswerDelivered, "janus", format!("通过 ACP 将回答发回 {subtask} 的会话"))
                .subtask(subtask)
                .to(&member)
                .data(json!({ "key": key })),
        );
        Ok(())
    }

    /// What the lead's question `key` asked the person (`question.escalated`).
    fn asked_question(&self, run_id: &str, key: &str) -> String {
        let asked = crate::base::config::logged(
            self.db.events_of(run_id, EventKind::QuestionEscalated, 0),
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

    /// The person decides an agent's approval or form: recorded as `e`, then handed to the
    /// session waiting on `key`, the session of `to`.
    fn decide<H: Holder + ?Sized>(
        &self,
        h: &H,
        key: &str,
        subtask: &str,
        to: &str,
        e: Ev,
        decision: Decision,
    ) -> Result<()> {
        self.pending_owner(h, key)?;
        self.emit(h, e.to(to).subtask(subtask));
        self.resolve(h, key, decision)
    }

    /// The person's answer to question `key` of the session `of` names (its subtask and member):
    /// on record, and handed to the session waiting on it. Returns what the record says of it.
    pub(crate) fn answered<H: Holder + ?Sized>(
        &self,
        h: &H,
        key: &str,
        (subtask, member): (&str, &str),
        answer: &str,
        note: &str,
        as_message: bool,
    ) -> Result<Value> {
        let data = json!({ "key": key, "answer": answer, "note": note, "asMessage": as_message });
        self.emit(
            h,
            ev(EventKind::QuestionAnswered, "user", format!("回答：{answer}"))
                .subtask(subtask)
                .to(member)
                .data(data.clone()),
        );
        self.resolve(h, key, Decision::Answer { answer: answer.to_string(), note: note.to_string() })?;
        Ok(data)
    }

    fn pause(self: &Arc<Self>, run: &Arc<Run>, pause: bool) -> Result<()> {
        run.hub.st.lock().unwrap().set_paused(pause)?;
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
        let delivered = self.last_delivery_seq(&run.hub.id) > 0;
        let (conns, moved) = {
            // Asked and changed under one lock: a driver's own move (failed, interrupted,
            // delivered) comes wholly before, and the rule sees it, or after, and is dropped.
            let mut st = run.hub.st.lock().unwrap();
            run_ops::allowed(&facts_in(&st, delivered), RunOp::Cancel)?;
            st.pending.clear();
            let conns: Vec<Arc<AcpConn>> = st.sessions.drain().map(|(_, s)| s.conn).collect();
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
        let (text, data) = self.accept_worktree(&run.hub.id, run.worktree.as_ref(), &run.base_ref, &run.goal, false)?;
        self.emit(run, ev(EventKind::RunAccepted, "user", text).data(data));
        self.set_status(run, RunStatus::Accepted);
        let keys: Vec<String> = run
            .hub
            .st
            .lock()
            .unwrap()
            .pending
            .iter()
            .filter(|(_, p)| p.outlives_session())
            .map(|(k, _)| k.clone())
            .collect();
        for key in keys {
            self.withdraw(run, &key, "", 0, Self::ACCEPTED_LEFT_QUESTION);
        }
        Ok(())
    }

    pub async fn accept_archived(&self, run_id: &str) -> Result<Option<Arc<Run>>> {
        let _turn = self.runs.revival().await;
        if let Some(run) = self.run(run_id) {
            return Ok(Some(run));
        }
        let status = self.db.record(run_id)?.map(|r| r.status).context("run not found")?;
        if status != RunStatus::Delivered {
            bail!("只有已交付的任务 可以验收");
        }
        let row = self.db.record(run_id)?.context("run not found")?;
        let worktree = WorktreeOf::of_snapshot(&row.snapshot);
        let base_ref = row.snapshot["baseRef"].as_str().unwrap_or_default();
        let (text, data) = self.accept_worktree(run_id, worktree.as_ref(), base_ref, row.goal.as_str(), true)?;
        self.record(run_id, ev(EventKind::RunAccepted, "user", text).data(data))?;
        self.set_stored_status(run_id, RunStatus::Accepted)?;
        for (key, _) in super::recovery::open_lead_questions(&self.db.events(run_id, 0)?) {
            self.record(
                run_id,
                ev(EventKind::DecisionWithdrawn, "janus", Self::ACCEPTED_LEFT_QUESTION).data(json!({ "key": key })),
            )?;
        }
        Ok(None)
    }

    /// Accepting a delivery settles the questions the lead left with it (`Pending::outlives_session`):
    /// the person took the result as it is, so they are withdrawn.
    // @project-doc docs/domains/20261031-goal_mode.md#question_routing
    const ACCEPTED_LEFT_QUESTION: &str = "你验收了这次交付，负责人的这个问题不再等回答";

    /// What the run-action rule reads about a run the service holds: its memory of it.
    pub(crate) fn live_facts(&self, run: &Run) -> OpFacts {
        let delivered = self.last_delivery_seq(&run.hub.id) > 0;
        facts_in(&run.hub.st.lock().unwrap(), delivered)
    }

    /// What the run-action rule reads about the run or Solo `row` records: the service's memory of
    /// it when it is live, its record otherwise.
    pub(crate) fn facts(&self, row: &RecordRow) -> OpFacts {
        match self.holding(&row.id) {
            Some(Holding::Run(run)) => self.live_facts(&run),
            Some(Holding::Solo(solo)) => self.solo_facts(&solo, &solo.hub.st.lock().unwrap()),
            None => self.stored_facts(row),
        }
    }

    /// What the run-action rule reads about a run the service does not hold: its record.
    pub(crate) fn stored_facts(&self, row: &RecordRow) -> OpFacts {
        OpFacts {
            status: row.status,
            kind: row.kind,
            live: false,
            delivered: self.last_delivery_seq(&row.id) > 0,
            // A goal run that left the queue but never got its snapshot (`snapshot.members`).
            never_started: never_started(row),
            lead_busy: false,
            asking: false,
            // A pause lives in the service's memory; a run it does not hold is not at work.
            paused: false,
        }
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

crate::base::wire::wire_enum! {
    /// How a request the person answers again was settled before.
    pub enum Settled {
        Answered = "answered",
        Withdrawn = "withdrawn",
    }
}

impl Settled {
    /// What the person reads instead of an error.
    pub fn text(self, l: crate::base::lang::Lang) -> &'static str {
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
    Conflict(anyhow::Error),
    Invalid(anyhow::Error),
}

impl From<anyhow::Error> for Refused {
    /// A refusal of the run-action rule keeps its kind: the run's state refuses (409), or the
    /// request does (400).
    fn from(err: anyhow::Error) -> Refused {
        match err.downcast_ref::<run_ops::Why>() {
            Some(why) if why.conflict() => Refused::Conflict(err),
            _ => Refused::Invalid(err),
        }
    }
}

impl From<run_ops::Why> for Refused {
    fn from(why: run_ops::Why) -> Refused {
        anyhow::Error::new(why).into()
    }
}

/// A goal run that left the queue but never got its snapshot: setup writes the whole snapshot
/// (members included) in one update once the worktree and the members' bundle are ready
/// (`Db::start_run`), so a goal run's snapshot without members is one whose setup did not finish.
pub(super) fn never_started(row: &RecordRow) -> bool {
    row.kind == RecordKind::Goal && row.snapshot["members"].is_null()
}

/// The ids of the messages the person took back (`message.retracted`).
pub(super) fn taken_back(events: &[Event]) -> HashSet<&str> {
    events
        .iter()
        .filter(|e| e.kind() == EventKind::MessageRetracted)
        .filter_map(|e| e.data.as_ref().and_then(|d| d["id"].as_str()))
        .collect()
}

/// Whether the person's message `id` reached its agent according to the events after it: joined
/// into a turn (steer / prompt) or delivered with a session. One that did not is still waiting.
pub(crate) fn reached_agent(id: &str, later: &[Event]) -> bool {
    let routed = later
        .iter()
        .rev()
        .find(|x| x.kind() == EventKind::MessageRouted && x.data.as_ref().is_some_and(|x| x["id"] == id));
    let joined = routed.is_some_and(|x| {
        x.data.as_ref().unwrap()["delivery"].as_str().and_then(Delivery::parse).is_some_and(Delivery::reached_turn)
    });
    joined
        || later.iter().any(|x| {
            x.kind() == EventKind::MessageDelivered
                && x.data.as_ref().is_some_and(|x| x["ids"].as_array().is_some_and(|ids| ids.iter().any(|v| v == id)))
        })
}

/// Whose session an approval or a form is decided for: the agent the subtask's session is of,
/// else the member it names, else the lead.
fn decided_by<'a>(assignee: &'a str, member: &'a str) -> &'a str {
    if !assignee.is_empty() {
        assignee
    } else if member.is_empty() {
        "lead"
    } else {
        member
    }
}

/// What the run-action rule reads about a run the service holds, from its state `st`, held by
/// the caller.
fn facts_in(st: &RunSt, delivered: bool) -> OpFacts {
    OpFacts {
        status: st.status,
        kind: RecordKind::Goal,
        live: true,
        delivered,
        never_started: false,
        lead_busy: st.main.in_turn(),
        asking: st.pending.values().any(|p| !p.outlives_session()),
        paused: st.paused(),
    }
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
            let action: RunAction = serde_json::from_value(request).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(action.name(), name);
        }
    }
}
