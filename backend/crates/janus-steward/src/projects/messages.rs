//! What a run the steward dispatched does that the person hears of: a question passed to
//! them, an approval or a form waiting, a delivery, a failure, a stop, a lead with no sign of work,
//! a long wait on the queue or for an agent seat, Janus pausing the run, an Agent out of quota; what
//! a chat it started asks, what it said when a turn ended, and why one broke off, until the
//! person takes the chat over; what waits on the person in the work such a chat dispatched; and
//! the same of the other goal runs of every project but their deliveries and stops, and a Loop's
//! session waiting long for an agent seat. Janus writes each into the
//! steward's conversation from the events, in words of its own, without the model; a run asked
//! for from a chat channel, and the other runs while one is connected, have them sent to the person too
//! (`channels::send`). Each event is noted once, and numbered, so the person can answer a
//! question, an approval or a form by its number, in their own words (`send`). What went by
//! unseen (Janus was down, or the listener fell behind) is found again in the logs and written in
//! one message (「期间有 N 件事」).

use crate::Steward;
use crate::store::activity::PassedTo;
use crate::store::channels::{ChannelKind, Delivery, Sent};
use crate::store::projects::StewardProjectsDb;
use crate::store::projects::{Dispatch, DispatchTarget, TeamMessage, TeamMessageKind};
use crate::store::troubles::TroublesDb;
use crate::store::{Message, MessageKind, Via};
use anyhow::Result;
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::problem::Owner;
use janus_base::problem::agent::{Who, failed, out_of_quota, signed_out};
use janus_base::text::{capitalized, clip, one_line, unmarked};
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_model::dispatch::{StoppedBy, Stopper};
use janus_model::json::text;
use janus_model::json::texts;
use janus_model::pending::PendingFact;
use janus_model::pending::PendingKind;
use janus_model::record::events::EventKind;
use janus_model::record::goal_title;
use janus_model::record::log::Event;
use janus_model::record::quota::{self, RanOut};
use janus_model::record::status::RecordFailure;
use janus_model::record::{Actor, RecordKind, SoloKind};
use janus_model::run::event_data::LeadNext;
use janus_model::session::delivery::PromptChannel;
use janus_model::session::first_asked::{FirstAsked, Returned};
use janus_model::session::status::StatusNote;
use janus_model::worktrees::TurnGit;
use janus_session::history::{TURNS, left_in_a_turn};
use janus_session::messages::goes_on_with;
use janus_session::row_title;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::broadcast::error::RecvError;

/// The events of a run a team message may be written for (`message_kind` says which of them
/// are), looked over again in every run's log when they went by unseen.
const RUN_KINDS: &[EventKind] = &[
    EventKind::QuestionEscalated,
    EventKind::QuestionReturned,
    EventKind::ApprovalRequested,
    EventKind::InputRequested,
    EventKind::RunDelivered,
    EventKind::RunFailed,
    EventKind::LeadFailed,
    EventKind::RunCancelled,
    EventKind::LeadStalled,
    EventKind::RunQueueWaited,
    EventKind::MemberSeatWaited,
    EventKind::RunPaused,
    EventKind::QuotaRanOut,
];
/// Of a chat the steward started, a turn ending or a restart: looked over again only in those
/// chats' logs, as every session writes many.
const CHAT_KINDS: &[EventKind] = &[EventKind::MemberStatus, EventKind::RunInterrupted];

/// How far back the runs are looked over again when events went by unseen.
const CATCH_UP_DAYS: i64 = 7;
/// How often the listener notes how far it has read, while it has nothing waiting.
const READ_TO_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
/// How far before where it had read the runs are looked over again, on starting and when the
/// listener fell behind: an event is stamped before it is written and sent, so one stamped just
/// before it noted that may not have reached it yet.
const READ_TO_MARGIN: i64 = 5 * 1000;

/// Whose run an event noted in the conversation is of.
pub(super) enum Noted {
    /// A run the steward dispatched to a project still there, or a chat it started there or in
    /// none: all it does that the person hears of.
    Dispatched(Box<Dispatch>),
    /// Work a chat it started dispatched: what the person has to do about it. How it goes, that chat
    /// hears and says itself.
    Below(Box<Dispatch>),
    /// Any other goal run, or a Loop's session, for what `other_writes` names. Its project's
    /// name, and whether it is still there: the steward answers nothing for one removed.
    Other { project: String, there: bool },
}

/// Whether a message of `kind` is written for a record of `record` the steward did not dispatch:
/// of a goal run, what it asks, its failure and what holds it up; of a Loop's session, only a long
/// wait for an agent seat. A consolidation runs in the background with nobody waiting on it.
fn other_writes(record: RecordKind, kind: TeamMessageKind) -> bool {
    use TeamMessageKind::*;
    match record {
        RecordKind::Goal => {
            matches!(kind, Question | Approval | Input | Failed | Quiet | Queued | SeatWait | Paused | OutOfQuota)
        }
        RecordKind::Solo(SoloKind::Loop) => kind == SeatWait,
        RecordKind::Solo(_) => false,
    }
}

/// A team message written out, before it is kept: on its own, or with others caught up at once.
struct Note {
    /// Its first line: whom it is of, what it is with its number, the run.
    head: String,
    body: String,
    /// Its message id is filled in as it is kept.
    team: TeamMessage,
    /// The channel it goes to besides the app, if any.
    push: Option<ChannelKind>,
}

/// The head of several team messages caught up at once, in one message.
fn meanwhile(n: usize, l: Lang) -> String {
    tr!(l, "期间有 {n} 件事：", "{n} things came up meanwhile:")
}

/// What holds a run up that the person is told of, and the open item it is while it lasts.
fn holdup(kind: TeamMessageKind) -> Option<PendingKind> {
    match kind {
        TeamMessageKind::Quiet => Some(PendingKind::LeadStall),
        TeamMessageKind::Queued => Some(PendingKind::QueueWait),
        TeamMessageKind::SeatWait => Some(PendingKind::SeatWait),
        TeamMessageKind::Paused => Some(PendingKind::RunPaused),
        TeamMessageKind::OutOfQuota => Some(PendingKind::Quota),
        _ => None,
    }
}

/// Whether open item `o` is what holdup `kind` told of: the wait `key` for quota, however many turns ran into it, or
/// what event `seq` began.
fn holds_up(o: &PendingFact, kind: TeamMessageKind, seq: i64, key: Option<&str>) -> bool {
    let same = match kind {
        TeamMessageKind::OutOfQuota => Some(o.decision.as_str()) == key,
        _ => o.seq == Some(seq),
    };
    same && Some(o.kind) == holdup(kind)
}

/// The wait that event `e` in the `log` of a team, a turn of its lead's out of quota (`lead.failed`), ran into
/// again after the delivery. None for the turn that began it, which the wait itself tells of, and before a
/// delivery, when the goal waits and nobody asked for a turn.
fn ran_out_again(log: &[Event], e: &Event) -> Option<String> {
    let before = &log[..log.partition_point(|b| b.seq < e.seq)];
    if !before.iter().any(|b| b.kind() == EventKind::RunDelivered) {
        return None;
    }
    let of_lead = |w: &RanOut| w.members.iter().any(|m| m == "lead");
    let wait = quota::open(before).into_iter().rfind(of_lead)?;
    let turn = |b: &&Event| match b.kind() {
        EventKind::SessionPrompt => b.in_lead_session(),
        EventKind::LeadFailed | EventKind::QuotaRanOut => true,
        _ => false,
    };
    let began = before.iter().rfind(turn).is_some_and(|b| b.kind() == EventKind::QuotaRanOut);
    (!began).then_some(wait.key)
}

fn message_kind(e: &Event) -> Option<TeamMessageKind> {
    Some(match e.kind() {
        // One that whoever handed out the work has first is told once it comes to the person.
        EventKind::QuestionEscalated | EventKind::ApprovalRequested
            if e.data.as_ref().and_then(FirstAsked::of).is_some() =>
        {
            return None;
        }
        EventKind::QuestionReturned if e.data.as_ref().is_some_and(Returned::of_approval) => TeamMessageKind::Approval,
        EventKind::QuestionEscalated | EventKind::QuestionReturned => TeamMessageKind::Question,
        EventKind::ApprovalRequested => TeamMessageKind::Approval,
        EventKind::InputRequested => TeamMessageKind::Input,
        EventKind::RunDelivered => TeamMessageKind::Delivered,
        EventKind::RunFailed => TeamMessageKind::Failed,
        // A turn after the delivery; before it, the lead goes back to its goal or the run fails.
        EventKind::LeadFailed if e.data.as_ref().and_then(LeadNext::of) == Some(LeadNext::Person) => {
            TeamMessageKind::Failed
        }
        // So does this, and only then is it told (`ran_out_again`).
        EventKind::LeadFailed if e.data.as_ref().and_then(LeadNext::of) == Some(LeadNext::Quota) => {
            TeamMessageKind::OutOfQuota
        }
        // Of a chat alone (`team_message_of_event`), and only in the middle of a turn (`waits_on`).
        EventKind::RunInterrupted => TeamMessageKind::Failed,
        // What it stopped itself it says in its own reply.
        EventKind::RunCancelled
            if e.data.as_ref().and_then(Stopper::of).is_some_and(|s| s.by == StoppedBy::Steward) =>
        {
            return None;
        }
        EventKind::RunCancelled => TeamMessageKind::Stopped,
        EventKind::MemberStatus if turn_ended(e) => TeamMessageKind::Replied,
        // A wait over, or a lead moving again, is not told: its entry just goes.
        EventKind::LeadStalled if !resolved(e) => TeamMessageKind::Quiet,
        EventKind::RunQueueWaited => TeamMessageKind::Queued,
        EventKind::MemberSeatWaited if !resolved(e) => TeamMessageKind::SeatWait,
        // Only Janus's own pause: the person's they know of.
        EventKind::RunPaused if e.actor() == Actor::Janus => TeamMessageKind::Paused,
        EventKind::QuotaRanOut => TeamMessageKind::OutOfQuota,
        _ => return None,
    })
}

/// Whether event `e` says what it reported is over (`resolved`).
fn resolved(e: &Event) -> bool {
    e.data.as_ref().is_some_and(|d| d["resolved"] == true)
}

/// Whether `member.status` event `e` is a lead's turn ending (a chat's agent being one).
pub(super) fn turn_ended(e: &Event) -> bool {
    e.subtask.is_none()
        && e.data.as_ref().and_then(|d| d["note"].as_str()).and_then(StatusNote::parse) == Some(StatusNote::TurnOver)
}

/// What git showed of the turn that ended with `e`, when it was looked at (`Solos::turn_left`).
fn git_of_turn(e: &Event) -> Option<TurnGit> {
    serde_json::from_value(e.data.as_ref()?.get("git")?.clone()).ok()
}

/// Whether the turn that ended after `before`, a chat's log until then, is one the steward stopped: its own answer
/// says so, and what the Agent had said by then is no reply.
fn stopped_by_steward(before: &[Event]) -> bool {
    let begins_or_stops = |e: &&Event| match e.kind() {
        EventKind::SessionInterrupted => e.in_lead_session(),
        EventKind::SessionPrompt => {
            e.in_lead_session() && e.data.as_ref().and_then(PromptChannel::of).is_some_and(PromptChannel::opens_turn)
        }
        _ => turn_ended(e),
    };
    before.iter().rfind(begins_or_stops).is_some_and(|e| {
        e.kind() == EventKind::SessionInterrupted
            && e.data.as_ref().and_then(Stopper::of).is_some_and(|s| s.by == StoppedBy::Steward)
    })
}

/// Whether event `e` in the `log` of a chat, which broke off, leaves something undone until somebody says more: a
/// session that closed with nothing going on keeps nobody waiting, and what came back to it, it goes on with by
/// itself after a restart, unless that fails too. Out of quota, the failure and what it waits for are one, told
/// by the latter; without a failure before it, it went on on the stand-in Agent.
fn waits_on(log: &[Event], e: &Event) -> bool {
    let before = &log[..log.partition_point(|b| b.seq < e.seq)];
    let turns: Vec<Event> = before.iter().filter(|b| TURNS.contains(&b.kind())).cloned().collect();
    match e.kind() {
        EventKind::QuotaRanOut => turns.last().is_some_and(|b| b.kind() == EventKind::RunFailed),
        EventKind::RunFailed if e.data.as_ref().is_some_and(|d| out_of_quota(&text(&d["error"]))) => false,
        EventKind::RunInterrupted => goes_on_with(before).map_or_else(|| left_in_a_turn(&turns), |on| on.leaves),
        _ => left_in_a_turn(&turns) || went_on(before),
    }
}

/// Whether a chat with `log` goes on by itself since the last restart, and has not come to an end since.
fn went_on(log: &[Event]) -> bool {
    let Some(i) = log.iter().rposition(|e| e.kind() == EventKind::RunInterrupted) else { return false };
    let over = |e: &Event| turn_ended(e) || matches!(e.kind(), EventKind::RunFailed | EventKind::SessionInterrupted);
    goes_on_with(&log[..i]).is_some() && !log[i..].iter().any(over)
}

/// The letter a choice goes by, as the person answers with it: A, B, …
pub(crate) fn letter(i: usize) -> char {
    char::from(b'A' + (i % 26) as u8)
}

/// Choices as lines, each with its letter.
pub(crate) fn lettered(choices: &[String]) -> Vec<String> {
    choices.iter().enumerate().map(|(i, c)| format!("{}. {c}", letter(i))).collect()
}

/// What the person may pick for an open ask, in their words: a question's options, an approval's
/// (with what "always" does, or why it cannot be picked); none for a form.
pub(crate) fn choices(o: &PendingFact, l: Lang) -> Vec<String> {
    match o.kind {
        PendingKind::Approval => o
            .actions
            .iter()
            .map(|a| match a.kind.filter(|_| a.plan.is_none()).and_then(|k| k.always_note(l)) {
                _ if a.disabled => tr!(l, "{}（不能选：{}）", "{} (not available: {})", a.label, a.help),
                None => a.label.clone(),
                Some(note) => tr!(l, "{}（{note}）", "{} ({note})", a.label),
            })
            .collect(),
        PendingKind::Question => texts(&o.options),
        _ => vec![],
    }
}

/// A form's fields, a line each: the name its answer is filled in under, its title, whether it
/// must be filled, what it says and the values it takes.
pub(crate) fn form_fields(schema: &Value, l: Lang) -> Vec<String> {
    let required = texts(&schema["required"]);
    let Some(fields) = schema["properties"].as_object() else { return vec![] };
    fields
        .iter()
        .map(|(key, f)| {
            let title = text(&f["title"]);
            let mut line = match title.as_str() {
                "" => format!("- {key}"),
                t if t == key => format!("- {key}"),
                t => tr!(l, "- {t}（{key}）", "- {t} ({key})"),
            };
            if required.contains(key) {
                line.push_str(l.pick("，必填", ", required"));
            }
            let says = text(&f["description"]);
            if !says.is_empty() {
                line.push_str(&tr!(l, "：{says}", ": {says}"));
            }
            let values = texts(&f["enum"]);
            if !values.is_empty() {
                line.push_str(&tr!(l, "（可选：{}）", " (one of: {})", values.join(" / ")));
            }
            line
        })
        .collect()
}

/// What a team message is, in a few words: its card's line and its message's head.
fn kind_words(kind: TeamMessageKind, n: i64, l: Lang) -> String {
    match kind {
        TeamMessageKind::Question => tr!(l, "提问 #{n}", "Question #{n}"),
        TeamMessageKind::Approval => tr!(l, "等你审批 #{n}", "Needs approval #{n}"),
        TeamMessageKind::Input => tr!(l, "等你输入 #{n}", "Needs input #{n}"),
        TeamMessageKind::Delivered => tr!(l, "交付", "Delivered"),
        TeamMessageKind::Failed => tr!(l, "失败", "Failed"),
        TeamMessageKind::Stopped => tr!(l, "已停止", "Stopped"),
        TeamMessageKind::Replied => tr!(l, "回复", "Replied"),
        TeamMessageKind::Quiet => tr!(l, "没有动静", "Quiet"),
        TeamMessageKind::Queued => tr!(l, "还在排队", "Still queued"),
        TeamMessageKind::SeatWait => tr!(l, "等空位", "Waiting for a seat"),
        TeamMessageKind::Paused => tr!(l, "Janus 暂停了", "Paused by Janus"),
        TeamMessageKind::OutOfQuota => tr!(l, "额度用完了", "Out of quota"),
    }
}

impl Steward {
    /// Note what the runs the steward dispatched, and the others the person wants to hear of, do,
    /// from the events as they are written, for as long as Janus runs. What went by unseen is
    /// found again in the runs' logs: on starting, from where they were read to before (Janus
    /// was down, or stopped before it read them); when the listener fell behind, from where it
    /// had read to. Each minute it notes how far it has read: to now while nothing waits for it,
    /// else to the last event it handled. The logs are read off the async workers.
    // @project-doc docs/domains/20261206-steward_projects.md#teams
    pub fn watch_team_messages(self: &Arc<Self>) {
        let mut rx = self.k.events.subscribe();
        let app = Arc::downgrade(self);
        tokio::spawn(async move {
            let Some(first) = app.upgrade() else { return };
            let Ok(mut read_to) = tokio::task::spawn_blocking(move || first.catch_up_since_last_read()).await else {
                return;
            };
            let mut handled = read_to;
            let mut tick = tokio::time::interval(READ_TO_EVERY);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    got = rx.recv() => {
                        let Some(app) = app.upgrade() else { return };
                        match got {
                            Ok(e) => {
                                handled = handled.max(e.ts);
                                if message_kind(&e).is_some() {
                                    janus_base::config::logged(app.note_team_event(&e), "team message not written");
                                }
                            }
                            Err(RecvError::Lagged(_)) => {
                                let caught = tokio::task::spawn_blocking(move || app.catch_up_team_messages(read_to - READ_TO_MARGIN)).await;
                                janus_base::config::logged(
                                    caught.map_err(anyhow::Error::from).and_then(|r| r),
                                    "team messages not caught up",
                                );
                            }
                            Err(RecvError::Closed) => return,
                        }
                    }
                    _ = tick.tick() => {
                        let Some(app) = app.upgrade() else { return };
                        // Read to now only with nothing waiting: what waits may be older.
                        read_to = if rx.is_empty() { now_ms() } else { handled };
                        janus_base::config::logged(app.k.db.set_team_events_read_to(read_to), "team messages' place not kept");
                    }
                }
            }
        });
    }

    /// Look over what went by since the runs' events were last read (none before Janus first
    /// listened: from now), and keep that they are read to now; when that was.
    fn catch_up_since_last_read(&self) -> i64 {
        let now = now_ms();
        let read = janus_base::config::logged(self.k.db.team_events_read_to(), "team messages' place not read");
        let since = read.flatten().map_or(now, |at| at - READ_TO_MARGIN);
        janus_base::config::logged(self.catch_up_team_messages(since), "team messages not caught up");
        janus_base::config::logged(self.k.db.set_team_events_read_to(now), "team messages' place not kept");
        now
    }

    /// Look over the runs' logs, and those of the chats the steward started this week, for the
    /// events written since `since`, at most `CATCH_UP_DAYS` back, that the person hears of and
    /// are not noted yet, oldest first: one is written on its own, several in one message
    /// (「期间有 N 件事」).
    pub fn catch_up_team_messages(&self, since: i64) -> Result<()> {
        let week = now_ms() - CATCH_UP_DAYS * 24 * 3600 * 1000;
        let since = since.max(week);
        let mut events = self.k.db.all_events_of_kinds_since(RUN_KINDS, since)?;
        for d in self.k.db.dispatches(week)? {
            if let (DispatchTarget::Chat, Some(chat)) = (d.to.target(), d.run.as_deref()) {
                events.extend(self.k.db.events_of_kinds_since(chat, CHAT_KINDS, since)?);
            }
        }
        events.sort_by(|a, b| (a.ts, &a.record_id, a.seq).cmp(&(b.ts, &b.record_id, b.seq)));
        let mut n = self.k.db.next_team_message()?;
        let mut notes = vec![];
        for e in events {
            if let Some(note) = self.team_message_of_event(&e, n)? {
                n += 1;
                notes.push(note);
            }
        }
        self.keep_team_messages(notes)
    }

    /// Whose run `row` is, an event of kind `kind` in it, when the person hears of it in the conversation: a run the
    /// steward dispatched to a project still there, or a chat it started there or in
    /// none; what such a chat dispatched, for what waits on the person; any other goal run, for what
    /// `other_writes` names; none for the rest.
    pub(super) fn noted(&self, kind: TeamMessageKind, row: &RecordRow) -> Result<Option<Noted>> {
        let d = self.k.db.dispatch_of_run(&row.id)?;
        if let Some(d) = d.map(|d| self.as_it_stands(d, row))
            && self.place_there(&d.to.project)
        {
            return Ok(Some(Noted::Dispatched(Box::new(d))));
        }
        if let Some(d) = self.heard_for(row)?
            && self.place_there(&d.to.project)
        {
            let theirs = kind.asks() || (row.kind == RecordKind::Goal && holdup(kind).is_some());
            return Ok(theirs.then(|| Noted::Below(Box::new(d))));
        }
        // What the person's own chat dispatched and still hears of fails to that chat.
        if kind == TeamMessageKind::Failed && self.k.db.heard_by(row)?.is_some() {
            return Ok(None);
        }
        // What another run writes is known before its project is looked up.
        if !other_writes(row.kind, kind) {
            return Ok(None);
        }
        let (project, there) = self.project_of_run(row)?;
        Ok(Some(Noted::Other { project, there }))
    }

    /// Write event `e` of a run into the steward's conversation (`team_message_of_event`).
    pub(crate) fn note_team_event(&self, e: &Event) -> Result<()> {
        let n = self.k.db.next_team_message()?;
        match self.team_message_of_event(e, n)? {
            Some(note) => self.keep_team_messages(vec![note]),
            None => Ok(()),
        }
    }

    /// What event `e` of a run says in the steward's conversation, as team message #`n`, while
    /// the steward is set up: of a run it dispatched to a project still there, what the
    /// person hears of; of any other goal run, what it asks,
    /// its failure and what holds it up, and of a Loop's session a long wait for a seat; an ask
    /// or a holdup only while it lasts. Of a chat it started, a turn ending or broken off and
    /// what it asks, until the person takes the chat over. None for anything else, and for an
    /// event noted already.
    fn team_message_of_event(&self, e: &Event, n: i64) -> Result<Option<Note>> {
        let Some(kind) = message_kind(e) else { return Ok(None) };
        // Written once: an event seen again (caught up, or twice on the stream) costs one read.
        if self.k.db.team_message_noted(&e.record_id, e.seq)? {
            return Ok(None);
        }
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) {
            return Ok(None);
        }
        let Some(row) = self.k.db.record(&e.record_id)? else { return Ok(None) };
        let Some(noted) = self.noted(kind, &row)? else { return Ok(None) };
        let chat = matches!(&noted, Noted::Dispatched(d) if d.to.target() == DispatchTarget::Chat);
        // A run's lead ends turns too: of a run, only what it asks of the person and how it ends;
        // of a chat, what it said, what it asks and why a turn broke off, while the steward
        // still holds it.
        let of_chat = matches!(e.kind(), EventKind::MemberStatus | EventKind::RunInterrupted);
        let broke_off = matches!(e.kind(), EventKind::RunInterrupted | EventKind::RunFailed | EventKind::QuotaRanOut);
        if (chat && !of_chat && !broke_off && !kind.asks()) || (!chat && of_chat) {
            return Ok(None);
        }
        if let Noted::Dispatched(d) = &noted
            && chat
            && (self.chat_taken_over(d, &e.record_id)?
                || (broke_off && !waits_on(&self.k.db.events(&e.record_id, 0)?, e)))
        {
            return Ok(None);
        }
        let l = self.k.language();
        let data = e.data.clone().unwrap_or(Value::Null);
        let key = match e.kind() {
            EventKind::LeadFailed if kind == TeamMessageKind::OutOfQuota => {
                match ran_out_again(&self.k.db.events(&e.record_id, 0)?, e) {
                    None => return Ok(None),
                    wait => wait,
                }
            }
            _ => data["key"].as_str().map(str::to_string),
        };
        let body = match kind {
            TeamMessageKind::Question | TeamMessageKind::Approval | TeamMessageKind::Input => {
                // Only what waits on the person: the lead's own requests and what is settled stay out.
                let asks = self.ports.records.asks(&row, l)?;
                let Some(o) = asks.pending.iter().find(|o| Some(&o.decision) == key.as_ref()) else { return Ok(None) };
                let text = clip(&o.text, 1500);
                let mut lines = match kind {
                    // The lead's own question has its words apart, the card's text being why it asks.
                    TeamMessageKind::Question => match o.question.as_str() {
                        "" => vec![text],
                        q if text.is_empty() || text == q => vec![clip(q, 1500)],
                        q => vec![clip(q, 1500), tr!(l, "（{text}）", "({text})")],
                    },
                    // Told as it came back from who had it first, it is read where it was asked.
                    TeamMessageKind::Approval => {
                        let asked = self.k.db.events_of_kinds(&row.id, &[EventKind::ApprovalRequested])?;
                        let asked = asked.into_iter().filter_map(|e| e.data).rfind(|d| d["key"] == o.decision.as_str());
                        vec![super::approval::words(o, &asked.unwrap_or_default(), l)]
                    }
                    _ => vec![text],
                };
                lines.extend(lettered(&choices(o, l)));
                if kind == TeamMessageKind::Input {
                    lines.extend(form_fields(&data["schema"], l));
                }
                if !o.recommend.is_empty() {
                    lines.push(tr!(l, "建议：{}", "Suggested: {}", o.recommend));
                }
                lines.push(match o.mode {
                    // The steward does not answer in a project removed since.
                    _ if matches!(noted, Noted::Other { there: false, .. }) => {
                        here!(l, "在 Mac 上的 Janus 里处理。", "This is done in Janus on the Mac.")
                    }
                    // A form that opens a link is filled in there, not in words.
                    Some(janus_model::pending::InputMode::Url) => here!(
                        l,
                        "要打开链接填写，只能在 Mac 上的 Janus 里处理。",
                        "It opens a link to fill in: this is done in Janus on the Mac."
                    ),
                    // The reply names the number: a run's words in the conversation cannot
                    // answer for the person (`send`).
                    _ if kind == TeamMessageKind::Input => here!(
                        l,
                        "在 Mac 上的 Janus 里填写；不想填就回「#{} 不填」。",
                        "Fill it in in Janus on the Mac, or reply \"#{} skip\" if you won't.",
                        n
                    ),
                    _ if choices(o, l).is_empty() => {
                        tr!(l, "回复时带上 #{n}，如「#{n} 你的回答」。", "Reply with #{n}, as in \"#{n} your answer\".")
                    }
                    _ => tr!(l, "回复时带上 #{n}，如「#{n} 选 A」。", "Reply with #{n}, as in \"#{n} A\"."),
                });
                lines.join("\n")
            }
            TeamMessageKind::Delivered => {
                let mut lines = vec![opening_of(&janus_model::run::merge::delivery_text(&data), l)];
                let changed = data["changed"].as_array().map(Vec::len).unwrap_or(0);
                if changed > 0 {
                    lines.push(tr!(l, "改了 {changed} 个文件。", "{changed} files changed."));
                }
                let decisions = texts(&data["decisions"]);
                if !decisions.is_empty() {
                    lines.push(tr!(l, "需要你决定：", "Needs your decision:"));
                    lines.push(decisions.iter().map(|q| format!("- {q}")).collect::<Vec<_>>().join("\n"));
                }
                lines.join("\n\n")
            }
            TeamMessageKind::Failed if e.kind() == EventKind::RunInterrupted => tr!(
                l,
                "Janus 重启了，这一轮没做完。再说一句，它就接着做。",
                "Janus restarted before this turn was over. Say something more and it goes on."
            ),
            TeamMessageKind::Failed if chat => self.chat_failure(&row, &data, l)?,
            // The words say what goes on: a message to it, which need not be from the Mac.
            TeamMessageKind::Failed if e.kind() == EventKind::LeadFailed => {
                one_line(&janus_model::record::said::said(e, l), 400)
            }
            TeamMessageKind::Failed => one_line(&janus_model::record::said::said(e, l), 400),
            TeamMessageKind::Stopped => tr!(l, "这个任务停止了。", "This run was stopped."),
            TeamMessageKind::Quiet
            | TeamMessageKind::Queued
            | TeamMessageKind::SeatWait
            | TeamMessageKind::Paused
            | TeamMessageKind::OutOfQuota => {
                // Only while it still holds the run up: a lead that moved again, a run that
                // started, a seat that came, a run continued or moved to another Agent meanwhile is not
                // told.
                let asks = self.ports.records.asks(&row, l)?;
                let current = asks.pending.iter().find(|o| holds_up(o, kind, e.seq, key.as_deref()));
                let Some(o) = current else { return Ok(None) };
                let mut lines = vec![o.title.clone()];
                if !o.text.is_empty() {
                    lines.push(o.text.clone());
                }
                if chat {
                    lines.push(tr!(
                        l,
                        "额度恢复后再说一句，它就接着做；要换一个 Agent，在它的对话里选。",
                        "Once the quota is back, say something more and it goes on; to use another Agent, pick one in its chat."
                    ));
                }
                lines.join("\n")
            }
            TeamMessageKind::Replied => {
                let kinds = [EventKind::SessionInterrupted, EventKind::SessionPrompt, EventKind::MemberStatus];
                let mut before = self.k.db.events_of_kinds(&row.id, &kinds)?;
                before.retain(|b| b.seq < e.seq);
                if stopped_by_steward(&before) {
                    return Ok(None);
                }
                let Some(said) = self.chat_last_words(&row.id, e.seq)? else { return Ok(None) };
                let said = opening_of(&said, l);
                // Above its words: no length of them cuts it off, and none of them stands in its place.
                match git_of_turn(e) {
                    Some(git) => format!("{}\n\n{said}", git.line(l)),
                    None => said,
                }
            }
        };
        // Where it is told, besides the app: a run asked for in a channel, or not the steward's, goes to
        // the one channel that gets what was not asked for right then.
        let (to, in_app) = match &noted {
            Noted::Dispatched(d) | Noted::Below(d) => (self.passed(d, l), d.asked.via() == Via::App),
            Noted::Other { project, .. } => (self.team_of(&row, project.clone()), false),
        };
        let push = if in_app { None } else { self.push_to()? };
        let head = format!("{} · {} · {}", capitalized(&to.words(l)), kind_words(kind, n, l), row_title(&row, l));
        let team = TeamMessage { message: String::new(), run: row.id.clone(), seq: e.seq, kind, n, key, sent: None };
        Ok(Some(Note { head, body, team, push }))
    }

    /// Why chat `row`'s turn broke off (`run.failed`'s data `d`) and what to do: what the person has
    /// to put right first, when it is known to be that; else saying something more is enough.
    fn chat_failure(&self, row: &RecordRow, d: &Value, l: Lang) -> Result<String> {
        let error = text(&d["error"]);
        let agent = text(&row.snapshot["members"][0]["agent"]);
        let agent = self.agents.agents()?.into_iter().find(|a| a.agent.id == agent).map(|a| a.agent.name);
        let who = Who { name: agent.as_deref().unwrap_or("Agent"), agent: None };
        Ok(match failed(&error, who, l) {
            Some(p) if p.owner == Owner::User => tr!(
                l,
                "{}\n处理好以后再说一句，它就接着做。",
                "{}\nOnce that is done, say something more and it goes on.",
                p.line()
            ),
            _ => RecordFailure::of(d).text(l, one_line(&error, 300).trim_end_matches(['.', '。'])),
        })
    }

    /// Whether a chat's failure told since `since` says that Agent `agent` is signed out and what to do
    /// (`chat_failure`). A team's failure says neither.
    pub(crate) fn told_signed_out(&self, agent: &str, since: i64) -> Result<bool> {
        for (chat, error) in self.k.db.team_told_failures(since)? {
            if signed_out(&error)
                && let Some(row) = self.k.db.record(&chat)?
                && row.kind == RecordKind::Solo(SoloKind::Chat)
                && row.snapshot["members"][0]["agent"] == agent
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Keep team messages `notes` in the steward's conversation: one as a message of its own,
    /// several in one (「期间有 N 件事」). Those sent to a channel and those told in the app only
    /// go in messages apart: one is never sent for being caught up with another.
    fn keep_team_messages(&self, notes: Vec<Note>) -> Result<()> {
        let to = notes.iter().find_map(|n| n.push);
        let (sent, app): (Vec<Note>, Vec<Note>) = notes.into_iter().partition(|n| n.push.is_some());
        self.keep_in_one(sent, to)?;
        self.keep_in_one(app, None)
    }

    /// Keep team messages `notes`, all to go to channel `to` if any, in one message of the conversation.
    fn keep_in_one(&self, notes: Vec<Note>, to: Option<ChannelKind>) -> Result<()> {
        let l = self.k.language();
        let text = match notes.as_slice() {
            [] => return Ok(()),
            [one] => format!("{}\n{}", one.head, one.body),
            many => {
                let body = |n: &Note| if in_markdown(n.team.kind) { unmarked(&n.body) } else { n.body.clone() };
                let each: Vec<String> = many.iter().map(|n| format!("{}\n{}", n.head, body(n))).collect();
                format!("{}\n{}", meanwhile(many.len(), l), each.join("\n\n"))
            }
        };
        let m = Message {
            id: new_id("n"),
            kind: MessageKind::Team,
            text,
            at: now_ms(),
            via: to.map_or(Via::App, Via::Channel),
            images: vec![],
            files: vec![],
            forwarded: None,
            note: String::new(),
            looked: vec![],
            calls: vec![],
            pages: vec![],
        };
        let sent = to.map(|channel| Sent { channel, outcome: Delivery::Pending, at: m.at });
        let ts: Vec<TeamMessage> =
            notes.into_iter().map(|n| TeamMessage { message: m.id.clone(), sent, ..n.team }).collect();
        if self.k.db.add_team_messages(&m, &ts)? {
            if let Some(to) = to {
                self.queue_waiting(to)?;
            }
            self.steward_changed();
        }
        Ok(())
    }

    /// Whether message `message` still has something to tell: one of the team messages it tells
    /// of does (a question, an approval or a form only while it waits on the person, what holds
    /// a run up only while it lasts, anything else always).
    pub(crate) fn team_message_current(&self, message: &str) -> Result<bool> {
        for t in self.k.db.team_messages_of(&[message])? {
            if self.one_team_message_current(t)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn one_team_message_current(&self, t: TeamMessage) -> Result<bool> {
        if !t.kind.asks() && holdup(t.kind).is_none() {
            return Ok(true);
        }
        let Some(row) = self.k.db.record(&t.run)? else { return Ok(false) };
        let pending = self.ports.records.asks(&row, self.k.language())?.pending;
        let key = t.key.as_deref();
        Ok(match holdup(t.kind) {
            Some(_) => pending.iter().any(|o| holds_up(o, t.kind, t.seq, key)),
            None => pending.iter().any(|o| o.decision == key.unwrap_or_default()),
        })
    }

    /// What the team messages among `messages` show besides their text, read for them all at
    /// once: the team messages each tells of, and the run or chat each is about with whom it went
    /// to.
    pub(crate) fn team_message_parts_of(&self, messages: &[Message], l: Lang) -> Result<TeamMessageParts> {
        let ids: Vec<&str> = messages.iter().filter(|m| m.kind == MessageKind::Team).map(|m| m.id.as_str()).collect();
        let mut notes: HashMap<String, Vec<TeamMessage>> = HashMap::new();
        for t in self.k.db.team_messages_of(&ids)? {
            notes.entry(t.message.clone()).or_default().push(t);
        }
        let mut runs: Vec<&str> = notes.values().flatten().map(|t| t.run.as_str()).collect();
        runs.sort_unstable();
        runs.dedup();
        let mut dispatches: HashMap<String, Dispatch> =
            self.k.db.dispatches_of_runs(&runs)?.into_iter().filter_map(|d| Some((d.run.clone()?, d))).collect();
        let mut about = HashMap::new();
        let mut about_of = |row: &RecordRow, to: PassedTo, page: &RecordRow| {
            let shown = About { to: to.words(l), title: row_title(row, l), kind: page.kind, page: page.id.clone() };
            about.insert(row.id.clone(), shown);
        };
        for row in self.k.db.records_of(&runs)? {
            // Work a chat the steward started dispatched is dealt with in that chat.
            if let Some((d, chat)) = self.started_above(&row)? {
                about_of(&row, self.passed(&d, l), &chat);
                continue;
            }
            let to = match dispatches.remove(&row.id) {
                Some(d) => self.passed(&self.as_it_stands(d, &row), l),
                // Another run: its project, as it is named now, or as the run has it once it is gone.
                None => {
                    let named = janus_session::project_of(&row).map(|id| self.library.find_project(&id)).transpose()?;
                    let project = named.flatten().map_or_else(|| text(&row.snapshot["project"]["name"]), |p| p.name);
                    self.team_of(&row, project)
                }
            };
            about_of(&row, to, &row);
        }
        Ok(TeamMessageParts { messages: notes, about })
    }

    /// Team message `m` as a channel gets it: its words, then where the rest is (`on_this_computer`).
    pub(crate) fn team_message_to_send(&self, m: &Message) -> Result<String> {
        let l = self.k.language();
        let told = self.k.db.team_messages_of(&[&m.id])?;
        // Of several, each was written without the marks (`keep_in_one`).
        let marked = matches!(told.as_slice(), [t] if in_markdown(t.kind));
        let mut lines = vec![if marked { unmarked(&m.text) } else { m.text.clone() }];
        for t in told {
            let Some(row) = self.k.db.record(&t.run)? else { continue };
            // A lead that broke off after its delivery is told what to say, which needs no computer.
            let said_to = t.kind == TeamMessageKind::Failed
                && self.k.db.events_of_kinds(&t.run, &[EventKind::LeadFailed])?.iter().any(|e| e.seq == t.seq);
            let line = on_this_computer(t.kind, row.kind, l).filter(|line| !said_to && !lines.contains(line));
            lines.extend(line);
        }
        Ok(lines.join("\n"))
    }

    /// The first line of each team message `notes` tell of, in order (whom, what with its
    /// number, the run): a message telling of several caught up at once has a line for each.
    pub(crate) fn team_message_heads(&self, notes: &[Message], l: Lang) -> Result<Vec<String>> {
        let parts = self.team_message_parts_of(notes, l)?;
        let mut heads = vec![];
        for m in notes {
            match parts.messages.get(&m.id) {
                Some(ts) if ts.len() > 1 => {
                    for t in ts {
                        let About { to, title, .. } = parts.about.get(&t.run).cloned().unwrap_or_default();
                        heads.push(format!("{} · {} · {title}", capitalized(&to), kind_words(t.kind, t.n, l)));
                    }
                }
                _ => heads.push(m.text.lines().next().unwrap_or_default().to_string()),
            }
        }
        Ok(heads)
    }

    /// What team message `m` shows besides its text: the project or the chat, what it is, the run,
    /// the chat or the Loop to open. One that tells of several caught up at once names their
    /// projects and how many, and opens none. `carded`: what it asks is shown as a card, which says all of it.
    pub(crate) fn team_message_parts(&self, m: &Message, parts: &TeamMessageParts, carded: bool, l: Lang) -> Value {
        let Some(ts) = parts.messages.get(&m.id) else { return Value::Null };
        // Its words: the text without its first line, which names the project and the run, or says
        // how many things came up.
        let words = m.text.split_once('\n').map_or("", |(_, words)| words);
        let delivery = ts[0].sent.map(|s| crate::view::note_delivery(s, l));
        if let [t] = ts.as_slice() {
            let About { to, title, kind, page } = parts.about.get(&t.run).cloned().unwrap_or_default();
            let solo = kind != RecordKind::Goal;
            return json!({
                "head": format!("◆ {}", capitalized(&to)),
                "src": kind_words(t.kind, t.n, l),
                "title": goal_title(&title),
                "words": if carded { "" } else { words },
                "markdown": in_markdown(t.kind),
                // The page it opens: a run's, or a chat's or a Loop's.
                "run": (!solo).then_some(&page),
                "solo": solo.then_some(&page),
                "open": open_words(kind, l),
                // How it went to its channel, when it was to go to one.
                "delivery": delivery,
            });
        }
        let mut whom: Vec<String> = vec![];
        for t in ts {
            let to = parts.about.get(&t.run).map(|a| a.to.clone()).unwrap_or_default();
            if !to.is_empty() && !whom.contains(&to) {
                whom.push(to);
            }
        }
        json!({
            "head": format!("◆ {}", capitalized(&whom.join(l.pick("、", ", ")))),
            "src": meanwhile(ts.len(), l).trim_end_matches(['：', ':']),
            "title": "",
            "words": words,
            "run": null,
            "solo": null,
            "open": null,
            "delivery": delivery,
        })
    }
}

/// Whether the words of a team message of `kind` are what an Agent wrote, in Markdown. The others are Janus's own
/// lines, or hold a command to read letter for letter.
fn in_markdown(kind: TeamMessageKind) -> bool {
    matches!(kind, TeamMessageKind::Replied | TeamMessageKind::Delivered)
}

/// How much of a reply or a delivery a message tells, in Markdown, saying so when that is not all of it.
fn opening_of(said: &str, l: Lang) -> String {
    let told = clip(said, 1500);
    if told == said {
        return told;
    }
    // Cut in the middle of a block of code, the line after it would be code too.
    let fences = told.lines().filter(|line| line.trim_start().starts_with("```")).count();
    let close = if fences % 2 == 1 { "\n```" } else { "" };
    format!("{told}{close}\n\n{}", l.pick("（没写全）", "(Not all of it)"))
}

/// Where the rest of what a team message tells is, or where it is dealt with, for who reads it away from
/// this computer: in the app the message opens that page. None for what is answered by a reply.
fn on_this_computer(kind: TeamMessageKind, of: RecordKind, l: Lang) -> Option<String> {
    let chat = of == RecordKind::Solo(SoloKind::Chat);
    Some(match kind {
        TeamMessageKind::Replied => here!(l, "全文在 Mac 上的对话里。", "The whole reply is in the chat on the Mac."),
        TeamMessageKind::OutOfQuota if chat => {
            here!(l, "对话在 Mac 上的 Janus 里。", "The chat is in Janus on the Mac.")
        }
        TeamMessageKind::Failed if of == RecordKind::Goal => {
            here!(l, "回到 Mac 上处理。", "It is dealt with on the Mac.")
        }
        TeamMessageKind::Delivered
        | TeamMessageKind::Quiet
        | TeamMessageKind::Queued
        | TeamMessageKind::SeatWait
        | TeamMessageKind::Paused
        | TeamMessageKind::OutOfQuota => match of {
            RecordKind::Goal => here!(l, "详情在 Mac 上的任务页。", "Details are on the run's page on the Mac."),
            _ => here!(l, "详情在 Mac 上的值班页。", "Details are on the Loop's page on the Mac."),
        },
        TeamMessageKind::Question
        | TeamMessageKind::Approval
        | TeamMessageKind::Input
        | TeamMessageKind::Failed
        | TeamMessageKind::Stopped => return None,
    })
}

/// What opening a record of `kind` from the conversation is called.
pub(crate) fn open_words(kind: RecordKind, l: Lang) -> String {
    match kind {
        RecordKind::Goal => tr!(l, "打开任务", "Open run"),
        RecordKind::Solo(SoloKind::Chat) => tr!(l, "打开对话", "Open chat"),
        RecordKind::Solo(_) => tr!(l, "打开值班", "Open Loop"),
    }
}

/// The conversation's team messages, by message (several in one caught up at once), and what
/// each run or chat they are about shows (`Steward::team_message_parts_of`).
pub(crate) struct TeamMessageParts {
    messages: HashMap<String, Vec<TeamMessage>>,
    about: HashMap<String, About>,
}

impl TeamMessageParts {
    /// Every note the messages tell of.
    pub(crate) fn notes(&self) -> impl Iterator<Item = &TeamMessage> {
        self.messages.values().flatten()
    }
}

/// What a team message's run, chat or Loop session shows: whom it went to, its title, what it opens.
#[derive(Clone, Default)]
struct About {
    to: String,
    title: String,
    /// The record it opens, and what that is.
    page: String,
    kind: RecordKind,
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_session::messages::GoesOn;

    fn event(kind: EventKind, data: Value) -> Event {
        let mut e = janus_model::record::log::ev(kind, janus_model::record::Actor::Janus, "")
            .data(data)
            .into_event("r1", janus_model::record::LogOwner::Run);
        e.seq = 3;
        e
    }

    /// What a chat said is told whole when it fits, and said to be a part when it does not; where the rest is,
    /// only what goes to a channel says.
    #[test]
    fn a_part_of_a_reply_says_so() {
        assert_eq!(opening_of("做好了。", Lang::Zh), "做好了。");
        let long = "长".repeat(1501);
        assert!(opening_of(&long, Lang::Zh).ends_with("…\n\n（没写全）"));
        let code = format!("```\n{long}\n```");
        assert!(opening_of(&code, Lang::Zh).ends_with("…\n```\n\n（没写全）"), "the line after it is no code");
        let (chat, goal) = (RecordKind::Solo(SoloKind::Chat), RecordKind::Goal);
        let there = |kind, of| on_this_computer(kind, of, Lang::Zh);
        assert_eq!(there(TeamMessageKind::Replied, chat), Some(here!("全文在 Mac 上的对话里。")));
        assert_eq!(there(TeamMessageKind::Failed, goal), Some(here!("回到 Mac 上处理。")));
        assert_eq!(there(TeamMessageKind::Failed, chat), None, "saying something more is enough");
        assert_eq!(there(TeamMessageKind::Question, goal), None, "a reply answers it");
    }

    /// A lead quiet, a long wait on the queue or for a seat is told; the end of one (`resolved`)
    /// is not: its entry just goes.
    #[test]
    fn what_holds_a_run_up_is_told_and_its_end_is_not() {
        let kind = |k: EventKind, d: Value| message_kind(&event(k, d));
        assert_eq!(kind(EventKind::LeadStalled, json!({ "reason": "idle" })), Some(TeamMessageKind::Quiet));
        assert_eq!(kind(EventKind::LeadStalled, json!({ "reason": "idle", "resolved": true })), None);
        assert_eq!(kind(EventKind::RunQueueWaited, json!({ "waitedMs": 1 })), Some(TeamMessageKind::Queued));
        assert_eq!(kind(EventKind::MemberSeatWaited, json!({ "member": "m1" })), Some(TeamMessageKind::SeatWait));
        assert_eq!(kind(EventKind::MemberSeatWaited, json!({ "member": "m1", "resolved": true })), None);
        // Janus pausing the run is told; the person's own pause is not.
        assert_eq!(kind(EventKind::RunPaused, json!({ "reason": "no_progress" })), Some(TeamMessageKind::Paused));
        let mine = janus_model::record::log::ev(EventKind::RunPaused, Actor::User, "")
            .into_event("r1", janus_model::record::LogOwner::Run);
        assert_eq!(message_kind(&mine), None);
        assert_eq!(kind(EventKind::QuotaRanOut, json!({ "key": "q-1" })), Some(TeamMessageKind::OutOfQuota));
        // Told of any goal run while the person wants to hear of the others.
        for k in [
            TeamMessageKind::Quiet,
            TeamMessageKind::Queued,
            TeamMessageKind::SeatWait,
            TeamMessageKind::Paused,
            TeamMessageKind::OutOfQuota,
        ] {
            assert!(other_writes(RecordKind::Goal, k) && holdup(k).is_some(), "{k:?}");
        }
        for k in [
            EventKind::LeadStalled,
            EventKind::RunQueueWaited,
            EventKind::MemberSeatWaited,
            EventKind::RunPaused,
            EventKind::QuotaRanOut,
        ] {
            assert!(RUN_KINDS.contains(&k), "{k:?}");
        }
        // Of a Loop's session only a long wait for a seat; of a consolidation nothing.
        let looped = RecordKind::Solo(SoloKind::Loop);
        assert!(other_writes(looped, TeamMessageKind::SeatWait));
        assert!(!other_writes(looped, TeamMessageKind::Failed) && !other_writes(looped, TeamMessageKind::Question));
        assert!(!other_writes(RecordKind::Solo(SoloKind::Consolidation), TeamMessageKind::SeatWait));
        assert!(!other_writes(RecordKind::Solo(SoloKind::Chat), TeamMessageKind::SeatWait));
    }

    /// A turn the steward stopped is that one alone, not one after it or one the person stopped.
    #[test]
    fn a_turn_the_steward_stopped_is_told_apart() {
        for (words, stopped) in [
            ("user:a read:a", false),
            ("user:a read:a halt", true),
            ("user:a halt", true),
            ("user:a read:a stop", false),
            ("user:a read:a halt over user:b read:b", false),
            ("user:a read:a user:b halt read:b", false),
            ("user:a read:a stop over user:b read:b halt", true),
        ] {
            assert_eq!(stopped_by_steward(&log(words)), stopped, "{words}");
        }
    }

    /// A run stopped is told, but not one the steward stopped: its reply says so.
    #[test]
    fn what_the_steward_stopped_itself_is_not_told() {
        let told = |by: Option<StoppedBy>| {
            let by = by.map(|by| Stopper { by, by_name: String::new(), reason: None });
            let e = Stopper::event(by.as_ref(), janus_model::dispatch::Stopped::Run);
            message_kind(&e.into_event("r1", janus_model::record::LogOwner::Run))
        };
        assert_eq!(told(Some(StoppedBy::Steward)), None);
        assert_eq!([told(None), told(Some(StoppedBy::Chat))], [Some(TeamMessageKind::Stopped); 2]);
    }

    /// A chat's log, a word an event: `user:a` what the person or the steward says, `back:a` what came back,
    /// `janus:a` Janus's word to go on, `note:a` a note of its own, `read:a` a turn that begins with it, `steer:a` it
    /// joins the turn.
    fn log(words: &str) -> Vec<Event> {
        use janus_model::record::log::ev;
        let routed = |id: &str, how: &str| {
            ev(EventKind::MessageRouted, Actor::Janus, "").to(Actor::Lead).data(json!({ "id": id, "delivery": how }))
        };
        let said = |by: Actor, id: &str, more: &str, data: Value| {
            let mut d = json!({ "id": id, "text": id });
            d[more] = data;
            ev(EventKind::UserMessage, by, "").to(Actor::Lead).data(d)
        };
        let of = |word: &str| {
            let (what, id) = word.split_once(':').unwrap_or((word, ""));
            match what {
                "user" => vec![said(Actor::User, id, "by", json!("steward")), routed(id, "queued")],
                "back" => vec![said(Actor::Janus, id, "handed", json!({ "id": "r2" })), routed(id, "queued")],
                "janus" => vec![said(Actor::Janus, id, "goOn", json!(true)), routed(id, "queued")],
                "note" => vec![said(Actor::Janus, id, "delivery", json!("pending"))],
                "read" => vec![
                    routed(id, "prompt"),
                    ev(EventKind::SessionPrompt, Actor::Janus, "")
                        .to(Actor::Lead)
                        .data(json!({ "channel": "followup" })),
                ],
                "steer" => vec![
                    routed(id, "steer"),
                    ev(EventKind::MessageDelivered, Actor::Janus, "")
                        .to(Actor::Lead)
                        .data(json!({ "ids": [id], "applied": true })),
                ],
                "taken" => vec![
                    ev(EventKind::MessageRetracted, Actor::User, "")
                        .to(Actor::Lead)
                        .data(json!({ "id": id, "read": false })),
                ],
                "over" => vec![
                    ev(EventKind::MemberStatus, Actor::Lead, "")
                        .data(json!({ "status": "waiting_for_input", "note": StatusNote::TurnOver })),
                ],
                "stop" => vec![Stopper::event(None, janus_model::dispatch::Stopped::Turn).to(Actor::Lead)],
                "halt" => {
                    let by = Stopper { by: StoppedBy::Steward, by_name: String::new(), reason: None };
                    vec![Stopper::event(Some(&by), janus_model::dispatch::Stopped::Turn).to(Actor::Lead)]
                }
                "fail" => vec![RecordFailure::SessionEnded.event("process exited")],
                "restart" => vec![ev(EventKind::RunInterrupted, Actor::Janus, "").data(json!({ "after": "person" }))],
                other => panic!("{other}"),
            }
        };
        let all = words.split_whitespace().flat_map(of).enumerate();
        all.map(|(i, e)| Event { seq: i as i64 + 1, ..e.into_event("r1", janus_model::record::LogOwner::Solo) })
            .collect()
    }

    /// Where a restart finds a chat the steward started, whether it goes on by itself (`+`: and is told to go on
    /// with what it was going over), and whether the conversation says that it waits for a word. Nothing not
    /// through is left out: it goes on, it is read with what does, or it is said. What the person says in the
    /// chat themselves reads as the steward's words here, and is never told: they took it over
    /// (`Steward::chat_taken_over`).
    #[test]
    fn a_restart_leaves_nothing_undone_unsaid() {
        for (words, goes_on, told) in [
            // The last turn is of the steward's words, with nothing behind it: not read, under way, over.
            ("user:a", "", true),
            ("user:a read:a", "", true),
            ("user:a read:a over", "", false),
            // What came back waits behind it. Not read, the two go in together.
            ("user:a back:b", "on", false),
            ("user:a read:a back:b", "on", true),
            ("user:a read:a over back:b", "on", false),
            // More words wait behind it.
            ("user:a user:b", "", true),
            ("user:a read:a user:b", "", true),
            ("user:a read:a over user:b", "", true),
            // The last turn is of what came back.
            ("back:a", "on", false),
            ("back:a read:a", "on+", false),
            ("back:a read:a over", "", false),
            ("back:a back:b", "on", false),
            ("back:a read:a back:b", "on+", false),
            ("back:a read:a over back:b", "on", false),
            ("back:a user:b", "", true),
            ("back:a read:a user:b", "", true),
            ("back:a read:a over user:b", "", true),
            // One turn right after the other, with no rest between, is another turn.
            ("user:a read:a back:b read:b", "on+", false),
            ("back:a read:a user:b read:b", "", true),
            // Both in one turn: the results go on, the words wait.
            ("user:a read:a back:b steer:b", "on+", true),
            ("back:a read:a user:b steer:b", "", true),
            ("user:a read:a user:b steer:b back:c read:c", "on+", false),
            // A note of Janus's own, such as what the person decided themselves, asks for nothing.
            ("back:a note:n", "on", false),
            ("back:a read:a note:n", "on+", false),
            ("note:n back:a read:a steer:n", "on+", false),
            ("user:a read:a note:n steer:n back:b", "on", true),
            ("note:n read:n", "", true),
            ("note:n read:n back:b", "on", true),
            // Taken back, stopped or failed before, it is not under way.
            ("back:a read:a user:b taken:b", "on+", false),
            ("user:a taken:a back:b", "on", false),
            ("back:a read:a stop", "", false),
            ("back:a read:a fail", "", false),
            // Cut off again as it goes on: what was said is not said again, and Janus's word to go on is given once.
            ("user:a read:a back:b restart", "on", false),
            ("user:a read:a back:b restart read:b", "on+", false),
            ("user:a read:a back:b restart read:b over", "", false),
            ("back:a restart", "on", false),
            ("back:a restart read:a", "on+", false),
            ("back:a read:a restart", "on+", false),
            ("back:a read:a back:b restart read:b", "on+", false),
            ("back:a read:a restart janus:g", "", true),
            ("back:a read:a restart janus:g read:g", "", true),
            ("back:a read:a restart janus:g read:g over", "", false),
            ("back:a read:a restart janus:g read:g back:b", "on", true),
            ("back:a read:a restart janus:g back:b", "on", false),
            ("user:a read:a restart", "", false),
        ] {
            let log = log(&format!("{words} restart"));
            let (restart, before) = log.split_last().unwrap();
            let on = goes_on_with(before);
            let shown = on.map_or("", |on| if on.halfway { "on+" } else { "on" });
            assert_eq!((shown, waits_on(&log, restart)), (goes_on, told), "{words}");
        }
    }

    /// A chat kept for long was cut off hundreds of times: what each restart left is worked out from where the one
    /// before stood, not from the start of its log again, or this would not end.
    #[test]
    fn hundreds_of_restarts_are_read_in_one_pass() {
        let often = |words: &dyn Fn(usize) -> String| (0..500).map(words).collect::<Vec<_>>().join(" ");
        let answered = often(&|i| format!("user:u{i} read:u{i} over restart"));
        let unread = format!("back:a {}", often(&|_| "restart".into()));
        let halfway = format!("back:a {}", often(&|_| "restart read:a".into()));
        for (words, goes_on) in [
            (answered.clone(), None),
            (format!("{answered} user:a read:a back:b"), Some(GoesOn { halfway: false, leaves: true })),
            (format!("{answered} back:a read:a"), Some(GoesOn { halfway: true, leaves: false })),
            (unread, Some(GoesOn { halfway: false, leaves: false })),
            (halfway, Some(GoesOn { halfway: true, leaves: false })),
        ] {
            let log = log(&format!("{words} restart"));
            let (restart, before) = log.split_last().unwrap();
            assert_eq!(goes_on_with(before), goes_on);
            assert_eq!(waits_on(&log, restart), goes_on.is_some_and(|on| on.leaves));
        }
    }

    /// Going on by itself after a restart, it fails: that is told, whether it had begun or its session did not
    /// open. With nothing going on, it is not.
    #[test]
    fn a_failure_while_it_goes_on_is_told() {
        for (words, told) in [
            ("back:a restart", true),
            ("back:a restart read:a", true),
            ("back:a read:a restart", true),
            ("back:a read:a restart janus:g read:g", true),
            ("user:a read:a back:b restart", true),
            ("back:a restart read:a over", false),
            ("back:a read:a over restart", false),
            ("user:a read:a restart", false),
        ] {
            let log = log(&format!("{words} fail"));
            assert_eq!(waits_on(&log, log.last().unwrap()), told, "{words}");
        }
    }

    /// A team's lead out of quota: the wait is told once, and after a delivery so is each later turn that runs into
    /// it. Before one the goal waits, and nobody asked for a turn.
    #[test]
    fn a_turn_that_runs_into_the_wait_for_quota_again_is_told() {
        use janus_model::record::log::ev;
        let wait = |members: &[&str]| RanOut {
            key: "q".into(),
            agent: "a".into(),
            agent_name: "A".into(),
            members: members.iter().map(|m| m.to_string()).collect(),
            names: vec!["负责人".into(); members.len()],
            error: "usage limit".into(),
            at: 1,
        };
        let settled =
            || ev(EventKind::QuotaSettled, Actor::Janus, "").data(json!({ "key": "q", "to": "b", "automatic": true }));
        let of = |word: &str| match word {
            "delivered" => ev(EventKind::RunDelivered, Actor::Lead, ""),
            "prompt" => {
                ev(EventKind::SessionPrompt, Actor::Janus, "").to(Actor::Lead).data(json!({ "channel": "followup" }))
            }
            "wait" => wait(&["lead", "dev"]).event(),
            "theirs" => wait(&["dev"]).event(),
            "out" => {
                ev(EventKind::LeadFailed, Actor::Janus, "").data(json!({ "error": "usage limit", "next": "quota" }))
            }
            "settled" => settled(),
            other => panic!("{other}"),
        };
        for (words, told) in [
            ("delivered prompt wait", false),
            ("delivered prompt wait out prompt", true),
            ("delivered prompt wait out prompt out prompt", true),
            // Its session did not open for the second.
            ("delivered prompt wait out", true),
            // As older logs have it: the first turn left only the wait.
            ("delivered prompt wait prompt", true),
            ("prompt wait", false),
            ("prompt wait out prompt", false),
            // On the stand-in since.
            ("delivered prompt wait out settled prompt", false),
            ("delivered theirs prompt", false),
        ] {
            let events = words.split(' ').chain(["out"]).map(of).enumerate();
            let log: Vec<Event> = events
                .map(|(i, e)| Event { seq: i as i64 + 1, ..e.into_event("r1", janus_model::record::LogOwner::Run) })
                .collect();
            assert_eq!(ran_out_again(&log, log.last().unwrap()).is_some(), told, "{words}");
        }
        let lead_failed = |next: &str| message_kind(&event(EventKind::LeadFailed, json!({ "next": next })));
        assert_eq!(lead_failed("quota"), Some(TeamMessageKind::OutOfQuota));
        assert_eq!((lead_failed("person"), lead_failed("reopen")), (Some(TeamMessageKind::Failed), None));
    }

    /// A question or an approval someone else has first is not the person's yet; once it comes back to
    /// them it is told as any is.
    #[test]
    fn what_someone_else_was_asked_first_is_told_once_it_comes_back() {
        let kind = |k: EventKind, d: Value| message_kind(&event(k, d));
        let first = json!({ "key": "q1", "firstAsked": { "chat": "r-1", "name": "项目主控" } });
        assert_eq!(kind(EventKind::QuestionEscalated, first.clone()), None);
        assert_eq!(kind(EventKind::ApprovalRequested, first), None);
        let back = json!({ "key": "q1", "why": "unanswered", "name": "项目主控" });
        assert_eq!(kind(EventKind::QuestionReturned, back), Some(TeamMessageKind::Question));
        let back = json!({ "key": "a1", "why": "took_long", "name": "小林", "approval": true });
        assert_eq!(kind(EventKind::QuestionReturned, back), Some(TeamMessageKind::Approval));
        assert_eq!(kind(EventKind::ApprovalRequested, json!({ "key": "a1" })), Some(TeamMessageKind::Approval));
        assert_eq!(kind(EventKind::QuestionEscalated, json!({ "key": "q1" })), Some(TeamMessageKind::Question));
        assert!(RUN_KINDS.contains(&EventKind::QuestionReturned));
    }
}
