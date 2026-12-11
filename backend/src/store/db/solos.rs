//! The rows of `solos`: what changes on a Solo besides its events. It is inserted, read and
//! deleted with the runs (`insert_record`, `record`, `delete_record`).
// @project-doc docs/architecture/20261031-data_model.md#sqlite_tables

use super::Db;
use crate::engine::record::status::RecordStatus;
use anyhow::Result;
use rusqlite::params;

impl Db {
    pub fn set_solo_status(&self, id: &str, status: RecordStatus) -> Result<()> {
        self.0.lock().unwrap().execute("UPDATE solos SET status = ?2 WHERE id = ?1", params![id, status.as_str()])?;
        Ok(())
    }

    /// What the lists call it: a chat's first message, a Loop's name.
    pub fn set_solo_title(&self, id: &str, title: &str) -> Result<()> {
        self.0.lock().unwrap().execute("UPDATE solos SET title = ?2 WHERE id = ?1", params![id, title])?;
        Ok(())
    }

    /// Its directory changed (a Loop's session follows its team).
    pub fn set_solo_workdir(&self, id: &str, workdir: &str) -> Result<()> {
        self.0.lock().unwrap().execute("UPDATE solos SET workdir = ?2 WHERE id = ?1", params![id, workdir])?;
        Ok(())
    }

    /// Solos a previous process left open: their sessions ended with it.
    pub fn unfinished_solos(&self) -> Result<Vec<String>> {
        self.rows(
            "SELECT id FROM solos WHERE status NOT IN ('queued', 'delivered', 'accepted', 'cancelled', 'failed', 'interrupted')",
            [],
            |r| r.get(0),
        )
    }
}
