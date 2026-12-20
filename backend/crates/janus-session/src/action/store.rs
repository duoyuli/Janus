//! The commands a client sent with an id (`commands`): each id acts once, whatever is retried
//! (`engine::holding::dispatch`), and a restart leaves the ones in flight unknown.

use anyhow::Result;
use janus_model::record::status::CommandState;
use janus_store::Db;
use rusqlite::params;
use serde_json::Value;

/// The queries of commands (`commands`).
pub trait CommandsDb {
    /// Claim a command id for a run before acting on it. Only the first claim of one id succeeds
    /// (`None`), so two requests carrying it cannot both act; a later claim gets the state the
    /// first one is in.
    fn claim_command(
        &self,
        record_id: &str,
        command_id: &str,
        request: &Value,
        now: i64,
    ) -> Result<Option<CommandState>>;

    /// Record that a claimed command's action took effect.
    fn finish_command(&self, record_id: &str, command_id: &str) -> Result<()>;

    /// Give a claimed command id back after its action failed, so a retry can act.
    fn release_command(&self, record_id: &str, command_id: &str) -> Result<()>;

    /// Commands a previous process was still carrying out: whether they took effect is unknown.
    fn interrupt_commands(&self) -> Result<()>;
}

impl CommandsDb for Db {
    fn claim_command(
        &self,
        record_id: &str,
        command_id: &str,
        request: &Value,
        now: i64,
    ) -> Result<Option<CommandState>> {
        let conn = self.conn();
        let changed = conn.execute(
            "INSERT OR IGNORE INTO commands (record_id, command_id, result, created_at, state) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![record_id, command_id, request.to_string(), now, CommandState::Running.as_str()],
        )?;
        if changed == 1 {
            return Ok(None);
        }
        let state: String = conn.query_row(
            "SELECT state FROM commands WHERE record_id = ?1 AND command_id = ?2",
            params![record_id, command_id],
            |r| r.get(0),
        )?;
        CommandState::parse(&state).map(Some).ok_or_else(|| anyhow::anyhow!("命令状态 {state} 无法识别"))
    }

    fn finish_command(&self, record_id: &str, command_id: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE commands SET state = ?3 WHERE record_id = ?1 AND command_id = ?2",
            params![record_id, command_id, CommandState::Done.as_str()],
        )?;
        Ok(())
    }

    fn release_command(&self, record_id: &str, command_id: &str) -> Result<()> {
        self.conn()
            .execute("DELETE FROM commands WHERE record_id = ?1 AND command_id = ?2", params![record_id, command_id])?;
        Ok(())
    }

    fn interrupt_commands(&self) -> Result<()> {
        self.conn().execute(
            "UPDATE commands SET state = ?1 WHERE state = ?2",
            params![CommandState::Interrupted.as_str(), CommandState::Running.as_str()],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_kernel::testkit::TestRecords;
    use janus_kernel::testkit::temp_db;
    use janus_model::record::RecordKind;
    use serde_json::json;

    #[test]
    fn a_command_id_is_claimed_once_until_it_is_released() {
        let (db, path) = temp_db("commands");
        db.insert_record("r1", RecordKind::Goal, "test", "/tmp", &json!({}), 1).unwrap();
        let claim = |id: &str| db.claim_command("r1", id, &json!({ "type": "pause" }), 2).unwrap();
        assert_eq!(claim("c1"), None);
        assert_eq!(claim("c1"), Some(CommandState::Running), "a second claim of one id fails");
        db.finish_command("r1", "c1").unwrap();
        assert_eq!(claim("c1"), Some(CommandState::Done));
        assert_eq!(claim("c2"), None);
        db.release_command("r1", "c2").unwrap();
        assert_eq!(claim("c2"), None, "a released id can be claimed again");
        // A restart leaves the unfinished one unknown; the finished one stays finished.
        db.interrupt_commands().unwrap();
        assert_eq!(claim("c2"), Some(CommandState::Interrupted));
        assert_eq!(claim("c1"), Some(CommandState::Done));
        let _ = std::fs::remove_dir_all(path);
    }
}
