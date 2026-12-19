//! SQLite fact store. Events are the source of truth; `runs`, `solos`, `attempts` and `outputs`
//! are indexes kept alongside them so the scheduler and UI can query without replaying.

use crate::base::wire::wire_enum;
use crate::chat::model::{ChatDir, ChatWith};
use crate::engine::record::events::EventKind;
use crate::engine::record::status::{AttemptStatus, RunOrigin};
use crate::engine::record::status::{CommandState, RecordStatus};
use crate::engine::record::{Actor, LogOwner, RecordKind, SoloKind};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;

pub(crate) mod inbox_marks;
pub(crate) mod merge_backs;
mod solos;
#[cfg(test)]
mod template;
#[cfg(test)]
pub use crate::steward::store::activity::{Activity, ActivityData};
pub use inbox_marks::InboxMark;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// The id of the run or Solo whose log it is in; `owner` says which.
    pub record_id: String,
    pub owner: LogOwner,
    pub seq: i64,
    pub ts: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub actor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtask: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt: Option<i64>,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl Event {
    /// What happened; `Unknown` for a kind an earlier Janus wrote and this one no longer does.
    pub fn kind(&self) -> EventKind {
        EventKind::parse(&self.kind).unwrap_or(EventKind::Unknown)
    }

    /// Who did it (`actor`).
    pub fn actor(&self) -> Actor {
        Actor::of(&self.actor)
    }

    /// Whom it was for (`to`), if anyone.
    pub fn to(&self) -> Option<Actor> {
        self.to.as_deref().map(Actor::of)
    }

    /// Part of the lead's own session: the lead's step, or what reached it, outside any subtask.
    pub fn in_lead_session(&self) -> bool {
        self.subtask.is_none() && (self.actor() == Actor::Lead || self.to() == Some(Actor::Lead))
    }
}

/// A setting stored as one row of `configs`: its kind and its id.
pub trait Setting: Serialize + serde::de::DeserializeOwned {
    const KIND: ConfigKind;
    fn id(&self) -> &str;
}

/// A setting that is the one row of its kind (`configs` row `KIND`, id `app`): the app's
/// language and time zone, phone access, code mode, the library's settings, the steward's
/// settings. `Default` is what it is before the person sets it.
pub trait AppSetting: Serialize + serde::de::DeserializeOwned + Default {
    const KIND: ConfigKind;
}

/// The id of the one row of an `AppSetting`.
const APP_SETTING: &str = "app";

wire_enum! {
    /// What a row of `configs` is (`configs.kind`): the setup objects, the library's items and
    /// sources, team Loops, the hidden paths of the person's home, and Janus's own marks.
    pub enum ConfigKind {
        Agent = "agent",
        Employee = "employee",
        Team = "team",
        Loop = "loop",
        /// A resource of the library (`library::Resource`): a skill or an MCP server.
        Resource = "resource",
        LibrarySource = "library_source",
        HostEnv = "host_env",
        /// The language the app is used in (`lang`), one row; none means Chinese.
        Language = "language",
        /// Code mode (`enabled`: whether the MCP router gives `run_code`), one row; none means
        /// on.
        CodeMode = "code_mode",
        /// The library's settings (`autoUpdate`: whether a source with news is fetched on its own),
        /// one row; none means auto-update on.
        LibrarySettings = "library_settings",
        /// Phone access: whether phones on the local network may reach Janus (`enabled`), one
        /// row; none means off.
        PhoneAccess = "phone_access",
        /// The time zone Janus keeps time in (`zone`), one row; none follows the system.
        TimeZone = "time_zone",
        /// The steward's settings (`steward::Settings`), one row.
        Steward = "steward",
        /// A source of the steward (`steward::Source`).
        StewardSource = "steward_source",
        /// Janus's own marks, such as `seeded` once the default employees were written.
        Meta = "meta",
    }
}

pub struct Db(pub(crate) Mutex<Connection>);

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

/// Which records a list asks for (`Db::records_page`).
pub struct RecordsPage {
    pub kind: RecordKind,
    pub team: Option<String>,
    /// Only runs in one of these states; `None` for any.
    pub statuses: Option<Vec<RecordStatus>>,
    /// Only the runs this Loop dispatched.
    pub loop_id: Option<String>,
    /// The creation time and id of the last run already listed; `None` for the first page.
    pub before: Option<(i64, String)>,
    pub limit: usize,
}

/// Write one event through `conn` (a connection, or a transaction in progress), as the next in
/// its run's log: the seq is given here, in the same statement, and comes back. `e.seq` is not
/// read. One place numbers every run's events, so no two writers can take the same seq.
// @project-doc docs/interfaces/20261031-events.md#event_shape
fn insert_event_in(conn: &Connection, e: &Event) -> Result<i64> {
    Ok(conn.query_row(
        "INSERT INTO events (record_id, seq, ts, type, actor, to_member, subtask, attempt, text, data, owner)
         VALUES (?1, (SELECT COALESCE(MAX(seq), 0) + 1 FROM events WHERE record_id = ?1), ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         RETURNING seq",
        params![
            e.record_id,
            e.ts,
            e.kind,
            e.actor,
            e.to,
            e.subtask,
            e.attempt,
            e.text,
            e.data.as_ref().map(Value::to_string),
            e.owner.as_str()
        ],
        |r| r.get(0),
    )?)
}

/// A query over `runs` that reads whole rows (`run_row`): `rest` follows `FROM runs`. A queued
/// run's place in the dispatch queue is counted in the same statement, so it is of the same moment
/// as its status.
fn select_runs(rest: &str) -> String {
    let queued = sql_status(RecordStatus::Queued.as_str());
    format!(
        "SELECT id, goal, workdir, snapshot, status, created_at, origin, loop_id, dispatch_key, source_url,
                CASE WHEN status = {queued} THEN (
                  SELECT COUNT(*) FROM runs q WHERE q.status = {queued}
                    AND (q.created_at < runs.created_at OR (q.created_at = runs.created_at AND q.id <= runs.id))
                ) END
         FROM runs {rest}"
    )
}

/// A status as SQL writes it (`'queued'`), from its enum: no query names a status by hand
/// (`architecture.rs` checks).
pub(crate) fn sql_status(status: &'static str) -> String {
    format!("'{status}'")
}

/// The statuses of a record `which` keeps, as an SQL list: `('starting', 'running')`.
fn sql_statuses(which: impl Fn(RecordStatus) -> bool) -> String {
    let names: Vec<String> =
        RecordStatus::ALL.iter().copied().filter(|s| which(*s)).map(|s| sql_status(s.as_str())).collect();
    format!("({})", names.join(", "))
}

/// A `runs` row as the API and the orchestrator read it.
fn run_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RecordRow> {
    Ok(RecordRow {
        id: r.get(0)?,
        goal: r.get(1)?,
        workdir: r.get(2)?,
        snapshot: serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or(Value::Null),
        status: wire(r, 4, RecordStatus::parse)?,
        created_at: r.get(5)?,
        kind: RecordKind::Goal,
        origin: RecordOrigin::read(wire(r, 6, RunOrigin::parse)?, r.get(7)?, r.get(8)?, r.get(9)?)?,
        queue_position: r.get(10)?,
    })
}

/// A query over `solos` that reads whole rows (`solo_row`): `rest` follows `FROM solos`.
fn select_solos(rest: &str) -> String {
    format!("SELECT id, title, workdir, snapshot, status, created_at, kind, origin FROM solos {rest}")
}

/// A `solos` row as the API and the service read it.
fn solo_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RecordRow> {
    Ok(RecordRow {
        id: r.get(0)?,
        goal: r.get(1)?,
        workdir: r.get(2)?,
        snapshot: serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or(Value::Null),
        status: wire(r, 4, RecordStatus::parse)?,
        created_at: r.get(5)?,
        kind: RecordKind::Solo(wire(r, 6, SoloKind::parse)?),
        origin: RecordOrigin::read(wire(r, 7, RunOrigin::parse)?, None, None, None)?,
        queue_position: None,
    })
}

/// A stored string as the wire enum it names; a string no value has is an error, not a default.
pub(crate) fn wire<T>(r: &rusqlite::Row<'_>, i: usize, parse: fn(&str) -> Option<T>) -> rusqlite::Result<T> {
    let s = r.get::<_, String>(i)?;
    parse(&s).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, format!("不认识的值 {s}").into())
    })
}

/// A row of `runs` (a goal) or of `solos`, as the API sends it. A Solo has no place in the queue;
/// its origin is the person's, or the steward's (no key) for a chat it started.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RecordRow {
    pub id: String,
    /// The goal; a Solo's title (a chat's first message, a Loop's name).
    pub goal: String,
    /// Where its sessions work (`docs/domains/20261206-run_workdir.md`): its worktree, the team's
    /// directory, or a chat's own directory or project.
    pub workdir: String,
    /// The snapshot it started with (`snapshot`): its team, its members, its worktree.
    pub snapshot: Value,
    pub status: RecordStatus,
    pub created_at: i64,
    pub kind: RecordKind,
    #[serde(flatten)]
    pub origin: RecordOrigin,
    /// Its place in the dispatch queue, while it waits there.
    pub queue_position: Option<i64>,
}

/// Who asked for a record and what came with it (`runs.origin`, `loop_id`, `dispatch_key`,
/// `source_url`), sent as `origin` with `loopId`, `dispatchKey` and `sourceUrl`. The dispatch key
/// is unique among the runs one kind of origin dispatched to a team (`runs_dispatch_key`), so a
/// Loop's key and the steward's never meet.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "origin", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum RecordOrigin {
    /// The person.
    User,
    /// A Loop's dispatch: the Loop (a Loop's own session is found from the Loop, `LoopDef.solo`,
    /// not from here), its key for what the run is about, and where that came from.
    Loop { loop_id: String, dispatch_key: String, source_url: Option<String> },
    /// The steward: a goal it dispatched, with its key, or a chat it started (none).
    Steward { dispatch_key: Option<String> },
}

impl RecordOrigin {
    pub fn kind(&self) -> RunOrigin {
        match self {
            RecordOrigin::User => RunOrigin::User,
            RecordOrigin::Loop { .. } => RunOrigin::Loop,
            RecordOrigin::Steward { .. } => RunOrigin::Steward,
        }
    }

    /// The Loop that dispatched it.
    pub fn loop_id(&self) -> Option<&str> {
        match self {
            RecordOrigin::Loop { loop_id, .. } => Some(loop_id),
            _ => None,
        }
    }

    /// The key it was dispatched under, by a Loop or the steward.
    pub fn dispatch_key(&self) -> Option<&str> {
        match self {
            RecordOrigin::Loop { dispatch_key, .. } => Some(dispatch_key),
            RecordOrigin::Steward { dispatch_key } => dispatch_key.as_deref(),
            RecordOrigin::User => None,
        }
    }

    /// The origin of a stored row: its kind, and the columns that go with it. A Loop's run
    /// without its Loop or key is an error, not a default.
    fn read(
        kind: RunOrigin,
        loop_id: Option<String>,
        key: Option<String>,
        source_url: Option<String>,
    ) -> rusqlite::Result<RecordOrigin> {
        Ok(match kind {
            RunOrigin::User => RecordOrigin::User,
            RunOrigin::Steward => RecordOrigin::Steward { dispatch_key: key },
            RunOrigin::Loop => match (loop_id, key) {
                (Some(loop_id), Some(dispatch_key)) => RecordOrigin::Loop { loop_id, dispatch_key, source_url },
                _ => {
                    return Err(rusqlite::Error::FromSqlConversionFailure(
                        6,
                        rusqlite::types::Type::Text,
                        "值班派出的任务缺少值班或派发的 key".into(),
                    ));
                }
            },
        })
    }
}

/// Whether the origin is of this kind.
impl PartialEq<RunOrigin> for RecordOrigin {
    fn eq(&self, kind: &RunOrigin) -> bool {
        self.kind() == *kind
    }
}

/// Event kinds as a SQL list, `'a', 'b'`: queries name kinds through `EventKind`, never as text.
fn sql_kinds(kinds: &[EventKind]) -> String {
    kinds.iter().map(|k| format!("'{}'", k.as_str())).collect::<Vec<_>>().join(", ")
}

/// An `events` row.
fn event_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Event> {
    let (e, data) = raw_event_row(r)?;
    Ok(with_data(e, data))
}

/// An event row with its `data` still as stored: parsed after the connection is let go
/// (`Db::read_events`).
fn raw_event_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<(Event, Option<String>)> {
    let e = Event {
        record_id: r.get(0)?,
        seq: r.get(1)?,
        ts: r.get(2)?,
        kind: r.get(3)?,
        actor: r.get(4)?,
        to: r.get(5)?,
        subtask: r.get(6)?,
        attempt: r.get(7)?,
        text: r.get(8)?,
        data: None,
        owner: wire(r, 10, LogOwner::parse)?,
    };
    Ok((e, r.get(9)?))
}

fn with_data(mut e: Event, data: Option<String>) -> Event {
    e.data = data.and_then(|s| serde_json::from_str(&s).ok());
    e
}

/// Who a goal run is for, as `runs` records it: the person's own, or a Loop's dispatch.
pub struct OriginRow<'a> {
    pub origin: crate::engine::record::status::RunOrigin,
    pub loop_id: Option<&'a str>,
    pub key: Option<&'a str>,
    pub source: Option<&'a str>,
}

impl Db {
    /// Opens the database and brings it up to this build's data version (see `migrations`), saying
    /// what the upgrade did.
    // @project-doc docs/architecture/20261213-data_migrations.md#migrations
    pub fn open(layout: &crate::base::layout::Layout) -> Result<(Db, crate::store::migrations::Report)> {
        let path = layout.db();
        std::fs::create_dir_all(path.parent().context("data")?)?;
        let mut conn = Connection::open(&path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        // A test's database is thrown away: its commits do not wait for the disk, and pages written
        // before it goes never reach it (docs/operations/20261031-testing.md#test_db_template).
        #[cfg(test)]
        conn.execute_batch("PRAGMA synchronous = OFF;")?;
        let report = crate::store::migrations::upgrade(&mut conn, Some(layout))?;
        Ok((Db(Mutex::new(conn)), report))
    }

    /// The data version of this database (`PRAGMA user_version`).
    pub fn data_version(&self) -> Result<u32> {
        Ok(self.0.lock().unwrap().pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    /// Every row `sql` selects with `params`, each read by `row`, gathered into `C` (a list, a map).
    pub(crate) fn rows<T, C: FromIterator<T>>(
        &self,
        sql: &str,
        params: impl rusqlite::Params,
        row: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<C> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(params, row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A record that starts now, for a test: a goal run into `runs`, a Solo the person started
    /// into `solos`. `goal` is a run's goal or a Solo's title.
    #[cfg(test)]
    pub fn insert_record(
        &self,
        id: &str,
        kind: RecordKind,
        goal: &str,
        workdir: &str,
        snapshot: &Value,
        now: i64,
    ) -> Result<()> {
        match kind {
            RecordKind::Goal => self.0.lock().unwrap().execute(
                "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, goal, workdir, snapshot.to_string(), RecordStatus::Starting.as_str(), now],
            )?,
            RecordKind::Solo(kind) => {
                return self.insert_solo(id, (kind, RunOrigin::User), goal, workdir, snapshot, now);
            }
        };
        Ok(())
    }

    /// A Solo that starts now, with who it was started by (the person, or the steward for a chat
    /// it handed work off to) in the same row.
    pub fn insert_solo(
        &self,
        id: &str,
        (kind, origin): (SoloKind, RunOrigin),
        title: &str,
        workdir: &str,
        snapshot: &Value,
        now: i64,
    ) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at, origin)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                id,
                kind.as_str(),
                title,
                workdir,
                snapshot.to_string(),
                RecordStatus::Starting.as_str(),
                now,
                origin.as_str()
            ],
        )?;
        Ok(())
    }

    /// A goal run that waits in the dispatch queue, with its first event (`run.queued`, seq 1) in
    /// the same transaction: nothing can take it off the queue before its log begins. `workdir` is its
    /// team's directory until it starts. A Loop's key is unique in its team
    /// (`runs_dispatch_key`).
    // @project-doc docs/domains/20261031-run_lifecycle.md#dispatch_queue
    pub fn insert_queued_run(
        &self,
        goal: &str,
        workdir: &str,
        snapshot: &Value,
        origin: &OriginRow<'_>,
        first: &Event,
    ) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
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

    /// Take run `id` off the dispatch queue into `to`, with `event` (numbered as the next in the
    /// run's log) in the same transaction. `None` when it was no longer queued: someone else
    /// started, cancelled or deleted it first. The event as stored comes back.
    pub fn leave_queue(&self, id: &str, to: RecordStatus, event: Event) -> Result<Option<Event>> {
        let mut conn = self.0.lock().unwrap();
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

    /// Record `event` in run `id` while it is still queued, in one step with reading its
    /// status: `None` when it left the queue meanwhile.
    pub fn note_queued(&self, id: &str, event: Event) -> Result<Option<Event>> {
        let mut conn = self.0.lock().unwrap();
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

    /// The latest event of one of `kinds` in record `record_id`, read from the end of its log.
    pub fn last_event_of(&self, record_id: &str, kinds: &[EventKind]) -> Result<Option<Event>> {
        let kinds = serde_json::to_string(&kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>())?;
        let raw = self
            .0
            .lock()
            .unwrap()
            .prepare_cached(
                "SELECT record_id, seq, ts, type, actor, to_member, subtask, attempt, text, data, owner
                 FROM events WHERE record_id = ?1 AND type IN (SELECT value FROM json_each(?2))
                 ORDER BY seq DESC LIMIT 1",
            )?
            .query_row(params![record_id, kinds], raw_event_row)
            .optional()?;
        Ok(raw.map(|(e, data)| with_data(e, data)))
    }

    /// The run a team already has for dispatch key `key` of an origin (Loops or the steward:
    /// each has keys of its own, `runs_dispatch_key`), and its status.
    pub fn dispatched(&self, team: &str, origin: RunOrigin, key: &str) -> Result<Option<(String, String)>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT id, status FROM runs
                 WHERE json_extract(snapshot, '$.team.id') = ?1 AND origin = ?2 AND dispatch_key = ?3",
                params![team, origin.as_str(), key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    /// The goal runs a Loop dispatched (in one status), newest first.
    pub fn dispatched_runs(&self, loop_id: &str, status: Option<RecordStatus>, limit: usize) -> Result<Vec<RecordRow>> {
        self.rows(
            &select_runs(
                "WHERE loop_id = ?1 AND (?2 IS NULL OR status = ?2) ORDER BY created_at DESC, id DESC LIMIT ?3",
            ),
            params![loop_id, status.map(|s| s.as_str()), limit as i64],
            run_row,
        )
    }

    /// How many runs a Loop dispatched, by status.
    pub fn dispatched_counts(&self, loop_id: &str) -> Result<Value> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT status, COUNT(*) FROM runs WHERE loop_id = ?1 GROUP BY status")?;
        let rows = stmt.query_map(params![loop_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut out = serde_json::Map::new();
        for row in rows {
            let (status, n) = row?;
            out.insert(status, n.into());
        }
        Ok(out.into())
    }

    /// A queued run starts: where it works and the snapshot it works with (team, worktree, base).
    pub fn start_run(&self, id: &str, workdir: &str, snapshot: &Value) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE runs SET workdir = ?2, snapshot = ?3 WHERE id = ?1",
            params![id, workdir, snapshot.to_string()],
        )?;
        Ok(())
    }

    /// Where run `id`'s lead last read the board (an event seq; 0 before it read any).
    // @project-doc docs/domains/20261031-goal_mode.md#board_push
    pub fn lead_read_to(&self, id: &str) -> Result<i64> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row("SELECT lead_read_to FROM runs WHERE id = ?1", [id], |r| r.get(0)).optional()?.unwrap_or(0))
    }

    /// Run `id`'s lead read the board up to event `seq`.
    pub fn set_lead_read_to(&self, id: &str, seq: i64) -> Result<()> {
        self.0.lock().unwrap().execute("UPDATE runs SET lead_read_to = ?2 WHERE id = ?1", params![id, seq])?;
        Ok(())
    }

    /// The dispatch queue: queued runs, the one waiting longest first.
    pub fn queued_runs(&self) -> Result<Vec<String>> {
        self.rows(
            "SELECT id FROM runs WHERE status = ?1 ORDER BY created_at, id",
            [RecordStatus::Queued.as_str()],
            |r| r.get(0),
        )
    }

    /// Goal runs working now (starting or running), the ones that take a slot of the queue.
    pub fn working_goal_runs(&self) -> Result<Vec<String>> {
        self.rows(&format!("SELECT id FROM runs WHERE status IN {}", sql_statuses(RecordStatus::is_active)), [], |r| {
            r.get(0)
        })
    }

    /// Run raw SQL, for tests that make a write fail (a trigger) to see what the service does then.
    #[cfg(test)]
    pub fn exec_for_test(&self, sql: &str) -> Result<()> {
        self.0.lock().unwrap().execute_batch(sql)?;
        Ok(())
    }

    /// Move run `id` to `status`, only from a status that may move there
    /// (`RecordStatus::can_transition_to`): whoever writes a run's status, the move is checked
    /// where it is stored. Refused, it fails and the run keeps its status; a run that is gone is
    /// left alone.
    // @project-doc docs/domains/20261031-run_lifecycle.md#run_statuses
    pub fn set_run_status(&self, id: &str, status: RecordStatus) -> Result<()> {
        let conn = self.0.lock().unwrap();
        let from = sql_statuses(|s| s.can_transition_to(status));
        let sql = format!("UPDATE runs SET status = ?2 WHERE id = ?1 AND status IN {from}");
        if conn.execute(&sql, params![id, status.as_str()])? == 0
            && let Some(now) =
                conn.query_row("SELECT status FROM runs WHERE id = ?1", [id], |r| r.get::<_, String>(0)).optional()?
        {
            anyhow::bail!("任务 {id} 的状态不能从 {now} 改为 {status}");
        }
        Ok(())
    }

    /// Set run `id`'s status whatever it was, for a test that starts from a given status.
    #[cfg(test)]
    pub fn force_run_status(&self, id: &str, status: RecordStatus) -> Result<()> {
        self.0.lock().unwrap().execute("UPDATE runs SET status = ?2 WHERE id = ?1", params![id, status.as_str()])?;
        Ok(())
    }

    /// Let go of the database, as a service that exits does: whatever this handle is still asked
    /// to read or write afterwards fails. Tests stop an `App` this way before another starts over
    /// the same home, which the real service's home lock allows only once the first has exited.
    #[cfg(test)]
    pub fn detach(&self) {
        *self.0.lock().unwrap() = Connection::open_in_memory().unwrap();
    }

    /// Append `e` to its run's log; the seq it was given comes back (see `insert_event_in`).
    pub fn insert_event(&self, e: &Event) -> Result<i64> {
        insert_event_in(&self.0.lock().unwrap(), e)
    }

    pub fn events(&self, record_id: &str, after: i64) -> Result<Vec<Event>> {
        self.read_events("seq > ?2", params![record_id, after])
    }

    /// A run's events up to and including `until`, oldest first: a replayed position reads no
    /// further than it.
    pub fn events_until(&self, record_id: &str, until: i64) -> Result<Vec<Event>> {
        self.read_events("seq <= ?2", params![record_id, until])
    }

    /// The events of type `kind` in a run after `after` (a sequence number), oldest first.
    pub fn events_of(&self, record_id: &str, kind: EventKind, after: i64) -> Result<Vec<Event>> {
        self.read_events("type = ?2 AND seq > ?3", params![record_id, kind.as_str(), after])
    }

    /// A run's events of the types `kinds`, oldest first: what a summary over many runs reads
    /// (`employee_stats`), without their conversations.
    pub fn events_of_kinds(&self, record_id: &str, kinds: &[EventKind]) -> Result<Vec<Event>> {
        let kinds = serde_json::to_string(&kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>())?;
        self.read_events("type IN (SELECT value FROM json_each(?2))", params![record_id, kinds])
    }

    /// Record `record_id`'s events of kinds `kinds` written at `since` (ms) or later, oldest first.
    pub fn events_of_kinds_since(&self, record_id: &str, kinds: &[EventKind], since: i64) -> Result<Vec<Event>> {
        let kinds = serde_json::to_string(&kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>())?;
        self.read_events("type IN (SELECT value FROM json_each(?2)) AND ts >= ?3", params![record_id, kinds, since])
    }

    /// Every run's and Solo's events of kinds `kinds` written at `since` (ms) or later, oldest
    /// first (`events_type_ts`).
    pub fn all_events_of_kinds_since(&self, kinds: &[EventKind], since: i64) -> Result<Vec<Event>> {
        let raw: Vec<(Event, Option<String>)> = {
            let conn = self.0.lock().unwrap();
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT record_id, seq, ts, type, actor, to_member, subtask, attempt, text, data, owner
                 FROM events WHERE type IN ({}) AND ts >= ?1 ORDER BY ts, record_id, seq",
                sql_kinds(kinds)
            ))?;
            let rows = stmt.query_map(params![since], raw_event_row)?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        Ok(raw.into_iter().map(|(e, data)| with_data(e, data)).collect())
    }

    /// Run `?1`'s events that also match `filter`, oldest first. The rows are read under the
    /// connection's lock and their JSON parsed after it is let go: a long run's log took the one
    /// connection for as long as it took to parse every event, and held every other query up.
    fn read_events(&self, filter: &str, params: impl rusqlite::Params) -> Result<Vec<Event>> {
        let raw: Vec<(Event, Option<String>)> = {
            let conn = self.0.lock().unwrap();
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT record_id, seq, ts, type, actor, to_member, subtask, attempt, text, data, owner
                 FROM events WHERE record_id = ?1 AND {filter} ORDER BY seq"
            ))?;
            let rows = stmt.query_map(params, raw_event_row)?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        Ok(raw.into_iter().map(|(e, data)| with_data(e, data)).collect())
    }

    /// The requests for the person (a question handed over, an approval, a form) in every run that
    /// nobody has answered or withdrawn since, oldest first: the cards the app shows from the log.
    pub fn open_requests(&self) -> Result<Vec<Event>> {
        use EventKind as K;
        let asked = sql_kinds(&[K::QuestionEscalated, K::ApprovalRequested, K::InputRequested]);
        let settled = sql_kinds(&K::SETTLES_REQUEST);
        self.rows(
            &format!(
                "SELECT record_id, seq, ts, type, actor, to_member, subtask, attempt, text, data, owner
             FROM events e WHERE type IN ({asked}) AND NOT EXISTS (
                 SELECT 1 FROM events s WHERE s.record_id = e.record_id AND s.seq > e.seq AND s.type IN ({settled})
                   AND json_extract(s.data, '$.key') = json_extract(e.data, '$.key'))
             ORDER BY record_id, seq"
            ),
            [],
            event_row,
        )
    }

    /// How request `key` of a run was settled: the kind of the event that answered or withdrew it;
    /// none while nobody has.
    pub fn request_settled(&self, record_id: &str, key: &str) -> Result<Option<EventKind>> {
        let settled = sql_kinds(&EventKind::SETTLES_REQUEST);
        let kind: Option<String> = self
            .0
            .lock()
            .unwrap()
            .query_row(
                &format!(
                    "SELECT type FROM events WHERE record_id = ?1 AND type IN ({settled})
                       AND json_extract(data, '$.key') = ?2 ORDER BY seq LIMIT 1"
                ),
                params![record_id, key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(kind.as_deref().and_then(EventKind::parse))
    }

    /// The latest event of type `kind` in a run, without reading the rest of its log.
    pub fn latest_event(&self, record_id: &str, kind: EventKind) -> Result<Option<Event>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT record_id, seq, ts, type, actor, to_member, subtask, attempt, text, data, owner
                 FROM events WHERE record_id = ?1 AND type = ?2 ORDER BY seq DESC LIMIT 1",
                params![record_id, kind.as_str()],
                event_row,
            )
            .optional()?)
    }

    /// The newest command list (a `session.commands` event's data) that a session on Agent
    /// `agent` offered, in any run: what a conversation's composer offers before
    /// its own session has said. The member that recorded it is found among its run's members.
    // @project-doc docs/architecture/20261213-macos_session_card.md#session_composer
    pub fn last_commands(&self, agent: &str) -> Result<Option<Value>> {
        let said = sql_kinds(&[EventKind::SessionCommands]);
        let data: Option<Option<String>> = self
            .0
            .lock()
            .unwrap()
            .query_row(
                &format!(
                    "SELECT e.data FROM events e
                     JOIN (SELECT id, snapshot FROM runs UNION ALL SELECT id, snapshot FROM solos) r ON r.id = e.record_id
                     WHERE e.type IN ({said}) AND EXISTS (
                         SELECT 1 FROM json_each(r.snapshot, '$.members') m
                          WHERE json_extract(m.value, '$.id') = e.actor
                            AND json_extract(m.value, '$.agent') = ?1)
                     ORDER BY e.ts DESC, e.seq DESC LIMIT 1"
                ),
                params![agent],
                |r| r.get(0),
            )
            .optional()?;
        Ok(data.flatten().and_then(|d| serde_json::from_str(&d).ok()))
    }

    /// The runs whose sessions were at work in `[from, to)` and their snapshots, oldest first, for a
    /// period's usage: those that reported usage and those that never did (their sessions
    /// count as not reported). `events_type_ts` keeps this from reading every event.
    pub fn runs_with_usage(&self, from: i64, to: i64) -> Result<Vec<(String, Value)>> {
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

    /// How often each library skill was read, by item id: the sessions that read it (one per run,
    /// agent, subtask and attempt, however many times it read it there), and when last.
    // @project-doc docs/domains/20261116-resource_library.md#skill_uses
    pub fn skill_uses(&self) -> Result<std::collections::HashMap<String, (u64, i64)>> {
        let conn = self.0.lock().unwrap();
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

    pub fn max_seq(&self, record_id: &str) -> Result<i64> {
        Ok(self.0.lock().unwrap().query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM events WHERE record_id = ?1",
            params![record_id],
            |r| r.get(0),
        )?)
    }

    /// The newest 50 records of one kind, for the employee statistics. Goals and chats are counted apart.
    pub fn records(&self, kind: RecordKind) -> Result<Vec<RecordRow>> {
        Ok(self
            .records_page(&RecordsPage { kind, team: None, statuses: None, loop_id: None, before: None, limit: 50 })?
            .0)
    }

    /// One page of runs, newest first: of one kind, of one team when given (`snapshot.team.id`),
    /// older than the cursor `before` (the last run of the previous page). Whether more follow is
    /// the second value. The order is total (creation time, then id), so paging never skips or
    /// repeats a run, however many were created in the same millisecond.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_list
    pub fn records_page(&self, page: &RecordsPage) -> Result<(Vec<RecordRow>, bool)> {
        let conn = self.0.lock().unwrap();
        let (time, id) = page.before.clone().unwrap_or((i64::MAX, String::new()));
        // A run's kind is always a goal (?1 named there only so both take the same parameters); a
        // Solo has no Loop that dispatched it.
        let (sql, row): (String, fn(&rusqlite::Row<'_>) -> rusqlite::Result<RecordRow>) = match page.kind {
            RecordKind::Goal => (
                select_runs(
                    "WHERE ?1 IS NOT NULL
                       AND (?2 IS NULL OR json_extract(snapshot, '$.team.id') = ?2)
                       AND (created_at < ?3 OR (created_at = ?3 AND ?4 != '' AND id < ?4))
                       AND (?6 IS NULL OR status IN (SELECT value FROM json_each(?6)))
                       AND (?7 IS NULL OR loop_id = ?7)
                     ORDER BY created_at DESC, id DESC LIMIT ?5",
                ),
                run_row,
            ),
            RecordKind::Solo(_) => (
                select_solos(
                    "WHERE kind = ?1
                       AND (?2 IS NULL OR json_extract(snapshot, '$.team.id') = ?2)
                       AND (created_at < ?3 OR (created_at = ?3 AND ?4 != '' AND id < ?4))
                       AND (?6 IS NULL OR status IN (SELECT value FROM json_each(?6)))
                       AND ?7 IS NULL
                     ORDER BY created_at DESC, id DESC LIMIT ?5",
                ),
                solo_row,
            ),
        };
        let mut stmt = conn.prepare(&sql)?;
        let statuses = page
            .statuses
            .as_ref()
            .map(|s| serde_json::to_string(&s.iter().map(|x| x.as_str()).collect::<Vec<_>>()).unwrap_or_default());
        let rows = stmt.query_map(
            params![page.kind.as_str(), page.team, time, id, page.limit as i64 + 1, statuses, page.loop_id],
            row,
        )?;
        let mut runs: Vec<RecordRow> = rows.collect::<rusqlite::Result<_>>()?;
        let more = runs.len() > page.limit;
        runs.truncate(page.limit);
        Ok((runs, more))
    }

    /// Every team goal runs were made in, from their snapshots, with how many runs each has and
    /// when the last began: so a team deleted since still leads to its runs.
    pub fn run_teams(&self) -> Result<Vec<Value>> {
        self.rows("SELECT json_extract(snapshot, '$.team.id') AS team_id, json_extract(snapshot, '$.team.name'),
                    json_extract(snapshot, '$.team.path'), COUNT(*), MAX(created_at)
             FROM runs WHERE team_id IS NOT NULL GROUP BY team_id ORDER BY MAX(created_at) DESC", [], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?, "name": r.get::<_, Option<String>>(1)?, "path": r.get::<_, Option<String>>(2)?,
                "runs": r.get::<_, i64>(3)?, "lastAt": r.get::<_, i64>(4)?,
            }))
        })
    }

    /// The runs and Solos still working (starting or running) in directory `workdir`, oldest first.
    pub fn active_in(&self, workdir: &str) -> Result<Vec<RecordRow>> {
        let active = format!("WHERE workdir = ?1 AND status IN {}", sql_statuses(RecordStatus::is_active));
        let mut rows: Vec<RecordRow> = self.rows(&select_runs(&active), params![workdir], run_row)?;
        let solos: Vec<RecordRow> = self.rows(&select_solos(&active), params![workdir], solo_row)?;
        rows.extend(solos);
        rows.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        Ok(rows)
    }

    /// The projects chats were started in (`ChatDir::Project`), the most recent first, at
    /// most `limit` of them.
    pub fn chat_projects(&self, limit: usize) -> Result<Vec<String>> {
        self.rows(
            "SELECT workdir FROM solos WHERE kind = ?2 AND json_extract(snapshot, '$.chat.dir') = ?3
             GROUP BY workdir ORDER BY MAX(created_at) DESC LIMIT ?1",
            params![limit as i64, SoloKind::Chat.as_str(), ChatDir::Project.as_str()],
            |r| r.get(0),
        )
    }

    /// The person's latest chat with Agent `agent` itself, not one the steward started.
    pub fn last_chat_with_agent(&self, agent: &str) -> Result<Option<RecordRow>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                &select_solos(
                    "WHERE kind = ?2 AND origin = ?3 AND json_extract(snapshot, '$.chat.with') = ?4
                       AND json_extract(snapshot, '$.members[0].agent') = ?1
                     ORDER BY created_at DESC, id DESC LIMIT 1",
                ),
                params![agent, SoloKind::Chat.as_str(), RunOrigin::User.as_str(), ChatWith::Agent.as_str()],
                solo_row,
            )
            .optional()?)
    }

    /// The Agent the person chatted with last, itself or as a digital employee, not in a chat
    /// the steward started; none before their first chat.
    pub fn last_chat_agent(&self) -> Result<Option<String>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT json_extract(snapshot, '$.members[0].agent') FROM solos
                 WHERE kind = ?1 AND origin = ?2 ORDER BY created_at DESC, id DESC LIMIT 1",
                params![SoloKind::Chat.as_str(), RunOrigin::User.as_str()],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }

    /// Goal runs that work in a worktree (`snapshot.worktree`).
    pub fn worktree_runs(&self) -> Result<Vec<RecordRow>> {
        self.rows(&select_runs("WHERE json_extract(snapshot, '$.worktree.repo') IS NOT NULL"), [], run_row)
    }

    /// One run or Solo by id, however old it is.
    pub fn record(&self, id: &str) -> Result<Option<RecordRow>> {
        let conn = self.0.lock().unwrap();
        match conn.query_row(&select_runs("WHERE id = ?1"), params![id], run_row).optional()? {
            Some(row) => Ok(Some(row)),
            None => Ok(conn.query_row(&select_solos("WHERE id = ?1"), params![id], solo_row).optional()?),
        }
    }

    /// The runs and Solos of ids `ids` there are, however old, in one read each.
    pub fn records_of(&self, ids: &[&str]) -> Result<Vec<RecordRow>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let ids = serde_json::to_string(ids)?;
        let where_ = "WHERE id IN (SELECT value FROM json_each(?1))";
        let mut out: Vec<RecordRow> = self.rows(&select_runs(where_), params![ids], run_row)?;
        out.extend(self.rows::<_, Vec<_>>(&select_solos(where_), params![ids], solo_row)?);
        Ok(out)
    }

    /// The agent sessions a run or a Solo opened: each attempt's, and the lead's or the Solo's
    /// (recorded when it starts thinking). Their transcripts in the agents' own folders go with
    /// the record.
    pub fn record_sessions(&self, record_id: &str) -> Result<std::collections::HashSet<String>> {
        let conn = self.0.lock().unwrap();
        let opened = sql_kinds(&[EventKind::AttemptStarted, EventKind::MemberStatus, EventKind::SessionPrompt]);
        let mut stmt = conn.prepare(&format!(
            "SELECT json_extract(data, '$.session') FROM events WHERE record_id = ?1
               AND type IN ({opened})
               AND json_extract(data, '$.session') IS NOT NULL"
        ))?;
        let found = stmt.query_map(params![record_id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(found)
    }

    /// Remove a run's or a Solo's facts and the indexes beside them. Its directories under Janus
    /// home are the caller's; the event log goes with the row it belongs to.
    pub fn delete_record(&self, id: &str, owner: LogOwner) -> Result<()> {
        let conn = self.0.lock().unwrap();
        let tx = conn.unchecked_transaction()?;
        for table in ["events", "commands"] {
            tx.execute(&format!("DELETE FROM {table} WHERE record_id = ?1"), params![id])?;
        }
        tx.execute("DELETE FROM inbox_marks WHERE run = ?1", params![id])?;
        match owner {
            LogOwner::Run => {
                for table in ["attempts", "outputs", "verifications"] {
                    tx.execute(&format!("DELETE FROM {table} WHERE run_id = ?1"), params![id])?;
                }
                tx.execute("DELETE FROM runs WHERE id = ?1", params![id])?
            }
            LogOwner::Solo => tx.execute("DELETE FROM solos WHERE id = ?1", params![id])?,
        };
        tx.commit()?;
        Ok(())
    }

    pub fn start_attempt(
        &self,
        run_id: &str,
        subtask: &str,
        n: i64,
        member: &str,
        agent: &str,
        now: i64,
    ) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT OR REPLACE INTO attempts (run_id, subtask, n, member, agent, status, started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![run_id, subtask, n, member, agent, AttemptStatus::Starting.as_str(), now],
        )?;
        Ok(())
    }

    pub fn update_attempt(
        &self,
        run_id: &str,
        subtask: &str,
        n: i64,
        status: AttemptStatus,
        update: AttemptUpdate<'_>,
    ) -> Result<()> {
        let AttemptUpdate { session, workdir, error, ended } = update;
        self.0.lock().unwrap().execute(
            "UPDATE attempts SET status = ?4,
               session = COALESCE(?5, session), workdir = COALESCE(?6, workdir),
               error = COALESCE(?7, error), ended_at = COALESCE(?8, ended_at)
             WHERE run_id = ?1 AND subtask = ?2 AND n = ?3",
            params![run_id, subtask, n, status.as_str(), session, workdir, error, ended],
        )?;
        Ok(())
    }

    /// Attempts left running by a previous process; recovery closes them instead of guessing.
    pub fn orphaned_attempts(&self) -> Result<Vec<(String, String, i64)>> {
        let open = [AttemptStatus::Starting, AttemptStatus::Running].map(|s| sql_status(s.as_str())).join(", ");
        self.rows(&format!("SELECT run_id, subtask, n FROM attempts WHERE status IN ({open})"), [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
    }

    pub fn unfinished_runs(&self) -> Result<Vec<String>> {
        self.rows(&format!("SELECT id FROM runs WHERE status IN {}", sql_statuses(RecordStatus::is_active)), [], |r| {
            r.get(0)
        })
    }

    pub fn insert_output(&self, a: &OutputRow<'_>) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO outputs (run_id, subtask, attempt, name, kind, path, sha256, bytes, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![a.run_id, a.subtask, a.attempt, a.name, a.kind, a.path, a.sha256, a.bytes, a.created_at],
        )?;
        Ok(())
    }

    pub fn insert_verification(&self, v: &VerificationRow<'_>) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT OR REPLACE INTO verifications (run_id, subtask, attempt, attempt_id, status, details, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![v.run_id, v.subtask, v.attempt, v.attempt_id, v.status, v.details.to_string(), v.created_at],
        )?;
        Ok(())
    }

    /// Claim a command id for a run before acting on it. Only the first claim of one id succeeds
    /// (`None`), so two requests carrying it cannot both act; a later claim gets the state the
    /// first one is in.
    pub fn claim_command(
        &self,
        record_id: &str,
        command_id: &str,
        request: &Value,
        now: i64,
    ) -> Result<Option<CommandState>> {
        let conn = self.0.lock().unwrap();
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

    /// Record that a claimed command's action took effect.
    pub fn finish_command(&self, record_id: &str, command_id: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE commands SET state = ?3 WHERE record_id = ?1 AND command_id = ?2",
            params![record_id, command_id, CommandState::Done.as_str()],
        )?;
        Ok(())
    }

    /// Give a claimed command id back after its action failed, so a retry can act.
    pub fn release_command(&self, record_id: &str, command_id: &str) -> Result<()> {
        self.0
            .lock()
            .unwrap()
            .execute("DELETE FROM commands WHERE record_id = ?1 AND command_id = ?2", params![record_id, command_id])?;
        Ok(())
    }

    /// Commands a previous process was still carrying out: whether they took effect is unknown.
    pub fn interrupt_commands(&self) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE commands SET state = ?1 WHERE state = ?2",
            params![CommandState::Interrupted.as_str(), CommandState::Running.as_str()],
        )?;
        Ok(())
    }

    /// A typed setting by id (`Setting`), or `None` when there is none.
    pub fn get<T: Setting>(&self, id: &str) -> Result<Option<T>> {
        self.get_config(T::KIND, id)?
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| anyhow::anyhow!("{} {id} 读不出来：{e}", T::KIND))
    }

    /// An app-wide setting (`AppSetting`): its row, or its default when none is set. A row that
    /// cannot be read is an error, not the default.
    pub fn app_setting<T: AppSetting>(&self) -> Result<T> {
        self.get_config(T::KIND, APP_SETTING)?
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| anyhow::anyhow!("{} 读不出来：{e}", T::KIND))
            .map(Option::unwrap_or_default)
    }

    /// An app-wide setting, for code that goes on without it: a row that cannot be read is
    /// logged and taken as the default.
    pub fn app_setting_or_default<T: AppSetting>(&self) -> T {
        crate::base::config::logged(self.app_setting(), &format!("reading the {} setting", T::KIND)).unwrap_or_default()
    }

    pub fn put_app_setting<T: AppSetting>(&self, setting: &T, now: i64) -> Result<()> {
        self.put_config(T::KIND, APP_SETTING, &serde_json::to_value(setting)?, now)
    }

    /// Every setting of a type, oldest first.
    pub fn list<T: Setting>(&self) -> Result<Vec<T>> {
        self.list_config(T::KIND)?.into_iter().map(|v| Ok(serde_json::from_value(v)?)).collect()
    }

    /// Store a typed setting under its own id.
    pub fn put<T: Setting>(&self, setting: &T, now: i64) -> Result<()> {
        self.put_config(T::KIND, setting.id(), &serde_json::to_value(setting)?, now)
    }

    /// Store a typed setting only if it is still there; whether it was comes back. An edit that
    /// raced a removal does not bring the setting back.
    pub fn replace<T: Setting>(&self, setting: &T, now: i64) -> Result<bool> {
        replace_in(&self.0.lock().unwrap(), setting, now)
    }

    pub fn put_config(&self, kind: ConfigKind, id: &str, data: &Value, now: i64) -> Result<()> {
        put_config_in(&self.0.lock().unwrap(), kind, id, data, now)
    }

    pub fn get_config(&self, kind: ConfigKind, id: &str) -> Result<Option<Value>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT data FROM configs WHERE kind = ?1 AND id = ?2")?;
        let mut rows = stmt.query(params![kind.as_str(), id])?;
        Ok(match rows.next()? {
            Some(row) => Some(serde_json::from_str(&row.get::<_, String>(0)?)?),
            None => None,
        })
    }

    pub fn list_config(&self, kind: ConfigKind) -> Result<Vec<Value>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT data FROM configs WHERE kind = ?1 ORDER BY rowid")?;
        let rows = stmt.query_map(params![kind.as_str()], |r| r.get::<_, String>(0))?;
        rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
    }

    pub fn delete_config(&self, kind: ConfigKind, id: &str) -> Result<()> {
        self.0
            .lock()
            .unwrap()
            .execute("DELETE FROM configs WHERE kind = ?1 AND id = ?2", params![kind.as_str(), id])?;
        Ok(())
    }
}

/// `Db::put_config` on a connection or transaction already held.
pub(crate) fn put_config_in(conn: &Connection, kind: ConfigKind, id: &str, data: &Value, now: i64) -> Result<()> {
    // Every write in tests must have the shape the current migrations leave behind.
    #[cfg(test)]
    {
        let problems = crate::app::data_shape::check(kind, data);
        assert!(problems.is_empty(), "{kind} {id} 的字段不符合登记的数据结构：{problems:?}");
    }
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (kind, id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
        params![kind.as_str(), id, data.to_string(), now],
    )?;
    Ok(())
}

/// `Db::replace` on a connection or transaction already held.
pub(crate) fn replace_in<T: Setting>(conn: &Connection, setting: &T, now: i64) -> Result<bool> {
    let data = serde_json::to_value(setting)?;
    #[cfg(test)]
    {
        let problems = crate::app::data_shape::check(T::KIND, &data);
        assert!(problems.is_empty(), "{} {} 的字段不符合登记的数据结构：{problems:?}", T::KIND, setting.id());
    }
    let n = conn.execute(
        "UPDATE configs SET data = ?3, updated_at = ?4 WHERE kind = ?1 AND id = ?2",
        params![T::KIND.as_str(), setting.id(), data.to_string(), now],
    )?;
    Ok(n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let home = crate::base::scratch::dir(&format!("db-{name}"));
        (Db::open_for_test(&crate::base::layout::Layout::new(&home)), home)
    }

    /// Paging walks every run once, newest first, also through runs created in the same
    /// millisecond, and keeps to one kind and one team when asked.
    #[test]
    fn pages_list_every_run_once() {
        let (db, path) = temp_db("pages");
        for i in 0..130 {
            let team = if i % 2 == 0 { "w1" } else { "w2" };
            // Three runs share each millisecond.
            db.insert_record(
                &format!("r{i:03}"),
                RecordKind::Goal,
                "g",
                "/tmp",
                &json!({ "team": { "id": team } }),
                i / 3,
            )
            .unwrap();
        }
        db.insert_record("c1", RecordKind::Solo(SoloKind::Chat), "", "/tmp", &json!({}), 5).unwrap();
        let walk = |team: Option<&str>, limit: usize| {
            let (mut seen, mut before) = (vec![], None);
            loop {
                let page = RecordsPage {
                    kind: RecordKind::Goal,
                    team: team.map(str::to_owned),
                    statuses: None,
                    loop_id: None,
                    before,
                    limit,
                };
                let (runs, more) = db.records_page(&page).unwrap();
                seen.extend(runs.iter().map(|r| r.id.clone()));
                let last = runs.last().unwrap();
                before = Some((last.created_at, last.id.clone()));
                if !more {
                    return seen;
                }
            }
        };
        let all = walk(None, 50);
        assert_eq!(all.len(), 130, "every goal, no chat");
        assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), 130, "none twice");
        assert_eq!(all[0], "r129", "newest first");
        assert_eq!(walk(None, 7), all, "the page size does not change the order");
        let w1 = walk(Some("w1"), 20);
        assert_eq!(w1.len(), 65);
        assert!(w1.iter().all(|id| id[1..].parse::<u32>().unwrap() % 2 == 0), "only the team's runs");
        // However many newer runs there are, one that waits on the person is still listed.
        db.set_run_status("r000", RecordStatus::Interrupted).unwrap();
        let waiting = RecordsPage {
            kind: RecordKind::Goal,
            team: None,
            statuses: Some(vec![RecordStatus::Interrupted, RecordStatus::Delivered]),
            loop_id: None,
            before: None,
            limit: 50,
        };
        let (runs, _) = db.records_page(&waiting).unwrap();
        assert_eq!(runs.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["r000"]);
        let _ = std::fs::remove_dir_all(path);
    }

    /// A one-row setting is its default until set, under the one id every such setting has; a
    /// row that cannot be read is an error, which code that goes on without it logs.
    #[test]
    fn an_app_setting_is_its_default_until_set_and_a_broken_one_is_an_error() {
        #[derive(Serialize, serde::Deserialize, Default, Debug, PartialEq)]
        struct Sample {
            enabled: bool,
        }
        impl AppSetting for Sample {
            const KIND: ConfigKind = ConfigKind::CodeMode;
        }
        let (db, path) = temp_db("app-settings");
        assert_eq!(db.app_setting::<Sample>().unwrap(), Sample::default());
        db.put_app_setting(&Sample { enabled: true }, 1).unwrap();
        assert_eq!(db.app_setting::<Sample>().unwrap(), Sample { enabled: true });
        assert_eq!(db.get_config(ConfigKind::CodeMode, "app").unwrap(), Some(json!({ "enabled": true })));
        db.put_config(ConfigKind::CodeMode, "app", &json!({ "enabled": "yes" }), 2).unwrap();
        assert!(db.app_setting::<Sample>().is_err());
        assert_eq!(db.app_setting_or_default::<Sample>(), Sample::default());
        let _ = std::fs::remove_dir_all(path);
    }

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

    /// The app's list stops at the newest 50 runs; a run by id is found however old it is.
    #[test]
    fn a_run_past_the_newest_fifty_is_still_found() {
        let (db, path) = temp_db("run-lookup");
        for i in 0..60 {
            db.insert_record(&format!("r{i}"), RecordKind::Goal, "test", "/tmp", &json!({}), i).unwrap();
        }
        assert_eq!(db.records(RecordKind::Goal).unwrap().len(), 50);
        assert!(!db.records(RecordKind::Goal).unwrap().iter().any(|r| r.id == "r0"), "the oldest is not on the list");
        assert_eq!(serde_json::to_value(db.record("r0").unwrap().unwrap()).unwrap()["createdAt"], 0);
        assert!(db.record("nope").unwrap().is_none());
        let _ = std::fs::remove_dir_all(path);
    }

    /// A run's log read up to a position, or only some kinds of it, is the whole log cut the same
    /// way, data included.
    #[test]
    fn a_log_is_read_up_to_a_position_or_by_kind() {
        let (db, path) = temp_db("event-reads");
        db.insert_record("r1", RecordKind::Goal, "test", "/tmp", &json!({}), 1).unwrap();
        db.insert_record("r2", RecordKind::Goal, "test", "/tmp", &json!({}), 1).unwrap();
        let kinds = ["run.created", "member.thought", "subtask.assigned", "member.thought", "subtask.succeeded"];
        for (i, kind) in kinds.iter().enumerate() {
            for run in ["r1", "r2"] {
                let e = Event {
                    owner: crate::engine::record::LogOwner::Run,
                    record_id: run.into(),
                    seq: 0,
                    ts: i as i64,
                    kind: (*kind).into(),
                    actor: "lead".into(),
                    to: None,
                    subtask: Some("T1".into()),
                    attempt: None,
                    text: String::new(),
                    data: Some(json!({ "n": i })),
                };
                db.insert_event(&e).unwrap();
            }
        }
        let all = db.events("r1", 0).unwrap();
        let seqs = |es: &[Event]| es.iter().map(|e| (e.seq, e.data.clone())).collect::<Vec<_>>();
        assert_eq!(all.len(), 5);
        assert_eq!(seqs(&db.events_until("r1", 3).unwrap()), seqs(&all[..3]));
        let picked = db.events_of_kinds("r1", &[EventKind::SubtaskAssigned, EventKind::SubtaskSucceeded]).unwrap();
        assert_eq!(seqs(&picked), seqs(&[all[2].clone(), all[4].clone()]));
        assert_eq!(seqs(&db.events_of("r1", EventKind::MemberThought, 2).unwrap()), seqs(&all[3..4]));
        let _ = std::fs::remove_dir_all(path);
    }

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

    #[test]
    fn deleting_a_run_removes_its_rows_and_leaves_other_runs_whole() {
        let (db, path) = temp_db("delete-run");
        for (id, created) in [("r1", 1), ("r2", 2)] {
            db.insert_record(id, RecordKind::Goal, "g", "/tmp", &json!({}), created).unwrap();
            db.insert_event(&Event {
                owner: crate::engine::record::LogOwner::Run,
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
