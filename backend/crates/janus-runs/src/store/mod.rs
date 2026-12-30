//! The queries of goal runs' own tables and columns: the dispatch queue (a queued run, leaving
//! it, its place), what a Loop or the steward dispatched (`dispatch_key`), where the lead read the
//! board to, the worktree runs, the projects runs were made in, and each subtask's attempts
//! and outputs. What every record has (its row, status and log) is the records' own
//! (`janus_kernel::records::RecordsDb`).

pub mod merge_backs;

use crate::orchestrator::Found;
use anyhow::Result;
use janus_base::paths::Written;
use janus_kernel::records::{
    RecordRow, in_open_project, insert_event_in, run_row, select_runs, sql_kinds, sql_statuses,
};
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::status::{AttemptStatus, RecordStatus, RunOrigin};
use janus_model::record::{LogOwner, SoloKind};
use janus_model::run::status::MergeState;
use janus_session::DirectSnap;
use janus_store::{Db, sql_status};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::path::PathBuf;

/// Who a goal run is for, as `runs` records it: the person's own, or a dispatch of a Loop, the
/// steward or a chat.
#[derive(Clone, Copy)]
pub struct OriginRow<'a> {
    pub origin: RunOrigin,
    pub loop_id: Option<&'a str>,
    pub key: Option<&'a str>,
    pub source: Option<&'a str>,
    pub chat_id: Option<&'a str>,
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

/// A chat on its way to being a goal run (`RunsDb::adopt_chat`).
pub struct Adopted<'a> {
    pub id: &'a str,
    pub goal: &'a str,
    pub workdir: &'a str,
    pub snapshot: &'a Value,
    /// Where what Janus keeps of it and its copy were, and where they are now.
    pub moved: &'a [(PathBuf, PathBuf)],
    /// `run.crew`, then `run.queued`.
    pub events: [Event; 2],
}

/// The queries of goal runs' own tables and columns.
pub trait RunsDb {
    /// A goal run that waits in the dispatch queue, with its first event (`run.queued`, seq 1) in
    /// the same transaction: nothing can take it off the queue before its log begins. `workdir` is its
    /// project's directory until it starts. A Loop's key is unique in its project
    /// (`runs_dispatch_key`).
    fn insert_queued_run(
        &self,
        goal: &str,
        workdir: &str,
        snapshot: &Value,
        origin: &OriginRow<'_>,
        first: &Event,
    ) -> Result<()>;

    /// A chat becomes the queued goal run `a` says, under its id, in one transaction: its row, whose
    /// log it is, and the paths in it that named the chat's own directory. The lead's board starts
    /// from here. The new events as stored come back.
    fn adopt_chat(&self, a: Adopted<'_>) -> Result<[Event; 2]>;

    /// Take run `id` off the dispatch queue into `to`, with `event` (numbered as the next in the
    /// run's log) in the same transaction. `None` when it was no longer queued: someone else
    /// started, cancelled or deleted it first. The event as stored comes back.
    fn leave_queue(&self, id: &str, to: RecordStatus, event: Event) -> Result<Option<Event>>;

    /// Record `event` in run `id` while it is still queued, in one step with reading its
    /// status: `None` when it left the queue meanwhile.
    fn note_queued(&self, id: &str, event: Event) -> Result<Option<Event>>;

    /// A queued run starts: where it works and the snapshot it works with (project, worktree, base).
    fn start_run(&self, id: &str, workdir: &str, snapshot: &Value) -> Result<()>;

    /// Where run `id`'s lead last read the board (an event seq; 0 before it read any).
    fn lead_read_to(&self, id: &str) -> Result<i64>;

    /// Run `id`'s lead read the board up to event `seq`.
    fn set_lead_read_to(&self, id: &str, seq: i64) -> Result<()>;

    /// How run `id`'s turn that is not over found the person's folder it changes itself.
    fn folder_found(&self, id: &str) -> Result<Option<Found>>;

    /// A turn of run `id` found the folder so, or is over (`None`).
    fn set_folder_found(&self, id: &str, found: Option<&Found>) -> Result<()>;

    /// The delivered runs with a turn that is not over, and how it found the folder.
    fn folders_found(&self) -> Result<Vec<(String, Found)>>;

    /// The delivered runs somebody told something at `since` or later.
    fn delivered_told_since(&self, since: i64) -> Result<Vec<String>>;

    /// The dispatch queue: queued runs, the one waiting longest first.
    fn queued_runs(&self) -> Result<Vec<String>>;

    /// Goal runs working now (starting or running), the ones that take a slot of the queue.
    fn working_goal_runs(&self) -> Result<Vec<String>>;

    /// Goal runs that work in a worktree (`snapshot.worktree`).
    fn worktree_runs(&self) -> Result<Vec<RecordRow>>;

    /// Goal runs that change the person's folder itself in a repository (`snapshot.direct`) and are not
    /// over: starting, at work or cut off by a restart.
    fn direct_runs(&self) -> Result<Vec<RecordRow>>;

    /// Delivered goal runs whose result waits for another run to leave the person's folder before it is
    /// merged (`merge.state` `waiting`, as the last thing said of the merge), the one waiting longest first.
    fn merges_waiting(&self) -> Result<Vec<String>>;

    /// Delivered goal runs that changed the person's folder itself and whose changes were left there
    /// uncommitted (`merge.state` `blocked` or `held`, as the last thing said of them).
    fn uncommitted_runs(&self) -> Result<Vec<LeftThere>>;

    /// Delivered goal runs whose result is in their copy and not on its branch, for whatever reason but waiting
    /// for the folder, as the last thing said of the merge.
    fn held_in_copies(&self) -> Result<Vec<String>>;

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
}

/// A delivered run whose changes were left uncommitted in the person's folder.
pub struct LeftThere {
    pub id: String,
    /// Its last event.
    pub last: i64,
    pub direct: DirectSnap,
}

/// Delivered goal runs `r` that hold `which` and of whose merge the last thing said is one of `states`,
/// the longest ago first. Asked every minute, so it goes by the few events that say it and not by the runs,
/// whose every event it would read.
fn merges_left<T>(
    db: &Db,
    states: &[MergeState],
    (which, columns): (&str, &str),
    row: fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let kinds = sql_kinds(&[
        EventKind::RunDelivered,
        EventKind::RunMerged,
        EventKind::RunMergeAsked,
        EventKind::RunMergeHandedBack,
    ]);
    let states = states.iter().map(|s| format!("'{}'", s.as_str())).collect::<Vec<_>>().join(", ");
    db.rows(
        &format!(
            "SELECT {columns} FROM events d INDEXED BY events_type_ts CROSS JOIN runs r ON r.id = d.record_id
             WHERE r.status = ?1 AND d.type IN ({kinds}) AND {which}
               AND json_extract(d.data, '$.merge.state') IN ({states})
               AND NOT EXISTS (SELECT 1 FROM events e WHERE e.record_id = d.record_id AND e.seq > d.seq
                               AND e.type IN ({kinds}))
             ORDER BY d.ts"
        ),
        [RecordStatus::Delivered.as_str()],
        row,
    )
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
        in_open_project(&tx, snapshot)?;
        tx.execute(
            "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at, origin, loop_id, dispatch_key, source_url, chat_id)
             VALUES (?1, ?2, ?3, ?4, ?10, ?5, ?6, ?7, ?8, ?9, ?11)",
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
                RecordStatus::Queued.as_str(),
                origin.chat_id
            ],
        )?;
        insert_event_in(&tx, first)?;
        tx.commit()?;
        Ok(())
    }

    fn adopt_chat(&self, a: Adopted<'_>) -> Result<[Event; 2]> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        in_open_project(&tx, a.snapshot)?;
        let made = tx.execute(
            "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at, origin, loop_id, dispatch_key, source_url, chat_id, title)
             SELECT id, ?2, ?3, ?4, ?5, ?6, origin, loop_id, dispatch_key, source_url, chat_id, title FROM solos WHERE id = ?1 AND kind = ?7",
            params![
                a.id,
                a.goal,
                a.workdir,
                a.snapshot.to_string(),
                RecordStatus::Queued.as_str(),
                // Its turn in the queue counts from now, not from when the chat began.
                a.events[0].ts,
                SoloKind::Chat.as_str(),
            ],
        )?;
        anyhow::ensure!(made == 1, "对话 {} 已经不在了", a.id);
        tx.execute("DELETE FROM solos WHERE id = ?1", [a.id])?;
        // `data` is JSON: the path in it as JSON writes it, without the quotes.
        let quoted = |s: &str| Value::from(s).to_string().trim_matches('"').to_string();
        tx.execute("UPDATE events SET owner = ?2 WHERE record_id = ?1", params![a.id, LogOwner::Run.as_str()])?;
        let ways = |folder: &std::path::Path| janus_base::paths::spellings(&folder.written());
        for (from, to) in a.moved.iter().flat_map(|(from, to)| ways(from).into_iter().zip(ways(to))) {
            tx.execute(
                "UPDATE events SET text = REPLACE(text, ?2, ?3), data = REPLACE(data, ?4, ?5) WHERE record_id = ?1",
                params![a.id, from, to, quoted(&from), quoted(&to)],
            )?;
        }
        let [crew, queued] = a.events;
        let crew = Event { seq: insert_event_in(&tx, &crew)?, ..crew };
        let queued = Event { seq: insert_event_in(&tx, &queued)?, ..queued };
        tx.execute("UPDATE runs SET lead_read_to = ?2 WHERE id = ?1", params![a.id, queued.seq])?;
        tx.commit()?;
        Ok([crew, queued])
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

    fn folder_found(&self, id: &str) -> Result<Option<Found>> {
        let conn = self.conn();
        let found = conn.query_row("SELECT folder_found FROM runs WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        let found: Option<String> = found.flatten();
        Ok(found.map(|f| serde_json::from_str(&f)).transpose()?)
    }

    fn set_folder_found(&self, id: &str, found: Option<&Found>) -> Result<()> {
        let found = found.map(serde_json::to_string).transpose()?;
        self.conn().execute("UPDATE runs SET folder_found = ?2 WHERE id = ?1", params![id, found])?;
        Ok(())
    }

    fn folders_found(&self) -> Result<Vec<(String, Found)>> {
        let found = "SELECT id, folder_found FROM runs WHERE status = ?1 AND folder_found IS NOT NULL";
        let rows: Vec<(String, String)> =
            self.rows(found, [RecordStatus::Delivered.as_str()], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.into_iter().map(|(id, found)| Ok((id, serde_json::from_str(&found)?))).collect()
    }

    fn delivered_told_since(&self, since: i64) -> Result<Vec<String>> {
        self.rows(
            "SELECT DISTINCT record_id FROM events WHERE type = ?1 AND ts >= ?2
             AND record_id IN (SELECT id FROM runs WHERE status = ?3)",
            params![EventKind::UserMessage.as_str(), since, RecordStatus::Delivered.as_str()],
            |r| r.get(0),
        )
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

    fn direct_runs(&self) -> Result<Vec<RecordRow>> {
        let going = sql_statuses(|s| s.is_active() || s == RecordStatus::Interrupted);
        let direct = format!("WHERE status IN {going} AND json_extract(snapshot, '$.direct.repo') IS NOT NULL");
        self.rows(&select_runs(&direct), [], run_row)
    }

    fn merges_waiting(&self) -> Result<Vec<String>> {
        merges_left(self, &[MergeState::Waiting], ("TRUE", "r.id"), |r| r.get(0))
    }

    fn uncommitted_runs(&self) -> Result<Vec<LeftThere>> {
        let direct = "json_extract(r.snapshot, '$.direct.repo') IS NOT NULL";
        let columns = "r.id, (SELECT MAX(seq) FROM events WHERE record_id = r.id),
             json_extract(r.snapshot, '$.direct.repo'), json_extract(r.snapshot, '$.direct.branch')";
        merges_left(self, &[MergeState::Blocked, MergeState::Held], (direct, columns), |r| {
            let direct = DirectSnap { repo: PathBuf::from(r.get::<_, String>(2)?), branch: r.get(3)? };
            Ok(LeftThere { id: r.get(0)?, last: r.get(1)?, direct })
        })
    }

    fn held_in_copies(&self) -> Result<Vec<String>> {
        let states = [MergeState::Held, MergeState::Blocked, MergeState::Conflict, MergeState::Resolving];
        let in_copy = "json_extract(r.snapshot, '$.worktree.repo') IS NOT NULL";
        merges_left(self, &states, (in_copy, "r.id"), |r| r.get(0))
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_kernel::records::RecordsDb;
    use janus_kernel::records::solos::SolosDb;
    use janus_kernel::testkit::TestRecords;
    use janus_kernel::testkit::temp_db;
    use janus_model::record::{LogOwner, RecordKind, SoloKind};
    use janus_session::action::store::CommandsDb;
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
