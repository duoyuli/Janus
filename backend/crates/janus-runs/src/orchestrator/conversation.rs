//! A goal run's main session as a conversation: the lead's before its goal is met and after its
//! delivery, driven by the session layer (`session::converse`); what each turn means for the run
//! is its `Conversant`. The lead's session after delivery opens (loading the old session when it
//! can), takes the person's messages turn by turn and closes when the run leaves memory.

use super::*;
use janus_base::zh;
use janus_model::session::status::MemberStatus;
use janus_session::{Before, status_ev};

impl Runs {
    /// The lead's conversation after its goal was delivered, in the background
    /// (`hold_conversation`). When it cannot open, or its session ends with no round going on that needs
    /// it (`follow_lead`), the run leaves the live map, so the next message reopens it.
    pub fn spawn_conversation(self: &Arc<Self>, run: Arc<Run>) {
        let runs = self.clone();
        tokio::spawn(async move {
            let agent = run.lead_agent();
            let ended = runs.sessions.hold_conversation(&run).await;
            if let Err(err) = &ended {
                janus_base::config::log(format!("conversation {} ended: {err:#}", run.hub.id));
            }
            runs.follow_lead(&run, agent, ended.map(|()| String::new())).await;
        });
    }

    /// Once no driver is left in `run`, it leaves memory: nothing listens in it any more, and the
    /// next message reopens it.
    pub async fn forget_once_idle(&self, run: &Run) {
        run.hub.driving.idle().await;
        self.forget_run(run);
    }

    /// `run` leaves memory. Its last event and status went out while it was still there, so the
    /// clients still read it as live: they hear of it again now and read it as it is.
    fn forget_run(&self, run: &Run) {
        // Stopped in a round after its delivery, it left already, and may have been opened again since.
        if !self.run(&run.hub.id).is_some_and(|held| std::ptr::eq(&*held, run)) {
            return;
        }
        if self.registry.remove(&run.hub.id).is_some() {
            self.k.tell(Happened::Relisted(&run.hub.id));
        }
    }
}

impl Run {
    /// Still pursuing the goal the run was started with, before its first delivery.
    fn pursuing(&self) -> bool {
        !self.hub.st.lock().unwrap().lead.phase().ended()
    }
}

/// A goal run's main session: the lead's, before and after its delivery.
impl Conversant for Run {
    /// After delivery, in a new session: the lead's collaboration text and where the goal stands.
    fn system(&self, events: &[Event]) -> Result<(String, String)> {
        let runs = self.runs().context("Janus is stopping")?;
        Ok((runs.collaboration(self, events)?, String::new()))
    }

    fn changed_since(&self, _events: &[Event]) -> Option<String> {
        None
    }

    fn about_you(&self) -> Option<janus_model::session::AboutYou> {
        let runs = self.runs()?;
        runs.sessions.about_you(runs.sessions.run_project(&self.hub.id).as_deref(), self.hub.lang)
    }

    fn conversation_log(&self) -> &'static str {
        "lead-conversation.log"
    }

    fn opened_note(&self, _loaded: bool, _before: bool) -> StatusNote {
        StatusNote::ChatContinued
    }

    /// Its turns hear about the board as the first goal's did.
    fn session_opened(self: &Arc<Self>) {
        self.hub.st.lock().unwrap().lead.followed();
        let Some(runs) = self.runs() else { return };
        let run = self.clone();
        tokio::spawn(async move { runs.push_loop(&run).await });
    }

    fn notes_taken(&self, notes: &[Msg]) {
        let Some(runs) = self.runs() else { return };
        let ids: Vec<&str> = notes.iter().map(|m| m.id.as_str()).collect();
        runs.sessions.emit(
            self,
            ev(
                EventKind::MessageDelivered,
                Actor::Janus,
                format!("恢复会话，把你留给负责人的 {} 条消息发出去", notes.len()),
            )
            .to(Actor::Lead)
            .data(json!({ "ids": ids })),
        );
    }

    /// The lead's session after delivery waits for the person: on record, or the run would show it
    /// at work (the message that opened it was taken back meanwhile).
    fn waits_first(&self) {
        let Some(runs) = self.runs() else { return };
        runs.sessions.emit(self, status_ev("lead", MemberStatus::WaitingForInput, StatusNote::SessionOpen, 0));
    }

    /// Whoever follows the session has it leave memory, unless a round goes on (`follow_lead`).
    fn leave(self: &Arc<Self>, _opened: bool) {}

    fn speaker(&self, _lead: &Member) -> String {
        "负责人".into()
    }

    fn collaboration_label(&self) -> Option<&'static str> {
        None
    }

    /// The lead is watched for stalls through each turn.
    fn turn_starting(&self) {
        let Some(runs) = self.runs() else { return };
        runs.watch_lead_turn(self);
    }

    fn leads_board(&self) -> bool {
        true
    }

    fn turn_streamed(&self) -> Before {
        if let Some(runs) = self.runs() {
            runs.run_changes_after_turn(self);
        }
        Box::pin(std::future::ready(()))
    }

    fn turn_ended(&self, prompt: &str, text: &str) -> Result<Next> {
        let runs = self.runs().context("Janus is stopping")?;
        if let Some(reason) = janus_model::session::goal_settle::goal_refused(prompt, text) {
            if self.pursuing() {
                let name = &self.hub.lead()?.agent_name;
                return Err(crate::lead::GoalRefused(zh!("{name} 拒绝了 /goal：{reason}")).into());
            }
            runs.sessions.emit(
                self,
                ev(EventKind::SessionPrompt, Actor::Janus, format!("负责人没有把它当作新的目标：{reason}"))
                    .to(Actor::Lead),
            );
        }
        Ok(Next::GoOn)
    }

    /// While pursuing, the person's words come with a word to go on with the goal (the lead
    /// holds it: its /goal and its collaboration text).
    fn queued_messages(&self, next: String) -> String {
        if self.pursuing() {
            janus_base::tr!(
                self.hub.lang,
                "{next}\n\n请结合这些信息继续推进目标。",
                "{next}\n\nTake this into account and go on with the goal."
            )
        } else {
            next
        }
    }

    fn resume_words(&self) -> Option<String> {
        Some(crate::lead::resume::resume_after_hold(self, !self.pursuing()))
    }

    /// While the run goes on, the scheduler delivers and the board reaches the lead between its
    /// turns: held, it counts as in one, so the delivery waits for the person and what comes to
    /// the board queues. A delivery already going is let finish first (`Run::delivering`). A lead
    /// that is done, or whose run is delivered, starts nothing by itself.
    fn held_between_turns(&self) -> bool {
        let _decided = self.delivering.lock().unwrap();
        let mut st = self.hub.st.lock().unwrap();
        let goes_on = st.status.is_active() && self.hub.driving.active();
        if goes_on {
            st.main.set_in_turn(true);
        }
        goes_on
    }

    /// One still on the board (its report waits for the critique, or Janus asked it something of
    /// its round) does: nobody else would. It counts as in a turn from here, so no delivery comes first.
    fn answers_queued(&self) -> bool {
        let _decided = self.delivering.lock().unwrap();
        let mut st = self.hub.st.lock().unwrap();
        st.main.set_in_turn(false);
        let answers = self.lead_on_duty(&st);
        st.main.set_in_turn(answers);
        answers
    }

    /// Its report still waits, as before.
    fn let_go_between_turns(&self) {
        let Some(runs) = self.runs() else { return };
        runs.lead_turn_idle(self);
    }

    /// The goal met, or a round after delivery. Nothing is delivered (and so merged) while the
    /// person holds the lead.
    fn settled(&self, text: &str, goal_turn: bool) {
        let Some(runs) = self.runs() else { return };
        if self.pursuing() {
            runs.goal_met(self, text, goal_turn);
        } else {
            runs.turn_after_delivery(self, text, goal_turn);
        }
    }

    fn off_turn(&self) {
        let Some(runs) = self.runs() else { return };
        runs.lead_off_turn(self);
    }

    /// A round that goes on waits for it to come back to what it was in the middle of; with none, whoever
    /// asked for the turn is told (`Runs::lead_left`).
    fn cut_off(&self) {
        let mut st = self.hub.st.lock().unwrap();
        st.lead.turn_cut_off();
        if st.lead.phase().ended() && self.hub.driving.active() {
            st.lead.told();
        }
    }

    /// Whoever waits on the lead hears.
    fn main_ended(&self) {
        self.lead_nudge.notify_one();
    }

    fn waiting(&self) {}

    fn closes_when_idle(&self) -> bool {
        true
    }

    fn parkable(&self) -> bool {
        let Some(runs) = self.runs() else { return false };
        runs.parkable(self)
    }

    fn park(&self, why: Parked) {
        let Some(runs) = self.runs() else { return };
        runs.park(self, why);
    }
}
