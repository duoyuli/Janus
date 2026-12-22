//! One attempt of a subtask: its prompt, its turns until it hands in a result, and the result check.
//! The session it works in is opened in `session`; what it changed is kept in `changes`.

use crate::store::RunsDb;
pub mod session;

use crate::Runs;
use crate::attempts::session::*;
use crate::board::member::{Handed, Question};
use crate::orchestrator::prompts::*;
use crate::orchestrator::run_state::NoResult;
use crate::orchestrator::*;
use crate::store::AttemptUpdate;
use crate::store::VerificationRow;
use anyhow::Context;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use janus_agents::kinds::InstructionChannel;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::log::ev;
use janus_model::record::status::AttemptStatus;
use janus_model::run::event_data::AfterAttempt;
use janus_model::run::event_data::FailReason;
use janus_model::run::event_data::OutputKind;
use janus_model::run::evidence::SaidVerdict;
use janus_model::run::evidence::Summary;
use janus_model::run::status::SubtaskStatus;
use janus_model::run::subtasks::SubtaskDef;
use janus_model::session::SessionKey;
use janus_model::session::delivery::Delivery;
use janus_model::session::delivery::PromptChannel;
use janus_session::Ask;
use janus_session::Cancelled;
use janus_session::Control;
use janus_session::Ctx;
use janus_session::Decision;
use janus_session::Hold;
use janus_session::Note;
use janus_session::Owner;
use janus_session::PromptSession;
use janus_session::Steer;
use janus_session::converse::SystemPart;
use janus_session::converse::member_spec;
use janus_session::converse::standing_instructions;
use janus_session::converse::system_layer;
use janus_session::messages::{HandingBack, Taken};
use janus_session::open::*;
use serde_json::Value;
use serde_json::json;
use std::sync::Arc;

/// What an attempt starts from, read from the run's state before its session opens.
struct AttemptStart {
    def: SubtaskDef,
    member: String,
    /// One line per upstream subtask, for the prompt.
    upstream: Vec<String>,
    /// What each upstream subtask, and a verification whose findings a retry hands over, gives this
    /// session: the `context.handoff` records.
    handoffs: Vec<Value>,
    last_error: Option<String>,
    /// The subtask's own section of its prompt (`subtask_collaboration`).
    collaboration: String,
    /// How the lead asked this attempt to start, if it did.
    reopen: Option<Reopen>,
    review: Option<Review>,
    /// The other subtasks running now, one line each.
    peers: Vec<String>,
}

/// What an attempt's session ended with: the result it handed in, checked, and the session's id.
struct Finished {
    result: SubtaskResult,
    sid: String,
}

/// The earlier session an attempt goes on from, as `first_prompt` words it.
struct Back<'a> {
    resumed: Option<&'a BrokeOff>,
    handed_over: bool,
    followup_from: Option<&'a str>,
}

/// Where the subtask of an attempt that failed goes, decided under the lock that settles it.
enum AfterFailure {
    /// The lead cancelled or retried the subtask while this attempt was ending: it is not this
    /// attempt's any more.
    Late,
    Cancelled,
    Retry,
    /// An automatic retry broke off again with nothing done: not counted, the subtask waits pending
    /// and the run is paused for the person.
    Paused,
    /// Its Agent is out of quota: not counted, the subtask waits pending until that is settled
    /// (`Runs::after_quota`).
    Quota,
    Failed,
}

impl Runs {
    pub async fn run_attempt(self: &Arc<Self>, run: &Arc<Run>, id: &str, n: i64, attempt_id: &str) {
        let mut agent = String::new();
        if let Err(err) = self.attempt(run, id, n, attempt_id, &mut agent).await {
            self.attempt_failed(run, id, n, attempt_id, &agent, &err);
        }
        run.wake.notify_one();
    }

    /// Settle the subtask of an attempt that ended in `err`: tried again, failed, or cancelled with the
    /// run; left alone when the lead cancelled or retried it meanwhile. `agent` is the Agent it ran on.
    fn attempt_failed(&self, run: &Run, id: &str, n: i64, attempt_id: &str, agent: &str, err: &anyhow::Error) {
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
        // Its Agent has no quota left: another try fails the same way until that is dealt with.
        let out_of_quota = again && !agent.is_empty() && janus_base::problem::agent::out_of_quota(&msg);
        // A retry Janus started itself that broke off again before the agent did anything: the
        // cause will not go away by itself (a quota, credentials, a gateway), so the person hears
        // of it instead of the subtask using up its attempts.
        let stuck = again && self.retried_without_progress(run, id, n);
        // A session the person held stays theirs in the next attempt, as after a restart.
        let held = again && self.held_by_person(run, id);
        // Decide under one lock whether this attempt still owns its subtask, and settle the subtask
        // in the same step: a cancel or retry by the lead in between must not be overwritten. A
        // retry is recorded now and waits in the scheduler (`retry_at`): the board shows the
        // failure at once, and a cancel by the lead meanwhile reaches a pending subtask (AT-10).
        let retry_at = std::time::Instant::now() + self.cfg.retry_after;
        let mut paused_by = None;
        let mut waits = None;
        let (next, max_attempts) = {
            let mut st = run.hub.st.lock().unwrap();
            let cancelled = st.cancelled();
            let st_holds_pause = st.status.holds_pause();
            let settled = match Run::subtask_mut(&mut st, id).filter(|t| t.on_attempt(attempt_id)) {
                None => (AfterFailure::Late, 0),
                Some(t) => {
                    let next = if cancelled {
                        AfterFailure::Cancelled
                    } else if out_of_quota {
                        AfterFailure::Quota
                    } else if stuck && st_holds_pause {
                        AfterFailure::Paused
                    } else if again && t.attempts - t.retry_base < t.def.max_attempts {
                        AfterFailure::Retry
                    } else {
                        AfterFailure::Failed
                    };
                    match next {
                        AfterFailure::Cancelled if t.status() == SubtaskStatus::Running => {
                            t.set_phase(SubtaskPhase::Cancelled)
                        }
                        AfterFailure::Retry => {
                            t.set_phase(SubtaskPhase::Pending);
                            t.retry_at = Some(retry_at);
                        }
                        // Not counted: the attempts left stay for when the cause is dealt with.
                        AfterFailure::Paused | AfterFailure::Quota => {
                            t.set_phase(SubtaskPhase::Pending);
                            t.retry_base += 1;
                        }
                        AfterFailure::Failed => t.set_phase(SubtaskPhase::Failed),
                        _ => {}
                    }
                    let max_attempts = t.def.max_attempts;
                    let member = t.member.clone();
                    // The next attempt goes back into the session this one broke off from: what
                    // the agent read and did is still there, so it picks up instead of starting
                    // over. A subtask that never opened a session starts a new one, and one the
                    // lead reopened whose session never opened starts as the lead asked (`reopen`).
                    if matches!(next, AfterFailure::Retry | AfterFailure::Paused | AfterFailure::Quota)
                        && t.reopen.is_none()
                        && let Some(session) = self.last_subtask_session(&run.hub.id, id, &member)
                    {
                        t.reload = Some(Reload { session, broke: BrokeOff::Failure(msg.clone()), held });
                    }
                    if matches!(next, AfterFailure::Paused) {
                        paused_by = Some(member);
                    }
                    (next, max_attempts)
                }
            };
            // Under the same lock as the decision, so a continue cannot come in between the pause
            // and its event (A8). `holds_pause` was checked under this lock: it cannot fail.
            if let Some(member) = &paused_by {
                self.janus_pause(run, &mut st, Some(id), member, &msg);
            }
            // So does the wait: the scheduler never sees the subtask pending without it.
            if matches!(settled.0, AfterFailure::Quota) {
                waits = self.sessions.stop_for_quota(run, &mut st, agent, &msg);
            }
            settled
        };
        if matches!(next, AfterFailure::Late) {
            self.store_attempt_end(run, id, n, AttemptStatus::Cancelled, Some(&msg));
            self.sessions.emit(
                run,
                ev(EventKind::AttemptLateResult, Actor::Janus, format!("忽略已过期 Attempt {attempt_id} 的结果"))
                    .subtask(id)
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
        self.sessions.emit(
            run,
            ev(EventKind::AttemptFailed, Actor::Janus, format!("{id} 第 {n} 次尝试失败")).subtask(id).attempt(n).data(
                json!({
                    "error": msg,
                    "next": match next {
                        AfterFailure::Retry => AfterAttempt::Retry,
                        AfterFailure::Paused => AfterAttempt::Paused,
                        AfterFailure::Quota => AfterAttempt::Quota,
                        _ => AfterAttempt::Failed,
                    },
                }),
            ),
        );
        if matches!(next, AfterFailure::Paused) {
            self.after_janus_pause(run);
        } else if matches!(next, AfterFailure::Quota) {
            self.after_quota(run, agent, waits.as_ref());
        } else if matches!(next, AfterFailure::Retry) {
            let wait = self.cfg.retry_after;
            self.sessions.emit(
                run,
                ev(
                    EventKind::SubtaskRetryScheduled,
                    Actor::Janus,
                    format!("{} 秒后为 {id} 开始第 {} 次尝试", wait.as_secs(), n + 1),
                )
                .subtask(id)
                .data(json!({
                    "next": n + 1,
                    "retryAt": now_ms() + wait.as_millis() as i64,
                    "strategy": "回到原来的会话从中断处继续；回不去时新建会话，注入子任务描述、上游结果和上次失败原因"
                })),
            );
        } else {
            self.sessions.emit(
                run,
                ev(
                    EventKind::SubtaskFailed,
                    Actor::Janus,
                    match reason {
                        FailReason::Verification => format!("{id} 验证没有通过，交给负责人决定"),
                        FailReason::NoResult => format!("{id} 没有交结果，交给负责人处理"),
                        FailReason::Attempts => format!("{id} 已用完尝试次数，交给负责人处理"),
                    },
                )
                .subtask(id)
                .data(json!({
                    "error": msg, "maxAttempts": max_attempts,
                    "reason": reason, "failures": failures.unwrap_or_default(),
                })),
            );
        }
    }

    /// Whether attempt `n` of `id` was a retry Janus started itself after the attempt before it
    /// broke off (not the lead's `retry`, not after a restart cut it off), and its agent did
    /// nothing in it: spoke, thought, planned, called a tool or handed in a result
    /// (`EventKind::is_agent_progress`).
    /// Read from the log, so a restart in between changes nothing.
    fn retried_without_progress(&self, run: &Run, id: &str, n: i64) -> bool {
        let read = || -> Result<bool> {
            let kinds = [EventKind::AttemptLaunchRequested, EventKind::AttemptFailed, EventKind::SubtaskReopened];
            let events = self.k.db.events_of_kinds(&run.hub.id, &kinds)?;
            let mine: Vec<&Event> = events.iter().filter(|e| e.subtask.as_deref() == Some(id)).collect();
            let Some(at) =
                mine.iter().rposition(|e| e.kind() == EventKind::AttemptLaunchRequested && e.attempt == Some(n))
            else {
                return Ok(false);
            };
            let retried = mine[..at].last().is_some_and(|e| {
                e.kind() == EventKind::AttemptFailed
                    && e.data
                        .as_ref()
                        .and_then(|d| d["next"].as_str())
                        .and_then(AfterAttempt::parse)
                        .is_some_and(AfterAttempt::tries_again)
            });
            if !retried {
                return Ok(false);
            }
            let since = self.k.db.events(&run.hub.id, mine[at].seq)?;
            Ok(!since
                .iter()
                .any(|e| e.subtask.as_deref() == Some(id) && e.attempt == Some(n) && e.kind().is_agent_progress()))
        };
        janus_base::config::logged(read(), "reading what a retried attempt did").unwrap_or(false)
    }

    /// Whether the person holds `id`'s session: since its last attempt opened one, they took it
    /// over or stopped its turn and did not hand it back (`held_when_stopped`, as a restart reads it).
    fn held_by_person(&self, run: &Run, id: &str) -> bool {
        let read = || -> Result<bool> {
            let Some(opened) = self
                .k
                .db
                .events_of(&run.hub.id, EventKind::AttemptStarted, 0)?
                .into_iter()
                .rfind(|e| e.subtask.as_deref() == Some(id))
            else {
                return Ok(false);
            };
            let since = self.k.db.events(&run.hub.id, opened.seq)?;
            Ok(janus_session::history::held_when_stopped(&since, |e| e.subtask.as_deref() == Some(id)))
        };
        janus_base::config::logged(read(), "reading whether the person holds a session").unwrap_or(false)
    }

    /// Store how attempt `n` of `id` ended. The events are the record: a failed write here is
    /// logged, never turned into another outcome.
    fn store_attempt_end(&self, run: &Run, id: &str, n: i64, status: AttemptStatus, error: Option<&str>) {
        janus_base::config::logged(
            self.k.db.update_attempt(
                &run.hub.id,
                id,
                n,
                status,
                AttemptUpdate { error, ended: Some(now_ms()), ..Default::default() },
            ),
            "storing how an attempt ended",
        );
    }

    /// Attempt `n` of `id`, on the Agent its member is on now, which `agent` says from here.
    async fn attempt(
        self: &Arc<Self>,
        run: &Arc<Run>,
        id: &str,
        n: i64,
        attempt_id: &str,
        agent: &mut String,
    ) -> Result<()> {
        let start = self.attempt_start(run, id)?;
        let member_id = start.member.as_str();
        let member = run.hub.member(member_id).context("member missing")?;
        agent.clone_from(&member.agent);
        let standing = standing_instructions(&member, run.hub.lang);
        let channel = member.kind.profile().instructions;
        // The collaborator rules, then the person's standing rules, in the system layer. Codex and
        // Claude Code both take HTTP MCP servers, so their sessions always have the board.
        // @project-doc docs/domains/20261031-goal_mode.md#collaborator_rules
        let rules = format!("{}{}", collaborator_rules(run.hub.lang), self.memory_note(run));
        let about = self.sessions.about_you(self.sessions.run_project(&run.hub.id).as_deref(), run.hub.lang);
        let system_text = system_layer(&[&rules, about.as_ref().map_or("", |a| a.text.as_str()), &standing]);
        let system = (channel == InstructionChannel::System).then_some(system_text.as_str());
        let seat = SessionKey::Subtask(id.to_string());
        // Collaborators hand in their result and questions with the board's tools, an HTTP MCP
        // server: an agent that cannot reach one could never hand anything in.
        let opening =
            || self.sessions.opening(run, &seat, &member, true, vec![self.sessions.mcp_server(run, &seat)], system);
        let mut spec = member_spec(self.sessions.spec_for(&member.agent)?, &member, &system_text, false);
        if member.kind.profile().opens_at_launch() {
            spec = opening().at_launch(member.kind, spec)?;
        }
        let started_ms = now_ms();
        self.k.db.start_attempt(&run.hub.id, id, n, member_id, &spec.id, started_ms)?;

        let workdir = run.hub.workdir.clone();
        let log = self.sessions.dirs(run).log(&format!("{id}-a{n}.log"));
        let owner = Owner { session: SessionKey::subtask(id), attempt: n };
        let (conn, mut rx, mut ctl) = self.sessions.open_session(run, &owner, member_id, &spec, &log, "Agent ").await?;
        let ctx = Ctx { member: member_id, subtask: Some(id), attempt: Some(n), goal: None };
        let outcome = async {
            let resume = self.session_resume(run, id, n, start.reopen.as_ref(), start.def.continues.as_deref());
            let brought = self.bring_resumed(run, &member, resume.as_ref())?;
            let held = matches!(&resume, Some(SessionResume::BrokeOff(Reload { held: true, .. })));
            let opened = tokio::time::timeout(STARTUP_TIMEOUT, async {
                if !member.kind.profile().takes_http_mcp(&conn.capabilities) {
                    bail!("{member_id} 的 Agent 不支持 HTTP MCP，没法用 janus.submit 交结果");
                }
                let opening = opening();
                let opened = self.attempt_session(run, id, &conn, &mut rx, &opening, (resume, brought)).await?;
                let mut applied = configure_session(&conn, &opened.session, &member).await?;
                applied["resources"] = json!(opening.resources);
                Ok::<_, anyhow::Error>((opened, applied))
            })
            .await
            .map_err(|_| anyhow!("打开 ACP 会话超过 {} 分钟没有完成", STARTUP_TIMEOUT.as_secs() / 60))??;
            let (Opened { session, resumed, handed_over, followup_from, continuation, brought }, applied) = opened;
            let sid = session["sessionId"].as_str().unwrap_or_default().to_string();
            // Taken over before a restart or the failure, and back in that session: nothing goes in
            // until the person writes. A new session has nothing of the subtask yet and starts on it.
            // Messages left for it meanwhile wait with the person, as ones sent while they hold it do.
            let held = held && resumed.is_some();
            let notes = if held {
                self.sessions.queue_notes(run, member_id, Some(id), &mut ctl);
                String::new()
            } else {
                self.sessions.take_notes(run, member_id, Some(id))
            };
            let prompt = (!held).then(|| {
                let back = Back { resumed: resumed.as_ref(), handed_over, followup_from: followup_from.as_deref() };
                first_prompt(run, id, n, &start, back, &notes)
            });
            self.k.db.update_attempt(
                &run.hub.id,
                id,
                n,
                AttemptStatus::Running,
                AttemptUpdate { session: Some(&sid), workdir: Some(&workdir.to_string_lossy()), ..Default::default() },
            )?;
            let mut started_data = json!({
                "attemptId": attempt_id, "session": sid, "workdir": workdir, "agentName": spec.name, "kind": spec.kind, "agentInfo": conn.agent_info,
                "config": applied, "enforcement": enforcement(&applied), "prompt": prompt, "resumed": resumed.is_some()
            });
            if let Some(broke) = &resumed {
                started_data["brokeOff"] = json!(broke.record());
            }
            if let Some(cont) = continuation {
                started_data["continuation"] = json!(cont);
            }
            if let Some(r) = &start.reopen {
                started_data["reopen"] = r.record();
                self.reopen_taken(run, id, attempt_id);
            }
            if let Some(g) = run.git_facts().await {
                started_data["git"] = g;
            }
            self.sessions.emit(
                run,
                ev(EventKind::AttemptStarted, Actor::Janus, format!("启动 {id} 第 {n} 次尝试 · {}", spec.name))
                    .subtask(id)
                    .attempt(n)
                    .to(Actor::of(member_id))
                    .data(started_data),
            );
            self.sessions.record_moved(&**run, &ctx, &member, brought, resumed.is_some() || followup_from.is_some());
            // Watched before it is held, so the watchdog knows it waits for the person (A3).
            self.sessions.watch_session(run, &owner.session, n);
            if held {
                ctl.set_hold(run, Hold::Person);
                let name = run.hub.member_name(member_id);
                let said = match &resumed {
                    Some(BrokeOff::Failure(_)) => format!("{name} 的会话断开前你接管着它，重新连上后仍等你的消息"),
                    _ => format!("服务重启前你接管了 {name} 的会话，重启后仍等你的消息"),
                };
                self.sessions.emit(
                    run,
                    ev(
                        EventKind::SessionTakenOver,
                        Actor::Janus,
                        said,
                    )
                    .subtask(id)
                    .attempt(n)
                    .to(Actor::of(member_id)),
                );
            }
            // What each upstream subtask handed to this session: the fact behind "who used whose result".
            if resumed.is_none() {
                self.record_handoffs(run, &ctx, &start.handoffs);
            }
            self.sessions.show(run, (EventKind::SessionControls, "会话选项".into(), janus_session::acp::updates::controls(&session, &applied)), &ctx);
            // A loaded session is the same member's, so its system layer is the same as when it opened:
            // nothing new went in, so nothing new is recorded.
            if resumed.is_none() && followup_from.is_none() {
                self.sessions.record_system(&**run, &ctx, &sid, &channel, SystemPart::Collaboration, &rules);
                if let Some(about) = &about {
                    self.sessions.record_about_you(&**run, &ctx, &sid, &channel, about);
                }
                self.sessions.record_system(&**run, &ctx, &sid, &channel, SystemPart::Instructions, &standing);
            }
            let mut session = PromptSession { conn: &conn, rx: &mut rx, sid: &sid };
            let ending = self.work_until_result(run, &mut session, &mut ctl, &ctx, attempt_id, prompt).await?;
            // An abort that arrived between turns (or a cancel) must not end up as a success.
            self.check_aborted(run, id, &mut ctl)?;
            let result = self.hand_in_result(run, &ctx, attempt_id, &start.def, ending).await?;
            Ok::<_, anyhow::Error>(Finished { result, sid })
        }
        .await;
        // The agent stops before its changes are recorded, so nothing moves under the record.
        self.sessions
            .close_session(run, &owner, Some(&conn), &format!("{id} 的这次尝试已经结束，撤回待处理的请求"))
            .await;
        let finished = outcome?;
        self.check_aborted(run, id, &mut ctl)?;
        // The result is taken (`result.submitted`, its check passed): Janus failing to keep its diff
        // is Janus's, logged, and does not turn the attempt into a failed one (#32).
        janus_base::config::logged(
            self.record_changes(run, id, n, member_id, &workdir),
            "saving what a finished attempt changed",
        );
        self.attempt_succeeded(run, &ctx, attempt_id, &start.def, finished, started_ms);
        Ok(())
    }

    /// What attempt `id` starts from, read under one lock. The way the lead asked it to start
    /// (`reopen`) stays on the subtask until the attempt's session is open (`reopen_taken`): an
    /// attempt that fails before that leaves it to the next one.
    fn attempt_start(&self, run: &Run, id: &str) -> Result<AttemptStart> {
        // A verification hears whether the files are still those the subtask it checks handed in.
        let files_since = self.files_note(run, id);
        let st = run.hub.st.lock().unwrap();
        let t = st.subtasks.iter().find(|t| t.def.id == id).context("subtask missing")?;
        let reopen = t.reopen.clone();
        let collaboration = subtask_collaboration(&st, t, run.hub.lang, &files_since);
        // What an upstream subtask hands this one: a line for the prompt and the handoff record.
        // A verification whose findings the lead's retry hands over (`from`) is described the
        // same way.
        let lang = run.hub.lang;
        let describe = |u: &Subtask| upstream_entry(&st, u, lang);
        let from = match &reopen {
            Some(Reopen::Retry { from: Some(v), .. } | Reopen::Given { from: Some(v), .. }) => {
                st.subtasks.iter().find(|x| &x.def.id == v)
            }
            _ => None,
        };
        let (upstream, mut handoffs): (Vec<String>, Vec<Value>) =
            t.def.deps.iter().filter_map(|d| st.subtasks.iter().find(|x| &x.def.id == d)).map(describe).unzip();
        // The findings reach this session too: the record of who used whose result says so.
        // `retry` refuses a `from` this subtask depends on, so it is never among the upstream.
        handoffs.extend(from.map(|v| describe(v).1));
        let review = match &reopen {
            Some(Reopen::Retry { .. } | Reopen::Given { .. }) => from.map(|v| describe(v).0).map(Review::Findings),
            Some(Reopen::Reverify { target }) => {
                st.subtasks.iter().find(|x| &x.def.id == target).map(|vt| Review::Recheck {
                    own: previous_verdict(t.result.as_ref(), lang),
                    target: describe(vt).0,
                    diffs: vt
                        .outputs
                        .iter()
                        .rev()
                        .filter(|a| a.kind == OutputKind::SubtaskChanges)
                        .map(|a| a.path.clone())
                        .take(2)
                        .collect(),
                })
            }
            None => None,
        };
        let peers = st
            .subtasks
            .iter()
            .filter(|t| t.status() == SubtaskStatus::Running && t.def.id != id)
            .map(|t| format!("- {}「{}」· {}", t.def.id, t.def.title, run.hub.member_name(&t.member)))
            .collect();
        Ok(AttemptStart {
            def: t.def.clone(),
            member: t.member.clone(),
            upstream,
            handoffs,
            last_error: self.db_last_error(&run.hub.id, id),
            collaboration,
            reopen,
            review,
            peers,
        })
    }

    /// The attempt's session is open with what the lead asked for (`reopen`): a later automatic
    /// retry goes back into this session instead of starting it again. Left alone when the lead
    /// has since reopened the subtask once more.
    // @project-doc docs/domains/20261031-run_lifecycle.md#retry
    fn reopen_taken(&self, run: &Run, id: &str, attempt_id: &str) {
        if let Some(t) = Run::subtask_mut(&mut run.hub.st.lock().unwrap(), id).filter(|t| t.on_attempt(attempt_id)) {
            t.reopen = None;
        }
    }

    /// One `context.handoff` per upstream result handed to this attempt's session.
    fn record_handoffs(&self, run: &Run, ctx: &Ctx<'_>, handoffs: &[Value]) {
        let (id, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        for h in handoffs {
            let from = h["from"].as_str().unwrap_or_default();
            let actor = h["fromMember"].as_str().unwrap_or("janus");
            self.sessions.emit(
                run,
                ev(EventKind::ContextHandoff, Actor::of(actor), format!("{from} 的结果交给 {id}"))
                    .subtask(id)
                    .attempt(n)
                    .to(Actor::of(ctx.member))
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
        let (id, n, member, lang) =
            (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0), ctx.member, run.hub.lang);
        let mut next = prompt;
        let mut round = 0;
        let mut asked = 0;
        let mut total_pauses = 0;
        // A turn that ends without handing anything in is reminded once.
        let mut reminded = false;
        loop {
            if let Some(p) = next.take() {
                let started = std::time::Instant::now();
                let turn = self.sessions.stream_prompt(run, session, &p, ctx, Some(&mut *ctl)).await;
                if let Err(err) = turn.and_then(|text| self.save_report(run, ctx, round, &text)) {
                    return self.broke_off(run, ctl, ctx, attempt_id, started, err);
                }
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
                let batch =
                    self.sessions.take_queued(run, ctl, ctx, |k| format!("把排队的 {k} 条消息作为新一轮发给 {member}"));
                next = Some(batch.into_text());
                continue;
            }
            if ctl.held_by_person() {
                next = self
                    .sessions
                    .wait_for_person(run, session, ctl, ctx, HandingBack::Words(release_prompt(lang)))
                    .await?;
                continue;
            }
            // What the session handed in with its tools this turn: the result, a question for
            // the lead, or nothing yet (reminded once).
            let q = match self.take_handed(run, id, attempt_id) {
                Some(Handed::Result { result, .. }) => return Ok(Ending::Submitted(result)),
                Some(Handed::Question { question, split, .. }) => (question, split),
                None if !reminded => {
                    reminded = true;
                    let prompt = lang
                        .pick(
                            "这一轮结束了，但你还没有交结果。做完了就用 janus.submit 交结果；需要负责人决定就用 janus.ask 提问。然后结束这一轮。",
                            "Your turn ended, but you have not handed in a result. If you are done, hand it in with janus.submit; if you need the lead's decision, ask with janus.ask. Then end your turn.",
                        )
                        .to_string();
                    self.sessions.record_session_prompt(run, ctx, session.sid, PromptChannel::Fix, &prompt);
                    next = Some(prompt);
                    continue;
                }
                None => return Err(NoResult(format!("{member} 没有用 janus.submit 交结果")).into()),
            };
            let (q, split) = q;
            total_pauses += 1;
            if !split {
                asked += 1;
            }
            if asked > 4 || total_pauses > 8 {
                return Err(NoResult(format!(
                    "这次尝试已经提问 {asked} 次（停下等回答 {total_pauses} 次），还没有交结果"
                ))
                .into());
            }
            let key = format!("q-{id}-{n}-{round}");
            next = self.ask_lead(run, session, ctl, ctx, &key, &q).await?;
        }
    }

    /// The turn that started at `started` ended in `err`. A result `janus.submit` took during it
    /// stays handed in (the model API turned the closing request away, the agent process died):
    /// it passed every check as it came in, and only the closing words were left. Not one Janus
    /// asked it to fix and hand in again, nor one from an earlier turn: the agent was still at work
    /// on it. The session says so; a cancel still ends the attempt.
    // @project-doc docs/domains/20261031-run_lifecycle.md#structured_result
    fn broke_off(
        &self,
        run: &Run,
        ctl: &Control,
        ctx: &Ctx<'_>,
        attempt_id: &str,
        started: std::time::Instant,
        err: anyhow::Error,
    ) -> Result<Ending> {
        if err.is::<Cancelled>() {
            return Err(err);
        }
        let (id, lang) = (ctx.subtask.unwrap_or_default(), run.hub.lang);
        let result = match self.take_handed(run, id, attempt_id) {
            Some(Handed::Result { result, again: false, at, .. }) if at >= started => result,
            _ => return Err(err),
        };
        let title = lang.pick(
            "这一轮结束时出错，已收下的结果照常交上",
            "The turn broke off after its result was taken; the result is handed in as usual",
        );
        self.sessions.emit(
            run,
            ev(EventKind::SessionNotice, Actor::Janus, title)
                .scope(ctx.subtask, ctx.attempt)
                .data(json!({ "severity": "warning", "title": title, "description": format!("{err:#}") })),
        );
        Ok(if ctl.finishing() { Ending::by_person(Some(result), lang) } else { Ending::Submitted(result) })
    }

    /// Keep the agent's final reply of turn `round` as a report; a turn stopped before it said
    /// anything (an interrupt) leaves none.
    fn save_report(&self, run: &Run, ctx: &Ctx<'_>, round: u32, text: &str) -> Result<()> {
        if text.trim().is_empty() {
            return Ok(());
        }
        let (id, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        let suffix = if round == 0 { String::new() } else { format!("-r{round}") };
        self.save_output(
            run,
            NewOutput {
                subtask: Some(id),
                attempt: n,
                actor: Actor::of(ctx.member),
                name: &format!("{id}-a{n}-report{suffix}.md"),
                kind: OutputKind::Report,
                bytes: text.as_bytes(),
                desc: run.hub.lang.pick("Agent 这一轮的最终回复", "The Agent's last reply of this turn"),
            },
        )?;
        Ok(())
    }

    /// Put the collaborator's question `q` on the board under `key` and wait for its answer, from
    /// the lead or from the person on its card, or for what the person does in the session
    /// meanwhile, whichever comes first. Returns the next prompt, if any.
    async fn ask_lead(
        &self,
        run: &Run,
        session: &PromptSession<'_>,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
        key: &str,
        q: &Question,
    ) -> Result<Option<String>> {
        let (id, n, member, lang) =
            (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0), ctx.member, run.hub.lang);
        let answer = self.sessions.wait_for(run, key, ctx.owner(), Ask::Question)?;
        self.sessions.emit(
            run,
            ev(EventKind::QuestionAsked, Actor::of(member), clip(&q.text, 60))
                .subtask(id)
                .attempt(n)
                .to(Actor::Lead)
                .data(json!({
                    "key": key, "question": q.text, "options": q.options, "recommend": q.recommend, "blocking": true
                })),
        );
        // The lead answers questions on the board (it reads them with `wait` or has them
        // pushed); while it is not there, they go to the person.
        if !run.hub.st.lock().unwrap().lead_on_duty() {
            self.escalate_open_questions(run);
        }
        // The question card and the session both reach the same agent; whichever you use first wins.
        let _held = run.hub.held(&ctx.session(), n);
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
                    return Ok(Some(tr!(
                        lang,
                        "你的问题已得到回答：{answer}{note}\n请据此继续完成子任务。",
                        "Your question has been answered: {answer}{note}\nGo on with the subtask accordingly."
                    )));
                }
                cmd = ctl.rx.recv() => {
                    // Taking back a message the agent already read leaves the question open, and so
                    // does switching one of the session's options: it is not a step into the session.
                    match cmd {
                        Some(Steer::Retract(m)) => {
                            self.sessions.retract_between_turns(run, ctl, ctx, &m);
                            continue;
                        }
                        Some(Steer::Control(c)) => {
                            self.sessions.apply_control(run, session.conn, session.sid, c, ctx).await;
                            continue;
                        }
                        // Nothing to hand back, nothing idle to close; a goal is only the lead's.
                        Some(Steer::HandBack | Steer::Park(_) | Steer::Goal(_)) => continue,
                        _ => {}
                    }
                    run.hub.st.lock().unwrap().pending.remove(key);
                    let mut next = None;
                    let reply = match cmd {
                        None => return Err(Cancelled.into()),
                        Some(Steer::Message(m) | Steer::Redirect(m)) => {
                            self.sessions.route_message(run, member, id, n, &m.id, Delivery::Prompt);
                            next = Some(m.text.clone());
                            m.text
                        }
                        Some(Steer::Finish) => {
                            ctl.set_hold(run, Hold::Finish);
                            self.sessions.record_finish(run, ctx);
                            "（直接以当前结果完成）".into()
                        }
                        // Taking the session over or stopping it: the person answers there.
                        Some(_) => {
                            ctl.set_hold(run, Hold::Person);
                            self.sessions.emit(run, ev(EventKind::SessionTakenOver, Actor::User, format!("接管 {} 的会话", run.hub.member_name(member))).subtask(id).attempt(n).to(Actor::of(member)));
                            "（转为人工接管，在会话中继续）".into()
                        }
                    };
                    self.sessions.emit(run, ev(EventKind::QuestionAnswered, Actor::User, format!("在会话中回答：{}", clip(&reply, 40))).subtask(id).to(Actor::of(member)).data(json!({ "key": key, "answer": reply, "via": "session" })));
                    return Ok(next);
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
        def: &SubtaskDef,
        ending: Ending,
    ) -> Result<SubtaskResult> {
        let (id, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        let person_ended = matches!(ending, Ending::PersonEnded);
        let mut result = ending.into_result(run.hub.lang);
        // The files its checks were made on, taken with the result (`board_submit`): a verifier, the
        // lead and a later check compare against this to know whether those checks still hold.
        // Ended by the person with nothing handed in, it is the files as they left them.
        if run.git && person_ended {
            result.files = janus_base::git::FilesState::of(&run.hub.workdir);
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
        if let Some(vd) = result.verdict.as_ref().map(SaidVerdict::as_str) {
            submitted_data["verdict"] = json!(vd);
        }
        self.sessions.emit(
            run,
            ev(
                EventKind::ResultSubmitted,
                Actor::of(ctx.member),
                format!("提交结构化结果：{}", clip(&result.summary, 60)),
            )
            .subtask(id)
            .attempt(n)
            .data(submitted_data),
        );
        // A result is taken only in good form; one still short of a criterion it reported unmet
        // was offered a second hand-in as it came in, so now it goes to the lead. A subtask the
        // person ended without a result goes to the lead as that, not as unchecked criteria.
        let failures = if person_ended {
            vec![run.hub.lang.pick(
                "你在会话中直接结束了这个子任务，Agent 没有交结果；由负责人决定接受（amend）还是返工（retry）",
                "You ended this subtask in its session before the agent handed in a result; the lead decides whether to accept it (amend) or send it back (retry)",
            ).to_string()]
        } else {
            janus_model::run::evidence::gaps_for(
                &def.accept,
                &result.summary,
                &result.checks,
                def.verifies.is_some(),
                result.verdict.as_ref(),
                run.hub.lang,
            )
        };
        self.verify_result(run, ctx, attempt_id, def, &mut result, failures)?;
        Ok(result)
    }

    /// Settle the subtask with the attempt's result, unless the lead cancelled or retried it
    /// meanwhile, and put the result on the board with what the attempt cost.
    fn attempt_succeeded(
        self: &Arc<Self>,
        run: &Arc<Run>,
        ctx: &Ctx<'_>,
        attempt_id: &str,
        def: &SubtaskDef,
        finished: Finished,
        started_ms: i64,
    ) {
        let (id, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        let Finished { result, sid } = finished;
        // The result against what the subtask left in the working directory: the lead sees where they
        // differ, and what else is worth knowing (files outside it) as notes that need nothing.
        let (gaps, notes) = {
            let changed = run.git.then(|| {
                janus_model::run::traces::changed_files(
                    &janus_base::git::output(&run.hub.workdir, &["diff-index", "--name-only", "HEAD"]),
                    &janus_base::git::output(&run.hub.workdir, &["ls-files", "--others", "--exclude-standard"]),
                )
            });
            let st = run.hub.st.lock().unwrap();
            st.subtasks
                .iter()
                .find(|t| t.def.id == id)
                .map(|t| {
                    let traces =
                        janus_model::run::traces::gaps(&t.def, &st.traces.files(id), changed.as_ref(), run.hub.lang);
                    (traces, janus_model::run::traces::notes(&st.traces.outside_files(id), run.hub.lang))
                })
                .unwrap_or_default()
        };
        // Settle the subtask in the same step as checking that this attempt still owns it, so a cancel
        // by the lead in between is not overwritten by a success.
        let current = {
            let mut st = run.hub.st.lock().unwrap();
            match Run::subtask_mut(&mut st, id).filter(|t| t.on_attempt(attempt_id)) {
                Some(t) => {
                    t.set_phase(SubtaskPhase::Succeeded { seq: None });
                    t.result = Some(result.clone());
                    t.trace_gaps = gaps.clone();
                    t.trace_notes = notes.clone();
                    true
                }
                None => false,
            }
        };
        if !current {
            self.store_attempt_end(run, id, n, AttemptStatus::Cancelled, None);
            self.sessions.emit(
                run,
                ev(EventKind::AttemptLateResult, Actor::Janus, format!("忽略已过期 Attempt {attempt_id} 的成功结果"))
                    .subtask(id)
                    .attempt(n),
            );
            return;
        }
        let mut succeeded_data = json!({
            "attemptId": attempt_id,
            // The conclusion carries the whole result, so the app, the delivery and a resumed
            // run read it from this one event.
            "summary": result.summary, "evidence": result.evidence, "risks": result.risks, "traceGaps": gaps, "traceNotes": notes,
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
        if let Some(c) = self.session_context(run, &sid)
            && let Some(ratio) = c.ratio()
        {
            succeeded_data["contextRatio"] = json!(ratio);
            succeeded_data["contextUsed"] = json!(c.used);
            succeeded_data["contextSize"] = json!(c.size);
        }
        // A verification's result is taken only with a verdict (`gaps_for`).
        if let Some(vd) = result.verdict.as_ref().and_then(SaidVerdict::known).filter(|_| def.verifies.is_some()) {
            succeeded_data["verdict"] = json!(vd.as_str());
        }
        let seq = self.sessions.emit(
            run,
            ev(EventKind::SubtaskSucceeded, Actor::Janus, format!("校验结构化结果与证据后，将 {id} 标记为完成"))
                .subtask(id)
                .attempt(n)
                .data(succeeded_data),
        );
        if let Some(t) = Run::subtask_mut(&mut run.hub.st.lock().unwrap(), id) {
            t.success_recorded(seq);
        }
        self.recheck_verifications(run, id, n, seq);
        // The event above is the fact; a failed bookkeeping write must not turn it into a retry.
        self.store_attempt_end(run, id, n, AttemptStatus::Succeeded, None);
    }

    /// Stop an attempt whose run was cancelled, even if the cancel reached it while it was not
    /// listening (between turns or during verification).
    pub fn check_aborted(&self, run: &Run, id: &str, ctl: &mut Control) -> Result<()> {
        // The lead's replies are about this subtask; the person's messages are for the agent.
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
        if let Some(member) =
            run.hub.st.lock().unwrap().subtasks.iter().find(|t| t.def.id == id).map(|t| t.member.clone())
        {
            for (m, read) in &taken {
                self.sessions.retracted(run, &member, id, 0, Taken { id: m, read: *read, stopped: false });
            }
            for n in &late {
                self.sessions.route_message(run, &member, id, 0, &n.msg.id, Delivery::Next);
            }
        }
        let mut st = run.hub.st.lock().unwrap();
        // Messages sent after the last turn are kept for this agent's next session.
        if let Some(member) = st.subtasks.iter().find(|t| t.def.id == id && !late.is_empty()).map(|t| t.member.clone())
        {
            st.notes.entry(member).or_default().extend(late);
        }
        if st.cancelled() {
            return Err(Cancelled.into());
        }
        Ok(())
    }

    /// Janus does not run commands of its own to verify a subtask. The agent verifies each acceptance
    /// criterion in whatever way it judges right and reports it, with the method it used; Janus
    /// checks that every criterion was answered, with evidence, that the method is allowed, and
    /// that none was reported unmet.
    // @project-doc docs/domains/20261031-run_lifecycle.md#verification
    pub fn verify_result(
        &self,
        run: &Run,
        ctx: &Ctx<'_>,
        attempt_id: &str,
        def: &SubtaskDef,
        result: &mut SubtaskResult,
        failures: Vec<String>,
    ) -> Result<()> {
        let (id, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        self.sessions.emit(
            run,
            ev(EventKind::VerificationStarted, Actor::Janus, format!("核对 {id} 第 {n} 次尝试的结果"))
                .subtask(id)
                .attempt(n)
                .data(json!({ "attemptId": attempt_id, "accept": def.accept })),
        );
        // The numbers and the weaker evidence that only warrants a reminder, recorded with the
        // verdict so the app and a resumed run do not have to rebuild them differently.
        let summary = Summary::of(&def.accept, &result.checks);
        // The events are the record: a failed write of the verification row is logged, never turned
        // into another outcome.
        let store = |status: &str, details: Value| {
            janus_base::config::logged(
                self.k.db.insert_verification(&VerificationRow {
                    run_id: &run.hub.id,
                    subtask: id,
                    attempt: n,
                    attempt_id,
                    status,
                    details: &details,
                    created_at: now_ms(),
                }),
                "storing a result check",
            );
        };
        if !failures.is_empty() {
            let message = failures.join("；");
            store("failed", json!({ "attemptId": attempt_id, "failures": failures }));
            self.sessions.emit(
                run,
                ev(EventKind::VerificationFailed, Actor::Janus, format!("{id} 没有通过验收核对：{}", clip(&message, 120)))
                    .subtask(id)
                    .attempt(n)
                    .data(json!({ "attemptId": attempt_id, "failures": failures, "checks": result.checks, "acceptance": summary })),
            );
            return Err(VerificationFailed(failures).into());
        }
        store("passed", json!({ "attemptId": attempt_id, "checks": result.checks }));
        self.sessions.emit(
            run,
            ev(EventKind::VerificationPassed, Actor::Janus, format!("{id} 通过验收核对"))
                .subtask(id)
                .attempt(n)
                .data(json!({ "attemptId": attempt_id, "checks": result.checks, "acceptance": summary })),
        );
        Ok(())
    }

    /// For a verification: how the files now compare with those the verified subtask handed its
    /// result in on. Nothing outside Git, or when either state is unknown.
    fn files_note(&self, run: &Run, id: &str) -> String {
        let (target, earlier) = {
            let st = run.hub.st.lock().unwrap();
            let Some(target) = st.subtasks.iter().find(|t| t.def.id == id).and_then(|t| t.def.verifies.clone()) else {
                return String::new();
            };
            let earlier =
                st.subtasks.iter().find(|t| t.def.id == target).and_then(|t| t.result.as_ref()?.files.clone());
            (target, earlier)
        };
        let target = target.as_str();
        match (earlier, run.git.then(|| janus_base::git::FilesState::of(&run.hub.workdir)).flatten()) {
            (Some(earlier), Some(now)) => {
                janus_model::run::subtasks::FilesSince::of(&earlier, &now).for_verifier(target, run.hub.lang)
            }
            _ => String::new(),
        }
    }

    /// The failure of the previous attempt, if the previous attempt failed. A subtask that succeeded
    /// since (and was retried by the person) starts fresh, not from an old error.
    pub fn db_last_error(&self, run_id: &str, subtask: &str) -> Option<String> {
        let ends = [EventKind::AttemptFailed, EventKind::SubtaskSucceeded];
        janus_base::config::logged(self.k.db.events_of_kinds(run_id, &ends), "reading a subtask's last error")?
            .into_iter()
            .rev()
            .find(|e| e.subtask.as_deref() == Some(subtask))
            .filter(|e| e.kind() == EventKind::AttemptFailed)
            .and_then(|e| e.data?["error"].as_str().map(str::to_owned))
    }
}

/// Subtask `t`'s section of its prompt; for a verification, with what it checks: the verified
/// subtask's diff, the files it changed, its trace gaps, weak checks and risks, and whether the files
/// are still those it handed in (`files_since`).
fn subtask_collaboration(st: &RunState, t: &Subtask, lang: Lang, files_since: &str) -> String {
    let v_subtask = t.def.verifies.as_deref().and_then(|v| st.subtasks.iter().find(|x| x.def.id == v));
    match v_subtask {
        Some(vt) => {
            let diff_path =
                vt.outputs.iter().rev().find(|a| a.kind == OutputKind::SubtaskChanges).map(|a| a.path.as_str());
            let edited_files: Vec<String> = st.traces.files(&vt.def.id).into_iter().collect();
            let vr = vt.result.as_ref();
            let weak_checks = vr.map(|r| Summary::of_in(&vt.def.accept, &r.checks, lang).reminders).unwrap_or_default();
            let risks = vr.map(|r| r.risks.as_slice()).unwrap_or(&[]);
            let vc = janus_model::run::subtasks::VerifiedContext {
                def: &vt.def,
                diff_path,
                edited_files: &edited_files,
                trace_gaps: &vt.trace_gaps,
                trace_notes: &vt.trace_notes,
                weak_checks: &weak_checks,
                risks,
                files_since,
            };
            janus_model::run::subtasks::subtask_section(&t.def, Some(&vc), lang)
        }
        None => janus_model::run::subtasks::subtask_section(&t.def, None, lang),
    }
}

/// What upstream subtask `u` hands the subtask that uses its result: a line for the prompt and the
/// handoff record. A verification whose findings the lead's retry hands over is described the
/// same way.
fn upstream_entry(st: &RunState, u: &Subtask, lang: Lang) -> (String, Value) {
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
        if stale.is_empty() {
            String::new()
        } else {
            format!("\n  {}", janus_model::run::traces::stale_note(&stale, lang))
        }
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
    let (uid, title, member, status) = (&u.def.id, &u.def.title, &u.member, u.status());
    let summary = clip(&r.summary, INLINE_SUMMARY);
    let outputs = if files.is_empty() { lang.pick("无", "none").into() } else { files.join(lang.pick("，", ", ")) };
    let line = tr!(
        lang,
        "- {uid} {title}（{member}，状态 {status}）：{summary}{review}{handoff_note}{risk_note}{amended}{traces}\n  输出：{outputs}",
        "- {uid} {title} ({member}, status {status}): {summary}{review}{handoff_note}{risk_note}{amended}{traces}\n  Outputs: {outputs}"
    );
    let mut handoff = json!({
        "from": u.def.id, "fromMember": u.member, "status": u.status(), "summary": r.summary,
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
/// says so and asks to carry on; back in the subtask's own session, it holds only what is new; in
/// another subtask's session it is the new subtask, saying whose session it is; else the whole subtask
/// prompt, with what the session it could not go back into left. `notes` are the messages kept for
/// the agent since its last session.
fn first_prompt(run: &Run, id: &str, n: i64, start: &AttemptStart, back: Back<'_>, notes: &str) -> String {
    let lang = run.hub.lang;
    let Back { resumed, handed_over, followup_from } = back;
    let AttemptStart { def, collaboration, upstream, peers, last_error, reopen, review, .. } = start;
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
        // Back in its own session, the agent has the subtask and what it did: only what is new goes in.
        (Some(from), Some(reopen)) if from == id => {
            continued_prompt(def, n, reopen, review.as_ref(), last_error.as_deref(), notes, lang)
        }
        (Some(from), _) => {
            let subtask = subtask_prompt(run, def, collaboration, upstream, peers, last_error.as_deref());
            tr!(
                lang,
                "你在子任务 {from} 的原会话中继续工作，之前的上下文和读过的文件都还在。请按下面新的子任务要求和验收标准执行。\n\n{subtask}{notes}",
                "You go on working in the session of subtask {from}; its context and the files you read are still here. Do the new subtask below to its acceptance criteria.\n\n{subtask}{notes}"
            )
        }
        (None, _) if handed_over => {
            // Its Agent's quota says nothing about the subtask, so what broke it off is left out.
            let subtask = subtask_prompt(run, def, collaboration, upstream, peers, None);
            tr!(
                lang,
                "{subtask}\n\n这个子任务之前已经做了一部分，那个会话接不上了，已有的改动都在工作目录里。先看清楚做到哪了（用 git diff 或直接读文件），再从那里接着做，不要重做已经完成的部分。{notes}",
                "{subtask}\n\nPart of this subtask was already done in a session that could not go on; the changes so far are in the working directory. See where it stands first (git diff, or read the files), then carry on from there; do not redo finished parts.{notes}"
            )
        }
        (None, _) => format!(
            "{}{}{notes}",
            subtask_prompt(run, def, collaboration, upstream, peers, last_error.as_deref()),
            reopen.as_ref().map(|r| reopen_section(r, review.as_ref(), lang)).unwrap_or_default(),
        ),
    }
}
