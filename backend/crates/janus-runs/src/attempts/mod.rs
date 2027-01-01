//! One attempt of a subtask: its prompt, and its turns until it hands in a result.
//! The session it works in is opened in `session`; what it changed is kept in `changes`.

use crate::store::RunsDb;
pub mod critique;
pub mod session;

use crate::Runs;
use crate::attempts::critique::{Ended, critic_rules};
use crate::attempts::session::*;
use crate::board::member::{Handed, HandedIn};
use crate::orchestrator::prompts::*;
use crate::orchestrator::run_state::NoResult;
use crate::orchestrator::*;
use crate::store::AttemptUpdate;
use anyhow::Context;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use janus_agents::kinds::InstructionChannel;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::text::clip;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_base::zh;
use janus_kernel::records::RecordsDb;
use janus_model::quote::{quoted, quoted_under};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::log::ev;
use janus_model::record::status::AttemptStatus;
use janus_model::run::critique::Critique;
use janus_model::run::event_data::AfterAttempt;
use janus_model::run::event_data::FailReason;
use janus_model::run::event_data::OutputKind;
use janus_model::run::issues::IssueKind;
use janus_model::run::status::SubtaskStatus;
use janus_model::run::subtasks::SubtaskDef;
use janus_model::session::SessionKey;
use janus_model::session::delivery::Delivery;
use janus_model::session::delivery::PromptChannel;
use janus_model::session::status::{MemberStatus, StatusNote};
use janus_model::tools::common::AskArgs;
use janus_session::Ask;
use janus_session::Awaited;
use janus_session::Cancelled;
use janus_session::Control;
use janus_session::Ctx;
use janus_session::Decision;
use janus_session::Hold;
use janus_session::Member;
use janus_session::Note;
use janus_session::Owner;
use janus_session::PromptSession;
use janus_session::Sender;
use janus_session::Steer;
use janus_session::action::By;
use janus_session::converse::SystemPart;
use janus_session::converse::member_spec;
use janus_session::converse::standing_instructions;
use janus_session::converse::system_layer;
use janus_session::messages::{HandingBack, Taken};
use janus_session::open::*;
use janus_session::status_ev;
use serde_json::Value;
use serde_json::json;
use std::sync::Arc;

/// What an attempt starts from, read from the run's state before its session opens.
struct AttemptStart {
    def: SubtaskDef,
    member: String,
    /// One line per upstream subtask, for the prompt.
    upstream: Vec<String>,
    /// What each upstream subtask gives this session: the `context.handoff` records.
    handoffs: Vec<Value>,
    last_error: Option<String>,
    /// The subtask's own section of its prompt (`owns_section`).
    collaboration: String,
    /// How this attempt was asked to start: by the lead, or with issues to fix.
    reopen: Option<Reopen>,
    /// The issues it is to fix, a line or two each; empty when there are none.
    issues: String,
    /// The other subtasks running now, one line each.
    peers: Vec<String>,
}

/// What an attempt's session ended with, before the subtask is settled.
enum Finished {
    /// The result it handed in, and the session's id.
    Result { result: HandedIn, sid: String },
    /// What a critique came to.
    Critique { of: Critique, ended: Ended },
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
    // @project-doc docs/domains/20261223-runs.md#failures
    fn attempt_failed(&self, run: &Run, id: &str, n: i64, attempt_id: &str, agent: &str, err: &anyhow::Error) {
        let msg = format!("{err:#}");
        // Only an attempt that broke off is tried again; one that ended on what the agent did
        // would end the same way.
        let reason = if err.is::<NoResult>() { FailReason::NoResult } else { FailReason::Attempts };
        let again = reason == FailReason::Attempts;
        // Its Agent has no quota left: another try fails the same way until that is dealt with.
        self.sessions.agents.broke_off(agent, &msg);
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
        let (next, max_attempts, critique) = {
            let mut st = run.hub.st.lock().unwrap();
            let cancelled = st.cancelled();
            let st_holds_pause = st.status.holds_pause();
            let settled = match Run::subtask_mut(&mut st, id).filter(|t| t.on_attempt(attempt_id)) {
                None => (AfterFailure::Late, 0, None),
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
                    let (member, critique) = (t.member.clone(), t.def.critique.clone());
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
                    (next, max_attempts, critique)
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
        let failed = json!({
            "error": msg,
            "next": match next {
                AfterFailure::Retry => AfterAttempt::Retry,
                AfterFailure::Paused => AfterAttempt::Paused,
                AfterFailure::Quota => AfterAttempt::Quota,
                _ => AfterAttempt::Failed,
            },
        });
        self.sessions.emit(
            run,
            ev(EventKind::AttemptFailed, Actor::Janus, format!("{id} 第 {n} 次尝试失败"))
                .subtask(id)
                .attempt(n)
                .data(failed),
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
                    // The earliest it starts: later when its member is busy or every slot is taken.
                    "retryAt": now_ms() + wait.as_millis() as i64,
                    "strategy": "回到原来的会话从中断处继续；回不去时新建会话，注入子任务描述、上游结果和上次失败原因"
                })),
            );
        } else {
            let title = match (&critique, reason) {
                (Some(c), _) => format!("{id} 第 {} 轮挑错没有做成", c.round),
                (None, FailReason::NoResult) => format!("{id} 没有交结果，交给负责人处理"),
                (None, FailReason::Attempts) => format!("{id} 已用完尝试次数，交给负责人处理"),
            };
            let mut data = json!({ "error": msg, "maxAttempts": max_attempts, "reason": reason });
            if let Some(c) = &critique {
                data["critique"] = json!(c);
            }
            self.sessions.emit(run, ev(EventKind::SubtaskFailed, Actor::Janus, title).subtask(id).data(data));
        }
    }

    /// Whether attempt `n` of `id` was a retry Janus started itself after the attempt before it
    /// broke off (not the lead's `redo` or `send`, not after a restart cut it off), and its agent did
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
        let critique = start.def.critique.clone();
        let mut member = run.hub.member(member_id).context("member missing")?;
        // The lead's Agent critiques like anyone's, without what its seat brings to leading.
        if critique.is_some() && member.lead {
            member = Arc::new(Member { employee_prompt: String::new(), resources: vec![], ..(*member).clone() });
        }
        agent.clone_from(&member.agent);
        let standing = standing_instructions(&member, run.hub.lang);
        let channel = member.kind.profile().instructions;
        // The collaborator rules, then the person's standing rules, in the system layer. Codex and
        // Claude Code both take HTTP MCP servers, so their sessions always have the board.
        let rules = match critique {
            Some(_) => critic_rules(run.hub.lang),
            None => format!("{}{}", collaborator_rules(run.hub.lang), self.memory_note(run)),
        };
        let about = self.sessions.about_you(self.sessions.run_project(&run.hub.id).as_deref(), run.hub.lang);
        let system_text = system_layer(&[&rules, about.as_ref().map_or("", |a| a.text.as_str()), &standing]);
        let system = (channel == InstructionChannel::System).then_some(system_text.as_str());
        let seat = SessionKey::Subtask(id.to_string());
        // Collaborators hand in their result and questions with the board's tools, an HTTP MCP
        // server: an agent that cannot reach one could never hand anything in.
        let opening = || {
            self.sessions.opening(
                run,
                &seat,
                &member,
                true,
                vec![self.sessions.mcp_server(run, &seat, member.kind)],
                system,
            )
        };
        let mut spec = member_spec(self.sessions.spec_for(&member.agent)?, &member, &system_text, false);
        if member.kind.profile().opens_at_launch() {
            spec = opening().at_launch(member.kind, spec)?;
        }
        let started_ms = now_ms();
        self.k.db.start_attempt(&run.hub.id, id, n, member_id, &spec.id, started_ms)?;

        let workdir = run.hub.workdir.clone();
        // The whole result is critiqued with no other subtask at work: in the run's own worktree,
        // what changes meanwhile is on whoever critiques it, unless the lead took a turn too
        // (`lead_took_turn`). In the person's own folder they may be at work themselves, and one
        // subtask's work is critiqued beside the others, so there only its recorded edits count.
        let whole = run.worktree.is_some() && critique.as_ref().is_some_and(|c| c.target.is_none());
        let lead_at_work = run.hub.st.lock().unwrap().main.in_turn();
        let files_before = whole.then(|| run.tree.files(run.git));
        let log = self.sessions.dirs(run).log(&format!("{id}-a{n}.log"));
        let owner = Owner { session: SessionKey::subtask(id), attempt: n };
        let (conn, mut rx, mut ctl) = self.sessions.open_session(run, &owner, member_id, &spec, &log, "Agent ").await?;
        let ctx = Ctx { member: member_id, subtask: Some(id), attempt: Some(n), goal: None };
        let outcome = async {
            let resume = self.session_resume(run, id, n, start.reopen.as_ref(), start.def.continues.as_deref());
            let brought = self.bring_resumed(run, &member, resume.as_ref())?;
            let held = matches!(&resume, Some(SessionResume::BrokeOff(Reload { held: true, .. })));
            let startup_timeout = self.sessions.cfg.startup_timeout;
            let opened = tokio::time::timeout(startup_timeout, async {
                if !member.kind.profile().takes_http_mcp(&conn.capabilities) {
                    bail!("{member_id} 的 Agent 不支持 HTTP MCP，没法用看板工具交结果");
                }
                let opening = opening();
                let opened = self.attempt_session(run, (id, &member), &conn, &mut rx, &opening, (resume, brought)).await?;
                let mut applied = configure_session(&conn, &opened.session, &member).await?;
                applied["resources"] = json!(opening.resources);
                Ok::<_, anyhow::Error>((opened, applied))
            })
            .await
            .map_err(|_| anyhow!("打开 ACP 会话超过 {} 分钟没有完成", startup_timeout.as_secs() / 60))??;
            let (Opened { session, resumed, handed_over, followup_from, continuation, brought }, applied) = opened;
            let sid = session["sessionId"].as_str().unwrap_or_default().to_string();
            // Taken over before a restart or the failure, and back in that session: nothing goes in
            // until the person writes. A new session has nothing of the subtask yet and starts on it.
            // Messages left for it meanwhile wait with the person, as ones sent while they hold it do.
            let held = held && resumed.is_some();
            // What waits for its member's own work is not for whoever critiques the work.
            let mine = |n: &Note| if critique.is_some() { n.about(id) } else { n.goes_with(Some(id)) };
            let notes = if held {
                self.sessions.queue_notes(run, member_id, mine, &mut ctl);
                String::new()
            } else {
                self.sessions.take_notes(run, member_id, mine)
            };
            let prompt = match &critique {
                _ if held => None,
                Some(c) if resumed.is_none() => Some(format!("{}{notes}", self.critique_prompt(run, id, c)?)),
                _ => {
                    let back =
                        Back { resumed: resumed.as_ref(), handed_over, followup_from: followup_from.as_deref() };
                    Some(first_prompt(run, id, n, &start, back, &notes))
                }
            };
            self.k.db.update_attempt(
                &run.hub.id,
                id,
                n,
                AttemptStatus::Running,
                AttemptUpdate { session: Some(&sid), workdir: Some(&workdir.written()), ..Default::default() },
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
                    Some(BrokeOff::Failure(_)) => zh!("{name} 的会话断开前你接管着它，重新连上后仍等你的消息"),
                    _ => zh!("服务重启前你接管了 {name} 的会话，重启后仍等你的消息"),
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
            self.sessions.show(run, (EventKind::SessionControls, "会话选项".into(), janus_session::acp::updates::controls(&session, &member, &applied)), &ctx);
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
            Ok::<_, anyhow::Error>(match (ending, critique) {
                (Ending::Critiqued { report, skipped }, Some(of)) => {
                    Finished::Critique { of, ended: Ended { report, skipped, edited: None, sid } }
                }
                (Ending::Submitted(result), _) => {
                    self.result_submitted(run, &ctx, attempt_id, &result);
                    Finished::Result { result, sid }
                }
                (Ending::Critiqued { .. }, None) => bail!("只有挑错的子任务交检查结论"),
            })
        }
        .await;
        // The agent stops before its changes are recorded, so nothing moves under the record.
        self.sessions
            .close_session(run, &owner, Some(&conn), &format!("{id} 的这次尝试已经结束，撤回待处理的请求"))
            .await;
        let finished = outcome?;
        self.check_aborted(run, id, &mut ctl)?;
        match finished {
            Finished::Result { result, sid } => {
                // The result is taken (`result.submitted`): Janus failing to keep its
                // diff is Janus's, logged, and does not turn the attempt into a failed one (#32).
                janus_base::config::logged(
                    self.record_changes(run, id, n, member_id),
                    "saving what a finished attempt changed",
                );
                self.attempt_succeeded(run, &ctx, attempt_id, (result, sid), started_ms);
            }
            // No diff is saved: what changed in the working directory is others' work.
            Finished::Critique { of, mut ended } => {
                ended.edited = match files_before.filter(|_| !lead_at_work && !self.lead_took_turn(run, started_ms)) {
                    Some(before) => run.tree.changed_since(&before, run.git).map(|files| run.tree.all_said(&files)),
                    None => {
                        let edited = run.tree.all_said(&run.hub.st.lock().unwrap().traces.files(id));
                        (!edited.is_empty()).then_some(edited)
                    }
                };
                self.critique_succeeded(run, &ctx, attempt_id, &of, ended, started_ms);
            }
        }
        Ok(())
    }

    /// Whether the lead was given a prompt since `since` (ms): it can change files beside the
    /// critique then, by commands no record names. Unreadable, it counts as given one.
    fn lead_took_turn(&self, run: &Run, since: i64) -> bool {
        let given = self.k.db.events_of_kinds_since(&run.hub.id, &[EventKind::SessionPrompt], since);
        janus_base::config::logged(given, "reading what the lead was told during a critique")
            .is_none_or(|evs| evs.iter().any(|e| e.subtask.is_none() && e.to() == Some(Actor::Lead)))
    }

    /// What attempt `id` starts from, read under one lock. The way the lead asked it to start
    /// (`reopen`) stays on the subtask until the attempt's session is open (`reopen_taken`): an
    /// attempt that fails before that leaves it to the next one.
    fn attempt_start(&self, run: &Run, id: &str) -> Result<AttemptStart> {
        let st = run.hub.st.lock().unwrap();
        let t = st.subtasks.iter().find(|t| t.def.id == id).context("subtask missing")?;
        let reopen = t.reopen.clone();
        let lang = run.hub.lang;
        let collaboration = janus_model::run::subtasks::owns_section(&t.def, lang);
        // What an upstream subtask hands this one: a line for the prompt and the handoff record.
        let (upstream, handoffs): (Vec<String>, Vec<Value>) = t
            .def
            .deps
            .iter()
            .filter_map(|d| st.subtasks.iter().find(|x| &x.def.id == d))
            .map(|u| upstream_entry(run, &st, u, lang))
            .unzip();
        let peers = st
            .subtasks
            .iter()
            .filter(|t| t.status() == SubtaskStatus::Running && t.def.id != id)
            .map(|t| format!("- {}「{}」· {}", t.def.id, t.def.title, run.hub.member_name(&t.member)))
            .collect();
        let (def, member) = (t.def.clone(), t.member.clone());
        drop(st);
        // One sent back with issues is to fix those; one the lead sends back, whatever its work
        // still has.
        let issues = match &reopen {
            Some(Reopen::Issues { ids }) => run.issues_for(id, ids),
            Some(Reopen::Retry { .. } | Reopen::Given { .. }) => {
                let left: Vec<String> = run.critiques.lock().unwrap().left_to(id).map(|i| i.id.clone()).collect();
                run.issue_text(&left)
            }
            None => String::new(),
        };
        Ok(AttemptStart {
            def,
            member,
            upstream,
            handoffs,
            last_error: self.db_last_error(&run.hub.id, id),
            collaboration,
            reopen,
            issues,
            peers,
        })
    }

    /// The attempt's session is open with what the lead asked for (`reopen`): a later automatic
    /// retry goes back into this session instead of starting it again. Left alone when the lead
    /// has since reopened the subtask once more.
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
                ev(EventKind::ContextHandoff, Actor::of(actor), zh!("{from} 的结果交给 {id}"))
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
        let critique = run.is_critique(id);
        let mut next = prompt;
        let mut round = 0;
        let mut asked = 0;
        // The question it waits with, kept through what it is told meanwhile that is no answer.
        let mut open: Option<Asked> = None;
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
                return Ok(Ending::by_person(self.take_handed(run, id, attempt_id), critique, lang));
            }
            // Under takeover the agent waits for the person; queued messages wait with it.
            if !ctl.held_by_person() && ctl.has_queued() {
                let batch =
                    self.sessions.take_queued(run, ctl, ctx, |k| zh!("把排队的 {k} 条消息作为新一轮发给 {member}"));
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
            let handed = self.take_handed(run, id, attempt_id);
            // What it hands in now, a result or another question, takes the place of what it asked.
            if handed.is_some()
                && let Some(before) = open.take()
            {
                self.sessions.withdraw(run, &before.key, id, n, "没有等回答就接着做了，撤回这个提问");
            }
            let q = match handed {
                None if open.is_some() => None,
                Some(Handed::Result { result, .. }) => return Ok(Ending::Submitted(result)),
                Some(Handed::Critique { report, .. }) => return Ok(Ending::Critiqued { report, skipped: false }),
                Some(Handed::Question { question, .. }) => Some(question),
                None if !reminded => {
                    reminded = true;
                    let prompt = match critique {
                        true => lang.pick(
                            "这一轮结束了，但你还没有交检查结论。用 report_issues 交，没有发现问题也要交，然后结束这一轮。",
                            "Your turn ended, but you have not handed in what you found. Hand it in with report_issues, also when you found nothing, then end your turn.",
                        ),
                        false => lang.pick(
                            "这一轮结束了，但你还没有交结果。做完了就用 submit 交结果；需要负责人决定就用 ask 提问。然后结束这一轮。",
                            "Your turn ended, but you have not handed in a result. If you are done, hand it in with submit; if you need the lead's decision, ask with ask. Then end your turn.",
                        ),
                    }
                    .to_string();
                    self.sessions.record_session_prompt(run, ctx, session.sid, PromptChannel::Fix, &prompt);
                    next = Some(prompt);
                    continue;
                }
                None if critique => {
                    return Err(NoResult(zh!("{member} 没有用 report_issues 交检查结论")).into());
                }
                None => return Err(NoResult(zh!("{member} 没有用 submit 交结果")).into()),
            };
            if let Some(q) = q {
                asked += 1;
                if asked > 4 {
                    return Err(NoResult(format!("这次尝试已经提问 {asked} 次，还没有交结果")).into());
                }
                open = Some(self.put_question(run, ctx, format!("q-{id}-{n}-{round}"), &q)?);
            } else {
                // The turn on what it was told is over; nothing else on record says so.
                let waits = status_ev(member, MemberStatus::WaitingForMember, StatusNote::StillAsking, 0);
                self.sessions.emit(run, waits.subtask(id).attempt(n));
            }
            let waits = open.as_mut().expect("asked, or still waiting");
            match self.await_answer(run, session, ctl, ctx, waits).await? {
                Heard::Answer(prompt) => {
                    open = None;
                    next = prompt;
                }
                Heard::Told(text) => next = Some(text),
            }
        }
    }

    /// The turn that started at `started` ended in `err`. A result `submit` took during it,
    /// or what `report_issues` did, stays handed in (the model API turned the closing request away, the agent process died):
    /// it was taken as it came in, and only the closing words were left. Not one from an earlier
    /// turn: the agent was still at work on it. The session says so; a cancel still ends the attempt.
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
        let handed = match self.take_handed(run, id, attempt_id) {
            Some(h @ (Handed::Result { at, .. } | Handed::Critique { at, .. })) if at >= started => h,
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
        Ok(match handed {
            handed if ctl.finishing() => Ending::by_person(Some(handed), run.is_critique(id), lang),
            Handed::Critique { report, .. } => Ending::Critiqued { report, skipped: false },
            Handed::Result { result, .. } => Ending::Submitted(result),
            Handed::Question { .. } => return Err(err),
        })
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

    /// Put the collaborator's question `q` on the board under `key`, for the lead to answer, or the person.
    fn put_question(&self, run: &Run, ctx: &Ctx<'_>, key: String, q: &AskArgs) -> Result<Asked> {
        let (id, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        let answer = self.sessions.wait_for(run, &key, ctx.owner(), Ask::Question)?;
        self.sessions.emit(
            run,
            ev(EventKind::QuestionAsked, Actor::of(ctx.member), clip(&q.question, 60))
                .subtask(id)
                .attempt(n)
                .to(Actor::Lead)
                .data(json!({
                    "key": key, "question": q.question, "options": q.options, "recommend": q.recommend,
                    "blocking": true
                })),
        );
        // The lead answers questions on the board (it reads them with `wait` or has them
        // pushed); while it is not there, they go to the person.
        let on_duty = run.lead_on_duty(&run.hub.st.lock().unwrap());
        if !on_duty {
            self.escalate_open_questions(run);
        }
        Ok(Asked { key, answer })
    }

    /// The answer to question `key`, as the collaborator reads it: from the lead or whoever dispatched the run in
    /// their own words, from the person as theirs.
    fn answer_words(&self, run: &Run, key: &str, answer: &str, note: &str) -> String {
        let lang = run.hub.lang;
        let events = self.k.db.events_of(&run.hub.id, EventKind::QuestionAnswered, 0);
        let events = janus_base::config::logged(events, "reading who answered a question").unwrap_or_default();
        let said = events.iter().rfind(|e| e.data.as_ref().is_some_and(|d| d["key"] == key));
        let agent = |e: &Event| e.data.as_ref().is_some_and(By::agent_said);
        let (who, theirs) = match said {
            Some(e) if e.actor() == Actor::Lead => {
                (lang.pick("负责人回答了你的问题", "The lead answered your question"), false)
            }
            Some(e) if agent(e) => (
                lang.pick(
                    "派出这个任务的 Agent 回答了你的问题",
                    "The Agent that dispatched this run answered your question",
                ),
                false,
            ),
            _ => (lang.pick("用户回答了你的问题", "The user answered your question"), true),
        };
        let mut words = answer.to_string();
        if !note.is_empty() {
            words.push_str(&tr!(lang, "\n补充说明：{note}", "\nNote: {note}"));
        }
        let colon = lang.pick("：", ":");
        let words = if theirs { words } else { quoted(&words) };
        tr!(
            lang,
            "{who}{colon}\n{words}\n请据此继续完成子任务。",
            "{who}{colon}\n{words}\nGo on with the subtask accordingly."
        )
    }

    /// Wait for the answer to the question that is `open`, from the lead or from the person on its card, or for what
    /// reaches the session meanwhile, whichever comes first. What the person writes there answers it; what the lead or
    /// Janus says does not, and the question stays open.
    async fn await_answer(
        &self,
        run: &Run,
        session: &PromptSession<'_>,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
        open: &mut Asked,
    ) -> Result<Heard> {
        let (id, n, member) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0), ctx.member);
        let Asked { key, answer } = open;
        let key = key.as_str();
        // The question card and the session both reach the same agent; whichever you use first wins.
        let _held = run.hub.held(&ctx.session(), n);
        loop {
            tokio::select! {
                answer = &mut *answer => {
                    let (answer, note) = match answer? {
                        Decision::Answer { answer, note } => (answer, note),
                        other => bail!("提问收到的不是回答：{other:?}"),
                    };
                    return Ok(Heard::Answer(Some(self.answer_words(run, key, &answer, &note))));
                }
                cmd = ctl.rx.recv() => {
                    // A message queued before it asked, sent now, answers it as one written now does.
                    let cmd = match cmd {
                        Some(Steer::Waiting(w)) => match self.sessions.take_waiting(run, ctl, ctx, w) {
                            Some(m) => Some(Steer::Message(m)),
                            None => continue,
                        },
                        cmd => cmd,
                    };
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
                        Some(Steer::Message(m) | Steer::Redirect(m)) if m.from != Sender::User => {
                            self.sessions.route_message(run, member, id, n, &m.id, Delivery::Prompt);
                            return Ok(Heard::Told(m.text));
                        }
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
                            self.sessions.emit(run, ev(EventKind::SessionTakenOver, Actor::User, zh!("接管 {} 的会话", run.hub.member_name(member))).subtask(id).attempt(n).to(Actor::of(member)));
                            "（转为人工接管，在会话中继续）".into()
                        }
                    };
                    // `via`: the person answered by writing in the session, not on the question's card.
                    self.sessions.emit(run, ev(EventKind::QuestionAnswered, Actor::User, format!("在会话中回答：{}", clip(&reply, 40))).subtask(id).to(Actor::of(member)).data(json!({ "key": key, "answer": reply, "via": "session" })));
                    return Ok(Heard::Answer(next));
                }
            }
        }
    }

    /// Record the result the session handed in, as it was handed in.
    fn result_submitted(&self, run: &Run, ctx: &Ctx<'_>, attempt_id: &str, result: &HandedIn) {
        let HandedIn { summary, unresolved, unchanged } = result;
        let unresolved: Vec<Value> = unresolved.iter().map(|f| json!({ "what": f.what, "basis": f.basis })).collect();
        let mut data = json!({ "attemptId": attempt_id, "summary": summary, "unresolved": unresolved });
        if !unchanged.is_empty() {
            data["unchanged"] = json!(unchanged);
        }
        self.sessions.emit(
            run,
            ev(EventKind::ResultSubmitted, Actor::of(ctx.member), format!("交结果：{}", clip(summary, 60)))
                .subtask(ctx.subtask.unwrap_or_default())
                .attempt(ctx.attempt.unwrap_or(0))
                .data(data),
        );
    }

    /// Settle the subtask with the attempt's result, unless the lead cancelled or retried it
    /// meanwhile, and put the result on the board with what the attempt cost. What it left
    /// unresolved goes on the run's list of issues first, found by whoever did the work.
    fn attempt_succeeded(
        self: &Arc<Self>,
        run: &Arc<Run>,
        ctx: &Ctx<'_>,
        attempt_id: &str,
        (result, sid): (HandedIn, String),
        started_ms: i64,
    ) {
        let (id, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        // The files it changed against its role: the lead sees where they differ, and what else is worth knowing (files outside it) as notes that need nothing.
        let (gaps, notes) = {
            let changed = run.git.then(|| run.tree.changed("HEAD"));
            let st = run.hub.st.lock().unwrap();
            st.subtasks
                .iter()
                .find(|t| t.def.id == id)
                .map(|t| {
                    let touched = st.traces.files(id);
                    let traces =
                        janus_model::run::traces::gaps(&run.tree, &t.def, &touched, changed.as_ref(), run.hub.lang);
                    (traces, janus_model::run::traces::notes(&st.traces.outside_files(id), run.hub.lang))
                })
                .unwrap_or_default()
        };
        // Issue ids are given one at a time.
        let _one_at_a_time = run.orchestrating.lock().unwrap();
        let current = settle_success(run, id, attempt_id, |t| {
            t.result = Some(result.summary.clone());
            t.trace_gaps = gaps.clone();
            t.trace_notes = notes.clone();
        });
        if !current {
            self.late_success(run, id, n, attempt_id);
            return;
        }
        let issues: Vec<String> = result
            .unresolved
            .iter()
            .filter(|f| run.critiques.lock().unwrap().issues.same(f).is_none())
            .map(|f| self.raise_issue(run, Actor::of(ctx.member), f, IssueKind::Gap, None))
            .collect();
        // The conclusion carries the result, so the app, the board and a resumed run read it from
        // this one event.
        let mut succeeded_data = json!({
            "attemptId": attempt_id, "summary": result.summary, "issues": issues, "unchanged": result.unchanged,
            "traceGaps": gaps, "traceNotes": notes,
        });
        self.add_cost(run, &mut succeeded_data, &sid, started_ms);
        let seq = self.sessions.emit(
            run,
            ev(EventKind::SubtaskSucceeded, Actor::Janus, format!("{id} 完成"))
                .subtask(id)
                .attempt(n)
                .data(succeeded_data),
        );
        if let Some(t) = Run::subtask_mut(&mut run.hub.st.lock().unwrap(), id) {
            t.success_recorded(seq);
        }
        // The event above is the fact; a failed bookkeeping write must not turn it into a retry.
        self.store_attempt_end(run, id, n, AttemptStatus::Succeeded, None);
    }

    /// What an attempt that began at `started_ms` cost in time, and how full its session `sid` is, in
    /// the event that ends it (`data`): the lead weighs a rework in the same session against starting
    /// afresh, and sees where the run's time goes.
    fn add_cost(&self, run: &Run, data: &mut Value, sid: &str, started_ms: i64) {
        data["durationMs"] = json!(now_ms().saturating_sub(started_ms));
        if let Some(c) = self.session_context(run, sid)
            && let Some(ratio) = c.ratio()
        {
            data["contextRatio"] = json!(ratio);
            data["contextUsed"] = json!(c.used);
            data["contextSize"] = json!(c.size);
        }
    }

    /// Attempt `n` of `id` ended well after the lead had cancelled or retried the subtask.
    fn late_success(&self, run: &Run, id: &str, n: i64, attempt_id: &str) {
        self.store_attempt_end(run, id, n, AttemptStatus::Cancelled, None);
        self.sessions.emit(
            run,
            ev(EventKind::AttemptLateResult, Actor::Janus, format!("忽略已过期 Attempt {attempt_id} 的成功结果"))
                .subtask(id)
                .attempt(n),
        );
    }

    /// Stop an attempt whose run was cancelled, even if the cancel reached it while it was not
    /// listening (between turns).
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

/// A question a collaborator waits with, and what brings its answer.
struct Asked {
    key: String,
    answer: Awaited,
}

/// What reached a collaborator that waits for an answer.
enum Heard {
    /// The answer, as its next prompt; none when it carries on without one.
    Answer(Option<String>),
    /// Something else, which its next turn is about: the question is still open.
    Told(String),
}

/// Settle subtask `id` as done with what `with` puts in it, in the same step as checking that attempt
/// `attempt_id` still owns it, so a cancel or retry by the lead in between is not overwritten.
/// Returns whether it did.
fn settle_success(run: &Run, id: &str, attempt_id: &str, with: impl FnOnce(&mut Subtask)) -> bool {
    let mut st = run.hub.st.lock().unwrap();
    let Some(t) = Run::subtask_mut(&mut st, id).filter(|t| t.on_attempt(attempt_id)) else { return false };
    t.set_phase(SubtaskPhase::Succeeded { seq: None });
    with(t);
    true
}

/// What upstream subtask `u` hands the subtask that uses its result: what it handed in, the lead's
/// revisions and where its work is, for the prompt, and the `context.handoff` record.
fn upstream_entry(run: &Run, st: &RunState, u: &Subtask, lang: Lang) -> (String, Value) {
    let summary = u.result.clone().unwrap_or_default();
    let files: Vec<String> = u.outputs.iter().map(|a| a.path.clone()).collect();
    let names: Vec<&str> = u.outputs.iter().map(|a| a.name.as_str()).collect();
    let amended = if u.amendments.is_empty() {
        String::new()
    } else {
        let amendments = quoted_under(&u.amendments.join("\n"), lang);
        tr!(
            lang,
            "\n  负责人修订了这个结论，以修订为准{amendments}",
            "\n  The lead amended this result; the amendment holds{amendments}"
        )
    };
    // Where to look, not only what it said: the files it changed, and which of them
    // others changed after it finished.
    let edited = run.tree.all_said(&st.traces.files(&u.def.id));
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
            format!("\n  {}", janus_model::run::traces::stale_note(&run.tree, &stale, lang))
        }
    );
    let (uid, title, member, status) = (&u.def.id, &u.def.title, &u.member, u.status());
    let outputs = if files.is_empty() { lang.pick("无", "none").into() } else { files.join(lang.pick("，", ", ")) };
    let said = quoted_under(&summary, lang);
    let line = tr!(
        lang,
        "- {uid} {title}（{member}，状态 {status}）{said}{amended}{traces}\n  输出：{outputs}",
        "- {uid} {title} ({member}, status {status}){said}{amended}{traces}\n  Outputs: {outputs}"
    );
    let handoff = json!({
        "from": u.def.id, "fromMember": u.member, "status": u.status(), "summary": summary, "outputs": names,
        "amendments": u.amendments, "files": edited,
        "stale": stale.iter().map(|(p, by)| json!({ "path": run.tree.said(p), "by": by.label(Lang::Zh) })).collect::<Vec<_>>()
    });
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
    let AttemptStart { def, collaboration, upstream, peers, last_error, reopen, issues, .. } = start;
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
            continued_prompt(def, n, reopen, issues, last_error.as_deref(), notes, lang)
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
            reopen.as_ref().map(|r| reopen_section(r, issues, lang)).unwrap_or_default(),
        ),
    }
}
