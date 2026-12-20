//! What the person did with inbox entries (`inbox_marks`): put one off until a time, or stopped
//! being reminded of it. Kept by the service, so every client shows the same inbox; nothing about
//! the run itself changes. Each mark names the run its entry belongs to, so the marks of a run
//! are found, and forgotten, by that field.

use anyhow::{Result, anyhow};
use janus_base::wire_enum;
use janus_store::Db;
use rusqlite::params;
use std::collections::HashMap;

/// One entry's mark: put off until a time (ms), or not to be reminded of again.
// @project-doc docs/architecture/20261206-macos_screens.md#inbox
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxMark {
    Snoozed { until: i64 },
    Ignored,
}

wire_enum! {
    /// Which mark a row of `inbox_marks` is (`state`).
    enum MarkState {
        Snoozed = "snoozed",
        Ignored = "ignored",
    }
}

/// The queries of the inbox's marks (`inbox_marks`).
pub trait InboxMarksDb {
    /// Every entry's mark, by its key.
    fn inbox_marks(&self) -> Result<HashMap<String, InboxMark>>;

    /// Mark entry `key` of run `run`.
    fn set_inbox_mark(&self, key: &str, run: &str, mark: InboxMark) -> Result<()>;

    /// Bring entry `key` back: its mark goes.
    fn clear_inbox_mark(&self, key: &str) -> Result<()>;

    /// The keys of the marks, by the run each belongs to: `run`'s only, or every run's.
    fn inbox_marks_by_run(&self, run: Option<&str>) -> Result<HashMap<String, Vec<String>>>;

    /// Forget the marks `keys`: their entries are gone.
    fn forget_inbox_marks(&self, keys: &[String]) -> Result<()>;
}

impl InboxMarksDb for Db {
    fn inbox_marks(&self) -> Result<HashMap<String, InboxMark>> {
        let rows: Vec<(String, String, Option<i64>)> =
            self.rows("SELECT key, state, snoozed_until FROM inbox_marks", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
        rows.into_iter()
            .map(|(key, state, until)| {
                let mark = match (MarkState::parse(&state), until) {
                    (Some(MarkState::Ignored), _) => InboxMark::Ignored,
                    (Some(MarkState::Snoozed), Some(until)) => InboxMark::Snoozed { until },
                    _ => return Err(anyhow!("收件箱标记读不出来：{key}（{state}）")),
                };
                Ok((key, mark))
            })
            .collect()
    }

    fn set_inbox_mark(&self, key: &str, run: &str, mark: InboxMark) -> Result<()> {
        let (state, until) = match mark {
            InboxMark::Snoozed { until } => (MarkState::Snoozed, Some(until)),
            InboxMark::Ignored => (MarkState::Ignored, None),
        };
        self.conn().execute(
            "INSERT INTO inbox_marks (key, run, state, snoozed_until) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(key) DO UPDATE SET run = ?2, state = ?3, snoozed_until = ?4",
            params![key, run, state.as_str(), until],
        )?;
        Ok(())
    }

    fn clear_inbox_mark(&self, key: &str) -> Result<()> {
        self.conn().execute("DELETE FROM inbox_marks WHERE key = ?1", params![key])?;
        Ok(())
    }

    fn inbox_marks_by_run(&self, run: Option<&str>) -> Result<HashMap<String, Vec<String>>> {
        let rows: Vec<(String, String)> = match run {
            Some(run) => self.rows("SELECT run, key FROM inbox_marks WHERE run = ?1", params![run], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?,
            None => self.rows("SELECT run, key FROM inbox_marks", [], |r| Ok((r.get(0)?, r.get(1)?)))?,
        };
        let mut out: HashMap<String, Vec<String>> = HashMap::new();
        for (run, key) in rows {
            out.entry(run).or_default().push(key);
        }
        Ok(out)
    }

    fn forget_inbox_marks(&self, keys: &[String]) -> Result<()> {
        let conn = self.conn();
        for k in keys {
            conn.execute("DELETE FROM inbox_marks WHERE key = ?1", params![k])?;
        }
        Ok(())
    }
}
