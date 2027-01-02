//! Undoing what the steward did, row by row of its activity (操作记录): a page of the wiki put
//! back, a follow-up taken back, put back as it was or opened again, a run dispatched to a project
//! stopped, a routine put back as it stood, a folder's plan put back. Each kind of row that can be undone is an `Undo`, which
//! says why it cannot be undone now and does it; the page offers undo only when it can, and the
//! route checks the same. A row is claimed before it is undone, so undoing it twice at once does
//! it once; one whose undo failed is undone no more and can be tried again, and a plan put back
//! in part keeps what is left to put back.

use crate::Steward;
use crate::store::StewardDb;
use crate::store::activity::{Activity, ActivityData, DispatchedLog, PassedTo, RoutineChangedLog, TidiedLog};
use anyhow::{Context, Result, bail};
use janus_base::util::now_ms;
use janus_kernel::records::RecordsDb;
use serde_json::{Value, json};
use std::sync::Arc;

/// What undoing activity rows needs to know of the wiki, read once for a page of rows.
pub(crate) struct UndoLook {
    /// Each page's latest commit.
    latest: std::collections::HashMap<String, String>,
    /// The pages changed and not committed; none when git could not tell.
    pending: Option<Vec<String>>,
}

/// What undoing a row does, by its kind.
enum Undo<'a> {
    /// Put the pages of a commit of the wiki back as they were before it.
    Page { page: &'a str, commit: &'a str },
    /// Take back a follow-up the steward noted.
    Noted(&'a str),
    /// Put back what the steward changed of a follow-up, or open one it closed (`did`).
    FollowUp { id: &'a str, did: &'a ActivityData },
    /// Put a routine it paused, resumed or deleted back as it stood.
    Routine(&'a RoutineChangedLog),
    /// Stop a run dispatched to a project before it delivers.
    Dispatched(&'a DispatchedLog),
    /// Put back what a folder's plan changed.
    Tidied(&'a TidiedLog),
}

/// How an undo went.
enum Undone {
    Whole,
    /// Some of a plan could not be put back: why, in words, and the row as it is now, holding
    /// what is left to put back.
    Part {
        left: Vec<String>,
        rest: ActivityData,
    },
}

impl<'a> Undo<'a> {
    /// What undoing a row of `data` does; none for a kind that cannot be undone.
    fn of(data: &'a ActivityData) -> Option<Undo<'a>> {
        Some(match data {
            ActivityData::Wiki(w) => Undo::Page { page: &w.page, commit: &w.commit },
            ActivityData::FollowUp(f) => Undo::Noted(&f.follow_up),
            ActivityData::FollowUpChanged(c) => Undo::FollowUp { id: &c.follow_up, did: data },
            ActivityData::FollowUpClosed(c) => Undo::FollowUp { id: &c.follow_up, did: data },
            ActivityData::RoutineChanged(r) => Undo::Routine(r),
            ActivityData::Dispatched(d) => Undo::Dispatched(d),
            ActivityData::Tidied(t) => Undo::Tidied(t),
            ActivityData::Suggested(_)
            | ActivityData::Organized(_)
            | ActivityData::NothingNew(_)
            | ActivityData::Tried(_)
            | ActivityData::Checked(_)
            | ActivityData::Brief(_)
            | ActivityData::BriefNothing(_)
            | ActivityData::Revisited(_)
            | ActivityData::Collected(_)
            | ActivityData::Drafted(_)
            | ActivityData::RoutineDrafted(_)
            | ActivityData::Relayed(_)
            | ActivityData::Answered(_)
            | ActivityData::Stopped(_)
            | ActivityData::Retried(_)
            | ActivityData::LoopWoken(_)
            | ActivityData::TidyLooked(_)
            | ActivityData::Used(_)
            | ActivityData::Ran(_)
            | ActivityData::GaveFile(_) => return None,
        })
    }

    /// Why it cannot be done now; none when it can.
    fn blocked(&self, app: &Steward, look: &UndoLook) -> Result<Option<String>> {
        Ok(match self {
            Undo::Page { page, commit } => {
                app.wiki_restore_blocked(page, commit, &look.latest, look.pending.as_deref())
            }
            Undo::Noted(id) => app.take_back_blocked(id)?,
            Undo::FollowUp { id, did } => app.follow_up_undo_blocked(id, did)?,
            Undo::Routine(r) => app.routine_undo_blocked(r.routine, r.to)?,
            Undo::Dispatched(d) => match (&d.to, app.k.db.record(&d.run)?) {
                (PassedTo::Chat { .. } | PassedTo::ProjectHub { .. }, _) => {
                    Some("对话不能撤销：要停下这一轮就在对话里停".into())
                }
                (PassedTo::Team { .. }, None) => Some("这个任务已经删了".into()),
                (PassedTo::Team { .. }, Some(row)) => app.recall_blocked(&row)?,
            },
            Undo::Tidied(t) => app.tidied_undo_blocked(t)?,
        })
    }

    async fn run(&self, app: &Arc<Steward>) -> Result<Undone> {
        match self {
            Undo::Page { page, commit } => app.restore_wiki(page, commit)?,
            Undo::Noted(id) => app.take_back_follow_up(id)?,
            Undo::FollowUp { id, did } => app.undo_follow_up(id, did)?,
            Undo::Routine(r) => app.undo_routine_change(r.routine, r.from, r.to)?,
            Undo::Dispatched(d) => {
                let row = app.k.db.record(&d.run)?.context("这个任务已经删了")?;
                if let Some(why) = app.recall_blocked(&row)? {
                    bail!(why);
                }
                app.ports.runs.stop(&row.id, None).await?;
            }
            Undo::Tidied(t) => {
                let rest = app.undo_tidied(t)?;
                if !rest.is_empty() {
                    let left = rest.iter().map(|(_, why)| why.clone()).collect();
                    let done = rest.into_iter().map(|(d, _)| d).collect();
                    return Ok(Undone::Part { left, rest: ActivityData::Tidied(TidiedLog { done, ..(*t).clone() }) });
                }
            }
        }
        Ok(Undone::Whole)
    }
}

impl Steward {
    /// Undo activity row `id`. What of a folder's plan could not be put back comes back in words
    /// (`left`), and stays on the row to be tried again; empty for the rest. A chat the steward
    /// started is not undone: what its agent did is in the person's folder, and the chat is theirs
    /// to close.
    pub async fn undo_steward(self: &Arc<Self>, id: &str) -> Result<Value> {
        let e = self.k.db.activity_entry(id)?.context("没有这条记录")?;
        if let Some(why) = self.undo_blocked(&e, &self.undo_look()) {
            bail!(why);
        }
        let undo = Undo::of(&e.data).context("这一步没有可以撤销的")?;
        // Claimed before it is done: a second undo of the row at once finds it taken.
        if !self.k.db.claim_undo(id, now_ms())? {
            bail!("这一步已经撤销过了");
        }
        let left = match undo.run(self).await {
            Ok(Undone::Whole) => vec![],
            Ok(Undone::Part { left, rest }) => {
                self.k.db.release_undo(&Activity { data: rest, undone_at: None, ..e.clone() })?;
                left
            }
            Err(err) => {
                self.k.db.release_undo(&e)?;
                return Err(err);
            }
        };
        self.steward_changed();
        Ok(json!({ "ok": true, "left": crate::tidy::few(left, self.k.language()) }))
    }

    /// What undoing activity rows needs to know of the wiki, read once for a page of rows.
    pub(crate) fn undo_look(&self) -> UndoLook {
        let store = self.wiki();
        UndoLook {
            latest: store.latest_commits(),
            pending: store.pending().ok().map(|p| p.into_iter().map(|(n, _)| n).collect()),
        }
    }

    /// Why activity row `e` cannot be undone now; none when it can.
    pub(crate) fn undo_blocked(&self, e: &Activity, look: &UndoLook) -> Option<String> {
        if e.undone_at.is_some() {
            return Some("这一步已经撤销过了".into());
        }
        let Some(undo) = Undo::of(&e.data) else { return Some("这一步没有可以撤销的".into()) };
        undo.blocked(self, look).unwrap_or_else(|e| Some(format!("{e:#}")))
    }
}
