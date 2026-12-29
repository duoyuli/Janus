//! A run that changes the person's folder itself, without a copy (`janus_model::worktrees::judge`):
//! which changed files are its own (`OwnFiles`), told by looking at the folder as its commands begin
//! and end and every few seconds in between, and what else is at work in the folder.

use super::*;
use crate::store::RunsDb;
use janus_model::run::own_files::{Between, OwnFiles};
use janus_model::worktrees::{changed_between, rev};
use janus_session::{DirectSnap, row_title};
use std::time::Instant;

/// How often the folder is looked at while the run's agents work, so that what the person changes
/// is seen before an agent edits the same file; a look that takes long is followed by a rest of ten
/// times as long.
const EVERY: Duration = Duration::from_secs(2);
/// With nobody in a turn and no call beginning or ending for this long, nobody looks until the next.
const QUIET: Duration = Duration::from_secs(60);
/// A command that begins explains what changed since the last look, when that was this recent: its
/// agent may have begun it before saying so.
const JUST_NOW: Duration = Duration::from_secs(5);

/// A command that begins this soon after a look may have done what that look saw.
const AT_ONCE: Duration = Duration::from_secs(1);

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

/// What happened since the last look.
#[derive(Default)]
struct Since {
    edited: std::collections::BTreeSet<String>,
    called: bool,
    /// See `Between::fresh`.
    fresh: bool,
    /// See `Between::gap`.
    gap: bool,
    /// The commands out now, by session and call.
    out: HashSet<(SessionKey, String)>,
    /// When the last look was done.
    looked: Option<Instant>,
    /// When a call last began or ended.
    moved: Option<Instant>,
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

    pub(super) fn files(&self) -> std::sync::MutexGuard<'_, OwnFiles> {
        self.files.lock().unwrap()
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
        self.since.lock().unwrap().out.retain(|(session, _)| *session != over);
    }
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
        let command = command(call);
        {
            let mut since = direct.since.lock().unwrap();
            since.moved = Some(Instant::now());
            let within = |span: Duration| command && since.looked.is_some_and(|at| at.elapsed() < span);
            let (called, fresh) = (within(JUST_NOW), within(AT_ONCE));
            since.called |= called;
            since.fresh |= fresh;
        }
        self.look(run, false);
        if command {
            let mut since = direct.since.lock().unwrap();
            since.out.insert((session, id.to_string()));
            // What changes right after is the command's too.
            since.called = true;
        }
        self.keep_looking(run, false);
    }

    /// Call `id` of `run` is over (`Holder::call_over`), having edited `edited`.
    pub(super) fn watch_call_over(&self, run: &Run, session: SessionKey, id: &str, call: &Value, edited: &[String]) {
        let Some(direct) = &run.direct else { return };
        {
            let mut since = direct.since.lock().unwrap();
            let was_out = since.out.remove(&(session, id.to_string()));
            if harmless(call) && !was_out {
                return;
            }
            since.moved = Some(Instant::now());
            // One that edits without naming what counts as a command.
            since.called |= was_out || command(call) || edited.is_empty();
            since.edited.extend(edited.iter().filter_map(|p| match run.tree.place(p)? {
                Place::Inside(p) => Some(p.as_str().to_string()),
                Place::Outside(_) => None,
            }));
        }
        self.look(run, false);
        self.keep_looking(run, false);
    }

    /// Look at the folder `run` changes itself, and put on record what changed since the last look
    /// and whose it is (`run.own_files`). `settled`: its agents are done for now.
    pub(super) fn look(&self, run: &Run, settled: bool) {
        let Some(direct) = &run.direct else { return };
        let _one = direct.looking.lock().unwrap();
        let (mut edited, called, fresh, gap, was_out) = {
            let mut since = direct.since.lock().unwrap();
            (
                std::mem::take(&mut since.edited),
                std::mem::take(&mut since.called),
                std::mem::take(&mut since.fresh),
                std::mem::take(&mut since.gap),
                !since.out.is_empty(),
            )
        };
        let shared = self.at_work_there(&direct.repo, &run.hub.id).is_some();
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
            since.looked = Some(Instant::now());
            let Some(now) = now else {
                // Whose the changes are by the next look cannot be told either.
                since.gap = true;
                return;
            };
            let calling = was_out || !since.out.is_empty();
            // What was heard of during the look may have done what it saw; it stays for the next look,
            // which sees the rest of what it did.
            edited.extend(since.edited.iter().cloned());
            let called = called || since.called;
            drop(since);
            direct.files().look(&now, &Between { edited, called, fresh, calling, shared, gap, settled, committed })
        };
        let Some(seen) = seen else { return };
        let (n, clean) = (seen.changed.len(), seen.clean.len());
        let text = format!("文件夹里又有 {n} 个文件有改动，{clean} 个没有了");
        self.sessions.emit(run, ev(EventKind::RunOwnFiles, Actor::Janus, text).data(json!(seen)));
    }

    /// Look every few seconds from now on, until the run has been quiet for a while or is over; `now`:
    /// at once too, as a turn begins, so what changed while nobody worked is none of the turn's.
    pub(super) fn keep_looking(&self, run: &Run, now: bool) {
        let Some(direct) = &run.direct else { return };
        let (Some(runs), Some(run)) = (self.me.upgrade(), self.run(&run.hub.id)) else { return };
        if std::mem::replace(&mut direct.since.lock().unwrap().sampled, true) {
            return;
        }
        tokio::spawn(async move {
            let mut nap = if now { Duration::ZERO } else { EVERY };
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
    /// has no copy (`direct_run_there`), or a chat in the middle of a turn.
    pub fn at_work_there(&self, top: &Path, but: &str) -> Option<String> {
        self.direct_run_there(top, but).or_else(|| self.chats.get()?.upgrade()?.chat_at_work(top))
    }

    /// The run that changes the folder `top` itself, `but` aside, by its title: from its start until it
    /// is delivered or stopped, paused and cut off by a restart included, and while it works again on
    /// what it delivered. Read from the runs' statuses: nothing is kept that a crash could leave.
    // @project-doc docs/decisions/20261228-where_work_happens.md#occupied
    pub(super) fn direct_run_there(&self, top: &Path, but: &str) -> Option<String> {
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
