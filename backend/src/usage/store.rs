//! What a period's usage reads from the records: the runs and Solos at work in it.

use anyhow::Result;
use janus_kernel::records::sql_kinds;
use janus_model::record::events::EventKind;
use janus_store::Db;
use rusqlite::params;
use serde_json::Value;

/// The queries of usage.
pub trait UsageDb {
    /// The runs whose sessions were at work in `[from, to)` and their snapshots, oldest first, for a
    /// period's usage: those that reported usage and those that never did (their sessions
    /// count as not reported). `events_type_ts` keeps this from reading every event.
    fn runs_with_usage(&self, from: i64, to: i64) -> Result<Vec<(String, Value)>>;
}

impl UsageDb for Db {
    fn runs_with_usage(&self, from: i64, to: i64) -> Result<Vec<(String, Value)>> {
        use EventKind as K;
        let at_work = sql_kinds(&[K::SessionUsage, K::SessionPrompt, K::MemberMessage]);
        self.rows(
            &format!(
                "SELECT id, snapshot FROM (
                   SELECT id, snapshot, created_at FROM runs UNION ALL SELECT id, snapshot, created_at FROM solos)
                 WHERE id IN (SELECT DISTINCT record_id FROM events WHERE type IN ({at_work}) AND ts >= ?1 AND ts < ?2)
                 ORDER BY created_at"
            ),
            params![from, to],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    serde_json::from_str::<Value>(&r.get::<_, String>(1)?).unwrap_or(Value::Null),
                ))
            },
        )
    }
}
