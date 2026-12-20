//! What the lists read across goal runs: the teams they were made in.

use anyhow::Result;
use janus_store::Db;
use serde_json::Value;

/// The queries of the lists over every goal run.
pub trait HoldingDb {
    /// Every team goal runs were made in, from their snapshots, with how many runs each has and
    /// when the last began: so a team deleted since still leads to its runs.
    fn run_teams(&self) -> Result<Vec<Value>>;
}

impl HoldingDb for Db {
    fn run_teams(&self) -> Result<Vec<Value>> {
        self.rows("SELECT json_extract(snapshot, '$.team.id') AS team_id, json_extract(snapshot, '$.team.name'),
                    json_extract(snapshot, '$.team.path'), COUNT(*), MAX(created_at)
             FROM runs WHERE team_id IS NOT NULL GROUP BY team_id ORDER BY MAX(created_at) DESC", [], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?, "name": r.get::<_, Option<String>>(1)?, "path": r.get::<_, Option<String>>(2)?,
                "runs": r.get::<_, i64>(3)?, "lastAt": r.get::<_, i64>(4)?,
            }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_kernel::testkit::TestRecords;
    use janus_kernel::testkit::temp_db;
    use janus_model::record::{RecordKind, SoloKind};
    use serde_json::json;

    /// The teams runs were made in are listed from the runs' snapshots, so one deleted since
    /// still leads to its runs.
    #[test]
    fn teams_of_runs_outlive_the_team() {
        let (db, path) = temp_db("run-teams");
        let in_team = |id: &str| json!({ "team": { "id": id, "name": format!("{id} 名"), "path": "/tmp/x" } });
        db.insert_record("a", RecordKind::Goal, "g", "/tmp", &in_team("w1"), 1).unwrap();
        db.insert_record("b", RecordKind::Goal, "g", "/tmp", &in_team("w1"), 3).unwrap();
        db.insert_record("c", RecordKind::Goal, "g", "/tmp", &in_team("w2"), 2).unwrap();
        db.insert_record("d", RecordKind::Solo(SoloKind::Chat), "", "/tmp", &json!({}), 4).unwrap();
        let listed = db.run_teams().unwrap();
        assert_eq!(listed.len(), 2, "chats have no team");
        assert_eq!(
            (listed[0]["id"].as_str(), listed[0]["runs"].as_i64(), listed[0]["name"].as_str()),
            (Some("w1"), Some(2), Some("w1 名"))
        );
        let _ = std::fs::remove_dir_all(path);
    }
}
