//! The rows of `solos`: what changes on a Solo besides its events. It is inserted, read and
//! deleted with the runs (`insert_record`, `record`, `delete_record`).

use anyhow::Result;
use janus_model::record::status::RecordStatus;
use janus_store::Db;
use rusqlite::params;

// @project-doc docs/architecture/20261031-data_model.md#sqlite_tables
/// The queries of a Solo's own columns.
pub trait SolosDb {
    fn set_solo_status(&self, id: &str, status: RecordStatus) -> Result<()>;

    /// What the lists call it: a chat's first message, a Loop's name.
    fn set_solo_title(&self, id: &str, title: &str) -> Result<()>;

    /// `set_solo_title` while it has no title yet, in one statement: a title the person gave meanwhile
    /// stays. Whether it was titled now.
    fn set_solo_title_if_none(&self, id: &str, title: &str) -> Result<bool>;

    /// Its directory changed (a Loop's session follows its team).
    fn set_solo_workdir(&self, id: &str, workdir: &str) -> Result<()>;

    /// Solos a previous process left open: their sessions ended with it.
    fn unfinished_solos(&self) -> Result<Vec<String>>;
}

impl SolosDb for Db {
    fn set_solo_status(&self, id: &str, status: RecordStatus) -> Result<()> {
        self.conn().execute("UPDATE solos SET status = ?2 WHERE id = ?1", params![id, status.as_str()])?;
        Ok(())
    }

    fn set_solo_title(&self, id: &str, title: &str) -> Result<()> {
        self.conn().execute("UPDATE solos SET title = ?2 WHERE id = ?1", params![id, title])?;
        Ok(())
    }

    fn set_solo_title_if_none(&self, id: &str, title: &str) -> Result<bool> {
        let n = self.conn().execute("UPDATE solos SET title = ?2 WHERE id = ?1 AND title = ''", params![id, title])?;
        Ok(n > 0)
    }

    fn set_solo_workdir(&self, id: &str, workdir: &str) -> Result<()> {
        self.conn().execute("UPDATE solos SET workdir = ?2 WHERE id = ?1", params![id, workdir])?;
        Ok(())
    }

    fn unfinished_solos(&self) -> Result<Vec<String>> {
        self.rows(
            &format!("SELECT id FROM solos WHERE status IN {}", super::sql_statuses(RecordStatus::is_active)),
            [],
            |r| r.get(0),
        )
    }
}
