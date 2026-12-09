//! One attempt of a task: its prompt, its turns until it hands in a result, and the result check.
//! The session it works in is opened in `attempt_session`; what it changed is kept in `changes`.

use super::hand_in::{Handed, Question};
use super::messages::Taken;
use super::*;
use crate::lang::{Lang, tr};

/// What an attempt starts from, read from the run's state before its session opens.
struct Brief {
    def: TaskDef,
    agent: String,
    /// One line per upstream task, for the prompt.
    upstream: Vec<String>,
    /// What each upstream task, and a verification whose findings a retry hands over, gives this
    /// session: the `context.handoff` records.
    handoffs: Vec<Value>,
    last_error: Option<String>,
    /// The task's own section of its prompt (`task_brief`).
    team_note: String,
    /// How the lead asked this attempt to start, if it did.
    reopen: Option<Reopen>,
    review: Option<Review>,
    /// The other tasks running now, one line each.
    peers: Vec<String>,
}

/// What an attempt's session ended with: the result it handed in, checked, and the session's id.
struct Finished {
    result: TaskResult,
    sid: String,
}

/// Where the task of an attempt that failed goes, decided under the lock that settles it.
enum AfterFailure {
    /// The lead cancelled or retried the task while this attempt was ending: it is not this
    /// attempt's any more.
    Late,
    Cancelled,
    Retry,
    Failed,
}

impl App {
    pub(super) async fn run_attempt(self: &Arc<Self>, run: &Arc<Run>, id: &str, n: i64, attempt_id: &str) {
        if let Err(err) = self.attempt(run, id, n, attempt_id).await {
            self.attempt_failed(run, id, n, attempt_id, &err).await;
        }
        run.wake.notify_one();
    }

    /// Settle the task of an attempt that ended in `err`: tried again, failed, or cancelled with the
    /// run; left alone when the lead cancelled or retried it meanwhile.
    async fn attempt_failed(&self, run: &Run, id: &str, n: i64, attempt_id: &str, err: &anyhow::Error) {
        let msg = format!("{err:#}");
        // Why its result did not pass its acceptance check, when that is what ended it.
        let failures = err.downcast_ref::<VerificationFailed>().map(|v| v.0.clone());
        // Only an attempt that broke off is tried again; one that ended on what the agent did
        // would end the same way.
        let reason = match (&failures, err.downcast_ref::<NoResult>()) {
            (Some(_), _) => FailReason::Verification,
            (None, Some(_)) => FailReason::NoResult,
            (None, None) => FailReason::Attempts,
        };
        let again = reason == FailReason::Attempts;
        // An attempt that will be tried again waits a moment first, still holding its task: a
        // cancel or retry by the lead meanwhile is seen below as usual (AT-10).
        let retrying = again && {
            let st = run.st.lock().unwrap();
            !st.cancelled()
                && st.tasks.iter().any(|t| {
                    t.def.id == id && t.on_attempt(attempt_id) && t.attempts - t.retry_base < t.def.max_attempts
                })
        };
        if retrying && !self.cfg.retry_after.is_zero() {
            tokio::time::sleep(self.cfg.retry_after).await;
        }
        // Decide under one lock whether this attempt still owns its task, and settle the task
        // in the same step: a cancel or retry by the lead in between must not be overwritten.
        let (next, max_attempts) = {
            let mut st = run.st.lock().unwrap();
            let cancelled = st.cancelled();
            match Run::task_mut(&mut st, id).filter(|t| t.on_attempt(attempt_id)) {
                None => (AfterFailure::Late, 0),
                Some(t) => {
                    let next = if cancelled {
                        AfterFailure::Cancelled
                    } else if again && t.attempts - t.retry_base < t.def.max_attempts {
                        AfterFailure::Retry
                    } else {
                        AfterFailure::Failed
                    };
                    match next {
                        AfterFailure::Cancelled if t.status() == TaskStatus::Running => {
                            t.set_phase(TaskPhase::Cancelled)
                        }
                        AfterFailure::Retry => t.set_phase(TaskPhase::Pending),
                        AfterFailure::Failed => t.set_phase(TaskPhase::Failed),
                        _ => {}
                    }
                    let max_attempts = t.def.max_attempts;
                    // The next attempt goes back into the session this one broke off from: what
                    // the agent read and did is still there, so it picks up instead of starting
                    // over. A task that never opened a session starts a new one.
                    if matches!(next, AfterFailure::Retry)
                        && let Some(session) = self.last_task_session(&run.id, id)
                    {
                        t.reload = Some(Reload { session, broke: BrokeOff::Failure(msg.clone()), held: false });
                    }
                    (next, max_attempts)
                }
            }
        };
        if matches!(next, AfterFailure::Late) {
            self.store_attempt_end(run, id, n, AttemptStatus::Cancelled, Some(&msg));
            self.emit(
                run,
                ev(EventKind::AttemptLateResult, "janus", format!("忽略已过期 Attempt {attempt_id} 的结果"))
                    .task(id)
                    .attempt(n)
                    .data(json!({ "attemptId": attempt_id, "error": msg })),
            );
            return;
        }
        // Only a cancelled run counts as cancellation. Anything else, including an agent
        // ending its own turn as cancelled, is a failed attempt.
        if matches!(next, AfterFailure::Cancelled) {
            self.store_attempt_end(run, id, n, AttemptStatus::Cancelled, Some(&msg));
            return;
        }
        self.store_attempt_end(run, id, n, AttemptStatus::Failed, Some(&msg));
        self.emit(
            run,
            ev(EventKind::AttemptFailed, "janus", format!("{id} 第 {n} 次尝试失败"))
                .task(id)
                .attempt(n)
                .data(json!({
                    "error": msg,
                    "next": if matches!(next, AfterFailure::Retry) { crate::events::AfterAttempt::Retry } else { crate::events::AfterAttempt::Failed },
                })),
        );
        if matches!(next, AfterFailure::Retry) {
            self.emit(
                run,
                ev(EventKind::TaskRetryScheduled, "janus", format!("按重试策略为 {id} 创建第 {} 次尝试", n + 1))
                    .task(id)
                    .data(json!({
                        "next": n + 1, "strategy": "回到原来的会话从中断处继续；回不去时新建会话，注入子任务说明、上游结果和上次失败原因"
                    })),
            );
        } else {
            self.emit(
                run,
                ev(
                    EventKind::TaskFailed,
                    "janus",
                    match reason {
                        FailReason::Verification => format!("{id} 验证没有通过，交给负责人决定"),
                        FailReason::NoResult => format!("{id} 没有交结果，交给负责人处理"),
                        FailReason::Attempts => format!("{id} 已用完尝试次数，交给负责人处理"),
                    },
                )
                .task(id)
                .data(json!({
                    "error": msg, "maxAttempts": max_attempts,
                    "reason": reason, "failures": failures.unwrap_or_default(),
                })),
            );
        }
    }

    /// Store how attempt `n` of `id` ended. The events are the record: a failed write here is
    /// logged, never turned into another outcome.
    fn store_attempt_end(&self, run: &Run, id: &str, n: i64, status: AttemptStatus, error: Option<&str>) {
        crate::config::logged(
            self.db.update_attempt(
                &run.id,
                id,
                n,
                status,
                AttemptUpdate { error, ended: Some(now_ms()), ..Default::default() },
            ),
            "storing how an attempt ended",
        );
    }

    pub(super) async fn attempt(self: &Arc<Self>, run: &Arc<Run>, id: &str, n: i64, attempt_id: &str) -> Result<()> {
        let brief = self.attempt_brief(run, id)?;
        let agent = brief.agent.as_str();
        let member = run.member(agent).context("member missing")?.clone();
        let standing = standing_instructions(&member, run.lang);
        let channel = member.runtime.instruction_channel();
        // The collaborator rules, then the person's standing rules, in the system layer. Codex and
        // Claude Code both take HTTP MCP servers, so their sessions always have the board.
        // @project-doc docs/domains/20261031-goal_mode.md#collaborator_rules
        let rules = format!("{}{}", collaborator_rules(run.lang), self.memory_section(run, MemoryAccess::Write));
        let system_text = system_layer(&[&rules, &standing]);
        let system = (channel == InstructionChannel::System).then_some(system_text.as_str());
        let seat = SessionKey::Task(id.to_string());
        // Collaborators hand in their result and questions with the board's tools, an HTTP MCP
        // server: an agent that cannot reach one could never hand anything in.
        let opening = || self.opening(run, &seat, &member, true, vec![self.mcp_server(run, &seat)], system);
        let mut spec = member_spec(self.spec_for(&member.connection)?, &member, &system_text);
        if member.runtime.opens_at_launch() {
            spec = opening().at_launch(member.runtime, spec);
        }
        let started_ms = now_ms();
        self.db.start_attempt(&run.id, id, n, agent, &spec.id, started_ms)?;

        let workspace = run.cwd.clone();
        let log = self.dirs(run).log(&format!("{id}-a{n}.log"));
        let owner = Owner { session: SessionKey::task(id), attempt: n };
        let (conn, mut rx, mut ctl) = self.open_session(run, &owner, agent, &spec, &log, "Agent ").await?;
        let ctx = Ctx { agent, task: Some(id), attempt: Some(n), goal: false };
        let outcome = async {
            let resume = self.session_resume(run, id, n, brief.reopen.as_ref(), brief.def.continues.as_deref());
            let held = matches!(&resume, Some(SessionResume::BrokeOff(Reload { held: true, .. })));
            let opened = tokio::time::timeout(STARTUP_TIMEOUT, async {
                if !member.runtime.takes_http_mcp(&conn.capabilities) {
                    bail!("{agent} 的 Agent 不支持 HTTP MCP，没法用 janus.submit 交结果");
                }
                let opening = opening();
                let opened = self.attempt_session(run, id, &conn, &mut rx, &opening, resume).await?;
                let mut applied = configure_session(&conn, &opened.session, &member).await?;
                applied["resources"] = json!(opening.resources);
                Ok::<_, anyhow::Error>((opened, applied))
            })
            .await
            .map_err(|_| anyhow!("打开 ACP 会话超过 {} 分钟没有完成", STARTUP_TIMEOUT.as_secs() / 60))??;
            let (Opened { session, resumed, followup_from, continuation }, applied) = opened;
            let sid = session["sessionId"].as_str().unwrap_or_default().to_string();
            let notes = self.take_notes(run, agent, Some(id));
            // Taken over before a restart: nothing goes in until the person writes.
            let prompt =
                (!held).then(|| first_prompt(run, id, n, &brief, resumed.as_ref(), followup_from.as_deref(), &notes));
            self.db.update_attempt(
                &run.id,
                id,
                n,
                AttemptStatus::Running,
                AttemptUpdate { session: Some(&sid), workspace: Some(&workspace.to_string_lossy()), ..Default::default() },
            )?;
            let mut started_data = json!({
                "attemptId": attempt_id, "session": sid, "workspace": format!("工作目录 {}", workspace.display()), "path": workspace, "runtime": spec.name, "kind": spec.kind, "agentInfo": conn.agent_info,
                "config": applied, "enforcement": enforcement(&applied), "prompt": prompt, "resumed": resumed.is_some()
            });
            if let Some(broke) = &resumed {
                started_data["brokeOff"] = json!(broke.record());
            }
            if let Some(cont) = continuation {
                started_data["continuation"] = json!(cont);
            }
            if let Some(r) = &brief.reopen {
                started_data["reopen"] = r.record();
            }
            if let Some(g) = run.git_facts().await {
                started_data["git"] = g;
            }
            self.emit(
                run,
                ev(EventKind::AttemptStarted, "janus", format!("启动 {id} 第 {n} 次尝试 · {}", spec.name))
                    .task(id)
                    .attempt(n)
                    .to(agent)
                    .data(started_data),
            );
            if held {
                ctl.set_hold(run, Hold::Person);
                self.emit(
                    run,
                    ev(
                        EventKind::ControlTaken,
                        "janus",
                        format!("服务重启前你接管了 {} 的会话，重启后仍等你的消息", run.member_name(agent)),
                    )
                    .task(id)
                    .attempt(n)
                    .to(agent),
                );
            }
            // What each upstream task handed to this session: the fact behind "who used whose result".
            if resumed.is_none() {
                self.record_handoffs(run, &ctx, &brief.handoffs);
            }
            self.show(run, (EventKind::SessionControls, "会话选项".into(), crate::acp_view::controls(&session, &applied)), &ctx);
            // A loaded session is the same member's, so its system layer is the same as when it opened:
            // nothing new went in, so nothing new is recorded.
            if resumed.is_none() && followup_from.is_none() {
                self.record_system(run, &ctx, &sid, &channel, SystemPart::Collaboration, &rules);
                self.record_system(run, &ctx, &sid, &channel, SystemPart::Instructions, &standing);
            }
            self.watch_session(run, &owner.session, n);
            let mut session = PromptSession { conn: &conn, rx: &mut rx, sid: &sid };
            let ending = self.work_until_result(run, &mut session, &mut ctl, &ctx, attempt_id, prompt).await?;
            // An abort that arrived between turns (or a cancel) must not end up as a success.
            self.check_aborted(run, id, &mut ctl)?;
            let result = self.hand_in_result(run, &ctx, attempt_id, &brief.def, ending).await?;
            Ok::<_, anyhow::Error>(Finished { result, sid })
        }
        .await;
        // The agent stops before its changes are recorded, so nothing moves under the record.
        self.close_session(run, &owner, Some(&conn), &format!("{id} 的这次尝试已经结束，撤回待处理的请求")).await;
        let finished = outcome?;
        self.check_aborted(run, id, &mut ctl)?;
        self.record_changes(run, id, n, agent, &workspace)?;
        self.attempt_succeeded(run, &ctx, attempt_id, &brief.def, finished, started_ms);
        Ok(())
    }

    /// What attempt `id` starts from, read under one lock; takes the way the lead asked it to
    /// start (`reopen`) off the task, so a later automatic retry starts afresh.
    fn attempt_brief(&self, run: &Run, id: &str) -> Result<Brief> {
        // A verification hears whether the files are still those the task it checks handed in.
        let files_since = self.files_note(run, id);
        let mut st = run.st.lock().unwrap();
        let reopen = Run::task_mut(&mut st, id).and_then(|t| t.reopen.take());
        let t = st.tasks.iter().find(|t| t.def.id == id).context("task missing")?;
        let team_note = task_brief(&st, t, run.lang, &files_since);
        // What an upstream task hands this one: a line for the prompt and the handoff record.
        // A verification whose findings the lead's retry hands over (`from`) is described the
        // same way.
        let lang = run.lang;
        let describe = |u: &Task| upstream_entry(&st, u, lang);
        let from = match &reopen {
            Some(Reopen::Retry { from: Some(v), .. }) => st.tasks.iter().find(|x| &x.def.id == v),
            _ => None,
        };
        let (upstream, mut handoffs): (Vec<String>, Vec<Value>) =
            t.def.deps.iter().filter_map(|d| st.tasks.iter().find(|x| &x.def.id == d)).map(describe).unzip();
        // The findings reach this session too: the record of who used whose result says so.
        // `retry` refuses a `from` this task depends on, so it is never among the upstream.
        handoffs.extend(from.map(|v| describe(v).1));
        let review = match &reopen {
            Some(Reopen::Retry { .. }) => from.map(|v| describe(v).0).map(Review::Findings),
            Some(Reopen::Reverify { target }) => {
                st.tasks.iter().find(|x| &x.def.id == target).map(|vt| Review::Recheck {
                    own: previous_verdict(t.result.as_ref(), lang),
                    target: describe(vt).0,
                    diffs: vt
                        .outputs
                        .iter()
                        .rev()
                        .filter(|a| a.kind == OutputKind::GitDiff)
                        .map(|a| a.path.clone())
                        .take(2)
                        .collect(),
                })
            }
            None => None,
        };
        let peers = st
            .tasks
            .iter()
            .filter(|t| t.status() == TaskStatus::Running && t.def.id != id)
            .map(|t| format!("- {}「{}」· {}", t.def.id, t.def.title, run.member_name(&t.agent)))
            .collect();
        Ok(Brief {
            def: t.def.clone(),
            agent: t.agent.clone(),
            upstream,
            handoffs,
            last_error: self.db_last_error(&run.id, id),
            team_note,
            reopen,
            review,
            peers,
        })
    }

    /// One `context.handoff` per upstream result handed to this attempt's session.
    fn record_handoffs(&self, run: &Run, ctx: &Ctx<'_>, handoffs: &[Value]) {
        let (id, n) = (ctx.task.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        for h in handoffs {
            let from = h["from"].as_str().unwrap_or_default();
            let actor = h["fromAgent"].as_str().unwrap_or("janus");
            self.emit(
                run,
                ev(EventKind::ContextHandoff, actor, format!("{from} 的结果交给 {id}"))
                    .task(id)
                    .attempt(n)
                    .to(ctx.agent)
                    .data(h.clone()),
            );
        }
    }

    /// Prompt the session turn by turn until it hands in its result. Queued messages, a takeover
    /// and the collaborator's questions to the lead take turns of their own; a turn that hands in
    /// nothing is reminded once.
    async fn work_until_result(
        &self,
        run: &Run,
        session: &mut PromptSession<'_>,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
        attempt_id: &str,
        prompt: Option<String>,
    ) -> Result<Ending> {
        let (id, n, agent, lang) = (ctx.task.unwrap_or_default(), ctx.attempt.unwrap_or(0), ctx.agent, run.lang);
        let mut next = prompt;
        let mut round = 0;
        let mut asked = 0;
        let mut total_pauses = 0;
        let mut last_question_seq = 0i64;
        // A turn that ends without handing anything in is reminded once.
        let mut reminded = false;
        loop {
            if let Some(p) = next.take() {
                let text = self.stream_prompt(run, session, &p, ctx, Some(&mut *ctl)).await?;
                self.save_report(run, ctx, round, &text)?;
                round += 1;
            }
            if ctl.finishing() {
                let handed = match self.take_handed(run, id, attempt_id) {
                    Some(Handed::Result { result, .. }) => Some(result),
                    _ => None,
                };
                return Ok(Ending::by_person(handed, lang));
            }
            // Under takeover the agent waits for the person; queued messages wait with it.
            if !ctl.held_by_person() && ctl.has_queued() {
                let batch = self.take_queued(run, ctl, ctx, |k| format!("把排队的 {k} 条消息作为新一轮发给 {agent}"));
                next = Some(batch.into_text());
                continue;
            }
            if ctl.held_by_person() {
                next = self.wait_for_person(run, session, ctl, ctx, release_prompt(lang)).await?;
                continue;
            }
            // What the session handed in with its tools this turn: the result, a question for
            // the lead, or nothing yet (reminded once).
            let q = match self.take_handed(run, id, attempt_id) {
                Some(Handed::Result { result, .. }) => return Ok(Ending::Submitted(result)),
                Some(Handed::Question { question, .. }) => question,
                None if !reminded => {
                    reminded = true;
                    let prompt = lang
                        .pick(
                            "这一轮结束了，但你还没有交结果。做完了就用 janus.submit 交结果；需要负责人决定就用 janus.ask 提问。然后结束这一轮。",
                            "Your turn ended, but you have not handed in a result. If you are done, hand it in with janus.submit; if you need the lead's decision, ask with janus.ask. Then end your turn.",
                        )
                        .to_string();
                    self.record_session_prompt(run, ctx, session.sid, PromptChannel::Fix, &prompt);
                    next = Some(prompt);
                    continue;
                }
                None => return Err(NoResult(format!("{agent} 没有用 janus.submit 交结果")).into()),
            };
            total_pauses += 1;
            if !self.has_split_request_since(&run.id, id, last_question_seq) {
                asked += 1;
            }
            if asked > 4 || total_pauses > 8 {
                return Err(NoResult(format!(
                    "这次尝试已经提问 {asked} 次（停下等回答 {total_pauses} 次），还没有交结果"
                ))
                .into());
            }
            let key = format!("q-{id}-{n}-{round}");
            let (seq, reply) = self.ask_lead(run, ctl, ctx, &key, &q).await?;
            last_question_seq = seq;
            next = reply;
        }
    }

    /// Keep the agent's final reply of turn `round` as a report; a turn stopped before it said
    /// anything (an interrupt) leaves none.
    fn save_report(&self, run: &Run, ctx: &Ctx<'_>, round: u32, text: &str) -> Result<()> {
        if text.trim().is_empty() {
            return Ok(());
        }
        let (id, n) = (ctx.task.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        let suffix = if round == 0 { String::new() } else { format!("-r{round}") };
        self.save_output(
            run,
            NewOutput {
                task: Some(id),
                attempt: n,
                agent: ctx.agent,
                name: &format!("{id}-a{n}-report{suffix}.md"),
                kind: OutputKind::Report,
                bytes: text.as_bytes(),
                desc: "Agent 这一轮的最终回复",
            },
        )?;
        Ok(())
    }

    /// Put the collaborator's question `q` on the board under `key` and wait for its answer, from
    /// the lead or from the person on its card, or for what the person does in the session
    /// meanwhile, whichever comes first. Returns the question's seq and the next prompt, if any.
    async fn ask_lead(
        &self,
        run: &Run,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
        key: &str,
        q: &Question,
    ) -> Result<(i64, Option<String>)> {
        let (id, n, agent, lang) = (ctx.task.unwrap_or_default(), ctx.attempt.unwrap_or(0), ctx.agent, run.lang);
        let answer = self.wait_for(run, key, ctx.owner(), Ask::Question)?;
        let seq = self.emit(
            run,
            ev(EventKind::QuestionAsked, agent, clip(&q.text, 60)).task(id).attempt(n).to("lead").data(json!({
                "key": key, "question": q.text, "options": q.options, "recommend": q.recommend, "blocking": true
            })),
        );
        // The lead answers questions on the board (it reads them with `wait` or has them
        // pushed); while it is not there, they go to the person.
        if !run.st.lock().unwrap().lead.on_duty() {
            self.escalate_open_questions(run);
        }
        // The question card and the session both reach the same agent; whichever you use first wins.
        let _held = run.held(&ctx.session(), n);
        tokio::pin!(answer);
        loop {
            tokio::select! {
                answer = &mut answer => {
                    let (answer, note) = match answer? {
                        Decision::Answer { answer, note } => (answer, note),
                        other => bail!("提问收到的不是回答：{other:?}"),
                    };
                    let note = if note.is_empty() { String::new() } else {
                        tr!(lang, "\n补充说明：{note}", "\nNote: {note}")
                    };
                    return Ok((seq, Some(tr!(
                        lang,
                        "你的问题已得到回答：{answer}{note}\n请据此继续完成子任务。",
                        "Your question has been answered: {answer}{note}\nGo on with the subtask accordingly."
                    ))));
                }
                cmd = ctl.rx.recv() => {
                    // Taking back a message the agent already read leaves the question open.
                    if let Some(Steer::Retract(m)) = &cmd {
                        self.retract_between_turns(run, ctl, ctx, m);
                        continue;
                    }
                    run.st.lock().unwrap().pending.remove(key);
                    let mut next = None;
                    let reply = match cmd {
                        None => return Err(Cancelled.into()),
                        Some(Steer::Message(m) | Steer::Redirect(m)) => {
                            self.route_message(run, agent, id, n, &m.id, Delivery::Prompt);
                            next = Some(m.text.clone());
                            m.text
                        }
                        Some(Steer::Finish) => {
                            ctl.set_hold(run, Hold::Finish);
                            self.record_finish(run, ctx);
                            "（直接以当前结果完成）".into()
                        }
                        Some(_) => {
                            ctl.set_hold(run, Hold::Person);
                            self.emit(run, ev(EventKind::ControlTaken, "user", format!("接管 {} 的会话", run.member_name(agent))).task(id).attempt(n).to(agent));
                            "（转为人工接管，在会话中继续）".into()
                        }
                    };
                    self.emit(run, ev(EventKind::QuestionAnswered, "user", format!("在会话中回答：{}", clip(&reply, 40))).task(id).to(agent).data(json!({ "key": key, "answer": reply, "via": "session" })));
                    return Ok((seq, next));
                }
            }
        }
    }

    /// Record the result the session handed in, completed with what Janus knows (the files its
    /// checks were made on), then check it.
    async fn hand_in_result(
        &self,
        run: &Run,
        ctx: &Ctx<'_>,
        attempt_id: &str,
        def: &TaskDef,
        ending: Ending,
    ) -> Result<TaskResult> {
        let (id, n) = (ctx.task.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        let person_ended = matches!(ending, Ending::PersonEnded);
        let mut result = ending.into_result(run.lang);
        // The files its checks were made on: a verifier, the lead and a later check compare
        // against this to know whether those checks still hold.
        if run.git {
            result.files = crate::git::FilesState::of(&run.cwd);
        }
        let mut submitted_data = json!({
            "attemptId": attempt_id,
            "summary": result.summary, "evidence": result.evidence, "risks": result.risks, "checks": result.checks
        });
        if let Some(files) = &result.files {
            submitted_data["files"] = json!(files);
        }
        if let Some(h) = &result.handoff {
            submitted_data["handoff"] = json!(h);
        }
        if let Some(vd) = result.verdict.map(Verdict::as_str).or(result.verdict_error.as_deref()) {
            submitted_data["verdict"] = json!(vd);
        }
        self.emit(
            run,
            ev(EventKind::ResultSubmitted, ctx.agent, format!("提交结构化结果：{}", clip(&result.summary, 60)))
                .task(id)
                .attempt(n)
                .data(submitted_data),
        );
        // A result is taken only in good form; one still short of a criterion it reported unmet
        // was offered a second hand-in as it came in, so now it goes to the lead. A task the
        // person ended without a result goes to the lead as that, not as unchecked criteria.
        let failures = if person_ended {
            vec![run.lang.pick(
                "你在会话中直接结束了这个子任务，Agent 没有交结果；由负责人决定接受（amend）还是返工（retry）",
                "You ended this subtask in its session before the agent handed in a result; the lead decides whether to accept it (amend) or send it back (retry)",
            ).to_string()]
        } else {
            crate::evidence::gaps_for(
                &def.accept,
                &result.summary,
                &result.checks,
                def.verifies.is_some(),
                result.verdict,
                result.verdict_error.as_deref(),
                run.lang,
            )
        };
        self.verify_result(run, ctx, attempt_id, def, &mut result, failures)?;
        Ok(result)
    }

    /// Settle the task with the attempt's result, unless the lead cancelled or retried it
    /// meanwhile, and put the result on the board with what the attempt cost.
    fn attempt_succeeded(
        self: &Arc<Self>,
        run: &Arc<Run>,
        ctx: &Ctx<'_>,
        attempt_id: &str,
        def: &TaskDef,
        finished: Finished,
        started_ms: i64,
    ) {
        let (id, n) = (ctx.task.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        let Finished { result, sid } = finished;
        // The result against what the task left in the workspace: the lead sees where they differ.
        let gaps = {
            let changed = run.git.then(|| {
                crate::traces::changed_files(
                    &crate::git::output(&run.cwd, &["diff-index", "--name-only", "HEAD"]),
                    &crate::git::output(&run.cwd, &["ls-files", "--others", "--exclude-standard"]),
                )
            });
            let st = run.st.lock().unwrap();
            st.tasks
                .iter()
                .find(|t| t.def.id == id)
                .map(|t| crate::traces::gaps(&t.def, &st.traces.files(id), changed.as_ref(), run.lang))
                .unwrap_or_default()
        };
        // Settle the task in the same step as checking that this attempt still owns it, so a cancel
        // by the lead in between is not overwritten by a success.
        let current = {
            let mut st = run.st.lock().unwrap();
            match Run::task_mut(&mut st, id).filter(|t| t.on_attempt(attempt_id)) {
                Some(t) => {
                    t.set_phase(TaskPhase::Succeeded { seq: None });
                    t.result = Some(result.clone());
                    t.trace_gaps = gaps.clone();
                    true
                }
                None => false,
            }
        };
        if !current {
            self.store_attempt_end(run, id, n, AttemptStatus::Cancelled, None);
            self.emit(
                run,
                ev(EventKind::AttemptLateResult, "janus", format!("忽略已过期 Attempt {attempt_id} 的成功结果"))
                    .task(id)
                    .attempt(n),
            );
            return;
        }
        let mut succeeded_data = json!({
            "attemptId": attempt_id,
            // The conclusion carries the whole result, so the app, the delivery and a resumed
            // run read it from this one event.
            "summary": result.summary, "evidence": result.evidence, "risks": result.risks, "traceGaps": gaps,
            "checks": result.checks, "acceptance": Summary::of(&def.accept, &result.checks)
        });
        if let Some(h) = &result.handoff {
            succeeded_data["handoff"] = json!(h);
        }
        if let Some(files) = &result.files {
            succeeded_data["files"] = json!(files);
        }
        // What the attempt cost in time and how full its session is: the lead weighs a rework in
        // the same session against starting afresh, and sees where the run's time goes.
        succeeded_data["durationMs"] = json!(now_ms().saturating_sub(started_ms));
        if let Some(ratio) = self.session_context_ratio(run, &sid) {
            succeeded_data["contextRatio"] = json!(ratio);
        }
        // A verification's result is taken only with a verdict (`gaps_for`).
        if let Some(vd) = result.verdict.filter(|_| def.verifies.is_some()) {
            succeeded_data["verdict"] = json!(vd.as_str());
        }
        let seq = self.emit(
            run,
            ev(EventKind::TaskSucceeded, "janus", format!("校验结构化结果与证据后，将 {id} 标记为完成"))
                .task(id)
                .attempt(n)
                .data(succeeded_data),
        );
        if let Some(t) = Run::task_mut(&mut run.st.lock().unwrap(), id) {
            t.success_recorded(seq);
        }
        self.recheck_verifications(run, id, n, seq);
        // The event above is the fact; a failed bookkeeping write must not turn it into a retry.
        self.store_attempt_end(run, id, n, AttemptStatus::Succeeded, None);
    }

    /// Stop an attempt whose run was cancelled, even if the cancel reached it while it was not
    /// listening (between turns or during verification).
    pub(super) fn check_aborted(&self, run: &Run, id: &str, ctl: &mut Control) -> Result<()> {
        // The lead's replies are about this task; the person's messages are for the agent.
        let mut late = vec![];
        // Taken back: one that came late never goes anywhere; the agent read the others.
        let mut taken: Vec<(String, bool)> = vec![];
        while let Ok(cmd) = ctl.rx.try_recv() {
            match cmd {
                Steer::Redirect(m) => late.push(Note::new(m, id)),
                Steer::Message(m) => late.push(Note::new(m, "")),
                Steer::Retract(m) => {
                    let before = late.len();
                    late.retain(|n| n.msg.id != m);
                    taken.push((m, late.len() == before));
                }
                _ => {}
            }
        }
        if let Some(agent) = run.st.lock().unwrap().tasks.iter().find(|t| t.def.id == id).map(|t| t.agent.clone()) {
            for (m, read) in &taken {
                self.retracted(run, &agent, id, 0, Taken { id: m, read: *read, stopped: false });
            }
            for n in &late {
                self.route_message(run, &agent, id, 0, &n.msg.id, Delivery::Next);
            }
        }
        let mut st = run.st.lock().unwrap();
        // Messages sent after the last turn are kept for this agent's next session.
        if let Some(agent) = st.tasks.iter().find(|t| t.def.id == id && !late.is_empty()).map(|t| t.agent.clone()) {
            st.notes.entry(agent).or_default().extend(late);
        }
        if st.cancelled() {
            return Err(Cancelled.into());
        }
        Ok(())
    }

    /// Janus does not run commands of its own to verify a task. The agent verifies each acceptance
    /// criterion in whatever way it judges right and reports it, with the method it used; Janus
    /// checks that every criterion was answered, with evidence, that the method is allowed, and
    /// that none was reported unmet.
    // @project-doc docs/domains/20261031-run_lifecycle.md#verification
    pub(super) fn verify_result(
        &self,
        run: &Run,
        ctx: &Ctx<'_>,
        attempt_id: &str,
        def: &TaskDef,
        result: &mut TaskResult,
        failures: Vec<String>,
    ) -> Result<()> {
        let (id, n) = (ctx.task.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        self.emit(
            run,
            ev(EventKind::VerificationStarted, "janus", format!("核对 {id} 第 {n} 次尝试的结果"))
                .task(id)
                .attempt(n)
                .data(json!({ "attemptId": attempt_id, "accept": def.accept })),
        );
        // The numbers and the weaker evidence that only warrants a reminder, recorded with the
        // verdict so the app and a resumed run do not have to rebuild them differently.
        let summary = Summary::of(&def.accept, &result.checks);
        if !failures.is_empty() {
            let message = failures.join("；");
            self.db.insert_verification(&VerificationRow {
                run_id: &run.id,
                task: id,
                attempt: n,
                attempt_id,
                status: "failed",
                details: &json!({ "attemptId": attempt_id, "failures": failures }),
                created_at: now_ms(),
            })?;
            self.emit(
                run,
                ev(EventKind::VerificationFailed, "janus", format!("{id} 没有通过验收核对：{}", clip(&message, 120)))
                    .task(id)
                    .attempt(n)
                    .data(json!({ "attemptId": attempt_id, "failures": failures, "checks": result.checks, "acceptance": summary })),
            );
            return Err(VerificationFailed(failures).into());
        }
        self.db.insert_verification(&VerificationRow {
            run_id: &run.id,
            task: id,
            attempt: n,
            attempt_id,
            status: "passed",
            details: &json!({ "attemptId": attempt_id, "checks": result.checks }),
            created_at: now_ms(),
        })?;
        self.emit(
            run,
            ev(EventKind::VerificationPassed, "janus", format!("{id} 通过验收核对"))
                .task(id)
                .attempt(n)
                .data(json!({ "attemptId": attempt_id, "checks": result.checks, "acceptance": summary })),
        );
        Ok(())
    }

    /// For a verification: how the files now compare with those the verified task handed its
    /// result in on. Nothing outside Git, or when either state is unknown.
    fn files_note(&self, run: &Run, id: &str) -> String {
        let (target, earlier) = {
            let st = run.st.lock().unwrap();
            let Some(target) = st.tasks.iter().find(|t| t.def.id == id).and_then(|t| t.def.verifies.clone()) else {
                return String::new();
            };
            let earlier = st.tasks.iter().find(|t| t.def.id == target).and_then(|t| t.result.as_ref()?.files.clone());
            (target, earlier)
        };
        let target = target.as_str();
        match (earlier, run.git.then(|| crate::git::FilesState::of(&run.cwd)).flatten()) {
            (Some(earlier), Some(now)) => {
                crate::teamwork::FilesSince::of(&earlier, &now).for_verifier(target, run.lang)
            }
            _ => String::new(),
        }
    }

    /// The failure of the previous attempt, if the previous attempt failed. A task that succeeded
    /// since (and was retried by the person) starts fresh, not from an old error.
    pub(super) fn db_last_error(&self, run_id: &str, task: &str) -> Option<String> {
        let ends = [EventKind::AttemptFailed, EventKind::TaskSucceeded];
        crate::config::logged(self.db.events_of_kinds(run_id, &ends), "reading a task's last error")?
            .into_iter()
            .rev()
            .find(|e| e.task.as_deref() == Some(task))
            .filter(|e| e.kind() == EventKind::AttemptFailed)
            .and_then(|e| e.data?["error"].as_str().map(str::to_owned))
    }

    /// Whether `task` submitted a `task.split_requested` event after `since_seq`.
    pub(super) fn has_split_request_since(&self, run_id: &str, task: &str, since_seq: i64) -> bool {
        let asked = self.db.events_of(run_id, EventKind::TaskSplitRequested, since_seq);
        crate::config::logged(asked, "reading a task's split request")
            .is_some_and(|evts| evts.iter().any(|e| e.task.as_deref() == Some(task)))
    }
}

/// Task `t`'s section of its prompt; for a verification, with what it checks: the verified
/// task's diff, the files it changed, its trace gaps, weak checks and risks, and whether the files
/// are still those it handed in (`files_since`).
fn task_brief(st: &RunState, t: &Task, lang: Lang, files_since: &str) -> String {
    let v_task = t.def.verifies.as_deref().and_then(|v| st.tasks.iter().find(|x| x.def.id == v));
    match v_task {
        Some(vt) => {
            let diff_path = vt.outputs.iter().rev().find(|a| a.kind == OutputKind::GitDiff).map(|a| a.path.as_str());
            let edited_files: Vec<String> = st.traces.files(&vt.def.id).into_iter().collect();
            let vr = vt.result.as_ref();
            let weak_checks = vr.map(|r| Summary::of_in(&vt.def.accept, &r.checks, lang).reminders).unwrap_or_default();
            let risks = vr.map(|r| r.risks.as_slice()).unwrap_or(&[]);
            let vc = crate::teamwork::VerifiedContext {
                def: &vt.def,
                diff_path,
                edited_files: &edited_files,
                trace_gaps: &vt.trace_gaps,
                weak_checks: &weak_checks,
                risks,
                files_since,
            };
            crate::teamwork::task_section(&t.def, Some(&vc), lang)
        }
        None => crate::teamwork::task_section(&t.def, None, lang),
    }
}

/// What upstream task `u` hands the task that uses its result: a line for the prompt and the
/// handoff record. A verification whose findings the lead's retry hands over is described the
/// same way.
fn upstream_entry(st: &RunState, u: &Task, lang: Lang) -> (String, Value) {
    let r = u.result.clone().unwrap_or_default();
    let files: Vec<String> = u.outputs.iter().map(|a| a.path.clone()).collect();
    let names: Vec<&str> = u.outputs.iter().map(|a| a.name.as_str()).collect();
    let amended = if u.amendments.is_empty() {
        String::new()
    } else {
        let amendments = u.amendments.join(lang.pick("；", "; "));
        tr!(
            lang,
            "\n  负责人修订了这个结论，以修订为准：{amendments}",
            "\n  The lead amended this result; the amendment holds: {amendments}"
        )
    };
    let handoff_note =
        r.handoff.as_deref().map(|h| tr!(lang, "\n  交接说明：{h}", "\n  Handoff: {h}")).unwrap_or_default();
    let risk_note = if r.risks.is_empty() {
        String::new()
    } else {
        let risks =
            r.risks.iter().take(5).map(|x| clip(x, INLINE_ITEM)).collect::<Vec<_>>().join(lang.pick("；", "; "));
        tr!(lang, "\n  上游风险：{risks}", "\n  Upstream risks: {risks}")
    };
    // Where to look, not only what it said: the files it changed, and which of them
    // others changed after it finished.
    let edited: Vec<String> = st.traces.files(&u.def.id).into_iter().collect();
    let stale = u.last_success_seq.map(|s| st.traces.edited_after(&u.def.id, s)).unwrap_or_default();
    let traces = format!(
        "{}{}",
        if edited.is_empty() {
            String::new()
        } else {
            let files = edited.join(lang.pick("、", ", "));
            tr!(
                lang,
                "\n  改过的文件：{files}（以工作目录里的现状为准）",
                "\n  Files it changed: {files} (what is in the working directory now holds)"
            )
        },
        if stale.is_empty() { String::new() } else { format!("\n  {}", crate::traces::stale_note(&stale, lang)) }
    );
    let verdict = u.last_verdict();
    let review = verdict
        .map(|v| {
            let mut note = match lang {
                Lang::Zh => format!("\n  独立验证判定：{}（{}）", v.label(), v.as_str()),
                Lang::En => format!("\n  Independent verification verdict: {}", v.as_str()),
            };
            for c in r.checks.iter().filter(|c| !c.passed) {
                let method = c.method_label(lang);
                let (criterion, evidence) = (clip(&c.criterion, INLINE_ITEM), clip(&c.evidence, INLINE_SUMMARY));
                note.push_str(&tr!(
                    lang,
                    "\n  未通过：[{method}] {criterion}：{evidence}",
                    "\n  Not met: [{method}] {criterion}: {evidence}"
                ));
            }
            note
        })
        .unwrap_or_default();
    let (uid, title, agent, status) = (&u.def.id, &u.def.title, &u.agent, u.status());
    let summary = clip(&r.summary, INLINE_SUMMARY);
    let outputs = if files.is_empty() { lang.pick("无", "none").into() } else { files.join(lang.pick("，", ", ")) };
    let line = tr!(
        lang,
        "- {uid} {title}（{agent}，状态 {status}）：{summary}{review}{handoff_note}{risk_note}{amended}{traces}\n  输出：{outputs}",
        "- {uid} {title} ({agent}, status {status}): {summary}{review}{handoff_note}{risk_note}{amended}{traces}\n  Outputs: {outputs}"
    );
    let mut handoff = json!({
        "from": u.def.id, "fromAgent": u.agent, "status": u.status(), "summary": r.summary,
        "handoff": r.handoff, "outputs": names, "risks": r.risks.len(), "riskItems": r.risks,
        "amendments": u.amendments, "files": edited,
        "stale": stale.iter().map(|(p, by)| json!({ "path": p, "by": by.label(Lang::Zh) })).collect::<Vec<_>>()
    });
    if let Some(v) = verdict {
        handoff["verdict"] = json!(v.as_str());
        handoff["checks"] = json!(r.checks);
    }
    (line, handoff)
}

/// The first prompt of attempt `n` of `id`. Back in a session a restart or a failure broke off, it
/// says so and asks to carry on; back in the task's own session, it holds only what is new; in
/// another task's session it is the new task, saying whose session it is; else the whole task
/// prompt. `notes` are the messages kept for the agent since its last session.
fn first_prompt(
    run: &Run,
    id: &str,
    n: i64,
    brief: &Brief,
    resumed: Option<&BrokeOff>,
    followup_from: Option<&str>,
    notes: &str,
) -> String {
    let lang = run.lang;
    let Brief { def, team_note, upstream, peers, last_error, reopen, review, .. } = brief;
    if let Some(broke) = resumed {
        let why = match broke {
            BrokeOff::Restart => lang
                .pick("Janus 重启过，这个会话已经恢复。", "Janus restarted, and this session was restored. ")
                .to_string(),
            BrokeOff::Failure(err) => {
                let err = clip(err, 300);
                tr!(
                    lang,
                    "上一次尝试因为「{err}」中断，这个会话已经恢复，之前做过和读过的都还在。",
                    "The last attempt broke off ({err}); this session was restored, and what you did and read before is still here. "
                )
            }
        };
        return tr!(
            lang,
            "{why}请从中断的地方继续完成原来的子任务，不要重做已经完成的部分。{notes}",
            "{why}Carry on with your subtask from where it stopped; do not redo finished parts.{notes}"
        );
    }
    match (followup_from, reopen) {
        // Back in its own session, the agent has the task and what it did: only what is new goes in.
        (Some(from), Some(reopen)) if from == id => {
            continued_prompt(def, n, reopen, review.as_ref(), last_error.as_deref(), notes, lang)
        }
        (Some(from), _) => {
            let task = task_prompt(run, def, team_note, upstream, peers, last_error.as_deref());
            tr!(
                lang,
                "你在子任务 {from} 的原会话中继续工作，之前的上下文和读过的文件都还在。请按下面新的子任务要求和验收标准执行。\n\n{task}{notes}",
                "You go on working in the session of subtask {from}; its context and the files you read are still here. Do the new subtask below to its acceptance criteria.\n\n{task}{notes}"
            )
        }
        (None, _) => format!(
            "{}{}{notes}",
            task_prompt(run, def, team_note, upstream, peers, last_error.as_deref()),
            reopen.as_ref().map(|r| reopen_section(r, review.as_ref(), lang)).unwrap_or_default(),
        ),
    }
}
