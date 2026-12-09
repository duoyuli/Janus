//! Messages from the person and the lead to a session: posting, routing into a live turn or
//! queueing.

use super::actions::SessionTarget;
use super::*;
use crate::lang::Lang;
use crate::run_view::{MsgView, Retraction};

wire_enum! {
    /// How a sent message went into a session (`message.routed`, `data.delivery`).
    pub(super) enum Delivery {
        /// Joined the running turn.
        Steer = "steer",
        /// Waits for the running turn to end.
        Queued = "queued",
        /// Stopped the running turn and goes in right after it.
        Interrupt = "interrupt",
        /// A turn of its own.
        Prompt = "prompt",
        /// Left for the agent's next session.
        Next = "next",
    }
}

impl Delivery {
    fn label(self) -> &'static str {
        match self {
            Delivery::Steer => "插入到正在进行的这一轮",
            Delivery::Queued => "排队：这一轮结束后发送",
            Delivery::Interrupt => "打断正在进行的这一轮，立即发送",
            Delivery::Prompt => "作为新的一轮发送",
            Delivery::Next => "留言：下次会话开始时带给它",
        }
    }

    /// Whether a recorded `delivery` means the message reached the agent in that turn, so a
    /// resumed run does not send it again.
    pub(super) fn reached_turn(recorded: &str) -> bool {
        recorded == Delivery::Steer.as_str() || recorded == Delivery::Prompt.as_str()
    }
}

impl App {
    /// Record a message the moment it is sent, before any session has picked it up.
    // @project-doc docs/interfaces/20261031-events.md#message_flow
    pub(super) fn post_message(
        &self,
        run: &Run,
        from: Sender,
        to: &str,
        task: &str,
        text: &str,
        images: &[Value],
    ) -> Msg {
        let (id, e) = message_event(from.as_str(), to, task, text, images);
        self.emit(run, e);
        Msg { id, text: text.to_string(), from }
    }

    /// `post_message` for the person's message after they took back one the agent had read
    /// (`taken`: that one's id and text). The agent reads first that it is to go by this one
    /// (`after_retract`); the conversation shows the message as written, and `data.replaces`
    /// keeps which one it follows, so a restart that brings it back as a note says the same.
    // @project-doc docs/domains/20261031-run_lifecycle.md#retract
    pub(super) fn post_retold(
        &self,
        run: &Run,
        to: &str,
        task: &str,
        text: &str,
        images: &[Value],
        taken: (&str, &str),
    ) -> Msg {
        let (id, mut e) = message_event("user", to, task, text, images);
        if let Some(d) = e.data.as_mut() {
            d["replaces"] = json!(taken.0);
        }
        self.emit(run, e);
        Msg { id, text: format!("{}{text}", after_retract(taken.1, run.lang)), from: Sender::User }
    }

    /// How a sent message went in.
    pub(super) fn route_message(&self, run: &Run, agent: &str, task: &str, n: i64, id: &str, delivery: Delivery) {
        self.emit(run, routed_event(agent, task, n, id, delivery));
    }

    /// The next turn's worth of what waited for the turn to end, in the order it was sent: a
    /// slash command on its own (an agent runs a command only as a whole prompt; joined to other
    /// words it reads it as words), or the messages up to the next command, joined, after the
    /// words handing the session back when those wait (`Control::resume`). The rest stays queued
    /// for the turns after it. Records that the messages went in (`message.delivered`), saying
    /// why in the words `why` gives for their count.
    // @project-doc docs/interfaces/20261031-acp_integration.md#steering
    pub(super) fn take_queued(
        &self,
        run: &Run,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
        why: impl FnOnce(usize) -> String,
    ) -> Batch {
        let command = ctl.queued.first().is_some_and(|m| crate::text::is_command(&m.text));
        let n = if command { 1 } else { ctl.queued.iter().take_while(|m| !crate::text::is_command(&m.text)).count() };
        let msgs: Vec<Msg> = ctl.queued.drain(..n).collect();
        if !msgs.is_empty() {
            let ids: Vec<&str> = msgs.iter().map(|m| m.id.as_str()).collect();
            self.emit(
                run,
                ev(EventKind::MessageDelivered, "janus", why(msgs.len()))
                    .to(ctx.agent)
                    .scope(ctx)
                    .data(json!({ "ids": ids })),
            );
        }
        let text = msgs.iter().map(|m| m.text.as_str()).collect::<Vec<_>>().join("\n\n");
        if command {
            return Batch::Command(text);
        }
        match ctl.resume.take() {
            Some(resume) if text.is_empty() => Batch::Resume(resume),
            Some(resume) => Batch::Resume(format!("{resume}\n\n{text}")),
            None => Batch::Messages(text),
        }
    }

    /// The new goal that stopped the turn (`Control::goal`) goes in now: on record as delivered,
    /// and its text is the next prompt.
    pub(super) fn take_goal(&self, run: &Run, ctx: &Ctx<'_>, goal: Msg) -> String {
        self.emit(
            run,
            ev(EventKind::MessageDelivered, "janus", format!("把新目标发给 {}", ctx.agent))
                .to(ctx.agent)
                .scope(ctx)
                .data(json!({ "ids": [goal.id] })),
        );
        goal.text
    }

    /// The person ends the task with the result so far while no turn is running (it holds the
    /// session, or the agent waits on a question): on record like ending a running turn, so the
    /// audit log and the lead's board show it.
    pub(super) fn record_finish(&self, run: &Run, ctx: &Ctx<'_>) {
        let name = run.member_name(ctx.agent);
        self.emit(
            run,
            ev(EventKind::SessionInterrupted, "user", format!("以当前结果完成 {name} 的子任务"))
                .scope(ctx)
                .to(ctx.agent)
                .data(json!({ "finish": true })),
        );
    }

    /// The person holds the session and the turn has ended: wait for them. Their message is the
    /// next prompt; handing back resumes the agent with `resume` (and what queued meanwhile);
    /// finishing ends the session with the result so far (`None`). Controls switch on the way.
    pub(super) async fn wait_for_person(
        &self,
        run: &Run,
        session: &PromptSession<'_>,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
        resume: &str,
    ) -> Result<Option<String>> {
        let (agent, task, n) = (ctx.agent, ctx.task.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        self.emit(
            run,
            ev(EventKind::AgentStatus, agent, StatusNote::TurnOverTakenOver.text(Lang::Zh, 0)).scope(ctx).data(
                json!({ "phase": AgentPhase::WaitingForInput, "turn": "idle", "note": StatusNote::TurnOverTakenOver }),
            ),
        );
        loop {
            match ctl.rx.recv().await {
                None => return Err(Cancelled.into()),
                // The person's word (a new goal too) is the next prompt.
                Some(Steer::Message(m) | Steer::Goal(m)) => {
                    self.route_message(run, agent, task, n, &m.id, Delivery::Prompt);
                    return Ok(Some(m.text));
                }
                // The lead's word while the person holds the session waits for the release.
                Some(Steer::Redirect(m)) => {
                    self.route_message(run, agent, task, n, &m.id, Delivery::Queued);
                    ctl.queued.push(m);
                }
                Some(Steer::Release) => {
                    ctl.set_hold(run, Hold::Agent);
                    // A new goal set while the person held the session goes first, on its own.
                    if let Some(g) = ctl.goal.take() {
                        return Ok(Some(self.take_goal(run, ctx, g)));
                    }
                    let name = run.member_name(agent);
                    let text = if ctx.task.is_some() {
                        format!("交还托管：{name} 继续自主完成子任务")
                    } else {
                        "交还托管：负责人继续推进目标".to_string()
                    };
                    self.emit(run, ev(EventKind::ControlReleased, "user", text).scope(ctx).to(agent));
                    // The words handing it back go in with the messages queued meanwhile, after
                    // any slash command queued ahead of them has run as a turn of its own.
                    ctl.resume = Some(resume.to_string());
                    let next =
                        self.take_queued(run, ctl, ctx, |n| format!("交还托管，把排队的 {n} 条消息发给 {agent}"));
                    return Ok(Some(next.into_text()));
                }
                Some(Steer::Finish) => {
                    ctl.set_hold(run, Hold::Finish);
                    self.record_finish(run, ctx);
                    return Ok(None);
                }
                Some(Steer::Control(c)) => self.apply_control(run, session.conn, session.sid, c, ctx).await,
                Some(Steer::Retract(id)) => self.retract_between_turns(run, ctl, ctx, &id),
                // The person holds this session: it is not idle.
                Some(Steer::TakeOver | Steer::Interrupt | Steer::Park(_)) => {}
            }
        }
    }

    /// The person takes back their newest message to a session (`aside::retractable` says which,
    /// and the app sends its id). An open session handles it (`Steer::Retract`): queued, the
    /// message leaves the queue; the agent has it, its running turn stops. Without an open session
    /// a note left for it is taken back. A chat's title goes with its first message.
    // @project-doc docs/domains/20261031-run_lifecycle.md#retract
    pub(super) fn retract(&self, run: &Run, id: &str, to: &SessionTarget) -> Result<()> {
        let (m, first) = self.check_retract(&run.id, id, to)?;
        let recipient = m.to.clone();
        let left = {
            let mut st = run.st.lock().unwrap();
            // A session closing to free its seat (`park`) is between turns: nothing to stop, and
            // it may close before it reads the command.
            let closing = st.lead.parking() && to.task.is_empty() && to.agent == "lead";
            match st.session_for(&to.agent, &to.task).filter(|_| !closing) {
                Some(tx) => {
                    tx.send(Steer::Retract(id.to_string())).map_err(|_| anyhow!("这个会话已经结束"))?;
                    None
                }
                None => {
                    let notes = st.notes.get_mut(&recipient);
                    let before = notes.as_ref().map_or(0, |n| n.len());
                    let left = notes.map(|n| {
                        n.retain(|x| x.msg.id != id);
                        n.len()
                    });
                    Some(left.is_some_and(|n| n < before))
                }
            }
        };
        if let Some(unread) = left {
            self.retracted(run, &recipient, &to.task, 0, Taken { id, read: !unread, stopped: false });
        }
        if first {
            self.db.set_run_goal(&run.id, "")?;
        }
        Ok(())
    }

    /// `retract` for a run the service does not hold (a chat whose session closed, a run
    /// delivered before a restart): on record only. A note it left waits in the log, and the run
    /// leaves it out when it comes back; the agent had it otherwise.
    pub(super) async fn retract_stored(&self, run_id: &str, id: &str, to: &SessionTarget) -> Result<()> {
        let _turn = self.gates.revival.lock().await;
        // Brought back meanwhile: taken back as a live run.
        if let Some(run) = self.run(run_id) {
            return self.retract(&run, id, to);
        }
        let (m, first) = self.check_retract(run_id, id, to)?;
        let read = m.delivered_seq.is_some() || Delivery::reached_turn(&m.delivery);
        self.record(run_id, retracted_event(&m.to, &m.to, &to.task, 0, Taken { id, read, stopped: false }))?;
        if first {
            self.db.set_run_goal(run_id, "")?;
        }
        Ok(())
    }

    /// The message `id` the person takes back from a session, when the rule lets them
    /// (`aside::retractable`), and whether it is the first thing they said in a run titled by it.
    fn check_retract(&self, run_id: &str, id: &str, to: &SessionTarget) -> Result<(MsgView, bool)> {
        let (task, agent) = to.conversation();
        let found = self.with_fold(run_id, None, |f| {
            let m = crate::run_view::retractable(&f.state, task, agent).filter(|m| m.id == id).cloned();
            // What titles a chat is the first message the person did not take back.
            let first = m.as_ref().is_some_and(|m| {
                f.state.msgs.iter().all(|x| x.by != "user" || x.seq >= m.seq || x.retracted.is_some())
            });
            m.map(|m| (m, first))
        })?;
        let Some(Some((m, first))) = found else { bail!("只能撤回你在这个会话里最近发的一条消息") };
        let titled = self.db.run(run_id)?.is_some_and(|r| r.kind.titled_by_first_message());
        Ok((m, first && titled))
    }

    /// The message the person took back from session `to` after its agent read it, while it is
    /// still the newest they wrote there: its id and text, for their next message
    /// (`post_retold`).
    pub(super) fn read_and_taken_back(&self, run_id: &str, to: &SessionTarget) -> Result<Option<(String, String)>> {
        let (task, agent) = to.conversation();
        let taken = self.with_fold(run_id, None, |f| {
            crate::run_view::last_from_person(&f.state, task, agent)
                .filter(|m| m.retracted == Some(Retraction::Read))
                .map(|m| (m.id.clone(), m.text.clone()))
        })?;
        Ok(taken.flatten())
    }

    /// Take message `id` out of the queue of messages waiting for the turn to end; false when it
    /// is not there (the agent has it).
    pub(super) fn unqueue(&self, run: &Run, c: &mut Control, ctx: &Ctx<'_>, id: &str) -> bool {
        let Some(i) = c.queued.iter().position(|m| m.id == id) else { return false };
        c.queued.remove(i);
        self.retracted(run, ctx.agent, ctx.task.unwrap_or_default(), ctx.attempt.unwrap_or(0), Taken::unread(id));
        true
    }

    /// The person takes back a message while no turn runs: one still queued leaves the queue;
    /// the agent read the rest, and the person's next message says to go by that one instead.
    pub(super) fn retract_between_turns(&self, run: &Run, c: &mut Control, ctx: &Ctx<'_>, id: &str) {
        if !self.unqueue(run, c, ctx, id) {
            let taken = Taken { id, read: true, stopped: false };
            self.retracted(run, ctx.agent, ctx.task.unwrap_or_default(), ctx.attempt.unwrap_or(0), taken);
        }
    }

    /// On record: the person took back a message to `agent` in its session (`task`, attempt `n`).
    pub(super) fn retracted(&self, run: &Run, agent: &str, task: &str, n: i64, taken: Taken<'_>) {
        let name = run.member_name(agent);
        self.emit(run, retracted_event(agent, name, task, n, taken));
    }

    /// Take the notes for an agent's session working on `task`; notes about its other tasks stay.
    pub(super) fn take_notes(&self, run: &Run, agent: &str, task: Option<&str>) -> String {
        let notes: Vec<Msg> = {
            let mut st = run.st.lock().unwrap();
            let Some(kept) = st.notes.get_mut(agent) else { return String::new() };
            let (taken, left): (Vec<Note>, Vec<Note>) =
                std::mem::take(kept).into_iter().partition(|n| n.goes_with(task));
            *kept = left;
            if kept.is_empty() {
                st.notes.remove(agent);
            }
            taken.into_iter().map(|n| n.msg).collect()
        };
        self.notes_delivered(run, agent, &notes);
        notes_text(&notes, run.lang)
    }

    /// The notes left for an agent, without taking them: a session that has to know them before
    /// it starts (Codex's system layer is in its environment) takes them once it is open.
    pub(super) fn peek_notes(&self, run: &Run, agent: &str) -> (String, Vec<String>) {
        let st = run.st.lock().unwrap();
        let notes: Vec<Msg> = st.notes.get(agent).into_iter().flatten().map(|n| n.msg.clone()).collect();
        (notes_text(&notes, run.lang), notes.iter().map(|m| m.id.clone()).collect())
    }

    /// Take the notes `peek_notes` saw; any left since stay for the next prompt.
    pub(super) fn take_peeked_notes(&self, run: &Run, agent: &str, ids: &[String]) {
        let taken: Vec<Msg> = {
            let mut st = run.st.lock().unwrap();
            let Some(notes) = st.notes.get_mut(agent) else { return };
            let (taken, left): (Vec<Note>, Vec<Note>) =
                std::mem::take(notes).into_iter().partition(|n| ids.contains(&n.msg.id));
            *notes = left;
            if notes.is_empty() {
                st.notes.remove(agent);
            }
            taken.into_iter().map(|n| n.msg).collect()
        };
        self.notes_delivered(run, agent, &taken);
    }

    fn notes_delivered(&self, run: &Run, agent: &str, notes: &[Msg]) {
        if notes.is_empty() {
            return;
        }
        let ids: Vec<&str> = notes.iter().map(|m| m.id.as_str()).collect();
        self.emit(
            run,
            ev(EventKind::MessageDelivered, "janus", format!("把你留给 {agent} 的 {} 条消息带进这次会话", notes.len()))
                .to(agent)
                .data(json!({ "ids": ids })),
        );
    }
}

/// One turn's worth of what waited for the running turn to end (`take_queued`).
#[derive(Debug, PartialEq)]
pub(super) enum Batch {
    /// A slash command, as a prompt of its own.
    Command(String),
    /// Messages, joined.
    Messages(String),
    /// The words handing the session back to the agent, with the messages queued after them.
    Resume(String),
}

impl Batch {
    pub(super) fn into_text(self) -> String {
        match self {
            Batch::Command(t) | Batch::Messages(t) | Batch::Resume(t) => t,
        }
    }
}

/// `message.routed`: message `id` to `agent`'s session (`task`, attempt `n`) went in as `delivery`.
pub(super) fn routed_event(agent: &str, task: &str, n: i64, id: &str, delivery: Delivery) -> Ev {
    let mut e = ev(EventKind::MessageRouted, "janus", delivery.label())
        .to(agent)
        .data(json!({ "id": id, "delivery": delivery.as_str() }));
    if !task.is_empty() {
        e = e.task(task);
        if n > 0 {
            e = e.attempt(n);
        }
    }
    e
}

/// `user.message` for a message as it is sent, and its id.
fn message_event(actor: &str, to: &str, task: &str, text: &str, images: &[Value]) -> (String, Ev) {
    let id = crate::util::new_id("m");
    let mut data = json!({ "id": id, "text": text, "delivery": "pending" });
    if !images.is_empty() {
        data["images"] = json!(images);
    }
    let label = if images.is_empty() {
        clip(text, 80)
    } else {
        format!("{}（附 {} 张图片）", clip(text.lines().next().unwrap_or(""), 60), images.len())
    };
    let mut e = ev(EventKind::UserMessage, actor, label).to(to).data(data);
    if !task.is_empty() {
        e = e.task(task);
    }
    (id, e)
}

/// A message the person took back: whether its agent had read it, and whether that stopped the
/// agent's running turn.
pub(super) struct Taken<'a> {
    pub id: &'a str,
    pub read: bool,
    pub stopped: bool,
}

impl<'a> Taken<'a> {
    fn unread(id: &'a str) -> Self {
        Taken { id, read: false, stopped: false }
    }
}

/// `message.retracted`: the person took back a message to `agent` (called `name`).
fn retracted_event(agent: &str, name: &str, task: &str, n: i64, taken: Taken<'_>) -> Ev {
    let Taken { id, read, stopped } = taken;
    let text = match (read, stopped) {
        (false, _) => format!("撤回了还没送到 {name} 的消息"),
        (true, true) => format!("撤回了 {name} 已读到的消息，停下这一轮"),
        (true, false) => format!("撤回了 {name} 已读到的消息"),
    };
    let mut e = ev(EventKind::MessageRetracted, "user", text)
        .to(agent)
        .data(json!({ "id": id, "read": read, "stopped": stopped }));
    if !task.is_empty() {
        e = e.task(task);
        if n > 0 {
            e = e.attempt(n);
        }
    }
    e
}

/// What goes before the person's next message to an agent that read the one they took back
/// (`taken`): to go by the new one instead.
pub(super) fn after_retract(taken: &str, lang: crate::lang::Lang) -> String {
    let taken = clip(&crate::run_view::visible_text(taken), 300);
    crate::lang::tr!(
        lang,
        "（我撤回了上一条消息，不要再按它做：「{taken}」。以下面这条为准。）\n\n",
        "(I took back my previous message; do not act on it any more: \"{taken}\". Go by this one instead.)\n\n"
    )
}

/// The notes an agent finds when its session starts, under a heading for each sender: only the
/// person's are given priority (TA-22).
// @project-doc docs/interfaces/20261031-events.md#message_flow
fn notes_text(notes: &[Msg], lang: crate::lang::Lang) -> String {
    let mut p = String::new();
    for &from in Sender::ALL {
        let lines: Vec<String> = notes.iter().filter(|n| n.from == from).map(|n| format!("- {}", n.text)).collect();
        if lines.is_empty() {
            continue;
        }
        let lines = lines.join("\n");
        p.push_str(&match from {
            Sender::User => crate::lang::tr!(
                lang,
                "\n\n用户补充的信息，优先考虑：\n{lines}",
                "\n\nAdditional information from the user. Give it priority:\n{lines}"
            ),
            Sender::Lead => crate::lang::tr!(lang, "\n\n负责人的留言：\n{lines}", "\n\nNotes from the lead:\n{lines}"),
            Sender::Janus => crate::lang::tr!(lang, "\n\nJanus 的通知：\n{lines}", "\n\nNotices from Janus:\n{lines}"),
        });
    }
    p
}
