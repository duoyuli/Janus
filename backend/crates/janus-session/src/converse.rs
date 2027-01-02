//! A holder's main session as a conversation: opened (loading the old session when it can, else
//! a new one with what it needs to know), then turn after turn until it closes. The holder says
//! what each turn's end means for it (`Conversant`); the session layer runs the rest.

use crate::Sessions;
use crate::acp::client::{AcpConn, Incoming};
use crate::mcp::random_token;
use crate::messages::{Batch, HandingBack};
use crate::open::*;
use crate::quota::Brought;
use crate::reopen::{Reopened, StillThere, reopen};
use crate::requests::*;
use crate::*;
use anyhow::{Result, anyhow, bail};
use janus_agents::kinds::{AgentKind, InstructionChannel};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::zh;
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::log::ev;
use janus_model::record::replaced::Lost;
use janus_model::session::AboutYou;
use janus_model::session::SessionKey;
use janus_model::session::delivery::{Delivery, PromptChannel};
use janus_model::session::status::{MemberStatus, Parked, StatusNote};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::mpsc;

/// What a holder makes of its main session's conversation, which the session layer drives: the
/// one place it is asked about the turns of that session.
pub trait Conversant: Holder + Send + Sync + 'static {
    /// What the main session is told when it opens anew, given the holder's log: how it works
    /// with Janus (the collaboration part) and what was said so far (the history part), either
    /// possibly empty.
    fn system(&self, events: &[Event]) -> Result<(String, String)>;

    /// What its session has to be told when it is loaded again, since it keeps the system layer it
    /// had: what changed around it that no prompt since has said (`moved_note`).
    fn changed_since(&self, events: &[Event]) -> Option<String>;

    /// 「关于你」 for its new session, when the person shares it with this holder's work
    /// (`Sessions::about_you`).
    fn about_you(&self) -> Option<AboutYou>;

    /// The log file of the main session's agent process.
    fn conversation_log(&self) -> &'static str;

    /// How the opening of the main session reads: the old session `loaded`, or a new one, after
    /// an earlier session on record (`before`) or not.
    fn opened_note(&self, loaded: bool, before: bool) -> StatusNote;

    /// The main session is open and ready for its first prompt.
    fn session_opened(self: &Arc<Self>);

    /// The messages left for the agent while no session was open go in as the first turn.
    fn notes_taken(&self, notes: &[Msg]);

    /// Nothing waits for the agent: the session waits for the person's first message.
    fn waits_first(&self);

    /// The conversation is over (`opened`), or its session could not open: the holder leaves
    /// memory, so the next message opens it again.
    fn leave(self: &Arc<Self>, opened: bool);

    /// What the person reads the main session's agent called when its start times out.
    fn speaker(&self, lead: &Member) -> String;

    /// How the system layer's collaboration part is labelled on record, if not the lead's.
    fn collaboration_label(&self) -> Option<&'static str>;

    /// A turn of the main session starts (a goal's lead is watched for stalls through it).
    fn turn_starting(&self);

    /// Its main session is a goal's lead, which waits for a board (`BoardWait`).
    fn leads_board(&self) -> bool;

    /// The turn's reply is in (a goal saves what the run changed); the turn is over once this is done.
    fn turn_streamed(&self) -> Before;

    /// The turn that `prompt` started ended with `text`: whether the conversation goes on.
    fn turn_ended(&self, prompt: &str, text: &str) -> Result<Next>;

    /// The person's messages queued during the turn, as the next prompt (`next`).
    fn queued_messages(&self, next: String) -> String;

    /// The words that hand the session back to its agent after the person held it; `None` when
    /// the person cannot hold it (`Holder::takes_over`).
    fn resume_words(&self) -> Option<String>;

    /// The person takes the main session over between its turns: `true` when the holder goes on
    /// around it (a goal's round), which from now on waits for the session as if it were in a
    /// turn; `false` when nothing would start a turn of it but their own message.
    fn held_between_turns(&self) -> bool;

    /// The person let go of the session they held, with what is there: whether it is still the one
    /// to see to what came meanwhile, which then starts its next turn.
    fn answers_queued(&self) -> bool;

    /// The person let go of a session they had taken over between its turns, with nothing said:
    /// it waits again as it did before.
    fn let_go_between_turns(&self);

    /// Nothing more goes in after the turn that ended with `text` (`goal_turn`: it belonged to a
    /// `/goal`): the holder settles it before the session waits for the next message.
    fn settled(&self, text: &str, goal_turn: bool);

    /// The main session left its turn, finished or ended.
    fn off_turn(&self);

    /// The main session ended in the middle of a turn; before `off_turn` and `main_ended`.
    fn cut_off(&self) {}

    /// The main session ended.
    fn main_ended(&self);

    /// The main session waits for the next message.
    fn waiting(&self);

    /// An idle main session closes after `idle_after`.
    fn closes_when_idle(&self) -> bool;

    /// The main session may close now to free its seat.
    fn parkable(&self) -> bool;

    /// Its agent may leave commands running in the background when a turn ends (a chat of the person's): it then begins turns
    /// by itself, and nothing but the person waits on those it has.
    fn keeps_background(&self) -> bool {
        false
    }

    /// Record that the main session closes for `why`; the caller closes it.
    fn park(&self, why: Parked);
}

/// Whether a conversation goes on after a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    GoOn,
    /// The conversation ends with this turn (a consolidation is one turn).
    Stop,
}

/// What a conversation goes on with.
pub enum Goes {
    /// The next prompt.
    Prompt(String),
    /// A turn the agent began by itself, with the first it sent of it where that came between turns.
    Agent(Option<Incoming>),
}

/// What opens a turn of the main session (`Goes`), a prompt with the channel it goes in on.
pub(crate) enum TurnOpens<'a> {
    Prompt(PromptChannel, &'a str),
    Agent(Option<Incoming>),
}

/// A conversation's main session once it is open: loaded (the old session, with the system layer
/// it had) or new.
pub struct Conversation {
    pub conn: Arc<AcpConn>,
    pub rx: mpsc::UnboundedReceiver<Incoming>,
    pub ctl: Control,
    pub session: Value,
    pub loaded: bool,
    /// Why it is a new one where there was an earlier session to go back into.
    pub lost: Option<Lost>,
    pub resources: Vec<janus_library::Delivery>,
}

/// What Janus puts in a session's system layer before the person's standing instructions.
#[derive(Clone, Copy)]
pub enum SystemPart {
    /// How to work with Janus and the other members: the lead's collaboration text, a collaborator's rules. A goal's,
    /// a Loop's and a consolidation's sessions get it; a chat in a project gets the project's shared information and
    /// memory here, and one outside a project nothing.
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

/// A run's main session just opened: its id, the controls applied to it with the resources it
/// was given, and the options it offers.
pub async fn main_session_ready(
    conn: &AcpConn,
    session: &Value,
    lead: &Member,
    resources: &[janus_library::Delivery],
) -> Result<(String, Value, Value)> {
    let sid = session["sessionId"].as_str().unwrap_or_default().to_string();
    if sid.is_empty() {
        bail!("负责人的会话没有返回 sessionId");
    }
    let mut applied = configure_session(conn, session, lead).await?;
    applied["resources"] = json!(resources);
    let controls = crate::acp::updates::controls(session, lead, &applied);
    Ok((sid, applied, controls))
}

/// Whether a session's options (`acp::updates::controls`) name anything; a loaded session may return none.
pub fn has_controls(controls: &Value) -> bool {
    controls["model"].is_object()
        || controls["mode"].is_object()
        || controls["controls"].as_array().is_some_and(|a| !a.is_empty())
}

/// The ACP session id of the lead's last session, from the event log; none from before a Loop was
/// handed over, whose session was someone else's or told another way of working.
pub fn last_lead_session(events: &[Event]) -> Option<String> {
    events.iter().rev().take_while(|e| e.kind() != EventKind::LoopHandedOver).find_map(|e| {
        if e.attempt.is_some() || !e.in_lead_session() {
            return None;
        }
        e.data.as_ref()?.get("session")?.as_str().map(str::to_owned)
    })
}

/// Whether the main session's folder changed since a session last ran in it (its chat was put in a
/// project, its Loop's project moved).
pub fn moved_since_session(events: &[Event]) -> bool {
    events
        .iter()
        .rev()
        .take_while(|e| last_lead_session(std::slice::from_ref(e)).is_none())
        .any(|e| matches!(e.kind(), EventKind::RunInProject | EventKind::LoopMoved))
}

/// The session `sid` to go back into, if any, with the system layer it last opened with
/// (`recorded_system`), or `standing` when none was recorded.
pub fn previous_system<'a>(events: &[Event], sid: Option<&'a str>, standing: &str) -> Option<(&'a str, String)> {
    sid.map(|sid| (sid, recorded_system(events, sid).unwrap_or_else(|| standing.to_string())))
}

/// The system layer session `sid` last opened with, put back together from what Janus recorded of
/// it (`session.prompt` events with a `via`). Loading the session with exactly this layer changes
/// nothing in it: the runtime re-sends instructions only when the layer differs (codex-acp treats
/// a different one as a system prompt change). A session recorded twice keeps its last layer; one that took
/// another's place so that the agent forgets a message has that one's (`rewind`).
// @project-doc docs/interfaces/20261031-acp_integration.md#system_layer
pub(crate) fn recorded_system(events: &[Event], sid: &str) -> Option<String> {
    let mut parts: Vec<(Option<PromptChannel>, &str)> = vec![];
    for d in events.iter().rev().filter(|e| e.kind() == EventKind::SessionPrompt).filter_map(|e| e.data.as_ref()) {
        if d["session"].as_str() != Some(sid) || !d["via"].is_string() {
            continue;
        }
        let channel = PromptChannel::of(d);
        if parts.iter().any(|(c, _)| *c == channel) {
            break;
        }
        parts.push((channel, d["prompt"].as_str().unwrap_or_default()));
    }
    if parts.is_empty() {
        return crate::rewind::went_on_from(events, sid).and_then(|from| recorded_system(events, from));
    }
    let texts: Vec<&str> = parts.iter().rev().map(|(_, t)| *t).collect();
    Some(system_layer(&texts))
}

/// The person's standing rules for this member: the agent's custom prompt, then the employee's instructions.
/// Skills and MCP are not here: they reach the agent through its own mechanisms.
pub fn standing_instructions(m: &Member, lang: Lang) -> String {
    let mut parts = vec![];
    if !m.prompt.trim().is_empty() {
        let from = if m.agent_name.is_empty() { m.kind.as_str() } else { &m.agent_name };
        let prompt = m.prompt.trim();
        parts.push(tr!(lang, "Agent 设置（{from}）：\n{prompt}", "Agent settings ({from}):\n{prompt}"));
    }
    if !m.employee_prompt.trim().is_empty() {
        let (name, prompt) = (&m.name, m.employee_prompt.trim());
        parts.push(tr!(lang, "数字员工的指令（{name}）：\n{prompt}", "Employee instructions ({name}):\n{prompt}"));
    }
    if parts.is_empty() {
        return String::new();
    }
    let parts = parts.join("\n\n");
    tr!(
        lang,
        "以下是用户的长期要求，整个会话都有效。\n\n{parts}",
        "The following standing instructions from the user apply throughout the session.\n\n{parts}"
    )
}

/// A session's system layer: Janus's instructions for it (its collaboration text or rules), then the person's
/// standing rules.
pub fn system_layer(parts: &[&str]) -> String {
    parts.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// How the runtime starts for `member`'s session: with the system layer when its agent takes it
/// from the environment (Codex's developer instructions; Claude Code takes it in `session/new`),
/// with the settings or arguments its permission mode needs from the start (`Profile::mode_settings`,
/// `OpeningMode::args`), and,
/// for a goal's lead (`lead`), with what its kind needs to wait for the board (`BoardWait`).
pub fn member_spec(
    mut spec: crate::acp::client::AgentSpec,
    member: &Member,
    system: &str,
    lead: bool,
) -> crate::acp::client::AgentSpec {
    let profile = member.kind.profile();
    let mut settings: Vec<(&str, Value)> = vec![];
    if profile.instructions == InstructionChannel::Developer && !system.is_empty() {
        settings.push(("developer_instructions", json!(system)));
    }
    let mode = member.session["mode"].as_str().unwrap_or_default();
    settings.extend(profile.mode_settings(mode).iter().map(|(k, v)| (*k, json!(v))));
    // Janus starts a process per session, so what it starts with is of this session alone.
    let args = profile.opening_mode(&member.session).map_or(&[][..], |mode| mode.args);
    spec.args.extend(args.iter().map(|a| a.to_string()));
    if let Some(wait) = profile.goal.as_ref().map(|g| &g.board_wait).filter(|_| lead) {
        settings.extend(wait.config.iter().map(|(k, v)| (*k, json!(v))));
        // Over what the agent was given for them: a shorter limit would cut a `wait` off.
        for (k, v) in wait.env {
            spec.env.retain(|(key, _)| key != k);
            spec.env.push((k.to_string(), v.to_string()));
        }
    }
    with_codex_config(spec, &settings)
}

/// Codex takes developer instructions, and its thread's approval and sandbox settings, only from
/// its config: merge `settings` into the one this runtime process starts with, a dotted key into
/// the tables it names. Janus starts a process per session, so each member gets its own.
fn with_codex_config(
    mut spec: crate::acp::client::AgentSpec,
    settings: &[(&str, Value)],
) -> crate::acp::client::AgentSpec {
    if settings.is_empty() {
        return spec;
    }
    let i = spec.env.iter().position(|(k, _)| k == "CODEX_CONFIG");
    let mut cfg: Value =
        i.and_then(|i| serde_json::from_str(&spec.env[i].1).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}));
    for (k, v) in settings {
        let mut at = &mut cfg;
        let mut keys = k.split('.').peekable();
        while let Some(key) = keys.next() {
            if keys.peek().is_none() {
                at[key] = v.clone();
                break;
            }
            if !at[key].is_object() {
                at[key] = json!({});
            }
            at = &mut at[key];
        }
    }
    let v = cfg.to_string();
    match i {
        Some(i) => spec.env[i].1 = v,
        None => spec.env.push(("CODEX_CONFIG".into(), v)),
    }
    spec
}

impl Sessions {
    /// One turn of a run's main session, which `opens` it: streamed until the turn ends, and what the run changed meanwhile recorded. Returns the reply and whether
    /// the turn belonged to a goal (a `/goal` command, or a message while one was active).
    pub(crate) async fn main_turn<H: Conversant + ?Sized>(
        &self,
        h: &H,
        session: &mut PromptSession<'_>,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
        opens: TurnOpens<'_>,
    ) -> Result<(String, bool)> {
        let prompt = match &opens {
            TurnOpens::Prompt(_, prompt) => prompt,
            TurnOpens::Agent(_) => "",
        };
        let goal_turn = {
            let mut st = h.hub().st.lock().unwrap();
            st.main.set_in_turn(true);
            janus_model::session::goal_settle::starts_goal(prompt) || st.main.goal_active()
        };
        // A goal's lead is watched for stalls through each turn.
        h.turn_starting();
        let text = match opens {
            TurnOpens::Prompt(channel, prompt) => {
                let prompt = ctl.unsaid.as_ref().map_or_else(|| prompt.to_string(), |u| u.out_of(prompt));
                self.record_session_prompt(h, ctx, session.sid, channel, &prompt);
                self.stream_prompt(h, session, &prompt, ctx, Some(ctl)).await?
            }
            TurnOpens::Agent(first) => {
                self.own_turn_begins(h, ctx);
                self.stream_own_turn(h, session, first, ctx, ctl).await?
            }
        };
        h.turn_streamed().await;
        Ok((text, goal_turn))
    }

    /// A run's main session ended, however it did: nothing is in it any more, what it waited for
    /// is withdrawn, its agent stops, and whoever waits on the lead hears.
    pub async fn end_main_session<H: Conversant + ?Sized>(&self, h: &H, owner: &Owner, conn: &Arc<AcpConn>) {
        let in_turn = {
            let mut st = h.hub().st.lock().unwrap();
            let in_turn = st.main.in_turn();
            st.main.closed();
            in_turn
        };
        if in_turn {
            h.cut_off();
        }
        self.close_session(h, owner, Some(conn), "负责人的会话已结束，撤回这个请求").await;
        self.background_closed(h, &Ctx { member: "lead", subtask: None, attempt: None, goal: None });
        h.off_turn();
        h.main_ended();
    }

    /// Keep what the person sent to a session closed before it read anything: their messages wait
    /// in the notes the next session takes when it starts, as if none had been open.
    fn keep_unread<H: Holder + ?Sized>(&self, h: &H, mut ctl: Control) {
        let mut unread = vec![];
        while let Ok(cmd) = ctl.rx.try_recv() {
            match cmd {
                Steer::Message(m) | Steer::Goal(m) => unread.push(m),
                Steer::Retract(id) => unread.retain(|m| m.id != id),
                _ => {}
            }
        }
        let ids: Vec<String> = unread.iter().map(|m| m.id.clone()).collect();
        // Ahead of any left since the session closed, which were sent after them.
        let notes = unread.into_iter().map(|m| Note::new(m, ""));
        h.hub().st.lock().unwrap().notes.entry("lead".into()).or_default().splice(0..0, notes);
        for id in ids {
            self.emit(h, crate::messages::opens_with_event(&id));
        }
    }

    /// Open a run's main session: a conversation's, or the lead's goal session (new, or continued
    /// after a restart). `old` is the session to go back into and the system layer it already has: it is
    /// opened with exactly that layer. Once it is there no more (`Lost`), a new session starts with
    /// `fresh`, which carries what the agent needs to know; any other failure leaves it for the next
    /// try (`StillThere`), so a sign-in that ran out costs nobody their conversation. Codex reads its layer from the
    /// environment its runtime starts with, so that new session needs a new runtime process.
    /// The agent's output goes to `log` in the run's log directory.
    pub async fn open_conversation<H: Conversant + ?Sized>(
        &self,
        h: &H,
        lead: &Member,
        channel: &InstructionChannel,
        old: Option<(&str, &str)>,
        fresh: &str,
        log: &str,
    ) -> Result<Conversation> {
        let owner = Owner { session: SessionKey::Lead, attempt: 0 };
        let (mut started, mut lost) = (None, None);
        if let Some((sid, kept)) = old {
            let (conn, mut rx, ctl) =
                self.start_conversation_agent(h, lead, kept, log).await.map_err(StillThere::because)?;
            let http = lead.kind.profile().takes_http_mcp(&conn.capabilities);
            let opening = self.conversation_opening(h, lead, http, channel, kept);
            let back = reopen(&conn, &mut rx, &opening, &h.hub().workdir, self.earlier(lead, sid));
            let back = tokio::time::timeout(self.cfg.startup_timeout, back).await;
            match back.unwrap_or_else(|_| Err(self.opens_too_long())) {
                Ok(Reopened::Back(session)) => {
                    let resources = opening.resources;
                    return Ok(Conversation { conn, rx, ctl, session, loaded: true, lost: None, resources });
                }
                Ok(Reopened::Lost(why)) => lost = Some(why),
                Err(err) => {
                    self.close_session(h, &owner, Some(&conn), "负责人的会话已结束，撤回这个请求").await;
                    self.keep_unread(h, ctl);
                    return Err(StillThere::because(err));
                }
            }
            if lead.kind.profile().system_at_launch() && kept != fresh {
                self.close_session(h, &owner, Some(&conn), "重新打开会话，撤回这个请求").await;
                self.keep_unread(h, ctl);
            } else {
                started = Some((conn, rx, ctl));
            }
        }
        let (conn, mut rx, ctl) = match started {
            Some(started) => started,
            None => self.start_conversation_agent(h, lead, fresh, log).await?,
        };
        let http = lead.kind.profile().takes_http_mcp(&conn.capabilities);
        let opening = self.conversation_opening(h, lead, http, channel, fresh);
        let session =
            tokio::time::timeout(self.cfg.startup_timeout, new_session(&conn, &mut rx, &h.hub().workdir, &opening))
                .await
                .unwrap_or_else(|_| Err(self.opens_too_long()));
        match session {
            Ok(session) => {
                Ok(Conversation { conn, rx, ctl, session, loaded: false, lost, resources: opening.resources })
            }
            Err(err) => {
                self.close_session(h, &owner, Some(&conn), "负责人的会话已结束，撤回这个请求").await;
                Err(err)
            }
        }
    }

    fn opens_too_long(&self) -> anyhow::Error {
        anyhow!("负责人打开会话超过 {} 分钟没有完成", self.cfg.startup_timeout.as_secs() / 60)
    }

    /// Start the runtime of a conversation's main session, with `system` as its system layer where
    /// the agent reads it from its environment (Codex) and the settings of its permission mode.
    pub(crate) async fn start_conversation_agent<H: Conversant + ?Sized>(
        &self,
        h: &H,
        lead: &Member,
        system: &str,
        log: &str,
    ) -> Result<(Arc<AcpConn>, mpsc::UnboundedReceiver<Incoming>, Control)> {
        let mut spec = member_spec(self.spec_for(&lead.agent)?, lead, system, h.leads_board());
        if h.keeps_background() {
            crate::background::allow(&mut spec);
        }
        if lead.kind.profile().trusts_workspaces {
            // Claude Code only runs /goal in a workspace it trusts, in a chat too.
            self.library.trust_claude_workspace(&lead.agent, &h.hub().workdir)?;
        }
        // The library router's URL carries this secret; a run reopened after a restart has none yet.
        let token = random_token()?;
        {
            let mut st = h.hub().st.lock().unwrap();
            if st.mcp_token.is_empty() {
                st.mcp_token = token;
            }
        }
        if lead.kind.profile().opens_at_launch() {
            let channel = lead.kind.profile().instructions;
            spec = self.conversation_opening(h, lead, true, &channel, system).at_launch(lead.kind, spec)?;
        }
        let log = self.dirs(h).log(log);
        let who = h.speaker(lead);
        self.open_session(h, &Owner { session: SessionKey::Lead, attempt: 0 }, "lead", &spec, &log, &who).await
    }

    /// The opening of a conversation's main session, with `system` as its system layer where the
    /// agent takes it in the session's parameters (Claude Code). Every conversation reaches the
    /// `janus` server, with the tools its holder gives it: a chat has no board, since
    /// its one member has no collaborators to lead, but it publishes artifacts.
    pub(crate) fn conversation_opening<H: Holder + ?Sized>(
        &self,
        h: &H,
        lead: &Member,
        http: bool,
        channel: &InstructionChannel,
        system: &str,
    ) -> Opening {
        let board = if http { vec![self.mcp_server(h, &SessionKey::Lead, lead.kind)] } else { vec![] };
        self.opening(
            h,
            &SessionKey::Lead,
            lead,
            http,
            board,
            (*channel == InstructionChannel::System).then_some(system),
        )
    }

    /// After the first goal, the lead session is a regular conversation: wait for the person's
    /// next message (or `/goal`), answer the agent's requests on the way, and give up if it exits.
    /// The person may take it over meanwhile, with either button (there is no turn to interrupt):
    /// it is held for them as after a turn of theirs (`wait_for_person`).
    pub(crate) async fn wait_for_message<H: Conversant + ?Sized>(
        &self,
        h: &H,
        conn: &Arc<AcpConn>,
        rx: &mut mpsc::UnboundedReceiver<Incoming>,
        sid: &mut String,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
    ) -> Result<Option<Goes>> {
        h.hub().st.lock().unwrap().main.used_now();
        // A chat that has just opened or answered is the one used last: one beyond the limit closes.
        h.waiting();
        // It began one as the last turn ended.
        if self.in_own_turn(h) {
            return Ok(Some(Goes::Agent(None)));
        }
        let mut idle = Box::pin(tokio::time::sleep(self.cfg.idle_after));
        loop {
            tokio::select! {
                cmd = ctl.rx.recv() => match cmd {
                    None => return Err(Cancelled.into()),
                    Some(Steer::Goal(m)) => {
                        self.route_message(h, "lead", "", 0, &m.id, Delivery::Prompt);
                        return Ok(Some(Goes::Prompt(m.text)));
                    }
                    Some(Steer::Message(m)) => {
                        let m = ctl.owed_in(m);
                        self.route_message(h, "lead", "", 0, &m.id, Delivery::Prompt);
                        // A slash command goes alone; what was left meanwhile waits for words.
                        let notes = match janus_base::text::is_command(&m.text) {
                            true => String::new(),
                            false => self.take_notes(h, "lead", |n| n.goes_with(None)),
                        };
                        return Ok(Some(Goes::Prompt(m.text + &notes)));
                    }
                    Some(Steer::Control(c)) => self.apply_control(h, conn, sid, c, ctx).await,
                    Some(Steer::StopBackground(id)) => self.stop_background(h, conn, sid, &id, ctx).await,
                    Some(Steer::Waiting(w)) => {
                        if let Some(m) = self.take_waiting(h, ctl, ctx, w) {
                            self.route_message(h, "lead", "", 0, &m.id, Delivery::Prompt);
                            return Ok(Some(Goes::Prompt(m.text)));
                        }
                    }
                    Some(Steer::Retract(id)) => {
                        self.retract_between_turns(h, ctl, ctx, &id);
                        let mut session = PromptSession { conn, rx: &mut *rx, sid };
                        if let Some(new) = self.forget_taken_back(h, &mut session, ctl).await? {
                            *sid = new;
                        }
                    }
                    Some(Steer::Finish) => return Ok(None),
                    Some(Steer::Park(why)) if h.parkable() => {
                        h.park(why);
                        return Ok(None);
                    }
                    Some(Steer::TakeOver | Steer::Interrupt(_))
                        if let Some(resume) = h.resume_words()
                            && h.held_between_turns() =>
                    {
                        h.turn_starting();
                        self.take_over(h, ctl, ctx, false);
                        let session = PromptSession { conn, rx: &mut *rx, sid };
                        let next = self.wait_for_person(h, &session, ctl, ctx, HandingBack::Words(&resume)).await?;
                        if let Some(next) = next {
                            return Ok(Some(Goes::Prompt(next)));
                        }
                        ctl.next_turn(h);
                        if let Some(next) = self.left_queued(h, ctl, ctx) {
                            return Ok(Some(Goes::Prompt(next)));
                        }
                        h.let_go_between_turns();
                        h.off_turn();
                    }
                    // No turn to stop, but what it handed on or left running may go on without one.
                    Some(Steer::Interrupt(_)) => self.stop_what_goes_on(h, conn, sid, ctx).await?,
                    Some(Steer::Park(_) | Steer::TakeOver | Steer::HandBack | Steer::Redirect(_)) => {}
                },
                () = &mut idle => {
                    if h.closes_when_idle() && h.parkable() {
                        h.park(Parked::Idle);
                        return Ok(None);
                    }
                    idle.as_mut().reset(tokio::time::Instant::now() + self.cfg.idle_after);
                }
                () = crate::turn::until(self.background_due(h)) => self.look_at_background(h, ctx),
                msg = rx.recv() => match msg {
                    None | Some(Incoming::Closed) => return Err(anyhow!("Agent 进程已退出")),
                    Some(msg) => {
                        if let Incoming::Notification { method, params } = &msg {
                            // A subagent at work in the background goes on using tokens. What says so begins no turn,
                            // where it would count once more.
                            self.tokens_said(h, conn.kind, sid, (method, params), ctx);
                            if self.subagent_between_turns(h, ctx, conn, method, params) {
                                continue;
                            }
                        }
                        if self.between_turns(h, (conn, sid.as_str()), &msg, ctx) {
                            return Ok(Some(Goes::Agent(Some(msg))));
                        }
                        match msg {
                            Incoming::Request { id, method, .. } if is_user_request(&method) => {
                                conn.respond(id, cancelled_reply(&method)).await?;
                            }
                            Incoming::Request { id, .. } => {
                                conn.respond_error(id, "janus does not implement this client method").await?;
                            }
                            Incoming::Notification { params, .. } => self.said_between_turns(h, sid, &params, ctx),
                            Incoming::Closed => {}
                        }
                    }
                }
            }
        }
    }

    /// The person let go of the main session with what is there while messages waited for it: its
    /// next prompt when it still answers them (`Conversant::answers_queued`). Otherwise they start
    /// no turn, whose reply would stand for its last one: they go in with what it is told next.
    fn left_queued<H: Conversant + ?Sized>(&self, h: &H, ctl: &mut Control, ctx: &Ctx<'_>) -> Option<String> {
        if !ctl.has_queued() {
            return None;
        }
        if h.answers_queued() {
            let why = |n| zh!("你放开了会话，把排队的 {n} 条消息发给 {}", ctx.member);
            return Some(self.take_queued(h, ctl, ctx, why).into_text());
        }
        for m in std::mem::take(&mut ctl.queued) {
            self.leave_note(h, ctx.member, m);
        }
        None
    }

    /// What went into the system layer is invisible in the transcript: record each part, with its
    /// channel.
    pub fn record_system<H: Conversant + ?Sized>(
        &self,
        h: &H,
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
            SystemPart::Collaboration if let Some(label) = h.collaboration_label() => label,
            SystemPart::Collaboration if ctx.subtask.is_none() => "向负责人注入协作说明",
            SystemPart::Collaboration => "向协作者注入协作说明",
            SystemPart::History => "向 Agent 注入之前的对话",
            SystemPart::Instructions => "向 Agent 注入数字员工的指令",
        };
        self.emit(
            h,
            ev(EventKind::SessionPrompt, Actor::Janus, label)
                .to(Actor::of(ctx.member))
                .scope(ctx.subtask, ctx.attempt)
                .data(json!({ "channel": part.channel(), "via": via, "session": sid, "prompt": text })),
        );
    }

    /// 「关于你」 went into the system layer: recorded as the other parts are, with the commit of
    /// the person's page it was read at and how many items it holds.
    pub fn record_about_you<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctx: &Ctx<'_>,
        sid: &str,
        channel: &InstructionChannel,
        about: &AboutYou,
    ) {
        self.emit(
            h,
            ev(EventKind::SessionPrompt, Actor::Janus, "向 Agent 注入「关于你」")
                .to(Actor::of(ctx.member))
                .scope(ctx.subtask, ctx.attempt)
                .data(json!({
                    "channel": PromptChannel::AboutYou, "via": channel.as_str(), "session": sid, "prompt": about.text,
                    "commit": about.commit, "items": about.items, "leftOut": about.left_out,
                })),
        );
    }

    /// The Janus MCP server one session of an agent of `kind` reaches, with the tools it has (`Tools`).
    pub fn mcp_server<H: Holder + ?Sized>(&self, h: &H, seat: &SessionKey, kind: AgentKind) -> Value {
        self.session_server(h, seat, &kind.own_server(&h.hub().id), "")
    }

    /// The holder's main session as a conversation, until it closes: the lead's after its goal
    /// was delivered, a chat, a Loop's session, a consolidation. The agent goes back into its session
    /// (`reopen`) as long as it has it, with the system layer it already has, so it is
    /// told nothing again; otherwise a new session starts with what the holder tells it
    /// (`Conversant::system`, its history among it). The messages left while no session was open
    /// are its first turn; without any, it waits for one. When it ends or cannot open, the holder
    /// leaves memory and the next message opens it again.
    pub async fn hold_conversation<H: Conversant>(self: &Arc<Self>, h: &Arc<H>) -> Result<()> {
        let lead = h.hub().lead()?;
        let standing = standing_instructions(&lead, h.hub().lang);
        let channel = lead.kind.profile().instructions;
        let events = self.k.db.events(&h.hub().id, 0)?;
        let old_session = last_lead_session(&events);
        let (guide, history) = h.system(&events)?;
        let about = h.about_you();
        let about_text = about.as_ref().map(|a| a.text.as_str()).unwrap_or_default();
        let fresh = system_layer(&[&guide, about_text, &history, &standing]);
        // One whose agent cannot take its session to another folder starts a new one there.
        let loadable =
            old_session.as_deref().filter(|_| lead.kind.profile().loads_elsewhere || !moved_since_session(&events));
        let brought = loadable.map_or(Brought::Stayed, |sid| self.bring_session(&events, &lead, sid));
        let old = previous_system(&events, loadable.filter(|_| brought != Brought::Left), &standing);
        let owner = Owner { session: SessionKey::Lead, attempt: 0 };
        let opened = self
            .open_conversation(
                &**h,
                &lead,
                &channel,
                old.as_ref().map(|(s, k)| (*s, k.as_str())),
                &fresh,
                h.conversation_log(),
            )
            .await;
        let Conversation { conn, mut rx, mut ctl, session, loaded, lost, resources } = match opened {
            Ok(opened) => opened,
            Err(err) => {
                h.leave(false);
                return Err(err);
            }
        };
        let result = async {
            let (mut sid, applied, controls) = main_session_ready(&conn, &session, &lead, &resources).await?;
            let opened = h.opened_note(loaded, old_session.is_some());
            self.emit(
                &**h,
                status_ev("lead", MemberStatus::Thinking, opened, 0)
                    .also(json!({ "session": sid, "config": applied, "mode": "chat" })),
            );
            h.hub().st.lock().unwrap().main.opened(&sid);
            h.session_opened();
            let ctx = Ctx { member: "lead", subtask: None, attempt: None, goal: lead.kind.profile().goal.as_ref() };
            self.record_moved(&**h, &ctx, &lead, brought, loaded);
            // `record_moved` says it of one that changed Agents.
            if let Some(sid) = old_session.as_deref().filter(|_| !loaded && brought == Brought::Stayed) {
                // Not even tried: its agent takes none to another folder.
                let why = lost.unwrap_or(Lost::Moved);
                self.record_replaced(&**h, &ctx, &lead, &events, (sid, why, !history.is_empty()));
            }
            // A loaded session may not return its options. Keep the controls already in the
            // event log instead of replacing them with an empty list.
            if has_controls(&controls) {
                self.show(&**h, (EventKind::SessionControls, "会话选项".into(), controls), &ctx);
            } else if loaded {
                self.mode_on_record(&**h, &ctx, &events);
            }
            // A loaded session already has its system layer and got it again unchanged: nothing new
            // went in, so nothing new is recorded.
            if !loaded {
                if !guide.is_empty() {
                    self.record_system(&**h, &ctx, &sid, &channel, SystemPart::Collaboration, &guide);
                }
                if let Some(about) = &about {
                    self.record_about_you(&**h, &ctx, &sid, &channel, about);
                }
                if !history.is_empty() {
                    self.record_system(&**h, &ctx, &sid, &channel, SystemPart::History, &history);
                }
                self.record_system(&**h, &ctx, &sid, &channel, SystemPart::Instructions, &standing);
            } else {
                // Taken back while it was closed, or as it broke off.
                let mut session = PromptSession { conn: &conn, rx: &mut rx, sid: &sid };
                if let Some(new) = self.forget_taken_back(&**h, &mut session, &mut ctl).await? {
                    sid = new;
                }
            }
            // The message that opened it was left as a note; otherwise wait for one. A slash
            // command among the notes (a new goal) goes as a prompt of its own, the rest queue
            // after the first prompt as they would in a turn.
            let mut prompt = {
                let mut st = h.hub().st.lock().unwrap();
                let notes = if st.stopped_unread { None } else { st.notes.remove("lead") }.unwrap_or_default();
                // Under the lock they are taken with: whoever asks whether it is at work sees them
                // waiting, or it in the turn they begin.
                if !notes.is_empty() {
                    st.main.set_in_turn(true);
                }
                notes.into_iter().map(|n| n.msg).collect::<Vec<_>>()
            };
            let later = prompt.split_off(crate::messages::first_batch(&prompt));
            ctl.queued.extend(later);
            if prompt.is_empty() {
                h.waits_first();
                match self.wait_for_message(&**h, &conn, &mut rx, &mut sid, &mut ctl, &ctx).await? {
                    Some(Goes::Prompt(text)) => prompt.push(Msg { id: "chat-open".into(), text, from: Sender::User }),
                    Some(own) => {
                        let mut session = PromptSession { conn: &conn, rx: &mut rx, sid: &sid };
                        return self.converse(&**h, &mut session, &mut ctl, &ctx, own, None).await.map(drop);
                    }
                    None => return Ok(()),
                }
            } else {
                h.notes_taken(&prompt);
            }
            if let Some(changed) = h.changed_since(&events).filter(|_| loaded) {
                // A slash command goes alone, as typed: it waits for this to be said first.
                let commands = |m: &Msg| janus_base::text::is_command(&m.text);
                if prompt.first().is_some_and(commands) {
                    ctl.queued.splice(0..0, prompt.drain(..));
                }
                prompt.insert(0, Msg { id: "changed".into(), text: changed, from: Sender::Janus });
            }
            let next = prompt.iter().map(|m| m.text.as_str()).collect::<Vec<_>>().join("\n\n");
            let mut session = PromptSession { conn: &conn, rx: &mut rx, sid: &sid };
            self.converse(&**h, &mut session, &mut ctl, &ctx, Goes::Prompt(next), None).await.map(drop)
        }
        .await;
        self.end_main_session(&**h, &owner, &conn).await;
        self.retract_left(&**h, &mut ctl);
        h.leave(true);
        result
    }

    /// The turns of a holder's main session, from `prompt` (sent on `opening`, or on the channel its
    /// words make) until the session closes: the one loop of a goal's lead before and after its
    /// delivery, a chat, a Loop's session and a consolidation. After each turn: a new goal or the
    /// person's queued words go in next; a session the person holds waits for them; then the turn
    /// settles by what the run is doing (the goal met, a round after delivery, a chat's reply) and
    /// the session waits for the next message. Returns the last reply.
    pub async fn converse<H: Conversant + ?Sized>(
        &self,
        h: &H,
        session: &mut PromptSession<'_>,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
        mut next: Goes,
        mut opening: Option<PromptChannel>,
    ) -> Result<String> {
        // Another one from where the agent forgets what the person took back, if it goes on in another.
        let PromptSession { conn, rx, sid } = session;
        let mut sid = sid.to_string();
        loop {
            let (prompt, opens) = match &mut next {
                Goes::Prompt(prompt) => {
                    let channel = opening.take().unwrap_or_else(|| PromptChannel::of_lead_prompt(prompt));
                    (prompt.as_str(), TurnOpens::Prompt(channel, prompt))
                }
                Goes::Agent(first) => ("", TurnOpens::Agent(first.take())),
            };
            let mut session = PromptSession { conn, rx, sid: &sid };
            let (text, goal_turn) = self.main_turn(h, &mut session, ctl, ctx, opens).await?;
            if std::mem::take(&mut ctl.taken_back)
                && let Some(new) = self.forget_taken_back(h, &mut session, ctl).await?
            {
                sid = new;
            }
            let session = &mut PromptSession { conn, rx, sid: &sid };
            if h.turn_ended(prompt, &text)? == Next::Stop {
                return Ok(text);
            }
            // A new goal stopped the turn: it is the next prompt, the goal from now on.
            if !ctl.held_by_person()
                && let Some(g) = ctl.goal.take()
            {
                next = Goes::Prompt(self.take_goal(h, ctx, g));
                continue;
            }
            if !ctl.held_by_person() && ctl.has_queued() {
                // A slash command goes as typed, and the words handing the session back say it;
                // the person's words go as the holder puts them.
                next = Goes::Prompt(
                    match self.take_queued(h, ctl, ctx, |n| format!("这一轮结束，把 {n} 条消息发给负责人"))
                    {
                        Batch::Messages(words) => h.queued_messages(words),
                        batch => batch.into_text(),
                    },
                );
                continue;
            }
            // Interrupted: the person holds the session, and decides whether it goes on or the
            // turn's work stands as it is. A holder without takeover is never held.
            if ctl.held_by_person()
                && let Some(resume) = h.resume_words()
                && let Some(words) = self.wait_for_person(h, session, ctl, ctx, HandingBack::Words(&resume)).await?
            {
                next = Goes::Prompt(words);
                continue;
            }
            h.settled(&text, goal_turn);
            ctl.next_turn(h);
            if let Some(words) = self.left_queued(h, ctl, ctx) {
                next = Goes::Prompt(words);
                continue;
            }
            h.off_turn();
            match self.wait_for_message(h, conn, rx, &mut sid, ctl, ctx).await? {
                Some(goes) => next = goes,
                None => return Ok(text),
            }
        }
    }
}
