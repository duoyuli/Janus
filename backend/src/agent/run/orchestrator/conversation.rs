//! A run's main session as a conversation: a chat, a Loop's session, a consolidation, and the
//! lead's session after delivery. It opens (loading the old session when it can), takes the
//! person's messages turn by turn and closes when the run leaves memory.
// @project-doc docs/domains/20261120-chats.md#chat_session

use super::actions::{reached_agent, taken_back};
use super::*;
use crate::base::lang::{Lang, tr};
use crate::chat::chat_history;

impl App {
    /// Run a conversation in the background (`lead_conversation`). When it cannot open or its
    /// session breaks off, the run leaves the live map, so the next message reopens it; a chat
    /// also records why, since nobody else would tell the person.
    pub(crate) fn spawn_conversation(self: &Arc<Self>, run: Arc<Run>) {
        let app = self.clone();
        tokio::spawn(async move {
            let Err(err) = app.lead_conversation(&run).await else { return };
            if err.downcast_ref::<Cancelled>().is_some() || run.st.lock().unwrap().cancelled() {
                return;
            }
            // A Loop's session ending ends its wake (nothing for another kind: it has no Loop).
            app.loop_session_ended(&run, &format!("{err:#}"));
            if run.kind.single_session() && !run.driving.active() {
                app.runs.lock().unwrap().remove(&run.id);
                app.emit(
                    &run,
                    failed_event(crate::agent::run::model::status::RunFailure::SessionEnded, &format!("{err:#}")),
                );
                app.set_status(&run, RunStatus::Failed);
            }
            crate::base::config::log(format!("conversation {} ended: {err:#}", run.id));
        });
    }

    /// Once no driver is left in `run`, it leaves memory: nothing listens in it any more, and the
    /// next message reopens it.
    pub(crate) async fn forget_once_idle(&self, run: &Run) {
        run.driving.idle().await;
        self.runs.lock().unwrap().remove(&run.id);
    }

    /// A conversation in the run's main session. For a delivered or accepted run it is the lead's
    /// regular conversation after the goal; for a chat, the conversation with its one digital
    /// employee, without board, goal or delivery. The session is restored with `session/load`
    /// when the runtime still has it, with the system layer it already has, so it is told nothing
    /// again; otherwise a new session starts with a compact account of what was said so far (and,
    /// for a goal, the delivery).
    // @project-doc docs/domains/20261120-chats.md#chat_session
    pub(super) async fn lead_conversation(self: &Arc<Self>, run: &Arc<Run>) -> Result<()> {
        // A chat and a Loop's session: one member, no board to run, no delivery.
        let chat = run.kind.single_session();
        let lead = run.lead()?.clone();
        let standing = standing_instructions(&lead, run.lang);
        let channel = lead.kind.instruction_channel();
        let events = self.db.events(&run.id, 0)?;
        let old_session = last_lead_session(&events);
        // How to work with Janus (the lead's collaboration text after delivery, a Loop's rules), and for a chat
        // or a Loop opened in a new session, what was said so far.
        // @project-doc docs/domains/20261121-loops.md#loop_session
        let guide = match run.kind {
            RunKind::Goal => format!(
                "{}{}{}",
                goal_collaboration(run, &self.run_merge_target(run)?),
                conversation_collaboration(run, &events),
                self.memory_section(run, MemoryAccess::Write)
            ),
            RunKind::Loop => {
                format!("{}{}", self.loop_collaboration(run), self.memory_section(run, MemoryAccess::Write))
            }
            RunKind::Consolidation => self.consolidation_collaboration(run),
            RunKind::Chat => String::new(),
        };
        let history = if chat { chat_history(&events, run.lang) } else { String::new() };
        let fresh = system_layer(&[&guide, &history, &standing]);
        let old = previous_system(&events, old_session.as_deref(), &standing);
        let owner = Owner { session: SessionKey::Lead, attempt: 0 };
        let opened = self
            .open_conversation(
                run,
                &lead,
                &channel,
                old.as_ref().map(|(s, k)| (*s, k.as_str())),
                &fresh,
                run.kind.conversation_log(),
            )
            .await;
        let Conversation { conn, mut rx, mut ctl, session, loaded, resources } = match opened {
            Ok(opened) => opened,
            Err(err) => {
                self.runs.lock().unwrap().remove(&run.id);
                return Err(err);
            }
        };
        let result = async {
            let (sid, applied, controls) = main_session_ready(&conn, &session, &lead, &resources).await?;
            let opened = match (chat, loaded || old_session.is_some()) {
                (true, false) => StatusNote::ChatStarted,
                (true, true) if loaded => StatusNote::ChatResumed,
                (true, true) => StatusNote::ChatReopened,
                (false, _) => StatusNote::ChatContinued,
            };
            self.emit(
                run,
                status_ev("lead", MemberStatus::Thinking, opened, 0)
                    .also(json!({ "session": sid, "config": applied, "mode": "chat" })),
            );
            {
                let mut st = run.st.lock().unwrap();
                st.lead.opened(&sid);
            }
            if chat {
                self.set_status(run, RunStatus::Running);
            } else {
                // Its turns hear about the board as the first goal's did.
                let (app, r) = (self.clone(), run.clone());
                tokio::spawn(async move { app.push_loop(&r).await });
            }
            let ctx = Ctx { member: "lead", subtask: None, attempt: None, goal: true };
            // A loaded session may not return its options. Keep the controls already in the
            // event log instead of replacing them with an empty list.
            if has_controls(&controls) {
                self.show(run, (EventKind::SessionControls, "会话选项".into(), controls), &ctx);
            }
            // A loaded session already has its system layer and got it again unchanged: nothing new
            // went in, so nothing new is recorded.
            if !loaded {
                if !guide.is_empty() {
                    self.record_system(run, &ctx, &sid, &channel, SystemPart::Collaboration, &guide);
                }
                if !history.is_empty() {
                    self.record_system(run, &ctx, &sid, &channel, SystemPart::History, &history);
                }
                self.record_system(run, &ctx, &sid, &channel, SystemPart::Instructions, &standing);
            }

            // The message that reopened the run was queued as a note; otherwise wait for one.
            let mut prompt = {
                let mut st = run.st.lock().unwrap();
                st.notes.remove("lead").unwrap_or_default().into_iter().map(|n| n.msg).collect::<Vec<_>>()
            };
            if prompt.is_empty() {
                if chat {
                    // A new chat, or one reopened without a message waiting: the person writes first.
                    self.emit(run, status_ev("lead", MemberStatus::WaitingForInput, StatusNote::SessionOpen, 0));
                }
                match self.wait_for_lead_message(run, &conn, &mut rx, &sid, &mut ctl, &ctx).await? {
                    Some(text) => prompt.push(Msg { id: "chat-open".into(), text, from: Sender::User }),
                    None => return Ok(()),
                }
            } else if chat {
                // A chat's messages opened its session: each goes in as this new turn.
                for m in &prompt {
                    self.route_message(run, "lead", "", 0, &m.id, Delivery::Prompt);
                }
            } else {
                let ids: Vec<&str> = prompt.iter().map(|m| m.id.as_str()).collect();
                self.emit(
                    run,
                    ev(
                        EventKind::MessageDelivered,
                        "janus",
                        format!("恢复会话，把你留给负责人的 {} 条消息发出去", prompt.len()),
                    )
                    .to("lead")
                    .data(json!({ "ids": ids })),
                );
            }
            let next = prompt.iter().map(|m| m.text.as_str()).collect::<Vec<_>>().join("\n\n");
            let mut session = PromptSession { conn: &conn, rx: &mut rx, sid: &sid };
            self.lead_turns(run, &mut session, &mut ctl, &ctx, next, None).await.map(drop)
        }
        .await;
        self.end_main_session(run, &owner, &conn).await;
        // Without a live session the run is read-only again; the next message reopens it. If the
        // scheduler is still running subtasks, leave the run reachable until they finish.
        if run.driving.active() {
            let (app, r) = (self.clone(), run.clone());
            tokio::spawn(async move { app.forget_once_idle(&r).await });
        } else {
            self.runs.lock().unwrap().remove(&run.id);
        }
        result
    }

    /// One turn of a run's main session: `prompt` recorded as sent on `channel`, streamed until
    /// the turn ends, and what the run changed meanwhile recorded. Returns the reply and whether
    /// the turn belonged to a goal (a `/goal` command, or a message while one was active).
    pub(crate) async fn main_turn(
        &self,
        run: &Run,
        session: &mut PromptSession<'_>,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
        channel: PromptChannel,
        prompt: &str,
    ) -> Result<(String, bool)> {
        let goal_turn = {
            let mut st = run.st.lock().unwrap();
            st.lead.set_in_turn(true);
            starts_goal(prompt) || st.lead.goal_active
        };
        if run.kind == RunKind::Goal {
            self.watch_lead_turn(run);
        }
        self.record_session_prompt(run, ctx, session.sid, channel, prompt);
        let text = self.stream_prompt(run, session, prompt, ctx, Some(ctl)).await?;
        self.run_changes_after_turn(run);
        Ok((text, goal_turn))
    }

    /// A run's main session ended, however it did: nothing is in it any more, what it waited for
    /// is withdrawn, its agent stops, and whoever waits on the lead hears.
    pub(crate) async fn end_main_session(&self, run: &Run, owner: &Owner, conn: &Arc<AcpConn>) {
        run.st.lock().unwrap().lead.closed();
        self.close_session(run, owner, Some(conn), "负责人的会话已结束，撤回这个请求").await;
        self.lead_off_turn(run);
        run.lead_nudge.notify_one();
    }

    /// Keep what the person sent to a session closed before it read anything: their messages wait
    /// in the notes the next session takes when it starts, as if none had been open.
    fn keep_unread(&self, run: &Run, mut ctl: Control) {
        let mut unread = vec![];
        while let Ok(cmd) = ctl.rx.try_recv() {
            match cmd {
                Steer::Message(m) | Steer::Goal(m) => unread.push(m),
                Steer::Retract(id) => unread.retain(|m| m.id != id),
                _ => {}
            }
        }
        let ids: Vec<String> = unread.iter().map(|m| m.id.clone()).collect();
        // Ahead of any left since the session closed, which were sent after them.
        let notes = unread.into_iter().map(|m| Note::new(m, ""));
        run.st.lock().unwrap().notes.entry("lead".into()).or_default().splice(0..0, notes);
        for id in ids {
            self.route_message(run, "lead", "", 0, &id, Delivery::Next);
        }
    }

    /// Open a run's main session: a conversation's, or the lead's goal session (new, or continued
    /// after a restart). `old` is the session to load and the system layer it already has: it is
    /// loaded with exactly that layer. When it cannot be loaded, a new session starts with
    /// `fresh`, which carries what the agent needs to know. Codex reads its layer from the
    /// environment its runtime starts with, so that new session needs a new runtime process.
    /// The agent's output goes to `log` in the run's log directory.
    pub(crate) async fn open_conversation(
        &self,
        run: &Arc<Run>,
        lead: &Member,
        channel: &InstructionChannel,
        old: Option<(&str, &str)>,
        fresh: &str,
        log: &str,
    ) -> Result<Conversation> {
        let owner = Owner { session: SessionKey::Lead, attempt: 0 };
        let mut started = None;
        if let Some((sid, kept)) = old {
            let (conn, mut rx, ctl) = self.start_conversation_agent(run, lead, kept, log).await?;
            if conn.capabilities["loadSession"] == true {
                let http = lead.kind.takes_http_mcp(&conn.capabilities);
                let opening = self.conversation_opening(run, lead, http, channel, kept);
                let params = opening.load_params(sid, &run.workdir);
                if let Ok(Ok(session)) =
                    tokio::time::timeout(STARTUP_TIMEOUT, load_session(&conn, &mut rx, params, sid)).await
                {
                    let resources = opening.resources;
                    return Ok(Conversation { conn, rx, ctl, session, loaded: true, resources });
                }
            }
            if lead.kind.system_at_launch() && kept != fresh {
                self.close_session(run, &owner, Some(&conn), "重新打开会话，撤回这个请求").await;
                self.keep_unread(run, ctl);
            } else {
                started = Some((conn, rx, ctl));
            }
        }
        let (conn, mut rx, ctl) = match started {
            Some(started) => started,
            None => self.start_conversation_agent(run, lead, fresh, log).await?,
        };
        let http = lead.kind.takes_http_mcp(&conn.capabilities);
        let opening = self.conversation_opening(run, lead, http, channel, fresh);
        let session = tokio::time::timeout(STARTUP_TIMEOUT, new_session(&conn, &mut rx, &run.workdir, &opening))
            .await
            .map_err(|_| anyhow!("负责人打开会话超过 {} 分钟没有完成", STARTUP_TIMEOUT.as_secs() / 60))
            .and_then(|r| r);
        match session {
            Ok(session) => Ok(Conversation { conn, rx, ctl, session, loaded: false, resources: opening.resources }),
            Err(err) => {
                self.close_session(run, &owner, Some(&conn), "负责人的会话已结束，撤回这个请求").await;
                Err(err)
            }
        }
    }

    /// Start the runtime of a conversation's main session, with `system` as its system layer where
    /// the agent reads it from its environment (Codex) and the settings of its permission mode.
    pub(super) async fn start_conversation_agent(
        &self,
        run: &Run,
        lead: &Member,
        system: &str,
        log: &str,
    ) -> Result<(Arc<AcpConn>, mpsc::UnboundedReceiver<Incoming>, Control)> {
        let mut spec = member_spec(self.spec_for(&lead.agent)?, lead, system);
        if lead.kind.trusts_workspaces() {
            // Claude Code only runs /goal in a workspace it trusts, in a chat too.
            self.trust_claude_workspace(&lead.agent, &run.workdir)?;
        }
        // The library router's URL carries this secret; a run reopened after a restart has none yet.
        let token = random_token()?;
        {
            let mut st = run.st.lock().unwrap();
            if st.mcp_token.is_empty() {
                st.mcp_token = token;
            }
        }
        if lead.kind.opens_at_launch() {
            let channel = lead.kind.instruction_channel();
            spec = self.conversation_opening(run, lead, true, &channel, system).at_launch(lead.kind, spec);
        }
        let log = self.dirs(run).log(log);
        let who = if run.kind.single_session() { lead.name.as_str() } else { "负责人" };
        self.open_session(run, &Owner { session: SessionKey::Lead, attempt: 0 }, "lead", &spec, &log, who).await
    }

    /// The opening of a conversation's main session, with `system` as its system layer where the
    /// agent takes it in the session's parameters (Claude Code). Every conversation reaches the
    /// `janus` server, with the tools of its caller (`Caller::of_run`): a chat has no board, since
    /// its one member has no collaborators to lead, but it publishes artifacts.
    pub(super) fn conversation_opening(
        &self,
        run: &Run,
        lead: &Member,
        http: bool,
        channel: &InstructionChannel,
        system: &str,
    ) -> Opening {
        let board = if http { vec![self.mcp_server(run, &SessionKey::Lead)] } else { vec![] };
        self.opening(
            run,
            &SessionKey::Lead,
            lead,
            http,
            board,
            (*channel == InstructionChannel::System).then_some(system),
        )
    }

    /// After the first goal, the lead session is a regular conversation: wait for the person's
    /// next message (or `/goal`), answer the agent's requests on the way, and give up if it exits.
    pub(crate) async fn wait_for_lead_message(
        &self,
        run: &Run,
        conn: &AcpConn,
        rx: &mut mpsc::UnboundedReceiver<Incoming>,
        sid: &str,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
    ) -> Result<Option<String>> {
        run.st.lock().unwrap().lead.used_now();
        // A chat that has just opened or answered is the one used last: one beyond the limit closes.
        if run.kind == RunKind::Chat {
            self.trim_chats(run);
        }
        let mut idle = Box::pin(tokio::time::sleep(self.cfg.idle_after));
        loop {
            tokio::select! {
                cmd = ctl.rx.recv() => match cmd {
                    None => return Err(Cancelled.into()),
                    Some(Steer::Message(m) | Steer::Goal(m)) => {
                        self.route_message(run, "lead", "", 0, &m.id, Delivery::Prompt);
                        return Ok(Some(m.text));
                    }
                    Some(Steer::Control(c)) => self.apply_control(run, conn, sid, c, ctx).await,
                    Some(Steer::Retract(id)) => self.retract_between_turns(run, ctl, ctx, &id),
                    Some(Steer::Finish) => return Ok(None),
                    Some(Steer::Park(why)) if self.parkable(run) => {
                        self.park(run, why);
                        return Ok(None);
                    }
                    Some(Steer::Park(_) | Steer::TakeOver | Steer::Interrupt | Steer::HandBack | Steer::Redirect(_)) => {}
                },
                () = &mut idle => {
                    if run.kind.closes_when_idle() && self.parkable(run) {
                        self.park(run, parking::Parked::Idle);
                        return Ok(None);
                    }
                    idle.as_mut().reset(tokio::time::Instant::now() + self.cfg.idle_after);
                }
                msg = rx.recv() => match msg {
                    None | Some(Incoming::Closed) => return Err(anyhow!("Agent 进程已退出")),
                    Some(Incoming::Request { id, method, .. }) => {
                        if is_user_request(&method) {
                            conn.respond(id, cancelled_reply(&method)).await?;
                        } else {
                            conn.respond_error(id, "janus does not implement this client method").await?;
                        }
                    }
                    // Between turns only a new command list is the session's news (a skill it
                    // found, the list after a load); the rest waits for nothing.
                    Some(Incoming::Notification { params, .. }) => self.record_commands(run, &params["update"], ctx),
                }
            }
        }
    }
}

/// A conversation's main session once it is open: loaded (the old session, with the system layer
/// it had) or new.
pub(crate) struct Conversation {
    pub(crate) conn: Arc<AcpConn>,
    pub(crate) rx: mpsc::UnboundedReceiver<Incoming>,
    pub(crate) ctl: Control,
    pub(crate) session: Value,
    pub(crate) loaded: bool,
    pub(crate) resources: Vec<crate::library::Delivery>,
}

/// A run's main session just opened: its id, the controls applied to it with the resources it
/// was given, and the options it offers.
pub(crate) async fn main_session_ready(
    conn: &AcpConn,
    session: &Value,
    lead: &Member,
    resources: &[crate::library::Delivery],
) -> Result<(String, Value, Value)> {
    let sid = session["sessionId"].as_str().unwrap_or_default().to_string();
    if sid.is_empty() {
        bail!("负责人的会话没有返回 sessionId");
    }
    let mut applied = configure_session(conn, session, lead).await?;
    applied["resources"] = json!(resources);
    let controls = crate::agent::acp::updates::controls(session, &applied);
    Ok((sid, applied, controls))
}

/// Whether a session's options (`acp_view::controls`) name anything; a loaded session may return none.
pub(crate) fn has_controls(controls: &Value) -> bool {
    controls["model"].is_object()
        || controls["mode"].is_object()
        || controls["controls"].as_array().is_some_and(|a| !a.is_empty())
}

/// Where a delivered goal stands, for a lead whose conversation goes on in a new session: after its
/// collaboration text (the same as the goal's), the goal, the delivery and the last things said. Used when the
/// runtime cannot load the original session.
pub(super) fn conversation_collaboration(run: &Run, events: &[Event]) -> String {
    let lang = run.lang;
    let summary = delivery_summary(events);
    let summary = if summary.is_empty() {
        lang.pick("（没有记录摘要）", "(No summary recorded)").to_string()
    } else {
        summary
    };
    let recent = recent_exchanges(events, Speakers::Lead, lang);
    let recent = if recent.is_empty() { lang.pick("（无）", "(none)").to_string() } else { recent };
    let goal = &run.goal;
    tr!(
        lang,
        "

交付之后：这个目标已经交付，用户在继续和你对话。这是一个新会话，之前的上下文不在里面，按下面的记录接上。

目标：
{goal}

上次交付：
{summary}

最近的对话：
{recent}",
        "

After delivery: this goal has been delivered, and the user is continuing the conversation. This is a new session without the earlier context; pick up from the record below.

Goal:
{goal}

Last delivery:
{summary}

Recent conversation:
{recent}"
    )
}

/// What the agent of the main session is called in its recent exchanges.
#[derive(Clone, Copy)]
pub(crate) enum Speakers {
    /// It reads its own words.
    You,
    /// The lead of a delivered goal.
    Lead,
}

/// The last twelve things the person and the main session's agent (called `agent`) said, one
/// line each, for a new session that cannot load the old one.
pub(crate) fn recent_exchanges(events: &[Event], speakers: Speakers, lang: Lang) -> String {
    let agent = match speakers {
        Speakers::You => lang.pick("你：", "You: "),
        Speakers::Lead => lang.pick("负责人：", "Lead: "),
    };
    let user = lang.pick("用户：", "User: ");
    // A message still waiting for the agent is not history: it is the prompt the new session gets.
    // One the person took back is not either: they wanted it gone.
    let taken = taken_back(events);
    let waiting = |i: usize, e: &Event| {
        e.kind() == EventKind::UserMessage
            && e.data
                .as_ref()
                .and_then(|d| d["id"].as_str())
                .is_some_and(|id| taken.contains(id) || !reached_agent(id, &events[i + 1..]))
    };
    let mut recent: Vec<String> = events
        .iter()
        .enumerate()
        .rev()
        .filter(|&(i, e)| e.subtask.is_none() && e.attempt.is_none() && !waiting(i, e))
        .filter_map(|(_, e)| match e.kind() {
            EventKind::MemberMessage if !e.text.trim().is_empty() => {
                Some(format!("{agent}{}", clip(e.text.trim(), 500)))
            }
            EventKind::UserMessage if !e.text.trim().is_empty() => Some(format!("{user}{}", clip(e.text.trim(), 500))),
            _ => None,
        })
        .take(12)
        .collect();
    recent.reverse();
    recent.join("\n")
}

/// The ACP session id of the lead's last session, from the event log.
pub(crate) fn last_lead_session(events: &[Event]) -> Option<String> {
    events.iter().rev().find_map(|e| {
        if e.attempt.is_some() || !e.in_lead_session() {
            return None;
        }
        e.data.as_ref()?.get("session")?.as_str().map(str::to_owned)
    })
}

/// The session `sid` to go back into, if any, with the system layer it last opened with
/// (`recorded_system`), or `standing` when none was recorded.
pub(crate) fn previous_system<'a>(events: &[Event], sid: Option<&'a str>, standing: &str) -> Option<(&'a str, String)> {
    sid.map(|sid| (sid, recorded_system(events, sid).unwrap_or_else(|| standing.to_string())))
}

/// The system layer session `sid` last opened with, put back together from what Janus recorded of
/// it (`session.prompt` events with a `via`). Loading the session with exactly this layer changes
/// nothing in it: the runtime re-sends instructions only when the layer differs (codex-acp treats
/// a different one as a system prompt change). A session recorded twice keeps its last layer.
// @project-doc docs/interfaces/20261031-acp_integration.md#standing_instructions
pub(super) fn recorded_system(events: &[Event], sid: &str) -> Option<String> {
    let mut parts: Vec<(Option<PromptChannel>, &str)> = vec![];
    for d in events.iter().rev().filter(|e| e.kind() == EventKind::SessionPrompt).filter_map(|e| e.data.as_ref()) {
        if d["session"].as_str() != Some(sid) || !d["via"].is_string() {
            continue;
        }
        let channel = PromptChannel::of(d);
        if parts.iter().any(|(c, _)| *c == channel) {
            break;
        }
        parts.push((channel, d["prompt"].as_str().unwrap_or_default()));
    }
    if parts.is_empty() {
        return None;
    }
    let texts: Vec<&str> = parts.iter().rev().map(|(_, t)| *t).collect();
    Some(system_layer(&texts))
}
