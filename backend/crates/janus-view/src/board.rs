//! The shared board's facts: what holds work up until someone acts (`open`). The results, handoffs
//! and decisions reach the app as the group's posts (`feed`). Facts only; `words` writes each
//! kind's title in the person's language.

use super::{Request, RequestKind, RunState, SubtaskShown, data, text, texts, truthy};
use janus_model::pending::{AgentName, Approval, InputMode, PauseCause, PendingFact, PendingKind, QuotaAsk};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::run::event_data::{AfterAttempt, LeadNext};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Which open item a fact is, as text: built from typed parts so two never share an id (a subtask id
/// holds letters, digits, `-` and `_` only). The person's own items keep the form the inbox
/// remembers a snooze or an ignore by.
enum PendingKey<'a> {
    Request { seq: i64, kind: &'a str },
    Loop(i64),
    LeadStall(i64),
    Paused(i64),
    QueueWait(i64),
    SeatWait(i64),
    Quota(i64),
    Conflict(i64),
    Split(&'a str, i64),
    Gap(i64),
    Stall(&'a str, i64),
    LeadQuestion(&'a str, i64),
    Failed(&'a str),
    Blocked(&'a str),
}

/// An open item of kind `kind` under key `key`, raised at `seq`; `you` when the person handles it.
fn fact(key: PendingKey<'_>, kind: PendingKind, seq: Option<i64>, you: bool) -> PendingFact {
    PendingFact::new(key.text(), kind, seq, you)
}

impl PendingKey<'_> {
    fn text(&self) -> String {
        match self {
            PendingKey::Request { seq, kind } => format!("o{seq}{kind}"),
            PendingKey::Loop(seq) => format!("oloop{seq}"),
            PendingKey::LeadStall(seq) => format!("olead{seq}"),
            PendingKey::Paused(seq) => format!("opaused{seq}"),
            PendingKey::QueueWait(seq) => format!("oqueue{seq}"),
            PendingKey::SeatWait(seq) => format!("oseat{seq}"),
            PendingKey::Quota(seq) => format!("oquota{seq}"),
            PendingKey::Conflict(seq) => format!("conflict:{seq}"),
            PendingKey::Split(subtask, seq) => format!("split:{subtask}:{seq}"),
            PendingKey::Gap(seq) => format!("gap:{seq}"),
            PendingKey::Stall(subtask, seq) => format!("stall:{subtask}:{seq}"),
            PendingKey::LeadQuestion(subtask, seq) => format!("lead_question:{subtask}:{seq}"),
            PendingKey::Failed(subtask) => format!("failed:{subtask}"),
            PendingKey::Blocked(subtask) => format!("blocked:{subtask}"),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct BoardFacts {
    pub pending: Vec<PendingFact>,
}

/// A `subtask.conflict`: two subtasks (or a subtask and the lead) changing the same files, or one stepping
/// on files another owns (`owned`).
#[derive(Clone, Debug)]
pub(super) struct Conflict {
    seq: i64,
    subtask: String,
    other: String,
    paths: Vec<String>,
    owned: bool,
    by_lead: bool,
}

impl Conflict {
    pub(super) fn of(e: &Event) -> Option<Conflict> {
        let d = data(e);
        Some(Conflict {
            seq: e.seq,
            subtask: e.subtask.clone()?,
            other: text(&d["other"]),
            paths: texts(&d["paths"]),
            owned: truthy(&d["owned"]),
            by_lead: truthy(&d["byLead"]),
        })
    }

    /// A shared edit that an overstep between the same two already covers says nothing more:
    /// the board and the conversation show only the overstep (TA-35).
    pub(super) fn covered(&self, all: &[Conflict]) -> bool {
        !self.owned
            && all.iter().any(|o| {
                o.owned
                    && o.by_lead == self.by_lead
                    && HashSet::from([&o.subtask, &o.other]) == HashSet::from([&self.subtask, &self.other])
                    && self.paths.iter().all(|p| o.paths.contains(p))
            })
    }
}

/// A notice for the person, as its event left it: the board words it from its data.
#[derive(Clone)]
pub(super) struct Notice {
    seq: i64,
    ts: i64,
    data: Value,
}

impl Notice {
    fn of(e: &Event) -> Notice {
        Notice { seq: e.seq, ts: e.ts, data: e.data.clone().unwrap_or(Value::Null) }
    }

    /// The open item it is, about `subtasks` and `members`.
    fn fact(&self, key: PendingKey<'_>, kind: PendingKind, subtasks: &[&str], members: &[&str]) -> PendingFact {
        let mut o = fact(key, kind, Some(self.seq), true).about(subtasks, members);
        o.ts = Some(self.ts);
        o.data = self.data.clone();
        o
    }
}

/// Janus's own pause of the run: the `run.paused` that began it, and each session that broke off
/// again while it held, once with its last failure (A7, D9). The later ones are on record only as
/// their failure (`attempt.failed` `next: paused`, `lead.failed` `next: pause`).
#[derive(Clone)]
pub(super) struct JanusPause {
    notice: Notice,
    pub(super) causes: Vec<PauseCause>,
}

impl JanusPause {
    fn add(&mut self, cause: PauseCause) {
        self.causes.retain(|c| !(c.member == cause.member && c.subtask == cause.subtask));
        self.causes.push(cause);
    }
}

/// What the board keeps while the events go by, besides the run's state.
#[derive(Clone, Default)]
pub(super) struct BoardFold {
    /// The watchdog's latest report per subtask, until the agent moves again or a new attempt starts.
    stalls: HashMap<String, (i64, String)>,
    /// The lead's own stall goes to the person: nobody else watches the lead.
    lead_stall: Option<Notice>,
    /// Janus's own pause of the run, until the person continues it or the run moves on; their
    /// own pause has none. A restart keeps it: the run waits on the person for the same reason.
    pub(super) janus_pause: Option<JanusPause>,
    /// The run has waited long on the queue, in this spell on it.
    queue_wait: Option<Notice>,
    /// Sessions that have waited long for an agent seat, by subtask (empty for the lead's) and
    /// member, until they have one.
    seat_waits: Vec<(String, String, Notice)>,
    /// A Loop's last wake: files it changed in its copy, or why it could not wake.
    loop_notice: Option<(i64, i64, PendingKind, String, Vec<String>)>,
    /// The event that said an Agent is out of quota, by the wait's key (`RunState::quota`).
    quota: HashMap<String, Notice>,
    conflicts: Vec<Conflict>,
    /// Collaborator split proposals waiting on the lead's decision.
    splits: HashMap<String, (i64, String)>,
    /// Finished results that disagree with what their subtask left in the working directory.
    gaps: HashMap<String, (i64, Vec<String>)>,
}

impl BoardFold {
    /// Fold one more event in; `st` is the run's state with it already applied.
    pub(super) fn apply(&mut self, st: &RunState, e: &Event) {
        let null = Value::Null;
        let d = e.data.as_ref().unwrap_or(&null);
        if let Some(subtask) = &e.subtask
            && self.stalls.contains_key(subtask)
            && (st.subtask(subtask).is_some_and(|t| t.member == e.actor) || e.kind() == EventKind::AttemptStarted)
        {
            self.stalls.remove(subtask);
        }
        // A lead stall has no "resolved" of its own besides the watchdog's: the lead moving again
        // is the resolution.
        if self.lead_stall.is_some() && e.actor() == Actor::Lead {
            self.lead_stall = None;
        }
        let subtask = e.subtask.clone().unwrap_or_default();
        match e.kind() {
            EventKind::SubtaskStalled => {
                if e.subtask.is_some() {
                    if truthy(&d["resolved"]) {
                        self.stalls.remove(&subtask);
                    } else {
                        self.stalls.insert(subtask, (e.seq, e.text.clone()));
                    }
                }
            }
            EventKind::LeadStalled => {
                self.lead_stall = (!truthy(&d["resolved"])).then(|| Notice::of(e));
            }
            EventKind::RunPaused if e.actor() == Actor::Janus => {
                let cause =
                    PauseCause { member: text(&d["member"]), subtask: text(&d["subtask"]), error: text(&d["error"]) };
                match &mut self.janus_pause {
                    // A log from before A7 paused again for each session.
                    Some(p) => p.add(cause),
                    None => self.janus_pause = Some(JanusPause { notice: Notice::of(e), causes: vec![cause] }),
                }
            }
            EventKind::RunPaused | EventKind::RunResumed => self.janus_pause = None,
            EventKind::AttemptFailed
                if d["next"].as_str().and_then(AfterAttempt::parse) == Some(AfterAttempt::Paused) =>
            {
                if let Some(p) = &mut self.janus_pause {
                    let member = st.subtask(&subtask).map(|t| t.member.clone()).unwrap_or_default();
                    p.add(PauseCause { member, subtask: subtask.clone(), error: text(&d["error"]) });
                }
            }
            EventKind::LeadFailed if LeadNext::of(d) == Some(LeadNext::Pause) => {
                if let Some(p) = &mut self.janus_pause {
                    p.add(PauseCause { member: "lead".into(), subtask: String::new(), error: text(&d["error"]) });
                }
            }
            EventKind::RunQueueWaited => self.queue_wait = Some(Notice::of(e)),
            // A new spell on the queue, or the run left it.
            EventKind::RunQueued | EventKind::RunRequeued | EventKind::RunStarting => self.queue_wait = None,
            EventKind::MemberSeatWaited => {
                let member = text(&d["member"]);
                self.seat_waits.retain(|(t, m, _)| !(*t == subtask && *m == member));
                if !truthy(&d["resolved"]) {
                    self.seat_waits.push((subtask.clone(), member, Notice::of(e)));
                }
            }
            // The session moved on from waiting, by its own word.
            EventKind::MemberStatus => {
                let member = e.actor.as_str();
                self.seat_waits.retain(|(t, m, _)| !(*t == subtask && m == member));
            }
            // A restart ended every wait; so did the run stopping, and one going on waits anew.
            EventKind::RunInterrupted
            | EventKind::RunFailed
            | EventKind::RunCancelled
            | EventKind::RunRoundStopped
            | EventKind::RunRecovered => self.seat_waits.clear(),
            EventKind::QuotaRanOut => {
                self.quota.insert(text(&d["key"]), Notice::of(e));
            }
            EventKind::LoopWoke => self.loop_notice = None,
            EventKind::LoopTouched => {
                self.loop_notice = Some((e.seq, e.ts, PendingKind::LoopTouched, e.text.clone(), texts(&d["files"])))
            }
            EventKind::LoopFailed => {
                // Why, as the system said it; the entry's title says what happened in the reader's language.
                self.loop_notice = Some((e.seq, e.ts, PendingKind::LoopFailed, text(&d["error"]), vec![]))
            }
            EventKind::SubtaskConflict => self.conflicts.extend(Conflict::of(e)),
            EventKind::SubtaskSplitRequested => {
                let reason = d["reason"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone());
                if e.subtask.is_some() {
                    self.splits.insert(subtask, (e.seq, reason));
                }
            }
            EventKind::QuestionAnswered => {
                self.splits.remove(&subtask);
            }
            EventKind::ResultAmended => {
                self.gaps.remove(&subtask);
            }
            EventKind::SubtaskSkippedByDecision => {
                self.splits.remove(&subtask);
            }
            EventKind::SubtaskReopened => {
                self.gaps.remove(&subtask);
                self.splits.remove(&subtask);
            }
            EventKind::SubtaskSucceeded => {
                self.splits.remove(&subtask);
                let gaps = texts(&d["traceGaps"]);
                if e.subtask.is_some() {
                    if gaps.is_empty() {
                        self.gaps.remove(&subtask);
                    } else {
                        self.gaps.insert(subtask, (e.seq, gaps));
                    }
                }
            }
            EventKind::UserMessage if e.actor() == Actor::Lead => {
                self.splits.remove(&subtask);
            }
            _ => {}
        }
        // A pause ends with a continue or the run moving on (`RecordStatus::holds_pause`); a
        // restart keeps Janus's, until the run is continued from where it stopped (D8).
        if !st.run.paused && st.run.status != Some(RecordStatus::Interrupted) {
            self.janus_pause = None;
        }
    }

    /// The board at this point, with `st` the run's state there.
    pub(super) fn facts(&self, st: &RunState) -> BoardFacts {
        let mut pending = self.yours(st);
        // The questions the chat that dispatched the run has are its to answer first.
        pending.extend(st.inbox.iter().filter(|r| r.first.is_some()).map(|r| request_fact(st, r)));
        self.lead_facts(st, &mut pending);
        pending.sort_by(|a, b| b.you.cmp(&a.you).then(b.seq.unwrap_or(0).cmp(&a.seq.unwrap_or(0))));
        BoardFacts { pending }
    }

    /// What waits on the person: the requests, a Loop's last wake that changed files or failed,
    /// an Agent out of quota, a lead that showed no sign of work, and a run or a session that has waited long for a slot
    /// or a seat.
    pub(super) fn yours(&self, st: &RunState) -> Vec<PendingFact> {
        let mut open: Vec<PendingFact> = st.waiting().map(|r| request_fact(st, r)).collect();
        for (wait, n) in st.quota.iter().filter_map(|w| Some((w, self.quota.get(&w.key)?))) {
            let members: Vec<&str> = wait.members.iter().map(String::as_str).collect();
            // Its members' subtasks that wait for them now.
            let held = |t: &&super::SubtaskView| wait.members.contains(&t.member) && t.status.is_waiting_to_start();
            let subtasks: Vec<&str> = st.subtasks.iter().filter(held).map(|t| t.id.as_str()).collect();
            let mut o = n.fact(PendingKey::Quota(n.seq), PendingKind::Quota, &subtasks, &members);
            o.who = members.first().copied().unwrap_or_default().to_string();
            o.decision = wait.key.clone();
            o.quota = Some(QuotaAsk {
                agent: AgentName { id: wait.agent.clone(), name: wait.agent_name.clone() },
                members: wait.names.clone(),
                ..QuotaAsk::default()
            });
            open.push(o);
        }
        if let Some((seq, ts, kind, says, files)) = &self.loop_notice {
            let mut o = fact(PendingKey::Loop(*seq), *kind, Some(*seq), true).about(&[], &["lead"]).says(says);
            o.lines = files.clone();
            o.ts = Some(*ts);
            open.push(o);
        }
        if let Some(n) = self.lead_stall.as_ref().filter(|_| st.run.active()) {
            open.push(n.fact(PendingKey::LeadStall(n.seq), PendingKind::LeadStall, &[], &["lead"]));
        }
        // Every session that broke off again, each with why (`data.causes`); one item for the
        // pause, under the key of the event that began it.
        if let Some(p) = &self.janus_pause {
            let n = &p.notice;
            let subtasks: Vec<&str> = p.causes.iter().map(|c| c.subtask.as_str()).filter(|t| !t.is_empty()).collect();
            let mut members: Vec<&str> = vec![];
            for c in &p.causes {
                if !members.contains(&c.member.as_str()) {
                    members.push(&c.member);
                }
            }
            let mut o = n.fact(PendingKey::Paused(n.seq), PendingKind::RunPaused, &subtasks, &members);
            o.who = members.first().copied().unwrap_or_default().to_string();
            o.data["causes"] = serde_json::json!(p.causes);
            if st.run.status == Some(RecordStatus::Interrupted) {
                o.data["interrupted"] = Value::Bool(true);
            }
            open.push(o);
        }
        if let Some(n) = self.queue_wait.as_ref().filter(|_| st.run.status == Some(RecordStatus::Queued)) {
            open.push(n.fact(PendingKey::QueueWait(n.seq), PendingKind::QueueWait, &[], &[]));
        }
        // A Solo has no goal: a Loop's session waits for a seat as a run's does.
        if !st.run.is_finished() {
            for (subtask, member, n) in &self.seat_waits {
                if !subtask.is_empty() && st.subtask(subtask).is_none_or(|t| t.status.is_ended()) {
                    continue;
                }
                let subtasks: &[&str] = if subtask.is_empty() { &[] } else { &[subtask] };
                let mut o = n.fact(PendingKey::SeatWait(n.seq), PendingKind::SeatWait, subtasks, &[member]);
                o.who = member.clone();
                open.push(o);
            }
        }
        open
    }

    /// Everything else that holds work up: the lead's to settle, not the person's.
    fn lead_facts(&self, st: &RunState, open: &mut Vec<PendingFact>) {
        let status = |subtask: &str| st.subtask(subtask).map(|t| t.status);
        let member = |subtask: &str| st.subtask(subtask).map(|t| t.member.clone()).unwrap_or_default();
        for c in self.conflicts.iter().filter(|c| !c.covered(&self.conflicts)) {
            let kind = if c.owned { PendingKind::Overstep } else { PendingKind::Conflict };
            let fact = if c.by_lead {
                if status(&c.subtask).is_none_or(SubtaskShown::is_ended) {
                    continue;
                }
                fact(PendingKey::Conflict(c.seq), kind, Some(c.seq), false)
                    .about(&[&c.subtask], &[&member(&c.subtask), "lead"])
            } else {
                let running = |t: &str| status(t) == Some(SubtaskShown::Running);
                if !(if c.owned { running(&c.subtask) } else { running(&c.subtask) || running(&c.other) }) {
                    continue;
                }
                fact(PendingKey::Conflict(c.seq), kind, Some(c.seq), false)
                    .about(&[&c.subtask, &c.other], &[&member(&c.subtask), &member(&c.other), "lead"])
            };
            let mut fact = fact;
            fact.other = c.other.clone();
            fact.by_lead = c.by_lead;
            fact.lines = c.paths.clone();
            open.push(fact);
        }
        let by_seq = |m: &HashMap<String, (i64, String)>| {
            let mut v: Vec<(String, i64, String)> = m.iter().map(|(k, (s, t))| (k.clone(), *s, t.clone())).collect();
            v.sort_by_key(|x| x.1);
            v
        };
        for (subtask, seq, says) in by_seq(&self.splits) {
            if status(&subtask).is_none_or(SubtaskShown::is_ended) {
                continue;
            }
            let o = fact(PendingKey::Split(&subtask, seq), PendingKind::SplitRequest, Some(seq), false);
            open.push(o.about(&[&subtask], &[&member(&subtask), "lead"]).says(says));
        }
        // Until the lead redoes or corrects the subtask, or the run is handed over.
        if !(st.run.is_done() || st.run.status == Some(RecordStatus::Cancelled)) {
            let mut gaps: Vec<_> = self.gaps.iter().collect();
            gaps.sort_by_key(|(_, (seq, _))| *seq);
            for (subtask, (seq, lines)) in gaps {
                if status(subtask) != Some(SubtaskShown::Succeeded) {
                    continue;
                }
                let mut o = fact(PendingKey::Gap(*seq), PendingKind::Trace, Some(*seq), false)
                    .about(&[subtask], &[&member(subtask), "lead"]);
                o.lines = lines.clone();
                open.push(o);
            }
        }
        for (subtask, seq, says) in by_seq(&self.stalls) {
            if status(&subtask) != Some(SubtaskShown::Running) {
                continue;
            }
            let o = fact(PendingKey::Stall(&subtask, seq), PendingKind::Stall, Some(seq), false);
            open.push(o.about(&[&subtask], &[&member(&subtask), "lead"]).says(says));
        }
        for t in st.subtasks.iter().filter(|t| t.status == SubtaskShown::WaitingForInput) {
            let Some(q) = t.question.as_ref().filter(|q| q.is_leads()) else { continue };
            let o = fact(PendingKey::LeadQuestion(&t.id, q.seq), PendingKind::LeadQuestion, Some(q.seq), false);
            open.push(o.about(&[&t.id], &[&t.member, "lead"]).says(&q.question));
        }
        for t in st.subtasks.iter().filter(|t| t.status == SubtaskShown::Failed) {
            let seq = t.attempts.last().map(|a| a.seq);
            let o = fact(PendingKey::Failed(&t.id), PendingKind::Failed, seq, false)
                .about(&[&t.id], &[&t.member, "lead"])
                .says(&t.error);
            open.push(o);
        }
        for t in st.subtasks.iter().filter(|t| t.status == SubtaskShown::Blocked) {
            let mut o = fact(PendingKey::Blocked(&t.id), PendingKind::Blocked, None, false)
                .about(&[&t.blocked_by, &t.id], &[&t.member, "lead"]);
            o.other = t.blocked_by.clone();
            open.push(o);
        }
    }
}

/// A request, as an open fact: who asks, what, and the answers one click gives.
pub(super) fn request_fact(st: &RunState, r: &Request) -> PendingFact {
    let t = r.subtask.as_deref().and_then(|id| st.subtask(id));
    let kind = match r.kind {
        RequestKind::Question => PendingKind::Question,
        RequestKind::Approval => PendingKind::Approval,
        RequestKind::Input => PendingKind::Input,
        RequestKind::Session => PendingKind::Session,
    };
    let who = t.map(|t| t.member.clone()).or_else(|| r.member.clone()).unwrap_or_default();
    let mut o = fact(PendingKey::Request { seq: r.seq, kind: r.kind.as_str() }, kind, Some(r.seq), r.first.is_none());
    o.subtasks = r.subtask.iter().cloned().collect();
    o.members = vec![if who.is_empty() { "lead".into() } else { who.clone() }];
    o.who = who;
    o.ts = Some(r.ts);
    o.decision = r.key.clone();
    if let Some(t) = t {
        o.subtask_title = t.title.clone();
    }
    o.recommend = text(&r.d["recommend"]);
    o.first = r.first.clone();
    o.returned = r.d["returned"].clone();
    if r.d["subagent"].is_object() {
        o.data = serde_json::json!({ "subagent": r.d["subagent"] });
    }
    match r.kind {
        RequestKind::Question if r.subtask.is_some() => {
            let q = t.and_then(|t| t.question.as_ref());
            o.options = Value::from(q.map(|q| q.options.clone()).unwrap_or_default());
            o.text = q.map(|q| q.question.clone()).unwrap_or_default();
        }
        RequestKind::Question => {
            o.question = text(&r.d["question"]);
            o.options = Value::from(texts(&r.d["options"]));
        }
        RequestKind::Approval => {
            o.options = r.d["options"].clone();
            let asks = Approval::of(&r.d);
            o.text = asks.plan.as_ref().map_or_else(|| asks.command.clone(), |p| janus_base::text::clip(p, 200));
            o.approval = Some(asks);
        }
        RequestKind::Input => {
            o.mode = InputMode::of(&r.d);
            o.text = text(&r.d["message"]);
        }
        RequestKind::Session => o.lead_stop = r.is_leads_turn().then(|| st.lead_stop()).flatten(),
    }
    if o.text.is_empty() {
        o.text = text(&r.d["reason"]);
    }
    o
}
