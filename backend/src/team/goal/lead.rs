//! The lead: its goal session, its collaboration text, the board pushed into it, how a round after delivery
//! ends, and recording what goes into a session.

use crate::agent::agent_kind::InstructionChannel;
use crate::agent::run::model::events::EventKind;
use crate::agent::run::model::events::PromptChannel;
use crate::agent::run::model::status::MemberStatus;
use crate::agent::run::model::status::RunKind;
use crate::agent::run::model::status::RunStatus;
use crate::agent::run::model::status::StatusNote;
use crate::agent::run::model::status::SubtaskStatus;
use crate::agent::run::orchestrator::changes::*;
use crate::agent::run::orchestrator::conversation::*;
use crate::agent::run::orchestrator::mcp_server::*;
use crate::agent::run::orchestrator::messages::Batch;
use crate::agent::run::orchestrator::prompts::*;
use crate::agent::run::orchestrator::*;
use crate::app::App;
use crate::base::lang::{Lang, tr};
use crate::base::text::clip;
use crate::store::db::Event;
use crate::team::goal::board_entries::*;
use crate::team::goal::report::*;
use crate::team::goal::resume::*;
use crate::team::memory::MemoryAccess;
use anyhow::Result;
use serde_json::Value;
use serde_json::json;
use std::collections::HashSet;
use std::sync::Arc;

/// What Janus puts in a session's system layer before the person's standing instructions.
#[derive(Clone, Copy)]
pub(crate) enum SystemPart {
    /// How to work with Janus and the other members: the lead's collaboration text, a collaborator's rules. A goal's,
    /// a Loop's and a consolidation's sessions get it; a chat has the digital employee's instructions alone.
    Collaboration,
    /// A chat reopened: its recent exchanges, so the new session knows the conversation.
    History,
    /// The digital employee's own standing instructions.
    Instructions,
}

impl SystemPart {
    fn channel(self) -> PromptChannel {
        match self {
            SystemPart::Collaboration => PromptChannel::Collaboration,
            SystemPart::History => PromptChannel::History,
            SystemPart::Instructions => PromptChannel::Instructions,
        }
    }
}

impl PromptChannel {
    /// A prompt in the lead's session: a slash command starts a goal, anything else follows up.
    pub(crate) fn of_lead_prompt(prompt: &str) -> PromptChannel {
        if starts_goal(prompt) { PromptChannel::Goal } else { PromptChannel::Followup }
    }

    fn label(self) -> &'static str {
        match self {
            PromptChannel::Goal => "向负责人发送目标提示",
            PromptChannel::Followup => "向负责人发送继续提示",
            PromptChannel::Board => "把看板上需要处理的消息推给负责人",
            PromptChannel::GoalCheck => "问负责人目标是否已经完成",
            PromptChannel::Resume => "告诉负责人编排器重启过，接着推进目标",
            PromptChannel::Fix => "提醒 Agent 交结果",
            // Recorded by `record_system`, which names them by what it put in.
            PromptChannel::Collaboration | PromptChannel::History | PromptChannel::Instructions => {
                "向 Agent 注入系统层"
            }
        }
    }
}

impl App {
    /// Goal mode: the lead pursues the goal in its own session (Claude Code and Codex `/goal`) and
    /// does it alone or brings in its collaborators. Bringing them in means submitting an orchestration
    /// (subtasks, assignees, dependencies) through Janus's MCP tools; Janus validates it, runs it
    /// with the same scheduler as a plan, and the shared board carries everything in between.
    // @project-doc docs/domains/20261031-goal_mode.md#lead_session
    pub(crate) async fn goal(self: &Arc<Self>, run: &Arc<Run>, resumed: bool) -> Result<()> {
        let token = random_token()?;
        {
            let mut st = run.hub.st.lock().unwrap();
            st.lead.phase = LeadPhase::Pursuing;
            // Changes already in the directory are not this run's: a subtask's diff starts from here.
            if run.git && st.last_diff.is_empty() {
                st.last_diff = working_diff(&run.hub.workdir, "HEAD", &[]);
            }
            // Continuing: the restarted lead is told the board so far; `wait` brings only what is new.
            if resumed {
                st.lead.cursor = run.hub.log.last_seq();
            }
            if st.mcp_token.is_empty() {
                st.mcp_token = token;
            }
        }
        self.set_status(run, RunStatus::Running);
        // Where the board stood when Janus stopped, taken before the scheduler starts subtasks again.
        let board = match resumed {
            true => Some(LeadResume {
                board: board_on_resume(run, &self.db.events(&run.hub.id, 0)?),
                broke: BrokeOff::Restart,
            }),
            false => None,
        };
        let (app, r) = (self.clone(), run.clone());
        tokio::spawn(async move { app.push_loop(&r).await });
        let (app, r) = (self.clone(), run.clone());
        tokio::spawn(async move {
            let mut outcome = app.lead_goal(&r, board).await;
            // A lead whose session broke off before the goal was done goes back into it, as after a
            // restart, after a pause for whatever made it fail (a dropped connection, an error from
            // the provider). It gives up when it fails again without having done anything since.
            // @project-doc docs/domains/20261031-goal_mode.md#failures_in_goal_mode
            let mut since = None;
            while let Err(err) = &outcome {
                if r.hub.st.lock().unwrap().cancelled() || err.downcast_ref::<Cancelled>().is_some() {
                    return;
                }
                let worked = since.is_none_or(|seq| app.lead_worked_since(&r, seq));
                let again = worked
                    && err.downcast_ref::<GoalRefused>().is_none()
                    && !r.hub.st.lock().unwrap().lead.phase.ended();
                let error = format!("{err:#}");
                let text = if again {
                    format!(
                        "负责人的会话异常结束：{}。{} 秒后回到它的会话继续推进目标",
                        clip(&error, 120),
                        app.cfg.retry_after.as_secs()
                    )
                } else {
                    format!("负责人的会话异常结束：{}", clip(&error, 120))
                };
                app.emit(
                    &r,
                    ev(EventKind::LeadFailed, "janus", text)
                        .data(json!({ "error": error, "next": if again { "reopen" } else { "stop" } })),
                );
                if !again {
                    break;
                }
                tokio::time::sleep(app.cfg.retry_after).await;
                if r.hub.st.lock().unwrap().cancelled() {
                    return;
                }
                since = Some(r.hub.log.last_seq());
                // It is told where the board stands now; `wait` brings only what happens next.
                r.hub.st.lock().unwrap().lead.cursor = r.hub.log.last_seq();
                outcome = match app.db.events(&r.hub.id, 0) {
                    Ok(events) => {
                        let board = board_on_resume(&r, &events);
                        app.lead_goal(&r, Some(LeadResume { board, broke: BrokeOff::Failure(error) })).await
                    }
                    Err(err) => Err(err),
                };
            }
            if r.hub.st.lock().unwrap().cancelled() {
                return;
            }
            let done = match outcome {
                Ok(text) => LeadPhase::Ready(app.lead_report(&r, &text)),
                Err(err) if err.downcast_ref::<Cancelled>().is_some() => return,
                Err(err) => LeadPhase::Failed(format!("{err:#}")),
            };
            // The lead sets this when its first goal completes, while the session stays open for
            // conversation. Do not replace the delivered summary with a later chat reply.
            let first = {
                let mut st = r.hub.st.lock().unwrap();
                if !st.lead.phase.ended() {
                    st.lead.phase = done;
                    true
                } else {
                    false
                }
            };
            if first {
                app.lead_off_turn(&r);
            } else {
                // The conversation after delivery ended (the agent exited): nothing listens in
                // this run any more, so it leaves memory once no driver is left, and the next
                // message reopens it as a conversation (`resume_run`) with what waited for it.
                app.forget_once_idle(&r).await;
            }
            r.lead_nudge.notify_one();
            r.wake.notify_one();
        });
        self.execute(run).await
    }

    /// A delivered or accepted run in a worktree that has work since its last merge-back: a turn of
    /// the lead's conversation changed files or made commits (the person asked for more) that are
    /// not on the branch, so it is delivered again, which merges them. Questions about the result
    /// leave the delivery as it was.
    // @project-doc docs/domains/20261031-run_lifecycle.md#delivery_conditions
    fn changed_since_delivery(&self, run: &Run) -> bool {
        if !matches!(run.hub.st.lock().unwrap().status, RunStatus::Delivered | RunStatus::Accepted) {
            return false;
        }
        match &run.worktree {
            Some(_) => self.moved_on_since_merge(&run.hub.id, &run.base_ref),
            // No Git to ask: the lead's own edits since the delivery, from its tool calls.
            None => {
                let since = self.last_delivery_seq(&run.hub.id);
                !run.hub.st.lock().unwrap().traces.lead_edited_since(since).is_empty()
            }
        }
    }

    /// The seq of the run's last delivery; 0 before the first one.
    pub(crate) fn last_delivery_seq(&self, run_id: &str) -> i64 {
        crate::base::config::logged(self.db.latest_event(run_id, EventKind::RunDelivered), "reading the last delivery")
            .flatten()
            .map_or(0, |e| e.seq)
    }

    /// A turn that is not a new goal delivers the run again when it worked on files after a
    /// delivery, handed out or sent back subtasks since, or resolved what stopped bringing its
    /// result back.
    // @project-doc docs/domains/20261031-run_lifecycle.md#delivery_conditions
    fn delivers_again(&self, run: &Run) -> bool {
        self.merge_stop(&run.hub.id).is_some()
            || self.changed_since_delivery(run)
            || self.collaborators_worked_since_delivery(run)
    }

    /// Subtasks handed out or sent back since the last delivery: their results are this round's,
    /// and from then on in the round the lead only manages.
    pub(crate) fn collaborators_worked_since_delivery(&self, run: &Run) -> bool {
        let since = self.last_delivery_seq(&run.hub.id);
        [EventKind::OrchestrationAccepted, EventKind::SubtaskReopened].into_iter().any(|kind| {
            crate::base::config::logged(self.db.events_of(&run.hub.id, kind, since), "reading the round's subtasks")
                .is_some_and(|e| !e.is_empty())
        })
    }

    /// A turn of the lead ended: keep what the whole run changed so far, before a delivery lists
    /// it. Failing to read it only costs the Run page that diff.
    pub(crate) fn run_changes_after_turn(&self, run: &Run) {
        if let Err(err) = self.record_run_changes(run) {
            crate::base::config::log(format!("run {}: could not save the run's changes: {err:#}", run.hub.id));
        }
    }

    /// The one way the lead leaves a turn, whether it finished it or its session ended. Once
    /// nobody reads the board (`RunSt::lead_on_duty`), a collaborator still waiting on the lead
    /// waits on the person instead. The questions the lead handed the person stay open
    /// (`Pending::outlives_session`): their answers reach it as messages (`answer`).
    // @project-doc docs/domains/20261031-goal_mode.md#question_routing
    pub(crate) fn lead_off_turn(&self, run: &Run) {
        let off_duty = {
            let mut st = run.hub.st.lock().unwrap();
            st.main.set_in_turn(false);
            !st.lead_on_duty()
        };
        if run.kind == RunKind::Goal {
            run.hub.watch.lock().unwrap().remove(&SessionKey::Lead);
        }
        if off_duty {
            self.escalate_open_questions(run);
        }
        // The scheduler may have waited for this turn to end (`LeadPhase`).
        run.wake.notify_one();
    }

    /// While the lead's session lasts: whenever the board gets something the lead has to act on,
    /// wait a moment for more, then push it all into the lead's running turn (`push_board`).
    pub(crate) async fn push_loop(&self, run: &Run) {
        loop {
            run.lead_nudge.notified().await;
            {
                let st = run.hub.st.lock().unwrap();
                // A session that ended after its goal ends the pushes; before the goal ends the
                // session may not be open yet.
                if st.cancelled() || (st.lead.phase.ended() && st.main.sid().is_none()) {
                    return;
                }
            }
            tokio::time::sleep(PUSH_SETTLE).await;
            self.push_board(run);
        }
    }

    /// The lead hears about questions, failures, stalls, blockers, conflicts and the person's
    /// answers while it works on something else, instead of only on its next `wait`. Everything
    /// new on the board since it last looked goes in as one message steered into its turn, and
    /// counts as seen. Only for a lead whose agent takes steering: queued until its turn ends,
    /// the message would hide those entries from `wait` in the meantime. Nothing is pushed while
    /// the lead is inside `wait`, which hands it the same entries.
    // @project-doc docs/domains/20261031-goal_mode.md#board_push
    pub(crate) fn push_board(&self, run: &Run) {
        let (tx, cursor, sid) = {
            let st = run.hub.st.lock().unwrap();
            // After delivery, an idle lead hears about the board when the person writes to it.
            if st.lead.waiting
                || !st.lead_on_duty()
                || !st.sessions.get(&SessionKey::Lead).is_some_and(OpenSession::steerable)
            {
                return;
            }
            (
                st.sessions.get(&SessionKey::Lead).map(|s| s.steer.clone()),
                st.lead.cursor,
                st.main.sid().map(str::to_owned),
            )
        };
        let (Some(tx), Some(sid)) = (tx, sid) else { return };
        let Some(events) =
            crate::base::config::logged(self.db.events(&run.hub.id, cursor), "reading the board to push")
        else {
            return;
        };
        if !events.iter().any(needs_lead) {
            return;
        }
        let entries: Vec<String> = events.iter().filter_map(|e| board_entry(run, e)).collect();
        let last = events.last().map(|e| e.seq).unwrap_or(cursor);
        {
            let mut st = run.hub.st.lock().unwrap();
            if st.lead.waiting || st.lead.cursor != cursor {
                return;
            }
            st.lead.cursor = last;
        }
        if entries.is_empty() {
            return;
        }
        let entries = entries.join("\n");
        let text = tr!(
            run.hub.lang,
            "[Janus 看板推送] 看板上有需要你处理的新消息：\n{entries}",
            "[Janus board push] New board messages need you:\n{entries}"
        );
        let id = crate::base::util::new_id("push");
        if tx.send(Steer::Message(Msg { id, text: text.clone(), from: Sender::Janus })).is_err() {
            // The session ended in between: the entries were not seen, so `wait` still brings them (AT-03).
            let mut st = run.hub.st.lock().unwrap();
            if st.lead.cursor == last {
                st.lead.cursor = cursor;
            }
            return;
        }
        self.record_session_prompt(
            run,
            &Ctx { member: "lead", subtask: None, attempt: None, goal: false },
            &sid,
            PromptChannel::Board,
            &text,
        );
    }

    /// Goal mode: once the lead is off duty (its goal ended and it is not working on a message,
    /// or its session ended) nobody reads the board, so a collaborator's question still waiting
    /// for the lead goes to the person instead.
    // @project-doc docs/domains/20261031-goal_mode.md#question_routing
    pub(crate) fn escalate_open_questions(&self, run: &Run) {
        let Some(events) = crate::base::config::logged(self.db.events(&run.hub.id, 0), "reading the open questions")
        else {
            return;
        };
        let key_of = |e: &Event| e.data.as_ref().and_then(|d| d["key"].as_str().map(str::to_owned));
        let settled: HashSet<String> = events
            .iter()
            .filter(|e| matches!(e.kind(), EventKind::QuestionAnswered | EventKind::QuestionEscalated))
            .filter_map(key_of)
            .collect();
        let running: HashSet<String> = run
            .hub
            .st
            .lock()
            .unwrap()
            .subtasks
            .iter()
            .filter(|t| t.status() == SubtaskStatus::Running)
            .map(|t| t.def.id.clone())
            .collect();
        for e in events.iter().filter(|e| e.kind() == EventKind::QuestionAsked) {
            let Some(key) = key_of(e).filter(|k| !settled.contains(k)) else { continue };
            // A question from an attempt that has since ended is no longer waiting for anyone.
            let live = e.subtask.as_ref().is_some_and(|t| {
                running.contains(t)
                    && !events.iter().any(|x| {
                        x.seq > e.seq && x.kind() == EventKind::AttemptStarted && x.subtask.as_ref() == Some(t)
                    })
            });
            if !live {
                continue;
            }
            let esc = ev(EventKind::QuestionEscalated, "janus", "负责人已经结束，协作者的提问转交给你")
                .to("user")
                .data(json!({
                    "key": key, "reason": "负责人的会话已经结束，没有人在看板上回答这个问题。",
                    "recommend": e.data.as_ref().map_or(&Value::Null, |d| &d["recommend"]),
                }));
            self.emit(run, esc.subtask(e.subtask.as_deref().unwrap_or_default()));
        }
    }

    /// The lead's goal session: `/goal <goal>` in the team directory, with its collaborators and the
    /// board tools in reach. Open to the person like any session: steering, takeover, messages.
    /// `resume` is set when the lead goes back into its goal after a restart or after its session
    /// broke off: where its subtasks stand (`board_on_resume`) and what broke it off.
    pub(crate) async fn lead_goal(self: &Arc<Self>, run: &Arc<Run>, resume: Option<LeadResume>) -> Result<String> {
        let resumed = resume.is_some();
        let lead = run.hub.lead()?.clone();
        let standing = standing_instructions(&lead, run.hub.lang);
        let channel = lead.kind.instruction_channel();
        // Continuing after a restart: the lead's own session comes back when its agent can load it,
        // with everything it did and was told; otherwise a new one is told where things stand.
        // @project-doc docs/domains/20261031-run_lifecycle.md#recovery
        let events = if resumed { self.db.events(&run.hub.id, 0)? } else { vec![] };
        // The collaboration text, with the messages left for the lead, goes in the system layer before the
        // standing rules. Codex reads it from its environment, so it is known before the runtime
        // starts; the notes are taken only once the session is open.
        // @project-doc docs/domains/20261031-goal_mode.md#lead_brief
        let (notes, note_ids) = self.peek_notes(run, "lead");
        let told = resume
            .as_ref()
            .map(|r| resume_collaboration(&r.board, &r.broke, &events, run.hub.lang))
            .unwrap_or_default();
        let collaboration = format!(
            "{}{told}{}{notes}",
            goal_collaboration(run, &self.run_merge_target(run)?),
            self.memory_section(run, MemoryAccess::Write)
        );
        let system = system_layer(&[&collaboration, &standing]);
        let old_session = if resumed { last_lead_session(&events) } else { None };
        let old = previous_system(&events, old_session.as_deref(), &standing);
        let owner = Owner { session: SessionKey::Lead, attempt: 0 };
        let Conversation { conn, mut rx, mut ctl, session, loaded, resources } = self
            .open_conversation(
                run,
                &lead,
                &channel,
                old.as_ref().map(|(s, k)| (*s, k.as_str())),
                &system,
                "lead-goal.log",
            )
            .await?;
        let result = async {
            self.take_peeked_notes(run, "lead", &note_ids);
            let (sid, applied, controls) = main_session_ready(&conn, &session, &lead, &resources).await?;
            let opened = match (resumed, loaded) {
                (false, _) => StatusNote::GoalStarted,
                (true, true) => StatusNote::GoalResumed,
                (true, false) => StatusNote::GoalReopened,
            };
            self.emit(
                run,
                status_ev("lead", MemberStatus::Thinking, opened, 0).also(json!({ "session": sid, "config": applied })),
            );
            {
                let mut st = run.hub.st.lock().unwrap();
                st.main.opened(&sid);
                // The agent keeps its goal with the session (Claude Code restores it from the
                // transcript): follow it as before when it was active when Janus stopped.
                if loaded {
                    st.goal_active = goal_was_active(&events);
                }
            }
            self.watch_session(run, &owner.session, 0);
            let ctx = Ctx { member: "lead", subtask: None, attempt: None, goal: true };
            // A loaded session may not return its options: keep the ones on record then.
            if !loaded || has_controls(&controls) {
                self.show(run, (EventKind::SessionControls, "会话选项".into(), controls), &ctx);
            }
            // A loaded session has its system layer already and got it again unchanged: nothing new
            // went in. It is told what happened instead of being given the goal again.
            let (mut prompt, mut opening) = if let (true, Some(r)) = (loaded, &resume) {
                (resume_prompt(&r.board, &r.broke, &notes, run.hub.lang), Some(PromptChannel::Resume))
            } else {
                self.record_system(run, &ctx, &sid, &channel, SystemPart::Collaboration, &collaboration);
                self.record_system(run, &ctx, &sid, &channel, SystemPart::Instructions, &standing);
                (format!("/goal {}", goal_condition(&run.goal)), None)
            };
            // Back in the session the person had taken over before Janus stopped: it waits for
            // them, and handing it back tells the lead what happened meanwhile.
            let since = events.iter().rposition(|e| e.kind() == EventKind::RunDelivered).map_or(0, |i| i + 1);
            if loaded
                && crate::agent::run::orchestrator::recovery::held_when_stopped(&events[since..], |e| {
                    e.subtask.is_none() && e.to.as_deref() == Some("lead")
                })
            {
                ctl.set_hold(run, Hold::Person);
                self.emit(
                    run,
                    ev(EventKind::SessionTakenOver, "janus", "服务重启前你接管了负责人的会话，重启后仍等你的消息")
                        .to("lead"),
                );
                let session = PromptSession { conn: &conn, rx: &mut rx, sid: &sid };
                if let Some(next) = self.wait_for_person(run, &session, &mut ctl, &ctx, &prompt).await? {
                    prompt = next;
                    opening = None;
                }
            }
            let mut session = PromptSession { conn: &conn, rx: &mut rx, sid: &sid };
            self.lead_turns(run, &mut session, &mut ctl, &ctx, prompt, opening).await
        }
        .await;
        self.end_main_session(run, &owner, &conn).await;
        result
    }

    /// The turns of a run's main session, from `prompt` (sent on `opening`, or on the channel its
    /// words make) until the session closes: the one loop of a goal's lead before and after its
    /// delivery, a chat, a Loop's session and a consolidation. After each turn: a new goal or the
    /// person's queued words go in next; a session the person holds waits for them; then the turn
    /// settles by what the run is doing (the goal met, a round after delivery, a chat's reply) and
    /// the session waits for the next message. Returns the last reply.
    pub(crate) async fn lead_turns(
        self: &Arc<Self>,
        run: &Arc<Run>,
        session: &mut PromptSession<'_>,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
        mut prompt: String,
        mut opening: Option<PromptChannel>,
    ) -> Result<String> {
        let chat = run.kind.single_session();
        loop {
            let channel = opening.take().unwrap_or_else(|| PromptChannel::of_lead_prompt(&prompt));
            let (text, goal_turn) = self.main_turn(run, session, ctl, ctx, channel, &prompt).await?;
            match run.kind {
                RunKind::Loop => self.loop_turn_ended(run),
                // A consolidation is one turn: on record, delivered, and its session closes.
                RunKind::Consolidation => {
                    self.consolidation_turn_ended(run, &text)?;
                    return Ok(text);
                }
                RunKind::Goal | RunKind::Chat => {}
            }
            // Still pursuing the goal the run was started with, before its first delivery.
            let pursuing = !chat && !run.hub.st.lock().unwrap().lead.phase.ended();
            if let Some(reason) = goal_refused(&prompt, &text) {
                if pursuing {
                    let name = &run.hub.lead()?.agent_name;
                    return Err(GoalRefused(format!("{name} 拒绝了 /goal：{reason}")).into());
                }
                self.emit(
                    run,
                    ev(EventKind::SessionPrompt, "janus", format!("负责人没有把它当作新的目标：{reason}")).to("lead"),
                );
            }
            // A new goal stopped the turn: it is the next prompt, the goal from now on.
            if !ctl.held_by_person()
                && let Some(g) = ctl.goal.take()
            {
                prompt = self.take_goal(run, ctx, g);
                continue;
            }
            if !ctl.held_by_person() && ctl.has_queued() {
                // While pursuing, the person's words come with a word to go on with the goal (the
                // lead holds it: its /goal and its collaboration text); a slash command goes as typed, and the
                // words handing the session back say it.
                prompt = match self.take_queued(run, ctl, ctx, |n| format!("这一轮结束，把 {n} 条消息发给负责人"))
                {
                    Batch::Messages(next) if pursuing => tr!(
                        run.hub.lang,
                        "{next}\n\n请结合这些信息继续推进目标。",
                        "{next}\n\nTake this into account and go on with the goal."
                    ),
                    batch => batch.into_text(),
                };
                continue;
            }
            // Interrupted: the person holds the lead, and decides whether it goes on or the turn's
            // work stands as it is. Nothing is delivered (and so merged) before that. A chat has no
            // takeover.
            if !chat && ctl.held_by_person() {
                let resume = resume_after_hold(run, !pursuing);
                if let Some(next) = self.wait_for_person(run, session, ctl, ctx, &resume).await? {
                    prompt = next;
                    continue;
                }
            }
            if pursuing {
                self.goal_met(run, &text);
            } else if chat {
                // Nothing to deliver: the reply is the result. The session waits for the next message.
                self.lead_turn_idle(run);
            } else {
                self.turn_after_delivery(run, &text, goal_turn);
            }
            ctl.next_turn(run);
            self.lead_off_turn(run);
            let PromptSession { conn, rx, sid } = session;
            match self.wait_for_lead_message(run, conn, rx, sid, ctl, ctx).await? {
                Some(next) => prompt = next,
                None => return Ok(text),
            }
        }
    }

    /// The goal is met. Delivery can happen while the session stays open: the person may write the
    /// next request or set a new goal with a slash command.
    fn goal_met(&self, run: &Run, text: &str) {
        let report = self.lead_report(run, text);
        {
            let mut st = run.hub.st.lock().unwrap();
            // A goal that was ended by hand must not make the next chat turn follow it.
            st.goal_active = false;
            st.lead_ready(report);
        }
        run.lead_nudge.notify_one();
        run.wake.notify_one();
        self.emit(run, status_ev("lead", MemberStatus::WaitingForInput, StatusNote::GoalDone, 0));
    }

    /// What went into the system layer is invisible in the transcript: record each part, with its
    /// channel.
    pub(crate) fn record_system(
        &self,
        run: &Run,
        ctx: &Ctx<'_>,
        sid: &str,
        channel: &InstructionChannel,
        part: SystemPart,
        text: &str,
    ) {
        if text.is_empty() {
            return;
        }
        let via = channel.as_str();
        let label = match part {
            SystemPart::Collaboration if let Some(label) = run.kind.collaboration_label() => label,
            SystemPart::Collaboration if ctx.subtask.is_none() => "向负责人注入协作说明",
            SystemPart::Collaboration => "向协作者注入协作说明",
            SystemPart::History => "向 Agent 注入之前的对话",
            SystemPart::Instructions => "向 Agent 注入数字员工的指令",
        };
        self.emit(
            run,
            ev(EventKind::SessionPrompt, "janus", label)
                .to(ctx.member)
                .scope(ctx)
                .data(json!({ "channel": part.channel(), "via": via, "session": sid, "prompt": text })),
        );
    }

    pub(crate) fn record_session_prompt<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctx: &Ctx<'_>,
        sid: &str,
        channel: PromptChannel,
        prompt: &str,
    ) {
        self.emit(
            h,
            ev(EventKind::SessionPrompt, "janus", channel.label())
                .to(ctx.member)
                .scope(ctx)
                .data(json!({ "channel": channel, "session": sid, "prompt": prompt })),
        );
    }
}

/// What the lead knows about its collaborators and how to work with them. Everything it learns about
/// the collaborators comes from here (and `janus.board`, which repeats it). The recruiter's
/// instructions (`assets/employees/recruiter.md`) list what it covers, so employees' own don't repeat it.
// @project-doc docs/domains/20261031-goal_mode.md#lead_brief
pub(crate) fn goal_collaboration(run: &Run, target: &str) -> String {
    let lang = run.hub.lang;
    let cwd = run.hub.workdir.display();
    let collaborators = member_lines(run);
    let (workdir, commit) = (workdir_collaboration(run, target), commit_rule(run, target));
    let headline = HEADLINE_HEADING.in_(lang);
    let shared_context = shared_context_section(&run.shared_context, Wins::Goal, lang);
    let mut p = tr!(
        lang,
        "你是 Janus 团队的负责人，负责达成用户的目标。先判断：目标小到你在这个会话里能自己做完，就自己做；否则把工作派给下面的协作者。

协作者：
{collaborators}

工作目录：{cwd}。你和协作者都直接在这里工作，改动彼此立即可见。{workdir}

派活：
- 协作者看不到你的对话。子任务描述里写全背景、要做的事、负责什么、不能碰什么。
- 验收标准写预期的结果和怎样认出它，不写做法的步骤；需要特定的核对方式时写进标准。
- 紧密耦合的步骤放进一个子任务，其余按文件、模块或问题切开。互不依赖的子任务同时做，需要上一步的结果时才用依赖排先后；并行的子任务共用的定义（接口、格式、提纲、术语）先定下来。
- 会改同一批文件的子任务用依赖排开。

派出之后：
- 你只做管理：不再改工作目录里的文件（读和检查可以），资源库的工具和 Skill 只用来查看。你改的文件 Janus 会写到看板上，并在交付中列为风险。
- 派出的工作绝不自己接手，哪怕只改一行：返工、换人、谁都做不了时问用户，或者取消并在交付里写明缺口。
- 读看板跟进。需要你处理的消息（提问、失败、停滞、阻塞、冲突、用户的回答）Janus 也会直接推进你的会话，先处理会卡住别人的。
- 协作者提问后会等你回答；要改正在执行的子任务，直接告诉它。
- 执行者交的结果有标准没达到时，Janus 会提醒它修好再交一次；仍然没达到的，由你决定接受、返工还是取消。执行者的证据是它自己的说法。

交付（目标达成才结束）：
- 最终回复以「## {headline}」开头，一两句话说目标是否达成、最重要的结果是什么。
- 要用户对结果做的决定，包括协作者的风险里要用户处理的，一个一个作为问题交给用户。
- 然后写改了什么、怎样核对的、还有什么没做，写结果不写过程。交付会标出改了文件却没有独立验证的子任务，逐个说明是否核对过、怎样核对的。
- 交付的是给用户读的报告（调研、分析、方案这类）时，把它发布成一页 HTML 的 Artifact，表格和图表放在页面里，怎样核对的、还有什么没做也写在页面里；交付卡片用它代替结论。最终回复只有「## {headline}」（一句话，提到报告的标题；做完了什么、没做什么都写在页面里），不再重复报告的正文。
- 交付后用户再找你、你又改了东西时，那一轮的回复也这样写。
- {commit}

谁来做决定：
- 目标范围内的做法和取舍由你决定；协作者的结论和你的决定冲突时，修订它的结论，让下游用同一份。
- 理解不同会导致明显不同的结果、需要用户的账号、凭据、花费或外部资源，或者操作不可逆、会影响工作目录之外时，交给用户决定，给出选项和建议；不依赖它的工作继续做。用户已经回答过的，照用户的回答做。{shared_context}",
        "You are the lead of the Janus team, responsible for achieving the user's goal. Decide first: if the goal is small enough to finish yourself in this session, do it yourself; otherwise hand the work to the collaborators below.

Collaborators:
{collaborators}

Working directory: {cwd}. You and the collaborators all work directly in it, and changes are visible to everyone at once. {workdir}

Handing out work:
- Collaborators cannot see your conversation. Give each subtask's description the full context, the work to do, and what it owns and must leave alone.
- Acceptance criteria state the expected outcome and how to recognize it, not the steps to get there; if a particular way of checking is required, put it in the criteria.
- Keep tightly coupled steps in one subtask and divide the rest by file, module, or question. Subtasks that do not depend on each other run at the same time; chain them with dependencies only when one needs the other's result. Settle the definitions parallel subtasks share (an interface, a format, an outline, terms) first.
- Use dependencies to keep subtasks that change the same files apart.

Once work is handed out:
- You only manage: you no longer change files in the working directory (reading and checking are fine), and you use the resource library's tools and skills only to look. Janus reports every file you change on the board and lists it as a risk in the delivery.
- Never take over delegated work, not even a one-line fix: send it back for rework, reassign it, ask the user when no one can do it, or cancel it and report the gap in the delivery.
- Follow the board. Janus also pushes the messages that need you (questions, failures, stalls, blockers, conflicts, user answers) straight into your session; deal first with what blocks others.
- A collaborator who asks a question waits for your answer; to change the work of a running subtask, tell it.
- When an assignee hands in a result with a criterion unmet, Janus tells it once that it may fix it and hand in again; if it still falls short, you decide whether to accept, rework, or cancel. An assignee's evidence is its own account.

Delivery (finish only when the goal is achieved):
- Begin your final reply with '## {headline}' and one or two sentences: whether the goal is achieved and the result that matters most.
- Hand each decision the user has to make about the result, collaborators' risks the user must act on included, to the user as a question, one at a time.
- Then report what changed, how it was checked, and what is not done: results, not the steps you took. The delivery marks each subtask that changed files without an independent verification; say for each whether and how it was checked.
- When what you deliver is a report for the user to read (research, analysis, a proposal), publish it as an HTML artifact, with its tables and charts, and how it was checked and what is not done, on the page; the delivery card shows it in place of your conclusion. Your final reply then holds only '## {headline}' (one sentence naming the report; what is done and what is not go on the page), and does not repeat the report.
- When the user writes to you after a delivery and you change something, write that turn's reply the same way.
- {commit}

Decisions:
- Decide how the work is done and the trade-offs within the goal yourself; when a collaborator's findings conflict with your decision, correct its findings so downstream work uses the same ones.
- When different readings would lead to materially different results, when you need the user's account, credentials, spending, or outside resources, or when an action is irreversible or reaches outside the working directory, leave the decision to the user, giving options and a recommendation; carry on with work that does not depend on it. Follow answers the user has already given.{shared_context}"
    );
    if !run.goal_images.is_empty() {
        let images = crate::attachments::lines(&run.goal_images);
        p.push_str(&tr!(
            lang,
            "\n\n用户给目标附了图片。开始前用读图的工具看一遍：\n{images}\n需要这些图片的协作者，在子任务描述里写上路径。",
            "\n\nThe user attached images to the goal. Use an image-reading tool to review them before starting:\n{images}\nInclude the paths in subtask descriptions for collaborators who need these images."
        ));
    }
    p
}

/// Whether a prompt to the lead is a `/goal` command, which starts a goal.
pub(crate) fn starts_goal(prompt: &str) -> bool {
    prompt.trim_start().starts_with("/goal ")
}

/// The lead's agent turned `/goal` down: going back into the session would only hear it again.
#[derive(Debug)]
struct GoalRefused(String);

impl std::fmt::Display for GoalRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GoalRefused {}

/// One line per collaborator, as the lead is told about them: who it is and what it is responsible
/// for. The lead picks assignees by responsibility alone; agent, model and permission mode stay out.
pub(crate) fn member_lines(run: &Run) -> String {
    let lines: Vec<String> = run
        .hub
        .members
        .iter()
        .filter(|m| !m.lead)
        .map(|m| {
            let duty = m.duty.trim();
            let duty = if duty.is_empty() { run.hub.lang.pick("未填写", "Unspecified") } else { duty };
            let (id, name) = (&m.id, &m.name);
            tr!(run.hub.lang, "- {id}：{name} · 职责：{duty}", "- {id}: {name} · Duty: {duty}")
        })
        .collect();
    if lines.is_empty() {
        run.hub.lang.pick("- 没有协作者，自己完成全部工作。", "- No collaborators. Complete the work yourself.").into()
    } else {
        lines.join("\n")
    }
}

/// The `/goal` text: the user's goal alone (Claude Code judges completion against it), within
/// the agents' length limits.
pub(crate) fn goal_condition(goal: &str) -> String {
    let goal = goal.trim().replace('\n', " ");
    goal.chars().take(3800).collect()
}

/// The agent turned `/goal` down instead of starting on it: the reply to a `/goal` prompt is one
/// of the agent's own refusals. Neither runtime gives an error code or a stop reason for it, only
/// the CLI's words, so they are matched; any other turn's reply may quote them freely (TA-25).
// @project-doc docs/domains/20261031-goal_mode.md#goal_refused
pub(crate) fn goal_refused(prompt: &str, text: &str) -> Option<String> {
    if !starts_goal(prompt) {
        return None;
    }
    [
        "only available in trusted workspaces",
        "can't run while hooks are restricted",
        "Goal condition is limited to",
        "requires goal text of at most",
    ]
    .iter()
    .find(|m| text.contains(**m))
    .map(|_| clip(text.trim(), 200))
}

impl App {
    /// A turn of the lead's after a delivery ended. A new goal is a new result, and so is work on
    /// files after a delivery or a conflict resolved for one: deliver it like the first one.
    /// Otherwise the delivery stands, and the lead waits for the next message.
    // @project-doc docs/domains/20261031-run_lifecycle.md#delivery_conditions
    pub(crate) fn turn_after_delivery(&self, run: &Run, text: &str, goal_turn: bool) {
        if self.delivers_again(run) || goal_turn {
            let report = self.lead_report(run, text);
            run.hub.st.lock().unwrap().lead_ready(report);
            run.wake.notify_one();
            if !run.hub.driving.active() {
                self.deliver(run);
            }
        } else if !run.hub.driving.active() {
            self.lead_turn_idle(run);
        }
    }

    /// The lead's turn is over and it waits for the person's next message.
    pub(crate) fn lead_turn_idle(&self, run: &Run) {
        self.emit(run, status_ev("lead", MemberStatus::WaitingForInput, StatusNote::TurnOver, 0));
    }
}

/// The team's shared context as a section of a prompt; nothing when the team has none.
/// `wins` names what takes precedence when the two disagree.
// @project-doc docs/domains/20261031-agents_and_employees.md#team_shared_context
pub(crate) fn shared_context_section(shared_context: &str, wins: Wins, lang: Lang) -> String {
    let shared_context = shared_context.trim();
    if shared_context.is_empty() {
        return String::new();
    }
    let head = match (wins, lang) {
        (Wins::Goal, Lang::Zh) => {
            "团队共享资料（用户维护，所有协作者都能看到；已有的事实直接用，不再调研或问用户；和本次目标冲突时以目标为准）："
        }
        (Wins::Goal, Lang::En) => {
            "Shared team context (kept by the user and given to every collaborator; use the facts in it without researching or asking again; the current goal wins where they conflict):"
        }
        (Wins::Subtask, Lang::Zh) => "团队共享资料（用户维护；和子任务描述冲突时以描述为准）：",
        (Wins::Subtask, Lang::En) => {
            "Shared team context (kept by the user; your subtask's description wins where they conflict):"
        }
        (Wins::Loop, Lang::Zh) => "团队共享资料（用户维护；和值班的提示冲突时以提示为准）：",
        (Wins::Loop, Lang::En) => {
            "Shared team context (kept by the user; this Loop's prompt wins where they conflict):"
        }
    };
    format!("\n\n{head}\n{shared_context}")
}

/// What takes precedence over the shared context where they disagree.
#[derive(Clone, Copy)]
pub(crate) enum Wins {
    /// The lead's goal.
    Goal,
    /// A collaborator's subtask description.
    Subtask,
    /// A Loop's prompt.
    Loop,
}

/// Whether the lead's goal was active when Janus stopped: the agent last said so
/// (`goal.status`), and no delivery ended it since.
pub(crate) fn goal_was_active(events: &[Event]) -> bool {
    events
        .iter()
        .rev()
        .find(|e| matches!(e.kind(), EventKind::GoalStatus | EventKind::RunDelivered))
        .is_some_and(|e| e.kind() == EventKind::GoalStatus && e.data.as_ref().is_some_and(|d| d["status"] == "active"))
}

/// Where a delivered goal stands, for a lead whose conversation goes on in a new session: after its
/// collaboration text (the same as the goal's), the goal, the delivery and the last things said. Used when the
/// runtime cannot load the original session.
pub(crate) fn conversation_collaboration(run: &Run, events: &[Event]) -> String {
    let lang = run.hub.lang;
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
