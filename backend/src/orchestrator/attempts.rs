//! One attempt of a task: its session, its result check, the changes it made and its artifacts.

use super::hand_in::Handed;
use super::messages::Taken;
use super::*;
use crate::lang::{Lang, tr};

/// A session whose context is fuller than this is not continued: a follow-up task, a retry into
/// the task's own session or a re-verification opens a new one instead.
pub(super) const CONTINUE_CONTEXT_LIMIT: f64 = 0.75;

wire_enum! {
    /// Why an attempt asked to continue an earlier session opened a new one
    /// (`attempt.started` `data.continuation.fallback`).
    pub(super) enum Fallback {
        /// The session's context is over `CONTINUE_CONTEXT_LIMIT`.
        ContextOverLimit = "context_over_75pct",
        /// The agent does not declare `loadSession`.
        Unsupported = "unsupported",
        /// `session/load` returned an error.
        LoadFailed = "load_failed",
        /// The task to continue never opened a session (for example cancelled before it started).
        NoSession = "no_session",
    }
}

/// How an attempt asked to continue an earlier session started (`attempt.started`
/// `data.continuation`): which task's session, whether it was loaded, and if not why.
#[derive(Serialize)]
struct Continuation {
    from: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    session: Option<String>,
    loaded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    fallback: Option<Fallback>,
}

impl Continuation {
    fn loaded(from: &str, session: &str) -> Continuation {
        Continuation { from: from.into(), session: Some(session.into()), loaded: true, fallback: None }
    }

    fn new_session(from: &str, session: Option<&str>, why: Fallback) -> Continuation {
        Continuation { from: from.into(), session: session.map(str::to_owned), loaded: false, fallback: Some(why) }
    }
}

impl Fallback {
    /// The reason in the lead's words, on the board.
    pub(super) fn reason(self, lang: Lang) -> &'static str {
        match self {
            Fallback::ContextOverLimit => lang.pick("上下文已经超过 75%", "its context is over 75%"),
            Fallback::Unsupported => lang.pick("这个 Agent 不支持加载会话", "this agent cannot load sessions"),
            Fallback::LoadFailed => lang.pick("加载失败", "loading failed"),
            Fallback::NoSession => lang.pick("它从来没开过会话", "it never opened a session"),
        }
    }
}

/// Why an attempt tries `session/load` instead of opening a fresh ACP session.
enum SessionResume {
    /// Going back into the session a restart or a failure broke off.
    BrokeOff(Reload),
    /// Continuing a finished upstream task's session (`continues`), the task's own last session
    /// (a retry with `session: "continue"`, or a verification checking reworked work).
    Followup { from: String, session: String },
    /// A continuation was asked for, but the task it names never opened a session (for example
    /// one cancelled before it started): a new session, with the reason on record.
    Missing { from: String },
}

/// The session an attempt opened (`App::attempt_session`).
struct Opened {
    session: Value,
    /// What broke off the session it went back into, when it did.
    resumed: Option<BrokeOff>,
    /// The task whose session it continues, when that session loaded.
    followup_from: Option<String>,
    /// How a continuation asked for went: loaded, or a new session and why.
    continuation: Option<Continuation>,
}

impl App {
    pub(super) async fn run_attempt(self: &Arc<Self>, run: &Arc<Run>, id: &str, n: i64, attempt_id: &str) {
        let result = self.attempt(run, id, n, attempt_id).await;
        if let Err(err) = result {
            let msg = format!("{err:#}");
            let verification = err.downcast_ref::<VerificationFailed>().is_some();
            // An attempt that will be tried again waits a moment first, still holding its task: a
            // cancel or retry by the lead meanwhile is seen below as usual (AT-10).
            let retrying = !verification && {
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
            enum Next {
                Late,
                Cancelled,
                Retry,
                Failed,
            }
            let (next, max_attempts) = {
                let mut st = run.st.lock().unwrap();
                let cancelled = st.cancelled();
                match Run::task_mut(&mut st, id).filter(|t| t.on_attempt(attempt_id)) {
                    None => (Next::Late, 0),
                    Some(t) => {
                        let next = if cancelled {
                            Next::Cancelled
                        } else if !verification && t.attempts - t.retry_base < t.def.max_attempts {
                            Next::Retry
                        } else {
                            Next::Failed
                        };
                        match next {
                            Next::Cancelled if t.status() == TaskStatus::Running => t.set_phase(TaskPhase::Cancelled),
                            Next::Retry => t.set_phase(TaskPhase::Pending),
                            Next::Failed => t.set_phase(TaskPhase::Failed),
                            _ => {}
                        }
                        let max_attempts = t.def.max_attempts;
                        // The next attempt goes back into the session this one broke off from: what
                        // the agent read and did is still there, so it picks up instead of starting
                        // over. A task that never opened a session starts a new one.
                        if matches!(next, Next::Retry)
                            && let Some(session) = self.last_task_session(&run.id, id)
                        {
                            st.resume_session
                                .insert(id.to_string(), Reload { session, broke: BrokeOff::Failure(msg.clone()) });
                        }
                        (next, max_attempts)
                    }
                }
            };
            if matches!(next, Next::Late) {
                // The lead cancelled or retried the task while this attempt was ending.
                crate::config::logged(
                    self.db.update_attempt(
                        &run.id,
                        id,
                        n,
                        AttemptStatus::Cancelled,
                        AttemptUpdate { error: Some(&msg), ended: Some(now_ms()), ..Default::default() },
                    ),
                    "storing how an attempt ended",
                );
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
            let cancelled = matches!(next, Next::Cancelled);
            crate::config::logged(
                self.db.update_attempt(
                    &run.id,
                    id,
                    n,
                    if cancelled { AttemptStatus::Cancelled } else { AttemptStatus::Failed },
                    AttemptUpdate { error: Some(&msg), ended: Some(now_ms()), ..Default::default() },
                ),
                "storing how an attempt ended",
            );
            if !cancelled {
                self.emit(
                    run,
                    ev(EventKind::AttemptFailed, "janus", format!("{id} 第 {n} 次尝试失败"))
                        .task(id)
                        .attempt(n)
                        .data(json!({ "error": msg })),
                );
                if matches!(next, Next::Retry) {
                    self.emit(
                        run,
                        ev(
                            EventKind::TaskRetryScheduled,
                            "janus",
                            format!("按重试策略为 {id} 创建第 {} 次尝试", n + 1),
                        )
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
                            if verification { format!("{id} 验证没有通过，交给负责人决定") } else { format!("{id} 已用完尝试次数，交给负责人处理") },
                        )
                        .task(id)
                        .data(json!({ "error": msg, "maxAttempts": max_attempts, "reason": if verification { "verification" } else { "attempts" } })),
                    );
                }
            }
        }
        run.wake.notify_one();
    }

    pub(super) async fn attempt(self: &Arc<Self>, run: &Arc<Run>, id: &str, n: i64, attempt_id: &str) -> Result<()> {
        // A verification hears whether the files are still those the task it checks handed in.
        let files_since = self.files_note(run, id);
        let (def, agent, upstream, handoffs, last_error, team_note, reopen, review) = {
            let mut st = run.st.lock().unwrap();
            // How this attempt was asked to start, once: a later automatic retry starts afresh.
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
                        own: previous_verdict(&t.def, t.result.as_ref(), run.lang),
                        target: describe(vt).0,
                        diffs: vt
                            .artifacts
                            .iter()
                            .rev()
                            .filter(|a| a.kind == ArtifactKind::GitDiff)
                            .map(|a| a.path.clone())
                            .take(2)
                            .collect(),
                    })
                }
                None => None,
            };
            (
                t.def.clone(),
                t.agent.clone(),
                upstream,
                handoffs,
                self.db_last_error(&run.id, id),
                team_note,
                reopen,
                review,
            )
        };
        let peers: Vec<String> = {
            let st = run.st.lock().unwrap();
            st.tasks
                .iter()
                .filter(|t| t.status() == TaskStatus::Running && t.def.id != id)
                .map(|t| {
                    format!(
                        "- {}「{}」· {}",
                        t.def.id,
                        t.def.title,
                        run.member(&t.agent).map(|m| m.name.as_str()).unwrap_or(&t.agent)
                    )
                })
                .collect()
        };
        let member = run.member(&agent).context("member missing")?.clone();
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
        self.db.start_attempt(&run.id, id, n, &agent, &spec.id, started_ms)?;

        let workspace = run.cwd.clone();
        let log = self.dirs(run).log(&format!("{id}-a{n}.log"));
        let owner = Owner { session: SessionKey::task(id), attempt: n };
        let (conn, mut rx, mut ctl) = self.open_session(run, &owner, &agent, &spec, &log, "Agent ").await?;
        let outcome = async {
        // A task interrupted by a restart reopens its old session; a follow-up task (`continues`),
        // a retry the lead sent back into its own session (`session: "continue"`) and a
        // verification checking reworked work load the earlier session when context headroom allows.
        let resume = {
            let mut st = run.st.lock().unwrap();
            if let Some(reload) = st.resume_session.remove(id) {
                Some(SessionResume::BrokeOff(reload))
            } else {
                drop(st);
                let follow = |from: &str| match self.last_task_session(&run.id, from) {
                    Some(session) => SessionResume::Followup { from: from.to_string(), session },
                    None => SessionResume::Missing { from: from.to_string() },
                };
                if reopen.as_ref().is_some_and(Reopen::continues_own_session) {
                    Some(follow(id))
                } else if n == 1 {
                    def.continues.as_deref().map(follow)
                } else {
                    None
                }
            }
        };
        let opened = tokio::time::timeout(STARTUP_TIMEOUT, async {
            if !member.runtime.takes_http_mcp(&conn.capabilities) {
                bail!("{agent} 的 Agent 不支持 HTTP MCP，没法用 janus.submit 交结果");
            }
            let opening = opening();
            let Opened { session, resumed, followup_from, continuation } =
                self.attempt_session(run, id, &conn, &mut rx, &opening, resume).await?;
            let mut applied = configure_session(&conn, &session, &member).await?;
            applied["resources"] = json!(opening.resources);
            Ok::<_, anyhow::Error>((session, applied, resumed, followup_from, continuation))
        })
        .await
        .map_err(|_| anyhow!("打开 ACP 会话超过 {} 分钟没有完成", STARTUP_TIMEOUT.as_secs() / 60))??;
        let (session, applied, resumed, followup_from, continuation) = opened;
        let sid = session["sessionId"].as_str().unwrap_or_default().to_string();
        let lang = run.lang;
        let prompt = if let Some(broke) = &resumed {
            let why = match broke {
                BrokeOff::Restart => {
                    lang.pick("Janus 重启过，这个会话已经恢复。", "Janus restarted, and this session was restored. ").to_string()
                }
                BrokeOff::Failure(err) => {
                    let err = clip(err, 300);
                    tr!(
                        lang,
                        "上一次尝试因为「{err}」中断，这个会话已经恢复，之前做过和读过的都还在。",
                        "The last attempt broke off ({err}); this session was restored, and what you did and read before is still here. "
                    )
                }
            };
            let notes = self.take_notes(run, &agent, Some(id));
            tr!(
                lang,
                "{why}请从中断的地方继续完成原来的子任务，不要重做已经完成的部分。{notes}",
                "{why}Carry on with your subtask from where it stopped; do not redo finished parts.{notes}"
            )
        } else {
            let notes = self.take_notes(run, &agent, Some(id));
            match (&followup_from, &reopen) {
                // Back in its own session, the agent has the task and what it did: only what is
                // new goes in.
                (Some(from), Some(reopen)) if from == id => {
                    continued_prompt(&def, n, reopen, review.as_ref(), last_error.as_deref(), &notes, run.lang)
                }
                (Some(from), _) => {
                    let task = task_prompt(run, &def, &team_note, &upstream, &peers, last_error.as_deref());
                    tr!(
                        lang,
                        "你在子任务 {from} 的原会话中继续工作，之前的上下文和读过的文件都还在。请按下面新的子任务要求和验收标准执行。\n\n{task}{notes}",
                        "You go on working in the session of subtask {from}; its context and the files you read are still here. Do the new subtask below to its acceptance criteria.\n\n{task}{notes}"
                    )
                }
                (None, _) => format!(
                    "{}{}{notes}",
                    task_prompt(run, &def, &team_note, &upstream, &peers, last_error.as_deref()),
                    reopen.as_ref().map(|r| reopen_section(r, review.as_ref(), run.lang)).unwrap_or_default(),
                ),
            }
        };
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
        if let Some(r) = &reopen {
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
                .to(&agent)
                .data(started_data),
        );
        // What each upstream task handed to this session: the fact behind "who used whose result".
        if resumed.is_none() {
            for h in handoffs {
                let from = h["from"].as_str().unwrap_or_default().to_string();
                let actor = h["fromAgent"].as_str().unwrap_or("janus").to_string();
                self.emit(
                    run,
                    ev(EventKind::ContextHandoff, &actor, format!("{from} 的结果交给 {id}"))
                        .task(id)
                        .attempt(n)
                        .to(&agent)
                        .data(h),
                );
            }
        }

        let ctx = Ctx { agent: &agent, task: Some(id), attempt: Some(n), goal: false };
        self.show(run, (EventKind::SessionControls, "会话选项".into(), crate::acp_view::controls(&session, &applied)), &ctx);
        // A loaded session is the same member's, so its system layer is the same as when it opened:
        // nothing new went in, so nothing new is recorded.
        if resumed.is_none() && followup_from.is_none() {
            self.record_system(run, &ctx, &sid, &channel, SystemPart::Collaboration, &rules);
            self.record_system(run, &ctx, &sid, &channel, SystemPart::Instructions, &standing);
        }
        self.watch_session(run, &owner.session, n);
        let mut next = Some(prompt);
        let mut text = String::new();
        let mut round = 0;
        let mut asked = 0;
        let mut total_pauses = 0;
        let mut last_question_seq = 0i64;
        // A turn that ends without handing anything in is reminded once.
        let mut reminded = false;
        let result = {
            let mut result = loop {
                if let Some(p) = next.take() {
                    text = self
                        .stream_prompt(
                            run,
                            &mut PromptSession { conn: &conn, rx: &mut rx, sid: &sid },
                            &p,
                            &ctx,
                            Some(&mut ctl),
                        )
                        .await?;
                    let suffix = if round == 0 { String::new() } else { format!("-r{round}") };
                    round += 1;
                    // A turn stopped before it said anything (an interrupt) leaves no report.
                    if !text.trim().is_empty() {
                        self.save_artifact(
                            run,
                            NewArtifact {
                                task: Some(id),
                                attempt: n,
                                agent: &agent,
                                name: &format!("{id}-a{n}-report{suffix}.md"),
                                kind: ArtifactKind::Report,
                                bytes: text.as_bytes(),
                                desc: "Agent 这一轮的最终回复",
                            },
                        )?;
                    }
                }
                if ctl.finishing() {
                    let handed = match self.take_handed(run, id, attempt_id) {
                        Some(Handed::Result { result, .. }) => Some(result),
                        _ => None,
                    };
                    break finished_by_user(&text, handed);
                }
                // Under takeover the agent waits for the person; queued messages wait with it.
                if !ctl.held_by_person() && ctl.has_queued() {
                    let batch = self.take_queued(run, &mut ctl, &ctx, |k| format!("把排队的 {k} 条消息作为新一轮发给 {agent}"));
                    next = Some(batch.into_text());
                    continue;
                }
                if ctl.held_by_person() {
                    let session = PromptSession { conn: &conn, rx: &mut rx, sid: &sid };
                    next = self.wait_for_person(run, &session, &mut ctl, &ctx, release_prompt(run.lang)).await?;
                    continue;
                }
                // What the session handed in with its tools this turn: the result, a question for
                // the lead, or nothing yet (reminded once).
                let q = match self.take_handed(run, id, attempt_id) {
                    Some(Handed::Result { result, .. }) => break result,
                    Some(Handed::Question { question, .. }) => question,
                    None if !reminded => {
                        reminded = true;
                        let prompt = lang
                            .pick(
                                "这一轮结束了，但你还没有交结果。做完了就用 janus.submit 交结果；需要负责人决定就用 janus.ask 提问。然后结束这一轮。",
                                "Your turn ended, but you have not handed in a result. If you are done, hand it in with janus.submit; if you need the lead's decision, ask with janus.ask. Then end your turn.",
                            )
                            .to_string();
                        self.record_session_prompt(run, &ctx, &sid, PromptChannel::Fix, &prompt);
                        next = Some(prompt);
                        continue;
                    }
                    None => bail!("{agent} 没有用 janus.submit 交结果"),
                };
                total_pauses += 1;
                if !self.has_split_request_since(&run.id, id, last_question_seq) {
                    asked += 1;
                }
                if asked > 4 || total_pauses > 8 {
                    bail!("连续 4 轮仍在提问，没有完成子任务");
                }
                let key = format!("q-{id}-{n}-{round}");
                let answer = self.wait_for(run, &key, owner.clone(), Ask::Question)?;
                last_question_seq = self.emit(
                    run,
                    ev(EventKind::QuestionAsked, &agent, clip(&q.text, 60)).task(id).attempt(n).to("lead").data(json!({
                        "key": key, "question": q.text, "options": q.options, "recommend": q.recommend, "blocking": true
                    })),
                );
                // The lead answers questions on the board (it reads them with `wait` or has them
                // pushed); while it is not there, they go to the person.
                if !run.st.lock().unwrap().lead.on_duty() {
                    self.escalate_open_questions(run);
                }
                // The question card and the session both reach the same agent; whichever you use first wins.
                let _held = run.held(&owner.session, n);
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
                            next = Some(tr!(
                                lang,
                                "你的问题已得到回答：{answer}{note}\n请据此继续完成子任务。",
                                "Your question has been answered: {answer}{note}\nGo on with the subtask accordingly."
                            ));
                            break;
                        }
                        cmd = ctl.rx.recv() => {
                            // Taking back a message the agent already read leaves the question open.
                            if let Some(Steer::Retract(m)) = &cmd {
                                self.retract_between_turns(run, &mut ctl, &ctx, m);
                                continue;
                            }
                            run.st.lock().unwrap().pending.remove(&key);
                            let reply = match cmd {
                                None => return Err(Cancelled.into()),
                                Some(Steer::Message(m) | Steer::Redirect(m)) => {
                                    self.route_message(run, &agent, id, n, &m.id, Delivery::Prompt);
                                    next = Some(m.text.clone());
                                    m.text
                                }
                                Some(Steer::Finish) => {
                                    ctl.set_hold(run, Hold::Finish);
                                    self.record_finish(run, &ctx);
                                    "（直接以当前结果完成）".into()
                                }
                                Some(_) => {
                                    ctl.set_hold(run, Hold::Person);
                                    self.emit(run, ev(EventKind::ControlTaken, "user", format!("接管 {} 的会话", run.member(&agent).map(|m| m.name.as_str()).unwrap_or(&agent))).task(id).attempt(n).to(&agent));
                                    "（转为人工接管，在会话中继续）".into()
                                }
                            };
                            self.emit(run, ev(EventKind::QuestionAnswered, "user", format!("在会话中回答：{}", clip(&reply, 40))).task(id).to(&agent).data(json!({ "key": key, "answer": reply, "via": "session" })));
                            break;
                        }
                    }
                }
            };
            // An abort that arrived between turns (or a cancel) must not end up as a success.
            self.check_aborted(run, id, &mut ctl)?;
            if result.evidence.is_empty() {
                result.evidence.push(format!("最终回复：{id}-a{n}-report.md"));
            }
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
                ev(
                    EventKind::ResultSubmitted,
                    &agent,
                    format!("提交结构化结果：{}", clip(&result.summary, 60)),
                )
                .task(id)
                .attempt(n)
                .data(submitted_data),
            );
            // A result is taken only in good form; one still short of a criterion it reported unmet
            // was offered a second hand-in as it came in, so now it goes to the lead.
            self.verify_result(run, id, n, attempt_id, &def, &mut result).await?;
            result
        };
        Ok::<_, anyhow::Error>((result, sid))
        }
        .await;
        // The agent stops before its changes are recorded, so nothing moves under the record.
        self.close_session(run, &owner, Some(&conn), &format!("{id} 的这次尝试已经结束，撤回待处理的请求")).await;
        let (result, sid) = outcome?;
        self.check_aborted(run, id, &mut ctl)?;
        self.record_changes(run, id, n, &agent, &workspace)?;
        // The result against what the task left in the workspace: the lead sees where they differ.
        let gaps = {
            let changed = run.git.then(|| {
                crate::traces::changed_files(
                    &crate::git::output(&workspace, &["diff-index", "--name-only", "HEAD"]),
                    &crate::git::output(&workspace, &["ls-files", "--others", "--exclude-standard"]),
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
                    t.set_phase(TaskPhase::Succeeded);
                    t.result = Some(result.clone());
                    t.trace_gaps = gaps.clone();
                    true
                }
                None => false,
            }
        };
        if !current {
            crate::config::logged(
                self.db.update_attempt(
                    &run.id,
                    id,
                    n,
                    AttemptStatus::Cancelled,
                    AttemptUpdate { ended: Some(now_ms()), ..Default::default() },
                ),
                "storing how an attempt ended",
            );
            self.emit(
                run,
                ev(EventKind::AttemptLateResult, "janus", format!("忽略已过期 Attempt {attempt_id} 的成功结果"))
                    .task(id)
                    .attempt(n),
            );
            return Ok(());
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
        if def.verifies.is_some() {
            let vd = crate::evidence::effective_verdict(result.verdict, def.accept.len(), &result.checks);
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
            t.last_success_seq = Some(seq);
        }
        self.recheck_verifications(run, id, n, seq);
        // The event above is the fact; a failed bookkeeping write must not turn it into a retry.
        if let Err(err) = self.db.update_attempt(
            &run.id,
            id,
            n,
            AttemptStatus::Succeeded,
            AttemptUpdate { ended: Some(now_ms()), ..Default::default() },
        ) {
            crate::config::log(format!("failed to record attempt {id}#{n}: {err:#}"));
        }
        Ok(())
    }

    /// The session attempt `id` works in: back in the one a restart or a failure broke off, or in
    /// the one a follow-up continues, when the agent can load it and it has room left; else a new
    /// one, with the reason a continuation fell back on record.
    async fn attempt_session(
        &self,
        run: &Run,
        id: &str,
        conn: &AcpConn,
        rx: &mut mpsc::UnboundedReceiver<Incoming>,
        opening: &Opening,
        resume: Option<SessionResume>,
    ) -> Result<Opened> {
        let workspace = run.cwd.as_path();
        let mut resumed: Option<BrokeOff> = None;
        let mut followup_from: Option<String> = None;
        let mut continuation: Option<Continuation> = None;
        let session = match resume {
            // A session a failure broke off is only worth going back to with room left in it;
            // one a restart broke off was working fine and goes on whatever its size.
            Some(SessionResume::BrokeOff(Reload { session: old, broke }))
                if matches!(broke, BrokeOff::Failure(_)) && self.session_too_full(run, &old).is_some() =>
            {
                continuation = Some(Continuation::new_session(id, Some(&old), Fallback::ContextOverLimit));
                new_session(conn, rx, workspace, opening).await?
            }
            Some(SessionResume::BrokeOff(Reload { session: old, broke }))
                if conn.capabilities["loadSession"] == true =>
            {
                // The reload replays history as updates; it is already in the event log.
                match load_session(conn, rx, opening.load_params(&old, workspace), &old).await {
                    Ok(r) => {
                        resumed = Some(broke);
                        r
                    }
                    Err(_) => new_session(conn, rx, workspace, opening).await?,
                }
            }
            Some(SessionResume::Followup { from, session: old }) => {
                let unloaded = if self.session_too_full(run, &old).is_some() {
                    Some(Fallback::ContextOverLimit)
                } else if conn.capabilities["loadSession"] != true {
                    Some(Fallback::Unsupported)
                } else {
                    None
                };
                match unloaded {
                    Some(why) => {
                        continuation = Some(Continuation::new_session(&from, Some(&old), why));
                        new_session(conn, rx, workspace, opening).await?
                    }
                    None => match load_session(conn, rx, opening.load_params(&old, workspace), &old).await {
                        Ok(r) => {
                            followup_from = Some(from.clone());
                            continuation = Some(Continuation::loaded(&from, &old));
                            r
                        }
                        Err(_) => {
                            continuation = Some(Continuation::new_session(&from, Some(&old), Fallback::LoadFailed));
                            new_session(conn, rx, workspace, opening).await?
                        }
                    },
                }
            }
            Some(SessionResume::Missing { from }) => {
                continuation = Some(Continuation::new_session(&from, None, Fallback::NoSession));
                new_session(conn, rx, workspace, opening).await?
            }
            _ => new_session(conn, rx, workspace, opening).await?,
        };
        Ok(Opened { session, resumed, followup_from, continuation })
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
    pub(super) async fn verify_result(
        &self,
        run: &Run,
        id: &str,
        n: i64,
        attempt_id: &str,
        def: &TaskDef,
        result: &mut TaskResult,
    ) -> Result<()> {
        self.emit(
            run,
            ev(EventKind::VerificationStarted, "janus", format!("核对 {id} 第 {n} 次尝试的结果"))
                .task(id)
                .attempt(n)
                .data(json!({ "attemptId": attempt_id, "accept": def.accept })),
        );
        let failures = crate::evidence::gaps_for(
            &def.accept,
            &result.summary,
            &result.checks,
            def.verifies.is_some(),
            result.verdict,
            result.verdict_error.as_deref(),
            run.lang,
        );
        // The numbers and the weaker evidence that only warrants a reminder, recorded with the
        // verdict so the app and a resumed run do not have to rebuild them differently.
        let summary = Summary::of(&def.accept, &result.checks);
        if !failures.is_empty() {
            let message = failures.join("；");
            run.st
                .lock()
                .unwrap()
                .last_verification
                .insert(id.to_string(), failures.iter().map(|f| format!("- {f}")).collect::<Vec<_>>().join("\n"));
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
            return Err(VerificationFailed(message).into());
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

    /// Last non-empty ACP `sessionId` opened for `task` in this run.
    pub(super) fn last_task_session(&self, run_id: &str, task: &str) -> Option<String> {
        crate::config::logged(self.db.events_of(run_id, EventKind::AttemptStarted, 0), "reading a task's last session")?
            .into_iter()
            .rev()
            .filter(|e| e.task.as_deref() == Some(task))
            .find_map(|e| e.data?["session"].as_str().filter(|s| !s.is_empty()).map(str::to_owned))
    }

    /// Latest `used / size` context ratio reported for ACP session `sid` in the run, if any.
    pub(super) fn session_context_ratio(&self, run: &Run, sid: &str) -> Option<f64> {
        self.usage(run).sessions_of(sid).rev().find_map(|s| s.context.ratio())
    }

    /// The context ratio of session `sid` when it is too full to continue in (over
    /// `CONTINUE_CONTEXT_LIMIT`): a follow-up there would start with little room left.
    pub(super) fn session_too_full(&self, run: &Run, sid: &str) -> Option<f64> {
        self.session_context_ratio(run, sid).filter(|r| *r > CONTINUE_CONTEXT_LIMIT)
    }

    /// Whether `task` submitted a `task.split_requested` event after `since_seq`.
    pub(super) fn has_split_request_since(&self, run_id: &str, task: &str, since_seq: i64) -> bool {
        let asked = self.db.events_of(run_id, EventKind::TaskSplitRequested, since_seq);
        crate::config::logged(asked, "reading a task's split request")
            .is_some_and(|evts| evts.iter().any(|e| e.task.as_deref() == Some(task)))
    }

    /// Working in place there is nothing to commit. In a Git directory, keep what the working
    /// tree now differs from HEAD by whenever a task leaves it different, as that task's diff.
    /// Tasks running side by side share the directory, so the diff can include their changes too.
    /// Keep what the attempt changed as a diff artifact. Tasks share the working tree, so the diff
    /// is limited to the files the task owns and edited (`traces::scope`); only without a record
    /// of either does it cover the whole tree, and then nothing is saved when the tree is as the
    /// last task left it.
    // @project-doc docs/domains/20261031-goal_mode.md#traces
    pub(super) fn record_changes(&self, run: &Run, id: &str, n: i64, agent: &str, workspace: &Path) -> Result<()> {
        if !run.git {
            return Ok(());
        }
        let scope = {
            let st = run.st.lock().unwrap();
            let t = st.tasks.iter().find(|t| t.def.id == id).context("task missing")?;
            crate::traces::scope(&t.def, &st.traces.files(id))
        };
        let whole = working_diff(workspace, "HEAD", &[]);
        let unchanged = std::mem::replace(&mut run.st.lock().unwrap().last_diff, whole.clone()) == whole;
        let diff = if scope.is_empty() { whole } else { working_diff(workspace, "HEAD", &scope) };
        if diff.trim().is_empty() || (scope.is_empty() && unchanged) {
            return Ok(());
        }
        let stat = crate::git::scoped_output(workspace, &["diff-index", "--shortstat", "HEAD"], &scope);
        let new_files = crate::git::scoped_output(workspace, &["ls-files", "--others", "--exclude-standard"], &scope)
            .lines()
            .count();
        let desc = [
            Some(crate::traces::diff_summary(&stat, new_files)).filter(|s| !s.is_empty()),
            Some(if scope.is_empty() {
                "工作目录相对 HEAD 的全部改动（没有它改了哪些文件的记录，可能含其他子任务的改动），未提交".to_string()
            } else {
                format!("{id} 负责和改过的文件相对 HEAD 的改动，未提交")
            }),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        self.save_artifact(
            run,
            NewArtifact {
                task: Some(id),
                attempt: n,
                agent,
                name: &format!("{id}-a{n}.diff"),
                kind: ArtifactKind::GitDiff,
                bytes: diff.as_bytes(),
                desc: &desc,
            },
        )?;
        Ok(())
    }

    /// What the run changed that is not back on its source yet (`run_changes_from`: since its
    /// start or its last merge-back, without the branch's own commits the worktree took in): the
    /// lead's own edits, every task's, and commits made in the run, which is what the next delivery
    /// brings back. A task's diff only covers that task, so a lead that did the work itself left none.
    /// Saved as a `run_diff` artifact after each of the lead's turns when it differs from the last
    /// one; once everything is back, the delivery lists none.
    // @project-doc docs/domains/20261031-goal_mode.md#traces
    pub(super) fn record_run_changes(&self, run: &Run) -> Result<()> {
        if !run.kind.delivers() || !run.git || run.base_ref.is_empty() {
            return Ok(());
        }
        // What the delivery brings: since the last merge-back, without the branch's own commits.
        let from = self.run_changes_from(run);
        let diff = working_diff(&run.cwd, &from, &[]);
        let hash = crate::util::hex(&Sha256::digest(diff.as_bytes()));
        let name = format!("run-{}.diff", &hash[..12]);
        // After a restart nothing is remembered: the same diff saved before is already there.
        let saved = match &run.st.lock().unwrap().run_diff {
            Some((last, _)) => *last == hash,
            None => self.dirs(run).changes().join(&name).exists(),
        };
        if diff.trim().is_empty() {
            run.st.lock().unwrap().run_diff = None;
            return Ok(());
        }
        if saved {
            return Ok(());
        }
        let stat = crate::git::output(&run.cwd, &["diff-index", "--shortstat", &from]);
        let new_files = crate::git::output(&run.cwd, &["ls-files", "--others", "--exclude-standard"])
            .lines()
            .filter(|l| !l.is_empty())
            .count();
        let desc = [
            crate::traces::diff_summary(&stat, new_files),
            "这个任务上次合并之后的改动，交付时合并回分支的就是这些".into(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        let artifact = self.save_artifact(
            run,
            NewArtifact {
                task: None,
                attempt: 0,
                agent: "janus",
                name: &name,
                kind: ArtifactKind::RunDiff,
                bytes: diff.as_bytes(),
                desc: &desc,
            },
        )?;
        run.st.lock().unwrap().run_diff = Some((hash, artifact));
        Ok(())
    }

    /// Store an artifact and announce it; returns it as the run's state and the delivery list it.
    pub(super) fn save_artifact(&self, run: &Run, artifact: NewArtifact<'_>) -> Result<Artifact> {
        let NewArtifact { task, attempt: n, agent, name, kind, bytes, desc } = artifact;
        let dirs = self.dirs(run);
        let dir = task.map_or_else(|| dirs.changes(), |t| dirs.artifacts(t));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(name);
        std::fs::write(&path, bytes)?;
        let sha = crate::util::hex(&Sha256::digest(bytes));
        self.db.insert_artifact(&ArtifactRow {
            run_id: &run.id,
            // The table's column has no empty value of its own: the whole run's has kind `run_diff`.
            task: task.unwrap_or_default(),
            attempt: n,
            name,
            kind: kind.as_str(),
            path: &path.to_string_lossy(),
            sha256: &sha,
            bytes: bytes.len() as i64,
            created_at: now_ms(),
        })?;
        let mut e = ev(EventKind::ArtifactCreated, agent, format!("提交产物 {name}")).data(json!({
            "name": name, "kind": kind, "desc": desc, "path": path, "hash": &sha[..12], "bytes": bytes.len()
        }));
        if let Some(t) = task {
            e = e.task(t).attempt(n);
        }
        let seq = self.emit(run, e);
        let artifact = Artifact {
            name: name.to_string(),
            kind,
            desc: desc.to_string(),
            path: path.to_string_lossy().into_owned(),
            seq,
        };
        let mut st = run.st.lock().unwrap();
        if let Some(t) = task.and_then(|t| Run::task_mut(&mut st, t)) {
            // A task's reports add up; its latest diff stands for its work.
            t.artifacts.retain(|a| a.kind != kind || kind == ArtifactKind::Report);
            t.artifacts.push(artifact.clone());
        }
        Ok(artifact)
    }
}

/// Task `t`'s section of its prompt; for a verification, with what it checks: the verified
/// task's diff, the files it changed, its trace gaps, weak checks and risks, and whether the files
/// are still those it handed in (`files_since`).
fn task_brief(st: &RunState, t: &Task, lang: Lang, files_since: &str) -> String {
    let v_task = t.def.verifies.as_deref().and_then(|v| st.tasks.iter().find(|x| x.def.id == v));
    match v_task {
        Some(vt) => {
            let diff_path =
                vt.artifacts.iter().rev().find(|a| a.kind == ArtifactKind::GitDiff).map(|a| a.path.as_str());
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
    let files: Vec<String> = u.artifacts.iter().map(|a| a.path.clone()).collect();
    let names: Vec<&str> = u.artifacts.iter().map(|a| a.name.as_str()).collect();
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
    let artifacts = if files.is_empty() { lang.pick("无", "none").into() } else { files.join(lang.pick("，", ", ")) };
    let line = tr!(
        lang,
        "- {uid} {title}（{agent}，状态 {status}）：{summary}{review}{handoff_note}{risk_note}{amended}{traces}\n  产物：{artifacts}",
        "- {uid} {title} ({agent}, status {status}): {summary}{review}{handoff_note}{risk_note}{amended}{traces}\n  Artifacts: {artifacts}"
    );
    let mut handoff = json!({
        "from": u.def.id, "fromAgent": u.agent, "status": u.status(), "summary": r.summary,
        "handoff": r.handoff, "artifacts": names, "risks": r.risks.len(), "riskItems": r.risks,
        "amendments": u.amendments, "files": edited,
        "stale": stale.iter().map(|(p, by)| json!({ "path": p, "by": by.label(Lang::Zh) })).collect::<Vec<_>>()
    });
    if let Some(v) = verdict {
        handoff["verdict"] = json!(v.as_str());
        handoff["checks"] = json!(r.checks);
    }
    (line, handoff)
}

/// What the working tree differs from the commit `against` by within `scope` (everything when
/// empty), untracked files included as diffs against an empty file.
pub(super) fn working_diff(cwd: &Path, against: &str, scope: &[String]) -> String {
    // `diff-index`, not `diff`: porcelain `git diff` refreshes the index even with optional locks
    // off (see `git_probe`).
    let mut diff = crate::git::scoped_output(cwd, &["diff-index", "-p", against], scope);
    // Untracked files have no `diff-index` entry. Each is a diff against an empty file so the
    // artifact carries its content, then they are listed so a review can mark them as new files.
    let untracked = crate::git::scoped_output(cwd, &["ls-files", "--others", "--exclude-standard", "-z"], scope);
    let paths: Vec<&str> = untracked.split('\0').filter(|p| !p.is_empty()).collect();
    diff.push_str(&crate::git::new_file_diffs(cwd, &paths));
    if !untracked.trim().is_empty() {
        diff.push_str(&format!("\n# 未跟踪的新文件\n{}", untracked.replace('\0', "\n")));
    }
    diff
}
