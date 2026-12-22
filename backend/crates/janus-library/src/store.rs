//! What the library reads from the records: how often each skill was read, and how much work each
//! digital employee did.

use anyhow::Result;
use janus_kernel::records::sql_kinds;
use janus_model::record::events::EventKind;
use janus_model::record::{Actor, LogOwner, SoloKind};
use janus_store::Db;
use rusqlite::params;
use std::collections::HashMap;

/// The queries of the library over the records.
pub trait LibraryDb {
    /// How often each library skill was read, by item id: the sessions that read it (one per run,
    /// agent, subtask and attempt, however many times it read it there), and when last.
    // @project-doc docs/domains/20261116-resource_library.md#skill_uses
    fn skill_uses(&self) -> Result<HashMap<String, (u64, i64)>>;

    /// The work of each digital employee, by id: how many runs, chats and Loops it did something in
    /// since `since`, and when it last did, ever. Doing something is being given a goal to lead, a
    /// subtask, a message or a Loop's round; consolidating a project's memory is not the person's work.
    // @project-doc docs/domains/20261031-agents_and_employees.md#employee_usage
    fn employee_uses(&self, since: i64) -> Result<HashMap<String, (u64, i64)>>;
}

impl LibraryDb for Db {
    fn skill_uses(&self) -> Result<HashMap<String, (u64, i64)>> {
        let conn = self.conn();
        let used = sql_kinds(&[EventKind::SkillUsed]);
        let mut stmt = conn.prepare(&format!(
            "SELECT item, COUNT(*), MAX(ts) FROM (
               SELECT json_extract(data, '$.item') AS item, MAX(ts) AS ts FROM events WHERE type IN ({used})
               GROUP BY item, record_id, actor, subtask, attempt
             ) WHERE item IS NOT NULL GROUP BY item"
        ))?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)? as u64, r.get(2)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    fn employee_uses(&self, since: i64) -> Result<HashMap<String, (u64, i64)>> {
        let given = sql_kinds(&[EventKind::AttemptStarted, EventKind::UserMessage, EventKind::LoopWoke]);
        let created = sql_kinds(&[EventKind::RunCreated]);
        // Both halves are written out before they are joined: a snapshot is large, and read once.
        self.rows(
            &format!(
                "WITH acted AS MATERIALIZED (
                   SELECT record_id, COALESCE(to_member, ?4) AS member, MAX(ts) AS ts FROM events
                   WHERE type IN ({given}) OR (type IN ({created}) AND owner = ?2) GROUP BY 1, 2
                 ), people AS MATERIALIZED (
                   SELECT r.id AS record_id, json_extract(m.value, '$.id') AS member,
                     json_extract(m.value, '$.employee') AS employee
                   FROM (SELECT id, snapshot FROM runs UNION ALL SELECT id, snapshot FROM solos WHERE kind != ?3) r,
                     json_each(r.snapshot, '$.members') m
                 )
                 SELECT employee, COUNT(DISTINCT CASE WHEN ts >= ?1 THEN record_id END), MAX(ts)
                 FROM acted JOIN people USING (record_id, member) WHERE employee != '' GROUP BY employee"
            ),
            params![since, LogOwner::Run.as_str(), SoloKind::Consolidation.as_str(), Actor::Lead.as_str()],
            |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)? as u64, r.get(2)?))),
        )
    }
}
