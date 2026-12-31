//! Who worked on what, when: one track for each member of a goal run (each clone is a member of its
//! own), the lead first, and on each its segments of work and of waiting. A collaborator's come from
//! its attempts, the lead's from its turns: a stretch inside `wait`, or at rest until the board
//! wakes it, is a gap, not work.
//!
//! What a member does now is read from the run's state after each event (`subtask_doing`,
//! `lead_doing`), by the rules the page's statuses follow; only the change is kept, so a long log
//! costs each event a look at the subtasks open then, and a view the number of segments.

use super::{RequestKind, RunState, SubtaskShown, SubtaskView, Words, text, turn_over};
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::text::{duration, joined_zh};
use janus_base::tr;
use janus_model::employee::hue::Hue;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::session::delivery::PromptChannel;
use janus_model::session::status::MemberStatus;
use janus_model::tools::{CalledTool, JanusTool};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

janus_base::wire_enum! {
    /// Where a segment stands. Work cut by a wait is `done` before it: how an attempt ended is on
    /// its last segment.
    pub enum SegmentState {
        Working = "working",
        /// Waits for the person, for the lead's answer or for a free seat; also once that is over.
        Waiting = "waiting",
        Done = "done",
        Failed = "failed",
        /// Stopped by the person, or dropped by the lead.
        Cancelled = "cancelled",
        /// Cut off with the service or the run; it may go on in a later segment.
        Interrupted = "interrupted",
    }
}

/// What a member waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wait {
    Approval,
    /// A form of its agent's.
    Form,
    /// The person's answer to a question.
    Answer,
    /// The person's next message: they hold the session, or its turn is over.
    Reply,
    /// The lead's answer to a collaborator's question.
    Lead,
    /// Whoever has its request before the person (`RunState::first_asked`).
    First,
    Seat,
}

impl Wait {
    fn on_person(self) -> bool {
        !matches!(self, Wait::Lead | Wait::First | Wait::Seat)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doing {
    Work,
    Wait(Wait),
}

/// What a stretch of the lead's is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LeadWork {
    #[default]
    Plan,
    Review,
    WrapUp,
    /// The whole goal, with nothing handed out.
    Alone,
    /// What the person wrote.
    Reply,
    /// What stopped bringing the result back (`run.merge_handed_back`).
    Merge,
}

/// What a segment is about.
#[derive(Clone, Debug, PartialEq)]
enum About {
    Lead(LeadWork),
    Subtask { id: String, attempt: Option<i64>, title: String },
}

#[derive(Clone, Debug)]
struct Piece {
    about: About,
    doing: Doing,
    start: i64,
    /// When it ended and, for work, how; `None` while it goes on.
    end: Option<(i64, SegmentState)>,
}

/// What the fold keeps for the tracks while the events go by.
#[derive(Clone, Debug, Default)]
pub(super) struct TimelineFold {
    /// Each member's pieces, in the order they started.
    tracks: BTreeMap<String, Vec<Piece>>,
    /// The subtasks with a piece going on, and the member whose track it is on.
    open: BTreeMap<String, String>,
    lead: LeadFold,
    /// The time of the event before.
    last: i64,
}

/// The lead's part of the fold: what its events say that the run's state does not keep.
#[derive(Clone, Debug)]
struct LeadFold {
    /// At rest: before its session opens, inside `wait`, after `wait` until something stirs it,
    /// and after a delivery.
    rests: bool,
    /// When the last `wait` came back: what it does next started there. None once its turn ended.
    back: Option<i64>,
    /// What its next piece is for.
    next: LeadWork,
    /// It handed out subtasks since the last delivery.
    planned: bool,
    /// How many of its pieces came before this round.
    round: usize,
}

impl Default for LeadFold {
    fn default() -> LeadFold {
        LeadFold { rests: true, back: None, next: LeadWork::Plan, planned: false, round: 0 }
    }
}

const LEAD: &str = "lead";

impl TimelineFold {
    /// Fold one more event in, already in `st`.
    pub(super) fn apply(&mut self, st: &RunState, e: &Event, d: &Value) {
        if st.run.kind.solo().is_some() {
            return;
        }
        let of = e.subtask.as_deref().filter(|t| st.subtask(t).is_some());
        let mut at_hand: Vec<String> = self.open.keys().cloned().collect();
        if let Some(t) = of.filter(|t| !self.open.contains_key(*t)) {
            at_hand.push(t.to_string());
        }
        for t in at_hand {
            self.sync_subtask(st, e, &t);
        }
        self.sync_lead(st, e, d, of.is_some());
        self.last = e.ts;
    }

    /// When what `e` ends ended. A run cut off with the service is found interrupted once the
    /// service is back: nothing went on meanwhile, so it ended with the last thing recorded.
    fn ends_at(&self, e: &Event) -> i64 {
        match e.kind() {
            EventKind::RunInterrupted | EventKind::RunRecovered => self.last,
            _ => e.ts,
        }
    }

    /// Bring subtask `id`'s piece to what the run's state says of it after `e`.
    fn sync_subtask(&mut self, st: &RunState, e: &Event, id: &str) {
        let Some(t) = st.subtask(id) else { return };
        let going = t.attempts.last().filter(|a| a.end.is_none());
        let doing = subtask_doing(st, t);
        let attempt = going.map(|a| a.n).or(e.attempt.filter(|_| e.subtask.as_deref() == Some(id)));
        if let Some(member) = self.open.get(id).cloned() {
            let piece = self.tracks.get(&member).and_then(|p| p.iter().rfind(|p| p.end.is_none() && p.is_of(id)));
            let same = piece.is_some_and(|p| {
                Some(p.doing) == doing
                    && matches!(&p.about, About::Subtask { attempt: n, .. } if going.is_none() || *n == attempt)
            });
            if same {
                return;
            }
            let how = match e.kind() {
                _ if doing.is_some() => SegmentState::Done,
                EventKind::AttemptFailed => SegmentState::Failed,
                EventKind::RunCancelled
                | EventKind::RunRoundStopped
                | EventKind::SubtaskSkippedByDecision
                | EventKind::SubtaskReopened => SegmentState::Cancelled,
                EventKind::RunInterrupted | EventKind::RunFailed | EventKind::RunRecovered => SegmentState::Interrupted,
                _ => SegmentState::Done,
            };
            self.close(&member, |p| p.is_of(id), self.ends_at(e), how);
            self.open.remove(id);
        }
        if let Some(doing) = doing {
            let about = About::Subtask { id: id.to_string(), attempt, title: t.title.clone() };
            self.tracks.entry(t.member.clone()).or_default().push(Piece { about, doing, start: e.ts, end: None });
            self.open.insert(id.to_string(), t.member.clone());
        }
    }

    /// Bring the lead's piece to what it does after `e`; `of_subtask`: the event is a subtask's.
    fn sync_lead(&mut self, st: &RunState, e: &Event, d: &Value, of_subtask: bool) {
        let lead = &mut self.lead;
        // Where a piece it starts now began.
        let mut start = e.ts;
        if !of_subtask {
            match lead_event(st, e, d) {
                LeadEvent::Rests { back } => {
                    lead.rests = true;
                    lead.back = back;
                    // What it does after handing out work, or after looking at the board, is
                    // about what came back.
                    if lead.planned {
                        lead.next = LeadWork::Review;
                    }
                }
                LeadEvent::Stirs(on) => {
                    if lead.rests && on == Some(LeadWork::Reply) {
                        lead.next = LeadWork::Reply;
                    }
                    lead.rests = false;
                }
                LeadEvent::Acts => {
                    if let Some(back) = lead.back.filter(|_| lead.rests) {
                        start = back;
                    }
                    lead.rests = false;
                }
                LeadEvent::Other => {}
            }
        }
        match e.kind() {
            EventKind::RunMergeHandedBack if d["stop"].is_string() => lead.next = LeadWork::Merge,
            EventKind::OrchestrationAccepted => {
                lead.planned = true;
                // What began as an answer to the person turned into work to hand out.
                if lead.next == LeadWork::Reply {
                    lead.next = LeadWork::Plan;
                    if let Some(p) = self.lead_piece() {
                        p.about = About::Lead(LeadWork::Plan);
                    }
                }
            }
            _ => {}
        }
        let doing = lead_doing(st, self.lead.rests, self.open.is_empty());
        let now = self.lead_piece().map(|p| p.doing);
        if now != doing {
            let how = match e.kind() {
                _ if doing.is_some() => SegmentState::Done,
                EventKind::LeadFailed | EventKind::RunFailed => SegmentState::Failed,
                EventKind::RunCancelled | EventKind::RunRoundStopped => SegmentState::Cancelled,
                EventKind::RunInterrupted | EventKind::RunRecovered => SegmentState::Interrupted,
                _ => SegmentState::Done,
            };
            self.close(LEAD, Piece::is_leads, self.ends_at(e), how);
            if let Some(doing) = doing {
                let about = About::Lead(self.lead.next);
                let pieces = self.tracks.entry(LEAD.into()).or_default();
                // Not before the last one ended.
                let after = pieces.iter().filter(|p| p.is_leads()).filter_map(|p| p.end).map(|(at, _)| at).max();
                let start = after.map_or(start, |at| start.max(at));
                pieces.push(Piece { about, doing, start, end: None });
            }
        }
        if e.kind() == EventKind::RunDelivered {
            self.delivered();
        }
    }

    /// The round is over: what its last piece was for shows only now.
    fn delivered(&mut self) {
        let planned = std::mem::take(&mut self.lead.planned);
        let mut round: Vec<&mut Piece> =
            self.tracks.get_mut(LEAD).into_iter().flatten().filter(|p| p.is_leads()).skip(self.lead.round).collect();
        self.lead.round += round.len();
        self.lead.next = LeadWork::Reply;
        if planned {
            if let Some(p) = round.iter_mut().rfind(|p| p.doing == Doing::Work) {
                p.about = About::Lead(LeadWork::WrapUp);
            }
        } else {
            for p in round.iter_mut().filter(|p| p.about == About::Lead(LeadWork::Plan)) {
                p.about = About::Lead(LeadWork::Alone);
            }
        }
    }

    fn lead_piece(&mut self) -> Option<&mut Piece> {
        self.tracks.get_mut(LEAD)?.iter_mut().rfind(|p| p.is_leads() && p.end.is_none())
    }

    /// End `member`'s piece going on that `which` picks, at `at`; one with no length says nothing.
    fn close(&mut self, member: &str, which: impl Fn(&Piece) -> bool, at: i64, how: SegmentState) {
        let Some(pieces) = self.tracks.get_mut(member) else { return };
        let Some(i) = pieces.iter().rposition(|p| p.end.is_none() && which(p)) else { return };
        if pieces[i].start >= at && how == SegmentState::Done {
            pieces.remove(i);
        } else {
            pieces[i].end = Some((at, how));
        }
    }
}

impl Piece {
    fn is_of(&self, subtask: &str) -> bool {
        matches!(&self.about, About::Subtask { id, .. } if id == subtask)
    }

    fn is_leads(&self) -> bool {
        matches!(self.about, About::Lead(_))
    }
}

/// What subtask `t`'s agent does now; none while no attempt goes on.
fn subtask_doing(st: &RunState, t: &SubtaskView) -> Option<Doing> {
    let phase = st.members.get(&t.member).map(|m| m.phase);
    if t.attempts.last().is_none_or(|a| a.end.is_some()) {
        // The attempt starts once its agent has a seat.
        let queued = phase == Some(MemberStatus::WaitingForSeat)
            && matches!(t.status, SubtaskShown::Pending | SubtaskShown::Ready | SubtaskShown::Assigned)
            && at_work(st);
        return queued.then_some(Doing::Wait(Wait::Seat));
    }
    // An attempt is ended by its own events, or with the service or the run.
    if matches!(st.run.status, Some(RecordStatus::Failed | RecordStatus::Interrupted | RecordStatus::Cancelled)) {
        return None;
    }
    if let Some(w) = asked(st, |r| r.subtask.as_deref() == Some(&t.id)) {
        return Some(Doing::Wait(w));
    }
    Some(match t.session {
        _ if st.first_asked(t).is_some() => Doing::Wait(Wait::First),
        _ if st.waits_on_lead(t) => Doing::Wait(Wait::Lead),
        Some(s) if s.idle => Doing::Wait(Wait::Reply),
        _ => Doing::Work,
    })
}

/// What the lead does now, at rest or not (`rests`); `alone`: no collaborator is at work.
fn lead_doing(st: &RunState, rests: bool, alone: bool) -> Option<Doing> {
    if !at_work(st) && !st.run.is_done() {
        return None;
    }
    let own = asked(st, |r| r.subtask.is_none() && r.member.as_deref() == Some(LEAD));
    if let Some(w @ (Wait::Approval | Wait::Form)) = own {
        return Some(Doing::Wait(w));
    }
    let turn = st.lead_turn();
    if turn.person && turn.idle {
        return Some(Doing::Wait(Wait::Reply));
    }
    if st.members.get(LEAD).is_some_and(|m| m.phase == MemberStatus::WaitingForSeat) {
        return Some(Doing::Wait(Wait::Seat));
    }
    if !rests {
        return Some(Doing::Work);
    }
    // Nothing else goes on until the person answers what the lead asked them.
    let asks = st.waiting().any(|r| r.kind == RequestKind::Question && r.subtask.is_none());
    (alone && asks && at_work(st)).then_some(Doing::Wait(Wait::Answer))
}

fn at_work(st: &RunState) -> bool {
    st.run.status.is_some_and(RecordStatus::is_active)
}

/// What the person was asked by the session `whose` picks, the most pressing first.
fn asked(st: &RunState, whose: impl Fn(&super::Request) -> bool) -> Option<Wait> {
    let mine = |kind| st.waiting().any(|r| r.kind == kind && whose(r));
    [(RequestKind::Approval, Wait::Approval), (RequestKind::Input, Wait::Form), (RequestKind::Question, Wait::Answer)]
        .into_iter()
        .find_map(|(kind, wait)| mine(kind).then_some(wait))
}

/// What an event outside any subtask says of the lead's work.
enum LeadEvent {
    /// It stops: inside `wait`, back from it with nothing done yet (`back`, when), its turn or its
    /// session over.
    Rests {
        back: Option<i64>,
    },
    /// Something was put into its session, or its session opened: it works from here, on what the
    /// person wrote for `Some(Reply)`.
    Stirs(Option<LeadWork>),
    /// It does something itself.
    Acts,
    Other,
}

fn lead_event(st: &RunState, e: &Event, d: &Value) -> LeadEvent {
    let by_lead = e.actor() == Actor::Lead;
    let to_lead = e.to() == Some(Actor::Lead);
    let waits = || CalledTool::of(&text(&d["tool"])).is(JanusTool::Wait);
    match e.kind() {
        EventKind::RunCreated
        | EventKind::RunDelivered
        | EventKind::RunFailed
        | EventKind::RunInterrupted
        | EventKind::RunCancelled
        | EventKind::RunRoundStopped
        | EventKind::RunRecovered
        | EventKind::LeadFailed
        | EventKind::SessionParked => LeadEvent::Rests { back: None },
        EventKind::MemberStatus if by_lead && turn_over(d) => LeadEvent::Rests { back: None },
        EventKind::MemberStatus if by_lead && d["session"].is_string() => LeadEvent::Stirs(None),
        EventKind::ToolStarted if by_lead && waits() => LeadEvent::Rests { back: None },
        // Told to rest, it does nothing after this either: only what it does next says it works.
        EventKind::ToolCompleted if by_lead && waits() => LeadEvent::Rests { back: Some(e.ts) },
        EventKind::SessionPrompt if to_lead && PromptChannel::of(d) == Some(PromptChannel::Followup) => {
            LeadEvent::Stirs(Some(LeadWork::Reply))
        }
        EventKind::SessionPrompt if to_lead => LeadEvent::Stirs(None),
        EventKind::MessageRouted if to_lead && super::delivery_of(d).is_some_and(|d| d.reached_turn()) => {
            let id = text(&d["id"]);
            let person = st.msgs.iter().rfind(|m| m.id == id).is_some_and(|m| m.by == Actor::User);
            LeadEvent::Stirs(person.then_some(LeadWork::Reply))
        }
        // An agent reports its calls of the `janus` server too, `wait` among them.
        EventKind::ToolStarted | EventKind::ToolCall if by_lead && d["mcp"]["server"] == "janus" => LeadEvent::Other,
        EventKind::ToolStarted | EventKind::ToolCall | EventKind::OrchestrationAccepted if by_lead => LeadEvent::Acts,
        _ => LeadEvent::Other,
    }
}

/// The run's tracks, as the app draws them (`RecordView::timeline`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    /// The axis: from when the run started to a little past now while it is at work, to where the
    /// work ended once it is not.
    pub from: i64,
    pub to: i64,
    /// Where now is while the run is at work, or the position a replay stands at.
    pub now: Option<i64>,
    /// Who is at work, in a sentence, beside the title.
    pub line: String,
    pub ticks: Vec<Tick>,
    /// Where nobody worked for long, in order: the axis is drawn shorter there.
    pub gaps: Vec<Gap>,
    pub tracks: Vec<Track>,
}

/// A mark on the axis: how long after the start.
#[derive(Clone, Debug, Serialize)]
pub struct Tick {
    pub at: i64,
    pub label: String,
}

/// A long stretch in which nobody worked, whatever anyone waited for.
#[derive(Clone, Debug, Serialize)]
pub struct Gap {
    pub from: i64,
    pub to: i64,
    /// How much of the axis it takes, in the milliseconds the rest is drawn by.
    pub shown: i64,
    /// How long it was, in words.
    pub label: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Track {
    pub member: String,
    pub name: String,
    pub person: Person,
    /// What its Agent is (`codex`, `claude`).
    pub kind: String,
    pub segments: Vec<Segment>,
}

/// A member's tile.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Person {
    pub hue: Hue,
    /// The hash of its digital employee's picture as it is now; empty shows a silhouette.
    pub avatar: String,
    /// The digital employee it was made from, whose picture that is.
    pub employee: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    /// None for the lead's own work.
    pub subtask: Option<String>,
    pub attempt: Option<i64>,
    pub title: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub state: SegmentState,
    /// The state in the reader's words and colour: what a wait is for, too.
    pub pill: Pill,
}

/// When and how a view is worked out.
pub(super) struct At {
    /// The run is in the service's memory.
    pub live: bool,
    /// A past position, where the last event is now.
    pub replaying: bool,
    pub now: i64,
}

/// The axis shows at least this much while the run is at work, so a first minute does not fill it.
const SHORTEST: i64 = 150_000;

/// Nobody at work for less than this is never drawn shorter.
const LONG_IDLE: i64 = 600_000;

impl TimelineFold {
    /// The tracks for the reader; none for a record that is no goal run, or before it starts.
    pub(super) fn view(&self, st: &RunState, words: &Words, at: &At) -> Option<Timeline> {
        if st.run.kind.solo().is_some() || st.run.start == 0 {
            return None;
        }
        let from = st.run.start;
        let now = if at.replaying { st.run.now } else { at.now.max(st.run.now) };
        // Without the service nothing goes on: what the log leaves open was cut off with it.
        let cut = (!at.live && !at.replaying).then_some(st.run.now);
        let going = cut.is_none() && (at_work(st) || self.tracks.values().flatten().any(|p| p.end.is_none()));
        let last = self.tracks.values().flatten().map(|p| p.end.map_or(cut.unwrap_or(now), |(at, _)| at)).max();
        let end = if going { now } else { last.unwrap_or(st.run.now).max(from + 1000) };
        let gaps = gaps(from, end, &self.work(cut.unwrap_or(now)), words.lang);
        let to = match drawn(from, end, &gaps) {
            long if going => end + (long / 10).max(SHORTEST - long),
            _ => end,
        };
        // One who left is there for what they did.
        let shown = |id: &String| !st.left.contains(id) || self.tracks.contains_key(id);
        let members = words.members.iter().map(|(id, _)| id).filter(|id| shown(id));
        let mut tracks: Vec<Track> = members.map(|id| self.track(id, st, words, cut)).collect();
        // The lead is first in every snapshot; members only the log names come last.
        let known = |id: &str| words.members.iter().any(|(m, _)| m == id);
        tracks.extend(self.tracks.keys().filter(|id| !known(id)).map(|id| self.track(id, st, words, cut)));
        Some(Timeline {
            from,
            to,
            now: going.then_some(now),
            line: self.line(st, words, now, cut),
            ticks: ticks(from, to, &gaps),
            gaps,
            tracks,
        })
    }

    fn track(&self, id: &str, st: &RunState, words: &Words, cut: Option<i64>) -> Track {
        let l = words.lang;
        let pieces = self.tracks.get(id).map(Vec::as_slice).unwrap_or_default();
        let segments = pieces
            .iter()
            .map(|p| {
                let end = p.end.or(cut.map(|at| (at.max(p.start), SegmentState::Interrupted)));
                let state = match (p.doing, end) {
                    (Doing::Wait(_), _) => SegmentState::Waiting,
                    (Doing::Work, None) => SegmentState::Working,
                    (Doing::Work, Some((_, how))) => how,
                };
                let (subtask, attempt, title) = match &p.about {
                    About::Lead(work) => (None, None, lead_title(*work, l).to_string()),
                    About::Subtask { id, attempt, title } => (Some(id.clone()), *attempt, title.clone()),
                };
                let started_at = p.start;
                let ended_at = end.map(|(at, _)| at);
                let mut pill = pill(p.doing, state, l);
                // Whom it waits for, as long as it does.
                let now = subtask.as_deref().filter(|_| p.doing == Doing::Wait(Wait::First) && ended_at.is_none());
                if let Some((first, kind)) = now.and_then(|id| st.first_asked(st.subtask(id)?)) {
                    pill.text = super::asked::waits_for(first.called(l), kind, l);
                }
                Segment { subtask, attempt, title, started_at, ended_at, state, pill }
            })
            .collect();
        let person = words.person(id);
        Track { member: id.to_string(), name: words.name(id), person, kind: words.kind(id), segments }
    }

    /// Who is at work now, or how much work it was.
    fn line(&self, st: &RunState, words: &Words, now: i64, cut: Option<i64>) -> String {
        let l = words.lang;
        let doing = |which: &dyn Fn(Doing) -> bool| -> Vec<&str> {
            let on = |p: &Piece| cut.is_none() && p.end.is_none() && which(p.doing);
            self.tracks.iter().filter(|(_, ps)| ps.iter().any(on)).map(|(id, _)| id.as_str()).collect()
        };
        let working = doing(&|d| d == Doing::Work);
        let waiting = doing(&|d| matches!(d, Doing::Wait(w) if w.on_person())).len();
        let paused = st.run.paused && at_work(st);
        let mut line = match working.as_slice() {
            [] if paused => l.pick("已暂停", "Paused").to_string(),
            [_, ..] if paused => {
                let n = working.len();
                tr!(l, "已暂停，{n} 个人在做完手上的", "Paused; {n} finishing what they are on")
            }
            [one] => {
                let who = words.name(one);
                tr!(l, "{}", "{} is working", l.pick(&joined_zh(&[&who, "在做"]), &who))
            }
            [_, ..] => {
                let n = working.len();
                tr!(l, "{n} 个人同时在做", "{n} people working at once")
            }
            [] if waiting > 0 => String::new(),
            [] if at_work(st) && cut.is_none() => match self.tracks.is_empty() {
                true => l.pick("还没有人开始", "Nobody has started yet").into(),
                false => l.pick("现在没有人在做", "Nobody is working now").into(),
            },
            [] => self.worked(cut.unwrap_or(now), l),
        };
        if waiting > 0 {
            let waits = match waiting {
                1 => l.pick("1 个人在等你", "1 waiting for you").to_string(),
                n => tr!(l, "{n} 个人在等你", "{n} waiting for you"),
            };
            line = if line.is_empty() { waits } else { format!("{line}{}{waits}", l.pick("，", ", ")) };
        }
        line
    }

    /// How many worked, and for how long somebody did: time several worked at once counts once.
    fn worked(&self, now: i64, l: Lang) -> String {
        let people = self.tracks.values().filter(|ps| ps.iter().any(|p| p.doing == Doing::Work)).count();
        let took = duration(self.work(now).iter().map(|(start, end)| end - start).sum(), l);
        match people {
            0 => l.pick("没有人开始做", "Nobody started").into(),
            1 => tr!(l, "1 个人做了 {took}", "1 person worked for {took}"),
            n => tr!(l, "{n} 个人一共做了 {took}", "{n} people worked for {took} in all"),
        }
    }

    /// When somebody worked, up to `now`: the stretches in order, none touching the next.
    fn work(&self, now: i64) -> Vec<(i64, i64)> {
        let work = self.tracks.values().flatten().filter(|p| p.doing == Doing::Work);
        let mut all: Vec<(i64, i64)> = work.map(|p| (p.start, p.end.map_or(now, |(at, _)| at))).collect();
        all.sort_unstable();
        let mut apart: Vec<(i64, i64)> = vec![];
        for (start, end) in all {
            match apart.last_mut() {
                Some(last) if start <= last.1 => last.1 = last.1.max(end),
                _ => apart.push((start, end)),
            }
        }
        apart
    }
}

fn lead_title(work: LeadWork, l: Lang) -> &'static str {
    match work {
        LeadWork::Plan => l.pick("规划", "Planning"),
        LeadWork::Review => l.pick("看结果", "Reviewing results"),
        LeadWork::WrapUp => l.pick("收尾", "Wrapping up"),
        LeadWork::Alone => l.pick("自己做", "Doing it alone"),
        LeadWork::Reply => l.pick("处理你的消息", "Working on your message"),
        LeadWork::Merge => l.pick("处理合并", "Sorting out the merge"),
    }
}

fn pill(doing: Doing, state: SegmentState, l: Lang) -> Pill {
    let (text, tone) = match (doing, state) {
        (Doing::Wait(w), _) => {
            let text = match w {
                Wait::Approval => l.pick("等你审批", "Needs approval"),
                Wait::Form => l.pick("等你输入", "Needs input"),
                Wait::Answer => l.pick("等你回答", "Waiting for your answer"),
                Wait::Reply => l.pick("等你的消息", "Waiting for your message"),
                Wait::Lead => super::words::lead_answers(l),
                Wait::First => l.pick("等回答", "Waiting for an answer"),
                Wait::Seat => l.pick("等空位", "Waiting for a Seat"),
            };
            (text, if w.on_person() { Tone::Amber } else { Tone::Gray })
        }
        (_, SegmentState::Working | SegmentState::Waiting) => (l.pick("干活中", "Working"), Tone::Blue),
        (_, SegmentState::Done) => (l.pick("做完", "Done"), Tone::Green),
        (_, SegmentState::Failed) => (l.pick("失败", "Failed"), Tone::Red),
        (_, SegmentState::Cancelled) => (l.pick("已取消", "Cancelled"), Tone::Gray),
        (_, SegmentState::Interrupted) => (l.pick("中断", "Interrupted"), Tone::Gray),
    };
    Pill { text: text.into(), tone }
}

/// Where nobody worked between `from` and `end` for so long that it would leave the work (`work`)
/// too little of the axis. Each takes a tenth of what the rest does, less when there are many.
fn gaps(from: i64, end: i64, work: &[(i64, i64)], l: Lang) -> Vec<Gap> {
    let long = LONG_IDLE.max(work.iter().map(|(start, end)| end - start).sum::<i64>() / 4);
    let ends = std::iter::once(from).chain(work.iter().map(|w| w.1));
    let starts = work.iter().map(|w| w.0).chain([end]);
    let idle: Vec<(i64, i64)> = ends.zip(starts).filter(|(from, to)| to - from > long).collect();
    let rest = end - from - idle.iter().map(|(from, to)| to - from).sum::<i64>();
    let each = (rest / 10).min(rest * 2 / 5 / (idle.len() as i64).max(1)).max(10_000);
    idle.into_iter()
        .map(|(from, to)| Gap { from, to, shown: each.min(to - from), label: idle_for(to - from, l) })
        .collect()
}

/// How long nobody worked, no finer than it matters: minutes, then hours, past three days days.
fn idle_for(ms: i64, l: Lang) -> String {
    let of = |unit: i64| (ms + unit * 30_000) / (unit * 60_000);
    match of(1) {
        n @ 0..60 => tr!(l, "空闲 {n} 分", "{n} min idle"),
        60..4320 => {
            let n = of(60);
            tr!(l, "空闲 {n} 小时", "{n} hr idle")
        }
        _ => {
            let n = of(1440);
            tr!(l, "空闲 {n} 天", "{n} days idle")
        }
    }
}

/// How long the axis from `from` to `to` is as drawn.
fn drawn(from: i64, to: i64, gaps: &[Gap]) -> i64 {
    to - from - gaps.iter().map(|g| g.to - g.from - g.shown).sum::<i64>()
}

/// The marks between `from` and `to`, none inside a gap: even steps people count time in, at most
/// eight to the length of the axis as drawn.
fn ticks(from: i64, to: i64, gaps: &[Gap]) -> Vec<Tick> {
    const STEPS: [i64; 13] = [10, 30, 60, 120, 300, 600, 1200, 1800, 3600, 7200, 14_400, 21_600, 43_200];
    let span = drawn(from, to, gaps);
    let step = STEPS.iter().map(|s| s * 1000).find(|s| span / s <= 8);
    // Past four days, whole days, as many as it takes.
    let step = step.unwrap_or_else(|| (span / 8 / 86_400_000 + 1) * 86_400_000);
    let starts = std::iter::once(from).chain(gaps.iter().map(|g| g.to));
    let ends = gaps.iter().map(|g| g.from).chain([to]);
    let marks = starts.zip(ends).flat_map(|(start, end)| (start - from + step - 1) / step..=(end - from) / step);
    marks.map(|i| Tick { at: from + i * step, label: elapsed(i * step, to - from) }).collect()
}

/// `ms` after the start as a clock counts it, with hours once the whole time (`span`) has any.
fn elapsed(ms: i64, span: i64) -> String {
    let s = ms / 1000;
    match span >= 3_600_000 {
        true => format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60),
        false => format!("{:02}:{:02}", s / 60, s % 60),
    }
}
