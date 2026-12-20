//! What each merge-back of a run's result to the person's branch recorded (`run.merged` at a
//! delivery, `run.accepted` when the person accepted): read for one run (where its next merge-back
//! starts) and for every run since a time (which commits of a repository Janus's runs made).

use janus_kernel::records::sql_kinds;

use anyhow::Result;
use janus_model::record::events::EventKind;
use janus_store::Db;
use rusqlite::params;
use serde_json::Value;

/// One merge-back that left a result on a branch (an acceptance outside a worktree records none).
#[derive(Clone, Debug, PartialEq)]
pub struct MergeBack {
    /// The run whose result it brought.
    pub run: String,
    /// When, in milliseconds.
    pub at: i64,
    /// The repository's top folder.
    pub repo: String,
    pub branch: String,
    /// The commit holding the result, which the branch has now.
    pub result: String,
    /// Where the run's commits on the branch start (`janus_model::worktrees::Accepted::onto`):
    /// `onto..result` are the commits it put there.
    pub onto: Option<String>,
    /// Whether it moved the branch (`commit`); not when the branch had the result already.
    pub brought: bool,
}

impl MergeBack {
    fn of(run: String, at: i64, data: &Value) -> Option<MergeBack> {
        let text = |k: &str| data[k].as_str().map(str::to_owned);
        Some(MergeBack {
            run,
            at,
            repo: text("repo").unwrap_or_default(),
            branch: text("branch").unwrap_or_default(),
            result: text("result")?,
            onto: text("onto"),
            brought: data["commit"].is_string(),
        })
    }
}

/// The queries of the merges back (`merge_backs`).
pub trait MergeBacksDb {
    /// Run `run`'s merge-backs, oldest first.
    fn merge_backs_of(&self, run: &str) -> Result<Vec<MergeBack>>;

    /// Every run's merge-backs at or after `since` (ms), oldest first.
    fn merge_backs_since(&self, since: i64) -> Result<Vec<MergeBack>>;
}

impl MergeBacksDb for Db {
    fn merge_backs_of(&self, run: &str) -> Result<Vec<MergeBack>> {
        merge_backs(self, "record_id = ?1 ORDER BY seq", params![run])
    }

    fn merge_backs_since(&self, since: i64) -> Result<Vec<MergeBack>> {
        merge_backs(self, "ts >= ?1 ORDER BY ts, seq", params![since])
    }
}

fn merge_backs(db: &Db, filter: &str, params: impl rusqlite::Params) -> Result<Vec<MergeBack>> {
    let kinds = sql_kinds(&[EventKind::RunMerged, EventKind::RunAccepted]);
    let rows: Vec<(String, i64, Option<String>)> = db.rows(
        &format!("SELECT record_id, ts, data FROM events WHERE type IN ({kinds}) AND {filter}"),
        params,
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    Ok(rows
        .into_iter()
        .filter_map(|(run, at, data)| {
            let data: Value = serde_json::from_str(data.as_deref()?).ok()?;
            MergeBack::of(run, at, &data)
        })
        .collect())
}
