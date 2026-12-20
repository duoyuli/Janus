//! The steward's plans to tidy a folder (`steward_tidy_plans`): what it proposed for one folder
//! source, waiting for the person to run it or set it aside. What running one did is in the log
//! (`Tidied`), so it can be undone.

use janus_store::Db;

use anyhow::Result;
use janus_base::wire_enum;
use janus_store::wire;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// One change to a folder: a new folder, a file or folder moved (a rename is a move in place), or
/// one moved to the Trash. Paths are relative to the source's folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum TidyOp {
    Mkdir { path: String },
    Move { from: String, to: String },
    Trash { path: String },
}

impl TidyOp {
    /// The file or folder it takes from where it is; none for a new folder.
    pub fn taken(&self) -> Option<&str> {
        match self {
            TidyOp::Mkdir { .. } => None,
            TidyOp::Move { from, .. } => Some(from),
            TidyOp::Trash { path } => Some(path),
        }
    }
}

/// One change of a plan, with what the card groups and sums it by.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TidyChange {
    #[serde(flatten)]
    pub op: TidyOp,
    /// What kind of thing it is, as the steward named it (「装过的安装包」): the card groups by it.
    pub group: String,
    /// How big what it takes was when proposed (a folder: everything in it); 0 for a new folder.
    pub bytes: u64,
    /// When the file it takes was last changed, when proposed; none for a folder or a new folder.
    /// Running the plan leaves a file changed since alone.
    pub modified: Option<i64>,
}

wire_enum! {
    /// Where a plan is.
    pub enum PlanState {
        /// Waiting for the person.
        Open = "open",
        /// The person ran it (what was done is in the log).
        Done = "done",
        /// The person set it aside.
        Dismissed = "dismissed",
        /// A newer plan for the same folder took its place before the person decided.
        Replaced = "replaced",
    }
}

/// A plan to tidy one folder source.
// @project-doc docs/domains/20261206-steward_sources.md#tidy
#[derive(Clone, Debug)]
pub struct TidyPlan {
    pub id: String,
    pub source: String,
    /// The source's folder when it was proposed: a plan runs only on that folder.
    pub path: String,
    pub title: String,
    pub why: String,
    pub changes: Vec<TidyChange>,
    pub state: PlanState,
    pub created_at: i64,
    pub decided_at: Option<i64>,
}

const PLAN: &str =
    "SELECT id, source, path, title, why, changes, state, created_at, decided_at FROM steward_tidy_plans";

fn plan_of(r: &rusqlite::Row) -> rusqlite::Result<TidyPlan> {
    Ok(TidyPlan {
        id: r.get(0)?,
        source: r.get(1)?,
        path: r.get(2)?,
        title: r.get(3)?,
        why: r.get(4)?,
        changes: super::json(r, 5)?,
        state: wire(r, 6, PlanState::parse)?,
        created_at: r.get(7)?,
        decided_at: r.get(8)?,
    })
}

/// The queries of the steward's tidying of folders.
pub trait TidyDb {
    /// Keep a new plan; the one still open for its folder, if any, is replaced by it. Both in one
    /// transaction: a folder never has two open.
    fn add_tidy_plan(&self, p: &TidyPlan) -> Result<()>;

    fn tidy_plan(&self, id: &str) -> Result<Option<TidyPlan>>;

    /// The plans waiting for the person, oldest first.
    fn open_tidy_plans(&self) -> Result<Vec<TidyPlan>>;

    /// Decide open plan `id` (`Done` or `Dismissed`) at `at`: whether it was still open, so a plan
    /// run twice at once is run once.
    fn decide_tidy_plan(&self, id: &str, state: PlanState, at: i64) -> Result<bool>;
}

impl TidyDb for Db {
    fn add_tidy_plan(&self, p: &TidyPlan) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE steward_tidy_plans SET state = ?3, decided_at = ?2 WHERE source = ?1 AND state = ?4",
            params![p.source, p.created_at, PlanState::Replaced.as_str(), PlanState::Open.as_str()],
        )?;
        tx.execute(
            "INSERT INTO steward_tidy_plans (id, source, path, title, why, changes, state, created_at, decided_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                p.id,
                p.source,
                p.path,
                p.title,
                p.why,
                serde_json::to_string(&p.changes)?,
                p.state.as_str(),
                p.created_at,
                p.decided_at
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn tidy_plan(&self, id: &str) -> Result<Option<TidyPlan>> {
        let conn = self.conn();
        Ok(conn.query_row(&format!("{PLAN} WHERE id = ?1"), params![id], plan_of).optional()?)
    }

    fn open_tidy_plans(&self) -> Result<Vec<TidyPlan>> {
        self.rows(
            &format!("{PLAN} WHERE state = ?1 ORDER BY created_at, id"),
            params![PlanState::Open.as_str()],
            plan_of,
        )
    }

    fn decide_tidy_plan(&self, id: &str, state: PlanState, at: i64) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE steward_tidy_plans SET state = ?2, decided_at = ?3 WHERE id = ?1 AND state = ?4",
            params![id, state.as_str(), at, PlanState::Open.as_str()],
        )?;
        Ok(n > 0)
    }
}
