//! The lead's tools on the shared board: putting subtasks on it, waiting for it, answering,
//! sending work back, correcting or accepting results, cancelling, and handing decisions to the
//! person. Each tool's usage is in its description (`LeadTool::definition`).

use crate::Runs;
use crate::attempts::session::*;
use crate::board::entries::*;
use crate::board::tools::no_subtask;
use crate::board::tools::*;
use crate::lead::*;
use crate::orchestrator::prompts::*;
use crate::orchestrator::*;
use janus_agents::kinds::NativeWait;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::text::span;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::run::event_data::FailReason;
use janus_model::run::event_data::ReopenReason;
use janus_model::run::evidence::Verdict;
use janus_model::run::status::SubtaskStatus;
use janus_model::run::subtasks::SubtaskDef;
use janus_model::session::SessionKey;
use janus_model::session::delivery::Delivery;
use janus_model::session::status::MemberStatus;
use janus_session::Ask;
use janus_session::Decision;
use janus_session::Note;
use janus_session::Sender;
use janus_session::Steer;
use janus_session::acp::client::AcpConn;
use serde_json::Value;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

/// A message the lead sends a collaborator, with a prefix so the session and the record both show
/// who wrote it.
pub fn lead_reply(lang: Lang, text: &str) -> String {
    tr!(lang, "负责人：{text}", "The lead: {text}")
}

/// The subtasks that took a finished subtask's result (they depend on it): the ones running now, with
/// their session channel, the ones between two attempts, and the ones already finished on it.
/// Changing that result, by `amend` or by sending the subtask back with `retry`, leaves them on the
/// old one.
pub struct Takers {
    running: Vec<(String, String, mpsc::UnboundedSender<Steer>)>,
    /// Started on it, with no session open now (waiting to be tried again): the next attempt goes
    /// back into the old session, which has only the old result, so it is told with its notes.
    between: Vec<(String, String)>,
    done: Vec<String>,
}

/// How long one `wait` call may hold: what it asks for, at most `max` seconds, the longest its
/// lead's agent lets an MCP call last (`BoardWait::limit_secs`).
// @project-doc docs/interfaces/20261031-board_mcp.md#wait
pub fn wait_limit(args: &Value, max: u64) -> Duration {
    Duration::from_secs(args["timeout_sec"].as_u64().unwrap_or(max).clamp(1, max))
}

impl Takers {
    fn of(st: &RunSt, subtask: &str) -> Takers {
        let downstream: Vec<&Subtask> =
            st.subtasks.iter().filter(|x| x.def.deps.iter().any(|d| d == subtask)).collect();
        Takers {
            running: downstream
                .iter()
                .filter_map(|x| {
                    st.sessions
                        .get(&SessionKey::subtask(&x.def.id))
                        .map(|s| (x.def.id.clone(), x.member.clone(), s.steer.clone()))
                })
                .collect(),
            between: downstream
                .iter()
                .filter(|x| {
                    x.attempts > 0
                        && matches!(x.status(), SubtaskStatus::Pending | SubtaskStatus::Running)
                        && !st.sessions.contains_key(&SessionKey::subtask(&x.def.id))
                })
                .map(|x| (x.def.id.clone(), x.member.clone()))
                .collect(),
            done: downstream
                .iter()
                .filter(|x| x.status() == SubtaskStatus::Succeeded)
                .map(|x| x.def.id.clone())
                .collect(),
        }
    }

    fn ids(running: &[(String, String, mpsc::UnboundedSender<Steer>)], lang: Lang) -> String {
        running.iter().map(|r| r.0.as_str()).collect::<Vec<_>>().join(lang.list_sep())
    }
}

// @project-doc docs/interfaces/20261031-board_mcp.md#lead_tools
impl Runs {
    pub fn board_members(&self, run: &Run) -> String {
        let lang = run.hub.lang;
        let st = run.hub.st.lock().unwrap();
        let subtasks: Vec<String> = st
            .subtasks
            .iter()
            .map(|t| {
                let (it, member, status) = (titled(lang, &t.def.id, &t.def.title), &t.member, run.stands(t));
                tr!(lang, "- {it}· {member} · {status}", "- {it} · {member} · {status}")
            })
            .collect();
        drop(st);
        let collaborators = member_lines(run);
        let subtasks =
            if subtasks.is_empty() { lang.pick("（还没有）", "(none yet)").into() } else { subtasks.join("\n") };
        tr!(
            lang,
            "协作者：\n{collaborators}\n\n看板上的子任务：\n{subtasks}",
            "Collaborators:\n{collaborators}\n\nSubtasks on the board:\n{subtasks}"
        )
    }

    /// Validate an orchestration and, if it holds, put its subtasks on the board for the scheduler.
    pub fn board_orchestrate(self: &Arc<Self>, run: &Arc<Run>, args: &Value) -> std::result::Result<String, String> {
        let _one_at_a_time = run.orchestrating.lock().unwrap();
        let defs = {
            let st = run.hub.st.lock().unwrap();
            let board: Vec<(SubtaskDef, SubtaskStatus)> =
                st.subtasks.iter().map(|t| (t.def.clone(), t.status())).collect();
            validate_orchestration(run, &board, args)
        }
        .and_then(|defs| match self.continues_too_full(run, &defs) {
            errors if errors.is_empty() => Ok(defs),
            errors => Err(errors),
        });
        let defs = match defs {
            Ok(defs) => defs,
            Err(errors) => {
                self.sessions.emit(
                    run,
                    ev(
                        EventKind::OrchestrationRejected,
                        Actor::Lead,
                        format!("编排没有通过校验：{}", clip(&errors.join("；"), 120)),
                    )
                    .data(json!({ "errors": errors, "submitted": args })),
                );
                let errors = errors.join("\n- ");
                return Err(tr!(
                    run.hub.lang,
                    "编排没有通过校验，没有子任务开始：\n- {errors}",
                    "The orchestration failed its check and no subtask started:\n- {errors}"
                ));
            }
        };
        let subtasks: Vec<Value> = defs
            .iter()
            .map(|d| {
                let mut obj = json!({
                    "id": d.id, "title": d.title, "description": d.description, "deps": d.deps,
                    "accept": d.accept, "maxAttempts": d.max_attempts, "member": d.member,
                    "owns": d.owns, "verifies": d.verifies,
                });
                if let Some(c) = &d.continues {
                    obj["continues"] = json!(c);
                }
                obj
            })
            .collect();
        // The record comes first: subtasks go on the board only once their orchestration is in the
        // log, which is what a restart rebuilds the board from (FL-08).
        // @project-doc docs/interfaces/20261031-board_mcp.md#orchestrate
        let planned = run.hub.log.last_seq();
        let n = run.hub.st.lock().unwrap().subtasks.len() + defs.len();
        let kept = self.sessions.emit_kept(
            run,
            ev(
                EventKind::OrchestrationAccepted,
                Actor::Lead,
                format!("编排通过校验：{} 个子任务写入看板，开始执行", defs.len()),
            )
            .data(json!({ "subtasks": subtasks, "total": n, "plannedSeq": planned })),
        );
        if kept.is_none() {
            return Err(tr!(
                run.hub.lang,
                "编排没有写进事件日志（Janus 的数据库写入失败），所以没有生效，没有子任务开始。稍后重试同一份编排。",
                "The orchestration was not written to the event log (Janus's database write failed), so it did not take effect and no subtask started. Try the same orchestration again shortly."
            ));
        }
        {
            let mut st = run.hub.st.lock().unwrap();
            for d in &defs {
                st.subtasks.push(Subtask::new(d.clone(), d.member.clone(), planned));
            }
        }
        // After delivery the scheduler has returned; new work written in a conversation starts it again.
        self.ensure_driver(run);
        run.wake.notify_one();
        let started = defs.iter().map(|d| started(d, run.hub.lang)).collect::<Vec<_>>();
        let started = started.join(run.hub.lang.item_sep());
        Ok(tr!(run.hub.lang, "编排已写入看板：{started}。", "The orchestration is on the board: {started}."))
    }

    /// Each subtask in `defs` whose `continues` names a session already too full to go back into:
    /// refused when it is submitted, as `retry` refuses one, so the lead writes the context it
    /// needs into its description instead of finding out once it starts in a new session. A
    /// subtask that has not opened a session yet is checked when it starts.
    fn continues_too_full(&self, run: &Run, defs: &[SubtaskDef]) -> Vec<String> {
        let lang = run.hub.lang;
        defs.iter()
            .filter_map(|d| {
                let prev = d.continues.as_deref()?;
                let sid = self.last_subtask_session(&run.hub.id, prev, &self.assignee(run, prev))?;
                let (used, limit) = context_over(self.session_too_full(run, &sid)?);
                let id = &d.id;
                Some(tr!(
                    lang,
                    "子任务 {id}：continues 指向的 {prev} 的会话上下文已用了 {used}（超过 {limit}），不能续接。去掉 continues 新开会话，把它需要的上下文写进描述",
                    "Subtask {id}: the session of {prev}, named in continues, has used {used} of its context (over {limit}) and cannot be continued. Leave out continues for a new session, and put the context it needs into the description"
                ))
            })
            .collect()
    }

    /// Board entries for the lead since it last looked, waiting up to the given time for some.
    /// The watchdog does not count the wait as the lead's silence.
    pub async fn board_wait(&self, run: &Run, args: &Value) -> std::result::Result<String, String> {
        struct WaitGuard<'a>(&'a Run);
        impl Drop for WaitGuard<'_> {
            fn drop(&mut self) {
                self.0.hub.st.lock().unwrap().lead.waits -= 1;
            }
        }
        run.hub.st.lock().unwrap().lead.waits += 1;
        let _guard = WaitGuard(run);
        let _held = run.hub.held(&SessionKey::Lead, 0);
        self.board_wait_inner(run, args).await
    }

    async fn board_wait_inner(&self, run: &Run, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let wait = run.board_wait();
        let limit = wait_limit(args, wait.limit_secs);
        let until = tokio::time::Instant::now() + limit;
        // A lead that waits in its own way is told how instead of being held; one told already
        // that calls again has not, and is held (`NativeWait`).
        let told = run.lead_told();
        let tell = wait.native != NativeWait::Hold && !told;
        // The lead's session this call came from. A call left over from a session that broke off
        // (its request not dropped yet) must not take what the reopened session is to read from
        // where it left off (`lead_read_to`), so it ends once another session is the lead's.
        let session = run.hub.st.lock().unwrap().sessions.get(&SessionKey::Lead).map(|s| Arc::downgrade(&s.conn));
        let ours = |st: &RunSt| {
            session
                .as_ref()
                .is_none_or(|w| st.sessions.get(&SessionKey::Lead).is_some_and(|s| w.ptr_eq(&Arc::downgrade(&s.conn))))
        };
        // A message steered in after the lead's last call ended reaches the agent only when this
        // call returns, like one steered in while it waits.
        let from = run.hub.st.lock().unwrap().lead.called_at;
        let steered =
            from > 0 && self.k.db.events(&run.hub.id, from).map_err(|e| format!("{e:#}"))?.iter().any(steered_to_lead);
        // Where the board stood when the call began: a message routed before it went into the
        // lead's turn already, or waits for the turn to end.
        let mut began: Option<i64> = None;
        loop {
            let notified = run.board_wake.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let cursor = {
                let st = run.hub.st.lock().unwrap();
                if !ours(&st) {
                    return Err(tr!(
                        lang,
                        "负责人的会话已经结束，这次等待作废。",
                        "The lead's session has ended; this wait no longer counts."
                    ));
                }
                st.lead.cursor
            };
            let events = self.k.db.events(&run.hub.id, cursor).map_err(|e| format!("{e:#}"))?;
            let last = events.last().map(|e| e.seq).unwrap_or(cursor);
            let mut entries = vec![];
            let mut urgent = false;
            // A message for the lead, or the person taking its session over: the agent reads the
            // message, or ends its turn for the person, only once this call returns.
            let since = *began.get_or_insert(last);
            if events.iter().any(|e| e.seq > since && voids_board_wait(e)) {
                // The agent dropped this call with its turn: what the board holds stays unread.
                return Err(tr!(
                    lang,
                    "你的这一轮被用户打断，这次等待作废。",
                    "The person stopped your turn; this wait no longer counts."
                ));
            }
            let called = steered || events.iter().any(|e| e.seq > since && calls_lead(e));
            for e in &events {
                if let Some(entry) = board_entry(run, e) {
                    entries.push(entry);
                    urgent |= ends_board_wait(e);
                }
            }
            let (open, cancelled) = {
                let st = run.hub.st.lock().unwrap();
                (run.going_on(&st), st.cancelled())
            };
            let timed_out = tell || tokio::time::Instant::now() >= until || cancelled;
            // The entries are this call's only if no other read of the board (a parallel `wait`,
            // a push) took them meanwhile; otherwise it reads again from where that one left off.
            let take = |st: &mut RunSt| {
                let mine = st.lead.cursor == cursor && ours(st);
                if mine {
                    st.lead.cursor = last;
                }
                mine
            };
            // Entries that only inform wait for one that needs the lead, or for the timeout.
            if called || (!entries.is_empty() && (urgent || !open || timed_out)) {
                if !take(&mut run.hub.st.lock().unwrap()) {
                    continue;
                }
                self.keep_lead_read(run, last);
                let mut text = if entries.is_empty() {
                    String::new()
                } else {
                    let entries = entries.join("\n");
                    tr!(lang, "看板上的新消息：\n{entries}", "New on the board:\n{entries}")
                };
                let pulse = if open && !urgent && !called {
                    running_pulse(run, self.cfg.attempt_slots())
                } else {
                    String::new()
                };
                if !pulse.is_empty() {
                    text.push_str(&tr!(lang, "\n子任务实时进展：\n{pulse}", "\nLive progress of subtasks:\n{pulse}"));
                }
                if called {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(lang.pick(
                        "有发给你的消息，这次调用返回后就会读到。",
                        "There is a message for you; you read it once this call returns.",
                    ));
                }
                // Something to act on wakes the lead; only the start of a wait tells it to rest.
                let rests = open && !urgent && !called && (tell || told);
                if rests {
                    text.push('\n');
                    text.push_str(&self.native_wait(run, wait.native));
                }
                run.tell_lead_rests(rests);
                return Ok(text);
            }
            if entries.is_empty() {
                if !take(&mut run.hub.st.lock().unwrap()) {
                    continue;
                }
                if last != cursor {
                    self.keep_lead_read(run, last);
                }
            }
            if !open {
                run.tell_lead_rests(false);
                let waits: Vec<String> = {
                    let st = run.hub.st.lock().unwrap();
                    st.subtasks.iter().filter(|t| run.unassigned(t)).map(|t| t.def.id.clone()).collect()
                };
                let mut text = tr!(
                    lang,
                    "看板上没有新消息，也没有在执行或等待的子任务。",
                    "Nothing new on the board, and no subtask running or waiting."
                );
                if !waits.is_empty() {
                    let ids = waits.join(lang.list_sep());
                    text.push_str(&tr!(
                        lang,
                        "{ids} 没有人做：用 janus.retry 带上 member 另派，或者取消。",
                        " Nobody does {ids}: give each to someone with janus.retry and member, or cancel it."
                    ));
                }
                return Ok(text);
            }
            if timed_out && (tell || told) {
                // Told now, or told again after holding it: the lead rests until the board wakes it.
                let pulse = running_pulse(run, self.cfg.attempt_slots());
                let mut text = if pulse.is_empty() {
                    tr!(
                        lang,
                        "看板上没有新消息，子任务仍在进行。",
                        "Nothing new on the board; subtasks are still going."
                    )
                } else {
                    tr!(
                        lang,
                        "看板上没有新消息。子任务实时进展：\n{pulse}",
                        "Nothing new on the board. Live progress of subtasks:\n{pulse}"
                    )
                };
                text.push('\n');
                text.push_str(&self.native_wait(run, wait.native));
                run.tell_lead_rests(true);
                return Ok(text);
            }
            if timed_out {
                let (secs, pulse) = (limit.as_secs(), running_pulse(run, self.cfg.attempt_slots()));
                return Ok(if pulse.is_empty() {
                    tr!(
                        lang,
                        "{secs} 秒内看板上没有新消息，子任务仍在进行。",
                        "Nothing new on the board in {secs} s; subtasks are still going."
                    )
                } else {
                    tr!(
                        lang,
                        "{secs} 秒内看板上没有新消息。子任务实时进展：\n{pulse}",
                        "Nothing new on the board in {secs} s. Live progress of subtasks:\n{pulse}"
                    )
                });
            }
            let _ = tokio::time::timeout_at(until, notified).await;
        }
    }

    /// What `wait` tells a lead that waits in its own way, after what the board holds. A Monitor
    /// reads the events file from the line after the last one there, so nothing written between
    /// this call and the Monitor's start is missed.
    fn native_wait(&self, run: &Run, native: NativeWait) -> String {
        let lang = run.hub.lang;
        match native {
            NativeWait::Hold => String::new(),
            NativeWait::Sleep => lang.pick(
                "现在没有要你处理的事。用你的 sleep 工具睡一段长时间（例如 12 小时），不要再调用 wait：有子任务完成、需要你处理的消息或有人找你时，Janus 会把消息发进你的会话叫醒你。",
                "Nothing needs you now. Use your sleep tool for a long time (12 hours, say) instead of calling wait again: when a subtask finishes, something needs you or someone writes to you, Janus sends it into your session and wakes you.",
            ).to_string(),
            NativeWait::Monitor if run.lead_monitors() => lang.pick(
                "现在没有要你处理的事。你的 Monitor 还在盯着看板的事件文件，直接结束这一轮，不要再调用 wait；结束这一轮不会结束目标，目标仍在进行。有子任务完成或需要你处理的消息时，Janus 会把看板消息写进文件叫醒你。",
                "Nothing needs you now. Your Monitor still watches the board's events file: end your turn instead of calling wait again; ending the turn does not end the goal, which stays active. When a subtask finishes or something needs you, Janus writes the board messages there and you are woken.",
            ).to_string(),
            NativeWait::Monitor => {
                let file = self.sessions.dirs(run).lead_events();
                let next = std::fs::read(&file).map_or(0, |b| b.iter().filter(|&&c| c == b'\n').count()) + 1;
                let cmd = format!("tail -n +{next} -F '{}'", file.display());
                tr!(
                    lang,
                    "现在没有要你处理的事。用 Monitor 运行 `{cmd}`（timeout_ms 设为 1800000；Monitor 还没加载时先用 ToolSearch 加载它），然后结束这一轮，不要再调用 wait。结束这一轮不会结束目标，目标仍在进行：有子任务完成或需要你处理的消息时，Janus 把看板消息写进这个文件，你会被叫醒；Monitor 到期时调用 wait 重新挂上。",
                    "Nothing needs you now. Run `{cmd}` with Monitor (timeout_ms 1800000; if Monitor is not loaded yet, load it with ToolSearch first), then end your turn instead of calling wait again. Ending the turn does not end the goal, which stays active: when a subtask finishes or something needs you, Janus writes the board messages to that file and you are woken; when the Monitor expires, call wait to set it up again."
                )
            }
        }
    }

    /// The lead answers a collaborator's question, or adds instructions to its subtask.
    pub fn board_reply(&self, run: &Arc<Run>, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let subtask = args["subtask"].as_str().unwrap_or("").trim();
        let text = args["text"].as_str().unwrap_or("").trim();
        if text.is_empty() {
            return Err(tr!(lang, "text 不能为空", "text cannot be empty"));
        }
        let (member, question, live) = {
            let st = run.hub.st.lock().unwrap();
            let Some(t) = st.subtasks.iter().find(|t| t.def.id == subtask) else {
                return Err(no_subtask(lang, subtask));
            };
            if run.unassigned(t) {
                return Err(tr!(
                    lang,
                    "做 {subtask} 的人已经离开队伍，消息没有人收。用 janus.retry 带上 member 交给别人，要说的写进 note。",
                    "Whoever did {subtask} left the team, so nobody gets the message. Give it to someone with janus.retry and member, with what you want to say in note."
                ));
            }
            let session = SessionKey::subtask(subtask);
            let question = st
                .pending
                .iter()
                .find(|(_, p)| p.ask == Ask::Question && p.owner.session == session)
                .map(|(k, _)| k.clone());
            (t.member.clone(), question, st.sessions.get(&session).map(|s| s.steer.clone()))
        };
        if let Some(key) = question {
            let said = ev(EventKind::QuestionAnswered, Actor::Lead, format!("负责人回答：{}", clip(text, 40)))
                .subtask(subtask)
                .to(Actor::of(&member))
                .data(json!({ "key": key, "answer": text }));
            self.sessions
                .resolve(run, &key, said, Decision::Answer { answer: text.to_string(), note: String::new() })
                .map_err(|e| format!("{e:#}"))?;
            return Ok(tr!(
                lang,
                "已回答 {subtask} 的提问，{member} 会接着做。",
                "Answered {subtask}'s question; {member} carries on."
            ));
        }
        let status = run
            .hub
            .st
            .lock()
            .unwrap()
            .subtasks
            .iter()
            .find(|t| t.def.id == subtask)
            .map(|t| t.status())
            .unwrap_or(SubtaskStatus::Pending);
        if live.is_none() && status.terminal() {
            // A reply to a finished subtask would otherwise wait for whatever this agent does next.
            let status = status.label_in(lang);
            return Err(tr!(
                lang,
                "{subtask} 已经结束（{status}），消息不会送达。要它接着做，用 janus.retry。",
                "{subtask} has ended ({status}), so the message would not arrive. To have it go on, use janus.retry."
            ));
        }
        let msg = self.sessions.post_message(run, Sender::Lead, &member, subtask, &lead_reply(lang, text), &[]);
        match live {
            Some(tx) => {
                tx.send(Steer::Redirect(msg))
                    .map_err(|_| tr!(lang, "{subtask} 的会话刚刚结束", "{subtask}'s session has just ended"))?;
                Ok(tr!(lang, "已发给正在执行 {subtask} 的 {member}。", "Sent to {member}, working on {subtask}."))
            }
            None => {
                self.sessions.route_message(run, &member, subtask, 0, &msg.id, Delivery::Next);
                run.hub.st.lock().unwrap().notes.entry(member.clone()).or_default().push(Note::new(msg, subtask));
                Ok(tr!(
                    lang,
                    "{subtask} 现在没有在执行，{member} 下一次开始工作时收到。",
                    "{subtask} is not running now; {member} gets it the next time it starts work."
                ))
            }
        }
    }

    /// The lead runs an ended subtask again: a failed or cancelled one, or a finished one it sends
    /// back for rework; or gives it to someone else (`member`), also one that has not started. It names the session the next attempt starts in, and may hand over the
    /// findings of a verification (`from`) and a note for this round. The verifications of the
    /// subtask, and `from`, check its new result again once it is done. Subtasks blocked on it start
    /// once it succeeds.
    // @project-doc docs/domains/20261031-run_lifecycle.md#retry
    pub fn board_retry(self: &Arc<Self>, run: &Arc<Run>, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let subtask = args["subtask"].as_str().unwrap_or("").trim();
        let text = |k: &str| args[k].as_str().map(str::trim).filter(|s| !s.is_empty());
        let description = text("description");
        let note = text("note");
        let from = text("from");
        let to = text("member");
        let label = tr!(lang, "子任务 {subtask}", "Subtask {subtask}");
        let team = collaborators(run);
        if let Some(m) = to.filter(|m| !team.iter().any(|c| c == m)) {
            return Err(not_collaborator(&label, m, &team, lang));
        }
        let accept = args["accept"].is_array().then(|| strings(&args["accept"]));
        if accept.as_ref().is_some_and(|a| a.is_empty()) {
            return Err(tr!(
                lang,
                "accept 不能是空数组；不传则沿用原来的",
                "accept cannot be an empty array; leave it out to keep the current criteria"
            ));
        }
        let Some(session) = text("session").and_then(SessionChoice::parse) else {
            return Err(tr!(lang, "session 必填：continue 或 new", "session is required: continue or new"));
        };
        // Its own session too full to go back into: refused here, so the lead knows the next attempt
        // starts without that context and writes what it needs into the note.
        let too_full = match session {
            SessionChoice::Continue => self
                .last_subtask_session(&run.hub.id, subtask, &self.assignee(run, subtask))
                .and_then(|sid| self.session_too_full(run, &sid)),
            SessionChoice::New => None,
        };
        let (reverify, given): (Vec<String>, Option<&str>) = {
            let mut st = run.hub.st.lock().unwrap();
            let Some(t) = st.subtasks.iter().find(|t| t.def.id == subtask) else {
                return Err(no_subtask(lang, subtask));
            };
            let given = to.filter(|m| *m != t.member);
            match given {
                None if run.hub.member(&t.member).is_none() => {
                    let choices = team.join(lang.list_sep());
                    return Err(tr!(
                        lang,
                        "做 {subtask} 的人已经离开队伍：用 member 写明交给谁，可选：{choices}",
                        "Whoever did {subtask} left the team: say in member who gets it; choose from: {choices}"
                    ));
                }
                None if !t.status().terminal() => {
                    let status = t.status().label_in(lang);
                    return Err(tr!(
                        lang,
                        "{subtask} 现在是「{status}」，还没有结束；要补充指示请用 janus.reply",
                        "{subtask} is {status} and has not ended; to add instructions, use janus.reply"
                    ));
                }
                Some(_) if t.status() == SubtaskStatus::Running => {
                    return Err(tr!(
                        lang,
                        "{subtask} 正在执行，不能直接换人：先用 janus.cancel 停下它，再用 janus.retry 带上 member",
                        "{subtask} is running and cannot change hands: stop it with janus.cancel first, then use janus.retry with member"
                    ));
                }
                Some(_) if session == SessionChoice::Continue => {
                    return Err(tr!(
                        lang,
                        "{subtask} 换人做，回不到原来的会话：session 填 new，要他知道的写进 note",
                        "{subtask} goes to someone else, who cannot go back into the earlier session: use session new, with what they need to know in note"
                    ));
                }
                None | Some(_) => {}
            }
            if let Some(m) = given {
                let of = |id: &str| st.subtasks.iter().find(|x| x.def.id == id);
                if let Some(target) = t.def.verifies.as_deref().filter(|v| of(v).is_some_and(|x| x.member == m)) {
                    return Err(janus_model::run::subtasks::checks_own_work(&label, target, m, lang));
                }
                let checks = |v: &&Subtask| {
                    v.def.verifies.as_deref() == Some(subtask)
                        && v.member == m
                        && v.status() != SubtaskStatus::SkippedByDecision
                };
                if let Some(v) = st.subtasks.iter().find(checks) {
                    let label = tr!(lang, "子任务 {}", "Subtask {}", v.def.id);
                    return Err(janus_model::run::subtasks::checks_own_work(&label, subtask, m, lang));
                }
            }
            if let Some(ratio) = too_full {
                let (used, limit) = context_over(ratio);
                return Err(tr!(
                    lang,
                    "{subtask} 原来的会话上下文已用了 {used}（超过 {limit}），不能续接，改用 session=\"new\"。",
                    "{subtask}'s own session has used {used} of its context (over {limit}) and cannot be continued; use session=\"new\"."
                ));
            }
            if let Some(v) = from {
                let Some(vt) = st.subtasks.iter().find(|x| x.def.id == v) else {
                    return Err(tr!(
                        lang,
                        "from 指向的子任务 {v} 不存在",
                        "from names subtask {v}, which does not exist"
                    ));
                };
                if vt.verdict().is_none() {
                    return Err(tr!(
                        lang,
                        "from 要指向一个已经给出判定的独立验证子任务，{v} 不是",
                        "from must name an independent verification that has given its verdict; {v} is not one"
                    ));
                }
                if v == subtask {
                    return Err(tr!(lang, "from 不能是 {subtask} 自己", "from cannot be {subtask} itself"));
                }
                // `from` checks the reworked result after it, so `subtask` must not wait on `from`.
                let deps: HashMap<&str, &[String]> =
                    st.subtasks.iter().map(|x| (x.def.id.as_str(), x.def.deps.as_slice())).collect();
                if janus_model::run::subtasks::upstream_of(subtask, &deps).contains(v) {
                    return Err(tr!(
                        lang,
                        "{subtask} 依赖 {v}，{v} 不能在 {subtask} 返工之后再复审它；去掉 from，或返工 {v} 验证的子任务",
                        "{subtask} depends on {v}, so {v} cannot review it again after the rework; drop from, or rework the subtask {v} verifies"
                    ));
                }
            }
            // What comes back to work (the subtask, and what the lead's `cancel` dropped only because
            // of it) must not own files with an open subtask it may run alongside: the check
            // `orchestrate` makes, which a subtask handed out while this one was finished passed.
            let returning: HashSet<&str> = {
                let mut ids = HashSet::from([subtask]);
                let mut queue = vec![subtask];
                while let Some(up) = queue.pop() {
                    for t in st.subtasks.iter().filter(|t| t.skipped_because() == Some(up)) {
                        if ids.insert(t.def.id.as_str()) {
                            queue.push(t.def.id.as_str());
                        }
                    }
                }
                ids
            };
            let open: Vec<&SubtaskDef> = st
                .subtasks
                .iter()
                .filter(|t| !t.status().terminal() || returning.contains(t.def.id.as_str()))
                .map(|t| &t.def)
                .collect();
            let deps: HashMap<&str, &[String]> =
                st.subtasks.iter().map(|x| (x.def.id.as_str(), x.def.deps.as_slice())).collect();
            if let Some((x, y, shared)) =
                janus_model::run::subtasks::owns_clashes(&open, &returning, &deps).into_iter().next()
            {
                let (back, other) = if returning.contains(x) { (x, y) } else { (y, x) };
                let files = shared.join(lang.pick("、", ", "));
                return Err(tr!(
                    lang,
                    "{back} 重新执行后会和还没结束的 {other} 同时改 {files}（都在两者的 owns 里）：等 {other} 结束后再返工，或者先取消它",
                    "Run again, {back} would change {files} at the same time as {other}, which has not ended (both own them): rework it once {other} ends, or cancel {other} first"
                ));
            }
            // Verifications of the subtask's old result, and the one whose findings it takes, check
            // the new result again.
            let reverify: Vec<String> = st
                .subtasks
                .iter()
                .filter(|v| v.status() == SubtaskStatus::Succeeded)
                .filter(|v| v.def.verifies.as_deref() == Some(subtask) || Some(v.def.id.as_str()) == from)
                .map(|v| v.def.id.clone())
                .collect();
            let t = Run::subtask_mut(&mut st, subtask).expect("found above");
            // A new run of the subtask brings a new conclusion; earlier corrections were about the old one.
            let (from, note) = (from.map(str::to_owned), note.map(str::to_owned));
            match given {
                Some(m) => t.give_to(m, from, note),
                None => {
                    let revised = description.is_some() || accept.is_some();
                    t.reopen(Reopen::Retry { session, from, note, revised });
                }
            }
            if let Some(i) = description {
                t.def.description = i.to_string();
            }
            if let Some(a) = &accept {
                t.def.accept = a.clone();
            }
            for id in &reverify {
                Run::subtask_mut(&mut st, id).expect("listed above").reverify(subtask);
            }
            (reverify, given)
        };
        // Subtasks the lead's `cancel` dropped only because of this one come back with it (and theirs
        // with them); a subtask the lead cancelled by name stays cancelled.
        let mut revived: Vec<(String, String)> = vec![];
        {
            let mut st = run.hub.st.lock().unwrap();
            let mut queue = vec![subtask.to_string()];
            while let Some(up) = queue.pop() {
                for t in st.subtasks.iter_mut().filter(|t| t.skipped_because() == Some(up.as_str())) {
                    t.set_phase(SubtaskPhase::Pending);
                    t.retry_base = t.attempts;
                    revived.push((t.def.id.clone(), up.clone()));
                    queue.push(t.def.id.clone());
                }
            }
        }
        let reason = if given.is_some() { ReopenReason::Reassigned } else { ReopenReason::LeadRetry };
        let mut data = json!({ "reason": reason.as_str(), "session": session.as_str() });
        if let Some(m) = given {
            data["member"] = json!(m);
        }
        if let Some(i) = description {
            data["description"] = json!(i);
        }
        if let Some(a) = &accept {
            data["accept"] = json!(a);
        }
        if let Some(v) = from {
            data["from"] = json!(v);
        }
        if let Some(n) = note {
            data["note"] = json!(n);
        }
        let how = match session {
            SessionChoice::Continue => "在原会话中",
            SessionChoice::New => "在新会话中",
        };
        let given = given.map(|m| run.hub.member_name(m));
        let title = match (&given, from) {
            (Some(name), Some(v)) => format!("负责人把 {subtask} 交给 {name}，按 {v} 的意见做"),
            (Some(name), None) => format!("负责人把 {subtask} 交给 {name}"),
            (None, Some(v)) => format!("负责人要求 {subtask} 按 {v} 的意见{how}返工"),
            (None, None) => format!("负责人要求 {subtask} {how}重新执行"),
        };
        self.sessions.emit(run, ev(EventKind::SubtaskReopened, Actor::Lead, title).subtask(subtask).data(data));
        for id in &reverify {
            self.sessions.emit(
                run,
                ev(EventKind::SubtaskReopened, Actor::Janus, format!("{subtask} 返工，{id} 在它完成后重新验证"))
                    .subtask(id)
                    .data(json!({ "reason": ReopenReason::TargetReworked.as_str(), "target": subtask })),
            );
        }
        for (id, up) in &revived {
            self.sessions.emit(
                run,
                ev(EventKind::SubtaskReopened, Actor::Janus, format!("{up} 重新执行，因它取消的 {id} 恢复等待"))
                    .subtask(id)
                    .data(json!({ "reason": ReopenReason::UpstreamRetry.as_str(), "upstream": up })),
            );
        }
        self.ensure_driver(run);
        run.wake.notify_one();
        let sep = lang.list_sep();
        let never_opened = session == SessionChoice::Continue
            && self.last_subtask_session(&run.hub.id, subtask, &self.assignee(run, subtask)).is_none();
        let mut reply = match (&given, session) {
            (Some(name), _) => tr!(
                lang,
                "{subtask} 交给了 {name}，会在新会话中开始。",
                "{subtask} is {name}'s now and starts in a new session."
            ),
            (None, SessionChoice::Continue) if never_opened => tr!(
                lang,
                "{subtask} 之前没有开过会话，会在新会话中重新执行。",
                "{subtask} never opened a session, so it runs again in a new one."
            ),
            (None, SessionChoice::Continue) => {
                tr!(lang, "{subtask} 会在原会话中重新执行。", "{subtask} runs again in its own session.")
            }
            (None, SessionChoice::New) => {
                tr!(lang, "{subtask} 会在新会话中重新执行。", "{subtask} runs again in a new session.")
            }
        };
        if !reverify.is_empty() {
            let ids = reverify.join(sep);
            reply.push_str(&tr!(lang, "它完成后 {ids} 重新验证。", " Once it is done, {ids} verify it again."));
        }
        if !revived.is_empty() {
            let ids = revived.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(sep);
            reply.push_str(&tr!(lang, "因它被取消的 {ids} 也恢复了。", " {ids}, cancelled because of it, are back."));
        }
        // What already took the old result: a running one is told the work under it is changing
        // (it may share files with the rework), a finished one is the lead's to redo or keep.
        let takers = Takers::of(&run.hub.st.lock().unwrap(), subtask);
        let heard = self.tell_takers(
            run,
            &takers,
            &tr!(
                lang,
                "上游子任务 {subtask} 正在返工，它的结果和改过的文件可能会变，用到时先读最新内容。必须等它返工完才能继续时，用 janus.ask 问负责人。",
                "The upstream subtask {subtask} is being reworked; its result and the files it changed may change, so read the latest content where you use them. If you cannot go on until the rework is done, ask the lead with janus.ask."
            ),
        );
        let Takers { running, done, .. } = takers;
        if !running.is_empty() {
            let ids = Takers::ids(&running, lang);
            reply.push_str(&tr!(
                lang,
                "{ids} 正在基于 {subtask} 的旧结果执行，已告诉它们上游在返工，它们可能和返工改同一批文件。",
                " {ids} are running on {subtask}'s old result and were told of the rework; they may change the same files as the rework."
            ));
        }
        reply.push_str(&heard);
        if !done.is_empty() {
            let ids = done.join(sep);
            reply.push_str(&tr!(
                lang,
                "{ids} 已经基于 {subtask} 的旧结果完成。",
                " {ids} already finished on {subtask}'s old result."
            ));
        }
        Ok(reply)
    }

    /// `amend` on a subtask that failed its acceptance check: the lead accepts the result it handed
    /// in. The subtask counts as done; the failure stays on record as a risk, with `reason`. What
    /// waited on it, and verifications reopened on it, start: after a delivery no driver is left
    /// to start them, so one is started as `retry` does.
    fn accept_result(
        self: &Arc<Self>,
        run: &Arc<Run>,
        subtask: &str,
        reason: &str,
    ) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let kinds = [EventKind::SubtaskFailed, EventKind::ResultSubmitted];
        let events = self.k.db.events_of_kinds(&run.hub.id, &kinds).map_err(|e| format!("{e:#}"))?;
        let mine =
            |kind: EventKind| events.iter().rev().find(|e| e.kind() == kind && e.subtask.as_deref() == Some(subtask));
        let failed = mine(EventKind::SubtaskFailed)
            .filter(|e| e.data.as_ref().is_some_and(|d| d["reason"] == FailReason::Verification.as_str()));
        let submitted = mine(EventKind::ResultSubmitted).filter(|r| failed.is_some_and(|f| r.seq < f.seq));
        let (Some(failed), Some(submitted)) = (failed, submitted) else {
            return Err(tr!(
                lang,
                "{subtask} 不是没通过验收的子任务，没有可以接受的结果",
                "{subtask} did not fail its acceptance check, so there is no result to accept"
            ));
        };
        let d = submitted.data.clone().unwrap_or_default();
        // The accepted result keeps the checks and handoff, so its evidence methods are still shown.
        let mut result = result_from_json(&d);
        let error = failed.data.as_ref().and_then(|d| d["error"].as_str()).unwrap_or("验证失败").to_string();
        result.risks.push(format!("{error}；负责人接受了结果：{reason}"));
        {
            // Checked and settled in one step, so a retry or cancel in between is not overwritten.
            let mut st = run.hub.st.lock().unwrap();
            let Some(t) = Run::subtask_mut(&mut st, subtask).filter(|t| t.status() == SubtaskStatus::Failed) else {
                return Err(tr!(lang, "{subtask} 已经不在失败状态", "{subtask} is no longer failed"));
            };
            t.set_phase(SubtaskPhase::Succeeded { seq: None });
            t.result = Some(result.clone());
        }
        let mut event_data = json!({
            "summary": result.summary, "evidence": result.evidence, "risks": result.risks,
            "checks": result.checks, "acceptedBy": Actor::Lead, "reason": reason
        });
        if let Some(h) = &result.handoff {
            event_data["handoff"] = json!(h);
        }
        let seq = self.sessions.emit(
            run,
            ev(EventKind::SubtaskSucceeded, Actor::Lead, format!("负责人接受 {subtask} 的结果：{}", clip(reason, 60)))
                .subtask(subtask)
                .attempt(submitted.attempt.unwrap_or(0))
                .data(event_data),
        );
        if let Some(t) = Run::subtask_mut(&mut run.hub.st.lock().unwrap(), subtask) {
            t.success_recorded(seq);
        }
        self.recheck_verifications(run, subtask, submitted.attempt.unwrap_or(0), seq);
        self.ensure_driver(run);
        run.wake.notify_one();
        Ok(tr!(lang, "已接受 {subtask} 的结果。", "Accepted {subtask}'s result."))
    }

    /// `subtask` has a new result (attempt `n`, recorded at `seq`). A verification's conclusion is
    /// about one result of its target, so: verifications of `subtask` that concluded before this result
    /// check it again, and when `subtask` is itself a verification whose attempt began before its
    /// target's current result, or whose target is being reworked, it checks again once the target
    /// is done. Each is reopened as the lead's `retry` reopens one (`target.reworked`), so a restart
    /// rebuilds it, and its conclusion on the earlier result stays in the log.
    // @project-doc docs/domains/20261031-goal_mode.md#team_structure
    pub fn recheck_verifications(&self, run: &Arc<Run>, subtask: &str, n: i64, seq: i64) {
        let starts = self.k.db.events_of(&run.hub.id, EventKind::AttemptStarted, 0);
        let started = janus_base::config::logged(starts, "reading when a subtask started")
            .unwrap_or_default()
            .iter()
            .rfind(|e| e.subtask.as_deref() == Some(subtask) && e.attempt == Some(n))
            .map_or(0, |e| e.seq);
        let reopened: Vec<(String, String)> = {
            let mut st = run.hub.st.lock().unwrap();
            let mut stale: Vec<(String, String)> = st
                .subtasks
                .iter()
                .filter(|v| v.def.verifies.as_deref() == Some(subtask) && v.def.id != subtask)
                .filter(|v| v.success_seq().is_some_and(|s| s < seq))
                .map(|v| (v.def.id.clone(), subtask.to_string()))
                .collect();
            let own = st.subtasks.iter().find(|t| t.def.id == subtask).and_then(|t| t.def.verifies.clone());
            if let Some(target) = own
                && let Some(tt) = st.subtasks.iter().find(|t| t.def.id == target)
                && (tt.status() != SubtaskStatus::Succeeded || tt.success_seq().is_none_or(|s| s > started))
            {
                stale.push((subtask.to_string(), target));
            }
            for (id, target) in &stale {
                Run::subtask_mut(&mut st, id).expect("listed above").reverify(target);
            }
            stale
        };
        for (id, target) in &reopened {
            self.sessions.emit(
                run,
                ev(
                    EventKind::SubtaskReopened,
                    Actor::Janus,
                    format!("{id} 的结论针对 {target} 之前的结果，在 {target} 的新结果上重新验证"),
                )
                .subtask(id)
                .data(json!({ "reason": ReopenReason::TargetReworked.as_str(), "target": target })),
            );
        }
        if !reopened.is_empty() {
            run.wake.notify_one();
        }
    }

    /// Tell the running subtasks that took a result it changed, as a notice from Janus into their
    /// current turn.
    /// Tell the takers of a changed result: a running one in its turn, one between attempts with
    /// a note its next attempt reads. Returns what the lead is told about who heard.
    fn tell_takers(&self, run: &Arc<Run>, takers: &Takers, text: &str) -> String {
        let lang = run.hub.lang;
        let text = format!("[Janus] {text}");
        for (id, member, tx) in &takers.running {
            let msg = self.sessions.post_message(run, Sender::Janus, member, id, &text, &[]);
            let _ = tx.send(Steer::Redirect(msg));
        }
        for (id, member) in &takers.between {
            let msg = self.sessions.post_message(run, Sender::Janus, member, id, &text, &[]);
            self.sessions.route_message(run, member, id, 0, &msg.id, Delivery::Next);
            run.hub.st.lock().unwrap().notes.entry(member.clone()).or_default().push(Note::new(msg, id));
        }
        if takers.between.is_empty() {
            return String::new();
        }
        let ids = takers.between.iter().map(|b| b.0.as_str()).collect::<Vec<_>>().join(lang.list_sep());
        tr!(
            lang,
            "{ids} 在两次尝试之间，下次尝试开始时收到。",
            " {ids}, between attempts, get it when the next one starts."
        )
    }

    /// The lead corrects the conclusion of a finished subtask. Subtasks that build on it hear about it:
    /// running ones right away, ones that have not started with their handoff. Finished ones are
    /// named in the reply so the lead can decide whether they need redoing. With `accept`, the lead
    /// accepts the result of a subtask that failed its acceptance check instead (`accept_result`); a
    /// subtask in the other state is refused, not taken for what the lead did not say. A verification
    /// is never amended: its verdict changes only when it verifies again.
    pub fn board_amend(self: &Arc<Self>, run: &Arc<Run>, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let subtask = args["subtask"].as_str().unwrap_or("").trim();
        let text = args["text"].as_str().unwrap_or("").trim();
        if text.is_empty() {
            return Err(tr!(lang, "text 不能为空", "text cannot be empty"));
        }
        let (status, refused) = {
            let st = run.hub.st.lock().unwrap();
            let t = st.subtasks.iter().find(|t| t.def.id == subtask);
            (t.map(|t| t.status()), t.and_then(|t| janus_model::run::subtasks::amend_refused(&t.def, lang)))
        };
        if let Some(why) = refused {
            return Err(why);
        }
        // Which of the two it is, the lead says (`accept`); the subtask's state only has to agree.
        let accept = args["accept"].as_bool().unwrap_or(false);
        match (status, accept) {
            (Some(SubtaskStatus::Failed), true) => return self.accept_result(run, subtask, text),
            (Some(SubtaskStatus::Failed), false) => {
                return Err(tr!(
                    lang,
                    "{subtask} 失败了，没有可修订的结论：没通过验收核对的，核对后要接受它的结果时带上 accept: true；否则用 janus.retry 返工或 janus.cancel 取消",
                    "{subtask} failed, so it has no conclusion to revise: if it failed its acceptance check and you find its result acceptable, pass accept: true; otherwise rework it with janus.retry or cancel it with janus.cancel"
                ));
            }
            (Some(SubtaskStatus::Succeeded), true) => {
                return Err(tr!(
                    lang,
                    "{subtask} 已经完成，没有要接受的结果；要修订它的结论，去掉 accept",
                    "{subtask} is already finished, so there is no result to accept; to revise its conclusion, leave out accept"
                ));
            }
            _ => {}
        }
        let takers = {
            let mut st = run.hub.st.lock().unwrap();
            let Some(t) = Run::subtask_mut(&mut st, subtask) else {
                return Err(no_subtask(lang, subtask));
            };
            if t.status() != SubtaskStatus::Succeeded {
                let status = t.status().label_in(lang);
                return Err(tr!(
                    lang,
                    "{subtask} 现在是「{status}」：只能修订已完成子任务的结论，或接受没通过验收核对的结果；还在执行的用 janus.reply",
                    "{subtask} is {status}: only a finished subtask's conclusion can be revised, or the result of one that failed its acceptance check accepted. For one still running, use janus.reply"
                ));
            }
            t.amendments.push(text.to_string());
            Takers::of(&st, subtask)
        };
        self.sessions.emit(
            run,
            ev(EventKind::ResultAmended, Actor::Lead, format!("负责人修订 {subtask} 的结论：{}", clip(text, 60)))
                .subtask(subtask)
                .data(json!({ "text": text })),
        );
        let heard = self.tell_takers(
            run,
            &takers,
            &tr!(
                lang,
                "负责人修订了上游子任务 {subtask} 的结论，以修订为准：{text}",
                "The lead revised the conclusion of the upstream subtask {subtask}, and the revision stands: {text}"
            ),
        );
        let Takers { running, done, .. } = takers;
        let mut out = tr!(lang, "已修订 {subtask} 的结论。", "Revised {subtask}'s conclusion.");
        if !running.is_empty() {
            let ids = Takers::ids(&running, lang);
            out.push_str(&tr!(lang, "正在执行的 {ids} 已收到。", " The running {ids} got it."));
        }
        out.push_str(&heard);
        if !done.is_empty() {
            let ids = done.join(lang.list_sep());
            out.push_str(&tr!(lang, "{ids} 已经基于旧结论完成。", " {ids} already finished on the old conclusion."));
        }
        Ok(out)
    }

    /// The lead drops subtasks it no longer needs; subtasks that depend on them are dropped too.
    /// A running one is stopped.
    pub fn board_cancel(&self, run: &Arc<Run>, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let reason = args["reason"].as_str().unwrap_or("").trim().to_string();
        let wanted = strings(&args["subtasks"]);
        if wanted.is_empty() {
            return Err(tr!(lang, "subtasks 不能为空", "subtasks cannot be empty"));
        }
        let (dropped, conns) = {
            let mut st = run.hub.st.lock().unwrap();
            if let Some(missing) = wanted.iter().find(|id| !st.subtasks.iter().any(|t| &t.def.id == *id)) {
                return Err(no_subtask(lang, missing));
            }
            let mut dropped: Vec<(String, Option<String>)> = vec![];
            let mut queue: Vec<(String, Option<String>)> = wanted.iter().map(|id| (id.clone(), None)).collect();
            while let Some((id, because)) = queue.pop() {
                let t = Run::subtask_mut(&mut st, &id).unwrap();
                if matches!(t.status(), SubtaskStatus::Succeeded | SubtaskStatus::SkippedByDecision)
                    || dropped.iter().any(|(d, _)| d == &id)
                {
                    continue;
                }
                t.set_phase(SubtaskPhase::SkippedByDecision { because: because.clone() });
                dropped.push((id.clone(), because));
                for d in st.subtasks.iter().filter(|x| x.def.deps.contains(&id)) {
                    queue.push((d.def.id.clone(), Some(id.clone())));
                }
            }
            let conns: Vec<Arc<AcpConn>> = dropped
                .iter()
                .filter_map(|(id, _)| st.sessions.remove(&SessionKey::subtask(id)).map(|s| s.conn))
                .collect();
            (dropped, conns)
        };
        for conn in conns {
            tokio::spawn(async move { conn.kill().await });
        }
        for (id, because) in &dropped {
            let text = match because {
                Some(dep) => format!("{id} 依赖的 {dep} 被负责人取消，一并取消"),
                None => format!("负责人取消 {id}：{}", if reason.is_empty() { "不再需要" } else { &reason }),
            };
            self.sessions.emit(
                run,
                ev(EventKind::SubtaskSkippedByDecision, Actor::Lead, text)
                    .subtask(id)
                    .data(json!({ "reason": reason, "dependency": because })),
            );
        }
        run.wake.notify_one();
        // Concluded verifications that did not pass stay as they are, named whether or not
        // anything else was cancelled with them: the lead must not take them for cleared.
        let stands: Vec<String> = {
            let st = run.hub.st.lock().unwrap();
            st.subtasks
                .iter()
                .filter(|t| {
                    wanted.contains(&t.def.id)
                        && t.status() == SubtaskStatus::Succeeded
                        && matches!(t.verdict(), Some(Verdict::Rejected | Verdict::Inconclusive))
                })
                .map(|t| t.def.id.clone())
                .collect()
        };
        let stands = (!stands.is_empty()).then(|| {
            let ids = stands.join(lang.list_sep());
            tr!(
                lang,
                "{ids} 的独立验证已完成，原判定保留，取消不能撤销它。",
                "{ids}: the independent verification is complete and its verdict stands; cancelling cannot undo it."
            )
        });
        if dropped.is_empty() {
            return match stands {
                Some(stands) => Err(stands),
                None => Ok(tr!(
                    lang,
                    "这些子任务都已经结束，没有需要取消的。",
                    "These subtasks have all ended; nothing to cancel."
                )),
            };
        }
        let ids = dropped.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(lang.list_sep());
        let mut reply = tr!(lang, "已取消：{ids}。", "Cancelled: {ids}.");
        if let Some(stands) = stands {
            reply.push_str(lang.pick("", " "));
            reply.push_str(&stands);
        }
        Ok(reply)
    }

    /// The lead hands the person a decision only they can make. It does not wait here: the answer
    /// comes back through `wait`, and the lead keeps working on what does not depend on it.
    pub fn board_ask_user(&self, run: &Arc<Run>, args: &Value) -> std::result::Result<String, String> {
        self.sessions.escalate(&**run, args)?;
        Ok(tr!(run.hub.lang, "已交给用户。", "Handed to the user."))
    }
}

/// A subtask just put on the board, as `orchestrate` answers: who has it and what it waits for.
/// Its dependencies are the ones in effect, with those `verifies` and `continues` added, so a lead
/// that left one out sees it at once.
fn started(d: &SubtaskDef, lang: Lang) -> String {
    let deps = if d.deps.is_empty() {
        lang.pick("没有依赖", "no dependencies").to_string()
    } else {
        let deps = d.deps.join(lang.list_sep());
        tr!(lang, "依赖 {deps}", "depends on {deps}")
    };
    tr!(lang, "{}→{}（{deps}）", "{}→{} ({deps})", d.id, d.member)
}

/// A session's context share `ratio` and the limit for continuing in it, as percentages.
fn context_over(ratio: f64) -> (String, String) {
    (format!("{:.0}%", ratio * 100.0), format!("{:.0}%", CONTINUE_CONTEXT_LIMIT * 100.0))
}

/// One-line live heartbeat per running subtask when `janus.wait` times out, and how many wait to
/// start and on what; `cap` is how many subtasks the run works on at once.
fn running_pulse(run: &Run, cap: usize) -> String {
    let now = now_ms();
    let watches: HashMap<SessionKey, (i64, MemberStatus, String)> = run
        .hub
        .watch
        .lock()
        .unwrap()
        .iter()
        .map(|(k, w)| (k.clone(), (w.started_ms, w.phase, w.last_tool.clone())))
        .collect();
    let lang = run.hub.lang;
    let st = run.hub.st.lock().unwrap();
    let mut lines = vec![];
    for t in st.subtasks.iter().filter(|t| t.status() == SubtaskStatus::Running) {
        let who = run.hub.member_name(&t.member);
        let edited = st.traces.files(&t.def.id).len();
        let detail = match watches.get(&SessionKey::subtask(&t.def.id)) {
            Some((started, phase, tool)) => {
                let elapsed = span((now - *started).max(0), lang);
                let tool_part = if tool.is_empty() {
                    String::new()
                } else {
                    let tool = clip(tool, 40);
                    tr!(lang, "（{tool}）", " ({tool})")
                };
                let phase = phase.label_in(lang);
                tr!(lang, "{phase}{tool_part}，已运行 {elapsed}", "{phase}{tool_part}, running for {elapsed}")
            }
            None => lang.pick("正在启动会话", "starting its session").to_string(),
        };
        let files_part = if edited > 0 {
            tr!(lang, "，已改 {edited} 个文件", ", {edited} files changed")
        } else {
            String::new()
        };
        let it = titled(lang, &t.def.id, &t.def.title);
        lines.push(tr!(lang, "- {it}· {who}：{detail}{files_part}", "- {it} · {who}: {detail}{files_part}"));
    }
    // What keeps each waiting subtask from starting: an upstream subtask, its automatic retry's
    // moment, or a free slot (the run's cap, or its assignee busy with another subtask).
    let (mut upstream, mut retrying, mut queued, mut nobodys) = (0, 0, 0, 0);
    let succeeded = |id: &String| st.subtasks.iter().any(|d| &d.def.id == id && d.status() == SubtaskStatus::Succeeded);
    let now_at = std::time::Instant::now();
    for t in st.subtasks.iter().filter(|t| t.status() == SubtaskStatus::Pending) {
        if run.unassigned(t) {
            nobodys += 1;
        } else if !t.def.deps.iter().all(succeeded) {
            upstream += 1;
        } else if !t.due(now_at) {
            retrying += 1;
        } else {
            queued += 1;
        }
    }
    if queued > 0 {
        lines.push(tr!(
            lang,
            "- 另有 {queued} 个子任务依赖已满足、在排队：同时最多进行 {cap} 个子任务，同一个协作者一次做一个",
            "- {queued} more subtasks are ready and queued: at most {cap} subtasks are in progress at once, and a collaborator does one at a time"
        ));
    }
    if nobodys > 0 {
        lines.push(tr!(
            lang,
            "- 另有 {nobodys} 个子任务没有人做，等你另派",
            "- {nobodys} more subtasks have nobody to do them until you give them to someone"
        ));
    }
    if upstream > 0 {
        lines.push(tr!(
            lang,
            "- 另有 {upstream} 个子任务在等上游完成",
            "- {upstream} more subtasks wait for upstream subtasks"
        ));
    }
    if retrying > 0 {
        lines.push(tr!(
            lang,
            "- 另有 {retrying} 个子任务在等 Janus 自动重试",
            "- {retrying} more subtasks wait for Janus to retry them"
        ));
    }
    lines.join("\n")
}
