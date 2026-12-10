//! A goal run's main session as a conversation: the lead's before its goal is met and after its
//! delivery, driven by the session layer (`session::converse`); what each turn means for the run
//! is its `Conversant`. The lead's session after delivery opens (loading the old session when it
//! can), takes the person's messages turn by turn and closes when the run leaves memory.

use super::actions::{reached_agent, taken_back};
use super::*;
use crate::base::lang::Lang;

impl App {
    /// The lead's conversation after its goal was delivered, in the background
    /// (`hold_conversation`). When it cannot open or its session breaks off, the run leaves the
    /// live map, so the next message reopens it.
    pub(crate) fn spawn_conversation(self: &Arc<Self>, run: Arc<Run>) {
        let app = self.clone();
        tokio::spawn(async move {
            let Err(err) = app.hold_conversation(&run).await else { return };
            if err.downcast_ref::<Cancelled>().is_some() || run.hub.st.lock().unwrap().cancelled() {
                return;
            }
            crate::base::config::log(format!("conversation {} ended: {err:#}", run.hub.id));
        });
    }

    /// Once no driver is left in `run`, it leaves memory: nothing listens in it any more, and the
    /// next message reopens it.
    pub(crate) async fn forget_once_idle(&self, run: &Run) {
        run.hub.driving.idle().await;
        self.runs.remove(&run.hub.id);
    }
}

/// What the agent of the main session is called in its recent exchanges.
#[derive(Clone, Copy)]
pub(crate) enum Speakers {
    /// It reads its own words.
    You,
    /// The lead of a delivered goal.
    Lead,
}

/// The last twelve things the person and the main session's agent (called `agent`) said, one
/// line each, for a new session that cannot load the old one.
pub(crate) fn recent_exchanges(events: &[Event], speakers: Speakers, lang: Lang) -> String {
    let agent = match speakers {
        Speakers::You => lang.pick("你：", "You: "),
        Speakers::Lead => lang.pick("负责人：", "Lead: "),
    };
    let user = lang.pick("用户：", "User: ");
    // A message still waiting for the agent is not history: it is the prompt the new session gets.
    // One the person took back is not either: they wanted it gone.
    let taken = taken_back(events);
    let waiting = |i: usize, e: &Event| {
        e.kind() == EventKind::UserMessage
            && e.data
                .as_ref()
                .and_then(|d| d["id"].as_str())
                .is_some_and(|id| taken.contains(id) || !reached_agent(id, &events[i + 1..]))
    };
    let mut recent: Vec<String> = events
        .iter()
        .enumerate()
        .rev()
        .filter(|&(i, e)| e.subtask.is_none() && e.attempt.is_none() && !waiting(i, e))
        .filter_map(|(_, e)| match e.kind() {
            EventKind::MemberMessage if !e.text.trim().is_empty() => {
                Some(format!("{agent}{}", clip(e.text.trim(), 500)))
            }
            EventKind::UserMessage if !e.text.trim().is_empty() => Some(format!("{user}{}", clip(e.text.trim(), 500))),
            _ => None,
        })
        .take(12)
        .collect();
    recent.reverse();
    recent.join("\n")
}

impl Run {
    /// Still pursuing the goal the run was started with, before its first delivery.
    fn pursuing(&self) -> bool {
        !self.hub.st.lock().unwrap().lead.phase.ended()
    }
}

/// A goal run's main session: the lead's, before and after its delivery.
impl Conversant for Run {
    /// After delivery, in a new session: the lead's collaboration text and where the goal stands.
    fn system(&self, app: &App, events: &[Event]) -> Result<(String, String)> {
        Ok((crate::team::goal::collaboration(app, self, events)?, String::new()))
    }

    fn conversation_log(&self) -> &'static str {
        "lead-conversation.log"
    }

    fn opened_note(&self, _loaded: bool, _before: bool) -> StatusNote {
        StatusNote::ChatContinued
    }

    /// Its turns hear about the board as the first goal's did.
    fn session_opened(self: &Arc<Self>, app: &Arc<App>) {
        let (app, run) = (app.clone(), self.clone());
        tokio::spawn(async move { app.push_loop(&run).await });
    }

    fn notes_taken(&self, app: &App, notes: &[Msg]) {
        let ids: Vec<&str> = notes.iter().map(|m| m.id.as_str()).collect();
        app.emit(
            self,
            ev(
                EventKind::MessageDelivered,
                "janus",
                format!("恢复会话，把你留给负责人的 {} 条消息发出去", notes.len()),
            )
            .to("lead")
            .data(json!({ "ids": ids })),
        );
    }

    /// The lead's session after delivery waits quietly for the person.
    fn waits_first(&self, _app: &App) {}

    /// Without a live session the run is read-only again; the next message reopens it. While the
    /// scheduler is still running subtasks, it stays reachable until they finish.
    fn leave(self: &Arc<Self>, app: &Arc<App>, opened: bool) {
        if opened && self.hub.driving.active() {
            let (app, run) = (app.clone(), self.clone());
            tokio::spawn(async move { app.forget_once_idle(&run).await });
        } else {
            app.runs.remove(&self.hub.id);
        }
    }

    fn speaker(&self, _lead: &Member) -> String {
        "负责人".into()
    }

    fn collaboration_label(&self) -> Option<&'static str> {
        None
    }

    /// The lead is watched for stalls through each turn.
    fn turn_starting(&self, app: &App) {
        app.watch_lead_turn(self);
    }

    fn turn_streamed(&self, app: &App) {
        app.run_changes_after_turn(self);
    }

    fn turn_ended(&self, app: &App, prompt: &str, text: &str) -> Result<Next> {
        if let Some(reason) = crate::agent::session::goal_settle::goal_refused(prompt, text) {
            if self.pursuing() {
                let name = &self.hub.lead()?.agent_name;
                return Err(crate::team::goal::lead::GoalRefused(format!("{name} 拒绝了 /goal：{reason}")).into());
            }
            app.emit(
                self,
                ev(EventKind::SessionPrompt, "janus", format!("负责人没有把它当作新的目标：{reason}")).to("lead"),
            );
        }
        Ok(Next::GoOn)
    }

    /// While pursuing, the person's words come with a word to go on with the goal (the lead
    /// holds it: its /goal and its collaboration text).
    fn queued_messages(&self, next: String) -> String {
        if self.pursuing() {
            crate::base::lang::tr!(
                self.hub.lang,
                "{next}\n\n请结合这些信息继续推进目标。",
                "{next}\n\nTake this into account and go on with the goal."
            )
        } else {
            next
        }
    }

    fn resume_words(&self) -> Option<String> {
        Some(crate::team::goal::resume::resume_after_hold(self, !self.pursuing()))
    }

    /// The goal met, or a round after delivery. Nothing is delivered (and so merged) while the
    /// person holds the lead.
    fn settled(&self, app: &App, text: &str, goal_turn: bool) {
        if self.pursuing() {
            app.goal_met(self, text);
        } else {
            app.turn_after_delivery(self, text, goal_turn);
        }
    }

    fn off_turn(&self, app: &App) {
        app.lead_off_turn(self);
    }

    /// Whoever waits on the lead hears.
    fn main_ended(&self) {
        self.lead_nudge.notify_one();
    }

    fn waiting(&self, _app: &App) {}

    fn closes_when_idle(&self) -> bool {
        true
    }

    fn parkable(&self, app: &App) -> bool {
        app.parkable(self)
    }

    fn park(&self, app: &App, why: Parked) {
        app.park(self, why);
    }
}
