//! A run's main session as a conversation: a chat, a Loop's session, a consolidation, and the
//! lead's session after delivery. It opens (loading the old session when it can), takes the
//! person's messages turn by turn and closes when the run leaves memory.
// @project-doc docs/domains/20261120-chats.md#chat_session

use super::actions::{reached_agent, taken_back};
use super::*;
use crate::base::lang::Lang;

impl App {
    /// Run a conversation in the background (`lead_conversation`). When it cannot open or its
    /// session breaks off, the run leaves the live map, so the next message reopens it; a chat
    /// also records why, since nobody else would tell the person.
    pub(crate) fn spawn_conversation(self: &Arc<Self>, run: Arc<Run>) {
        let app = self.clone();
        tokio::spawn(async move {
            let Err(err) = app.lead_conversation(&run).await else { return };
            if err.downcast_ref::<Cancelled>().is_some() || run.hub.st.lock().unwrap().cancelled() {
                return;
            }
            // A Loop's session ending ends its wake.
            if run.kind == RunKind::Loop {
                app.loop_session_ended(&run, &format!("{err:#}"));
            }
            if run.kind.single_session() && !run.hub.driving.active() {
                app.runs.remove(&run.hub.id);
                app.emit(
                    &run,
                    failed_event(crate::agent::run::model::status::RunFailure::SessionEnded, &format!("{err:#}")),
                );
                app.set_status(&run, RunStatus::Failed);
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

    /// A conversation in the run's main session. For a delivered or accepted run it is the lead's
    /// regular conversation after the goal; for a chat, the conversation with its one digital
    /// employee, without board, goal or delivery. The session is restored with `session/load`
    /// when the runtime still has it, with the system layer it already has, so it is told nothing
    /// again; otherwise a new session starts with a compact account of what was said so far (and,
    /// for a goal, the delivery).
    // @project-doc docs/domains/20261120-chats.md#chat_session
    pub(super) async fn lead_conversation(self: &Arc<Self>, run: &Arc<Run>) -> Result<()> {
        // A chat and a Loop's session: one member, no board to run, no delivery.
        let chat = run.kind.single_session();
        let lead = run.hub.lead()?.clone();
        let standing = standing_instructions(&lead, run.hub.lang);
        let channel = lead.kind.instruction_channel();
        let events = self.db.events(&run.hub.id, 0)?;
        let old_session = last_lead_session(&events);
        // How to work with Janus (the lead's collaboration text after delivery, a Loop's rules), and for a chat
        // or a Loop opened in a new session, what was said so far.
        // @project-doc docs/domains/20261121-loops.md#loop_session
        let spec = run.kind.spec();
        let guide = spec.collaboration(self, run, &events)?;
        let history = spec.history(&events, run.hub.lang);
        let fresh = system_layer(&[&guide, &history, &standing]);
        let old = previous_system(&events, old_session.as_deref(), &standing);
        let owner = Owner { session: SessionKey::Lead, attempt: 0 };
        let opened = self
            .open_conversation(
                &**run,
                &lead,
                &channel,
                old.as_ref().map(|(s, k)| (*s, k.as_str())),
                &fresh,
                run.kind.conversation_log(),
            )
            .await;
        let Conversation { conn, mut rx, mut ctl, session, loaded, resources } = match opened {
            Ok(opened) => opened,
            Err(err) => {
                self.runs.remove(&run.hub.id);
                return Err(err);
            }
        };
        let result = async {
            let (sid, applied, controls) = main_session_ready(&conn, &session, &lead, &resources).await?;
            let opened = match (chat, loaded || old_session.is_some()) {
                (true, false) => StatusNote::ChatStarted,
                (true, true) if loaded => StatusNote::ChatResumed,
                (true, true) => StatusNote::ChatReopened,
                (false, _) => StatusNote::ChatContinued,
            };
            self.emit(
                run,
                status_ev("lead", MemberStatus::Thinking, opened, 0)
                    .also(json!({ "session": sid, "config": applied, "mode": "chat" })),
            );
            {
                let mut st = run.hub.st.lock().unwrap();
                st.main.opened(&sid);
            }
            if chat {
                self.set_status(run, RunStatus::Running);
            } else {
                // Its turns hear about the board as the first goal's did.
                let (app, r) = (self.clone(), run.clone());
                tokio::spawn(async move { app.push_loop(&r).await });
            }
            let ctx = Ctx { member: "lead", subtask: None, attempt: None, goal: true };
            // A loaded session may not return its options. Keep the controls already in the
            // event log instead of replacing them with an empty list.
            if has_controls(&controls) {
                self.show(run, (EventKind::SessionControls, "会话选项".into(), controls), &ctx);
            }
            // A loaded session already has its system layer and got it again unchanged: nothing new
            // went in, so nothing new is recorded.
            if !loaded {
                if !guide.is_empty() {
                    self.record_system(&**run, &ctx, &sid, &channel, SystemPart::Collaboration, &guide);
                }
                if !history.is_empty() {
                    self.record_system(&**run, &ctx, &sid, &channel, SystemPart::History, &history);
                }
                self.record_system(&**run, &ctx, &sid, &channel, SystemPart::Instructions, &standing);
            }

            // The message that reopened the run was queued as a note; otherwise wait for one.
            let mut prompt = {
                let mut st = run.hub.st.lock().unwrap();
                st.notes.remove("lead").unwrap_or_default().into_iter().map(|n| n.msg).collect::<Vec<_>>()
            };
            if prompt.is_empty() {
                if chat {
                    // A new chat, or one reopened without a message waiting: the person writes first.
                    self.emit(run, status_ev("lead", MemberStatus::WaitingForInput, StatusNote::SessionOpen, 0));
                }
                match self.wait_for_message(&**run, &conn, &mut rx, &sid, &mut ctl, &ctx).await? {
                    Some(text) => prompt.push(Msg { id: "chat-open".into(), text, from: Sender::User }),
                    None => return Ok(()),
                }
            } else if chat {
                // A chat's messages opened its session: each goes in as this new turn.
                for m in &prompt {
                    self.route_message(run, "lead", "", 0, &m.id, Delivery::Prompt);
                }
            } else {
                let ids: Vec<&str> = prompt.iter().map(|m| m.id.as_str()).collect();
                self.emit(
                    run,
                    ev(
                        EventKind::MessageDelivered,
                        "janus",
                        format!("恢复会话，把你留给负责人的 {} 条消息发出去", prompt.len()),
                    )
                    .to("lead")
                    .data(json!({ "ids": ids })),
                );
            }
            let next = prompt.iter().map(|m| m.text.as_str()).collect::<Vec<_>>().join("\n\n");
            let mut session = PromptSession { conn: &conn, rx: &mut rx, sid: &sid };
            self.converse(&**run, &mut session, &mut ctl, &ctx, next, None).await.map(drop)
        }
        .await;
        self.end_main_session(&**run, &owner, &conn).await;
        // Without a live session the run is read-only again; the next message reopens it. If the
        // scheduler is still running subtasks, leave the run reachable until they finish.
        if run.hub.driving.active() {
            let (app, r) = (self.clone(), run.clone());
            tokio::spawn(async move { app.forget_once_idle(&r).await });
        } else {
            self.runs.remove(&run.hub.id);
        }
        result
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
        !self.kind.single_session() && !self.hub.st.lock().unwrap().lead.phase.ended()
    }
}

/// A run's main session: the lead's for a goal, before and after its delivery, and for now the
/// one session of a chat, a Loop's wake and a consolidation.
impl Conversant for Run {
    fn speaker(&self, lead: &Member) -> String {
        if self.kind.single_session() { lead.name.clone() } else { "负责人".into() }
    }

    fn collaboration_label(&self) -> Option<&'static str> {
        self.kind.collaboration_label()
    }

    /// A goal's lead is watched for stalls through each turn.
    fn turn_starting(&self, app: &App) {
        if self.kind == RunKind::Goal {
            app.watch_lead_turn(self);
        }
    }

    fn turn_streamed(&self, app: &App) {
        app.run_changes_after_turn(self);
    }

    fn turn_ended(&self, app: &App, prompt: &str, text: &str) -> Result<Next> {
        match self.kind {
            RunKind::Loop => app.loop_turn_ended(self),
            // A consolidation is one turn: on record, delivered, and its session closes.
            RunKind::Consolidation => {
                app.consolidation_turn_ended(self, text)?;
                return Ok(Next::Stop);
            }
            RunKind::Goal | RunKind::Chat => {}
        }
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

    fn resume_words(&self) -> String {
        crate::team::goal::resume::resume_after_hold(self, !self.pursuing())
    }

    /// The goal met, a chat's reply (nothing to deliver: the reply is the result), or a round
    /// after delivery. Nothing is delivered (and so merged) while the person holds the lead.
    fn settled(&self, app: &App, text: &str, goal_turn: bool) {
        if self.pursuing() {
            app.goal_met(self, text);
        } else if self.kind.single_session() {
            app.lead_turn_idle(self);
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

    /// A chat that has just opened or answered is the one used last: one beyond the limit closes.
    fn waiting(&self, app: &App) {
        if self.kind == RunKind::Chat {
            app.trim_chats(self);
        }
    }

    fn closes_when_idle(&self) -> bool {
        self.kind.closes_when_idle()
    }

    fn parkable(&self, app: &App) -> bool {
        app.parkable(self)
    }

    fn park(&self, app: &App, why: Parked) {
        app.park(self, why);
    }
}
