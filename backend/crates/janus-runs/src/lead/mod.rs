//! The lead: its goal session, its collaboration text, the board pushed into it, how a round after delivery
//! ends, and recording what goes into a session.

use crate::store::RunsDb;
use janus_library::project::{Wins, shared_context_section};
pub mod report;
pub mod resume;

use crate::Runs;
use crate::board::entries::*;
use crate::crew::{FromChat, as_goal, now_leads, taken_over};
use crate::lead::report::*;
use crate::lead::resume::*;
use crate::orchestrator::prompts::*;
use crate::orchestrator::*;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_base::zh;
use janus_kernel::records::RecordsDb;
use janus_model::quote::quoted_note;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::log::ev;
use janus_model::record::status::{RecordFailure, RecordStatus};
use janus_model::run::event_data::LeadNext;
use janus_model::run::status::SubtaskStatus;
use janus_model::session::SessionKey;
use janus_model::session::delivery::PromptChannel;
use janus_model::session::goal_settle::GoalState;
use janus_model::session::status::MemberStatus;
use janus_model::session::status::StatusNote;
use janus_session::Cancelled;
use janus_session::Ctx;
use janus_session::Hold;
use janus_session::Member;
use janus_session::Msg;
use janus_session::OpenSession;
use janus_session::Owner;
use janus_session::PromptSession;
use janus_session::SendTo;
use janus_session::Sender;
use janus_session::Steer;
use janus_session::converse::Conversation;
use janus_session::converse::SystemPart;
use janus_session::converse::has_controls;
use janus_session::converse::last_lead_session;
use janus_session::converse::main_session_ready;
use janus_session::converse::previous_system;
use janus_session::converse::standing_instructions;
use janus_session::converse::system_layer;
use janus_session::history::Speakers;
use janus_session::history::recent_exchanges;
use janus_session::history::{TURNS, left_in_a_turn};
use janus_session::mcp::random_token;
use janus_session::messages::HandingBack;
use janus_session::messages::Peeked;
use janus_session::quota::Brought;
use janus_session::status_ev;
use serde_json::Value;
use serde_json::json;
use std::collections::HashSet;
use std::sync::Arc;

impl Runs {
    /// Goal mode: the lead pursues the goal in its own session (Claude Code and Codex `/goal`) and
    /// does it alone or brings in its collaborators. Bringing them in means submitting an orchestration
    /// (subtasks, assignees, dependencies) through Janus's MCP tools; Janus validates it, runs it
    /// with the same scheduler as a plan, and the shared board carries everything in between.
    pub async fn goal(self: &Arc<Self>, run: &Arc<Run>, resumed: bool) -> Result<()> {
        let token = random_token()?;
        // Continuing after a restart: `wait` brings what came in since the lead last read the
        // board, the questions and answers that waited for it meanwhile included. A run that was a
        // chat has its board begin where it became a run.
        let read_to = self.k.db.lead_read_to(&run.hub.id)?;
        {
            let mut st = run.hub.st.lock().unwrap();
            st.lead.pursue();
            // Changes already in the directory are not this run's: a subtask's diff starts from here.
            if run.git && st.last_diff.is_empty() {
                st.last_diff = run.tree.diff("HEAD", &[]);
            }
            st.lead.cursor = read_to;
            if st.mcp_token.is_empty() {
                st.mcp_token = token;
            }
        }
        self.sessions.set_status(run, RecordStatus::Running)?;
        // Where the board stood when Janus stopped, taken before the scheduler starts subtasks again.
        let board = match resumed {
            true => Some(LeadResume {
                board: board_on_resume(run, &self.k.db.events(&run.hub.id, 0)?),
                broke: BrokeOff::Restart,
            }),
            false => None,
        };
        let (runs, r) = (self.clone(), run.clone());
        tokio::spawn(async move { runs.push_loop(&r).await });
        let (runs, r) = (self.clone(), run.clone());
        tokio::spawn(async move {
            // A run that comes back while its lead's Agent is still out of quota waits for that first.
            if !runs.until_quota(&r).await {
                return;
            }
            let agent = r.lead_agent();
            let ended = runs.lead_goal(&r, board).await;
            runs.follow_lead(&r, agent, ended).await;
        });
        self.execute(run).await
    }

    /// See to the lead after its session, on Agent `agent`, ended with `outcome`, until it does not
    /// come back.
    ///
    /// A session that broke off before the goal was done goes back into it, as after a restart, after
    /// a pause for whatever made it fail (a dropped connection, an error from the provider). Broken off
    /// again without having done anything since, it is not reopened on its own: Janus pauses the run for
    /// the person (a quota, credentials, a gateway), and the lead goes back once they continue it. An
    /// agent that refused `/goal` stops.
    ///
    /// With its goal ended, a round may still need it: one cut off in the middle of it goes back
    /// the same way, one between turns once the round has something for it. Nothing is delivered meanwhile
    /// (`Run::lead_at_work`).
    pub(crate) async fn follow_lead(self: &Arc<Self>, r: &Arc<Run>, mut agent: String, mut outcome: Result<String>) {
        // Only thinking before breaking off again counts as getting somewhere a few times in
        // a row, not forever (`ReopenStreak`).
        let mut since = None;
        let mut streak = ReopenStreak::default();
        loop {
            let error = outcome.as_ref().err().map(|err| format!("{err:#}")).unwrap_or_default();
            let cancelled = outcome.as_ref().is_err_and(|err| err.downcast_ref::<Cancelled>().is_some());
            if cancelled || r.hub.st.lock().unwrap().cancelled() {
                return self.forget_ended(r).await;
            }
            self.sessions.agents.broke_off(&agent, &error);
            let refused = outcome.as_ref().is_err_and(|err| err.downcast_ref::<GoalRefused>().is_some());
            let work = since.map(|seq| self.lead_work_since(r, seq));
            let worked = work.is_none_or(|w| streak.worked(w));
            let mut waits = None;
            let next = {
                let mut st = r.hub.st.lock().unwrap();
                let needed = !st.lead.phase().ended() || st.lead.answering();
                if outcome.is_ok() || !needed {
                    None
                } else if refused {
                    Some(LeadNext::Stop)
                } else if janus_base::problem::agent::out_of_quota(&error) {
                    waits = self.sessions.stop_for_quota(&**r, &mut st, &agent, &error);
                    Some(LeadNext::Quota)
                } else if worked {
                    Some(LeadNext::Reopen)
                } else if st.status.holds_pause() {
                    Some(LeadNext::Pause)
                } else {
                    Some(LeadNext::Stop)
                }
            };
            if let Some(next) = next {
                self.say_lead_failed(r, next, &error, work);
            }
            match next {
                Some(LeadNext::Reopen) => tokio::time::sleep(self.cfg.retry_after).await,
                Some(LeadNext::Pause) => {
                    // Checked under the lock above; a pause that could not be set is a stop.
                    if !self.janus_pause(r, &mut r.hub.st.lock().unwrap(), None, "lead", &error) {
                        return self.lead_left(r, &agent, outcome).await;
                    }
                    self.after_janus_pause(r);
                    if !self.until_continued(r).await {
                        return;
                    }
                    streak.reset();
                }
                Some(LeadNext::Quota) => {
                    self.after_quota(r, &agent, waits.as_ref());
                    if !self.until_quota(r).await {
                        return;
                    }
                    streak.reset();
                }
                Some(LeadNext::Stop | LeadNext::Person) => return self.lead_left(r, &agent, outcome).await,
                None => {
                    if outcome.is_ok() || !self.lead_needed_later(r).await {
                        return self.lead_left(r, &agent, outcome).await;
                    }
                }
            }
            if r.hub.st.lock().unwrap().cancelled() {
                return;
            }
            since = Some(r.hub.log.last_seq());
            agent = r.lead_agent();
            // It is told where the board stands now; `wait` and the pushes go on from where it
            // last read, so what came in while it was away still reaches it.
            outcome = match self.k.db.events(&r.hub.id, 0) {
                Ok(events) => {
                    let board = board_on_resume(r, &events);
                    self.lead_goal(r, Some(LeadResume { board, broke: BrokeOff::Failure(error) })).await
                }
                Err(err) => Err(err),
            };
        }
    }

    /// Put on record that the lead's session broke off with `error`, having done `work` since it was last
    /// opened again, and what follows.
    pub(crate) fn say_lead_failed(&self, run: &Run, next: LeadNext, error: &str, work: Option<LeadWork>) {
        let short = clip(error, 120);
        let text = match next {
            LeadNext::Reopen => format!(
                "负责人的会话异常结束：{short}。{} 秒后回到它的会话继续推进目标",
                self.cfg.retry_after.as_secs()
            ),
            LeadNext::Pause if work == Some(LeadWork::Thought) => format!(
                "负责人重新打开会话后连续 {THOUGHT_ONLY_REOPENS} 次只思考、没有动手就断了：{short}。任务暂停，你点「继续」后它回到原来的会话"
            ),
            LeadNext::Pause => {
                format!("负责人重新打开会话后没有任何进展又断了：{short}。任务暂停，你点「继续」后它回到原来的会话")
            }
            LeadNext::Quota => format!("负责人用的 Agent 额度用完了：{short}。处理好以后它接着做"),
            LeadNext::Stop => format!("负责人的会话异常结束：{short}"),
            LeadNext::Person => RecordFailure::SessionEnded.text(Lang::Zh, error),
        };
        self.sessions
            .emit(run, ev(EventKind::LeadFailed, Actor::Janus, text).data(json!({ "error": error, "next": next })));
    }

    /// The lead's session ended between turns with its goal ended: wait until the round going on has
    /// something for it, a word of Janus's or of the person's; `false` once no round does.
    async fn lead_needed_later(&self, run: &Run) -> bool {
        run.hub.st.lock().unwrap().lead.rests();
        run.wake.notify_one();
        while run.hub.driving.active() {
            {
                let st = run.hub.st.lock().unwrap();
                if st.cancelled() {
                    return false;
                }
                if st.lead.answering() || st.notes.get("lead").is_some_and(|n| !n.is_empty()) {
                    return true;
                }
            }
            tokio::select! {
                () = run.hub.driving.idle() => {}
                () = tokio::time::sleep(std::time::Duration::from_millis(500)) => {}
            }
        }
        false
    }

    /// The lead's session, on Agent `agent`, ended with `outcome` and does not come back.
    async fn lead_left(&self, r: &Arc<Run>, agent: &str, outcome: Result<String>) {
        let done = match outcome {
            Ok(text) => LeadPhase::Ready(self.lead_report(r, &text)),
            Err(err) => LeadPhase::Failed(format!("{err:#}")),
        };
        // The lead sets this when its first goal completes, while the session stays open for
        // conversation. Do not replace the delivered summary with a later chat reply.
        let (first, unanswered) = {
            let mut st = r.hub.st.lock().unwrap();
            let first = st.lead.end_goal(done.clone());
            let mut unanswered = false;
            match &done {
                // The round needs it and it cannot go back: the run fails, for the person to continue.
                LeadPhase::Failed(error) if !first && st.lead.answering() => st.lead.give_up(error.clone()),
                _ => {
                    // The turn it was in, or what it was told and has not read, unless they stopped it.
                    unanswered = !st.cancelled() && (st.lead.cut_off() || self.lead_unanswered(r));
                    st.lead.gone();
                }
            }
            (first, unanswered)
        };
        r.lead_nudge.notify_one();
        r.wake.notify_one();
        if first {
            self.lead_off_turn(r);
            return;
        }
        // The conversation after delivery ended (the agent exited): nothing listens in
        // this run any more, so it leaves memory once no driver is left, and the next
        // message reopens it as a conversation (`resume_run`) with what waited for it.
        if let LeadPhase::Failed(error) = &done {
            self.conversation_broke_off(r, agent, error, unanswered);
        }
        self.forget_once_idle(r).await;
    }

    /// Whether anybody waits for the lead of `run` to answer (`left_in_a_turn`).
    fn lead_unanswered(&self, run: &Run) -> bool {
        let events = self.k.db.events_of_kinds(&run.hub.id, &TURNS);
        janus_base::config::logged(events, "reading what the lead was told").is_some_and(|e| left_in_a_turn(&e))
    }

    /// The run was stopped with its lead's session: a conversation of it is over too.
    async fn forget_ended(&self, run: &Run) {
        if run.hub.st.lock().unwrap().lead.phase().ended() {
            self.forget_once_idle(run).await;
        }
    }

    /// A delivered run that has work since its last merge-back (`unbrought`): a turn of
    /// the lead's conversation changed files or made commits (the person asked for more) that are
    /// not on the branch, so it is delivered again, which merges them. Questions about the result
    /// leave the delivery as it was, a delivery that held its result off the branch too
    /// (`held_as_delivered`): its work is not on the branch, but nothing changed since.
    fn changed_since_delivery(&self, run: &Run) -> bool {
        if run.hub.st.lock().unwrap().status != RecordStatus::Delivered {
            return false;
        }
        match run.commits() {
            true if self.unbrought(run) => !self.held_as_delivered(run),
            true => {
                // The folder is the person's again, unless a subtask is still to change it.
                let st = run.hub.st.lock().unwrap();
                if let Some(direct) = &run.direct
                    && !st.subtasks.iter().any(|t| t.status() == SubtaskStatus::Running)
                {
                    self.folder_is_theirs(&run.hub.id, direct);
                }
                false
            }
            // No Git to ask: the lead's own edits since the delivery, from its tool calls.
            false => {
                let since = self.last_delivery_seq(&run.hub.id);
                !run.hub.st.lock().unwrap().traces.lead_edited_since(since).is_empty()
            }
        }
    }

    /// The seq of the run's last delivery; 0 before the first one.
    pub fn last_delivery_seq(&self, run_id: &str) -> i64 {
        janus_base::config::logged(self.k.db.latest_event(run_id, EventKind::RunDelivered), "reading the last delivery")
            .flatten()
            .map_or(0, |e| e.seq)
    }

    /// A turn that is not a new goal delivers the run again when it worked on files after a
    /// delivery, handed out or sent back subtasks since, or resolved what stopped bringing its
    /// result back.
    fn delivers_again(&self, run: &Run) -> bool {
        self.merge_stop(&run.hub.id).is_some()
            || self.changed_since_delivery(run)
            || self.collaborators_worked_since_delivery(run)
    }

    /// The lead handed out work in this round, so it only manages from then on: except what Janus
    /// handed it to fix after a critique.
    pub fn lead_only_manages(&self, run: &Run) -> bool {
        self.collaborators_worked_since_delivery(run) && !run.critiques.lock().unwrap().with_lead()
    }

    /// Subtasks handed out or sent back since the last delivery: their results are this round's.
    pub fn collaborators_worked_since_delivery(&self, run: &Run) -> bool {
        let since = self.last_delivery_seq(&run.hub.id);
        [EventKind::OrchestrationAccepted, EventKind::SubtaskReopened].into_iter().any(|kind| {
            janus_base::config::logged(self.k.db.events_of(&run.hub.id, kind, since), "reading the round's subtasks")
                .is_some_and(|e| !e.is_empty())
        })
    }

    /// A turn of the lead ended: keep what the whole run changed so far, before a delivery lists
    /// it. Failing to read it only costs the Run page that diff.
    pub fn run_changes_after_turn(&self, run: &Run) {
        if let Err(err) = self.record_run_changes(run) {
            janus_base::config::log(format!("run {}: could not save the run's changes: {err:#}", run.hub.id));
        }
    }

    /// The one way the lead leaves a turn, whether it finished it or its session ended. Once
    /// nobody reads the board (`Run::lead_on_duty`), a collaborator still waiting on the lead
    /// waits on the person instead, its approvals too. The questions the lead handed the person stay open
    /// (`Pending::outlives_session`): their answers reach it as messages (`answer`).
    pub fn lead_off_turn(&self, run: &Run) {
        let off_duty = {
            let mut st = run.hub.st.lock().unwrap();
            st.main.set_in_turn(false);
            !run.lead_on_duty(&st)
        };
        run.hub.watch.lock().unwrap().remove(&SessionKey::Lead);
        if off_duty {
            self.escalate_open_questions(run);
            self.lead_off_approvals(run);
        }
        // The scheduler may have waited for this turn to end (`LeadPhase`).
        run.wake.notify_one();
    }

    /// While the lead's session lasts: whenever the board gets something the lead has to act on,
    /// wait a moment for more, then push it all into the lead's running turn (`push_board`).
    pub async fn push_loop(&self, run: &Run) {
        loop {
            run.lead_nudge.notified().await;
            {
                let st = run.hub.st.lock().unwrap();
                // A session that ended after its goal ends the pushes; before the goal ends the
                // session may not be open yet.
                if st.cancelled() || (st.lead.phase().ended() && st.main.sid().is_none()) {
                    return;
                }
            }
            tokio::time::sleep(PUSH_SETTLE).await;
            self.push_board(run);
        }
    }

    /// The lead hears about questions, failures, subtasks that cannot start, stalls, conflicts and the person's
    /// answers while it works on something else, instead of only on its next `wait`. Everything
    /// new on the board since it last looked goes in as one message steered into its turn, and
    /// counts as seen. Only for a lead whose agent takes steering: queued until its turn ends,
    /// the message would hide those entries from `wait` in the meantime. Nothing is pushed while
    /// the lead is inside `wait`, which hands it the same entries. A lead whose Monitor watches
    /// its events file gets the message there instead, which starts a turn of its own.
    pub fn push_board(&self, run: &Run) {
        let monitors = run.lead_monitors();
        let (tx, cursor, sid, waiting) = {
            let st = run.hub.st.lock().unwrap();
            // After delivery, an idle lead hears about the board when the person writes to it.
            if st.lead.waits > 0
                || !run.lead_on_duty(&st)
                || !(monitors || st.sessions.get(&SessionKey::Lead).is_some_and(OpenSession::steerable))
            {
                return;
            }
            (
                st.sessions.get(&SessionKey::Lead).map(|s| s.steer.clone()),
                st.lead.cursor,
                st.main.sid().map(str::to_owned),
                run.lead_waits_for_critique(&st),
            )
        };
        let (Some(tx), Some(sid)) = (tx, sid) else { return };
        // A lead that waits in its own way hears of a finished subtask too: nothing else wakes it.
        let rests = run.lead_rests();
        let counts = |e: &Event| needs_lead(e) || (rests && ends_board_wait(e));
        let Some((text, last)) = self.take_board(run, cursor, cursor, waiting, counts) else { return };
        let id = janus_base::util::new_id("push");
        let sent = if monitors {
            self.write_lead_events(run, &text)
        } else {
            tx.send(Steer::Message(Msg { id, text: text.clone(), from: Sender::Janus })).is_ok()
        };
        if !sent {
            // The session ended in between, or the file could not be written: the entries were
            // not seen, so `wait` still brings them (AT-03).
            let back = {
                let mut st = run.hub.st.lock().unwrap();
                let back = st.lead.cursor == last;
                if back {
                    st.lead.cursor = cursor;
                }
                back
            };
            if back {
                self.keep_lead_read(run, cursor);
            }
            return;
        }
        run.tell_lead_rests(false);
        self.record_push(run, &sid, &text, monitors);
    }

    /// The person hands back a lead whose goal had ended: what came to the board since it last
    /// looked, what its subtasks came to included. It no longer reads the board by itself then,
    /// and nothing was pushed for a finished subtask while they held it.
    pub(crate) fn board_missed(&self, run: &Run) -> Option<Msg> {
        let (cursor, sid, waiting) = {
            let st = run.hub.st.lock().unwrap();
            if !st.lead.phase().ended() {
                return None;
            }
            (st.lead.cursor, st.main.sid()?.to_string(), run.lead_waits_for_critique(&st))
        };
        // What a delivery already brought together is no news.
        let since = self.last_delivery_seq(&run.hub.id);
        let (text, _) = self.take_board(run, cursor, since, waiting, ends_board_wait)?;
        self.record_push(run, &sid, &text, false);
        Some(Msg { id: janus_base::util::new_id("push"), text, from: Sender::Janus })
    }

    /// Everything new on the board after `cursor`, where the lead last looked, as one message for
    /// it, when an entry of it `counts`; of that, what came up to `since` is left out as no news.
    /// All of it counts as seen, up to the seq returned. `waiting`: its
    /// report waits for the critique.
    fn take_board(
        &self,
        run: &Run,
        cursor: i64,
        since: i64,
        waiting: bool,
        counts: impl Fn(&Event) -> bool,
    ) -> Option<(String, i64)> {
        let (entries, last) = self.take_entries(run, cursor, since, counts)?;
        let mut text = tr!(
            run.hub.lang,
            "[Janus 看板推送] 看板上有需要你处理的新消息：\n{entries}",
            "[Janus board push] New board messages need you:\n{entries}"
        );
        if waiting {
            let headline = HEADLINE_HEADING.in_(run.hub.lang);
            text.push_str(&tr!(
                run.hub.lang,
                "\n你的交付报告在等挑错结束。这一轮的回复不会替换它，除非以「## {headline}」开头重写一份。",
                "\nYour delivery report waits for the critique to end. This turn's reply does not replace it, unless it is a new one that begins with '## {headline}'."
            ));
        }
        Some((text, last))
    }

    /// The entries of `take_board`, a line or more each.
    pub(crate) fn take_entries(
        &self,
        run: &Run,
        cursor: i64,
        since: i64,
        counts: impl Fn(&Event) -> bool,
    ) -> Option<(String, i64)> {
        let events = janus_base::config::logged(self.k.db.events(&run.hub.id, cursor), "reading the board to push")?;
        let news = || events.iter().filter(|e| e.seq > since);
        if !news().any(counts) {
            return None;
        }
        let entries: Vec<String> = news().filter_map(|e| board_entry(run, e)).collect();
        let last = events.last().map(|e| e.seq).unwrap_or(cursor);
        {
            let mut st = run.hub.st.lock().unwrap();
            if st.lead.waits > 0 || st.lead.cursor != cursor {
                return None;
            }
            st.lead.cursor = last;
        }
        self.keep_lead_read(run, last);
        (!entries.is_empty()).then(|| (entries.join("\n"), last))
    }

    /// A board push on record, as any other; `monitor`: it went to the file rather than into a turn.
    fn record_push(&self, run: &Run, sid: &str, text: &str, monitor: bool) {
        self.sessions.emit(
            run,
            ev(EventKind::SessionPrompt, Actor::Janus, PromptChannel::Board.label())
                .to(Actor::Lead)
                .data(json!({ "channel": PromptChannel::Board, "session": sid, "prompt": text, "monitor": monitor })),
        );
    }

    /// Append a board push to the events file the lead's Monitor watches (`RecordDirs::lead_events`).
    fn write_lead_events(&self, run: &Run, text: &str) -> bool {
        use std::io::Write;
        let file = self.sessions.dirs(run).lead_events();
        let wrote = janus_base::util::open_log(&file)
            .and_then(|mut f| Ok(f.write_all(format!("{}\n", text.trim_end()).as_bytes())?));
        janus_base::config::logged(wrote, "writing the lead's events file").is_some()
    }

    /// Keep where the lead read the board for a restart (`runs.lead_read_to`). Failing to costs
    /// only entries brought twice once Janus restarts.
    pub fn keep_lead_read(&self, run: &Run, seq: i64) {
        janus_base::config::logged(
            self.k.db.set_lead_read_to(&run.hub.id, seq),
            "keeping where the lead read the board",
        );
    }

    /// Goal mode: once the lead is off duty (its goal ended and it is not working on a message,
    /// or its session ended) nobody reads the board, so a collaborator's question still waiting
    /// for the lead goes to the person instead.
    pub fn escalate_open_questions(&self, run: &Run) {
        let Some(events) = janus_base::config::logged(self.k.db.events(&run.hub.id, 0), "reading the open questions")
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
            let mut data = json!({
                "key": key, "reason": "负责人的会话已经结束，没有人在看板上回答这个问题。",
                "recommend": e.data.as_ref().map_or(&Value::Null, |d| &d["recommend"]),
            });
            let first = self.first_asked(&run.hub.id);
            let said = match &first {
                Some(first) => zh!("负责人已经结束，协作者的提问先问 {}", first.name),
                None => "负责人已经结束，协作者的提问转交给你".into(),
            };
            if let Some(first) = &first {
                data["firstAsked"] = json!(first);
            }
            let esc = ev(EventKind::QuestionEscalated, Actor::Janus, said).to(Actor::User).data(data);
            self.sessions.emit(run, esc.subtask(e.subtask.as_deref().unwrap_or_default()));
            if first.is_some() {
                self.ask_first(&run.hub.id, &key);
            }
        }
    }

    /// The lead's goal session: `/goal <goal>` in the project directory, with its collaborators and the
    /// board tools in reach. Open to the person like any session: steering, takeover, messages.
    /// `resume` is set when the lead goes back into its goal after a restart or after its session
    /// broke off: where its subtasks stand (`board_on_resume`) and what broke it off.
    pub async fn lead_goal(self: &Arc<Self>, run: &Arc<Run>, resume: Option<LeadResume>) -> Result<String> {
        let events = self.k.db.events(&run.hub.id, 0)?;
        // A run that was a chat starts from the chat until its lead has the goal, however often its
        // session broke off before that.
        let from_chat = FromChat::starting(&events);
        let resume = resume.filter(|_| from_chat.is_none());
        let resumed = resume.is_some();
        let lead = run.hub.lead()?;
        let standing = standing_instructions(&lead, run.hub.lang);
        let channel = lead.kind.profile().instructions;
        // Continuing after a restart: the lead's own session comes back when its agent can load it,
        // with everything it did and was told; otherwise a new one is told where things stand.
        // The collaboration text, with the messages left for the lead, goes in the system layer before the
        // standing rules. Codex reads it from its environment, so it is known before the runtime
        // starts; the notes are taken only once the session is open.
        let Peeked { text: notes, ids: mut note_ids, goals } = self.sessions.peek_notes(run, "lead");
        let told = match (&resume, &from_chat) {
            (Some(r), _) => resume_collaboration(&r.board, &r.broke, &events, run.hub.lang),
            (None, Some(chat)) => taken_over(chat, &events, run.hub.lang),
            (None, None) => String::new(),
        };
        let (how, memory) = (goal_collaboration(run, &self.run_merge_target(run)?), self.memory_note(run));
        let collaboration = format!("{how}{told}{memory}{notes}");
        // 「关于你」 after the collaboration text and the shared context in it.
        let about = self.sessions.about_you(self.sessions.run_project(&run.hub.id).as_deref(), run.hub.lang);
        let system = system_layer(&[&collaboration, about.as_ref().map_or("", |a| a.text.as_str()), &standing]);
        let goes_back = from_chat.as_ref().map_or(resumed, |chat| chat.loads(&lead, &run.hub.workdir, &events));
        let old_session = if goes_back { last_lead_session(&events) } else { None };
        let brought =
            old_session.as_deref().map_or(Brought::Stayed, |sid| self.sessions.bring_session(&events, &lead, sid));
        let old = previous_system(&events, old_session.as_deref().filter(|_| brought != Brought::Left), &standing);
        let owner = Owner { session: SessionKey::Lead, attempt: 0 };
        let Conversation { conn, mut rx, mut ctl, session, loaded, lost, resources } = self
            .sessions
            .open_conversation(
                &**run,
                &lead,
                &channel,
                old.as_ref().map(|(s, k)| (*s, k.as_str())),
                &system,
                "lead-goal.log",
            )
            .await?;
        let result = async {
            // A new goal the person set while the session was away: the agent's own `/goal`, alone.
            // The last one still there (not taken back meanwhile) replaces the earlier ones.
            let mut goal = None;
            for g in goals.iter().rev() {
                if goal.is_none() {
                    goal = self.sessions.unleave_goal(run, "lead", &g.id);
                } else {
                    note_ids.push(g.id.clone());
                }
            }
            self.sessions.take_peeked_notes(run, "lead", &note_ids);
            self.sessions.pass_on_late_notes(run, "lead", &owner.session);
            let (sid, applied, controls) = main_session_ready(&conn, &session, &lead, &resources).await?;
            let opened = match (resumed, loaded) {
                (false, _) => StatusNote::GoalStarted,
                (true, true) => StatusNote::GoalResumed,
                (true, false) => StatusNote::GoalReopened,
            };
            self.sessions.emit(
                run,
                status_ev("lead", MemberStatus::Thinking, opened, 0).also(json!({ "session": sid, "config": applied })),
            );
            {
                let mut st = run.hub.st.lock().unwrap();
                st.main.opened(&sid);
                st.lead.followed();
                // The agent keeps its goal with the session (Claude Code restores it from the
                // transcript): follow it as before when it was active when Janus stopped.
                if loaded {
                    st.main.set_goal_active(goal_was_active(as_goal(&events)));
                }
            }
            self.sessions.watch_session(run, &owner.session, 0);
            let ctx = Ctx { member: "lead", subtask: None, attempt: None, goal: lead.kind.profile().goal.as_ref() };
            self.sessions.record_moved(&**run, &ctx, &lead, brought, loaded);
            if let (Some(sid), Some(why)) = (&old_session, lost) {
                self.sessions.record_replaced(&**run, &ctx, &lead, &events, (sid, why, from_chat.is_some()));
            }
            // A loaded session may not return its options: keep the ones on record then.
            if !loaded || has_controls(&controls) {
                self.sessions.show(run, (EventKind::SessionControls, "会话选项".into(), controls), &ctx);
            } else {
                self.sessions.mode_on_record(run, &ctx, &events);
            }
            // A loaded session has its system layer already and got it again unchanged: nothing new
            // went in. It is told what happened instead of being given the goal again; a new goal
            // set meanwhile follows as it would in a running turn: it stops this one and goes next.
            let (mut prompt, mut opening) = if let (true, Some(r)) = (loaded, &resume) {
                (resume_prompt(&r.board, &r.broke, &notes, run.hub.lang), Some(PromptChannel::Resume))
            } else if loaded {
                // The chat's own session: it hears what it is now, then gets the goal on its own.
                let text = format!("/goal {}", goal_condition(&goal_now(run, &events)));
                let first = Msg { id: janus_base::util::new_id("goal"), text, from: Sender::Janus };
                ctl.goal = Some(goal.take().unwrap_or(first));
                (now_leads(&format!("{how}{memory}"), &notes, run.hub.lang), Some(PromptChannel::Crew))
            } else {
                self.sessions.record_system(&**run, &ctx, &sid, &channel, SystemPart::Collaboration, &collaboration);
                if let Some(about) = &about {
                    self.sessions.record_about_you(&**run, &ctx, &sid, &channel, about);
                }
                self.sessions.record_system(&**run, &ctx, &sid, &channel, SystemPart::Instructions, &standing);
                // A new session pursues the goal set last.
                let first = match goal.take() {
                    Some(g) => self.sessions.take_goal(&**run, &ctx, g),
                    None => format!("/goal {}", goal_condition(&goal_now(run, &events))),
                };
                (first, None)
            };
            // Back in the session the person had taken over before Janus stopped or the session
            // broke off: it waits for them. What happened meanwhile goes in with their first word,
            // or as the words handing it back; a new goal goes alone and the messages left for the
            // lead follow it. A new goal set meanwhile hands it back, as in a session that is open.
            let since = events.iter().rposition(|e| e.kind() == EventKind::RunDelivered).map_or(0, |i| i + 1);
            let held = loaded
                && janus_session::history::held_when_stopped(&events[since..], |e| {
                    e.subtask.is_none() && e.to() == Some(Actor::Lead)
                });
            if held && goal.is_some() {
                self.sessions.hand_back(&**run, &mut ctl, &ctx, true);
            } else if held && let Some(r) = &resume {
                ctl.set_hold(run, Hold::Person);
                self.sessions
                    .emit(run, ev(EventKind::SessionTakenOver, Actor::Janus, still_held(&r.broke)).to(Actor::Lead));
                let session = PromptSession { conn: &conn, rx: &mut rx, sid: &sid };
                let left = left_meanwhile(&r.broke, &notes, run.hub.lang);
                let restored = HandingBack::Restored { told: &prompt, left: &left };
                let next = self.sessions.wait_for_person(run, &session, &mut ctl, &ctx, restored).await?;
                if let Some(next) = next {
                    prompt = next;
                    opening = None;
                }
            }
            if let Some(g) = goal {
                self.sessions.send_steer(&**run, SendTo::LEAD, Steer::Goal(g))?;
            }
            // Back on its goal: what waited for it on the board meanwhile is pushed at once.
            if resumed {
                run.lead_nudge.notify_one();
            }
            let mut session = PromptSession { conn: &conn, rx: &mut rx, sid: &sid };
            self.sessions
                .converse(&**run, &mut session, &mut ctl, &ctx, janus_session::converse::Goes::Prompt(prompt), opening)
                .await
        }
        .await;
        self.sessions.end_main_session(&**run, &owner, &conn).await;
        result
    }

    /// The goal is met. Delivery can happen while the session stays open: the person may write the
    /// next request or set a new goal with a slash command.
    ///
    /// A round after a delivery that a restart cut off comes here too: with no goal going on in it
    /// (`goal_turn`), only its turn is over, as without the restart (`turn_after_delivery`).
    pub fn goal_met(&self, run: &Run, text: &str, goal_turn: bool) {
        let report = self.lead_report(run, text);
        // On record before the scheduler looks at the round (`reported_too_early`).
        if !goal_turn && self.last_delivery_seq(&run.hub.id) > 0 {
            self.lead_report_ready(run);
        } else {
            self.sessions.emit(run, status_ev("lead", MemberStatus::WaitingForInput, StatusNote::GoalDone, 0));
        }
        {
            let mut st = run.hub.st.lock().unwrap();
            // A goal that was ended by hand must not make the next chat turn follow it.
            st.main.set_goal_active(false);
            st.lead_ready(report);
        }
        run.lead_nudge.notify_one();
        run.wake.notify_one();
    }
}

/// What the lead knows about its collaborators and how to work with them. Everything it learns about
/// the collaborators comes from here (and `status`, which repeats it). The recruiter's
/// instructions (`assets/employees/recruiter.md`) list what it covers, so employees' own don't repeat it.
pub fn goal_collaboration(run: &Run, target: &str) -> String {
    let lang = run.hub.lang;
    let cwd = run.hub.workdir.display();
    let collaborators = member_lines(run);
    let (workdir, commit) = (workdir_collaboration(run, target), commit_rule(run, target));
    let (headline, marks) = (HEADLINE_HEADING.in_(lang), quoted_note(lang));
    let shared_context = shared_context_section(&run.shared_context, Wins::Goal, lang);
    let mut p = tr!(
        lang,
        "你是 Janus 团队的负责人，负责达成用户的目标。规模和用户的要求相称，用户没要的检查、演练和交付物不加：你在这个会话里能自己做完的，自己做；确实要几个人分着做的，才派给下面的协作者。

协作者：
{collaborators}

工作目录：{cwd}。你和协作者都直接在这里工作，改动彼此立即可见。{workdir}

派活：
- 协作者看不到你的对话。子任务描述里写全背景、要做的事、负责什么、不能碰什么。
- 协作者不能向用户发布 Artifact。要它做页面时，让它把 HTML 写进工作目录，由你发布。
- 验收标准写预期的结果和怎样认出它，不写做法的步骤；需要特定的核对方式时写进标准。
- 每个子任务都要重新读一遍资料，所以分开做确实更快、或者要不同的人做时才拆。互不依赖的同时做，需要上一步的结果时才用依赖排先后，只依赖用到的那部分；并行的子任务共用的定义（接口、格式、提纲、术语）先定下来。
- 别的子任务都建在它上面、错了会白做的子任务，带上 `critique: true`：它一完成就先找人挑错、改好，再开始下游。整个成果在交付前 Janus 总会找人挑错，所以只检查别人成果的子任务（核对、复核、答辩）不要派，协作者里有专门做这个的也一样。
- 会改同一批文件的子任务用依赖排开。

派出之后：
- 你只做管理：不再改工作目录里的文件（读和检查可以），资源库的工具和 Skill 只用来查看。你改的文件 Janus 会写到看板上；挑错后 Janus 交给你改的除外。
- 派出的工作绝不自己接手，哪怕只改一行：返工、换人、谁都做不了时问用户，或者写明理由取消。
- 读看板跟进，没事可做时调用 `wait`，照它返回的说明等。需要你处理的消息（提问、失败、无法开始、停滞、冲突、用户的回答）Janus 也会直接推进你的会话，先处理会卡住别人的。
- 协作者提问后会等你回答；要改正在执行的子任务，直接告诉它。
- 协作者和派活的 Agent 写给你的话：{marks}
- 协作者交结果时写明的缺口（没做到、没核实、查不到、估算的）直接进清单，会原样告诉用户，子任务照常算完成；不用为它们返工，哪条要补由挑错的人判断。

交付（目标达成才结束）：
- 最终回复以「## {headline}」开头，一两句话说目标是否达成、最重要的结果是什么，和用户原来说的有不同也写上。写结果不写过程，不汇总谁核对了什么。
- 要用户对结果做的决定，一个一个作为问题交给用户。
- 成果有改动时，你结束后 Janus 先安排人挑错，最多两轮，再交付：要改的由 Janus 发回该改的执行者，其余的发给你。挑错让成果又改过的，Janus 会请你重写一次交付报告。没解决的问题和已知缺口由 Janus 原样列给用户，报告里不用再写一遍。
- 几句话说不完、要给用户看的（报告、方案、对比、怎么试用、截图、改了什么和为什么），在这一轮结束前发布成 Artifact，挑错的人也要看。最终回复仍只写结论，不重复页面的内容；交付卡片会列出它。小的代码改动写结论就够，改动在卡片上能看。
- 交付后用户再找你、你又改了东西时，那一轮的回复也这样写。
- {commit}

谁来做决定：
- 目标范围内的做法和取舍由你决定；协作者的结论和你的决定冲突时，修订它的结论，让下游用同一份。
- 理解不同会导致明显不同的结果、需要用户的账号、凭据、花费或外部资源，或者操作不可逆、会影响工作目录之外时，交给用户决定，给出选项和建议；不依赖它的工作继续做。用户已经回答过的，照用户的回答做。{shared_context}",
        "You are the lead of the Janus team, responsible for achieving the user's goal. Keep the work in proportion to what the user asked, and add no checks, rehearsals or deliverables they did not ask for: what you can finish yourself in this session, do yourself; hand work to the collaborators below only when it really takes several people.

Collaborators:
{collaborators}

Working directory: {cwd}. You and the collaborators all work directly in it, and changes are visible to everyone at once. {workdir}

Handing out work:
- Collaborators cannot see your conversation. Give each subtask's description the full context, the work to do, and what it owns and must leave alone.
- Collaborators cannot publish artifacts for the user. When one makes a page, have it write the HTML into the working directory, and publish it yourself.
- Acceptance criteria state the expected outcome and how to recognize it, not the steps to get there; if a particular way of checking is required, put it in the criteria.
- Every subtask reads the material anew, so divide work only when that is really faster or takes different people. Subtasks that do not depend on each other run at the same time; chain them with dependencies only when one needs the other's result, and only on the part it needs. Settle the definitions parallel subtasks share (an interface, a format, an outline, terms) first.
- For a subtask others build on, whose mistakes would waste their work, set `critique: true`: once it finishes, someone finds fault with it and it is fixed before its downstream starts. Before delivery Janus always has the whole result critiqued, so hand out no subtask that only checks others' work (a check, a review, a defense), not even with a collaborator whose job that is.
- Use dependencies to keep subtasks that change the same files apart.

Once work is handed out:
- You only manage: you no longer change files in the working directory (reading and checking are fine), and you use the resource library's tools and skills only to look. Janus reports every file you change on the board, except when it hands you issues to fix after a critique.
- Never take over delegated work, not even a one-line fix: send it back for rework, reassign it, ask the user when no one can do it, or cancel it saying why.
- Follow the board; when there is nothing to do, call `wait` and wait the way it says. Janus also pushes the messages that need you (questions, failures, subtasks that cannot start, stalls, conflicts, user answers) straight into your session; deal first with what blocks others.
- A collaborator who asks a question waits for your answer; to change the work of a running subtask, tell it.
- What collaborators and the Agent that dispatched you write to you: {marks}
- The gaps a collaborator reports when it hands in (not done, not checked, not to be found, estimated) go straight on the list and are told to the user as they are, and its subtask still counts as done. Do not send it back for them: whoever critiques the work says which are to be closed.

Delivery (finish only when the goal is achieved):
- Begin your final reply with '## {headline}' and one or two sentences: whether the goal is achieved, the result that matters most, and where it differs from what the user asked, if it does. Write results, not the steps you took, nor a round-up of who checked what.
- Hand each decision the user has to make about the result to the user as a question, one at a time.
- When the result changed, Janus has it critiqued after your turn ends, in two rounds at most, then delivers: it sends what needs fixing back to whoever is to fix it, and the rest to you. If the result changed again because of it, Janus asks you to write the delivery report once more. It lists the issues left unresolved and the known gaps for the user as they are, so do not repeat them in the report.
- What a few sentences cannot say and the user should see (a report, a proposal, a comparison, how to try it, screenshots, what changed and why), publish as an artifact before this turn ends: whoever critiques the work reads it too. The final reply still holds only the conclusion and does not repeat the page; the delivery card lists it. For a small code change the conclusion is enough: the card shows the changes.
- When the user writes to you after a delivery and you change something, write that turn's reply the same way.
- {commit}

Decisions:
- Decide how the work is done and the trade-offs within the goal yourself; when a collaborator's findings conflict with your decision, correct its findings so downstream work uses the same ones.
- When different readings would lead to materially different results, when you need the user's account, credentials, spending, or outside resources, or when an action is irreversible or reaches outside the working directory, leave the decision to the user, giving options and a recommendation; carry on with work that does not depend on it. Follow answers the user has already given.{shared_context}"
    );
    if !run.goal_images.is_empty() {
        let images = janus_model::attachments::lines(&run.goal_images);
        p.push_str(&tr!(
            lang,
            "\n\n用户给目标附了图片。开始前用读图的工具看一遍：\n{images}\n需要这些图片的协作者，在子任务描述里写上路径。",
            "\n\nThe user attached images to the goal. Use an image-reading tool to review them before starting:\n{images}\nInclude the paths in subtask descriptions for collaborators who need these images."
        ));
    }
    p
}

/// The lead's agent turned `/goal` down: going back into the session would only hear it again.
#[derive(Debug)]
pub struct GoalRefused(pub String);

impl std::fmt::Display for GoalRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GoalRefused {}

/// One line per collaborator, as the lead is told about them: who it is and what it is responsible
/// for. The lead picks assignees by responsibility alone; agent, model and permission mode stay out.
pub fn member_lines(run: &Run) -> String {
    let lines: Vec<String> =
        run.hub.members().iter().filter(|m| !m.lead).map(|m| member_line(m, run.hub.lang)).collect();
    if lines.is_empty() {
        run.hub.lang.pick("- 没有协作者，自己完成全部工作。", "- No collaborators. Complete the work yourself.").into()
    } else {
        lines.join("\n")
    }
}

/// A collaborator as the lead is told about it.
pub fn member_line(m: &Member, lang: Lang) -> String {
    let duty = janus_model::who::duty(&m.duty, !m.employee.is_empty(), lang);
    tr!(lang, "- {}：{} · 职责：{duty}", "- {}: {} · Duty: {duty}", m.id, m.name)
}

/// The `/goal` text: the user's goal alone (Claude Code judges completion against it), within
/// the agents' length limits.
pub fn goal_condition(goal: &str) -> String {
    let goal = goal.trim().replace('\n', " ");
    goal.chars().take(3800).collect()
}

/// The goal the lead pursues now: the last new goal the person sent it (`/goal`, by the goal
/// action or typed, not taken back), otherwise the run's first goal.
pub fn goal_now(run: &Run, events: &[Event]) -> String {
    let events = as_goal(events);
    let taken = janus_session::history::taken_back(events);
    events
        .iter()
        .rev()
        .filter(|e| {
            e.kind() == EventKind::UserMessage
                && e.actor() == Actor::User
                && e.to() == Some(Actor::Lead)
                && e.subtask.is_none()
        })
        .filter_map(|e| e.data.as_ref())
        .filter(|d| d["id"].as_str().is_none_or(|id| !taken.contains(id)))
        .find_map(|d| janus_model::session::goal_settle::goal_set(d["text"].as_str()?).map(str::to_string))
        .unwrap_or_else(|| run.goal.clone())
}

impl Runs {
    /// A turn of the lead's after a delivery ended. A new goal is a new result, and so is work on
    /// files after a delivery or a conflict resolved for one: deliver it like the first one. So is
    /// the turn answering what its round left unresolved: its reply is the report now. Otherwise
    /// the delivery stands, and the lead waits for the next message.
    ///
    /// While a report waits for the critique of the work, the lead may be told things as well: a
    /// reply without a conclusion of its own (a word to the person, a collaborator's question
    /// answered) leaves that report as it is.
    pub fn turn_after_delivery(&self, run: &Run, text: &str, goal_turn: bool) {
        self.merged_in_turn(run);
        let (answering, waiting) = {
            let st = run.hub.st.lock().unwrap();
            (st.lead.answering(), run.lead_waits_for_critique(&st))
        };
        if waiting || answering || self.delivers_again(run) || goal_turn {
            let report = self.lead_report(run, text);
            // The turn's end goes on record before a scheduler at work can deliver its report.
            let on_record = run.hub.driving.active();
            if waiting && !answering && !goal_turn && LeadReport::of(&report).headline.is_empty() {
                self.lead_turn_idle(run);
            } else {
                if on_record {
                    self.lead_report_ready(run);
                }
                run.hub.st.lock().unwrap().lead_ready(report);
            }
            run.wake.notify_one();
            // The run is this turn's until it is delivered, or a scheduler has what comes before that
            // on the board. One that is at work already takes the round there itself.
            if run.hub.driving.claim() {
                let deciding = run.delivering.lock().unwrap();
                let delivered = self.deliver_once_sound(run);
                drop(deciding);
                match (self.me.upgrade(), self.run(&run.hub.id)) {
                    (Some(runs), Some(run)) if delivered => runs.driver_ended(&run, Ok(())),
                    (Some(runs), Some(run)) => {
                        if !on_record {
                            self.lead_report_ready(&run);
                        }
                        runs.launch(run, Phase::Execute)
                    }
                    _ => run.hub.driving.set(false),
                }
            }
        } else if !run.hub.driving.active() {
            self.lead_turn_idle(run);
        }
    }

    /// The lead's turn is over with a report left to the scheduler, which something may still come
    /// before (its collaborators, a critique): on record, or the run would show the lead at work
    /// until it is delivered. A turn that delivers its report itself needs no word:
    /// `run.delivered` ends it.
    fn lead_report_ready(&self, run: &Run) {
        self.sessions.emit(run, status_ev("lead", MemberStatus::WaitingForInput, StatusNote::ReportReady, 0));
    }

    /// The lead's turn is over and it waits for the person's next message: out of its turn before
    /// that is on record, so whoever reads the run on that event finds it idle (`lead_off_turn`
    /// does the rest right after).
    pub fn lead_turn_idle(&self, run: &Run) {
        run.hub.st.lock().unwrap().main.set_in_turn(false);
        self.sessions.emit(run, status_ev("lead", MemberStatus::WaitingForInput, StatusNote::TurnOver, 0));
    }
}

/// Whether the lead's goal was active when Janus stopped: the agent last said so
/// (`goal.status`), and no delivery ended it since.
pub fn goal_was_active(events: &[Event]) -> bool {
    events.iter().rev().find(|e| matches!(e.kind(), EventKind::GoalStatus | EventKind::RunDelivered)).is_some_and(|e| {
        e.kind() == EventKind::GoalStatus
            && e.data.as_ref().is_some_and(|d| GoalState::of(d["status"].as_str()) == GoalState::Active)
    })
}

/// Where a delivered goal stands, for a lead whose conversation goes on in a new session: after its
/// collaboration text (the same as the goal's), the goal, the delivery and the last things said. Used when the
/// runtime cannot load the original session.
pub fn conversation_collaboration(run: &Run, events: &[Event]) -> String {
    let lang = run.hub.lang;
    let summary = delivery_summary(events);
    let summary = if summary.is_empty() {
        lang.pick("（没有记录摘要）", "(No summary recorded)").to_string()
    } else {
        summary
    };
    let recent = recent_exchanges(events, Speakers::Lead, lang);
    let recent = if recent.is_empty() { lang.pick("（无）", "(none)").to_string() } else { recent };
    let goal = goal_now(run, events);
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
