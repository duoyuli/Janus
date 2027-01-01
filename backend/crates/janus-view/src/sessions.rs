//! Each conversation of a run: which events it shows, whether its session is open, whose turn it
//! is, and what its composer offers. A subtask's conversation is its attempts; an agent's is
//! everything it did in the run; a chat's, a Loop's or a consolidation's one session is a
//! conversation that any message reopens.

use super::aside::{self, Command, Control, Pending, Retract, SectionNote, Step, Usage, Waiting};
use super::rest::LeadRest;
use super::turns::{self, EditedFile, Row};
use super::unfold;
use super::{RunState, SessionTurn, Words, text, turn_over};
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_base::text::{Clock, joined_zh};
use janus_base::tr;
use janus_model::dispatch::Stopper;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::run::event_data::LeadNext;
use janus_model::session::SessionKey;
use janus_model::session::compaction::{Compaction, CompactionState};
use janus_model::session::delivery::PromptChannel;
use janus_model::session::now::Now;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// The event kinds a conversation shows.
const SHOWN: &[EventKind] = &[
    EventKind::MemberThought,
    EventKind::MemberPlan,
    EventKind::SessionControls,
    EventKind::SessionControl,
    EventKind::SessionCommands,
    EventKind::SessionUsage,
    EventKind::AttemptStarted,
    EventKind::SessionPrompt,
    EventKind::ContextHandoff,
    EventKind::BoardPosted,
    EventKind::SubtaskConflict,
    EventKind::MemberMessage,
    EventKind::UserMessage,
    EventKind::MessageRouted,
    EventKind::MessageDelivered,
    EventKind::ToolCall,
    EventKind::ToolStarted,
    EventKind::ToolCompleted,
    // Work it handed to an agent of its own: one line, which its end changes.
    EventKind::SubagentSpawned,
    // A library skill the agent read: a line among its calls.
    EventKind::SkillUsed,
    EventKind::QuestionAsked,
    EventKind::QuestionAnswered,
    // A Loop's own question to the person; a goal run's are posts (`feed`).
    EventKind::QuestionEscalated,
    EventKind::ApprovalRequested,
    EventKind::ApprovalGranted,
    EventKind::ApprovalDenied,
    EventKind::InputRequested,
    EventKind::InputAnswered,
    EventKind::SessionTakenOver,
    EventKind::SessionHandedBack,
    EventKind::SessionInterrupted,
    EventKind::TurnStopped,
    EventKind::TurnBegan,
    // A command the agent had in the background, over; one that runs is over the composer (`background`).
    EventKind::BackgroundEnded,
    EventKind::SessionNotice,
    // A failed model request the agent tries again: beside the turn (`Quiet`), not a line of its own.
    EventKind::SessionRetrying,
    // The agent making room in its context: a line across the conversation, and beside the turn meanwhile.
    EventKind::SessionCompaction,
    // The member's session as it changed Agents: the same one, or a new one.
    EventKind::SessionMoved,
    // Its agent could not go back into its session: a new one, and why.
    EventKind::SessionReplaced,
    EventKind::ResultSubmitted,
    EventKind::AttemptFailed,
    EventKind::LeadEdited,
    EventKind::LeadRouted,
    // Digital employees a chat proposed: a card where it proposed them.
    EventKind::EmployeesProposed,
    // Work a chat dispatched: a card where it did.
    EventKind::WorkDispatched,
    // A page an agent published: a card where it published it.
    EventKind::ArtifactPublished,
];

/// Janus's own events that belong in the lead's conversation: the run it works on, where a chat
/// went on (in a project, with others brought in), its team changed, what it did after a delivery was stopped,
/// what it dispatched found on its branch, a Loop's wakes, what came back to it and who or what its
/// session goes on with, an Agent of the record out of quota until its members go on, and why it failed: a
/// chat is opened again just by looking at it, and then nothing else says why a turn has no reply.
const LEAD_MARKS: &[EventKind] = &[
    EventKind::RunCreated,
    EventKind::RunFailed,
    EventKind::RunRoundStopped,
    EventKind::RunInProject,
    EventKind::RunCrew,
    EventKind::RunCrewChanged,
    EventKind::WorkMerged,
    EventKind::LoopWoke,
    EventKind::LoopDispatchEnded,
    EventKind::LoopSlept,
    EventKind::LoopFailed,
    EventKind::LoopHandedOver,
    EventKind::LoopRetuned,
    EventKind::QuotaRanOut,
    EventKind::QuotaSettled,
];

/// Whether `e` belongs in the lead's conversation as Janus's own: `LEAD_MARKS`, why a turn of the lead's
/// after its delivery has no reply, and that someone else than the person stopped the run. How its goal broke off before that is on the run's list.
fn lead_mark(e: &Event, d: &Value) -> bool {
    LEAD_MARKS.contains(&e.kind())
        || broke_off_after_delivery(e, d)
        || e.kind() == EventKind::RunCancelled && Stopper::of(d).is_some()
}

/// Whether `e` says that a turn of the lead's after its delivery broke off (`LeadNext::Person`).
pub(super) fn broke_off_after_delivery(e: &Event, d: &Value) -> bool {
    e.kind() == EventKind::LeadFailed && LeadNext::of(d) == Some(LeadNext::Person)
}

/// The key of a subtask's conversation, `subtask:<id>`, and of a member's, `member:<id>`: subtask ids and
/// agent ids are separate names (a subtask may be called `lead`).
pub fn subtask_key(subtask: &str) -> String {
    format!("subtask:{subtask}")
}

pub fn member_key(member: &str) -> String {
    format!("member:{member}")
}

/// What the fold keeps for the conversations while the events go by.
#[derive(Clone, Debug, Default)]
pub(super) struct SessionFold {
    /// Each conversation's events, by key.
    events: BTreeMap<String, Vec<i64>>,
    /// Each agent's turn over its own events (the same rule as a subtask's session).
    turns: BTreeMap<String, SessionTurn>,
    /// The prompts that carried the person's own message (`followup`): a chat shows the message.
    followups: Vec<i64>,
}

/// Whether some conversation shows `e`: the events a conversation's rows are made of.
pub(super) fn in_conversation(e: &Event, d: &Value) -> bool {
    let kind = e.kind();
    SHOWN.contains(&kind) || (kind == EventKind::MemberStatus && turn_over(d)) || lead_mark(e, d)
}

impl SessionFold {
    /// The events conversation `key` shows, by seq.
    pub(super) fn events_of(&self, key: &str) -> Vec<i64> {
        self.events.get(key).cloned().unwrap_or_default()
    }

    pub(super) fn apply(&mut self, e: &Event, d: &Value) {
        let kind = e.kind();
        if kind == EventKind::SessionPrompt && PromptChannel::of(d) == Some(PromptChannel::Followup) {
            self.followups.push(e.seq);
        }
        let shown = SHOWN.contains(&kind) || (kind == EventKind::MemberStatus && turn_over(d));
        if shown {
            if let Some(subtask) = &e.subtask {
                self.events.entry(subtask_key(subtask)).or_default().push(e.seq);
            }
            // A conflict is recorded on the subtask whose edit found it; the other subtask shows it too.
            let other = text(&d["other"]);
            if kind == EventKind::SubtaskConflict && !other.is_empty() && e.subtask.as_deref() != Some(&other) {
                self.events.entry(subtask_key(&other)).or_default().push(e.seq);
            }
        }
        let mut actors: Vec<Actor> = vec![];
        if shown {
            // What a collaborator says to the lead (its progress, its question) is its own doing: the group has
            // it as a post under its name (`feed`), not as the lead's work.
            let to = e.to().filter(|_| !matches!(e.actor(), Actor::Member(_)));
            // An answer to a collaborator's question goes on in the collaborator's conversation, not in the
            // turn of the lead that gave it.
            let by = (kind != EventKind::QuestionAnswered || e.subtask.is_none()).then_some(e.actor());
            actors.extend([by, to].into_iter().flatten());
        }
        if lead_mark(e, d) {
            actors.push(Actor::Lead);
        }
        let mut members: Vec<&str> = actors.iter().filter_map(Actor::member).filter(|a| !a.is_empty()).collect();
        members.dedup();
        for a in members {
            self.events.entry(member_key(a)).or_default().push(e.seq);
            // A subtask the lead does itself has a session of its own beside the lead's (`RunState::lead_turn`).
            if Actor::of(a) == Actor::Lead && e.subtask.is_some() {
                continue;
            }
            let turn = self.turns.entry(a.to_string()).or_insert(SessionTurn::OPENED);
            *turn = turn.after(e, d);
        }
        // Its session opening shows no row, but starts it anew: where it stood before Janus stopped
        // is not where it stands now.
        if kind == EventKind::MemberStatus && !shown && e.subtask.is_none() && d["session"].is_string() {
            self.turns.insert(e.actor.clone(), SessionTurn::OPENED);
        }
        // Delivering ends the lead's turn, whatever its session's last status said; so does stopping it all.
        if matches!(kind, EventKind::RunDelivered | EventKind::RunRoundStopped) {
            self.turns.insert("lead".into(), SessionTurn { idle: true, ..SessionTurn::OPENED });
        }
        // Nobody holds a session Janus closed; opened again, it is taken over anew.
        if kind == EventKind::RunInterrupted
            && let Some(turn) = self.turns.get_mut("lead").filter(|t| t.person)
        {
            *turn = SessionTurn::OPENED;
        }
    }

    /// Its agent's turn after `e`, which no conversation shows.
    pub(super) fn follow(&mut self, e: &Event, d: &Value) {
        if let Some(turn) = self.turns.get_mut(&e.actor) {
            *turn = turn.after(e, d);
        }
    }

    /// Agent `a`'s turn over its own events, for the lead those outside any subtask; a session it never had is one that just opened.
    pub(super) fn turn(&self, a: &str) -> SessionTurn {
        self.turns.get(a).copied().unwrap_or(SessionTurn::OPENED)
    }
}

janus_base::wire_enum! {
    /// Whether the session's controls (`controls`) show under its composer, and whether they can
    /// be switched now.
    pub enum ControlsState {
        /// Not shown: a past position, or no session to switch them in.
        Hidden = "hidden",
        /// Shown, and switching one applies to the open session.
        Ready = "ready",
        /// A chat's session that is not open yet: shown with their last values, not switchable
        /// until it opens (opening the chat opens it).
        Opening = "opening",
    }
}

janus_base::wire_enum! {
    /// What a conversation's composer offers.
    pub enum Composer {
        /// A past position: nothing can be sent.
        Replay = "replay",
        /// The person holds the open session (`SessionView::idle` when it waits for them).
        Human = "human",
        /// The open session runs on its own; a message cuts in.
        Managed = "managed",
        /// The run stopped part-way; sending resumes it.
        Interrupted = "interrupted",
        /// A conversation: a plain message (reopening the session first when it is gone).
        Converse = "converse",
        /// No open session; a message waits for the agent's next one.
        Leave = "leave",
        Ended = "ended",
    }
}

/// How long a running turn sends nothing before its conversation says it is quiet: a long think
/// or a long piece of writing, not a hang. Far below the watchdog's `STALL_AFTER`, which tells the
/// lead (or the person) about a session that has stopped.
pub const QUIET_AFTER_MS: i64 = 20_000;

/// A running turn that has sent nothing for a while, for the conversation's header to say so:
/// counted from its newest event, shown from `QUIET_AFTER_MS` after it. Not while it waits on the
/// person (an approval, a form): that is not the agent's silence, as for the watchdog.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quiet {
    /// When its newest event came: the client counts the quiet from it.
    pub since: i64,
    /// When the header starts to say so.
    pub from: i64,
    pub text: String,
    /// What the quiet likely is, or which try it is and the whole reason, on hover.
    pub help: String,
}

impl Quiet {
    /// The agent tries a failed model request again, as `e` (`session.retrying`) says: at once, and
    /// with the reason, since nothing new comes for a reason of its own.
    fn retrying(e: &Event, l: Lang) -> Quiet {
        let d = super::data(e);
        let (step, reason, name) = (text(&d["step"]), text(&d["reason"]), text(&d["agentName"]));
        let who = janus_base::problem::agent::Who { name: &name, agent: None };
        let why = janus_base::problem::agent::failed(&reason, who, l)
            .map_or_else(|| janus_base::text::clip(&reason, 120), |p| p.title);
        Quiet {
            since: e.ts,
            from: e.ts,
            text: tr!(l, "正在重试：{why}", "Trying again: {why}"),
            help: if step == reason { reason } else { format!("{step}\n{reason}") },
        }
    }

    /// The agent makes room in its context, since `e` (`session.compaction`): at once, as it does nothing
    /// else meanwhile.
    fn compacting(e: &Event, l: Lang) -> Quiet {
        Quiet {
            since: e.ts,
            from: e.ts,
            text: Compaction::new(CompactionState::InProgress).text(l),
            help: l
                .pick(
                    "Agent 在把前面的对话缩成摘要，给后面腾出地方，完成后接着做",
                    "The Agent is summing up the conversation so far to make room, and goes on once it is done",
                )
                .into(),
        }
    }

    fn of(last: Option<i64>, l: Lang) -> Option<Quiet> {
        let since = last?;
        Some(Quiet {
            since,
            from: since + QUIET_AFTER_MS,
            text: l.pick("没有新输出", "No new output").into(),
            help: l
                .pick(
                    "Agent 在深度思考或写大段内容，暂时没有新输出",
                    "The Agent is thinking hard or writing at length; no new output yet",
                )
                .into(),
        })
    }
}

/// One conversation of the run.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    /// The events it shows, by seq.
    pub events: Vec<i64>,
    /// Its session is open now.
    pub open: bool,
    /// The person holds it (took over, or interrupted it).
    pub human: bool,
    /// Its turn has ended and it waits for a message.
    pub idle: bool,
    /// A conversation: the lead's after its goal is done, or a chat's.
    pub converse: bool,
    /// A chat's, a Loop's or a consolidation's one session: sending reopens it whenever it is gone.
    pub chat: bool,
    pub composer: Composer,
    /// Its newest turn runs: the session works on its own or on the person's message.
    pub busy: bool,
    /// The line under the conversation that the agent is at it, with its thinking as it comes: at
    /// the detail level while its turn runs. The summary says so on the turn's own line.
    pub working: bool,
    /// While its turn runs and nothing waits on the person: since when it has sent nothing
    /// (`Quiet`); `None` otherwise.
    pub quiet: Option<Quiet>,
    /// The agent's latest plan, the controls it offers, its slash commands and this session's
    /// usage (`aside`).
    pub plan: Vec<Step>,
    /// Whether anything of the plan is left to do: it shows over the composer only then.
    pub plan_left: bool,
    pub controls: Vec<Control>,
    pub controls_state: ControlsState,
    pub commands: Vec<Command>,
    pub usage: Option<Usage>,
    /// A subtask's latest attempt's Git facts in one line.
    pub git: Option<String>,
    /// What each section's opening event says about its session, by seq.
    pub notes: BTreeMap<i64, SectionNote>,
    /// What the composer shows and offers: its state, its buttons and its placeholder.
    pub mode: Mode,
    /// What its agent runs in the background now, over the composer; `None` while nothing does.
    pub background: Option<super::background::Running>,
    /// Messages on their way to it, and its requests waiting on the person.
    pub pending: Vec<Pending>,
    pub requests: Vec<Waiting>,
    /// The person's message Esc in the composer takes back (`aside::retractable`), while the
    /// composer takes a message; `None` when there is none.
    pub retract: Option<Retract>,
    /// When each reply was said, by its row's id (`waiting::reply_times`).
    pub said_at: BTreeMap<i64, String>,
    /// The conversation in turns (`turns`).
    pub rows: Vec<Row>,
    /// In a chat, which has no diff of its own: the files its turns changed (`turns::edited_files`).
    pub edited: Vec<EditedFile>,
}

/// What the conversations are drawn from besides the run's state: the events they show, by seq,
/// each change's line counts, the language and the display level.
pub(super) struct Drawn<'a> {
    pub events: &'a HashMap<i64, Event>,
    pub counts: &'a dyn Fn(i64, usize) -> (usize, usize),
    /// What was asked, and what came of it.
    pub asked: &'a super::asked::AskedFold,
    /// The seqs of the posts that bring the lead news (`Post::is_news`), oldest first.
    pub news: &'a [i64],
    pub lang: Lang,
    pub detail: bool,
    /// `Words::reports`.
    pub reports: bool,
    /// What a member of the record is called (`Words::name`).
    pub member: &'a dyn Fn(&str) -> String,
    /// Whose a message is that waits to go in (`SentBy::of`).
    pub words: &'a Words,
    pub clock: &'a Clock,
    /// `Words::loop_stopped`.
    pub stopped: Option<&'a str>,
    /// The one session laid out in full (`Layout::session`); the others keep their state only.
    pub only: Option<&'a str>,
}

/// What each session's facts come to, before the composer is chosen.
struct Facts {
    open: bool,
    human: bool,
    idle: bool,
    resume: bool,
    /// The person had the run paused when Janus stopped (`RunInfo::stopped_paused`).
    paused: bool,
    leave: bool,
    converse: bool,
    chat: bool,
    /// The lead of a goal run at work, out of its turn: what it waits for.
    rest: Option<LeadRest>,
    /// The event that says it tries a failed model request again (`SessionTurn::retrying`).
    retrying: Option<i64>,
    /// The event that says it makes room in its context (`SessionTurn::compacting`).
    compacting: Option<i64>,
    /// Its turn ended on a question of its own (`SessionTurn::asking`).
    asking: bool,
}

impl Facts {
    /// A chat's controls are always there, as the person left them, greyed until its session
    /// opens; any other session's show while it is live and open or taking messages.
    fn controls(&self, live: bool, replaying: bool, chat: bool) -> ControlsState {
        if replaying {
            ControlsState::Hidden
        } else if chat {
            if self.open { ControlsState::Ready } else { ControlsState::Opening }
        } else if live && (self.open || self.converse) {
            ControlsState::Ready
        } else {
            ControlsState::Hidden
        }
    }

    fn composer(&self, live: bool, replaying: bool) -> Composer {
        if replaying {
            Composer::Replay
        } else if self.open && live && self.converse && self.idle && !self.human {
            // A conversation's open session that waits for the person takes a plain message.
            Composer::Converse
        } else if self.open && live {
            if self.human { Composer::Human } else { Composer::Managed }
        } else if self.resume {
            Composer::Interrupted
        } else if self.converse {
            Composer::Converse
        } else if self.leave && live {
            Composer::Leave
        } else {
            Composer::Ended
        }
    }
}

/// Every conversation of the run: each subtask's, each agent's (the lead's is the run's one session
/// in a chat, a Loop or a consolidation). `live`: the run is in the service's memory.
pub(super) fn sessions(st: &RunState, live: bool, replaying: bool, drawn: &Drawn<'_>) -> BTreeMap<String, SessionView> {
    let status = st.run.status;
    let l = drawn.lang;
    let mut conflicts: Vec<&Event> = drawn.events.values().filter(|e| e.kind() == EventKind::SubtaskConflict).collect();
    conflicts.sort_by_key(|e| e.seq);
    let seqs = |key: &str| st.sessions.events.get(key).cloned().unwrap_or_default();
    let mut out = BTreeMap::new();
    let mut put = |key: String, events: Vec<i64>, f: Facts, subtask: Option<&str>, member: Option<&str>| {
        let composer = f.composer(live, replaying);
        // A stopped chat has no session to come back to.
        let chat = f.chat && st.run.kind == RecordKind::Solo(SoloKind::Chat) && status != Some(RecordStatus::Cancelled);
        let controls_state = f.controls(live, replaying, chat);
        let of = |n: &&Now| match (subtask, member) {
            (Some(t), _) => n.session == SessionKey::subtask(t),
            (None, member) => member == Some(n.member.as_str()),
        };
        let context = drawn.words.now.iter().filter(of).filter_map(|n| n.context).max_by_key(|c| c.at);
        let last = events.iter().max().and_then(|s| drawn.events.get(s)).map(|e| e.ts);
        let last = last.map(|ts| ts.max(context.map_or(0, |c| c.at)));
        // Not on the client's screen: its state, not its rows nor what sits beside them.
        let events = if drawn.only.is_some_and(|k| k != key) { vec![] } else { events };
        let evs: Vec<&Event> = events.iter().filter_map(|s| drawn.events.get(s)).collect();
        let busy = f.open && live && !f.idle && !f.asking && !replaying;
        let shown = turns::shown(&evs, st, &conflicts);
        let with = subtask.and_then(|t| st.subtask(t)).map(|t| t.member.as_str()).or(member).unwrap_or("lead");
        let begun = unfold::Begun::of(&evs);
        let options = turns::Options {
            unfolds: !drawn.detail && st.run.kind == RecordKind::Solo(SoloKind::Chat),
            begun: &begun,
            detail: drawn.detail,
            busy,
            replaying,
            workdir: &st.run.workdir,
            lang: l,
            counts: drawn.counts,
            st,
            words: drawn.words,
            asked: drawn.asked,
            news: drawn.news,
            whose: with,
        };
        let notes = evs.iter().filter_map(|e| aside::section_note(e, l).map(|n| (e.seq, n))).collect();
        // One that is not open yet has not said that it does not.
        let steers = drawn.words.now.iter().filter(of).all(|n| n.steers);
        let background = st.background.running(member.filter(|_| f.open), l);
        let mut mode = mode(&f, composer, live, steers, st.run.kind, drawn);
        if f.chat && f.open && live && composer == Composer::Converse && st.subagents.any_at_work(&evs, drawn.words) {
            super::subagents::still_at_work(&mut mode, background.is_some(), l);
        }
        if drawn.reports && mode.enabled {
            let name = &(drawn.member)(with);
            mode.placeholder = match l {
                Lang::Zh => joined_zh(&["直接和", name, "说，说了就由你接手"]),
                Lang::En => format!("Talk to {name} directly; from then on it is yours"),
            };
        }
        let retract = if mode.enabled { aside::retractable(st, subtask, member).map(Retract::of) } else { None };
        let place = (!replaying).then_some(super::waiting::Place { open: f.open && live, writes: mode.enabled });
        let rows = turns::rows(&shown, &options);
        let requests = aside::requests(&evs, st, &rows);
        let plan = aside::plan(&evs);
        let retrying = f.retrying.and_then(|s| drawn.events.get(&s));
        let compacting = f.compacting.and_then(|s| drawn.events.get(&s));
        let quiet = match (retrying, compacting) {
            _ if !busy || !requests.is_empty() => None,
            (Some(e), _) => Some(Quiet::retrying(e, l)),
            (None, Some(e)) => Some(Quiet::compacting(e, l)),
            // It waits for those it handed work to, each of whose lines says what it does.
            (None, None) if st.subagents.any_at_work(&evs, drawn.words) => None,
            (None, None) => Quiet::of(last, l),
        };
        out.insert(
            key,
            SessionView {
                open: f.open,
                human: f.human,
                idle: f.idle,
                converse: f.converse,
                chat: f.chat,
                composer,
                busy,
                working: busy && drawn.detail,
                quiet,
                plan_left: plan.iter().any(|s| !s.over),
                plan,
                controls: aside::controls(&evs, f.chat && st.run.kind == RecordKind::Solo(SoloKind::Chat), l),
                controls_state,
                commands: aside::commands(&evs),
                usage: aside::usage(&evs, context, l),
                git: subtask.and_then(|t| aside::subtask_git(&evs, t, l)),
                notes,
                mode,
                background,
                pending: aside::pending(st, subtask, member, place, drawn.words),
                requests,
                retract,
                said_at: super::waiting::reply_times(&rows, drawn.events, drawn.clock, l),
                edited: if f.chat { turns::edited_files(&rows) } else { vec![] },
                rows,
                events,
            },
        );
    };
    for t in &st.subtasks {
        let key = subtask_key(&t.id);
        put(key.clone(), seqs(&key), subtask_facts(st, t), Some(&t.id), None);
    }
    for a in members(st) {
        let key = member_key(a);
        let mut events = seqs(&key);
        if Actor::of(a) == Actor::Lead && st.run.kind.solo().is_some() {
            // What the person wrote is the prompt itself: it shows once, as their message.
            events.retain(|s| !st.sessions.followups.contains(s));
        }
        put(key, events, member_facts(st, a, live), None, Some(a));
    }
    out
}

/// The agents with a conversation: those with events, and the lead always.
fn members(st: &RunState) -> Vec<&str> {
    let mut members: Vec<&str> = st.members.keys().map(String::as_str).collect();
    if !members.contains(&"lead") {
        members.push("lead");
    }
    members
}

/// Janus stopped with the run paused by the person: it waits for them to go on, as they left it.
fn paused(st: &RunState) -> bool {
    st.run.status == Some(RecordStatus::Interrupted) && st.run.stopped_paused
}

/// A subtask's session: open while an attempt runs.
fn subtask_facts(st: &RunState, t: &super::SubtaskView) -> Facts {
    let turn = t.session;
    Facts {
        open: turn.is_some(),
        human: turn.is_some_and(|s| s.person),
        idle: turn.is_some_and(|s| s.idle),
        resume: matches!(st.run.status, Some(RecordStatus::Interrupted | RecordStatus::Failed)),
        paused: paused(st),
        leave: false,
        converse: false,
        chat: false,
        rest: None,
        retrying: turn.and_then(|s| s.retrying),
        compacting: turn.and_then(|s| s.compacting),
        asking: turn.is_some_and(|s| s.asking),
    }
}

/// Agent `a`'s session: a chat's (a Loop's, a consolidation's) one session, or an agent's in a
/// goal, open while one of its subtasks runs (the lead's while the run works).
fn member_facts(st: &RunState, a: &str, live: bool) -> Facts {
    let status = st.run.status;
    let working = matches!(status, Some(RecordStatus::Starting | RecordStatus::Running));
    let lead = Actor::of(a) == Actor::Lead;
    let turn = if lead { st.lead_turn() } else { st.sessions.turn(a) };
    if lead && st.run.kind.solo().is_some() {
        Facts {
            open: live && working,
            // While its session is still starting a message waits for it, sent the plain way.
            idle: turn.idle || status == Some(RecordStatus::Starting),
            // A chat has no takeover: stopping a turn leaves it waiting for the next message.
            human: false,
            resume: false,
            paused: false,
            leave: false,
            // A stopped one does not go on: nothing reopens it, in memory or not.
            converse: status != Some(RecordStatus::Cancelled),
            chat: true,
            rest: None,
            retrying: turn.retrying,
            compacting: turn.compacting,
            asking: turn.asking,
        }
    } else {
        let done = st.run.is_done();
        // Nobody who left the team gets a message.
        let gone = st.left.contains(a);
        Facts {
            open: st.subtasks.iter().any(|t| t.member == a && t.session.is_some()) || (lead && working),
            human: turn.person,
            idle: turn.idle,
            resume: !gone && matches!(status, Some(RecordStatus::Interrupted | RecordStatus::Failed)),
            paused: paused(st),
            leave: !(gone || done || status == Some(RecordStatus::Cancelled)),
            converse: lead && done,
            chat: false,
            rest: if lead { st.lead_rest() } else { None },
            retrying: turn.retrying,
            compacting: turn.compacting,
            asking: turn.asking,
        }
    }
}

/// Whose conversation a key is: the member it talks to (a subtask's, the one it is assigned to), and
/// the subtask, when it is a subtask's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Whose {
    pub member: String,
    pub subtask: Option<String>,
}

impl Whose {
    /// Whether `e` happened in this conversation's own session: the subtask's, or the agent's own
    /// outside any subtask.
    pub fn holds(&self, e: &Event) -> bool {
        match &self.subtask {
            Some(subtask) => e.subtask.as_deref() == Some(subtask),
            None => e.subtask.is_none() && e.actor == self.member,
        }
    }
}

/// Whose conversation `key` is; none for a conversation the run does not have.
pub(super) fn whose(st: &RunState, key: &str) -> Option<Whose> {
    if let Some(t) = st.subtasks.iter().find(|t| subtask_key(&t.id) == key) {
        return Some(Whose { member: t.member.clone(), subtask: Some(t.id.clone()) });
    }
    let a = members(st).into_iter().find(|a| member_key(a) == key)?;
    Some(Whose { member: a.to_string(), subtask: None })
}

/// Whose conversation `key` is (`whose`), and whether that session is open now (`live`: the run
/// is in the service's memory).
pub(super) fn talks_to(st: &RunState, key: &str, live: bool) -> Option<(Whose, bool)> {
    let w = whose(st, key)?;
    let open = match &w.subtask {
        Some(subtask) => st.subtasks.iter().find(|t| &t.id == subtask).is_some_and(|t| subtask_facts(st, t).open),
        None => member_facts(st, &w.member, live).open,
    };
    Some((w, live && open))
}

janus_base::wire_enum! {
    /// What a composer button does to its session: send the draft, or one of the session actions.
    pub enum Act {
        Message = "message",
        Interrupt = "interrupt",
        TakeOver = "takeOver",
        HandBack = "handBack",
        Finish = "finish",
        ResumeRun = "resumeRun",
    }
}

/// A composer button.
#[derive(Clone, Debug, Serialize)]
pub struct Button {
    pub act: Act,
    pub label: String,
    /// Sends the draft: the main button, off while the draft is empty.
    pub primary: bool,
    /// Stops the turn.
    pub danger: bool,
}

/// What a conversation's composer shows: the session's state in a pill, its buttons, its
/// placeholder, and whether it takes a message.
#[derive(Clone, Debug, Serialize)]
pub struct Mode {
    pub state: String,
    pub tone: Tone,
    pub buttons: Vec<Button>,
    pub placeholder: String,
    pub enabled: bool,
}

/// The composer of a session with facts `f`, whose composer is `c`; its agent `steers`: what it is told joins the
/// running turn.
fn mode(f: &Facts, c: Composer, live: bool, steers: bool, kind: RecordKind, drawn: &Drawn<'_>) -> Mode {
    let (name, l) = ((drawn.member)("lead"), drawn.lang);
    let b = |act, zh: &str, en: &str, primary: bool, danger: bool| Button {
        act,
        label: l.pick(zh, en).into(),
        primary,
        danger,
    };
    let send = |zh: &str, en: &str| b(Act::Message, zh, en, true, false);
    let add = || if steers { send("插话", "Steer") } else { send("排队", "Queue") };
    let agent = || l.pick("发消息给 Agent", "Message the Agent").to_string();
    let m = |state: &str, tone, buttons, placeholder: String, enabled| Mode {
        state: state.into(),
        tone,
        buttons,
        placeholder,
        enabled,
    };
    let here = f.open && live;
    // A consolidation is one turn: once it ends there is nothing to send it.
    if kind == RecordKind::Solo(SoloKind::Consolidation) && !here && c != Composer::Replay {
        let ph = l.pick(
            "整理只有一轮；要再整理，在项目页点「现在整理」",
            "A consolidation is one turn; to consolidate again, click Consolidate Now on the project page",
        );
        return m(l.pick("整理结束", "Consolidation finished"), Tone::Gray, vec![], ph.into(), false);
    }
    // Nothing said to anyone in it would bring the run back.
    if !live
        && !matches!(c, Composer::Replay | Composer::Ended)
        && let Some(off) = drawn.words.cannot_lead(kind)
    {
        return m(l.pick("不能接着做", "Can't go on"), Tone::Gray, vec![], off.briefly(l), false);
    }
    match c {
        Composer::Replay => m(
            l.pick("回放中", "Replaying"),
            Tone::Gray,
            vec![],
            l.pick("回放中只能看，回到实时再发消息", "Replay is read-only. Go live to send messages.").into(),
            false,
        ),
        Composer::Human if f.idle => m(
            l.pick("人工接管 · 等你回话", "Manual control · Waiting for you"),
            Tone::Amber,
            vec![
                b(Act::Finish, "以当前结果完成", "Finish with Current Result", false, false),
                b(Act::HandBack, "交还托管", "Hand Back", false, false),
                send("发送", "Send"),
            ],
            agent(),
            true,
        ),
        Composer::Human => m(
            l.pick("人工接管 · 正在处理", "Manual control · Working"),
            Tone::Blue,
            vec![
                b(Act::Interrupt, "打断这一轮", "Interrupt Turn", false, true),
                b(Act::HandBack, "交还托管", "Hand Back", false, false),
                send("发送", "Send"),
            ],
            agent(),
            true,
        ),
        // A chat at work: a model may think for minutes before it writes anything; it can only
        // be stopped or added to.
        Composer::Managed if f.chat => m(
            l.pick("正在处理", "Working"),
            Tone::Blue,
            vec![b(Act::Interrupt, "停止这一轮", "Stop This Turn", false, true), add()],
            if steers {
                l.pick("补充或更正，会插入正在进行的这一轮", "Add or correct something; it joins the turn in progress")
            } else {
                l.pick("补充或更正，这一轮结束后发送", "Add or correct something; it is sent after this turn")
            }
            .into(),
            true,
        ),
        Composer::Managed => m(
            match &f.rest {
                Some(LeadRest::Collaborators(_)) => {
                    l.pick("托管中 · 在等协作者", "Autopilot · Waiting for collaborators")
                }
                Some(LeadRest::Paused(_)) => l.pick("托管中 · 任务已暂停", "Autopilot · The run is paused"),
                Some(LeadRest::Report) => l.pick("托管中 · 正在准备交付", "Autopilot · Preparing the delivery"),
                Some(LeadRest::Person(_)) => l.pick("等你继续", "Waiting for you to resume"),
                None => l.pick("托管中 · Agent 自主推进", "Autopilot · Agent driving"),
            },
            if matches!(f.rest, Some(LeadRest::Person(_))) { Tone::Amber } else { Tone::Blue },
            // Out of its turn there is nothing to interrupt: taking it over is all there is to it.
            match f.rest {
                Some(_) => vec![b(Act::TakeOver, "接管", "Take Over", false, false), send("发送", "Send")],
                None => vec![
                    b(Act::Interrupt, "打断并接管", "Stop & Take Over", false, true),
                    b(Act::TakeOver, "接管", "Take Over", false, false),
                    add(),
                ],
            },
            agent(),
            true,
        ),
        Composer::Interrupted => m(
            if f.paused { l.pick("已暂停", "Paused") } else { l.pick("已中断", "Interrupted") },
            Tone::Gray,
            vec![
                b(Act::ResumeRun, "从中断处继续", "Resume Interrupted Run", false, false),
                send("发送并继续", "Send and Resume"),
            ],
            l.pick(
                "补充信息或直接写「继续」，发送后从中断处继续",
                "Add details or just say “continue” to pick up where it stopped",
            )
            .into(),
            true,
        ),
        // A chat waits for the next message; one whose session is gone reopens with it.
        Composer::Converse if f.chat => {
            let state = match (kind == RecordKind::Solo(SoloKind::Loop), here) {
                (true, _) if let Some(why) = drawn.stopped => why,
                (true, true) => l.pick("摸鱼中，等下次开工或你的消息", "Waiting for its next wake, or your message"),
                (true, false) => l.pick("会话已结束，下次开工时再接上", "Session ended · picks up at the next wake"),
                (false, true) => l.pick("等你回话", "Waiting for You"),
                (false, false) => l.pick("会话已结束", "Session Ended"),
            };
            let ph = if here {
                tr!(l, "发消息给 {name}", "Message {name}")
            } else {
                tr!(l, "发送后重新打开和 {name} 的会话", "Sending reopens the session with {name}")
            };
            m(state, Tone::Gray, vec![send("发送", "Send")], ph, true)
        }
        // The first goal is done; the same session now takes ordinary prompts, and a slash
        // command starts a new goal. A run no longer held reopens its session with the message.
        Composer::Converse => m(
            l.pick("可以继续对话", "Conversation can continue"),
            Tone::Gray,
            vec![send("发送", "Send")],
            if live {
                l.pick("接下来做什么？也可以用 /goal 换个目标", "What's next? Or use /goal to set a new goal")
            } else {
                l.pick("写下接下来做什么，发送后恢复负责人会话", "Say what’s next to reopen the lead’s session")
            }
            .into(),
            true,
        ),
        Composer::Leave => m(
            l.pick("当前没有会话", "No Active Session"),
            Tone::Gray,
            vec![send("留言", "Leave Message")],
            l.pick("留言 · 下次会话带给它", "Note · Delivered at its next session").into(),
            true,
        ),
        Composer::Ended => m(
            l.pick("会话已结束", "Session Ended"),
            Tone::Gray,
            vec![],
            if live { l.pick("会话已结束", "Session Ended") } else { l.pick("只读查看", "Read-only") }.into(),
            false,
        ),
    }
}
