//! A run that changes the person's folder itself, without a copy (`janus_model::worktrees::judge`):
//! which changed files are its own (`OwnFiles`), told by looking at the folder as its commands begin
//! and end and every few seconds in between, and what else is at work in the folder.

use super::*;
use crate::store::RunsDb;
use janus_model::run::own_files::{Began, Between, HEARD_WITHIN, OwnFiles};
use janus_model::worktrees::{changed_between, rev};
use janus_session::{Before, DirectSnap, row_title};
use std::sync::Weak;
use std::time::{Instant, SystemTime};

/// How often the folder is looked at while the run's agents work, so that what the person changes
/// is seen before an agent edits the same file; a look that takes long is followed by a rest of ten
/// times as long.
const EVERY: Duration = Duration::from_secs(2);
/// With nobody in a turn and no call beginning or ending for this long, nobody looks until the next.
const QUIET: Duration = Duration::from_secs(60);
/// A command that begins explains what was written this recently: its agent may have begun it before saying
/// so. By the files' own times: a look may take many seconds, and rest for many more.
const JUST_NOW: Duration = Duration::from_secs(5);
/// The same for what a look saw before the command was heard of.
const AT_ONCE: Duration = Duration::from_secs(1);
/// Word of an edit comes within this, or a change is nobody's of the run.
const WORD: Duration = Duration::from_millis(HEARD_WITHIN as u64);

/// The repository a run changes in the person's folder itself, and what it did there so far.
pub struct Direct {
    /// The repository's top folder.
    pub repo: PathBuf,
    /// The branch it started on, where a delivery commits.
    pub branch: String,
    files: StdMutex<OwnFiles>,
    since: StdMutex<Since>,
    /// One look at a time, on record in the order they were taken. Taken before the other two.
    looking: StdMutex<()>,
}

/// When a look is taken.
enum Look {
    /// A call was heard to begin.
    Begins,
    Between,
    /// This session is about to begin a turn.
    Opens(SessionKey),
    /// The run's agents are done for now.
    Settled,
}

/// What happened since the last look.
#[derive(Default)]
struct Since {
    edited: std::collections::BTreeMap<String, u32>,
    called: bool,
    /// The commands heard to begin, and when, whose look for that is not over yet: other looks may come first.
    beginning: HashMap<(SessionKey, String), SystemTime>,
    /// Between when, before a turn began, a file may have been written that the look before it missed.
    openings: Vec<(SystemTime, SystemTime)>,
    /// See `Between::gap`.
    gap: bool,
    /// A chat was at work in the folder since the last look, and is not any more.
    visited: bool,
    /// The commands out now, by session and call, and the calls that edit the files they name.
    out: HashSet<(SessionKey, String)>,
    editing: HashSet<(SessionKey, String)>,
    /// When a call last began or ended.
    moved: Option<Instant>,
    /// When a call was last heard to be over, which its look may come long after: it waits for one going on.
    over_at: Option<SystemTime>,
    /// Somebody looks every `EVERY`.
    sampled: bool,
    /// The last look could not tell the changed files: too many, or git failed.
    lost: bool,
    /// The commit its branch was at then; `None` before the first, and once Janus committed there.
    tip: Option<String>,
}

impl Direct {
    pub(crate) fn new(repo: PathBuf, branch: String) -> Direct {
        Direct { repo, branch, files: StdMutex::default(), since: StdMutex::default(), looking: StdMutex::default() }
    }

    /// As its record left it; `cut_off`: at work when Janus stopped, so what changed since the last
    /// look may be its or anybody's.
    pub(super) fn restored(snap: DirectSnap, events: &[Event], cut_off: bool) -> Direct {
        let direct = Direct::new(snap.repo, snap.branch);
        let none = Value::Null;
        let told = events.iter().map(|e| (e.kind(), e.data.as_ref().unwrap_or(&none)));
        *direct.files.lock().unwrap() = OwnFiles::of(told);
        direct.since.lock().unwrap().gap = cut_off;
        direct
    }

    /// Does `then` while another look keeps those of the calls that begin and end waiting.
    #[cfg(test)]
    pub(crate) fn as_a_look_goes_on(&self, then: impl FnOnce()) {
        let _looking = self.looking.lock().unwrap();
        then();
    }

    /// How many commands are out, whether a call that is over waits for its look, and how many that begin do.
    #[cfg(test)]
    pub(crate) fn calls(&self) -> (usize, bool, usize) {
        let since = self.since.lock().unwrap();
        (since.out.len(), since.over_at.is_some(), since.beginning.len())
    }

    /// A chat's turn in the folder is over (`GoalRuns::chat_was_there`): it may be over before the next look.
    pub(crate) fn visited(&self) {
        self.since.lock().unwrap().visited = true;
    }

    pub(super) fn files(&self) -> std::sync::MutexGuard<'_, OwnFiles> {
        self.files.lock().unwrap()
    }

    /// A turn is about to begin, after a look that was taken from `from` on: whatever that saw or missed is
    /// not the turn's. With a command of another's out it may be that one's.
    fn turn_opens(&self, from: SystemTime) {
        let mut since = self.since.lock().unwrap();
        if since.out.is_empty() && !since.called && since.beginning.is_empty() {
            self.files().turn_opens();
            since.openings.push((from, SystemTime::now()));
        }
    }

    /// Whether the changed files could not be told at the last look.
    pub(super) fn lost(&self) -> bool {
        self.since.lock().unwrap().lost
    }

    /// Event `e` went into the run's log. An attempt that ended leaves no command of its out: one
    /// that was cut off never says so.
    pub(super) fn heard(&self, e: &Event) {
        self.files().heard(e.kind());
        if e.kind() == EventKind::RunMerged {
            self.since.lock().unwrap().tip = None;
        }
        let over = match (e.kind(), e.subtask.as_deref()) {
            (EventKind::RunDelivered | EventKind::LeadFailed, _) => SessionKey::Lead,
            (EventKind::AttemptFailed | EventKind::SubtaskSucceeded | EventKind::SubtaskReopened, Some(id)) => {
                SessionKey::subtask(id)
            }
            _ => return,
        };
        let mut since = self.since.lock().unwrap();
        since.out.retain(|(session, _)| *session != over);
        since.editing.retain(|(session, _)| *session != over);
    }
}

/// When what is at `path` was last written, moved or made there, as far as its times tell; for one that is
/// not there, when something last came to its folder or left it.
fn written_at(path: &Path) -> Option<SystemTime> {
    let Ok(m) = std::fs::symlink_metadata(path) else { return std::fs::metadata(path.parent()?).ok()?.modified().ok() };
    let times = [m.modified().ok(), m.created().ok(), janus_base::sys::status_changed(&m)];
    times.into_iter().flatten().max()
}

/// Whether `call` changes files without saying which, as far as its kind tells: a command, a tool
/// Janus does not know. One that reads changes none, one that edits names them.
fn command(call: &Value) -> bool {
    !harmless(call) && !matches!(call["kind"].as_str(), Some("edit" | "delete" | "move"))
}

fn harmless(call: &Value) -> bool {
    matches!(call["kind"].as_str(), Some("read" | "search" | "fetch" | "think" | "switch_mode"))
        || janus_session::calls::janus_own(call)
}

impl Runs {
    /// Call `id` of `run` began (`Holder::call_began`).
    pub(super) fn watch_call_began(&self, run: &Run, session: SessionKey, id: &str, call: &Value) {
        let Some(direct) = run.direct.as_ref().filter(|_| !harmless(call)) else { return };
        let (command, call_of) = (command(call), (session, id.to_string()));
        {
            let mut since = direct.since.lock().unwrap();
            since.moved = Some(Instant::now());
            if command {
                since.beginning.insert(call_of.clone(), SystemTime::now());
            } else {
                since.editing.insert(call_of.clone());
            }
        }
        self.look_as(run, Look::Begins);
        if command {
            let mut since = direct.since.lock().unwrap();
            since.beginning.remove(&call_of);
            since.out.insert(call_of);
            // What changes right after is the command's too.
            since.called = true;
        }
        self.keep_looking(run);
    }

    /// Call `id` of `run` is over (`Holder::call_over`), having edited `edited`.
    pub(super) fn watch_call_over(&self, run: &Run, session: SessionKey, id: &str, call: &Value, edited: &[String]) {
        let Some(direct) = &run.direct else { return };
        {
            let mut since = direct.since.lock().unwrap();
            let call_of = (session, id.to_string());
            let was_out = since.out.remove(&call_of);
            since.editing.remove(&call_of);
            if harmless(call) && !was_out {
                return;
            }
            since.moved = Some(Instant::now());
            since.over_at = Some(SystemTime::now());
            // One that edits without naming what counts as a command.
            since.called |= was_out || command(call) || edited.is_empty();
            for path in edited {
                if let Some(Place::Inside(p)) = run.tree.place(path) {
                    *since.edited.entry(p.as_str().to_string()).or_default() += 1;
                }
            }
        }
        self.look(run, false);
        self.keep_looking(run);
    }

    /// Look at the folder `run` changes itself, and put on record what changed since the last look
    /// and whose it is (`run.own_files`). `settled`: its agents are done for now.
    pub(super) fn look(&self, run: &Run, settled: bool) {
        self.look_as(run, if settled { Look::Settled } else { Look::Between });
    }

    fn look_as(&self, run: &Run, why: Look) {
        let Some(direct) = &run.direct else { return };
        let _one = direct.looking.lock().unwrap();
        // Who else is at work is asked with the lock held: whoever begins a turn after this looks first too.
        let settled = match &why {
            Look::Settled => true,
            Look::Opens(session) => !run.others_at_work(session),
            Look::Begins | Look::Between => false,
        };
        let (edited, called, beginning, gap, was_out, was_editing, over_at, heard) = {
            let mut since = direct.since.lock().unwrap();
            let over_at = since.over_at.take();
            let heard = over_at.filter(|_| !matches!(why, Look::Begins)).unwrap_or_else(SystemTime::now);
            (
                std::mem::take(&mut since.edited),
                std::mem::take(&mut since.called),
                since.beginning.values().min().copied(),
                std::mem::take(&mut since.gap),
                !since.out.is_empty(),
                !since.editing.is_empty(),
                over_at,
                heard,
            )
        };
        // A chat says it was there before it is out of its turn, so one of the two tells.
        let there = self.direct_run_there(&direct.repo, &run.hub.id).is_some() || self.chat_in_turn(&direct.repo);
        let shared = std::mem::take(&mut direct.since.lock().unwrap().visited) || there;
        let now = janus_base::files::differing(&direct.repo);
        // After the files: what is committed in between was seen changed, and is not missed.
        let tip = rev(&direct.repo, &format!("refs/heads/{}", direct.branch));
        let before = std::mem::replace(&mut direct.since.lock().unwrap().tip, tip.clone());
        let committed = match (&before, &tip) {
            (Some(from), Some(to)) if from != to => changed_between(&direct.repo, from, to),
            _ => vec![],
        };
        let seen = {
            let mut since = direct.since.lock().unwrap();
            since.lost = now.is_none();
            let Some(now) = now else {
                // Whose the changes are by the next look cannot be told either.
                since.gap = true;
                return;
            };
            let calling = was_out || !since.out.is_empty();
            // What was heard of during the look may have done what it saw; it stays for the next look,
            // which sees the rest of what it did.
            let editing = was_editing || !since.editing.is_empty() || !since.edited.is_empty();
            let over = !(calling || editing || since.called) && (called || !edited.is_empty());
            let called = called || since.called;
            let openings = std::mem::take(&mut since.openings);
            drop(since);
            let times: Vec<(&String, Option<SystemTime>)> =
                now.keys().map(|p| (p, written_at(&direct.repo.join(p)))).collect();
            let those = |when: &dyn Fn(SystemTime) -> bool| -> std::collections::BTreeSet<String> {
                times.iter().filter(|(_, at)| at.is_some_and(when)).map(|(p, _)| (*p).clone()).collect()
            };
            // Only the look at a command that begins says what that one did already; another leaves it for that.
            let began = beginning.filter(|_| matches!(why, Look::Begins));
            let (after, begun) = match why {
                Look::Begins => {
                    // Between a call that was over and this one, however long both waited for this look.
                    let between = over_at.zip(began).filter(|_| !was_out && !was_editing);
                    let after = between.map(|(over, began)| those(&|at| at > over && at + AT_ONCE < began));
                    (after.unwrap_or_default(), those(&|at| at > heard))
                }
                _ if over => match beginning {
                    Some(began) => {
                        let mut begun = those(&|at| at > heard && at + AT_ONCE >= began);
                        begun.retain(|p| !edited.contains_key(p));
                        (those(&|at| at > heard && at + AT_ONCE < began), begun)
                    }
                    None => (those(&|at| at > heard), Default::default()),
                },
                _ => Default::default(),
            };
            let before = those(&|at| openings.iter().any(|(from, to)| (from..to).contains(&&at)));
            let began = began.map(|began| Began {
                long_before: those(&|at| at + JUST_NOW < began),
                before: those(&|at| at + AT_ONCE < began),
            });
            direct.files().look(
                &now,
                &Between {
                    at: now_ms(),
                    edited,
                    editing,
                    called,
                    began,
                    before,
                    calling,
                    shared,
                    gap,
                    settled,
                    after,
                    begun,
                    committed,
                },
            )
        };
        let Some(seen) = seen else { return };
        let (n, clean) = (seen.changed.len(), seen.clean.len());
        let text = format!("文件夹里又有 {n} 个文件有改动，{clean} 个没有了");
        self.sessions.emit(run, ev(EventKind::RunOwnFiles, Actor::Janus, text).data(json!(seen)));
    }

    /// Look before `session` of `run` gets a prompt, and only then let it go out: looked at any later, what the
    /// person wrote before the turn would be seen together with what the turn does, and be taken for it.
    /// Whoever looks already may be resting for long, where a look is slow.
    pub(super) fn look_before_turn(&self, run: &Run, session: SessionKey) -> Before {
        let (Some(_), Some(runs), Some(run)) = (&run.direct, self.me.upgrade(), self.run(&run.hub.id)) else {
            return Box::pin(std::future::ready(()));
        };
        Box::pin(async move {
            let looked = tokio::task::spawn_blocking(move || {
                let Some(direct) = &run.direct else { return };
                let mut from = SystemTime::now();
                runs.look_as(&run, Look::Opens(session.clone()));
                // Others are at work and one of them may have done it: word of that comes within this of when
                // it was seen, so what is waiting then was there before the turn.
                if direct.files().waiting() {
                    std::thread::sleep(WORD);
                    from = SystemTime::now();
                    runs.look_as(&run, Look::Opens(session));
                }
                direct.turn_opens(from);
                runs.keep_looking(&run);
            });
            janus_base::config::logged(looked.await.map_err(Into::into), "looking at the folder before a turn");
        })
    }

    /// Look every few seconds from now on, until the run has been quiet for a while or is over.
    pub(super) fn keep_looking(&self, run: &Run) {
        let Some(direct) = &run.direct else { return };
        let (Some(runs), Some(run)) = (self.me.upgrade(), self.run(&run.hub.id)) else { return };
        if std::mem::replace(&mut direct.since.lock().unwrap().sampled, true) {
            return;
        }
        tokio::spawn(async move {
            let mut nap = EVERY;
            loop {
                tokio::time::sleep(nap).await;
                let (r, it) = (runs.clone(), run.clone());
                let took = tokio::task::spawn_blocking(move || {
                    let start = Instant::now();
                    r.look(&it, false);
                    start.elapsed()
                });
                nap = EVERY.max(took.await.unwrap_or_default() * 10);
                let Some(direct) = &run.direct else { return };
                let held = runs.run(&run.hub.id).is_some();
                let working = run.in_hand();
                let mut since = direct.since.lock().unwrap();
                let quiet = !working && since.out.is_empty() && since.moved.is_none_or(|at| at.elapsed() > QUIET);
                if quiet || !held {
                    since.sampled = false;
                    return;
                }
            }
        });
    }

    /// What works in the repository's folder `top` itself, `but` run aside, by its title: a run that
    /// has no copy (`direct_run_there`), or a chat in the middle of a turn or about to begin one.
    pub fn at_work_there(&self, top: &Path, but: &str) -> Option<String> {
        self.direct_run_there(top, but).or_else(|| self.chats.get()?.upgrade()?.chat_at_work(top))
    }

    fn chat_in_turn(&self, top: &Path) -> bool {
        self.chats.get().and_then(Weak::upgrade).is_some_and(|chats| chats.chat_in_turn(top))
    }

    /// The run that changes the folder `top` itself, `but` aside, by its title: from its start until it
    /// is delivered or stopped, paused and cut off by a restart included, and while it works again on
    /// what it delivered. Read from the runs' statuses: nothing is kept that a crash could leave.
    // @project-doc docs/decisions/20261228-where_work_happens.md#occupied
    pub(crate) fn direct_run_there(&self, top: &Path, but: &str) -> Option<String> {
        let l = self.k.language();
        let there = |row: &RecordRow| {
            row.id != but && RecordSnapshot::of(&row.snapshot).is_ok_and(|s| s.direct.is_some_and(|d| d.repo == top))
        };
        let rows = janus_base::config::logged(self.k.db.direct_runs(), "reading who works in a folder");
        if let Some(row) = rows.into_iter().flatten().find(there) {
            return Some(row_title(&row, l));
        }
        let again = self
            .all()
            .into_iter()
            .find(|r| r.hub.id != but && r.direct.as_ref().is_some_and(|d| d.repo == top) && r.in_hand())?;
        let row = janus_base::config::logged(self.k.db.record(&again.hub.id), "reading a run's title").flatten()?;
        Some(row_title(&row, l))
    }
}

impl Run {
    /// Its lead is in a turn, or a subtask runs; a delivered run is at work again then.
    pub(super) fn in_hand(&self) -> bool {
        let st = self.hub.st.lock().unwrap();
        st.main.in_turn() || st.subtasks.iter().any(|t| t.status() == SubtaskStatus::Running)
    }

    /// Whether anybody but `session` is in a turn: what they do may not be heard of yet.
    fn others_at_work(&self, session: &SessionKey) -> bool {
        let st = self.hub.st.lock().unwrap();
        let member = |t: &Subtask| t.status() == SubtaskStatus::Running && SessionKey::subtask(&t.def.id) != *session;
        *session != SessionKey::Lead && st.main.in_turn() || st.subtasks.iter().any(member)
    }

    /// Whether its result is commits Janus puts on a branch: made in a copy and merged, or in the
    /// person's folder itself.
    pub fn commits(&self) -> bool {
        self.worktree.is_some() || self.direct.is_some()
    }

    /// Of `changed` files, those that are the run's own work not committed yet; all of them in a copy, which
    /// nobody else changes.
    pub(crate) fn own(&self, changed: impl IntoIterator<Item = TreePath>) -> Vec<TreePath> {
        let own = self.direct.as_ref().map(Direct::files);
        changed.into_iter().filter(|p| own.as_ref().is_none_or(|own| own.in_work(p.as_str()))).collect()
    }
}
