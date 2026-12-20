//! The queries of goal runs' own tables and columns: the dispatch queue (a queued run, leaving
//! it, its place), what a Loop or the steward dispatched (`dispatch_key`), where the lead read the
//! board to, the worktree runs, the teams runs were made in, and each subtask's attempts, outputs
//! and verifications. What every record has (its row, status and log) is the records' own
//! (`janus_kernel::records::RecordsDb`).

pub(crate) mod merge_backs;

use anyhow::Result;
use janus_kernel::records::{RecordRow, insert_event_in, run_row, select_runs, sql_statuses};
use janus_model::record::log::Event;
use janus_model::record::status::{AttemptStatus, RecordStatus, RunOrigin};
use janus_store::{Db, sql_status};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;

/// Who a goal run is for, as `runs` records it: the person's own, or a Loop's dispatch.
pub struct OriginRow<'a> {
    pub origin: RunOrigin,
    pub loop_id: Option<&'a str>,
    pub key: Option<&'a str>,
    pub source: Option<&'a str>,
}

/// What changed about an attempt besides its status: whichever of these are known now.
#[derive(Default)]
pub struct AttemptUpdate<'a> {
    pub session: Option<&'a str>,
    pub workdir: Option<&'a str>,
    pub error: Option<&'a str>,
    pub ended: Option<i64>,
}

/// One row of `outputs`.
pub struct OutputRow<'a> {
    pub run_id: &'a str,
    pub subtask: &'a str,
    pub attempt: i64,
    pub name: &'a str,
    pub kind: &'a str,
    pub path: &'a str,
    pub sha256: &'a str,
    pub bytes: i64,
    pub created_at: i64,
}

/// One row of `verifications`: how an attempt's result check went.
pub struct VerificationRow<'a> {
    pub run_id: &'a str,
    pub subtask: &'a str,
    pub attempt: i64,
    pub attempt_id: &'a str,
    pub status: &'a str,
    pub details: &'a Value,
    pub created_at: i64,
}

/// The queries of goal runs' own tables and columns.
pub trait RunsDb {
    /// A goal run that waits in the dispatch queue, with its first event (`run.queued`, seq 1) in
    /// the same transaction: nothing can take it off the queue before its log begins. `workdir` is its
    /// team's directory until it starts. A Loop's key is unique in its team
    /// (`runs_dispatch_key`).
    // @project-doc docs/domains/20261031-run_lifecycle.md#dispatch_queue
    fn insert_queued_run(
        &self,
        goal: &str,
        workdir: &str,
        snapshot: &Value,
        origin: &OriginRow<'_>,
        first: &Event,
    ) -> Result<()>;

    /// Take run `id` off the dispatch queue into `to`, with `event` (numbered as the next in the
    /// run's log) in the same transaction. `None` when it was no longer queued: someone else
    /// started, cancelled or deleted it first. The event as stored comes back.
    fn leave_queue(&self, id: &str, to: RecordStatus, event: Event) -> Result<Option<Event>>;

    /// Record `event` in run `id` while it is still queued, in one step with reading its
    /// status: `None` when it left the queue meanwhile.
    fn note_queued(&self, id: &str, event: Event) -> Result<Option<Event>>;

    /// The run a team already has for dispatch key `key` of an origin (Loops or the steward:
    /// each has keys of its own, `runs_dispatch_key`), and its status.
    fn dispatched(&self, team: &str, origin: RunOrigin, key: &str) -> Result<Option<(String, String)>>;

    /// The goal runs a Loop dispatched (in one status), newest first.
    fn dispatched_runs(&self, loop_id: &str, status: Option<RecordStatus>, limit: usize) -> Result<Vec<RecordRow>>;

    /// How many runs a Loop dispatched, by status.
    fn dispatched_counts(&self, loop_id: &str) -> Result<Value>;

    /// A queued run starts: where it works and the snapshot it works with (team, worktree, base).
    fn start_run(&self, id: &str, workdir: &str, snapshot: &Value) -> Result<()>;

    /// Where run `id`'s lead last read the board (an event seq; 0 before it read any).
    // @project-doc docs/domains/20261031-goal_mode.md#board_push
    fn lead_read_to(&self, id: &str) -> Result<i64>;

    /// Run `id`'s lead read the board up to event `seq`.
    fn set_lead_read_to(&self, id: &str, seq: i64) -> Result<()>;

    /// The dispatch queue: queued runs, the one waiting longest first.
    fn queued_runs(&self) -> Result<Vec<String>>;

    /// Goal runs working now (starting or running), the ones that take a slot of the queue.
    fn working_goal_runs(&self) -> Result<Vec<String>>;

    /// Goal runs that work in a worktree (`snapshot.worktree`).
    fn worktree_runs(&self) -> Result<Vec<RecordRow>>;

    /// Every team goal runs were made in, from their snapshots, with how many runs each has and
    /// when the last began: so a team deleted since still leads to its runs.
    fn run_teams(&self) -> Result<Vec<Value>>;

    fn unfinished_runs(&self) -> Result<Vec<String>>;

    fn start_attempt(&self, run_id: &str, subtask: &str, n: i64, member: &str, agent: &str, now: i64) -> Result<()>;

    fn update_attempt(
        &self,
        run_id: &str,
        subtask: &str,
        n: i64,
        status: AttemptStatus,
        update: AttemptUpdate<'_>,
    ) -> Result<()>;

    /// Attempts left running by a previous process; recovery closes them instead of guessing.
    fn orphaned_attempts(&self) -> Result<Vec<(String, String, i64)>>;

    fn insert_output(&self, a: &OutputRow<'_>) -> Result<()>;

    fn insert_verification(&self, v: &VerificationRow<'_>) -> Result<()>;
}

impl RunsDb for Db {
    fn insert_queued_run(
        &self,
        goal: &str,
        workdir: &str,
        snapshot: &Value,
        origin: &OriginRow<'_>,
        first: &Event,
    ) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at, origin, loop_id, dispatch_key, source_url)
             VALUES (?1, ?2, ?3, ?4, ?10, ?5, ?6, ?7, ?8, ?9)",
            params![
                first.record_id,
                goal,
                workdir,
                snapshot.to_string(),
                first.ts,
                origin.origin.as_str(),
                origin.loop_id,
                origin.key,
                origin.source,
                RecordStatus::Queued.as_str()
            ],
        )?;
        insert_event_in(&tx, first)?;
        tx.commit()?;
        Ok(())
    }

    fn leave_queue(&self, id: &str, to: RecordStatus, event: Event) -> Result<Option<Event>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let left = tx.execute(
            "UPDATE runs SET status = ?2 WHERE id = ?1 AND status = ?3",
            params![id, to.as_str(), RecordStatus::Queued.as_str()],
        )?;
        if left == 0 {
            return Ok(None);
        }
        let seq = insert_event_in(&tx, &event)?;
        tx.commit()?;
        Ok(Some(Event { seq, ..event }))
    }

    fn note_queued(&self, id: &str, event: Event) -> Result<Option<Event>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let queued: Option<String> =
            tx.query_row("SELECT status FROM runs WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        if queued.as_deref() != Some(RecordStatus::Queued.as_str()) {
            return Ok(None);
        }
        let seq = insert_event_in(&tx, &event)?;
        tx.commit()?;
        Ok(Some(Event { seq, ..event }))
    }

    fn dispatched(&self, team: &str, origin: RunOrigin, key: &str) -> Result<Option<(String, String)>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT id, status FROM runs
                 WHERE json_extract(snapshot, '$.team.id') = ?1 AND origin = ?2 AND dispatch_key = ?3",
                params![team, origin.as_str(), key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    fn dispatched_runs(&self, loop_id: &str, status: Option<RecordStatus>, limit: usize) -> Result<Vec<RecordRow>> {
        self.rows(
            &select_runs(
                "WHERE loop_id = ?1 AND (?2 IS NULL OR status = ?2) ORDER BY created_at DESC, id DESC LIMIT ?3",
            ),
            params![loop_id, status.map(|s| s.as_str()), limit as i64],
            run_row,
        )
    }

    fn dispatched_counts(&self, loop_id: &str) -> Result<Value> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT status, COUNT(*) FROM runs WHERE loop_id = ?1 GROUP BY status")?;
        let rows = stmt.query_map(params![loop_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut out = serde_json::Map::new();
        for row in rows {
            let (status, n) = row?;
            out.insert(status, n.into());
        }
        Ok(out.into())
    }

    fn start_run(&self, id: &str, workdir: &str, snapshot: &Value) -> Result<()> {
        self.conn().execute(
            "UPDATE runs SET workdir = ?2, snapshot = ?3 WHERE id = ?1",
            params![id, workdir, snapshot.to_string()],
        )?;
        Ok(())
    }

    fn lead_read_to(&self, id: &str) -> Result<i64> {
        let conn = self.conn();
        Ok(conn.query_row("SELECT lead_read_to FROM runs WHERE id = ?1", [id], |r| r.get(0)).optional()?.unwrap_or(0))
    }

    fn set_lead_read_to(&self, id: &str, seq: i64) -> Result<()> {
        self.conn().execute("UPDATE runs SET lead_read_to = ?2 WHERE id = ?1", params![id, seq])?;
        Ok(())
    }

    fn queued_runs(&self) -> Result<Vec<String>> {
        self.rows(
            "SELECT id FROM runs WHERE status = ?1 ORDER BY created_at, id",
            [RecordStatus::Queued.as_str()],
            |r| r.get(0),
        )
    }

    fn working_goal_runs(&self) -> Result<Vec<String>> {
        self.rows(&format!("SELECT id FROM runs WHERE status IN {}", sql_statuses(RecordStatus::is_active)), [], |r| {
            r.get(0)
        })
    }

    fn worktree_runs(&self) -> Result<Vec<RecordRow>> {
        self.rows(&select_runs("WHERE json_extract(snapshot, '$.worktree.repo') IS NOT NULL"), [], run_row)
    }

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

    fn unfinished_runs(&self) -> Result<Vec<String>> {
        self.rows(&format!("SELECT id FROM runs WHERE status IN {}", sql_statuses(RecordStatus::is_active)), [], |r| {
            r.get(0)
        })
    }

    fn start_attempt(&self, run_id: &str, subtask: &str, n: i64, member: &str, agent: &str, now: i64) -> Result<()> {
        self.conn().execute(
            "INSERT OR REPLACE INTO attempts (run_id, subtask, n, member, agent, status, started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![run_id, subtask, n, member, agent, AttemptStatus::Starting.as_str(), now],
        )?;
        Ok(())
    }

    fn update_attempt(
        &self,
        run_id: &str,
        subtask: &str,
        n: i64,
        status: AttemptStatus,
        update: AttemptUpdate<'_>,
    ) -> Result<()> {
        let AttemptUpdate { session, workdir, error, ended } = update;
        self.conn().execute(
            "UPDATE attempts SET status = ?4,
               session = COALESCE(?5, session), workdir = COALESCE(?6, workdir),
               error = COALESCE(?7, error), ended_at = COALESCE(?8, ended_at)
             WHERE run_id = ?1 AND subtask = ?2 AND n = ?3",
            params![run_id, subtask, n, status.as_str(), session, workdir, error, ended],
        )?;
        Ok(())
    }

    fn orphaned_attempts(&self) -> Result<Vec<(String, String, i64)>> {
        let open = [AttemptStatus::Starting, AttemptStatus::Running].map(|s| sql_status(s.as_str())).join(", ");
        self.rows(&format!("SELECT run_id, subtask, n FROM attempts WHERE status IN ({open})"), [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
    }

    fn insert_output(&self, a: &OutputRow<'_>) -> Result<()> {
        self.conn().execute(
            "INSERT INTO outputs (run_id, subtask, attempt, name, kind, path, sha256, bytes, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![a.run_id, a.subtask, a.attempt, a.name, a.kind, a.path, a.sha256, a.bytes, a.created_at],
        )?;
        Ok(())
    }

    fn insert_verification(&self, v: &VerificationRow<'_>) -> Result<()> {
        self.conn().execute(
            "INSERT OR REPLACE INTO verifications (run_id, subtask, attempt, attempt_id, status, details, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![v.run_id, v.subtask, v.attempt, v.attempt_id, v.status, v.details.to_string(), v.created_at],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testkit::temp_db;
    use crate::engine::action::store::CommandsDb;
    use janus_kernel::records::RecordsDb;
    use janus_kernel::records::solos::SolosDb;
    use janus_kernel::testkit::TestRecords;
    use janus_model::record::{LogOwner, RecordKind, SoloKind};
    use serde_json::json;

    /// A run's status is stored only along a legal move, whoever writes it; the working runs
    /// and Solos are the ones `is_active` names.
    #[test]
    fn a_run_status_moves_only_along_a_legal_move() {
        let (db, path) = temp_db("run-status-moves");
        db.insert_record("r", RecordKind::Goal, "g", "/w", &json!({}), 1).unwrap();
        db.insert_record("c", RecordKind::Solo(SoloKind::Chat), "", "/w", &json!({}), 2).unwrap();
        let status = |id: &str| db.record(id).unwrap().unwrap().status;
        db.set_run_status("r", RecordStatus::Running).unwrap();
        db.set_run_status("r", RecordStatus::Cancelled).unwrap();
        let refused = db.set_run_status("r", RecordStatus::Running).unwrap_err();
        assert!(format!("{refused:#}").contains("cancelled"), "{refused:#}");
        assert_eq!(status("r"), RecordStatus::Cancelled, "a refused move leaves the status");
        db.set_run_status("gone", RecordStatus::Running).unwrap();
        assert_eq!(db.unfinished_runs().unwrap(), Vec::<String>::new());
        assert_eq!(db.unfinished_solos().unwrap(), ["c"]);
        assert_eq!(db.active_in("/w").unwrap().iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["c"]);
        db.force_run_status("r", RecordStatus::Starting).unwrap();
        assert_eq!(
            (db.working_goal_runs().unwrap(), db.unfinished_runs().unwrap()),
            (vec!["r".into()], vec!["r".into()])
        );
        let _ = std::fs::remove_dir_all(path);
    }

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

    #[test]
    fn deleting_a_run_removes_its_rows_and_leaves_other_runs_whole() {
        let (db, path) = temp_db("delete-run");
        for (id, created) in [("r1", 1), ("r2", 2)] {
            db.insert_record(id, RecordKind::Goal, "g", "/tmp", &json!({}), created).unwrap();
            db.insert_event(&Event {
                owner: janus_model::record::LogOwner::Run,
                record_id: id.into(),
                seq: 1,
                ts: created,
                kind: "run.created".into(),
                actor: "user".into(),
                to: None,
                subtask: None,
                attempt: None,
                text: "g".into(),
                data: None,
            })
            .unwrap();
            db.start_attempt(id, "T1", 1, "m", "codex", created).unwrap();
            db.insert_output(&OutputRow {
                run_id: id,
                subtask: "T1",
                attempt: 1,
                name: "T1-a1-report.md",
                kind: "report",
                path: "/p",
                sha256: "s",
                bytes: 1,
                created_at: created,
            })
            .unwrap();
            db.insert_verification(&VerificationRow {
                run_id: id,
                subtask: "T1",
                attempt: 1,
                attempt_id: "a",
                status: "passed",
                details: &json!({}),
                created_at: created,
            })
            .unwrap();
            db.claim_command(id, "c", &json!({}), created).unwrap();
        }
        db.delete_record("r1", LogOwner::Run).unwrap();
        assert!(db.record("r1").unwrap().is_none());
        assert!(db.events("r1", 0).unwrap().is_empty());
        assert_eq!(serde_json::to_value(db.record("r2").unwrap().unwrap()).unwrap()["goal"], "g");
        assert_eq!(db.events("r2", 0).unwrap().len(), 1);
        // Deleting it again changes nothing else.
        db.delete_record("r1", LogOwner::Run).unwrap();
        assert!(db.record("r2").unwrap().is_some());
        let _ = std::fs::remove_dir_all(path);
    }
}
