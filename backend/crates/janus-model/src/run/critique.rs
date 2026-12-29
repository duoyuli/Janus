//! Having someone find fault with the work before it is delivered, twice at most: once for all that is
//! wrong with it, and once more for whether that is fixed. What the last round finds is fixed too, and
//! nobody looks again (`Issue::reworked`). Here is where that stands (`Critiques`), read from the
//! run's events, and what comes next (`Critiques::next`). The orchestrator folds every event in as it
//! writes it and again after a restart, so both answer the same.
//!
//! A round is a subtask Janus puts on the board (`SubtaskDef::critique`), about the whole run's
//! work or, for a subtask the lead asked to have critiqued (`SubtaskDef::critiqued`), about that
//! one's. The two are counted apart (`Scope`).

use crate::json::{list, texts};
use crate::record::events::EventKind;
use crate::record::log::Event;
use crate::run::issues::{Issue, Issues};
use crate::run::subtasks::SubtaskDef;
use crate::run::traces::Actor as Editor;
use janus_base::lang::Lang;
use janus_base::wire_enum;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};

/// The most rounds before one delivery, those nobody handed in among them.
pub const MAX_ROUNDS: i64 = 2;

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
    /// (`run.delivered` `data.critique.missing`). None of them holds the merge by itself: the delivery
    /// says so, and no issue is raised.
    pub enum Missing {
        /// The person ended the lead's turn, or its session was gone.
        LeadGone = "lead_gone",
        /// Nobody handed one in, in any round.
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
    same_kind: bool,
    end: Option<End>,
    sent: bool,
    /// The lead got some of them.
    to_lead: bool,
    /// It alone did: its reply comes after its own changes.
    lead_alone: bool,
    settled: bool,
}

/// An issue somebody was given to fix, until someone looks at the work again.
#[derive(Clone, Debug)]
struct Given {
    issue: String,
    /// Who got it: whoever does this subtask, or the lead.
    to: Option<String>,
    /// Somebody else fixes it, and `to` brings its own work in line with that.
    follows: bool,
    /// Where the log stood then, and what the result was when the issue was found.
    at: i64,
    mark: Mark,
}

/// Work that has to follow a fix and did not get to, for the lead to have done once the fix is made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owed {
    pub subtask: String,
    pub issue: String,
    /// Whoever does this subtask makes the fix.
    pub by: String,
    /// Where the log stood when it was left: the fix that comes after is the one to follow.
    at: i64,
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
    /// The work changed since the lead wrote its conclusion: it writes it again.
    Settle,
    /// Nothing more comes of it.
    Done,
}

/// Where a run's critiques stand.
#[derive(Clone, Debug, Default)]
pub struct Critiques {
    pub issues: Issues,
    /// When each was put on the list.
    raised: HashMap<String, i64>,
    /// Since the last delivery.
    rounds: Vec<Round>,
    given: Vec<Given>,
    /// The result as it was delivered last, or as the run started: nothing changed while it is so.
    /// None when it was not recorded.
    base: Option<Mark>,
    /// The last artifact published, and the last one before the round began.
    artifact: i64,
    base_artifact: i64,
    /// When each subtask last succeeded with a result of its own: one kept as it was (`kept`) is no news.
    succeeded: HashMap<String, i64>,
    /// Those that ended without a result and were not taken up again since.
    failed: HashSet<String>,
    /// Whom each subtask that went back waits for, as it was sent.
    after: HashMap<String, Vec<String>>,
    /// Whose work is still to follow a fix, which the lead was not told of yet.
    owed: Vec<Owed>,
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
            EventKind::IssueRaised => {
                self.raised.insert(d["id"].as_str().unwrap_or_default().to_string(), e.seq);
            }
            EventKind::ArtifactPublished if e.published_work() => self.artifact = e.seq,
            EventKind::RunCreated | EventKind::RunCrew | EventKind::RunDelivered => {
                self.base = files().map(|files| Mark { files, artifact: self.artifact });
                self.base_artifact = self.artifact;
                self.begin_round();
                self.delivered = e.seq;
            }
            // What was left of it comes to nothing; the work still counts as changed since the delivery.
            EventKind::RunRoundStopped => self.begin_round(),
            // The merge that came with it may have moved the files on: what changes from here on is
            // told from what it brought back (`changed`).
            EventKind::RunMerged => self.base = None,
            EventKind::CritiqueOpened => {
                let Some(def) = d["subtasks"].get(0) else { return };
                self.rounds.push(Round {
                    id: def["id"].as_str().unwrap_or_default().to_string(),
                    target: def["critique"]["target"].as_str().map(str::to_owned),
                    opened: e.seq,
                    mark: Mark { files: files().unwrap_or_default(), artifact: self.artifact },
                    same_kind: d["sameKind"] == true,
                    end: None,
                    sent: false,
                    to_lead: false,
                    lead_alone: false,
                    settled: false,
                });
            }
            EventKind::SubtaskSucceeded | EventKind::SubtaskFailed => {
                let Some(id) = e.subtask.as_deref() else { return };
                let done = e.kind() == EventKind::SubtaskSucceeded;
                match done {
                    true => self.failed.remove(id),
                    false => self.failed.insert(id.to_string()),
                };
                if done {
                    let missed = self.missed(id, e.seq);
                    self.owed.extend(missed);
                    let kept = d["kept"] == true;
                    if !kept {
                        self.succeeded.insert(id.to_string(), e.seq);
                    }
                    // Whoever did it says it left these as they were: nothing for others to follow.
                    let left = texts(&d["unchanged"]);
                    let fixes = |g: &Given| g.to.as_deref() == Some(id) && !g.follows;
                    let own: Vec<String> = self.given.iter().filter(|g| fixes(g)).map(|g| g.issue.clone()).collect();
                    self.given.retain(|g| {
                        let its = g.to.as_deref() == Some(id);
                        !(kept && its || left.contains(&g.issue) && (its || g.follows && own.contains(&g.issue)))
                    });
                    self.owed.retain(|o| o.by != id || !left.contains(&o.issue));
                }
                let end = match done {
                    true if d["skipped"] == true => End::Skipped,
                    true => End::Reported,
                    false => End::Failed,
                };
                self.end_round(id, end);
            }
            EventKind::SubtaskSkippedByDecision => {
                self.failed.extend(e.subtask.clone());
            }
            EventKind::SubtaskReopened => {
                let id = e.subtask.as_deref().unwrap_or_default();
                // Taking up what another came to nothing on, it is the one to make the fix now.
                let takes: Vec<String> = self.left_to(id).map(|i| i.id.clone()).collect();
                let failed = &self.failed;
                for o in self.owed.iter_mut().filter(|o| failed.contains(&o.by) && takes.contains(&o.issue)) {
                    o.by = id.to_string();
                }
                self.failed.remove(id);
            }
            EventKind::RunDeliveryHeld => {
                let told = list(&d["follows"]);
                self.owed.retain(|o| !told.iter().any(|t| t["subtask"] == o.subtask && t["issue"] == o.issue));
            }
            EventKind::IssueSentBack | EventKind::CritiqueSettled => {
                let id = d["critique"].as_str().unwrap_or_default();
                let Some(r) = self.rounds.iter_mut().rfind(|r| r.id == id) else { return };
                if e.kind() == EventKind::CritiqueSettled {
                    r.settled = true;
                    return;
                }
                let lead = texts(&d["lead"]);
                r.sent = true;
                r.to_lead = !lead.is_empty();
                let (at, mark) = (e.seq, r.mark.clone());
                let given = |issue, to, follows| Given { issue, to, follows, at, mark: mark.clone() };
                let mut all: Vec<Given> = lead.into_iter().map(|i| given(i, None, false)).collect();
                for s in list(&d["subtasks"]) {
                    let to = s["subtask"].as_str().map(str::to_owned);
                    all.extend(texts(&s["issues"]).into_iter().map(|i| given(i, to.clone(), false)));
                    all.extend(texts(&s["follows"]).into_iter().map(|i| given(i, to.clone(), true)));
                    if let Some(to) = to {
                        self.after.insert(to, texts(&s["after"]));
                    }
                }
                r.lead_alone = r.to_lead && all.iter().all(|g| g.to.is_none());
                for x in list(&d["unsent"]) {
                    let (subtask, issue) = (x["subtask"].as_str(), x["issue"].as_str());
                    let by = all.iter().find(|g| !g.follows && Some(g.issue.as_str()) == issue);
                    if let (Some(subtask), Some(issue), Some(by)) = (subtask, issue, by.and_then(|g| g.to.clone())) {
                        self.owed.push(Owed { subtask: subtask.into(), issue: issue.into(), by, at });
                    }
                }
                self.given.extend(all);
            }
            _ => {}
        }
    }

    /// Nothing was critiqued yet since the last delivery, nor sent back.
    fn begin_round(&mut self) {
        self.rounds.clear();
        self.given.clear();
        self.after.clear();
        self.owed.clear();
    }

    fn end_round(&mut self, id: &str, end: End) {
        let Some(r) = self.rounds.iter_mut().rfind(|r| r.id == id) else { return };
        r.end = Some(end);
        if end == End::Reported {
            // It answered for each of these: what was changed before it is no news.
            let target = r.target.clone();
            let issues = &self.issues;
            self.given.retain(|g| issues.get(&g.issue).is_some_and(|i| !i.in_scope(target.as_deref())));
            if target.is_none() {
                self.owed.clear();
            }
        }
    }

    /// The lead was handed issues to deal with: what it changes meanwhile is what it was asked to.
    pub fn with_lead(&self) -> bool {
        self.rounds(None).next_back().is_some_and(|r| r.to_lead)
    }

    /// The issues whose work was changed after somebody was given them to fix, and that nobody looked
    /// at since: what whoever changed it says of them does not count (`issue.reworked`). The files are
    /// `files` now; `editors` says who is on record as having edited one after a point of the log.
    /// A change on nobody's record counts for everyone who has handed in since.
    pub fn reworked(&self, files: &str, editors: impl Fn(i64) -> BTreeSet<Editor>) -> Vec<String> {
        let changed = |g: &Given| {
            let by = editors(g.at);
            let unseen = by.is_empty() && !g.mark.files.is_empty() && g.mark.files != files;
            match &g.to {
                Some(id) => {
                    self.succeeded.get(id).is_some_and(|at| *at > g.at) && (unseen || by.contains(&Editor::subtask(id)))
                }
                // It may have had somebody else change it, who was given none of these by Janus.
                None => {
                    let others = |e: &Editor| match e {
                        Editor::Lead => true,
                        Editor::Subtask(id) => !self.given.iter().any(|o| o.at == g.at && o.to.as_ref() == Some(id)),
                    };
                    unseen || self.artifact > g.at || by.iter().any(others)
                }
            }
        };
        let was = |i: &&Issue| self.given.iter().any(|g| g.issue == i.id && changed(g));
        self.to_fix(None).filter(|i| !i.reworked).filter(was).map(|i| i.id.clone()).collect()
    }

    /// The issues of `scope` somebody is to deal with.
    pub fn to_fix<'a>(&'a self, scope: Scope<'a>) -> impl Iterator<Item = &'a Issue> {
        self.open_in(scope).filter(|i| i.to_fix())
    }

    /// Whether the last critique of `scope` says `i` is to be fixed: it found it, or wants the gap
    /// closed, or answered that one listed when it started is still there. One raised since is
    /// nobody's judgement but its finder's.
    fn asked(&self, scope: Scope<'_>, i: &Issue) -> bool {
        let Some(last) = self.rounds(scope).next_back() else { return false };
        let by = [i.critique.as_deref(), i.required.as_ref().map(|r| r.critique.as_str())];
        by.contains(&Some(last.id.as_str())) || self.raised.get(&i.id).is_some_and(|at| *at < last.opened)
    }

    /// Whether the known gap `i` was looked at in `scope` and left: by an earlier round, or with a
    /// delivery the person has had.
    fn gap_left(&self, scope: Scope<'_>, i: &Issue) -> bool {
        let at = self.raised.get(&i.id).copied().unwrap_or_default();
        at <= self.delivered || self.rounds(scope).any(|r| r.end == Some(End::Reported) && at < r.opened)
    }

    /// The known gaps of `scope`: those the critique that is under way is to judge, and those that
    /// were left before.
    pub fn gaps<'a>(&'a self, scope: Scope<'a>) -> (Vec<&'a Issue>, Vec<&'a Issue>) {
        self.open_in(scope).filter(|i| i.known_gap()).partition(|i| !self.gap_left(scope, i))
    }

    /// What a delivery made now lists: what is wrong, and the gaps it is the first to tell.
    pub fn delivered_with_it(&self) -> Vec<Issue> {
        let new = |i: &&Issue| !i.known_gap() || self.raised.get(&i.id).is_some_and(|at| *at > self.delivered);
        self.issues.open().filter(new).cloned().collect()
    }

    /// The issues subtask `id` was given that it has not handed in since.
    fn at_hand<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Given> {
        let done = self.succeeded.get(id).copied().unwrap_or_default();
        self.given.iter().filter(move |g| g.to.as_deref() == Some(id) && g.at > done)
    }

    /// What subtask `t` builds on and cannot start without: what it depends on. Back with issues to
    /// fix, it has that work already: it goes on beside others that are, and whatever became of their rework.
    pub fn builds_on(&self, t: &SubtaskDef) -> Vec<String> {
        let back = |id: &str| self.at_hand(id).next().is_some();
        t.deps.iter().filter(|d| !back(&t.id) || !back(d) && !self.failed.contains(*d)).cloned().collect()
    }

    /// What subtask `t` waits for before it starts: what it builds on and, back with issues to fix, those
    /// who fix what it is to follow or change the files it owns. One of those that came to nothing is
    /// not waited for.
    pub fn waits_on(&self, t: &SubtaskDef) -> Vec<String> {
        let mut on = self.builds_on(t);
        if self.at_hand(&t.id).next().is_some() {
            let after = self.after.get(&t.id).into_iter().flatten();
            on.extend(after.filter(|id| !self.failed.contains(*id)).cloned());
        }
        on.sort();
        on.dedup();
        on
    }

    /// Who was given the issue of `g` to fix along with it, when `g` only follows.
    fn fixer_of(&self, g: &Given) -> Option<&str> {
        self.given.iter().find(|f| !f.follows && f.issue == g.issue && f.at == g.at)?.to.as_deref()
    }

    /// Who made the fix `g` follows, or is at it: nobody once that came to nothing.
    fn fixed_by(&self, g: &Given) -> Option<&str> {
        self.fixer_of(g).filter(|by| !self.failed.contains(*by))
    }

    /// What subtask `id`, handing in at `at`, was to follow and could not: the fix is not made.
    fn missed(&self, id: &str, at: i64) -> Vec<Owed> {
        let owed = |g: &Given| {
            let by = self.fixer_of(g)?;
            let made = self.succeeded.get(by).is_some_and(|made| *made > g.at);
            (!made).then(|| Owed { subtask: id.to_string(), issue: g.issue.clone(), by: by.to_string(), at })
        };
        self.at_hand(id).filter(|g| g.follows).filter_map(owed).collect()
    }

    /// Whose work is to follow a fix that is made now, which the lead was not told of yet: it did not go
    /// back with the fix, or could not wait for it. One done again since has it.
    pub fn owed(&self) -> impl Iterator<Item = &Owed> {
        let done = |id: &str| self.succeeded.get(id).copied().unwrap_or_default();
        let stands = |id: &str| self.issues.get(id).is_some_and(|i| !i.accepted && i.declined.is_none());
        self.owed.iter().filter(move |o| {
            let made = done(&o.by);
            made > o.at && done(&o.subtask) < made && !self.failed.contains(&o.subtask) && stands(&o.issue)
        })
    }

    /// The issues still to be fixed that subtask `id`, taken up again by the lead, is to fix: those it was given,
    /// and of those nobody is at, the ones about it and the ones it was named for.
    pub fn left_to(&self, id: &str) -> impl Iterator<Item = &Issue> {
        self.to_fix(None).filter(move |i| {
            let last = self.given.iter().rfind(|g| g.issue == i.id && !g.follows);
            match last.and_then(|g| g.to.as_deref()).filter(|to| !self.failed.contains(*to)) {
                Some(to) => to == id,
                None => i.fixer() == Some(id) || i.in_scope(Some(id)),
            }
        })
    }

    /// Whether subtask `id` may say of issue `issue` that it left it as it is: it is wrong with its
    /// work, or was given to it to fix.
    pub fn answers_for(&self, id: &str, issue: &str) -> bool {
        let about = self.issues.get(issue).is_some_and(|i| i.wrong() && i.in_scope(Some(id)));
        about || self.at_hand(id).any(|g| g.issue == issue)
    }

    /// Of the issues `ids` subtask `id` goes back with, those somebody else fixes and it follows, with
    /// who that is; none for a fix that came to nothing.
    pub fn followed(&self, id: &str, ids: &[String]) -> HashMap<String, Option<String>> {
        let theirs = self.at_hand(id).filter(|g| g.follows && ids.contains(&g.issue));
        theirs.map(|g| (g.issue.clone(), self.fixed_by(g).map(str::to_owned))).collect()
    }

    /// Whether nothing is left to do of the issues `ids` subtask `id` goes back with: they are gone,
    /// left as they are, gaps nobody asked to have closed, or to be followed once whoever was to fix them
    /// has, which came to nothing.
    pub fn moot(&self, id: &str, ids: &[String]) -> bool {
        let fixed = |g: &Given| !g.follows || self.fixed_by(g).is_some();
        let open = |g: &Given| self.issues.get(&g.issue).is_some_and(Issue::to_fix);
        !self.at_hand(id).any(|g| ids.contains(&g.issue) && open(g) && fixed(g))
    }

    /// The issues the last critique of `scope` left that go back to be fixed. One about a subtask done
    /// again since that critique started was found in work that is no more: while another round is to
    /// come, that one looks whether the new work still has it, rather than its new session being told
    /// to fix what it may not have.
    pub fn to_send<'a>(&'a self, scope: Scope<'a>) -> impl Iterator<Item = &'a Issue> {
        let checked = self.another(scope).then(|| self.last_opened(scope)).flatten();
        let redone = move |i: &&Issue| {
            let done = i.subtask.as_deref().and_then(|t| self.succeeded.get(t));
            checked.is_some_and(|opened| done.is_some_and(|at| *at > opened))
        };
        self.to_fix(scope).filter(move |i| self.asked(scope, i) && !redone(i))
    }

    /// The open issues of `scope`: a subtask's are the ones about it.
    pub fn open_in<'a>(&'a self, scope: Scope<'a>) -> impl Iterator<Item = &'a Issue> {
        self.issues.open().filter(move |i| i.in_scope(scope))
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

    /// Whether somebody looked at `scope` since the last delivery and handed in what they found: whoever
    /// is next checks that it is fixed, instead of looking for all there is.
    pub fn looked_at(&self, scope: Scope<'_>) -> bool {
        self.rounds(scope).any(|r| r.end == Some(End::Reported))
    }

    /// Whether one more round may start in `scope` before the delivery. A subtask has none of its own
    /// once the whole result, its work included, is being critiqued.
    pub fn another(&self, scope: Scope<'_>) -> bool {
        (self.rounds(scope).count() as i64) < MAX_ROUNDS && !self.part_of_whole(scope)
    }

    fn part_of_whole(&self, scope: Scope<'_>) -> bool {
        scope.is_some() && self.rounds(None).next().is_some()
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
            fresh = r.settled || r.lead_alone;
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
            fresh = r.settled || r.lead_alone;
        }
        at
    }

    /// Whether somebody is still at what the last critique of subtask `target` sent back, `moved` when that
    /// one was done again since: whoever got it may be about to start, and its new result says when. What
    /// came to nothing or went to the lead is waited for until the subtask is done again.
    fn at_work(&self, target: &str, sent: i64, moved: bool) -> bool {
        let about = |g: &&Given| {
            let open = self.issues.get(&g.issue).is_some_and(|i| i.to_fix() && i.in_scope(Some(target)));
            open && !g.follows && g.at > sent
        };
        self.given.iter().filter(about).any(|g| match &g.to {
            Some(id) => self.succeeded.get(id).is_none_or(|at| *at < g.at) && !(moved && self.failed.contains(id)),
            None => !moved,
        })
    }

    /// What comes next in `scope`, once nothing in it is at work. `files` is what the files are
    /// now. Only called with work to critique: a subtask that succeeded, or a changed result.
    // @project-doc docs/domains/20261223-runs.md#critique
    pub fn next(&self, scope: Scope<'_>, files: &str) -> Step {
        let count = self.rounds(scope).count() as i64;
        let again = self.another(scope).then_some(Step::Critique(count + 1));
        let Some(last) = self.rounds(scope).next_back() else { return again.unwrap_or(Step::Done) };
        let moved = match scope {
            Some(target) => self.succeeded.get(target).is_some_and(|at| *at > last.opened),
            None => self.moved(files, &last.mark),
        };
        // The lead's conclusion is the whole result's, never one subtask's.
        let over = || match scope.is_some() || self.concluded(files) {
            true => Step::Done,
            false => Step::Settle,
        };
        match last.end {
            None => return Step::Wait,
            Some(End::Skipped) => return over(),
            Some(End::Failed) => return again.unwrap_or_else(over),
            Some(End::Reported) => {}
        }
        // Its conclusion written again, the lead has the last word: a change it made with it is
        // delivered as it is, and the delivery says that nobody looked at it since.
        if last.settled {
            return Step::Done;
        }
        if self.to_fix(scope).next().is_none() {
            return if moved { again.unwrap_or_else(over) } else { over() };
        }
        if last.sent {
            // The whole result is looked at again as it is: they may have been wrong.
            let waits = scope.is_some_and(|target| self.at_work(target, last.opened, moved));
            return if waits { Step::Wait } else { again.unwrap_or_else(over) };
        }
        // What the critique of the whole result finds in a subtask is that one's to send.
        if self.part_of_whole(scope) {
            return over();
        }
        // What the last round found goes back as well.
        match self.to_send(scope).next() {
            None => again.unwrap_or_else(over),
            Some(_) => Step::SendBack,
        }
    }

    /// Whether what waits on `target` may start: it succeeded, and its critique is over. Delivered
    /// with, what is wrong with it was changed at least, or is left as it is.
    pub fn over(&self, target: &str) -> bool {
        match self.delivered_with(target) {
            true => self.to_fix(Some(target)).all(|i| i.reworked),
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
            Step::Critique(_) | Step::SendBack | Step::Settle => true,
        }
    }

    /// What a delivery says of its critiques: how many rounds there were, whether those who
    /// critiqued ran on the same kind of agent as those who did the work, and what is missing.
    pub fn summary(&self, files: &str, changed: bool) -> Summary {
        let ended = |end| self.rounds(None).rfind(|r| r.end == Some(end));
        let missing = match (self.rounds(None).next_back(), ended(End::Reported)) {
            (None, _) => changed.then_some(Missing::LeadGone),
            (Some(last), _) if last.end == Some(End::Skipped) => Some(Missing::Skipped),
            (_, Some(seen)) => self.moved(files, &seen.mark).then_some(Missing::ChangedSince),
            (Some(last), None) if last.end == Some(End::Failed) => Some(Missing::Failed),
            (Some(_), None) => Some(Missing::LeadGone),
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
    use crate::run::issues::Standing;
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
            let critique = format!("C{}", self.rounds);
            for _ in 0..n {
                self.raise("fault", subtask, Some(&critique));
            }
        }

        fn raise(&mut self, kind: &str, subtask: Option<&str>, critique: Option<&str>) -> String {
            self.issues += 1;
            let id = format!("I{}", self.issues);
            let d =
                json!({ "id": id, "kind": kind, "what": "w", "basis": "b", "subtask": subtask, "critique": critique });
            self.add("issue.raised", d);
            id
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

        /// What the last round found goes back: `subtasks` of it to whoever does them, `lead` to the lead.
        fn sent(&mut self, subtasks: &[(&str, &str)], lead: &[&str]) {
            let id = format!("C{}", self.rounds);
            let subtasks: Vec<Value> = subtasks.iter().map(|(t, i)| json!({ "subtask": t, "issues": [i] })).collect();
            self.add("issue.sent_back", json!({ "critique": id, "subtasks": subtasks, "lead": lead }));
        }

        fn does(&mut self, subtask: &str, data: Value) {
            self.log.add(ev("subtask.succeeded").subtask(subtask).data(data));
        }

        /// The issues that read as changed once `editors` edited files, which are `files` now.
        fn reworked(&self, files: &str, editors: &[Editor]) -> Vec<String> {
            self.now().reworked(files, |_| editors.iter().cloned().collect())
        }

        fn standing(&self, id: &str) -> Standing {
            self.now().issues.get(id).unwrap().standing()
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

    /// What the second round finds goes back too. Once that is changed the lead writes its conclusion,
    /// and the result is delivered with nobody looking a third time, whatever either changed.
    #[test]
    fn two_rounds_are_the_most() {
        let mut l = Loop::started();
        l.round("f1", 2);
        l.decided("issue.sent_back");
        assert_eq!(l.next("f2"), Step::Critique(2));
        assert!(l.now().another(None) && l.now().looked_at(None));
        l.round("f2", 1);
        assert!(!l.now().another(None));
        assert_eq!(l.next("f2"), Step::SendBack, "the last one's are fixed as well");
        l.decided("issue.sent_back");
        assert_eq!(l.next("f2"), Step::Settle, "nothing came of it, and still no third round");
        assert_eq!(l.next("f3"), Step::Settle);
        l.decided("critique.settled");
        for files in ["f3", "f4"] {
            assert_eq!(l.next(files), Step::Done, "no third round");
            assert_eq!(l.now().summary(files, true).missing, Some(Missing::ChangedSince));
        }
        assert_eq!(l.now().issues.open().count(), 1);
    }

    /// Somebody new took their turn with the first round's work and broke nothing, or the round
    /// came to nothing: either way it is one of the two.
    #[test]
    fn a_round_nobody_handed_in_counts() {
        let mut l = Loop::started();
        l.open("f1", None);
        l.done("subtask.failed", json!({}));
        assert_eq!(l.next("f1"), Step::Critique(2));
        assert!(!l.now().looked_at(None), "the second one looks for everything");
        l.round("f1", 1);
        assert_eq!(l.next("f1"), Step::SendBack);
        l.decided("issue.sent_back");
        assert_eq!(l.next("f2"), Step::Settle);

        // The first one found something and the second came to nothing: someone did look.
        let mut l = Loop::started();
        l.round("f1", 1);
        l.decided("issue.sent_back");
        l.open("f2", None);
        l.done("subtask.failed", json!({}));
        assert_eq!(l.next("f2"), Step::Settle);
        assert_eq!(l.now().summary("f2", true).missing, Some(Missing::ChangedSince));
    }

    /// A run an earlier Janus took past two rounds ends by the same rules, wherever it stopped: with a
    /// round under way, its issues out, or the lead asked to decide (`critique.stalled`, no longer a
    /// kind).
    #[test]
    fn a_run_past_two_rounds_is_brought_to_an_end() {
        let past = || {
            let mut l = Loop::started();
            for files in ["f1", "f2", "f3"] {
                l.round(files, 1);
                l.decided("issue.sent_back");
            }
            l
        };
        assert_eq!(past().next("f4"), Step::Settle, "its issues are out");
        let mut l = past();
        l.open("f4", None);
        assert_eq!(l.next("f4"), Step::Wait);
        l.done("subtask.succeeded", json!({}));
        assert_eq!(l.next("f4"), Step::SendBack, "what is left is fixed once more");
        l.decided("critique.stalled");
        assert_eq!(l.next("f5"), Step::SendBack);
        l.decided("issue.sent_back");
        assert_eq!(l.next("f5"), Step::Settle);
        l.decided("critique.settled");
        assert_eq!(l.next("f6"), Step::Done);
    }

    /// Changed by whoever got it, an issue says so until somebody looks: found still there it is as
    /// unresolved as before. One nobody touched, or that its assignee says it left, does not.
    #[test]
    fn an_issue_says_that_it_was_changed_and_nobody_looked() {
        let mut l = Loop::started();
        l.open("f1", None);
        l.find(1, Some("T1"));
        l.find(1, Some("T2"));
        l.find(1, None);
        l.done("subtask.succeeded", json!({}));
        l.sent(&[("T1", "I1"), ("T2", "I2")], &["I3"]);
        let t = Editor::subtask;
        assert!(l.reworked("f2", &[t("T1")]).is_empty(), "not before it hands in");
        l.does("T1", json!({}));
        l.does("T2", json!({}));
        assert_eq!(l.reworked("f2", &[t("T1")]), ["I1"], "T2 and the lead changed nothing");
        assert_eq!(l.reworked("f2", &[t("T1"), Editor::Lead]), ["I1", "I3"]);
        assert_eq!(l.reworked("f2", &[t("T9")]), ["I3"], "the lead had somebody else change it");
        assert_eq!(l.reworked("f2", &[]), ["I1", "I2", "I3"], "changed by a command nobody recorded");
        assert!(l.reworked("f1", &[]).is_empty(), "nothing changed at all");
        l.add("issue.reworked", json!({ "issues": ["I1"] }));
        assert_eq!((l.standing("I1"), l.standing("I2")), (Standing::Reworked, Standing::Open));
        assert!(l.reworked("f2", &[t("T1")]).is_empty(), "said once");
        assert!(l.now().issues.get("I1").unwrap().open(), "and it holds the merge like any other");

        l.open("f2", None);
        l.add("issue.resolved", json!({ "id": "I3", "critique": "C2" }));
        l.done("subtask.succeeded", json!({ "critique": { "round": 2 }, "skipped": false }));
        assert_eq!((l.standing("I1"), l.standing("I3")), (Standing::Open, Standing::Resolved));
        assert!(l.reworked("f3", &[t("T1")]).is_empty(), "what it saw is no news");
        l.sent(&[("T1", "I1"), ("T2", "I2")], &[]);
        l.does("T1", json!({ "unchanged": ["I1"] }));
        l.does("T2", json!({}));
        assert_eq!(l.reworked("f3", &[t("T1"), t("T2")]), ["I2"], "T1 says it left I1");
    }

    /// A subtask done again while it was being critiqued: what was found in its first result is looked
    /// for in the new one, unless no round is left to look.
    #[test]
    fn what_was_found_in_work_done_again_is_looked_for_first() {
        let mut l = Loop::started();
        l.does("T1", json!({}));
        let next = |l: &Loop, target| l.now().next(target, "f1");
        let to_send = |l: &Loop, target| l.now().to_send(target).map(|i| i.id.clone()).collect::<Vec<_>>();
        l.open("f1", Some("T1"));
        l.does("T1", json!({}));
        l.find(1, Some("T1"));
        l.done("subtask.succeeded", json!({}));
        assert_eq!((next(&l, Some("T1")), to_send(&l, Some("T1"))), (Step::Critique(2), vec![]));
        l.open("f1", Some("T1"));
        l.does("T1", json!({}));
        l.done("subtask.succeeded", json!({}));
        assert_eq!((next(&l, Some("T1")), to_send(&l, Some("T1"))), (Step::SendBack, vec!["I1".to_string()]));

        // Of the whole result, the others' go back meanwhile.
        let mut l = Loop::started();
        l.does("T1", json!({}));
        l.open("f1", None);
        l.find(1, Some("T1"));
        l.does("T1", json!({}));
        l.done("subtask.succeeded", json!({}));
        assert_eq!((next(&l, None), to_send(&l, None)), (Step::Critique(2), vec![]));
        let mut l = Loop::started();
        l.does("T1", json!({}));
        l.open("f1", None);
        l.find(1, Some("T1"));
        l.find(1, None);
        l.does("T1", json!({}));
        l.done("subtask.succeeded", json!({}));
        assert_eq!((next(&l, None), to_send(&l, None)), (Step::SendBack, vec!["I2".to_string()]));
    }

    /// The numbers of the run the rule comes from: eight subtasks, 64 gaps they reported before the first
    /// round and 29 more while they worked again, 17 and 4 issues the critiques found, nobody's in particular. The old
    /// rule sent back every open issue about a subtask, 16 subtasks in two rounds. Today what a critique did not ask
    /// for stays where it is.
    #[test]
    fn only_what_a_critique_names_goes_back() {
        let by_the_old_rule = |l: &Loop| -> BTreeSet<String> {
            l.now().issues.open().filter(|i| i.declined.is_none()).filter_map(|i| i.subtask.clone()).collect()
        };
        let sent = |l: &Loop| -> Vec<(String, Option<String>)> {
            l.now().to_send(None).map(|i| (i.id.clone(), i.fixer().map(str::to_owned))).collect()
        };
        let subtasks: Vec<String> = (1..=8).map(|n| format!("T{n}")).collect();
        let gaps = |l: &mut Loop, n: usize| {
            (0..n).for_each(|i| drop(l.raise("gap", Some(&subtasks[i % 8]), None)));
        };
        let mut l = Loop::started();
        subtasks.iter().for_each(|t| l.does(t, json!({})));
        gaps(&mut l, 64);
        l.open("f1", None);
        assert_eq!((l.now().gaps(None).0.len(), l.now().gaps(None).1.len()), (64, 0), "all to be judged");
        l.find(17, None);
        l.add("issue.required", json!({ "id": "I5", "critique": "C1", "how": "看公告", "affects": ["T7"] }));
        l.done("subtask.succeeded", json!({ "critique": { "round": 1 } }));
        let mut sent_back = by_the_old_rule(&l).len();
        assert_eq!(l.next("f1"), Step::SendBack);
        let back = sent(&l);
        assert_eq!(back.len(), 18);
        assert_eq!(back[0], ("I5".to_string(), Some("T5".to_string())), "the one gap to be closed");
        assert!(back[1..].iter().all(|(_, to)| to.is_none()), "and the lead has what is nobody's: {back:?}");
        let lead: Vec<&str> = back[1..].iter().map(|(id, _)| id.as_str()).collect();
        l.sent(&[("T5", "I5")], &lead);
        l.does("T5", json!({}));

        gaps(&mut l, 29);
        l.open("f2", None);
        assert_eq!((l.now().gaps(None).0.len(), l.now().gaps(None).1.len()), (29, 63), "judged once");
        for id in &back {
            l.add("issue.resolved", json!({ "id": id.0, "critique": "C2" }));
        }
        l.find(4, None);
        l.done("subtask.succeeded", json!({ "critique": { "round": 2 } }));
        sent_back += by_the_old_rule(&l).len();
        assert_eq!(sent_back, 16, "what the old rule had work again");
        assert_eq!(sent(&l).iter().filter(|(_, to)| to.is_some()).count(), 0, "none by today's");
        assert_eq!(sent(&l).len(), 4, "and what the last round found is still fixed");
        assert_eq!(l.now().delivered_with_it().len(), 96, "every gap is told");
    }

    /// Nothing but gaps ends the rounds where they stand. One said of a subtask critiqued on its own lets go of
    /// what waits for it, and one a critique asked to have closed does not.
    #[test]
    fn gaps_alone_keep_nobody_waiting() {
        let mut l = Loop::started();
        l.does("T1", json!({}));
        let gap = l.raise("gap", Some("T1"), None);
        assert_eq!(l.now().next(Some("T1"), ""), Step::Critique(1));
        l.open("f1", Some("T1"));
        l.done("subtask.succeeded", json!({}));
        assert!(l.now().over("T1"));
        assert_eq!(l.standing(&gap), Standing::Known);
        let mut l = Loop::started();
        l.does("T1", json!({}));
        let gap = l.raise("gap", Some("T1"), None);
        l.add("issue.declined", json!({ "id": gap, "reason": "以后再查" }));
        l.open("f1", Some("T1"));
        l.add("issue.required", json!({ "id": gap, "critique": "C1", "how": "看公告" }));
        l.done("subtask.succeeded", json!({}));
        assert_eq!((l.now().next(Some("T1"), ""), l.standing(&gap)), (Step::SendBack, Standing::Open));
        assert!(!l.now().over("T1"), "whoever looked has the last word on it");
        l.add("issue.declined", json!({ "id": gap, "reason": "用户说不用" }));
        assert!(l.now().over("T1"), "unless the lead then leaves it, for the user to read");
    }

    /// A fault the lead put on the list after the last critique is nobody's judgement but its own: it is not sent back
    /// by itself, and holds the merge.
    #[test]
    fn what_no_critique_looked_at_is_not_sent_back() {
        let mut l = Loop::started();
        l.round("f1", 0);
        l.raise("fault", Some("T1"), None);
        assert_eq!(l.now().to_send(None).count(), 0);
        assert_eq!(l.next("f1"), Step::Critique(2), "whoever comes next looks at it");
        l.open("f1", None);
        l.done("subtask.succeeded", json!({}));
        assert_eq!((l.next("f1"), l.now().to_send(None).count()), (Step::SendBack, 1), "still there, they say");
    }

    /// Sent back together, subtasks work side by side though one builds on the other, and one that is to follow a fix
    /// waits for whoever makes it. A subtask not sent back is waited for as ever.
    #[test]
    fn what_goes_back_waits_only_for_the_fix_it_follows() {
        let def = |id: &str, deps: &[&str]| SubtaskDef {
            id: id.into(),
            deps: deps.iter().map(|d| d.to_string()).collect(),
            ..serde_json::from_value(
                json!({ "id": id, "title": id, "description": "", "member": "m1", "deps": [], "accept": [] }),
            )
            .unwrap()
        };
        let mut l = Loop::started();
        for t in ["T1", "T2", "T3", "T4"] {
            l.does(t, json!({}));
        }
        l.open("f1", None);
        l.find(1, Some("T1"));
        l.find(1, Some("T2"));
        l.done("subtask.succeeded", json!({}));
        l.add(
            "issue.sent_back",
            json!({ "critique": "C1", "lead": [], "subtasks": [
            { "subtask": "T1", "issues": ["I1"] }, { "subtask": "T2", "issues": ["I2"] },
            { "subtask": "T3", "issues": [], "follows": ["I2"], "after": ["T2"] },
        ] }),
        );
        let on = |l: &Loop, id: &str, deps: &[&str]| l.now().waits_on(&def(id, deps));
        assert_eq!(on(&l, "T2", &["T1", "T4"]), ["T4"], "beside T1, which it builds on");
        assert_eq!(on(&l, "T3", &["T1"]), ["T2"], "for the fix it follows");
        assert_eq!(on(&l, "T4", &["T1"]), ["T1"], "not sent back: as ever");
        assert!(!l.now().moot("T3", &["I2".into()]));
        l.does("T2", json!({ "unchanged": ["I2"] }));
        assert!(l.now().moot("T3", &["I2".into()]), "nothing was changed for it to follow");
        assert!(!l.now().moot("T1", &["I1".into()]));
        l.add("issue.declined", json!({ "id": "I1", "reason": "用户要的" }));
        assert!(l.now().moot("T1", &["I1".into()]), "left as it is before it began");
    }

    /// Whoever was to make a fix came to nothing: what was to follow it keeps its result, one that only had to
    /// let it go first starts, and the lead taking up the one the issue is about gives it that issue.
    #[test]
    fn a_fix_that_came_to_nothing_holds_nobody() {
        for end in ["subtask.failed", "subtask.skipped_by_decision"] {
            let mut l = Loop::started();
            for t in ["T1", "T2", "T3", "T4"] {
                l.does(t, json!({}));
            }
            l.open("f1", None);
            l.add(
                "issue.raised",
                json!({ "id": "I1", "kind": "fault", "what": "w", "basis": "b", "subtask": "T1", "critique": "C1", "fixBy": "T2" }),
            );
            l.add(
                "issue.raised",
                json!({ "id": "I2", "kind": "fault", "what": "w", "basis": "b", "subtask": "T4", "critique": "C1" }),
            );
            l.done("subtask.succeeded", json!({}));
            l.add(
                "issue.sent_back",
                json!({ "critique": "C1", "lead": [], "subtasks": [
                    { "subtask": "T2", "issues": ["I1"] },
                    { "subtask": "T3", "issues": [], "follows": ["I1"], "after": ["T2"] },
                    { "subtask": "T4", "issues": ["I2"], "after": ["T2"] },
                ] }),
            );
            let t4: SubtaskDef = serde_json::from_value(
                json!({ "id": "T4", "title": "", "description": "", "member": "m1", "deps": ["T2"], "accept": [] }),
            )
            .unwrap();
            let left = |l: &Loop, t: &str| l.now().left_to(t).map(|i| i.id.clone()).collect::<Vec<_>>();
            assert_eq!(l.now().waits_on(&t4), ["T2"], "it changes the same files");
            assert!(l.now().builds_on(&t4).is_empty(), "it has its own to fix");
            assert_eq!((left(&l, "T1"), left(&l, "T2")), (vec![], vec!["I1".to_string()]), "T2 is at it");
            assert_eq!(l.now().followed("T3", &["I1".into()])["I1"].as_deref(), Some("T2"));
            l.log.add(ev(end).subtask("T2").data(json!({})));
            assert!(l.now().waits_on(&t4).is_empty() && !l.now().moot("T4", &["I2".into()]), "{end}");
            assert!(l.now().moot("T3", &["I1".into()]), "{end}: nothing to follow");
            assert_eq!(l.now().followed("T3", &["I1".into()])["I1"], None, "{end}: nobody made it");
            assert_eq!(left(&l, "T1"), ["I1"], "{end}: taken up by whose work it is about");
        }
    }

    /// Kept as it was, a result is not looked at again: only a new one is.
    #[test]
    fn a_kept_result_is_no_new_work() {
        for (data, next) in [(json!({ "kept": true, "unchanged": ["I1"] }), Step::Done), (json!({}), Step::Critique(2))]
        {
            let mut l = Loop::started();
            l.does("T1", json!({}));
            l.open("f1", Some("T1"));
            l.find(1, Some("T1"));
            l.done("subtask.succeeded", json!({}));
            l.sent(&[("T1", "I1")], &[]);
            l.add("issue.declined", json!({ "id": "I1", "reason": "用户要的" }));
            l.does("T1", data);
            assert_eq!(l.now().next(Some("T1"), ""), next);
        }
    }

    /// What waits on a critiqued subtask is not held for good: kept as it was while something else is said of it,
    /// it is looked at again, and fixed by somebody else, it is once they are done.
    #[test]
    fn a_subtasks_critique_goes_on_without_a_new_result_of_its_own() {
        let t1 = Some("T1");
        let found = |by: Option<&str>| {
            let mut l = Loop::started();
            l.does("T1", json!({}));
            l.does("T2", json!({}));
            l.open("f1", t1);
            l.find(1, t1);
            l.done("subtask.succeeded", json!({}));
            l.sent(&[(by.unwrap_or("T1"), "I1")], &[]);
            assert_eq!(l.now().next(t1, ""), Step::Wait, "being fixed");
            l
        };
        let mut l = found(None);
        l.raise("fault", t1, None);
        l.add("issue.declined", json!({ "id": "I1", "reason": "用户要的" }));
        l.does("T1", json!({ "kept": true, "unchanged": ["I1"] }));
        assert_eq!(l.now().next(t1, ""), Step::Critique(2), "whether what the lead raised is so");

        let mut l = found(Some("T2"));
        l.does("T1", json!({}));
        assert_eq!(l.now().next(t1, ""), Step::Wait, "T2 is still at it");
        l.does("T2", json!({}));
        assert_eq!(l.now().next(t1, ""), Step::Critique(2));

        let mut l = found(None);
        l.log.add(ev("subtask.failed").subtask("T1").data(json!({})));
        assert_eq!(l.now().next(t1, ""), Step::Wait, "nothing new to look at until the lead has it done again");
    }

    /// Work that could not follow a fix is owed once that is made, by whoever makes it: not before, not when the
    /// issue stays as it is, and not once it was done again, the lead was told, or the whole was looked at.
    #[test]
    fn what_could_not_follow_a_fix_is_owed_once_it_is_made() {
        let owed =
            |l: &Loop| l.now().owed().map(|o| (o.subtask.clone(), o.issue.clone(), o.by.clone())).collect::<Vec<_>>();
        let start = |unsent: bool| {
            let mut l = Loop::started();
            for t in ["T1", "T2", "T3"] {
                l.does(t, json!({}));
            }
            l.open("f1", None);
            l.find(1, Some("T1"));
            l.done("subtask.succeeded", json!({}));
            let mut d = json!({ "critique": "C1", "lead": [], "subtasks": [{ "subtask": "T1", "issues": ["I1"] }] });
            match unsent {
                true => d["unsent"] = json!([{ "subtask": "T3", "issue": "I1" }]),
                false => {
                    let follows = json!({ "subtask": "T3", "issues": [], "follows": ["I1"], "after": ["T1"] });
                    d["subtasks"].as_array_mut().unwrap().push(follows);
                }
            }
            l.add("issue.sent_back", d);
            assert!(owed(&l).is_empty() && !l.now().with_lead(), "not made yet");
            l
        };
        let is = |by: &str| vec![("T3".to_string(), "I1".to_string(), by.to_string())];

        let ends: [(&str, Option<&str>, Value); 4] = [
            ("subtask.succeeded", Some("T3"), json!({})),
            ("issue.declined", None, json!({ "id": "I1", "reason": "用户要的" })),
            ("run.delivery_held", None, json!({ "subtasks": ["T3"], "follows": [{ "subtask": "T3", "issue": "I1" }] })),
            ("subtask.skipped_by_decision", Some("T3"), json!({})),
        ];
        for (kind, subtask, data) in ends {
            let mut l = start(true);
            l.does("T1", json!({}));
            assert_eq!(owed(&l), is("T1"));
            l.add("run.delivery_held", json!({ "subtasks": ["T2"] }));
            assert_eq!(owed(&l), is("T1"), "told of something else");
            let e = ev(kind).data(data);
            l.log.add(match subtask {
                Some(t) => e.subtask(t),
                None => e,
            });
            assert!(owed(&l).is_empty(), "{kind}");
        }
        let mut l = start(true);
        l.does("T1", json!({ "unchanged": ["I1"] }));
        assert!(owed(&l).is_empty(), "left as it was: nothing to follow");
        let mut l = start(true);
        l.does("T1", json!({}));
        l.round("f2", 0);
        assert!(owed(&l).is_empty(), "looked at as it is");

        // It could go along, but the fix came to nothing first: made after all, by the same one or by another.
        for by in ["T1", "T2"] {
            let mut l = start(false);
            l.log.add(ev("subtask.failed").subtask("T1").data(json!({})));
            l.does("T3", json!({ "kept": true, "unchanged": ["I1"] }));
            assert!(owed(&l).is_empty(), "no fix to follow");
            if by == "T2" {
                l.add(
                    "issue.raised",
                    json!({ "id": "I1", "kind": "fault", "what": "w", "basis": "b", "subtask": "T2" }),
                );
            }
            l.log.add(ev("subtask.reopened").subtask(by).data(json!({ "reason": "lead_retry" })));
            l.does(by, json!({}));
            assert_eq!(owed(&l), is(by));
        }
        let mut l = start(false);
        l.does("T1", json!({}));
        l.does("T3", json!({}));
        assert!(owed(&l).is_empty(), "it followed");
    }

    /// Back with issues of its own, a subtask starts whatever became of the rework of what it depends on; one that is
    /// not back is held by it as ever.
    #[test]
    fn rework_starts_though_a_dependency_was_called_off() {
        let t2: SubtaskDef = serde_json::from_value(
            json!({ "id": "T2", "title": "", "description": "", "member": "m1", "deps": ["T1"], "accept": [] }),
        )
        .unwrap();
        let mut l = Loop::started();
        l.does("T1", json!({}));
        l.does("T2", json!({}));
        l.open("f1", None);
        l.find(1, Some("T1"));
        l.done("subtask.succeeded", json!({}));
        l.sent(&[("T1", "I1")], &[]);
        l.log.add(ev("subtask.skipped_by_decision").subtask("T1").data(json!({})));
        assert_eq!(l.now().builds_on(&t2), ["T1"]);
        l.open("f1", None);
        l.find(1, Some("T2"));
        l.done("subtask.succeeded", json!({}));
        l.sent(&[("T2", "I2")], &[]);
        assert!(l.now().waits_on(&t2).is_empty());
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

    /// Stopped with its critique under way, a round leaves nothing to wait for: the next is critiqued anew.
    #[test]
    fn a_round_that_was_stopped_is_waited_for_no_more() {
        let mut l = Loop::started();
        l.open("f1", None);
        l.done("subtask.skipped_by_decision", json!({}));
        assert_eq!(l.next("f1"), Step::Wait);
        l.add("run.round_stopped", json!({}));
        assert_eq!(l.next("f1"), Step::Critique(1));
        assert!(l.now().changed("f1", String::new), "it was not delivered");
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
        l.sent(&[("T1", "I1")], &[]);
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
        l.add("issue.reworked", json!({ "issues": ["I3"] }));
        assert!(l.now().over("T1"), "changed at least: nothing waits for that");
    }

    /// A subtask's critique has two rounds too: what waits on it starts once what the second found
    /// was worked on. The critique of the whole result takes in its work, and starts it none of its own.
    #[test]
    fn a_subtask_has_two_rounds_and_none_beside_the_whole_result() {
        let t1 = Some("T1");
        let mut l = Loop::started();
        l.does("T1", json!({}));
        for round in 1..=2 {
            assert_eq!(l.now().next(t1, ""), Step::Critique(round));
            l.open("f1", t1);
            l.find(1, t1);
            l.done("subtask.succeeded", json!({}));
            assert_eq!(l.now().next(t1, ""), Step::SendBack);
            l.sent(&[("T1", &format!("I{round}"))], &[]);
            assert!(l.now().next(t1, "") == Step::Wait && !l.now().over("T1"));
            l.does("T1", json!({}));
        }
        assert!(l.now().over("T1") && !l.now().going_on("T1"), "no third round");

        let mut l = Loop::started();
        l.does("T1", json!({}));
        l.open("f1", t1);
        l.done("subtask.succeeded", json!({}));
        l.open("f1", None);
        l.find(1, t1);
        l.done("subtask.succeeded", json!({}));
        assert_eq!((l.next("f1"), l.now().next(t1, "")), (Step::SendBack, Step::Done), "sent back once");
        l.decided("issue.sent_back");
        l.does("T1", json!({}));
        assert!(l.now().over("T1") && !l.now().going_on("T1"));
        assert_eq!(l.next("f2"), Step::Critique(2));
    }

    /// An artifact's new version changes the result with no file changed; a delivery starts the
    /// count over; the person having it merged lets its issues be.
    #[test]
    fn artifacts_deliveries_and_the_merge_asked_for() {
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
        l.add("run.merged", json!({ "result": "abc", "acceptedIssues": ["I1"] }));
        assert_eq!(l.now().issues.open().count(), 0);
        assert!(!l.now().changed("f9", || "f9".into()), "from what was merged on");
    }
}
