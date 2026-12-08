//! SQLite fact store. Events are the source of truth; `runs`, `attempts` and `artifacts`
//! are indexes kept alongside them so the scheduler and UI can query without replaying.

use crate::events::EventKind;
use crate::status::{AttemptStatus, CommandState, RunKind, RunOrigin, RunStatus};
use crate::wire::wire_enum;
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;

mod inbox_marks;
mod memories;
mod notices;
mod steward;
mod steward_log;
mod teams;
mod tidy;
mod weixin;
mod wiki;
pub use inbox_marks::InboxMark;
pub use memories::{ChangeBy, Memory, MemoryChange, MemoryKind, MemoryRevision, MemoryWrite, NoteRef};
pub use notices::NoticeCursor;
pub use steward::{Item, Looked, Message, MessageKind, Picture, Skipped, Via};
pub use steward_log::{
    AnsweredLog, BriefLog, CollectedLog, DelegatedFrom, DelegatedLog, DraftedLog, FollowUpChangedLog,
    FollowUpClosedLog, FollowUpLog, FollowUpWas, LogData, LogEntry, LogKind, OrganizedLog, RelayedLog, ReviewedLog,
    SourceCount, StoppedLog, SuggestedLog, TidiedLog, TidyDone, TidyLookedLog, WikiLog,
};
pub use teams::{Delegation, DelegationState, TeamNote, TeamNoteKind};
pub use tidy::{PlanState, TidyChange, TidyOp, TidyPlan};
pub use weixin::{Lapse, OutboxKind, WeixinDelivery, WeixinIn, WeixinLink};
pub use wiki::{Citation, FollowUp, Suggestion, SuggestionAction, SuggestionState};

#[derive(Serialize, Clone, Debug)]
pub struct Event {
    pub run_id: String,
    pub seq: i64,
    pub ts: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub actor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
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

    /// Part of the lead's own session: the lead's step, or what reached it, outside any task.
    pub fn in_lead_session(&self) -> bool {
        self.task.is_none() && (self.actor == "lead" || self.to.as_deref() == Some("lead"))
    }
}

/// A setting stored as one row of `configs`: its kind and its id.
pub trait Setting: Serialize + serde::de::DeserializeOwned {
    const KIND: ConfigKind;
    fn id(&self) -> &str;
}

wire_enum! {
    /// What a row of `configs` is (`configs.kind`): the setup objects, the library's items and
    /// sources, workspace Loops, the hidden paths of the person's home, and Janus's own marks.
    pub enum ConfigKind {
        Connection = "connection",
        Role = "role",
        Workspace = "workspace",
        Loop = "loop",
        LibraryItem = "library_item",
        LibrarySource = "library_source",
        HostEnv = "host_env",
        /// The language the app is used in (`lang`), one row; none means Chinese.
        Language = "language",
        /// The MCP router's settings (`code`: whether it gives `run_code`), one row; none means
        /// code mode on.
        McpRouter = "mcp_router",
        /// The library's settings (`autoUpdate`: whether a source with news is fetched on its own),
        /// one row; none means auto-update on.
        LibrarySettings = "library_settings",
        /// Whether phones on the local network may reach Janus (`enabled`), one row; none means
        /// off.
        LanAccess = "lan_access",
        /// The time zone Janus keeps time in (`zone`), one row; none follows the system.
        TimeZone = "time_zone",
        /// The steward's settings (`steward::Settings`), one row.
        Steward = "steward",
        /// A source of the steward (`steward::Source`).
        StewardSource = "steward_source",
        /// Janus's own marks, such as `seeded` once the default roles were written.
        Meta = "meta",
    }
}

pub struct Db(Mutex<Connection>);

/// What changed about an attempt besides its status: whichever of these are known now.
#[derive(Default)]
pub struct AttemptUpdate<'a> {
    pub session: Option<&'a str>,
    pub workspace: Option<&'a str>,
    pub error: Option<&'a str>,
    pub ended: Option<i64>,
}

/// One row of `artifacts`.
pub struct ArtifactRow<'a> {
    pub run_id: &'a str,
    pub task: &'a str,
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
    pub task: &'a str,
    pub attempt: i64,
    pub attempt_id: &'a str,
    pub status: &'a str,
    pub details: &'a Value,
    pub created_at: i64,
}

/// Which runs a list asks for (`Db::runs_page`).
pub struct RunsPage {
    pub kind: RunKind,
    pub workspace: Option<String>,
    /// Only runs in one of these states; `None` for any.
    pub statuses: Option<Vec<RunStatus>>,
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
        "INSERT INTO events (run_id, seq, ts, type, actor, to_agent, task, attempt, text, data)
         VALUES (?1, (SELECT COALESCE(MAX(seq), 0) + 1 FROM events WHERE run_id = ?1), ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         RETURNING seq",
        params![
            e.run_id,
            e.ts,
            e.kind,
            e.actor,
            e.to,
            e.task,
            e.attempt,
            e.text,
            e.data.as_ref().map(Value::to_string)
        ],
        |r| r.get(0),
    )?)
}

/// A query over `runs` that reads whole rows (`run_row`): `rest` follows `FROM runs`. A queued
/// run's place in the dispatch queue is counted in the same statement, so it is of the same moment
/// as its status.
// @project-doc docs/domains/20261031-run_lifecycle.md#dispatch_queue
macro_rules! select_runs {
    ($rest:literal) => {
        concat!(
            "SELECT id, goal, cwd, config, status, created_at, kind, origin, loop_id, dispatch_key, source_url,
                    CASE WHEN status = 'queued' THEN (
                      SELECT COUNT(*) FROM runs q WHERE q.status = 'queued'
                        AND (q.created_at < runs.created_at OR (q.created_at = runs.created_at AND q.id <= runs.id))
                    ) END
             FROM runs ",
            $rest
        )
    };
}

/// A `runs` row as the API and the orchestrator read it.
fn run_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RunRow> {
    fn wire<T>(r: &rusqlite::Row<'_>, i: usize, parse: fn(&str) -> Option<T>) -> rusqlite::Result<T> {
        let s = r.get::<_, String>(i)?;
        parse(&s).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, format!("不认识的值 {s}").into())
        })
    }
    Ok(RunRow {
        id: r.get(0)?,
        goal: r.get(1)?,
        cwd: r.get(2)?,
        config: serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or(Value::Null),
        status: wire(r, 4, RunStatus::parse)?,
        created_at: r.get(5)?,
        kind: wire(r, 6, RunKind::parse)?,
        origin: wire(r, 7, RunOrigin::parse)?,
        loop_id: r.get(8)?,
        dispatch_key: r.get(9)?,
        source_url: r.get(10)?,
        queue_position: r.get(11)?,
    })
}

/// A `runs` row, as the API sends it.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RunRow {
    pub id: String,
    /// The goal; a chat's first message.
    pub goal: String,
    pub cwd: String,
    /// The snapshot the run started with (`runs.config`): its team, the workspace, its worktree.
    pub config: Value,
    pub status: RunStatus,
    pub created_at: i64,
    pub kind: RunKind,
    pub origin: RunOrigin,
    /// The Loop that dispatched it (`origin` `loop`). A Loop's own session is found from the Loop
    /// (`LoopDef.run`), not from here.
    pub loop_id: Option<String>,
    pub dispatch_key: Option<String>,
    pub source_url: Option<String>,
    /// Its place in the dispatch queue, while it waits there.
    pub queue_position: Option<i64>,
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
        run_id: r.get(0)?,
        seq: r.get(1)?,
        ts: r.get(2)?,
        kind: r.get(3)?,
        actor: r.get(4)?,
        to: r.get(5)?,
        task: r.get(6)?,
        attempt: r.get(7)?,
        text: r.get(8)?,
        data: None,
    };
    Ok((e, r.get(9)?))
}

fn with_data(mut e: Event, data: Option<String>) -> Event {
    e.data = data.and_then(|s| serde_json::from_str(&s).ok());
    e
}

/// Who a goal run is for, as `runs` records it: the person's own, or a Loop's dispatch.
pub struct OriginRow<'a> {
    pub origin: crate::status::RunOrigin,
    pub loop_id: Option<&'a str>,
    pub key: Option<&'a str>,
    pub source: Option<&'a str>,
}

impl Db {
    /// Opens the database and brings it up to this build's data version (see `migrations`), saying
    /// what the upgrade did.
    // @project-doc docs/architecture/20261031-data_model.md#migrations
    pub fn open(layout: &crate::layout::Layout) -> Result<(Db, crate::migrations::Report)> {
        let path = layout.db();
        std::fs::create_dir_all(path.parent().context("data")?)?;
        let mut conn = Connection::open(&path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        let report = crate::migrations::upgrade(&mut conn, Some(layout))?;
        Ok((Db(Mutex::new(conn)), report))
    }

    /// The data version of this database (`PRAGMA user_version`).
    pub fn data_version(&self) -> Result<u32> {
        Ok(self.0.lock().unwrap().pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    pub fn insert_run(&self, id: &str, kind: RunKind, goal: &str, cwd: &str, config: &Value, now: i64) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 'planning', ?6)",
            params![id, kind.as_str(), goal, cwd, config.to_string(), now],
        )?;
        Ok(())
    }

    /// A goal run that waits in the dispatch queue, with its first event (`run.queued`, seq 1) in
    /// the same transaction: nothing can take it off the queue before its log begins. `cwd` is its
    /// workspace's directory until it starts. A Loop's key is unique in its workspace
    /// (`runs_dispatch_key`).
    // @project-doc docs/domains/20261031-run_lifecycle.md#dispatch_queue
    pub fn insert_queued_run(
        &self,
        goal: &str,
        cwd: &str,
        config: &Value,
        origin: &OriginRow<'_>,
        first: &Event,
    ) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at, origin, loop_id, dispatch_key, source_url)
             VALUES (?1, 'goal', ?2, ?3, ?4, 'queued', ?5, ?6, ?7, ?8, ?9)",
            params![
                first.run_id,
                goal,
                cwd,
                config.to_string(),
                first.ts,
                origin.origin.as_str(),
                origin.loop_id,
                origin.key,
                origin.source
            ],
        )?;
        insert_event_in(&tx, first)?;
        tx.commit()?;
        Ok(())
    }

    /// Take run `id` off the dispatch queue into `to`, with `event` (numbered as the next in the
    /// run's log) in the same transaction. `None` when it was no longer queued: someone else
    /// started, cancelled or deleted it first. The event as stored comes back.
    pub fn leave_queue(&self, id: &str, to: RunStatus, event: Event) -> Result<Option<Event>> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let left =
            tx.execute("UPDATE runs SET status = ?2 WHERE id = ?1 AND status = 'queued'", params![id, to.as_str()])?;
        if left == 0 {
            return Ok(None);
        }
        let seq = insert_event_in(&tx, &event)?;
        tx.commit()?;
        Ok(Some(Event { seq, ..event }))
    }

    /// The run a workspace already has for a Loop's dispatch key, and its status.
    pub fn dispatched(&self, workspace: &str, key: &str) -> Result<Option<(String, String)>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT id, status FROM runs WHERE json_extract(config, '$.workspace.id') = ?1 AND dispatch_key = ?2",
                params![workspace, key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    /// The goal runs a Loop dispatched (in one status), newest first.
    pub fn dispatched_runs(&self, loop_id: &str, status: Option<RunStatus>, limit: usize) -> Result<Vec<RunRow>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(select_runs!(
            "WHERE loop_id = ?1 AND (?2 IS NULL OR status = ?2) ORDER BY created_at DESC, id DESC LIMIT ?3"
        ))?;
        let rows = stmt.query_map(params![loop_id, status.map(|s| s.as_str()), limit as i64], run_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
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
    pub fn start_run(&self, id: &str, cwd: &str, config: &Value) -> Result<()> {
        self.0
            .lock()
            .unwrap()
            .execute("UPDATE runs SET cwd = ?2, config = ?3 WHERE id = ?1", params![id, cwd, config.to_string()])?;
        Ok(())
    }

    /// The dispatch queue: queued runs, the one waiting longest first.
    pub fn queued_runs(&self) -> Result<Vec<String>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id FROM runs WHERE status = 'queued' ORDER BY created_at, id")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Goal runs working now (planning or running), the ones that take a slot of the queue.
    pub fn working_goal_runs(&self) -> Result<Vec<String>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id FROM runs WHERE kind = 'goal' AND status IN ('planning', 'running')")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A chat's title, from its first message.
    /// A run's directory changed (a Loop's session follows its workspace).
    pub fn set_run_cwd(&self, id: &str, cwd: &str) -> Result<()> {
        self.0.lock().unwrap().execute("UPDATE runs SET cwd = ?2 WHERE id = ?1", params![id, cwd])?;
        Ok(())
    }

    pub fn set_run_goal(&self, id: &str, goal: &str) -> Result<()> {
        self.0.lock().unwrap().execute("UPDATE runs SET goal = ?2 WHERE id = ?1", params![id, goal])?;
        Ok(())
    }

    /// Run raw SQL, for tests that make a write fail (a trigger) to see what the service does then.
    #[cfg(test)]
    pub fn exec_for_test(&self, sql: &str) -> Result<()> {
        self.0.lock().unwrap().execute_batch(sql)?;
        Ok(())
    }

    pub fn set_run_status(&self, id: &str, status: RunStatus) -> Result<()> {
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

    pub fn events(&self, run_id: &str, after: i64) -> Result<Vec<Event>> {
        self.read_events("seq > ?2", params![run_id, after])
    }

    /// A run's events up to and including `until`, oldest first: a replayed position reads no
    /// further than it.
    pub fn events_until(&self, run_id: &str, until: i64) -> Result<Vec<Event>> {
        self.read_events("seq <= ?2", params![run_id, until])
    }

    /// The events of type `kind` in a run after `after` (a sequence number), oldest first.
    pub fn events_of(&self, run_id: &str, kind: EventKind, after: i64) -> Result<Vec<Event>> {
        self.read_events("type = ?2 AND seq > ?3", params![run_id, kind.as_str(), after])
    }

    /// A run's events of the types `kinds`, oldest first: what a summary over many runs reads
    /// (`role_stats`), without their conversations.
    pub fn events_of_kinds(&self, run_id: &str, kinds: &[EventKind]) -> Result<Vec<Event>> {
        let kinds = serde_json::to_string(&kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>())?;
        self.read_events("type IN (SELECT value FROM json_each(?2))", params![run_id, kinds])
    }

    /// Run `?1`'s events that also match `filter`, oldest first. The rows are read under the
    /// connection's lock and their JSON parsed after it is let go: a long run's log took the one
    /// connection for as long as it took to parse every event, and held every other query up.
    fn read_events(&self, filter: &str, params: impl rusqlite::Params) -> Result<Vec<Event>> {
        let raw: Vec<(Event, Option<String>)> = {
            let conn = self.0.lock().unwrap();
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT run_id, seq, ts, type, actor, to_agent, task, attempt, text, data
                 FROM events WHERE run_id = ?1 AND {filter} ORDER BY seq"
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
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT run_id, seq, ts, type, actor, to_agent, task, attempt, text, data
             FROM events e WHERE type IN ({asked}) AND NOT EXISTS (
                 SELECT 1 FROM events s WHERE s.run_id = e.run_id AND s.seq > e.seq AND s.type IN ({settled})
                   AND json_extract(s.data, '$.key') = json_extract(e.data, '$.key'))
             ORDER BY run_id, seq"
        ))?;
        let rows = stmt.query_map([], event_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How request `key` of a run was settled: the kind of the event that answered or withdrew it;
    /// none while nobody has.
    pub fn request_settled(&self, run_id: &str, key: &str) -> Result<Option<EventKind>> {
        let settled = sql_kinds(&EventKind::SETTLES_REQUEST);
        let kind: Option<String> = self
            .0
            .lock()
            .unwrap()
            .query_row(
                &format!(
                    "SELECT type FROM events WHERE run_id = ?1 AND type IN ({settled})
                       AND json_extract(data, '$.key') = ?2 ORDER BY seq LIMIT 1"
                ),
                params![run_id, key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(kind.as_deref().and_then(EventKind::parse))
    }

    /// The latest event of type `kind` in a run, without reading the rest of its log.
    pub fn latest_event(&self, run_id: &str, kind: EventKind) -> Result<Option<Event>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT run_id, seq, ts, type, actor, to_agent, task, attempt, text, data
                 FROM events WHERE run_id = ?1 AND type = ?2 ORDER BY seq DESC LIMIT 1",
                params![run_id, kind.as_str()],
                event_row,
            )
            .optional()?)
    }

    /// The newest command list (a `session.commands` event's data) that a session on Agent
    /// connection `connection` offered, in any run: what a conversation's composer offers before
    /// its own session has said. The member that recorded it is found in its run's team.
    // @project-doc docs/architecture/20261206-macos_run_page.md#session_view
    pub fn last_commands(&self, connection: &str) -> Result<Option<Value>> {
        let said = sql_kinds(&[EventKind::SessionCommands]);
        let data: Option<Option<String>> = self
            .0
            .lock()
            .unwrap()
            .query_row(
                &format!(
                    "SELECT e.data FROM events e JOIN runs r ON r.id = e.run_id
                     WHERE e.type IN ({said}) AND EXISTS (
                         SELECT 1 FROM json_each(r.config, '$.team') m
                          WHERE json_extract(m.value, '$.id') = e.actor
                            AND json_extract(m.value, '$.connection') = ?1)
                     ORDER BY e.ts DESC, e.seq DESC LIMIT 1"
                ),
                params![connection],
                |r| r.get(0),
            )
            .optional()?;
        Ok(data.flatten().and_then(|d| serde_json::from_str(&d).ok()))
    }

    /// The runs whose sessions were at work in `[from, to)` and their configs, oldest first, for a
    /// bill over a period: those that reported usage and those that never did (their sessions
    /// count as not reported). `events_type_ts` keeps this from reading every event.
    pub fn runs_with_usage(&self, from: i64, to: i64) -> Result<Vec<(String, Value)>> {
        use EventKind as K;
        let at_work = sql_kinds(&[K::SessionUsage, K::SessionPrompt, K::AgentMessage]);
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT id, config FROM runs WHERE id IN
               (SELECT DISTINCT run_id FROM events
                 WHERE type IN ({at_work}) AND ts >= ?1 AND ts < ?2)
             ORDER BY created_at"
        ))?;
        let rows = stmt.query_map(params![from, to], |r| {
            Ok((r.get::<_, String>(0)?, serde_json::from_str::<Value>(&r.get::<_, String>(1)?).unwrap_or(Value::Null)))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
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
               GROUP BY item, run_id, actor, task, attempt
             ) WHERE item IS NOT NULL GROUP BY item"
        ))?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)? as u64, r.get(2)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn max_seq(&self, run_id: &str) -> Result<i64> {
        Ok(self.0.lock().unwrap().query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM events WHERE run_id = ?1",
            params![run_id],
            |r| r.get(0),
        )?)
    }

    /// The newest 50 runs of one kind, for the role statistics. Goals and chats are counted apart.
    pub fn runs(&self, kind: RunKind) -> Result<Vec<RunRow>> {
        Ok(self
            .runs_page(&RunsPage { kind, workspace: None, statuses: None, loop_id: None, before: None, limit: 50 })?
            .0)
    }

    /// One page of runs, newest first: of one kind, of one workspace when given (`config.workspace.id`),
    /// older than the cursor `before` (the last run of the previous page). Whether more follow is
    /// the second value. The order is total (creation time, then id), so paging never skips or
    /// repeats a run, however many were created in the same millisecond.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_list
    pub fn runs_page(&self, page: &RunsPage) -> Result<(Vec<RunRow>, bool)> {
        let conn = self.0.lock().unwrap();
        let (time, id) = page.before.clone().unwrap_or((i64::MAX, String::new()));
        let mut stmt = conn.prepare(select_runs!(
            "WHERE kind = ?1
               AND (?2 IS NULL OR json_extract(config, '$.workspace.id') = ?2)
               AND (created_at < ?3 OR (created_at = ?3 AND ?4 != '' AND id < ?4))
               AND (?6 IS NULL OR status IN (SELECT value FROM json_each(?6)))
               AND (?7 IS NULL OR loop_id = ?7)
             ORDER BY created_at DESC, id DESC LIMIT ?5"
        ))?;
        let statuses = page
            .statuses
            .as_ref()
            .map(|s| serde_json::to_string(&s.iter().map(|x| x.as_str()).collect::<Vec<_>>()).unwrap_or_default());
        let rows = stmt.query_map(
            params![page.kind.as_str(), page.workspace, time, id, page.limit as i64 + 1, statuses, page.loop_id],
            run_row,
        )?;
        let mut runs: Vec<RunRow> = rows.collect::<rusqlite::Result<_>>()?;
        let more = runs.len() > page.limit;
        runs.truncate(page.limit);
        Ok((runs, more))
    }

    /// Every workspace goal runs were made in, from their snapshots, with how many runs each has and
    /// when the last began: so a workspace deleted since still leads to its runs.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_list
    pub fn run_workspaces(&self) -> Result<Vec<Value>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT json_extract(config, '$.workspace.id') AS ws, json_extract(config, '$.workspace.name'),
                    json_extract(config, '$.workspace.path'), COUNT(*), MAX(created_at)
             FROM runs WHERE kind = 'goal' AND ws IS NOT NULL GROUP BY ws ORDER BY MAX(created_at) DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?, "name": r.get::<_, Option<String>>(1)?, "path": r.get::<_, Option<String>>(2)?,
                "runs": r.get::<_, i64>(3)?, "lastAt": r.get::<_, i64>(4)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The runs still working (planning or running) in directory `cwd`.
    pub fn active_runs_in(&self, cwd: &str) -> Result<Vec<RunRow>> {
        let conn = self.0.lock().unwrap();
        let mut stmt =
            conn.prepare(select_runs!("WHERE cwd = ?1 AND status IN ('planning', 'running') ORDER BY created_at"))?;
        let rows = stmt.query_map(params![cwd], run_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The project folders chats were started in (`ChatDir::Project`), the most recent first, at
    /// most `limit` of them.
    pub fn chat_folders(&self, limit: usize) -> Result<Vec<String>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT cwd FROM runs WHERE kind = 'chat' AND json_extract(config, '$.chat.dir') = 'project'
             GROUP BY cwd ORDER BY MAX(created_at) DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Runs that work in a worktree (`config.worktree`).
    pub fn worktree_runs(&self) -> Result<Vec<RunRow>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(select_runs!("WHERE json_extract(config, '$.worktree.repo') IS NOT NULL"))?;
        let rows = stmt.query_map([], run_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One run by id, however old it is.
    pub fn run(&self, id: &str) -> Result<Option<RunRow>> {
        Ok(self.0.lock().unwrap().query_row(select_runs!("WHERE id = ?1"), params![id], run_row).optional()?)
    }

    /// The agent sessions a run opened: each attempt's, and the lead's or the chat's (recorded
    /// when it starts thinking). Their transcripts in the agents' own folders go with the run.
    pub fn run_sessions(&self, run_id: &str) -> Result<std::collections::HashSet<String>> {
        let conn = self.0.lock().unwrap();
        let opened = sql_kinds(&[EventKind::AttemptStarted, EventKind::AgentStatus, EventKind::SessionPrompt]);
        let mut stmt = conn.prepare(&format!(
            "SELECT json_extract(data, '$.session') FROM events WHERE run_id = ?1
               AND type IN ({opened})
               AND json_extract(data, '$.session') IS NOT NULL"
        ))?;
        let found = stmt.query_map(params![run_id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(found)
    }

    /// Remove a run's facts and the indexes beside them. The run's directories under Janus home
    /// are the caller's; the event log goes with the row it belongs to.
    pub fn delete_run(&self, run_id: &str) -> Result<()> {
        let conn = self.0.lock().unwrap();
        let tx = conn.unchecked_transaction()?;
        for table in ["events", "attempts", "artifacts", "verifications", "commands"] {
            tx.execute(&format!("DELETE FROM {table} WHERE run_id = ?1"), params![run_id])?;
        }
        tx.execute("DELETE FROM runs WHERE id = ?1", params![run_id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn start_attempt(&self, run_id: &str, task: &str, n: i64, agent: &str, runtime: &str, now: i64) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT OR REPLACE INTO attempts (run_id, task, n, agent, runtime, status, started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![run_id, task, n, agent, runtime, AttemptStatus::Starting.as_str(), now],
        )?;
        Ok(())
    }

    pub fn update_attempt(
        &self,
        run_id: &str,
        task: &str,
        n: i64,
        status: AttemptStatus,
        update: AttemptUpdate<'_>,
    ) -> Result<()> {
        let AttemptUpdate { session, workspace, error, ended } = update;
        self.0.lock().unwrap().execute(
            "UPDATE attempts SET status = ?4,
               session = COALESCE(?5, session), workspace = COALESCE(?6, workspace),
               error = COALESCE(?7, error), ended_at = COALESCE(?8, ended_at)
             WHERE run_id = ?1 AND task = ?2 AND n = ?3",
            params![run_id, task, n, status.as_str(), session, workspace, error, ended],
        )?;
        Ok(())
    }

    /// Attempts left running by a previous process; recovery closes them instead of guessing.
    pub fn orphaned_attempts(&self) -> Result<Vec<(String, String, i64)>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT run_id, task, n FROM attempts WHERE status IN ('starting', 'running')")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn unfinished_runs(&self) -> Result<Vec<String>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id FROM runs WHERE status NOT IN ('queued', 'delivered', 'accepted', 'cancelled', 'failed', 'interrupted')",
        )?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn insert_artifact(&self, a: &ArtifactRow<'_>) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO artifacts (run_id, task, attempt, name, kind, path, sha256, bytes, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![a.run_id, a.task, a.attempt, a.name, a.kind, a.path, a.sha256, a.bytes, a.created_at],
        )?;
        Ok(())
    }

    pub fn insert_verification(&self, v: &VerificationRow<'_>) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT OR REPLACE INTO verifications (run_id, task, attempt, attempt_id, status, details, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![v.run_id, v.task, v.attempt, v.attempt_id, v.status, v.details.to_string(), v.created_at],
        )?;
        Ok(())
    }

    /// Claim a command id for a run before acting on it. Only the first claim of one id succeeds
    /// (`None`), so two requests carrying it cannot both act; a later claim gets the state the
    /// first one is in.
    pub fn claim_command(
        &self,
        run_id: &str,
        command_id: &str,
        request: &Value,
        now: i64,
    ) -> Result<Option<CommandState>> {
        let conn = self.0.lock().unwrap();
        let changed = conn.execute(
            "INSERT OR IGNORE INTO commands (run_id, command_id, result, created_at, state) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![run_id, command_id, request.to_string(), now, CommandState::Running.as_str()],
        )?;
        if changed == 1 {
            return Ok(None);
        }
        let state: String = conn.query_row(
            "SELECT state FROM commands WHERE run_id = ?1 AND command_id = ?2",
            params![run_id, command_id],
            |r| r.get(0),
        )?;
        CommandState::parse(&state).map(Some).ok_or_else(|| anyhow::anyhow!("命令状态 {state} 无法识别"))
    }

    /// Record that a claimed command's action took effect.
    pub fn finish_command(&self, run_id: &str, command_id: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE commands SET state = ?3 WHERE run_id = ?1 AND command_id = ?2",
            params![run_id, command_id, CommandState::Done.as_str()],
        )?;
        Ok(())
    }

    /// Give a claimed command id back after its action failed, so a retry can act.
    pub fn release_command(&self, run_id: &str, command_id: &str) -> Result<()> {
        self.0
            .lock()
            .unwrap()
            .execute("DELETE FROM commands WHERE run_id = ?1 AND command_id = ?2", params![run_id, command_id])?;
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
        let problems = crate::data_shape::check(kind, data);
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
        let problems = crate::data_shape::check(T::KIND, &data);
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
        let home = crate::scratch::dir(&format!("db-{name}"));
        (Db::open(&crate::layout::Layout::new(&home)).unwrap().0, home)
    }

    /// Paging walks every run once, newest first, also through runs created in the same
    /// millisecond, and keeps to one kind and one workspace when asked.
    #[test]
    fn pages_list_every_run_once() {
        let (db, path) = temp_db("pages");
        for i in 0..130 {
            let ws = if i % 2 == 0 { "w1" } else { "w2" };
            // Three runs share each millisecond.
            db.insert_run(
                &format!("r{i:03}"),
                RunKind::Goal,
                "g",
                "/tmp",
                &json!({ "workspace": { "id": ws } }),
                i / 3,
            )
            .unwrap();
        }
        db.insert_run("c1", RunKind::Chat, "", "/tmp", &json!({}), 5).unwrap();
        let walk = |workspace: Option<&str>, limit: usize| {
            let (mut seen, mut before) = (vec![], None);
            loop {
                let page = RunsPage {
                    kind: RunKind::Goal,
                    workspace: workspace.map(str::to_owned),
                    statuses: None,
                    loop_id: None,
                    before,
                    limit,
                };
                let (runs, more) = db.runs_page(&page).unwrap();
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
        assert!(w1.iter().all(|id| id[1..].parse::<u32>().unwrap() % 2 == 0), "only the workspace's runs");
        // However many newer runs there are, one that waits on the person is still listed.
        db.set_run_status("r000", RunStatus::Interrupted).unwrap();
        let waiting = RunsPage {
            kind: RunKind::Goal,
            workspace: None,
            statuses: Some(vec![RunStatus::Interrupted, RunStatus::Delivered]),
            loop_id: None,
            before: None,
            limit: 50,
        };
        let (runs, _) = db.runs_page(&waiting).unwrap();
        assert_eq!(runs.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["r000"]);
        let _ = std::fs::remove_dir_all(path);
    }

    /// The workspaces runs were made in are listed from the runs' snapshots, so one deleted since
    /// still leads to its runs.
    #[test]
    fn workspaces_of_runs_outlive_the_workspace() {
        let (db, path) = temp_db("run-workspaces");
        let ws = |id: &str| json!({ "workspace": { "id": id, "name": format!("{id} 名"), "path": "/tmp/x" } });
        db.insert_run("a", RunKind::Goal, "g", "/tmp", &ws("w1"), 1).unwrap();
        db.insert_run("b", RunKind::Goal, "g", "/tmp", &ws("w1"), 3).unwrap();
        db.insert_run("c", RunKind::Goal, "g", "/tmp", &ws("w2"), 2).unwrap();
        db.insert_run("d", RunKind::Chat, "", "/tmp", &json!({}), 4).unwrap();
        let listed = db.run_workspaces().unwrap();
        assert_eq!(listed.len(), 2, "chats have no workspace");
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
            db.insert_run(&format!("r{i}"), RunKind::Goal, "test", "/tmp", &json!({}), i).unwrap();
        }
        assert_eq!(db.runs(RunKind::Goal).unwrap().len(), 50);
        assert!(!db.runs(RunKind::Goal).unwrap().iter().any(|r| r.id == "r0"), "the oldest is not on the list");
        assert_eq!(serde_json::to_value(db.run("r0").unwrap().unwrap()).unwrap()["createdAt"], 0);
        assert!(db.run("nope").unwrap().is_none());
        let _ = std::fs::remove_dir_all(path);
    }

    /// A run's log read up to a position, or only some kinds of it, is the whole log cut the same
    /// way, data included.
    #[test]
    fn a_log_is_read_up_to_a_position_or_by_kind() {
        let (db, path) = temp_db("event-reads");
        db.insert_run("r1", RunKind::Goal, "test", "/tmp", &json!({}), 1).unwrap();
        db.insert_run("r2", RunKind::Goal, "test", "/tmp", &json!({}), 1).unwrap();
        let kinds = ["run.created", "agent.thought", "task.assigned", "agent.thought", "task.succeeded"];
        for (i, kind) in kinds.iter().enumerate() {
            for run in ["r1", "r2"] {
                let e = Event {
                    run_id: run.into(),
                    seq: 0,
                    ts: i as i64,
                    kind: (*kind).into(),
                    actor: "lead".into(),
                    to: None,
                    task: Some("T1".into()),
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
        let picked = db.events_of_kinds("r1", &[EventKind::TaskAssigned, EventKind::TaskSucceeded]).unwrap();
        assert_eq!(seqs(&picked), seqs(&[all[2].clone(), all[4].clone()]));
        assert_eq!(seqs(&db.events_of("r1", EventKind::AgentThought, 2).unwrap()), seqs(&all[3..4]));
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn a_command_id_is_claimed_once_until_it_is_released() {
        let (db, path) = temp_db("commands");
        db.insert_run("r1", RunKind::Goal, "test", "/tmp", &json!({}), 1).unwrap();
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
            db.insert_run(id, RunKind::Goal, "g", "/tmp", &json!({}), created).unwrap();
            db.insert_event(&Event {
                run_id: id.into(),
                seq: 1,
                ts: created,
                kind: "run.created".into(),
                actor: "user".into(),
                to: None,
                task: None,
                attempt: None,
                text: "g".into(),
                data: None,
            })
            .unwrap();
            db.start_attempt(id, "T1", 1, "m", "codex", created).unwrap();
            db.insert_artifact(&ArtifactRow {
                run_id: id,
                task: "T1",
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
                task: "T1",
                attempt: 1,
                attempt_id: "a",
                status: "passed",
                details: &json!({}),
                created_at: created,
            })
            .unwrap();
            db.claim_command(id, "c", &json!({}), created).unwrap();
        }
        db.delete_run("r1").unwrap();
        assert!(db.run("r1").unwrap().is_none());
        assert!(db.events("r1", 0).unwrap().is_empty());
        assert_eq!(serde_json::to_value(db.run("r2").unwrap().unwrap()).unwrap()["goal"], "g");
        assert_eq!(db.events("r2", 0).unwrap().len(), 1);
        // Deleting it again changes nothing else.
        db.delete_run("r1").unwrap();
        assert!(db.run("r2").unwrap().is_some());
        let _ = std::fs::remove_dir_all(path);
    }
}
