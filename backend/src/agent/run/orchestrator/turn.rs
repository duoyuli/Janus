//! One prompt turn in an ACP session: streaming its updates into events. What the person does to
//! the turn is in `steer`, the agent's requests in `agent_requests`, the files it edited in `edits`.

use super::*;

/// What a turn has streamed so far, and where following an active goal stands.
struct Streaming<'t> {
    turn: &'t mut crate::agent::acp::updates::Turn,
    /// What the agent has said in the turn, and how much of it is already shown.
    out: String,
    flushed: usize,
    /// Goal mode: the prompt has returned but the agent's goal is still active, so the agent
    /// keeps working in further turns of its own; the session is followed until it settles.
    following: bool,
    /// Following a goal that does not settle by itself: when the session last moved, how many
    /// times Janus has asked the lead, and where the reply to the last ask starts in `out`.
    heard: tokio::time::Instant,
    asks: u8,
    asked_at: Option<usize>,
}

/// What one wake-up of a streaming turn leads to.
enum Next {
    /// Go on waiting.
    Wait,
    /// Send this as a new prompt, and wait for it.
    Send(String),
    /// Wait on no prompt: the agent's goal is active, so its own further turns are followed.
    Follow,
    /// The turn is over, with this reply.
    Done(String),
}

impl App {
    /// Stream one prompt turn: bridge ACP updates into events, route permission requests to the user,
    /// and apply what the person does in the session (steer, interrupt, take over) while the turn runs.
    pub(crate) async fn stream_prompt(
        &self,
        run: &Run,
        session: &mut PromptSession<'_>,
        text: &str,
        ctx: &Ctx<'_>,
        ctl: Option<&mut Control>,
    ) -> Result<String> {
        let mut turn = crate::agent::acp::updates::Turn::default();
        let out = self.stream_turn(run, session, text, ctx, ctl, &mut turn).await;
        self.end_calls(run, &mut turn, ctx);
        out
    }

    async fn stream_turn(
        &self,
        run: &Run,
        session: &mut PromptSession<'_>,
        text: &str,
        ctx: &Ctx<'_>,
        mut ctl: Option<&mut Control>,
        turn: &mut crate::agent::acp::updates::Turn,
    ) -> Result<String> {
        let (conn, sid) = (session.conn, session.sid);
        // A turn takes as long as the work does: no ACP request timeout. A session that stops
        // showing signs of work is reported by the watchdog, and the lead or the person decides.
        // The prompt goes out here, before the loop first waits on it: a message the person sent
        // while the session opened is steered right away, and must reach the agent after the
        // prompt it joins, not as a steer into an idle session that the agent turns down.
        let send = |text: &str| {
            let params = json!({ "sessionId": sid, "prompt": self.prompt_blocks(run, conn, text) });
            Box::pin(conn.send_request("session/prompt", params, None))
        };
        let mut prompt = send(text);
        let mut s = Streaming {
            turn,
            out: String::new(),
            flushed: 0,
            following: false,
            heard: tokio::time::Instant::now(),
            asks: 0,
            asked_at: None,
        };
        // However the turn ends, the app drops what it previewed of it.
        let _live_end = LiveEnd { app: self, run, ctx };
        // The agent's own records of the session: read while the turn runs and as it ends.
        let mut records = self.records_turn(run, ctx, sid);
        loop {
            let steer = next_steer(&mut ctl);
            // Text the agent has said is shown once it stops talking for a moment, not only at its
            // next tool call: an agent may say what it is about to do, then write a long file for minutes.
            let unshown = s.out.len() > s.flushed || !s.turn.thought.is_empty();
            let quiet = until(unshown.then(|| tokio::time::Instant::now() + MESSAGE_QUIET));
            let settle_wait =
                s.following && s.turn.tools.is_empty() && s.asks < crate::team::goal::model::goal_settle::ASKS;
            let settle = until(settle_wait.then_some(s.heard + self.cfg.goal_settle));
            let live_tick = until(super::live::live_due(s.turn));
            let records_tick = until(records.due());
            let next = tokio::select! {
                _ = live_tick => {
                    self.live_frame(run, ctx, &s.out[s.flushed..], s.turn);
                    Next::Wait
                }
                _ = records_tick => {
                    records.poll();
                    Next::Wait
                }
                _ = settle => self.ask_whether_goal_done(run, ctx, sid, &mut s),
                _ = quiet => {
                    self.flush_said(run, &mut s, ctx);
                    Next::Wait
                }
                res = &mut prompt, if !s.following => self.prompt_returned(run, session, ctx, &mut ctl, &mut s, res?).await?,
                cmd = steer => {
                    let Some(c) = ctl.as_deref_mut() else { continue };
                    // The attempt's sender only goes away when the run is cancelled.
                    let Some(cmd) = cmd else { return Err(Cancelled.into()) };
                    self.steer_turn(run, conn, sid, c, cmd, ctx).await?;
                    self.steered_while_following(run, c, ctx, &mut s)
                }
                msg = session.rx.recv() => self.incoming(run, session, msg, ctx, &mut ctl, &mut s).await?,
            };
            match next {
                Next::Wait => {}
                Next::Send(text) => {
                    prompt = send(&text);
                    s.following = false;
                }
                Next::Follow => s.following = true,
                Next::Done(out) => return Ok(out),
            }
        }
    }

    /// The prompt came back: answer what arrived with it, then end the turn, or, in goal mode,
    /// follow the agent's own further turns.
    async fn prompt_returned(
        &self,
        run: &Run,
        session: &mut PromptSession<'_>,
        ctx: &Ctx<'_>,
        ctl: &mut Option<&mut Control>,
        s: &mut Streaming<'_>,
        res: Value,
    ) -> Result<Next> {
        let (conn, sid) = (session.conn, session.sid);
        // Updates that arrived with the response; a request among them still gets an answer.
        while let Ok(msg) = session.rx.try_recv() {
            match msg {
                Incoming::Notification { method, params } => {
                    if method == "session/update" {
                        self.on_update(run, &params["update"], &mut s.out, &mut s.flushed, s.turn, ctx);
                    }
                }
                Incoming::Request { id, method, .. } => {
                    if is_user_request(&method) {
                        conn.respond(id, cancelled_reply(&method)).await?;
                    } else {
                        conn.respond_error(id, "janus does not implement this client method").await?;
                    }
                }
                Incoming::Closed => break,
            }
        }
        self.flush_said(run, s, ctx);
        if let Some(u) = crate::agent::acp::updates::prompt_usage(&res) {
            self.show(run, u, ctx);
        }
        if let Some(why) = crate::agent::acp::updates::stopped_short(&res) {
            self.show(run, why, ctx);
        }
        if run.hub.st.lock().unwrap().cancelled() {
            return Err(Cancelled.into());
        }
        let interrupted = ctl.as_mut().is_some_and(|c| std::mem::take(&mut c.interrupted));
        s.heard = tokio::time::Instant::now();
        // The lead answered Janus's ask: a confirmation ends the goal here.
        if let Some(from) = s.asked_at.take()
            && let Some(summary) = crate::team::goal::model::goal_settle::confirmed(&s.out[from..])
        {
            let _ = conn
                .send_request("_session/goal", json!({ "sessionId": sid, "action": "clear" }), Some(STEER_TIMEOUT))
                .await;
            run.hub.st.lock().unwrap().goal_active = false;
            self.emit(
                run,
                ev(EventKind::GoalStatus, "janus", "负责人确认目标已完成，Janus 结束了目标")
                    .data(json!({ "status": null, "by": "janus" })),
            );
            return Ok(Next::Done(if summary.is_empty() { s.out[..from].to_string() } else { summary }));
        }
        if res["stopReason"] == "cancelled" && !interrupted {
            // Nobody asked for this: the agent stopped on its own. Retry it like any failure.
            bail!("Agent 自行以 cancelled 结束了这一轮");
        }
        if goal_active(run, ctx) && !interrupted {
            // What is still queued (the messages after a slash command that just ran as a turn of
            // its own) goes in now, not when the goal settles.
            if let Some(c) = ctl.as_deref_mut().filter(|c| !c.held_by_person() && c.has_queued()) {
                return Ok(Next::Send(self.queued_while_following(run, c, ctx)));
            }
            return Ok(Next::Follow);
        }
        Ok(Next::Done(std::mem::take(&mut s.out)))
    }

    /// Following a goal that does not settle by itself: ask the lead whether it is done.
    fn ask_whether_goal_done(&self, run: &Run, ctx: &Ctx<'_>, sid: &str, s: &mut Streaming<'_>) -> Next {
        s.asks += 1;
        let text = crate::team::goal::model::goal_settle::ask(run.hub.lang);
        self.record_session_prompt(run, ctx, sid, PromptChannel::GoalCheck, &text);
        self.flush_said(run, s, ctx);
        s.asked_at = Some(s.out.len());
        Next::Send(text)
    }

    /// After the person's command, while following an active goal there is no prompt in flight to
    /// wait for: a new goal goes in now, as the prompt it is (and the turn follows it as before),
    /// and so does what could not join the agent's own turn, instead of waiting until the goal
    /// settles.
    fn steered_while_following(&self, run: &Run, c: &mut Control, ctx: &Ctx<'_>, s: &mut Streaming<'_>) -> Next {
        if !s.following || c.held_by_person() {
            return Next::Wait;
        }
        if let Some(g) = c.goal.take() {
            c.interrupted = false;
            let next = self.take_goal(run, ctx, g);
            self.flush_message(run, &s.out, &mut s.flushed, ctx);
            return Next::Send(next);
        }
        if c.has_queued() {
            let next = self.queued_while_following(run, c, ctx);
            self.flush_message(run, &s.out, &mut s.flushed, ctx);
            return Next::Send(next);
        }
        Next::Wait
    }

    /// The queued messages, taken to go in now while the agent's goal is still active.
    fn queued_while_following(&self, run: &Run, c: &mut Control, ctx: &Ctx<'_>) -> String {
        self.take_queued(run, c, ctx, |n| format!("目标仍在进行，把 {n} 条消息立即发给 {}", ctx.member)).into_text()
    }

    /// What the agent sent while the turn runs: an update (which, once a followed goal has
    /// settled, ends the turn), or a request, put in front of the person when it is theirs.
    async fn incoming(
        &self,
        run: &Run,
        session: &mut PromptSession<'_>,
        msg: Option<Incoming>,
        ctx: &Ctx<'_>,
        ctl: &mut Option<&mut Control>,
        s: &mut Streaming<'_>,
    ) -> Result<Next> {
        let (conn, sid) = (session.conn, session.sid);
        match msg {
            None | Some(Incoming::Closed) => bail!("Agent 进程意外退出"),
            Some(Incoming::Notification { method, params }) => {
                s.heard = tokio::time::Instant::now();
                if method == "session/update" {
                    self.on_update(run, &params["update"], &mut s.out, &mut s.flushed, s.turn, ctx);
                }
                if s.following && !goal_active(run, ctx) {
                    self.flush_said(run, s, ctx);
                    return Ok(Next::Done(std::mem::take(&mut s.out)));
                }
            }
            Some(Incoming::Request { id, method, params }) => {
                if is_user_request(&method) {
                    let request = AgentRequest { method: &method, params: &params };
                    let outcome = self.user_request(run, conn, sid, request, ctx, ctl.as_deref_mut()).await?;
                    conn.respond(id, outcome).await?;
                } else {
                    conn.respond_error(id, "janus does not implement this client method").await?;
                }
            }
        }
        Ok(Next::Wait)
    }

    /// Show what the agent thought and said since it was last shown.
    fn flush_said(&self, run: &Run, s: &mut Streaming<'_>, ctx: &Ctx<'_>) {
        self.flush_thought(run, &mut s.turn.thought, ctx);
        self.flush_message(run, &s.out, &mut s.flushed, ctx);
    }

    /// Agent text since the last tool call becomes one `member.message` event, so the session reads like a chat.
    /// Text streams in pieces; each piece keeps its own whitespace, so pieces joined back
    /// together (the app's bubble, the lead's summary) are the text the agent wrote, code blocks
    /// and line breaks included. Kept whole: only the event's one-line text is cut.
    // @project-doc docs/interfaces/20261031-acp_integration.md#session_view
    pub(super) fn flush_message(&self, run: &Run, out: &str, flushed: &mut usize, ctx: &Ctx<'_>) {
        let raw = &out[*flushed..];
        *flushed = out.len();
        if raw.trim().is_empty() {
            return;
        }
        let e = ev(EventKind::MemberMessage, ctx.member, clip(raw.trim(), 80)).data(json!({ "text": raw })).scope(ctx);
        self.emit(run, e);
    }

    pub(super) fn on_update(
        &self,
        run: &Run,
        u: &Value,
        out: &mut String,
        flushed: &mut usize,
        turn: &mut crate::agent::acp::updates::Turn,
        ctx: &Ctx<'_>,
    ) {
        // Any update from the session (a chunk of text or thought, a tool's progress) is a sign of work.
        let key = ctx.session();
        let n = ctx.attempt.unwrap_or(0);
        let quiet = run.hub.with_watch(&key, n, |w| {
            w.last_ms = now_ms();
            std::mem::take(&mut w.idle_noticed)
        });
        // The board (or, for the lead, the person) stops seeing the stall once the agent moves again.
        if quiet == Some(true) {
            match ctx.subtask {
                Some(subtask) => self.emit(
                    run,
                    ev(EventKind::SubtaskStalled, "janus", format!("{subtask} 又有动静了"))
                        .subtask(subtask)
                        .attempt(n)
                        .to("lead")
                        .data(json!({ "reason": "idle", "resolved": true })),
                ),
                None => self.emit(
                    run,
                    ev(EventKind::LeadStalled, "janus", "负责人又有动静了")
                        .to("user")
                        .data(json!({ "reason": "idle", "resolved": true })),
                ),
            };
        }
        // The /goal state comes as session info, { goal: { objective, status } } or null once
        // cleared, under the AIR metadata both official runtimes use.
        let goal_meta = u["_meta"]["jetbrains"]["air"].get("goal");
        if matches!(u["sessionUpdate"].as_str(), Some("agent_message_chunk" | "agent_thought_chunk")) {
            turn.live_said = true;
        }
        match u["sessionUpdate"].as_str().unwrap_or("") {
            "session_info_update" if ctx.goal && goal_meta.is_some() => {
                let goal = goal_meta.unwrap();
                let status = goal["status"].as_str().map(str::to_owned);
                run.hub.st.lock().unwrap().goal_active = status.as_deref() == Some("active");
                self.emit(
                    run,
                    ev(
                        EventKind::GoalStatus,
                        ctx.member,
                        match status.as_deref() {
                            Some("active") => "目标进行中".to_string(),
                            Some(other) => format!("目标状态：{other}"),
                            None => "目标已清除".to_string(),
                        },
                    )
                    .data(json!({ "status": status, "objective": goal["objective"] })),
                );
            }
            "agent_message_chunk" => {
                if let Some(t) = u["content"]["text"].as_str() {
                    out.push_str(t);
                }
                run.hub.with_watch(&key, n, |w| {
                    w.phase = MemberStatus::Thinking;
                    w.last_tool.clear();
                });
            }
            "tool_call" | "tool_call_update" => {
                let first = u["sessionUpdate"] == "tool_call";
                if first {
                    self.flush_thought(run, &mut turn.thought, ctx);
                    self.flush_message(run, out, flushed, ctx);
                }
                let id = u["toolCallId"].as_str().unwrap_or("").to_string();
                turn.started.entry(id.clone()).or_insert_with(now_ms);
                let entry = turn.tools.entry(id.clone()).or_insert_with(|| json!({}));
                crate::agent::acp::updates::merge_call(entry, u);
                let ended = super::calls::ended(entry);
                let title = entry["title"].as_str().unwrap_or("工具调用").to_string();
                let phase = tool_phase(entry["kind"].as_str().unwrap_or(""), &title);
                // A call still running is shown at once, like in the agent's own interface; its
                // finished record (`tool.call`, same `callId`) replaces it.
                if first && ended.is_none() {
                    let data = crate::agent::acp::updates::tool_started(
                        &id,
                        entry,
                        &summarize_input(&entry["rawInput"], &title),
                    );
                    let e = ev(EventKind::ToolStarted, ctx.member, clip(&title, 80)).data(data).scope(ctx);
                    self.emit(run, e);
                }
                if let Some(status) = ended {
                    turn.live_tools.remove(&id);
                    let entry = turn.tools.remove(&id).unwrap();
                    if turn.tools.is_empty() {
                        run.hub.with_watch(&key, n, |w| {
                            w.phase = MemberStatus::Thinking;
                            w.last_tool = clip(&title, 60);
                        });
                    }
                    let ms = turn.started.remove(&id).map(|at| now_ms() - at);
                    let (seq, edited) = self.record_call(run, &id, &entry, status, ms, ctx);
                    if status == "completed" {
                        self.record_skill_reads(run, &entry, &mut turn.skills_read, ctx);
                    }
                    // The lead polls the board on purpose; only its other calls can go in circles.
                    if ctx.subtask.is_some() || !title.contains("janus") {
                        self.watch_call(run, &key, &entry);
                    }
                    if !edited.is_empty() {
                        match ctx.subtask {
                            Some(subtask) => self.record_edits(run, subtask, &edited, seq),
                            None if ctx.member == "lead" => self.record_lead_edits(run, &edited, seq),
                            None => {}
                        }
                    }
                } else {
                    turn.live_tools.insert(id);
                    run.hub.with_watch(&key, n, |w| {
                        w.phase = phase;
                        w.last_tool = clip(&title, 60);
                    });
                    if now_ms() - turn.last_status > 1500 {
                        turn.last_status = now_ms();
                        self.emit(
                            run,
                            ev(EventKind::MemberStatus, ctx.member, clip(&title, 80))
                                .scope(ctx)
                                .data(json!({ "status": phase })),
                        );
                    }
                }
            }
            "available_commands_update" => self.record_commands(run, u, ctx),
            _ => {
                if let Some(shown) = crate::agent::acp::updates::event_for(u, turn) {
                    self.show(run, shown, ctx);
                }
            }
        }
    }

    /// Record a call that ended as `status` (`tool.call`), which ran for `ms`: its seq, and the
    /// files it changed.
    fn record_call(
        &self,
        run: &Run,
        id: &str,
        call: &Value,
        status: &str,
        ms: Option<i64>,
        ctx: &Ctx<'_>,
    ) -> (i64, Vec<String>) {
        let edited = if status == "completed" { edited_paths(call, &run.hub.workdir) } else { vec![] };
        let mut data = super::calls::record(id, call, status, &run.hub.workdir, ms);
        if !edited.is_empty() {
            data["paths"] = json!(edited);
        }
        let diffs = crate::agent::acp::updates::diffs(call);
        if !diffs.is_empty() {
            data["diffs"] = json!(diffs);
        }
        let title = call["title"].as_str().unwrap_or("工具调用");
        (self.emit(run, ev(EventKind::ToolCall, ctx.member, clip(title, 80)).data(data).scope(ctx)), edited)
    }

    /// The turn is over, however it ended: a call still not back never will be, and is recorded
    /// cancelled, as ACP asks a client to when it cancels a turn.
    // @project-doc docs/interfaces/20261031-acp_integration.md#session_view
    pub(super) fn end_calls(&self, run: &Run, turn: &mut crate::agent::acp::updates::Turn, ctx: &Ctx<'_>) {
        let mut open: Vec<(String, Value)> = turn.tools.drain().collect();
        open.sort_by(|a, b| a.0.cmp(&b.0));
        for (id, call) in open {
            let ms = turn.started.remove(&id).map(|at| now_ms() - at);
            self.record_call(run, &id, &call, "cancelled", ms, ctx);
        }
    }

    /// Record the commands a session offers (`acp_view::commands`) when they changed since it last
    /// said. They come when the agent likes: in a turn, between turns (a skill it found), and right
    /// after a `session/load`, so the session's other readers call this too.
    // @project-doc docs/interfaces/20261031-acp_integration.md#session_view
    pub(super) fn record_commands(&self, run: &Run, u: &Value, ctx: &Ctx<'_>) {
        let Some(shown) = crate::agent::acp::updates::commands(u) else { return };
        let said = shown.2.to_string();
        let before =
            run.hub.st.lock().unwrap().sessions.get_mut(&ctx.session()).and_then(|s| s.commands.replace(said.clone()));
        if before.is_some_and(|before| before == said) {
            return;
        }
        self.show(run, shown, ctx);
    }

    /// The library skills a finished tool call read (`skill.used`), once per skill per turn: the
    /// count the library shows and the catalog's order come from these.
    // @project-doc docs/domains/20261116-resource_library.md#skill_uses
    fn record_skill_reads(&self, run: &Run, call: &Value, seen: &mut std::collections::HashSet<String>, ctx: &Ctx<'_>) {
        let text = [&call["rawInput"], &call["locations"], &call["title"]].map(Value::to_string).join("\n");
        let names = crate::library::skill::router::skills_read(&text);
        if names.is_empty() {
            return;
        }
        let Some(member) = run.hub.member(ctx.member) else { return };
        for name in names {
            let Some(item) = member.resources.iter().find(|i| i.name == name && i.body == crate::library::Body::Skill)
            else {
                continue;
            };
            if seen.insert(name.clone()) {
                let e = ev(EventKind::SkillUsed, ctx.member, format!("读了资源库的 Skill {name}"))
                    .data(json!({ "skill": name, "item": item.id, "revision": item.revision }))
                    .scope(ctx);
                self.emit(run, e);
            }
        }
    }

    /// Record what `acp_view` made of an update, in the session it came from.
    pub(crate) fn show(&self, run: &Run, (kind, text, data): crate::agent::acp::updates::Shown, ctx: &Ctx<'_>) {
        let e = ev(kind, ctx.member, text).data(data).scope(ctx);
        self.emit(run, e);
    }

    /// The agent's thinking since it last spoke or acted, as one `member.thought`, with how long it
    /// thought (`ms`, from its first piece until now).
    pub(super) fn flush_thought(&self, run: &Run, thought: &mut crate::agent::acp::updates::Thought, ctx: &Ctx<'_>) {
        let (text, ms) = thought.take(now_ms());
        let text = text.trim();
        if !text.is_empty() {
            let data = json!({ "text": clip(text, 8000), "ms": ms });
            self.show(run, (EventKind::MemberThought, clip(text, 80), data), ctx);
        }
    }

    /// A message's ACP prompt: its text, the images pasted with it, and the working-directory files it
    /// mentions as `@path` (`acp_view::resource_links`).
    pub(super) fn prompt_blocks(&self, run: &Run, conn: &AcpConn, text: &str) -> Vec<Value> {
        let mut blocks = crate::attachments::prompt_blocks(&self.cfg.layout, text, takes_images(conn));
        blocks.extend(crate::agent::acp::updates::resource_links(text, &run.hub.workdir));
        blocks
    }
}

/// The files a finished tool call changed, relative to the working directory: its ACP `locations`, or the
/// path in its input. Only edits count (`edit`, `delete`, `move`), not reads.
pub(super) fn edited_paths(entry: &Value, cwd: &Path) -> Vec<String> {
    if !matches!(entry["kind"].as_str(), Some("edit" | "delete" | "move")) {
        return vec![];
    }
    let mut raw: Vec<String> = entry["locations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l["path"].as_str().map(str::to_owned))
        .collect();
    if raw.is_empty() {
        let input = &entry["rawInput"];
        raw.extend(
            ["file_path", "filePath", "path", "notebook_path"]
                .iter()
                .filter_map(|k| input[*k].as_str().map(str::to_owned)),
        );
        if let Some(changes) = input["changes"].as_object() {
            raw.extend(changes.keys().cloned());
        }
    }
    let mut out: Vec<String> = vec![];
    for p in raw {
        let path = Path::new(&p);
        let rel = path.strip_prefix(cwd).map(|r| r.to_string_lossy().to_string()).unwrap_or(p.clone());
        if !rel.is_empty() && !out.contains(&rel) {
            out.push(rel);
        }
    }
    out
}

/// The command a call's input ran, as one line: its `command`, a list of words or a string.
pub(super) fn command_text(input: &Value) -> Option<String> {
    match &input["command"] {
        Value::Array(parts) => Some(parts.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")),
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

pub(super) fn summarize_input(raw: &Value, title: &str) -> String {
    let s = match raw {
        Value::Null => title.to_string(),
        Value::String(s) => s.clone(),
        v => command_text(v).unwrap_or_else(|| {
            v.get("path")
                .or(v.get("file_path"))
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| v.to_string())
        }),
    };
    clip(&s, 240)
}

/// Tells the app a turn's preview is over when the turn ends, however it ends.
struct LiveEnd<'a> {
    app: &'a App,
    run: &'a Run,
    ctx: &'a Ctx<'a>,
}

impl Drop for LiveEnd<'_> {
    fn drop(&mut self) {
        self.app.live_end(self.run, self.ctx);
    }
}

/// What a call gave back in one line: its output's text and the files it changed.
pub(super) fn summarize_output(entry: &Value) -> String {
    let text = super::calls::output_text(entry);
    let mut parts: Vec<String> = vec![];
    if !text.trim().is_empty() {
        parts.push(text.trim().to_string());
    }
    for c in entry["content"].as_array().into_iter().flatten().filter(|c| c["type"] == "diff") {
        parts.push(format!("修改 {}", c["path"].as_str().unwrap_or("文件")));
    }
    // No output: nothing to show (the call's status is recorded on its own).
    clip(&parts.join(" · "), 300)
}

fn tool_phase(kind: &str, title: &str) -> MemberStatus {
    match kind {
        "read" | "search" | "fetch" => MemberStatus::ReadingFiles,
        "edit" | "delete" | "move" => MemberStatus::Editing,
        _ if title.contains("test") || title.contains("测试") => MemberStatus::RunningTest,
        _ => MemberStatus::RunningTool,
    }
}

/// Sleeps until `at`; with no `at` it never wakes: a `select!` branch that is not due.
async fn until(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// The person's next command for the session; with no control over it, none ever comes.
pub(super) async fn next_steer(ctl: &mut Option<&mut Control>) -> Option<Steer> {
    match ctl {
        Some(c) => c.rx.recv().await,
        None => std::future::pending().await,
    }
}

/// The lead's goal session with its `/goal` still active.
fn goal_active(run: &Run, ctx: &Ctx<'_>) -> bool {
    ctx.goal && run.hub.st.lock().unwrap().goal_active
}
