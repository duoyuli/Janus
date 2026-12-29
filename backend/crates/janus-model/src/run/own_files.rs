//! Whose the changes in the person's folder are, for a run that works in it without a copy: the
//! run's, or somebody else's (the person's, another session's). Janus looks at the changed files
//! again and again while the run works, since nothing says who wrote one: what a tool of the run's
//! names as edited, or what changed as one of its commands began or ended, is the run's; what changed
//! with none of them out is not; and what changed in the middle of a long command, or while Janus was
//! not there to look, may be either's. A delivery commits the run's files alone, and none of them when
//! one is, or may be, somebody else's too.

use crate::record::events::EventKind;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// What happened in the run between two looks.
#[derive(Clone, Debug, Default)]
pub struct Between {
    /// When the later look was taken, in milliseconds.
    pub at: i64,
    /// The files its tools say they edited, and how many times.
    pub edited: BTreeMap<String, u32>,
    /// A tool that names what it edits was out, or was heard to be over, as the later look was taken: it
    /// may have done what that look saw.
    pub editing: bool,
    /// A call that may change files it does not name (a command) began or ended.
    pub called: bool,
    /// Of a call that began, for each file when it was last written against when that was heard of: its
    /// agent says that a command runs a moment after it does.
    pub began: Option<Began>,
    /// Files written before an agent was given its turn, with no command out: none of that turn's did it.
    pub before: BTreeSet<String>,
    /// Such a call was out when the later look was taken.
    pub calling: bool,
    /// Another session works in the folder too: what a command changed may be its.
    pub shared: bool,
    /// The run was cut off at work and nobody looked since: whose a change is cannot be told.
    pub gap: bool,
    /// The run's agents are done for now: nothing they did is still to be heard of.
    pub settled: bool,
    /// Files written after all the calls heard of were over, by their times: what they hold now is not
    /// those calls' alone, however long the look took to get to them.
    pub after: BTreeSet<String>,
    /// Files written since a call was heard to begin, which is why this look is taken: the call may be writing
    /// them, and the next look tells.
    pub begun: BTreeSet<String>,
    /// The files of the commits its branch got since the earlier look.
    pub committed: Vec<String>,
}

/// The files a command that was heard to begin did not write: they were written too long before.
#[derive(Clone, Debug, Default)]
pub struct Began {
    /// Not even with the agent slow to say so.
    pub long_before: BTreeSet<String>,
    /// By more than a moment, which is as much as is given to a change an earlier look saw already.
    pub before: BTreeSet<String>,
}

/// One changed file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Changed {
    /// What it holds (`janus_base::files::state_of`).
    pub holds: String,
    /// The run changed it, or may have.
    pub ours: bool,
    /// Somebody else did, or may have.
    pub theirs: bool,
}

/// What one look found new (`run.own_files` `data`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub changed: BTreeMap<String, Changed>,
    /// Files that are as the last commit has them again.
    pub clean: Vec<String>,
    /// Files the run changed and committed itself before a look saw them changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub committed: Vec<String>,
}

/// How long a change waits for word of the call that did it.
pub const HEARD_WITHIN: i64 = 1000;

/// A changed file nobody is known to have changed yet.
#[derive(Clone, Debug)]
struct Unexplained {
    holds: String,
    /// When it was last seen to change.
    at: i64,
    /// How often it was seen to change, and how many edits of it were heard of since.
    changes: u32,
    edits: u32,
    /// How many looks have seen it hold this. A command that begins or ends explains what the look
    /// just before saw, not what had been there for longer.
    looks: u32,
    /// Written after a call that may have written it first.
    maybe: bool,
    /// There, or partly, before a turn began (`Between::before`): somebody else's but for what an edit says.
    before: bool,
}

/// The changed files of the folder a run works in, and whose they are, as far as told.
#[derive(Clone, Debug, Default)]
pub struct OwnFiles {
    files: BTreeMap<String, Changed>,
    /// Changed with nothing heard of that did all of it: the call that did may be heard of next.
    unexplained: BTreeMap<String, Unexplained>,
    /// A command was out at the last look, and a tool that edits.
    calling: bool,
    editing: bool,
    /// Every file the run changed since its result was last committed, whoever committed it since.
    work: BTreeSet<String>,
    /// Every file the run ever changed.
    ever: BTreeSet<String>,
}

impl Began {
    fn may_have_done(&self, path: &str, seen_already: bool) -> bool {
        !if seen_already { &self.before } else { &self.long_before }.contains(path)
    }
}

impl OwnFiles {
    /// As the events of a run left it.
    pub fn of<'a>(events: impl IntoIterator<Item = (EventKind, &'a Value)>) -> OwnFiles {
        let mut own = OwnFiles::default();
        for (kind, d) in events {
            match kind {
                EventKind::RunOwnFiles => {
                    if let Ok(seen) = Seen::deserialize(d) {
                        own.take(&seen);
                    }
                }
                _ => own.heard(kind),
            }
        }
        own
    }

    /// An event of another kind went on record.
    pub fn heard(&mut self, kind: EventKind) {
        if kind == EventKind::RunMerged {
            self.committed();
        }
    }

    fn take(&mut self, seen: &Seen) {
        for (path, c) in &seen.changed {
            if c.ours {
                self.work.insert(path.clone());
                self.ever.insert(path.clone());
            }
            self.files.insert(path.clone(), c.clone());
        }
        for path in &seen.clean {
            self.files.remove(path);
        }
        self.work.extend(seen.committed.iter().cloned());
        self.ever.extend(seen.committed.iter().cloned());
    }

    /// The run's result was committed: its work starts anew, and what is still changed in the folder
    /// is none of it.
    fn committed(&mut self) {
        self.work.clear();
        self.files.clear();
    }

    /// The changed files are `now` (`janus_base::files::differing`), after `between`. What is new, to
    /// put on record; `None` when nothing is.
    pub fn look(&mut self, now: &BTreeMap<String, String>, between: &Between) -> Option<Seen> {
        let was_calling = std::mem::replace(&mut self.calling, between.calling);
        let was_editing = std::mem::replace(&mut self.editing, between.editing);
        let unexplained = std::mem::take(&mut self.unexplained);
        let mut seen = Seen::default();
        for (path, holds) in now {
            if between.begun.contains(path) {
                self.unexplained.extend(unexplained.get(path).map(|w| (path.clone(), w.clone())));
                continue;
            }
            let before = self.files.get(path);
            if before.is_some_and(|b| b.holds == *holds) {
                continue;
            }
            let waited = unexplained.get(path);
            let edits = between.edited.get(path).copied().unwrap_or(0) + waited.map_or(0, |w| w.edits);
            let after = between.after.contains(path);
            let mut changed = match waited {
                Some(w) if w.holds == *holds => Unexplained { edits, looks: w.looks + 1, ..w.clone() },
                _ => Unexplained {
                    holds: holds.clone(),
                    at: between.at,
                    // The edits heard of were one change, and what was written after them another.
                    changes: waited.map_or(0, |w| w.changes)
                        + 1
                        + u32::from(after && between.edited.contains_key(path)),
                    edits,
                    looks: 1,
                    maybe: waited.is_some_and(|w| w.maybe),
                    before: waited.is_some_and(|w| w.before),
                },
            };
            changed.before |= between.before.contains(path);
            let begun = between.began.as_ref().is_some_and(|b| b.may_have_done(path, waited.is_some()));
            let called = between.called || begun;
            changed.maybe |= after && called;
            let running = between.calling || was_calling;
            let may_be_told = !between.settled && (between.editing || between.at - changed.at < HEARD_WITHIN);
            let (ours, theirs) = if between.gap {
                (true, true)
            } else if edits > 0 && changed.changes <= edits {
                (true, false)
            } else if between.shared && (called || running) {
                (true, true)
            } else if called
                && !after
                && !changed.before
                && changed.looks <= 2
                && (waited.is_none() || was_calling || was_editing || begun)
            {
                (true, false)
            } else if may_be_told {
                self.unexplained.insert(path.clone(), changed);
                continue;
            } else {
                // Changed more often than it was edited; in the middle of a command, or while a tool was out
                // that ended without saying what it edited, it may be the run's as well.
                (was_calling || edits > 0 || changed.maybe || called && was_editing, true)
            };
            let (o, t) = before.map_or((false, false), |b| (b.ours, b.theirs));
            seen.changed.insert(path.clone(), Changed { holds: holds.clone(), ours: o || ours, theirs: t || theirs });
        }
        let running = between.called || between.calling || was_calling;
        let its = |p: &&String| {
            (between.edited.contains_key(*p) || running && !between.shared)
                && !self.only_theirs(p)
                && !self.work.contains(*p)
        };
        seen.committed = between.committed.iter().filter(its).cloned().collect();
        seen.clean = self.files.keys().filter(|p| !now.contains_key(*p)).cloned().collect();
        self.take(&seen);
        (seen != Seen::default()).then_some(seen)
    }

    /// An agent is about to be given its turn: what is not told yet is none of that turn's.
    pub fn turn_opens(&mut self) {
        for change in self.unexplained.values_mut() {
            change.before = true;
        }
    }

    /// Whether some change is not told yet whose it is.
    pub fn waiting(&self) -> bool {
        !self.unexplained.is_empty()
    }

    /// The run's changes not committed yet, each with what it holds, and those of them somebody else
    /// changed too.
    pub fn to_commit(&self) -> (BTreeMap<String, String>, Vec<String>) {
        let ours = self.files.iter().filter(|(_, c)| c.ours);
        let files = ours.clone().map(|(p, c)| (p.clone(), c.holds.clone())).collect();
        (files, ours.filter(|(_, c)| c.theirs).map(|(p, _)| p.clone()).collect())
    }

    /// The changed files that are only somebody else's.
    pub fn others(&self) -> Vec<String> {
        self.files.iter().filter(|(_, c)| !c.ours).map(|(p, _)| p.clone()).collect()
    }

    /// Changed files that are only somebody else's.
    fn only_theirs(&self, path: &str) -> bool {
        self.files.get(path).is_some_and(|c| !c.ours)
    }

    /// Whether `path` is part of what the run did since its result was last committed.
    pub fn in_work(&self, path: &str) -> bool {
        self.work.contains(path) && !self.only_theirs(path)
    }

    /// Every file `in_work`.
    pub fn work_files(&self) -> BTreeSet<String> {
        self.work.iter().filter(|p| self.in_work(p)).cloned().collect()
    }

    /// Whether the run did anything since its result was last committed.
    pub fn worked(&self) -> bool {
        self.work.iter().any(|p| self.in_work(p))
    }

    /// Whether the run ever changed `path`.
    pub fn ever(&self, path: &str) -> bool {
        self.ever.contains(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn files(all: &[(&str, &str)]) -> BTreeMap<String, String> {
        all.iter().map(|(p, h)| (p.to_string(), h.to_string())).collect()
    }

    impl OwnFiles {
        /// A look two seconds after the one before.
        fn later(&mut self, now: &BTreeMap<String, String>, between: &Between) -> Option<Seen> {
            thread_local!(static CLOCK: std::cell::Cell<i64> = const { std::cell::Cell::new(0) });
            let at = CLOCK.get() + 2000;
            CLOCK.set(at);
            self.look(now, &Between { at, ..between.clone() })
        }
    }

    /// What agents were seen to do: other calls begin and end while an edit is under way, and one file is edited
    /// again before its first edit was heard of. A change that no edit accounts for makes it shared.
    #[test]
    fn edits_are_told_however_late_they_are_heard_of() {
        let one = |holds: &str| files(&[("a", holds)]);
        let out = Between { editing: true, ..quiet() };
        let mut own = OwnFiles::default();
        for _ in 0..3 {
            assert_eq!(own.later(&one("1"), &out), None, "its edit is still out");
        }
        own.later(&one("1"), &edited("a"));
        assert_eq!(told(&own), (v(&["a"]), v(&[])));

        // Edited twice in a row, the second seen before the first was heard of.
        let mut own = OwnFiles::default();
        assert_eq!(own.later(&one("1"), &out), None);
        assert_eq!(own.later(&one("2"), &Between { editing: true, ..edited("a") }), None);
        own.later(&one("2"), &edited("a"));
        assert_eq!(told(&own), (v(&["a"]), v(&[])));

        // The person wrote it while an edit was out: two changes, one edit.
        let mut own = OwnFiles::default();
        assert_eq!(own.later(&one("theirs"), &out), None);
        assert_eq!(own.later(&one("both"), &edited("a")), None, "another edit may be heard of within a second");
        own.later(&one("both"), &quiet());
        assert_eq!(told(&own), (v(&["a"]), v(&["a"])));

        // An edit that ended without naming a file, or failed halfway, explains what was seen of it.
        let mut own = OwnFiles::default();
        assert_eq!(own.later(&one("1"), &out), None);
        own.later(&one("1"), &Between { called: true, ..quiet() });
        assert_eq!(told(&own), (v(&["a"]), v(&[])));

        // A command explains what the look just before it saw, not what two looks had seen already.
        let begins = Between { began: Some(Began::default()), ..quiet() };
        let mut own = OwnFiles::default();
        assert_eq!(own.look(&one("1"), &Between { at: 100, ..quiet() }), None);
        assert_eq!(own.look(&one("1"), &Between { at: 300, ..quiet() }), None);
        assert_eq!(own.look(&one("1"), &Between { at: 600, ..begins }), None);
        assert!(!own.look(&one("1"), &Between { at: 1200, ..quiet() }).unwrap().changed["a"].ours);

        // Written after the command, or the edit, was over, while the look was still at it.
        for between in [Between { called: true, ..quiet() }, edited("a")] {
            let mut own = OwnFiles::default();
            own.later(&one("its"), &between);
            assert_eq!(told(&own), (v(&["a"]), v(&[])));
            let mut own = OwnFiles::default();
            own.later(&one("both"), &Between { after: ["a".to_string()].into(), ..between });
            own.later(&one("both"), &quiet());
            assert_eq!(told(&own), (v(&["a"]), v(&["a"])));
        }

        // Looks close to each other wait as long as one a while later.
        let mut own = OwnFiles::default();
        assert_eq!(own.look(&one("1"), &Between { at: 100, ..quiet() }), None);
        assert_eq!(own.look(&one("1"), &Between { at: 300, ..quiet() }), None);
        assert!(own.look(&one("1"), &Between { at: 1200, ..quiet() }).unwrap().changed["a"].theirs);
    }

    fn edited(path: &str) -> Between {
        Between { edited: [(path.to_string(), 1)].into(), ..Default::default() }
    }

    /// A command heard of a moment after a look saw what it did explains that; one heard of later
    /// does not.
    #[test]
    fn a_command_heard_of_right_after_a_look_did_what_it_saw() {
        let long_ago = Began { before: ["a".to_string()].into(), ..Began::default() };
        for (began, theirs) in [(Began::default(), false), (long_ago, true)] {
            let mut own = OwnFiles::default();
            assert_eq!(own.later(&files(&[("a", "1")]), &quiet()), None);
            let began = Between { began: Some(began), calling: true, ..Default::default() };
            let seen = own.later(&files(&[("a", "1")]), &began).unwrap();
            assert_eq!((seen.changed["a"].ours, seen.changed["a"].theirs), (!theirs, theirs));
        }
    }

    /// What was in the folder before a turn is not that turn's, however soon it runs a command and whatever
    /// that adds to the same file; an edit heard of late still says who made it.
    #[test]
    fn what_was_there_before_a_turn_is_not_its_commands() {
        let command = || Between { called: true, ..quiet() };
        let before = || Between { before: ["a".to_string()].into(), ..command() };
        let mut own = OwnFiles::default();
        own.later(&files(&[("a", "1")]), &before());
        own.later(&files(&[("a", "1")]), &quiet());
        assert_eq!((told(&own).0, own.others()), (v(&[]), v(&["a"])));

        for (then, ours) in [(command(), false), (edited("a"), true)] {
            let mut own = OwnFiles::default();
            assert_eq!(own.look(&files(&[("a", "1")]), &quiet()), None);
            own.turn_opens();
            own.look(&files(&[("a", "1")]), &Between { at: 100, ..then });
            own.later(&files(&[("a", "1")]), &quiet());
            assert_eq!(own.others().is_empty(), ours);
        }
        let mut own = OwnFiles::default();
        assert_eq!(own.look(&files(&[("a", "1")]), &quiet()), None);
        own.turn_opens();
        own.later(&files(&[("a", "2")]), &Between { calling: true, ..quiet() });
        own.later(&files(&[("a", "2")]), &command());
        assert_eq!(told(&own), (v(&["a"]), v(&["a"])), "both changed it");
    }

    /// A commit made while a command of the run's was out has its work, though no look saw the files
    /// changed; one the person made of their own files, or with nothing of the run's out, has none.
    #[test]
    fn what_it_committed_between_two_looks_is_its_work() {
        let commit = |of: &[&str]| Between { committed: v(of), ..quiet() };
        let mut own = OwnFiles::default();
        own.later(&files(&[("theirs", "1")]), &Between { settled: true, ..quiet() });
        assert_eq!(own.later(&files(&[("theirs", "1")]), &commit(&["other"])), None);
        let seen = own.later(&files(&[]), &Between { called: true, ..commit(&["made", "theirs"]) }).unwrap();
        assert_eq!((seen.committed.clone(), own.worked()), (v(&["made"]), true));
        assert!(own.in_work("made") && !own.in_work("theirs") && told(&own).0.is_empty());
        let back = OwnFiles::of([(EventKind::RunOwnFiles, &json!(seen))]);
        assert!(back.worked() && back.ever("made"));
        let seen =
            own.later(&files(&[]), &Between { edited: [("b".to_string(), 1)].into(), ..commit(&["b", "c"]) }).unwrap();
        assert_eq!(seen.committed, ["b"]);
    }

    fn quiet() -> Between {
        Between::default()
    }

    /// The run's files with those shared.
    fn told(own: &OwnFiles) -> (Vec<String>, Vec<String>) {
        let (files, shared) = own.to_commit();
        (files.into_keys().collect(), shared)
    }

    fn v(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| s.to_string()).collect()
    }

    /// What a tool names and what a call did are the run's; what changed while nothing ran is not,
    /// and a file changed by both is shared, whichever came first.
    #[test]
    fn a_change_is_told_by_what_ran_when_it_was_made() {
        let mut own = OwnFiles::default();
        assert_eq!(own.later(&files(&[]), &quiet()), None);
        own.later(&files(&[("a", "1")]), &edited("a"));
        own.later(&files(&[("a", "1"), ("made", "1")]), &Between { called: true, ..quiet() });
        assert_eq!(told(&own), (v(&["a", "made"]), v(&[])));

        // The person writes a new file, then changes one of the run's.
        let now = files(&[("a", "1"), ("made", "1"), ("theirs", "1")]);
        assert_eq!(own.later(&now, &quiet()), None, "the call that did it may be heard of next");
        assert!(!own.later(&now, &quiet()).unwrap().changed["theirs"].ours);
        assert_eq!(told(&own), (v(&["a", "made"]), v(&[])));
        let now = files(&[("a", "2"), ("made", "1"), ("theirs", "1")]);
        own.later(&now, &quiet());
        own.later(&now, &quiet());
        assert_eq!(told(&own), (v(&["a", "made"]), v(&["a"])));
        // The run changing it again does not make it the run's alone.
        own.later(&files(&[("a", "3"), ("made", "1"), ("theirs", "2")]), &edited("a"));
        assert_eq!(told(&own), (v(&["a", "made"]), v(&["a"])));
        assert!(own.in_work("a") && !own.in_work("theirs"));

        // Clean again (the person committed or took it back), it starts anew.
        let seen = own.later(&files(&[("theirs", "2")]), &quiet()).unwrap();
        assert_eq!(seen.clean, ["a", "made"]);
        own.later(&files(&[("a", "4"), ("theirs", "2")]), &edited("a"));
        assert_eq!(told(&own), (v(&["a"]), v(&[])));
    }

    /// A change seen while a command was out is the command's when it ends next, and may be anybody's
    /// when it is still out after another look; seen with nothing out, only a tool naming the file
    /// makes it the run's.
    #[test]
    fn a_change_seen_before_its_call_is_heard_of_waits_one_look() {
        let out = Between { calling: true, ..quiet() };
        let ended = Between { called: true, ..quiet() };
        let after = |first: &Between, then: &Between| {
            let mut own = OwnFiles::default();
            assert_eq!(own.later(&files(&[("a", "1")]), first), None);
            let seen = own.later(&files(&[("a", "1")]), then).unwrap();
            (seen.changed["a"].ours, seen.changed["a"].theirs)
        };
        let (ours, theirs, either) = ((true, false), (false, true), (true, true));
        assert_eq!([after(&out, &ended), after(&out, &edited("a")), after(&quiet(), &edited("a"))], [ours; 3]);
        assert_eq!([after(&quiet(), &quiet()), after(&quiet(), &ended)], [theirs; 2]);
        assert_eq!(after(&out, &out), either);
        // With another session in the folder a command's changes may be its too.
        assert_eq!(after(&out, &Between { shared: true, ..ended.clone() }), either);
        // Somebody wrote it, then the run did: the second look finds something else in it.
        let mut own = OwnFiles::default();
        own.later(&files(&[("a", "1")]), &quiet());
        own.later(&files(&[("a", "2")]), &edited("a"));
        own.later(&files(&[("a", "2")]), &quiet());
        assert_eq!(told(&own), (v(&["a"]), v(&["a"])));
        // At the end nothing waits, and what nobody was there to see may be anybody's.
        let mut own = OwnFiles::default();
        let seen = own.later(&files(&[("a", "1")]), &Between { settled: true, ..quiet() }).unwrap();
        assert!(seen.changed["a"].theirs && !seen.changed["a"].ours);
        own.later(&files(&[("a", "1"), ("b", "1")]), &Between { gap: true, ..quiet() });
        assert_eq!(told(&own), (v(&["b"]), v(&["b"])));
    }

    /// The record brings it back: what changed while nobody looked is somebody else's, and a commit
    /// starts the work anew.
    #[test]
    fn it_comes_back_from_the_record() {
        let mut own = OwnFiles::default();
        let first = json!(own.later(&files(&[("a", "1"), ("b", "1")]), &Between { called: true, ..quiet() }).unwrap());
        let mut back = OwnFiles::of([(EventKind::RunOwnFiles, &first)]);
        assert_eq!(told(&back), told(&own));
        assert_eq!(back.later(&files(&[("a", "1"), ("b", "1")]), &quiet()), None);
        back.later(&files(&[("a", "2"), ("b", "1")]), &Between { settled: true, ..quiet() });
        assert_eq!(told(&back).1, ["a"]);

        let merged = json!({});
        let mut back = OwnFiles::of([(EventKind::RunOwnFiles, &first), (EventKind::RunMerged, &merged)]);
        assert!(!back.worked() && back.ever("a") && !back.in_work("a"));
        // The person changes a file of the commit: it is not the run's any more.
        back.later(&files(&[("a", "2")]), &Between { settled: true, ..quiet() });
        assert_eq!((told(&back), back.worked()), ((v(&[]), v(&[])), false));
    }
}
