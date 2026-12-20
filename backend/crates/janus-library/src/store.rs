//! What the library reads from the records: how often each skill was read.

use anyhow::Result;
use janus_kernel::records::sql_kinds;
use janus_model::record::events::EventKind;
use janus_store::Db;

/// The queries of the library over the records.
pub trait LibraryDb {
    /// How often each library skill was read, by item id: the sessions that read it (one per run,
    /// agent, subtask and attempt, however many times it read it there), and when last.
    // @project-doc docs/domains/20261116-resource_library.md#skill_uses
    fn skill_uses(&self) -> Result<std::collections::HashMap<String, (u64, i64)>>;
}

impl LibraryDb for Db {
    fn skill_uses(&self) -> Result<std::collections::HashMap<String, (u64, i64)>> {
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
}
