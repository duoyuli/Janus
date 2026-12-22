//! Having someone find fault with the work before it is delivered, round after round, until nothing
//! is left to fix: where that stands (`Critiques`), read from the run's events, and what comes next
//! (`Critiques::next`). The orchestrator folds every event in as it writes it and again after a
//! restart, so both answer the same.
//!
//! A round is a subtask Janus puts on the board (`SubtaskDef::critique`), about the whole run's
//! work or, for a subtask the lead asked to have critiqued (`SubtaskDef::critiqued`), about that
//! one's. The two are counted apart (`Scope`).

use crate::record::events::EventKind;
use crate::record::log::Event;
use crate::run::issues::{Issue, Issues};
use janus_base::lang::Lang;
use janus_base::wire_enum;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// The most rounds before one delivery.
pub const MAX_ROUNDS: i64 = 5;

/// Which round a critique's subtask is, and what it looks at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Critique {
    pub round: i64,
    /// The subtask it is about; none for the whole run's work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// What a round looks at: the whole run's work (`None`), or one subtask's.
pub type Scope<'a> = Option<&'a str>;

wire_enum! {
    /// Why a delivery's work went without a critique, or without one more after its last change
    /// (`run.delivered` `data.critique.missing`).
    pub enum Missing {
        /// The person ended the lead's turn, or its session was gone.
        LeadGone = "lead_gone",
        /// Nobody handed one in, twice.
        Failed = "failed",
        /// The person ended the critique in its session.
        Skipped = "skipped",
        /// Changed after the last round there was.
        ChangedSince = "changed_since",
    }
}

impl Missing {
    pub fn words(self, lang: Lang) -> &'static str {
        match self {
            Missing::LeadGone => lang.pick("这次交付没有人挑错", "Nobody critiqued this delivery"),
            Missing::Failed => {
                lang.pick("挑错没有做成，这次交付没有人挑错", "The critique failed, so nobody critiqued this delivery")
            }
            Missing::Skipped => lang.pick("你提前结束了挑错", "You ended the critique early"),
            Missing::ChangedSince => {
                lang.pick("最后一次改动之后没有再挑错", "Nobody critiqued it again after its last change")
            }
        }
    }
}

/// What a delivery's result was at one moment: its files (`Runs::files_print`) and the last
/// artifact published. Two equal ones are the same result.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct Mark {
    files: String,
    artifact: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Reported,
    Skipped,
    Failed,
}

#[derive(Clone, Debug)]
struct Round {
    /// Its subtask.
    id: String,
    target: Option<String>,
    opened: i64,
    mark: Mark,
    /// Where the result as it was then is kept, for a run in a worktree.
    version: Option<String>,
    same_kind: bool,
    end: Option<End>,
    /// How many issues were left to fix when it ended.
    left: usize,
    sent: bool,
    /// The lead got some of them.
    to_lead: bool,
    /// It alone did: its reply comes after its own changes.
    lead_alone: bool,
    stalled: bool,
    settled: bool,
}

/// What comes next in a scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Its critique is under way, or what it sent back is.
    Wait,
    /// Round `n` starts.
    Critique(i64),
    /// What is left to fix goes to whoever did it.
    SendBack,
    /// Two rounds in a row left as much to fix as the one before: the lead decides.
    Stalled,
    /// The work changed since the lead wrote its conclusion: it writes it again.
    Settle,
    /// Nothing more comes of it.
    Done,
}

/// Where a run's critiques stand.
#[derive(Clone, Debug, Default)]
pub struct Critiques {
    pub issues: Issues,
    /// Since the last delivery.
    rounds: Vec<Round>,
    /// The result as it was delivered last, or as the run started: nothing changed while it is so.
    /// None when it was not recorded.
    base: Option<Mark>,
    /// The last artifact published, and the last one before the round began.
    artifact: i64,
    base_artifact: i64,
    /// When each subtask last succeeded.
    succeeded: HashMap<String, i64>,
    delivered: i64,
}

impl Critiques {
    pub fn of(events: &[Event]) -> Critiques {
        let mut all = Critiques::default();
        events.iter().for_each(|e| all.read(e));
        all
    }

    /// Take in event `e`.
    pub fn read(&mut self, e: &Event) {
        self.issues.read(e);
        let d = e.data.as_ref().unwrap_or(&Value::Null);
        let files = || d["outcome"].as_str().map(str::to_owned);
        match e.kind() {
            EventKind::ArtifactPublished if e.published_work() => self.artifact = e.seq,
            EventKind::RunCreated | EventKind::RunCrew | EventKind::RunDelivered => {
                self.base = files().map(|files| Mark { files, artifact: self.artifact });
                self.base_artifact = self.artifact;
                self.rounds.clear();
                self.delivered = e.seq;
            }
            // The merge that came with it may have moved the files on: what changes from here on is
            // told from what it brought back (`changed`).
            EventKind::RunMerged => self.base = None,
            EventKind::RunAccepted if d["result"].is_string() => self.base = None,
            EventKind::CritiqueOpened => {
                let Some(def) = d["subtasks"].get(0) else { return };
                self.rounds.push(Round {
                    id: def["id"].as_str().unwrap_or_default().to_string(),
                    target: def["critique"]["target"].as_str().map(str::to_owned),
                    opened: e.seq,
                    mark: Mark { files: files().unwrap_or_default(), artifact: self.artifact },
                    version: d["version"].as_str().map(str::to_owned),
                    same_kind: d["sameKind"] == true,
                    end: None,
                    left: 0,
                    sent: false,
                    to_lead: false,
                    lead_alone: false,
                    stalled: false,
                    settled: false,
                });
            }
            EventKind::SubtaskSucceeded | EventKind::SubtaskFailed => {
                let Some(id) = e.subtask.as_deref() else { return };
                let done = e.kind() == EventKind::SubtaskSucceeded;
                if done {
                    self.succeeded.insert(id.to_string(), e.seq);
                }
                let end = match done {
                    true if d["skipped"] == true => End::Skipped,
                    true => End::Reported,
                    false => End::Failed,
                };
                self.end_round(id, end);
            }
            EventKind::IssueSentBack | EventKind::CritiqueStalled | EventKind::CritiqueSettled => {
                let id = d["critique"].as_str().unwrap_or_default();
                let Some(r) = self.rounds.iter_mut().rfind(|r| r.id == id) else { return };
                match e.kind() {
                    EventKind::IssueSentBack => {
                        r.sent = true;
                        let some = |k: &str| d[k].as_array().is_some_and(|a| !a.is_empty());
                        r.to_lead = some("lead");
                        r.lead_alone = r.to_lead && !some("subtasks");
                    }
                    EventKind::CritiqueStalled => r.stalled = true,
                    _ => r.settled = true,
                }
            }
            _ => {}
        }
    }

    fn end_round(&mut self, id: &str, end: End) {
        let Some(i) = self.rounds.iter().rposition(|r| r.id == id) else { return };
        let left = self.to_fix(self.rounds[i].target.as_deref()).count();
        let r = &mut self.rounds[i];
        r.end = Some(end);
        r.left = left;
    }

    /// The lead was handed issues to deal with: what it changes meanwhile is what it was asked to.
    pub fn with_lead(&self) -> bool {
        self.rounds(None).next_back().is_some_and(|r| r.to_lead || r.stalled)
    }

    /// The issues of `scope` somebody is to deal with.
    pub fn to_fix<'a>(&'a self, scope: Scope<'a>) -> impl Iterator<Item = &'a Issue> {
        self.open_in(scope).filter(|i| i.to_fix())
    }

    /// The open issues of `scope`: a subtask's are the ones about it.
    pub fn open_in<'a>(&'a self, scope: Scope<'a>) -> impl Iterator<Item = &'a Issue> {
        self.issues.open().filter(move |i| scope.is_none() || i.subtask.as_deref() == scope)
    }

    fn rounds<'a>(&'a self, scope: Scope<'a>) -> impl DoubleEndedIterator<Item = &'a Round> {
        self.rounds.iter().filter(move |r| r.target.as_deref() == scope)
    }

    /// The last critique of `scope` since the last delivery.
    pub fn last<'a>(&'a self, scope: Scope<'a>) -> Option<&'a str> {
        self.rounds(scope).next_back().map(|r| r.id.as_str())
    }

    /// Where the log stood when the last critique of `scope` since the last delivery opened.
    pub fn last_opened(&self, scope: Scope<'_>) -> Option<i64> {
        self.rounds(scope).next_back().map(|r| r.opened)
    }

    /// Each critique since the last delivery whose result as it then was is kept, and where.
    pub fn versions(&self) -> impl Iterator<Item = (&str, &str)> {
        self.rounds.iter().filter_map(|r| Some((r.id.as_str(), r.version.as_deref()?)))
    }

    /// Whether what a delivery would bring is as `mark` has it, its files being `files` now.
    fn moved(&self, files: &str, mark: &Mark) -> bool {
        mark.files != files || mark.artifact != self.artifact
    }

    /// Whether the result changed since the last delivery (since the run started, before the
    /// first), its files being `files` now; `start` is what they were then when it was not recorded.
    pub fn changed(&self, files: &str, start: impl FnOnce() -> String) -> bool {
        match &self.base {
            Some(base) => self.moved(files, base),
            None => self.moved(files, &Mark { files: start(), artifact: self.base_artifact }),
        }
    }

    /// Whether the lead's last conclusion is about the result as it is now: it wrote one before
    /// the first round, whenever it was asked to again, and with what only it was to fix.
    fn concluded(&self, files: &str) -> bool {
        let (mut wrote, mut fresh) = (None, true);
        for r in self.rounds(None) {
            if fresh {
                wrote = Some(&r.mark);
            }
            fresh = r.settled || r.stalled || r.lead_alone;
        }
        fresh || wrote.is_none_or(|mark| !self.moved(files, mark))
    }

    /// Where the log stood when the lead had written its last conclusion.
    pub fn concluded_at(&self) -> i64 {
        let (mut at, mut fresh) = (0, true);
        for r in self.rounds(None) {
            if fresh {
                at = r.opened;
            }
            fresh = r.settled || r.stalled || r.lead_alone;
        }
        at
    }

    /// Whether the last three rounds with nothing decided between them left ever as much to fix.
    fn stagnant(&self, scope: Scope<'_>) -> bool {
        let mut left: Vec<usize> = vec![];
        for r in self.rounds(scope).rev().take_while(|r| !r.stalled) {
            if r.end == Some(End::Reported) {
                left.push(r.left);
            }
        }
        matches!(left[..], [c, b, a, ..] if c > 0 && a <= b && b <= c)
    }

    /// What comes next in `scope`, once nothing in it is at work. `files` is what the files are
    /// now. Only called with work to critique: a subtask that succeeded, or a changed result.
    // @project-doc docs/domains/20261031-run_lifecycle.md#critique_rounds
    pub fn next(&self, scope: Scope<'_>, files: &str) -> Step {
        let Some(last) = self.rounds(scope).next_back() else { return Step::Critique(1) };
        let count = self.rounds(scope).count() as i64;
        let moved = match scope {
            Some(target) => self.succeeded.get(target).is_some_and(|at| *at > last.opened),
            None => self.moved(files, &last.mark),
        };
        let again = if count < MAX_ROUNDS { Some(Step::Critique(count + 1)) } else { None };
        // The lead's conclusion is the whole result's, never one subtask's.
        let over = || match scope.is_some() || self.concluded(files) {
            true => Step::Done,
            false => Step::Settle,
        };
        match last.end {
            None => return Step::Wait,
            Some(End::Skipped) => return over(),
            Some(End::Failed) => {
                let twice = self.rounds(scope).rev().nth(1).is_some_and(|r| r.end == Some(End::Failed));
                return if twice { over() } else { again.unwrap_or_else(over) };
            }
            Some(End::Reported) => {}
        }
        if self.to_fix(scope).next().is_none() {
            return if moved { again.unwrap_or_else(over) } else { over() };
        }
        if last.sent {
            // Whoever a subtask's issues went to may still be about to start; its new result says
            // when. The whole result is looked at again as it is: they may have been wrong.
            return if scope.is_some() && !moved { Step::Wait } else { again.unwrap_or_else(over) };
        }
        if last.stalled || last.settled {
            return match (moved, scope) {
                (true, _) => again.unwrap_or_else(over),
                (false, Some(_)) => Step::Wait,
                (false, None) => Step::Done,
            };
        }
        if count >= MAX_ROUNDS {
            over()
        } else if self.stagnant(scope) {
            Step::Stalled
        } else {
            Step::SendBack
        }
    }

    /// Whether what waits on `target` may start: it succeeded, and its critique is over.
    pub fn over(&self, target: &str) -> bool {
        match self.delivered_with(target) {
            true => self.to_fix(Some(target)).next().is_none(),
            false => self.next(Some(target), "") == Step::Done,
        }
    }

    /// `target` last succeeded before the last delivery: nothing looks at it again by itself.
    fn delivered_with(&self, target: &str) -> bool {
        self.succeeded.get(target).is_some_and(|at| *at <= self.delivered)
    }

    /// Whether `target`'s critique goes on by itself: a round to start, one under way, or issues
    /// to send back. Not once it waits for the lead to decide.
    pub fn going_on(&self, target: &str) -> bool {
        if self.delivered_with(target) {
            return false;
        }
        match self.next(Some(target), "") {
            Step::Done => false,
            Step::Wait => self.rounds(Some(target)).next_back().is_some_and(|r| r.end.is_none()),
            Step::Critique(_) | Step::SendBack | Step::Stalled | Step::Settle => true,
        }
    }

    /// What a delivery says of its critiques: how many rounds there were, whether those who
    /// critiqued ran on the same kind of agent as those who did the work, and what is missing.
    pub fn summary(&self, files: &str, changed: bool) -> Summary {
        let of = |scope| self.rounds(scope).next_back();
        let missing = match of(None) {
            None if changed => Some(Missing::LeadGone),
            None => None,
            Some(r) => match r.end {
                None => Some(Missing::LeadGone),
                Some(End::Failed) => Some(Missing::Failed),
                Some(End::Skipped) => Some(Missing::Skipped),
                Some(End::Reported) if self.moved(files, &r.mark) => Some(Missing::ChangedSince),
                Some(End::Reported) => None,
            },
        };
        Summary { rounds: self.rounds(None).count(), same_kind: self.rounds(None).any(|r| r.same_kind), missing }
    }
}

/// What a delivery says of its critiques (`run.delivered` `data.critique`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub rounds: usize,
    pub same_kind: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<Missing>,
}

impl Summary {
    /// What delivery `d` (`run.delivered`) says of its critiques; none for a result that did not
    /// change and that nobody looked at.
    pub fn of(d: &Value) -> Option<Summary> {
        Summary::deserialize(&d["critique"]).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{Log, ev};
    use serde_json::json;

    /// A run's log as the loop writes it.
    #[derive(Default)]
    struct Loop {
        log: Log,
        rounds: usize,
        issues: usize,
    }

    impl Loop {
        fn started() -> Loop {
            let mut l = Loop::default();
            l.log.add(ev("run.created").data(json!({ "outcome": "f0" })));
            l
        }

        fn add(&mut self, kind: &str, data: Value) {
            self.log.add(ev(kind).data(data));
        }

        fn open(&mut self, files: &str, target: Option<&str>) {
            self.rounds += 1;
            let id = format!("C{}", self.rounds);
            let def = json!({ "id": id, "critique": { "round": 1, "target": target } });
            self.add("critique.opened", json!({ "subtasks": [def], "outcome": files }));
        }

        fn done(&mut self, kind: &str, data: Value) {
            let id = format!("C{}", self.rounds);
            self.log.add(ev(kind).subtask(&id).data(data));
        }

        /// A round over files `files` that finds the issues earlier ones left gone, and `n` new ones.
        fn round(&mut self, files: &str, n: usize) {
            self.open(files, None);
            for i in self.now().issues.open().map(|i| i.id.clone()).collect::<Vec<_>>() {
                self.add("issue.resolved", json!({ "id": i, "critique": "C" }));
            }
            self.find(n, None);
            self.done("subtask.succeeded", json!({}));
        }

        fn find(&mut self, n: usize, subtask: Option<&str>) {
            for _ in 0..n {
                self.issues += 1;
                let id = format!("I{}", self.issues);
                self.add("issue.raised", json!({ "id": id, "what": "w", "basis": "b", "subtask": subtask }));
            }
        }

        fn decided(&mut self, kind: &str) {
            let id = format!("C{}", self.rounds);
            self.add(kind, json!({ "critique": id, "subtasks": ["T1"] }));
        }

        fn now(&self) -> Critiques {
            Critiques::of(&self.log.events)
        }

        fn next(&self, files: &str) -> Step {
            self.now().next(None, files)
        }
    }

    /// Nothing found the first time: delivered as it is, with no more words from the lead.
    #[test]
    fn a_sound_result_takes_one_round() {
        let mut l = Loop::started();
        assert!(!l.now().changed("f0", String::new) && l.now().changed("f1", String::new));
        assert_eq!(l.next("f1"), Step::Critique(1));
        l.open("f1", None);
        assert_eq!(l.next("f1"), Step::Wait);
        l.done("subtask.succeeded", json!({}));
        assert_eq!(l.next("f1"), Step::Done);
        assert_eq!(l.now().summary("f1", true), Summary { rounds: 1, same_kind: false, missing: None });
    }

    /// What is found goes back, the reworked result is looked at again, and once nothing is
    /// left the lead writes its conclusion about the result as it is.
    #[test]
    fn found_fixed_and_found_no_more() {
        let mut l = Loop::started();
        l.round("f1", 2);
        assert_eq!(l.next("f1"), Step::SendBack);
        l.decided("issue.sent_back");
        assert_eq!(l.next("f2"), Step::Critique(2));
        l.round("f2", 0);
        assert_eq!(l.next("f2"), Step::Settle);
        l.decided("critique.settled");
        assert_eq!(l.next("f2"), Step::Done);
    }

    /// The lead changes the result again while it rewrites its conclusion: one more round, whose
    /// result the conclusion it just wrote is about.
    #[test]
    fn a_change_while_concluding_is_looked_at_once_more() {
        let mut l = Loop::started();
        l.round("f1", 1);
        l.decided("issue.sent_back");
        l.round("f2", 0);
        l.decided("critique.settled");
        assert_eq!(l.next("f3"), Step::Critique(3));
        l.round("f3", 0);
        assert_eq!(l.next("f3"), Step::Done);
    }

    /// Nobody looks a sixth time: what is left is delivered, and so is a change made after the
    /// fifth, which the delivery says.
    #[test]
    fn five_rounds_are_the_most() {
        let mut l = Loop::started();
        for (i, left) in [5, 4, 3, 2].into_iter().enumerate() {
            l.round(&format!("f{}", i + 1), left);
            assert_eq!(l.next(&format!("f{}", i + 1)), Step::SendBack, "round {}", i + 1);
            l.decided("issue.sent_back");
        }
        assert_eq!(l.next("f5"), Step::Critique(5));
        l.round("f5", 1);
        assert_eq!(l.next("f5"), Step::Settle);
        l.decided("critique.settled");
        assert_eq!(l.next("f6"), Step::Done, "no sixth round");
        assert_eq!(l.now().summary("f6", true).missing, Some(Missing::ChangedSince));
        assert_eq!(l.now().issues.open().count(), 1);
    }

    /// Two rounds in a row with no fewer than before: the lead decides. What it changed is looked
    /// at again and the count starts over; nothing changed is delivered.
    #[test]
    fn no_progress_goes_to_the_lead() {
        let mut l = Loop::started();
        l.round("f1", 2);
        l.decided("issue.sent_back");
        l.round("f2", 2);
        assert_eq!(l.next("f2"), Step::SendBack, "one round is not enough");
        l.decided("issue.sent_back");
        l.round("f3", 2);
        assert_eq!(l.next("f3"), Step::Stalled);
        l.decided("critique.stalled");
        assert_eq!(l.next("f3"), Step::Done);
        l.round("f4", 3);
        assert_eq!(l.next("f4"), Step::SendBack, "counted from the decision on");
    }

    /// An issue the lead leaves as it is, saying why, is neither sent back nor counted: two rounds
    /// that only hold it are not a standstill. It stays open, and a round that finds it gone
    /// resolves it as any other.
    #[test]
    fn a_declined_issue_is_not_counted_as_no_progress() {
        let mut l = Loop::started();
        l.open("f1", None);
        l.find(3, None);
        l.done("subtask.succeeded", json!({}));
        for id in ["I1", "I2"] {
            l.add("issue.declined", json!({ "id": id, "reason": "on purpose" }));
        }
        assert_eq!(l.now().to_fix(None).map(|i| i.id.as_str()).collect::<Vec<_>>(), ["I3"]);
        l.decided("issue.sent_back");
        for (round, fixed) in [("f2", "I3"), ("f3", "I4")] {
            l.open(round, None);
            l.add("issue.resolved", json!({ "id": fixed, "critique": "C" }));
            if round == "f2" {
                l.find(1, None);
            }
            l.done("subtask.succeeded", json!({}));
            if round == "f2" {
                assert_eq!(l.next(round), Step::SendBack);
                l.decided("issue.sent_back");
            }
        }
        assert_eq!(l.next("f3"), Step::Settle, "only the declined ones are left");
        assert_eq!(l.now().issues.open().count(), 2, "and they are still open");
        l.add("issue.resolved", json!({ "id": "I1", "critique": "C3" }));
        assert_eq!(l.now().issues.open().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["I2"]);
    }

    /// All that is left declined: nothing more to look at.
    #[test]
    fn declining_everything_ends_it() {
        let mut l = Loop::started();
        l.round("f1", 1);
        l.decided("issue.sent_back");
        l.add("issue.declined", json!({ "id": "I1", "reason": "out of scope" }));
        assert_eq!(l.next("f1"), Step::Done);
    }

    /// A critique nobody hands in is tried once more, then the result is delivered saying so.
    #[test]
    fn a_critique_that_fails_twice_is_given_up() {
        let mut l = Loop::started();
        l.open("f1", None);
        l.done("subtask.failed", json!({}));
        assert_eq!(l.next("f1"), Step::Critique(2));
        l.open("f1", None);
        l.done("subtask.failed", json!({}));
        assert_eq!(l.next("f1"), Step::Done);
        assert_eq!(l.now().summary("f1", true).missing, Some(Missing::Failed));
    }

    /// The person ending a critique ends the rounds.
    #[test]
    fn a_skipped_critique_ends_it() {
        let mut l = Loop::started();
        l.open("f1", None);
        l.done("subtask.succeeded", json!({ "skipped": true }));
        assert_eq!(l.next("f1"), Step::Done);
        assert_eq!(l.now().summary("f1", true).missing, Some(Missing::Skipped));
    }

    /// A subtask's critique is counted on its own; what waits on it starts once nothing about it
    /// is left to fix, or the lead says why it stays.
    #[test]
    fn a_subtask_is_critiqued_on_its_own() {
        let mut l = Loop::started();
        assert!(!l.now().over("T1"), "not done yet");
        l.log.add(ev("subtask.succeeded").subtask("T1").data(json!({})));
        assert_eq!(l.now().next(Some("T1"), ""), Step::Critique(1));
        l.open("f1", Some("T1"));
        l.find(1, Some("T1"));
        l.find(1, Some("T2"));
        l.done("subtask.succeeded", json!({}));
        assert_eq!(l.now().next(Some("T1"), ""), Step::SendBack);
        assert_eq!(l.now().next(None, "f1"), Step::Critique(1), "the whole result has had none");
        l.decided("issue.sent_back");
        assert_eq!(l.now().next(Some("T1"), ""), Step::Wait, "until it hands in again");
        assert!(!l.now().over("T1") && !l.now().going_on("T1"));
        l.log.add(ev("subtask.succeeded").subtask("T1").data(json!({})));
        assert_eq!(l.now().next(Some("T1"), ""), Step::Critique(2));
        l.add("issue.declined", json!({ "id": "I1", "reason": "on purpose" }));
        l.open("f1", Some("T1"));
        l.done("subtask.succeeded", json!({}));
        assert!(l.now().over("T1"));
        l.add("run.delivered", json!({ "outcome": "f1" }));
        assert!(l.now().over("T1") && !l.now().going_on("T1"), "delivered: nothing looks at it again by itself");
        l.find(1, Some("T1"));
        assert!(!l.now().over("T1") && !l.now().going_on("T1"), "what waits on it waits for the lead");
    }

    /// An artifact's new version changes the result with no file changed; a delivery starts the
    /// count over; the person accepting it lets its issues be.
    #[test]
    fn artifacts_deliveries_and_acceptance() {
        let mut l = Loop::started();
        let page = || ev("artifact.published").actor("lead").data(json!({ "artifact": "a1" }));
        l.log.add(page());
        assert!(l.now().changed("f0", String::new));
        l.round("f0", 1);
        l.log.add(page());
        l.decided("issue.sent_back");
        assert_eq!(l.next("f0"), Step::Critique(2));
        l.add("run.delivered", json!({ "outcome": "f0" }));
        l.log.add(ev("artifact.published").data(json!({ "artifact": "a2" })));
        assert!(!l.now().changed("f0", String::new), "the page Janus publishes is no result");
        assert_eq!(l.next("f1"), Step::Critique(1));
        assert_eq!(l.now().issues.open().count(), 1, "what was delivered with is still open");
        l.add("run.accepted", json!({ "result": "abc" }));
        assert_eq!(l.now().issues.open().count(), 0);
        assert!(!l.now().changed("f9", || "f9".into()), "from what was merged on");
    }
}
