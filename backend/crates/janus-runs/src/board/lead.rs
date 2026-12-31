//! The lead's tools on the shared board: putting subtasks on it, waiting for it, correcting results
//! and asking whoever gave the run its work. What it says to a subtask already there, stopping one and
//! having one redone are in `rework`. Each tool's usage is in its description (`LeadTool::definition`).

use crate::Runs;
use crate::board::entries::*;
use crate::board::rework::*;
use crate::board::tools::*;
use crate::orchestrator::*;
use janus_agents::kinds::NativeWait;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::text::span;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_kernel::records::RecordsDb;
use janus_model::quote::quoted;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::run::status::SubtaskStatus;
use janus_model::run::subtasks::SubtaskDef;
use janus_model::session::SessionKey;
use janus_model::session::message::{Upstream, UpstreamChange};
use janus_model::session::status::MemberStatus;
use janus_model::tools::common::{AskArgs, read};
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// How long one `wait` call may hold: what it asks for, at most `max` seconds, the longest its
/// lead's agent lets an MCP call last (`BoardWait::limit_secs`).
pub fn wait_limit(args: &Value, max: u64) -> Duration {
    Duration::from_secs(args["timeout_sec"].as_u64().unwrap_or(max).clamp(1, max))
}

impl Runs {
    /// Validate an orchestration and, if it holds, put its new subtasks on the board for the scheduler and
    /// have the ones in `redo` done again. All of it is checked before any of it is done.
    pub fn board_orchestrate(self: &Arc<Self>, run: &Arc<Run>, args: &Value) -> std::result::Result<String, String> {
        let _one_at_a_time = run.orchestrating.lock().unwrap();
        let (defs, redo) = self.orchestration(run, args).map_err(|errors| {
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
            tr!(
                run.hub.lang,
                "编排没有通过校验，什么都没有开始：\n- {errors}",
                "The orchestration failed its check and nothing started:\n- {errors}"
            )
        })?;
        // What one call set going is one thing to the person.
        let call = janus_base::util::new_id("c-");
        // Before the new ones: one that depends on a subtask sent back is not to start on its old result. Each is
        // checked again as it is done: an attempt may have begun or ended since.
        let mut said: Vec<String> =
            redo.iter().map(|r| self.redo(run, r, Some(&call)).unwrap_or_else(|refused| refused)).collect();
        if !defs.is_empty() {
            match self.put_on_board(run, &defs, &call) {
                Err(failed) if said.is_empty() => return Err(failed),
                Ok(new) | Err(new) => said.push(new),
            }
        }
        Ok(said.join("\n"))
    }

    /// The new subtasks and those to be redone that `args` hold, or everything wrong with either.
    fn orchestration(&self, run: &Run, args: &Value) -> std::result::Result<(Vec<SubtaskDef>, Vec<Redo>), Vec<String>> {
        let lang = run.hub.lang;
        let (redo, mut errors) = Redo::read(args, lang);
        let full: Vec<Option<f64>> = redo.iter().map(|r| self.redo_too_full(run, r)).collect();
        let defs = {
            let st = run.hub.st.lock().unwrap();
            errors.extend(redo.iter().zip(full).filter_map(|(r, full)| r.refused(run, &st, full)));
            let back = returning(&st, redo.iter().map(|r| r.id.as_str()));
            errors.extend(back_clash(&st, &back, lang));
            // As the board is once those are open again.
            let board: Vec<(SubtaskDef, SubtaskStatus)> = st
                .subtasks
                .iter()
                .map(|t| {
                    let status = if back.contains(t.def.id.as_str()) { SubtaskStatus::Pending } else { t.status() };
                    let member = redo.iter().find(|r| r.id == t.def.id).and_then(|r| r.member.clone());
                    let member = member.unwrap_or_else(|| t.def.member.clone());
                    (SubtaskDef { member, ..t.def.clone() }, status)
                })
                .collect();
            validate_orchestration(run, &board, args).unwrap_or_else(|wrong| {
                errors.extend(wrong);
                vec![]
            })
        };
        errors.extend(self.continues_too_full(run, &defs));
        if errors.is_empty() && defs.is_empty() && redo.is_empty() {
            errors.push(tr!(lang, "subtasks 和 redo 至少写一个", "give subtasks, redo, or both"));
        }
        if errors.is_empty() { Ok((defs, redo)) } else { Err(errors) }
    }

    /// Put `defs`, checked, on the board for the scheduler.
    fn put_on_board(
        self: &Arc<Self>,
        run: &Arc<Run>,
        defs: &[SubtaskDef],
        call: &str,
    ) -> std::result::Result<String, String> {
        let subtasks: Vec<Value> = defs
            .iter()
            .map(|d| {
                let mut obj = json!({
                    "id": d.id, "title": d.title, "description": d.description, "deps": d.deps,
                    "accept": d.accept, "maxAttempts": d.max_attempts, "member": d.member,
                    "owns": d.owns, "critiqued": d.critiqued,
                });
                if let Some(c) = &d.continues {
                    obj["continues"] = json!(c);
                }
                obj
            })
            .collect();
        // The record comes first: subtasks go on the board only once their orchestration is in the
        // log, which is what a restart rebuilds the board from (FL-08).
        let n = run.hub.st.lock().unwrap().subtasks.len() + defs.len();
        let kept = self.sessions.emit_kept(
            run,
            ev(
                EventKind::OrchestrationAccepted,
                Actor::Lead,
                format!("编排通过校验：{} 个子任务写入看板，开始执行", defs.len()),
            )
            .data(json!({ "subtasks": subtasks, "total": n, "call": call })),
        );
        if kept.is_none() {
            return Err(tr!(
                run.hub.lang,
                "新的子任务没有写进事件日志（Janus 的数据库写入失败），所以没有生效，一个都没有开始。稍后把 subtasks 原样再交一次。",
                "The new subtasks were not written to the event log (Janus's database write failed), so they did not take effect and none of them started. Hand in the same subtasks again shortly."
            ));
        }
        {
            let mut st = run.hub.st.lock().unwrap();
            for d in defs {
                st.subtasks.push(Subtask::new(d.clone(), d.member.clone()));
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
    /// refused when it is submitted, as one to be redone is, so the lead writes the context it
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
        self.lead_left_approvals(run);
        self.board_wait_inner(run, args).await
    }

    async fn board_wait_inner(&self, run: &Run, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let limit = wait_limit(args, run.board_wait().limit_secs);
        let until = tokio::time::Instant::now() + limit;
        // A lead that waits in its own way is told how instead of being held; one told already
        // that calls again has not, and is held (`NativeWait`).
        let native = run.lead_waits_by();
        let told = native != NativeWait::Hold && run.lead_told();
        let tell = native != NativeWait::Hold && !told;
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
                    text.push_str(&self.native_wait(run, native));
                }
                if open && !called && !rests {
                    text.push_str(wait_again(run));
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
                        "{ids} 没有人做：用 orchestrate 的 redo 写明 member 另派，或者用 stop 取消。",
                        " Nobody does {ids}: give each to someone with redo of orchestrate, naming member, or cancel it with stop."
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
                text.push_str(&self.native_wait(run, native));
                run.tell_lead_rests(true);
                return Ok(text);
            }
            if timed_out {
                let (secs, pulse) = (limit.as_secs(), running_pulse(run, self.cfg.attempt_slots()));
                let mut text = if pulse.is_empty() {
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
                };
                text.push_str(wait_again(run));
                return Ok(text);
            }
            let _ = tokio::time::timeout_at(until, notified).await;
        }
    }

    /// What `wait` tells a lead that waits in its own way, after what the board holds. A Monitor
    /// reads the events file from the line after the last one there, so nothing written between
    /// this call and the Monitor's start is missed. The words name ToolSearch and say the goal goes
    /// on because a real lead without them kept calling `wait`: Monitor was a tool it had not loaded,
    /// and it thought its goal would not let it end its turn.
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

    /// The lead corrects the conclusion of a finished subtask. Subtasks that build on it hear about it:
    /// running ones right away, ones that have not started with their handoff. Finished ones are
    /// named in the reply so the lead can decide whether they need redoing.
    pub fn board_amend(self: &Arc<Self>, run: &Arc<Run>, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let subtask = args["subtask"].as_str().unwrap_or("").trim();
        let text = args["text"].as_str().unwrap_or("").trim();
        if text.is_empty() {
            return Err(tr!(lang, "text 不能为空", "text cannot be empty"));
        }
        if run.is_critique(subtask) {
            return Err(not_the_leads(lang, subtask));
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
                    "{subtask} 现在是「{status}」，没有可修订的结论：要它接着做或返工，用 send；不需要了，用 stop",
                    "{subtask} is {status}, so it has no conclusion to revise: to have it go on or redo it, use send; if it is not needed, use stop"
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
            &Upstream { subtask: subtask.into(), change: UpstreamChange::Amended },
            &tr!(
                lang,
                "负责人修订了上游子任务 {subtask} 的结论，以修订为准：\n{}",
                "The lead revised the conclusion of the upstream subtask {subtask}, and the revision stands:\n{}",
                quoted(text)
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

    /// The lead asks whoever gave the run its work: what dispatched it, or the person. It does not wait
    /// here: the answer comes back through `wait`, and the lead keeps working on what does not depend on
    /// it. What comes back says where the question went.
    pub fn board_ask_dispatcher(&self, run: &Arc<Run>, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let question = read::<AskArgs>(args, lang)?;
        let first = self.first_asked(&run.hub.id);
        let key = self.sessions.ask(&**run, &question, first.as_ref())?;
        let n = self.sessions.named(&run.hub.id, &key);
        let Some(first) = first else {
            return Ok(tr!(
                lang,
                "{n} 送到了用户的收件箱。用户回答之前，接着做不受影响的部分。",
                "{n} is in the user's inbox. Until they answer, go on with what does not depend on it."
            ));
        };
        self.ask_first(&run.hub.id, &key);
        let name = first.name;
        Ok(tr!(
            lang,
            "{n} 送给了派出这个任务的 {name}，它定不下来时转给用户。回答到之前，接着做不受影响的部分。",
            "{n} went to {name}, who dispatched this run; what it cannot settle goes to the user. Until the answer comes, go on with what does not depend on it."
        ))
    }
}

/// A subtask just put on the board, as `orchestrate` answers: who has it and what it waits for.
/// Its dependencies are the ones in effect, with the one `continues` adds, so a lead that left one
/// out sees it at once.
fn started(d: &SubtaskDef, lang: Lang) -> String {
    let deps = if d.deps.is_empty() {
        lang.pick("没有依赖", "no dependencies").to_string()
    } else {
        let deps = d.deps.join(lang.list_sep());
        tr!(lang, "依赖 {deps}", "depends on {deps}")
    };
    tr!(lang, "{}→{}（{deps}）", "{}→{} ({deps})", d.id, d.member)
}

/// What a held `wait` that comes back with subtasks still open adds where the end of the lead's
/// turn is its report (`Run::lead_turn_reports`): during its goal it was told to end its turn, and
/// that the goal goes on.
fn wait_again(run: &Run) -> &'static str {
    if !run.lead_turn_reports() {
        return "";
    }
    run.hub.lang.pick(
        "\n还有子任务没结束。现在没有进行中的目标，结束这一轮就是交付：要等它们的结果，再次调用 wait，不要用 Monitor，看过结果再结束这一轮。",
        "\nSubtasks are still open. No goal is active now, so ending this turn delivers it: to wait for their results call wait again, not Monitor, and end the turn once you have read them.",
    )
}

/// One-line live heartbeat per running subtask when `wait` times out, and how many wait to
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
    let critiques = run.critiques.lock().unwrap();
    let succeeded = |id: &String| st.subtasks.iter().any(|d| &d.def.id == id && d.ready_for_others(&critiques));
    let now_at = std::time::Instant::now();
    for t in st.subtasks.iter().filter(|t| t.status() == SubtaskStatus::Pending) {
        if run.unassigned(t) {
            nobodys += 1;
        } else if !critiques.waits_on(&t.def).iter().all(succeeded) {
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
