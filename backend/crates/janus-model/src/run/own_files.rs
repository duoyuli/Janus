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
    /// The files its tools say they edited.
    pub edited: BTreeSet<String>,
    /// A call that may change files it does not name (a command) began or ended.
    pub called: bool,
    /// The call began right after the earlier look, which may have seen what it did: its agent says that
    /// a command runs a moment after it does.
    pub fresh: bool,
    /// Such a call was out when the later look was taken.
    pub calling: bool,
    /// Another session works in the folder too: what a command changed may be its.
    pub shared: bool,
    /// The run was cut off at work and nobody looked since: whose a change is cannot be told.
    pub gap: bool,
    /// The run's agents are done for now: nothing they did is still to be heard of.
    pub settled: bool,
    /// The files of the commits its branch got since the earlier look.
    pub committed: Vec<String>,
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

/// The changed files of the folder a run works in, and whose they are, as far as told.
#[derive(Clone, Debug, Default)]
pub struct OwnFiles {
    files: BTreeMap<String, Changed>,
    /// Changed at the last look with no call beginning or ending, and what each held: the call that
    /// did it may be heard of next.
    unexplained: BTreeMap<String, String>,
    /// A call was out at the last look.
    calling: bool,
    /// Every file the run changed since its result was last committed, whoever committed it since.
    work: BTreeSet<String>,
    /// Every file the run ever changed.
    ever: BTreeSet<String>,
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
        let unexplained = std::mem::take(&mut self.unexplained);
        let mut seen = Seen::default();
        for (path, holds) in now {
            let before = self.files.get(path);
            if before.is_some_and(|b| b.holds == *holds) {
                continue;
            }
            let waited = unexplained.get(path);
            let running = between.calling || was_calling;
            let (ours, theirs) = if between.gap {
                (true, true)
            } else if between.edited.contains(path) {
                // Seen before with the same in it, it was written before its call was heard of.
                (true, waited.is_some_and(|before| before != holds))
            } else if between.shared && (between.called || running) {
                (true, true)
            } else if between.called && (waited.is_none() || was_calling || between.fresh) {
                (true, false)
            } else if waited.is_none() && !between.settled {
                self.unexplained.insert(path.clone(), holds.clone());
                continue;
            } else {
                // In the middle of a command it may be the command's as well.
                (was_calling, true)
            };
            let (o, t) = before.map_or((false, false), |b| (b.ours, b.theirs));
            seen.changed.insert(path.clone(), Changed { holds: holds.clone(), ours: o || ours, theirs: t || theirs });
        }
        let running = between.called || between.calling || was_calling;
        let its = |p: &&String| {
            (between.edited.contains(*p) || running && !between.shared)
                && !self.only_theirs(p)
                && !self.work.contains(*p)
        };
        seen.committed = between.committed.iter().filter(its).cloned().collect();
        seen.clean = self.files.keys().filter(|p| !now.contains_key(*p)).cloned().collect();
        self.take(&seen);
        (seen != Seen::default()).then_some(seen)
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

    fn edited(path: &str) -> Between {
        Between { edited: [path.to_string()].into(), ..Default::default() }
    }

    /// A command heard of a moment after a look saw what it did explains that; one heard of later
    /// does not.
    #[test]
    fn a_command_heard_of_right_after_a_look_did_what_it_saw() {
        for (fresh, theirs) in [(true, false), (false, true)] {
            let mut own = OwnFiles::default();
            assert_eq!(own.look(&files(&[("a", "1")]), &quiet()), None);
            let began = Between { called: true, calling: true, fresh, ..Default::default() };
            let seen = own.look(&files(&[("a", "1")]), &began).unwrap();
            assert_eq!((seen.changed["a"].ours, seen.changed["a"].theirs), (!theirs, theirs));
        }
    }

    /// A commit made while a command of the run's was out has its work, though no look saw the files
    /// changed; one the person made of their own files, or with nothing of the run's out, has none.
    #[test]
    fn what_it_committed_between_two_looks_is_its_work() {
        let commit = |of: &[&str]| Between { committed: v(of), ..quiet() };
        let mut own = OwnFiles::default();
        own.look(&files(&[("theirs", "1")]), &Between { settled: true, ..quiet() });
        assert_eq!(own.look(&files(&[("theirs", "1")]), &commit(&["other"])), None);
        let seen = own.look(&files(&[]), &Between { called: true, ..commit(&["made", "theirs"]) }).unwrap();
        assert_eq!((seen.committed.clone(), own.worked()), (v(&["made"]), true));
        assert!(own.in_work("made") && !own.in_work("theirs") && told(&own).0.is_empty());
        let back = OwnFiles::of([(EventKind::RunOwnFiles, &json!(seen))]);
        assert!(back.worked() && back.ever("made"));
        let seen = own.look(&files(&[]), &Between { edited: ["b".to_string()].into(), ..commit(&["b", "c"]) }).unwrap();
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
        assert_eq!(own.look(&files(&[]), &quiet()), None);
        own.look(&files(&[("a", "1")]), &edited("a"));
        own.look(&files(&[("a", "1"), ("made", "1")]), &Between { called: true, ..quiet() });
        assert_eq!(told(&own), (v(&["a", "made"]), v(&[])));

        // The person writes a new file, then changes one of the run's.
        let now = files(&[("a", "1"), ("made", "1"), ("theirs", "1")]);
        assert_eq!(own.look(&now, &quiet()), None, "the call that did it may be heard of next");
        assert!(!own.look(&now, &quiet()).unwrap().changed["theirs"].ours);
        assert_eq!(told(&own), (v(&["a", "made"]), v(&[])));
        let now = files(&[("a", "2"), ("made", "1"), ("theirs", "1")]);
        own.look(&now, &quiet());
        own.look(&now, &quiet());
        assert_eq!(told(&own), (v(&["a", "made"]), v(&["a"])));
        // The run changing it again does not make it the run's alone.
        own.look(&files(&[("a", "3"), ("made", "1"), ("theirs", "2")]), &edited("a"));
        assert_eq!(told(&own), (v(&["a", "made"]), v(&["a"])));
        assert!(own.in_work("a") && !own.in_work("theirs"));

        // Clean again (the person committed or took it back), it starts anew.
        let seen = own.look(&files(&[("theirs", "2")]), &quiet()).unwrap();
        assert_eq!(seen.clean, ["a", "made"]);
        own.look(&files(&[("a", "4"), ("theirs", "2")]), &edited("a"));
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
            assert_eq!(own.look(&files(&[("a", "1")]), first), None);
            let seen = own.look(&files(&[("a", "1")]), then).unwrap();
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
        own.look(&files(&[("a", "1")]), &quiet());
        own.look(&files(&[("a", "2")]), &edited("a"));
        assert_eq!(told(&own), (v(&["a"]), v(&["a"])));
        // At the end nothing waits, and what nobody was there to see may be anybody's.
        let mut own = OwnFiles::default();
        let seen = own.look(&files(&[("a", "1")]), &Between { settled: true, ..quiet() }).unwrap();
        assert!(seen.changed["a"].theirs && !seen.changed["a"].ours);
        own.look(&files(&[("a", "1"), ("b", "1")]), &Between { gap: true, ..quiet() });
        assert_eq!(told(&own), (v(&["b"]), v(&["b"])));
    }

    /// The record brings it back: what changed while nobody looked is somebody else's, and a commit
    /// starts the work anew.
    #[test]
    fn it_comes_back_from_the_record() {
        let mut own = OwnFiles::default();
        let first = json!(own.look(&files(&[("a", "1"), ("b", "1")]), &Between { called: true, ..quiet() }).unwrap());
        let mut back = OwnFiles::of([(EventKind::RunOwnFiles, &first)]);
        assert_eq!(told(&back), told(&own));
        assert_eq!(back.look(&files(&[("a", "1"), ("b", "1")]), &quiet()), None);
        back.look(&files(&[("a", "2"), ("b", "1")]), &Between { settled: true, ..quiet() });
        assert_eq!(told(&back).1, ["a"]);

        let merged = json!({});
        let mut back = OwnFiles::of([(EventKind::RunOwnFiles, &first), (EventKind::RunMerged, &merged)]);
        assert!(!back.worked() && back.ever("a") && !back.in_work("a"));
        // The person changes a file of the commit: it is not the run's any more.
        back.look(&files(&[("a", "2")]), &Between { settled: true, ..quiet() });
        assert_eq!((told(&back), back.worked()), ((v(&[]), v(&[])), false));
    }
}
