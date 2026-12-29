//! The rows of `solos`: what changes on a Solo besides its events. It is inserted, read and
//! deleted with the runs (`insert_solo`, `record`, `delete_record`).

use super::{RecordRow, select_solos, solo_row};
use anyhow::Result;
use janus_model::record::SoloKind;
use janus_model::record::events::EventKind;
use janus_model::record::status::RecordStatus;
use janus_store::Db;
use rusqlite::params;
use serde_json::Value;

/// The queries of a Solo's own columns.
pub trait SolosDb {
    fn set_solo_status(&self, id: &str, status: RecordStatus) -> Result<()>;

    /// What the lists call it: a chat's first message, a Loop's name.
    fn set_solo_title(&self, id: &str, title: &str) -> Result<()>;

    /// `set_solo_title` while it has no title yet, in one statement: a title the person gave meanwhile
    /// stays. Whether it was titled now.
    fn set_solo_title_if_none(&self, id: &str, title: &str) -> Result<bool>;

    /// Clear the title a chat's first message gave it, in one statement with the check that the
    /// person has not given it one (`run.renamed`): a rename that lands meanwhile stays. Whether
    /// it was cleared.
    fn clear_solo_title_unless_renamed(&self, id: &str) -> Result<bool>;

    /// Its directory changed (a Loop's session follows its project).
    fn set_solo_workdir(&self, id: &str, workdir: &str) -> Result<()>;

    /// It works in `project` (its snapshot of it) from now on, in folder `workdir`; an error when the
    /// project is gone meanwhile (`in_open_project`).
    /// `more` goes into its snapshot too (the copy it works in).
    fn put_solo_in_project(&self, id: &str, workdir: &str, project: &Value, more: &Value) -> Result<()>;

    /// The chats that work in a copy of the person's repository (`snapshot.worktree`).
    fn chats_in_copies(&self) -> Result<Vec<RecordRow>>;

    /// Its snapshot changed (a Loop's session was handed to someone else).
    fn set_solo_snapshot(&self, id: &str, snapshot: &Value) -> Result<()>;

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

    fn clear_solo_title_unless_renamed(&self, id: &str) -> Result<bool> {
        let n = self.conn().execute(
            "UPDATE solos SET title = '' WHERE id = ?1
             AND NOT EXISTS (SELECT 1 FROM events WHERE record_id = ?1 AND type = ?2)",
            params![id, EventKind::RunRenamed.as_str()],
        )?;
        Ok(n > 0)
    }

    fn set_solo_workdir(&self, id: &str, workdir: &str) -> Result<()> {
        self.conn().execute("UPDATE solos SET workdir = ?2 WHERE id = ?1", params![id, workdir])?;
        Ok(())
    }

    fn put_solo_in_project(&self, id: &str, workdir: &str, project: &Value, more: &Value) -> Result<()> {
        let conn = self.conn();
        super::in_open_project(&conn, &serde_json::json!({ "project": project }))?;
        conn.execute(
            "UPDATE solos SET workdir = ?2, snapshot = json_patch(json_set(snapshot, '$.project', json(?3)), json(?4))
             WHERE id = ?1",
            params![id, workdir, project.to_string(), more.to_string()],
        )?;
        Ok(())
    }

    fn chats_in_copies(&self) -> Result<Vec<RecordRow>> {
        self.rows(
            &select_solos("WHERE kind = ?1 AND json_extract(snapshot, '$.worktree.repo') IS NOT NULL"),
            [SoloKind::Chat.as_str()],
            solo_row,
        )
    }

    fn set_solo_snapshot(&self, id: &str, snapshot: &Value) -> Result<()> {
        self.conn().execute("UPDATE solos SET snapshot = ?2 WHERE id = ?1", params![id, snapshot.to_string()])?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::RecordsDb;
    use crate::testkit::{TestRecords, temp_db};
    use janus_model::record::log::ev;
    use janus_model::record::{Actor, LogOwner, RecordKind, SoloKind};
    use serde_json::json;

    /// Taking a chat's first message back clears the title it gave, but not once the person has
    /// renamed the chat, even when the rename lands after the check that let the message go.
    #[test]
    fn a_renamed_chat_keeps_its_title_when_the_first_message_goes() {
        let (db, home) = temp_db("solo-untitle");
        db.insert_record("c1", RecordKind::Solo(SoloKind::Chat), "hello", "/tmp", &json!({}), 1).unwrap();
        assert!(db.clear_solo_title_unless_renamed("c1").unwrap());
        assert_eq!(db.record("c1").unwrap().unwrap().goal, "");

        db.set_solo_title("c1", "hello").unwrap();
        let renamed = ev(EventKind::RunRenamed, Actor::User, "").data(json!({ "title": "Trip plan" }));
        db.insert_event(&renamed.into_event("c1", LogOwner::Solo)).unwrap();
        db.set_title("c1", LogOwner::Solo, "Trip plan").unwrap();
        assert!(!db.clear_solo_title_unless_renamed("c1").unwrap());
        assert_eq!(db.record("c1").unwrap().unwrap().goal, "Trip plan");
        let _ = std::fs::remove_dir_all(home);
    }
}
