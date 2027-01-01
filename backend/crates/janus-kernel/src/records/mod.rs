//! The record log every part reads: the rows of runs and Solos, their statuses and their events.
//! Events are the source of truth; `runs` and `solos` are indexes kept alongside them so the
//! scheduler and the lists can query without replaying. Each part's own tables and queries are in
//! that part's module.

use anyhow::Result;
use janus_model::employee::fixed::Fixed;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::record::status::RunOrigin;
use janus_model::record::{Actor, LogOwner, RecordKind, SoloKind};
use janus_model::solo::ops::resumes_after;
use janus_model::who::Who;
use janus_store::{ConfigKind, Db, sql_status, wire};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;

pub mod chats;
pub mod numbers;
pub mod solos;

/// Where the records a list asks for were made, or what handed them out.
#[derive(Clone, Debug)]
pub enum Within {
    /// This project, by id.
    Project(String),
    /// No project: the temporary chats.
    Loose,
    /// A project removed before removing one deleted what was done in it (`orphaned`).
    Leftovers,
    /// This chat, by id, which dispatched them.
    Chat(String),
}

/// The project a record (a row of `runs` or `solos`) is in, by id: an SQL expression, NULL for one in
/// none. The one way to ask it: a snapshot that is no JSON names no project, where `json_extract`
/// alone fails the whole query, and SQLite takes `runs_heads`, `solos_heads` and the two
/// `*_dispatch_key` indexes only for the very expression they are on.
pub const PROJECT_OF: &str = "CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END";

/// Whether the project of a record (`project`: its id, an SQL expression) is gone while the record
/// stayed: no project has the id, and none being deleted has it.
fn orphaned(project: &str) -> String {
    let (there, going) = (ConfigKind::Project.as_str(), ConfigKind::ProjectDeletion.as_str());
    format!(
        "COALESCE({project}, '') != '' AND {project} NOT IN (SELECT id FROM configs WHERE kind IN ('{there}', '{going}'))"
    )
}

/// Refuse a record in a project that is not there any more: one deleted between the check that it
/// was there and this write takes nothing in. `snapshot` names the project; one without is in none.
pub fn in_open_project(conn: &Connection, snapshot: &Value) -> Result<()> {
    let Some(id) = snapshot["project"]["id"].as_str().filter(|id| !id.is_empty()) else { return Ok(()) };
    let there = "SELECT 1 FROM configs WHERE kind = ?1 AND id = ?2";
    if conn.query_row(there, params![ConfigKind::Project.as_str(), id], |_| Ok(())).optional()?.is_none() {
        anyhow::bail!("项目 {id} 已经删除");
    }
    Ok(())
}

/// Which records a list asks for (`Db::records_page`).
pub struct RecordsPage {
    pub kind: RecordKind,
    /// Only those made there; `None` for anywhere.
    pub within: Option<Within>,
    /// Only runs in one of these states; `None` for any.
    pub statuses: Option<Vec<RecordStatus>>,
    /// Only the runs or the chats this Loop dispatched.
    pub loop_id: Option<String>,
    /// The creation time and id of the last run already listed; `None` for the first page.
    pub before: Option<(i64, String)>,
    pub limit: usize,
}

/// Write one event through `conn` (a connection, or a transaction in progress), as the next in
/// its run's log: the seq is given here, in the same statement, and comes back. `e.seq` is not
/// read. One place numbers every run's events, so no two writers can take the same seq.
/// What it asks takes its number at the same time (`numbers`).
pub fn insert_event_in(conn: &Connection, e: &Event) -> Result<i64> {
    let asks = numbers::asked_in(e);
    if asks.is_empty() {
        return append(conn, e);
    }
    // On record with its number or not at all, also when the caller has no transaction of its own.
    let own = conn.is_autocommit().then(|| conn.unchecked_transaction()).transpose()?;
    let seq = append(conn, e)?;
    for (place, key) in asks {
        numbers::give_number(conn, place, &e.record_id, key)?;
    }
    if let Some(tx) = own {
        tx.commit()?;
    }
    Ok(seq)
}

fn append(conn: &Connection, e: &Event) -> Result<i64> {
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
pub fn select_runs(rest: &str) -> String {
    let queued = sql_status(RecordStatus::Queued.as_str());
    format!(
        "SELECT id, goal, workdir, snapshot, status, created_at, origin, loop_id, dispatch_key, source_url, chat_id,
                CASE WHEN status = {queued} THEN (
                  SELECT COUNT(*) FROM runs q WHERE q.status = {queued}
                    AND (q.created_at < runs.created_at OR (q.created_at = runs.created_at AND q.id <= runs.id))
                ) END, title
         FROM runs {rest}"
    )
}

/// The statuses of a record `which` keeps, as an SQL list: `('starting', 'running')`.
pub fn sql_statuses(which: impl Fn(RecordStatus) -> bool) -> String {
    let names: Vec<String> =
        RecordStatus::ALL.iter().copied().filter(|s| which(*s)).map(|s| sql_status(s.as_str())).collect();
    format!("({})", names.join(", "))
}

/// A `runs` row as the API and the orchestrator read it.
pub fn run_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RecordRow> {
    Ok(RecordRow {
        id: r.get(0)?,
        goal: r.get(1)?,
        workdir: r.get(2)?,
        snapshot: serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or(Value::Null),
        status: wire(r, 4, RecordStatus::parse)?,
        created_at: r.get(5)?,
        kind: RecordKind::Goal,
        origin: RecordOrigin::read(r, 6)?,
        queue_position: r.get(11)?,
        title: r.get(12)?,
    })
}

/// A query over `solos` that reads whole rows (`solo_row`): `rest` follows `FROM solos`.
pub fn select_solos(rest: &str) -> String {
    format!(
        "SELECT id, title, workdir, snapshot, status, created_at, kind, origin, loop_id, dispatch_key, source_url, chat_id
         FROM solos {rest}"
    )
}

/// A `solos` row as the API and the service read it.
pub fn solo_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RecordRow> {
    Ok(RecordRow {
        id: r.get(0)?,
        goal: r.get(1)?,
        workdir: r.get(2)?,
        snapshot: serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or(Value::Null),
        status: wire(r, 4, RecordStatus::parse)?,
        created_at: r.get(5)?,
        kind: RecordKind::Solo(wire(r, 6, SoloKind::parse)?),
        origin: RecordOrigin::read(r, 7)?,
        queue_position: None,
        title: r.get(1)?,
    })
}

/// A row of `runs` (a goal) or of `solos`, as the API sends it. A Solo has no place in the queue;
/// its origin is the person's, a Loop's or another chat's for a chat it dispatched, or the
/// steward's (no key) for a chat it started.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RecordRow {
    pub id: String,
    /// The goal; a Solo's title (a chat's first message, a Loop's name).
    pub goal: String,
    /// Where its sessions work: its worktree, the project's
    /// directory, or a chat's own directory or project.
    pub workdir: String,
    /// The snapshot it started with (`snapshot`): its project, its members, its worktree.
    pub snapshot: Value,
    pub status: RecordStatus,
    pub created_at: i64,
    pub kind: RecordKind,
    #[serde(flatten)]
    pub origin: RecordOrigin,
    /// Its place in the dispatch queue, while it waits there.
    pub queue_position: Option<i64>,
    /// What the lists call it, when anything does yet: the title the person gave a goal run
    /// (`runs.title`, empty while its goal names it), a Solo's title (`solos.title`, as `goal`). The
    /// lists send what they make of it (`row_title`).
    #[serde(skip)]
    pub title: String,
}

impl RecordRow {
    /// A chat whose digital employee hands work out (`Fixed::dispatches`): in a project,
    /// and the person's own. Whoever was dispatched dispatches nobody further.
    pub fn dispatches(&self) -> bool {
        self.kind == RecordKind::Solo(SoloKind::Chat) && self.origin.dispatches(&self.snapshot)
    }
}

/// Who asked for a record and what came with it (`origin`, `loop_id`, `dispatch_key`, `source_url`
/// and `chat_id` of `runs` and `solos`), sent as `origin` with `loopId`, `dispatchKey`,
/// `sourceUrl` and `chatId`. The dispatch key is unique among the runs one kind of origin dispatched to a
/// project (`runs_dispatch_key`) and among the chats (`solos_dispatch_key`), so a Loop's key and
/// the steward's never meet.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "origin", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum RecordOrigin {
    /// The person.
    User,
    /// A Loop's dispatch: the Loop (a Loop's own session is found from the Loop, `LoopDef.solo`,
    /// not from here). A key for what it is about and where that came from are of an earlier Janus.
    Loop { loop_id: String, dispatch_key: Option<String>, source_url: Option<String> },
    /// The steward: a goal it dispatched, with its key, or a chat it started (none).
    Steward { dispatch_key: Option<String> },
    /// A chat's dispatch: the chat whose digital employee handed it out and hears what comes of it.
    Chat { chat_id: String },
}

impl RecordOrigin {
    /// Whether a chat of `snapshot` with this origin dispatches (`RecordRow::dispatches`).
    pub fn dispatches(&self, snapshot: &Value) -> bool {
        matches!(self, RecordOrigin::User | RecordOrigin::Steward { .. })
            && snapshot["project"].is_object()
            && Fixed::among(&snapshot["members"]).any(Fixed::dispatches)
    }

    pub fn kind(&self) -> RunOrigin {
        match self {
            RecordOrigin::User => RunOrigin::User,
            RecordOrigin::Loop { .. } => RunOrigin::Loop,
            RecordOrigin::Steward { .. } => RunOrigin::Steward,
            RecordOrigin::Chat { .. } => RunOrigin::Chat,
        }
    }

    /// The Loop that dispatched it.
    pub fn loop_id(&self) -> Option<&str> {
        match self {
            RecordOrigin::Loop { loop_id, .. } => Some(loop_id),
            _ => None,
        }
    }

    /// The chat that dispatched it.
    pub fn chat_id(&self) -> Option<&str> {
        match self {
            RecordOrigin::Chat { chat_id } => Some(chat_id),
            _ => None,
        }
    }

    /// The key it was dispatched under, by the steward or by a Loop of an earlier Janus.
    pub fn dispatch_key(&self) -> Option<&str> {
        match self {
            RecordOrigin::Loop { dispatch_key, .. } | RecordOrigin::Steward { dispatch_key } => dispatch_key.as_deref(),
            RecordOrigin::User | RecordOrigin::Chat { .. } => None,
        }
    }

    /// Where what a Loop dispatched came from, when it said.
    fn source_url(&self) -> Option<&str> {
        match self {
            RecordOrigin::Loop { source_url, .. } => source_url.as_deref(),
            _ => None,
        }
    }

    /// The origin of a stored row: its kind (column `at`), and the columns that go with it, in the
    /// order `loop_id`, `dispatch_key`, `source_url`, `chat_id`. One dispatched without what
    /// dispatched it is an error, not a default.
    fn read(r: &rusqlite::Row<'_>, at: usize) -> rusqlite::Result<RecordOrigin> {
        let lacks = |what: &str| {
            Err(rusqlite::Error::FromSqlConversionFailure(at, rusqlite::types::Type::Text, what.to_string().into()))
        };
        let key: Option<String> = r.get(at + 2)?;
        Ok(match wire(r, at, RunOrigin::parse)? {
            RunOrigin::User => RecordOrigin::User,
            RunOrigin::Steward => RecordOrigin::Steward { dispatch_key: key },
            RunOrigin::Loop => match r.get(at + 1)? {
                Some(loop_id) => RecordOrigin::Loop { loop_id, dispatch_key: key, source_url: r.get(at + 3)? },
                None => return lacks("值班派出的记录缺少那个值班"),
            },
            RunOrigin::Chat => match r.get(at + 4)? {
                Some(chat_id) => RecordOrigin::Chat { chat_id },
                None => return lacks("对话派出的记录缺少那个对话"),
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

/// The run or chat a project already has for a dispatch key (`RecordsDb::dispatched`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DispatchedRecord {
    pub id: String,
    pub owner: LogOwner,
}

/// A goal run or a chat as far as its place in the lists goes (`RecordsDb::record_heads`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordHead {
    pub id: String,
    pub owner: LogOwner,
    /// The project it was made in, by id; `None` for a temporary chat.
    pub project: Option<String>,
    pub status: RecordStatus,
    /// The chat that dispatched it.
    pub chat_id: Option<String>,
}

/// Event kinds as a SQL list, `'a', 'b'`: queries name kinds through `EventKind`, never as text.
pub fn sql_kinds(kinds: &[EventKind]) -> String {
    kinds.iter().map(|k| format!("'{}'", k.as_str())).collect::<Vec<_>>().join(", ")
}

/// An `events` row.
pub fn event_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Event> {
    let (e, data) = raw_event_row(r)?;
    Ok(with_data(e, data))
}

/// An event row with its `data` still as stored: parsed after the connection is let go
/// (`Db::read_events`).
pub fn raw_event_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<(Event, Option<String>)> {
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

pub fn with_data(mut e: Event, data: Option<String>) -> Event {
    e.data = data.and_then(|s| serde_json::from_str(&s).ok());
    e
}

/// The runs for `was` that were not set up yet (queued, or failed before they were) are for `people`
/// now: they start with those, whoever `was` is by then.
pub fn give_waiting_runs_in(conn: &Connection, was: &Who, people: &Who) -> Result<()> {
    conn.execute(
        "UPDATE runs SET snapshot = json_set(snapshot, '$.who', json(?2))
         WHERE json_extract(snapshot, '$.who') = json(?1) AND json_type(snapshot, '$.members') IS NULL",
        params![serde_json::to_string(was)?, serde_json::to_string(people)?],
    )?;
    Ok(())
}

/// The queries of the records: goal runs and Solos as every part reads them (a row, its status) and
/// their events. Each part's own tables and columns are that part's (`janus_runs::store`, `chat::store`, …).
pub trait RecordsDb {
    /// A Solo that starts now, with who it was started by (the person, or for a chat the steward
    /// that handed work off to it or the Loop that dispatched it) in the same row. An error when its
    /// project is gone (`in_open_project`), or already has a chat for the same dispatch key
    /// (`solos_dispatch_key`).
    fn insert_solo(
        &self,
        id: &str,
        of: (SoloKind, &RecordOrigin),
        title: &str,
        workdir: &str,
        snapshot: &Value,
        now: i64,
    ) -> Result<()>;

    /// The latest event of one of `kinds` in record `record_id`, read from the end of its log.
    fn last_event_of(&self, record_id: &str, kinds: &[EventKind]) -> Result<Option<Event>>;

    /// The latest `limit` events of `kinds` in record `record_id`, newest first, read from the end
    /// of its log.
    fn last_events_of(&self, record_id: &str, kinds: &[EventKind], limit: usize) -> Result<Vec<Event>>;

    /// Move run `id` to `status`, only from a status that may move there
    /// (`RecordStatus::can_transition_to`): whoever writes a run's status, the move is checked
    /// where it is stored. Refused, it fails and the run keeps its status; a run that is gone is
    /// left alone.
    fn set_run_status(&self, id: &str, status: RecordStatus) -> Result<()>;

    /// Append `e` to its run's log; the seq it was given comes back (see `insert_event_in`).
    fn insert_event(&self, e: &Event) -> Result<i64>;

    fn events(&self, record_id: &str, after: i64) -> Result<Vec<Event>>;

    /// A run's events up to and including `until`, oldest first: a replayed position reads no
    /// further than it.
    fn events_until(&self, record_id: &str, until: i64) -> Result<Vec<Event>>;

    /// The events of type `kind` in a run after `after` (a sequence number), oldest first.
    fn events_of(&self, record_id: &str, kind: EventKind, after: i64) -> Result<Vec<Event>>;

    /// A run's events of the types `kinds`, oldest first: what a summary over many runs reads
    /// (`employee_stats`), without their conversations.
    fn events_of_kinds(&self, record_id: &str, kinds: &[EventKind]) -> Result<Vec<Event>>;

    /// Record `record_id`'s events of kinds `kinds` written at `since` (ms) or later, oldest first.
    fn events_of_kinds_since(&self, record_id: &str, kinds: &[EventKind], since: i64) -> Result<Vec<Event>>;

    /// The first `limit` of record `record_id`'s events of kinds `kinds` after `within.0` and up to
    /// `within.1` (sequence numbers), oldest first: a long log is read a part at a time.
    fn events_of_kinds_within(
        &self,
        record_id: &str,
        kinds: &[EventKind],
        within: (i64, i64),
        limit: usize,
    ) -> Result<Vec<Event>>;

    /// Every run's and Solo's events of kinds `kinds` written at `since` (ms) or later, oldest
    /// first (`events_type_ts`).
    fn all_events_of_kinds_since(&self, kinds: &[EventKind], since: i64) -> Result<Vec<Event>>;

    /// The requests for the person (a question handed over, an approval, a form) in every run that
    /// nobody has answered or withdrawn since, oldest first: the cards the app shows from the log.
    fn open_requests(&self) -> Result<Vec<Event>>;

    /// How request `key` of a run was settled: the kind of the event that answered or withdrew it;
    /// none while nobody has.
    fn request_settled(&self, record_id: &str, key: &str) -> Result<Option<EventKind>>;

    /// The latest event of type `kind` in a run, without reading the rest of its log.
    fn latest_event(&self, record_id: &str, kind: EventKind) -> Result<Option<Event>>;

    /// The latest event of type `kind` of each record of `ids` that has one, by id: one lookup each.
    fn latest_events(&self, ids: &[&str], kind: EventKind) -> Result<std::collections::HashMap<String, Event>>;

    /// Run `record_id`'s last delivery, with what was done with its result since
    /// (`janus_model::run::merge::follow_up`): one that was on no branch says so until it is on one.
    fn last_delivery(&self, record_id: &str) -> Result<Option<Event>> {
        let Some(mut delivery) = self.latest_event(record_id, EventKind::RunDelivered)? else { return Ok(None) };
        let since = delivery.seq;
        if let Some(d) = delivery.data.as_mut() {
            let kinds = [EventKind::RunMerged, EventKind::RunMergeAsked, EventKind::RunMergeHandedBack];
            for e in self.events_of_kinds(record_id, &kinds)?.iter().filter(|e| e.seq > since) {
                janus_model::run::merge::follow_up(d, e.kind(), e.data.as_ref().unwrap_or(&Value::Null));
            }
        }
        Ok(Some(delivery))
    }

    fn max_seq(&self, record_id: &str) -> Result<i64>;

    /// The newest 50 records of one kind, for the employee statistics. Goals and chats are counted apart.
    fn records(&self, kind: RecordKind) -> Result<Vec<RecordRow>>;

    /// One page of runs, newest first: of one kind, of one project when given (`snapshot.project.id`),
    /// older than the cursor `before` (the last run of the previous page). Whether more follow is
    /// the second value. The order is total (creation time, then id), so paging never skips or
    /// repeats a run, however many were created in the same millisecond.
    fn records_page(&self, page: &RecordsPage) -> Result<(Vec<RecordRow>, bool)>;

    /// Every goal run and chat there is, newest first, in the order `records_page` pages them; read
    /// from the indexes `runs_heads` and `solos_heads` alone, so none of their snapshots is opened.
    fn record_heads(&self) -> Result<Vec<RecordHead>>;

    /// The records of every kind that belong to `project`, its Loops' sessions and consolidations
    /// included, each with who holds it.
    fn records_in(&self, project: &str) -> Result<Vec<(LogOwner, String)>>;

    /// The projects that are gone while records of theirs stayed (`Within::Leftovers`, and those the
    /// lists leave out), by id, with what the latest record of each calls it.
    fn orphaned_projects(&self) -> Result<Vec<(String, String)>>;

    /// When each record of `ids` last logged anything (ms), by id: the end of each log, one lookup
    /// each.
    fn last_logged(&self, ids: &[&str]) -> Result<std::collections::HashMap<String, i64>>;

    /// The runs and Solos still working (starting or running) in directory `workdir`, oldest first.
    fn active_in(&self, workdir: &str) -> Result<Vec<RecordRow>>;

    /// One run or Solo by id, however old it is.
    fn record(&self, id: &str) -> Result<Option<RecordRow>>;

    /// The runs and Solos of ids `ids` there are, however old, in one read each.
    fn records_of(&self, ids: &[&str]) -> Result<Vec<RecordRow>>;

    /// The agent sessions a run or a Solo opened: each attempt's, the lead's or the Solo's
    /// (recorded when it starts thinking), and those of the subagents its agents started. Their transcripts in the agents' own folders go with
    /// the record.
    fn record_sessions(&self, record_id: &str) -> Result<std::collections::HashSet<String>>;

    /// The run or chat a project already has for dispatch key `key` of an origin (Loops or the
    /// steward: each has keys of its own, `RecordOrigin`).
    fn dispatched(&self, project: &str, origin: RunOrigin, key: &str) -> Result<Option<DispatchedRecord>>;

    /// The goal runs and the chats a Loop dispatched at `since` (ms) or later, newest first.
    fn dispatched_by(&self, loop_id: &str, since: i64, limit: usize) -> Result<Vec<RecordRow>>;

    /// Every goal run and chat that chat `chat_id` dispatched, the oldest first.
    fn dispatched_by_chat(&self, chat_id: &str) -> Result<Vec<RecordRow>>;

    /// The newest `limit` goal runs and chats someone handed out in `project` for the person (the
    /// steward, a project hub, a Loop), newest first; not the steward's own chats with a project hub, which
    /// hands out in turn.
    fn handed_out_in(&self, project: &str, limit: usize) -> Result<Vec<RecordRow>>;

    /// Whether the person has taken record `id` over from the chat that dispatched it: they wrote in
    /// it since that chat last did, the steward passing on their words not counting. From then on what
    /// comes of it is theirs, and the chat is not told.
    fn taken_over(&self, id: &str) -> Result<bool>;

    /// The chat that dispatched `row` and hears what comes of it: none once the person stopped or
    /// deleted that chat, made it a team's, or took `row` over.
    fn heard_by(&self, row: &RecordRow) -> Result<Option<RecordRow>> {
        let Some(chat) = row.origin.chat_id().map(|id| self.record(id)).transpose()?.flatten() else {
            return Ok(None);
        };
        let hears = chat.kind == RecordKind::Solo(SoloKind::Chat)
            && resumes_after(SoloKind::Chat, chat.status).is_ok()
            && !self.taken_over(&row.id)?;
        Ok(hears.then_some(chat))
    }

    /// The goal runs of project `project` with a delivery (`run.delivered`) after `after` (ms), by
    /// their log and whenever they were made, latest delivery first; not the cancelled ones.
    fn delivered_after(&self, project: &str, after: i64, limit: usize) -> Result<Vec<RecordRow>>;

    /// How many runs and chats a Loop dispatched, by status.
    fn dispatched_counts(&self, loop_id: &str) -> Result<Value>;

    /// Remove a run's or a Solo's facts and the indexes beside them. Its directories under Janus
    /// home are the caller's; the event log goes with the row it belongs to.
    fn delete_record(&self, id: &str, owner: LogOwner) -> Result<()>;

    /// The title the person gave record `id` (`runs.title` for a goal run, `solos.title` for a Solo).
    fn set_title(&self, id: &str, owner: LogOwner, title: &str) -> Result<()>;

    /// Store what a run or a Solo was set up with, changed since (its members on other Agents).
    fn set_snapshot(&self, id: &str, owner: LogOwner, snapshot: &Value) -> Result<()>;
}

impl RecordsDb for Db {
    fn insert_solo(
        &self,
        id: &str,
        (kind, origin): (SoloKind, &RecordOrigin),
        title: &str,
        workdir: &str,
        snapshot: &Value,
        now: i64,
    ) -> Result<()> {
        let conn = self.conn();
        in_open_project(&conn, snapshot)?;
        conn.execute(
            "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at, origin, loop_id, dispatch_key, source_url, chat_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                id,
                kind.as_str(),
                title,
                workdir,
                snapshot.to_string(),
                RecordStatus::Starting.as_str(),
                now,
                origin.kind().as_str(),
                origin.loop_id(),
                origin.dispatch_key(),
                origin.source_url(),
                origin.chat_id()
            ],
        )?;
        Ok(())
    }

    fn last_event_of(&self, record_id: &str, kinds: &[EventKind]) -> Result<Option<Event>> {
        Ok(self.last_events_of(record_id, kinds, 1)?.pop())
    }

    fn last_events_of(&self, record_id: &str, kinds: &[EventKind], limit: usize) -> Result<Vec<Event>> {
        let kinds = serde_json::to_string(&kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>())?;
        let raw: Vec<(Event, Option<String>)> = {
            let conn = self.conn();
            let mut stmt = conn.prepare_cached(
                "SELECT record_id, seq, ts, type, actor, to_member, subtask, attempt, text, data, owner
                 FROM events WHERE record_id = ?1 AND type IN (SELECT value FROM json_each(?2))
                 ORDER BY seq DESC LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![record_id, kinds, limit as i64], raw_event_row)?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        Ok(raw.into_iter().map(|(e, data)| with_data(e, data)).collect())
    }

    fn set_run_status(&self, id: &str, status: RecordStatus) -> Result<()> {
        let conn = self.conn();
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

    fn insert_event(&self, e: &Event) -> Result<i64> {
        insert_event_in(&self.conn(), e)
    }

    fn events(&self, record_id: &str, after: i64) -> Result<Vec<Event>> {
        read_events(self, "seq > ?2", params![record_id, after])
    }

    fn events_until(&self, record_id: &str, until: i64) -> Result<Vec<Event>> {
        read_events(self, "seq <= ?2", params![record_id, until])
    }

    fn events_of(&self, record_id: &str, kind: EventKind, after: i64) -> Result<Vec<Event>> {
        read_events(self, "type = ?2 AND seq > ?3", params![record_id, kind.as_str(), after])
    }

    fn events_of_kinds(&self, record_id: &str, kinds: &[EventKind]) -> Result<Vec<Event>> {
        let kinds = serde_json::to_string(&kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>())?;
        read_events(self, "type IN (SELECT value FROM json_each(?2))", params![record_id, kinds])
    }

    fn events_of_kinds_since(&self, record_id: &str, kinds: &[EventKind], since: i64) -> Result<Vec<Event>> {
        let kinds = serde_json::to_string(&kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>())?;
        read_events(self, "type IN (SELECT value FROM json_each(?2)) AND ts >= ?3", params![record_id, kinds, since])
    }

    fn events_of_kinds_within(
        &self,
        record_id: &str,
        kinds: &[EventKind],
        (after, until): (i64, i64),
        limit: usize,
    ) -> Result<Vec<Event>> {
        let raw: Vec<(Event, Option<String>)> = {
            let conn = self.conn();
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT record_id, seq, ts, type, actor, to_member, subtask, attempt, text, data, owner
                 FROM events WHERE record_id = ?1 AND seq > ?2 AND seq <= ?3 AND type IN ({}) ORDER BY seq LIMIT ?4",
                sql_kinds(kinds)
            ))?;
            let rows = stmt.query_map(params![record_id, after, until, limit as i64], raw_event_row)?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        Ok(raw.into_iter().map(|(e, data)| with_data(e, data)).collect())
    }

    fn all_events_of_kinds_since(&self, kinds: &[EventKind], since: i64) -> Result<Vec<Event>> {
        let raw: Vec<(Event, Option<String>)> = {
            let conn = self.conn();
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

    fn open_requests(&self) -> Result<Vec<Event>> {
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

    fn request_settled(&self, record_id: &str, key: &str) -> Result<Option<EventKind>> {
        let settled = sql_kinds(&EventKind::SETTLES_REQUEST);
        let kind: Option<String> = self
            .conn()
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

    fn latest_event(&self, record_id: &str, kind: EventKind) -> Result<Option<Event>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT record_id, seq, ts, type, actor, to_member, subtask, attempt, text, data, owner
                 FROM events WHERE record_id = ?1 AND type = ?2 ORDER BY seq DESC LIMIT 1",
                params![record_id, kind.as_str()],
                event_row,
            )
            .optional()?)
    }

    fn latest_events(&self, ids: &[&str], kind: EventKind) -> Result<std::collections::HashMap<String, Event>> {
        let found: Vec<Event> = self.rows(
            "SELECT e.record_id, e.seq, e.ts, e.type, e.actor, e.to_member, e.subtask, e.attempt, e.text, e.data, e.owner
             FROM json_each(?1) JOIN events e ON e.record_id = value
              AND e.seq = (SELECT MAX(seq) FROM events WHERE record_id = value AND type = ?2)",
            params![serde_json::to_string(ids)?, kind.as_str()],
            event_row,
        )?;
        Ok(found.into_iter().map(|e| (e.record_id.clone(), e)).collect())
    }

    fn max_seq(&self, record_id: &str) -> Result<i64> {
        Ok(self.conn().query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM events WHERE record_id = ?1",
            params![record_id],
            |r| r.get(0),
        )?)
    }

    fn records(&self, kind: RecordKind) -> Result<Vec<RecordRow>> {
        Ok(self
            .records_page(&RecordsPage { kind, within: None, statuses: None, loop_id: None, before: None, limit: 50 })?
            .0)
    }

    fn records_page(&self, page: &RecordsPage) -> Result<(Vec<RecordRow>, bool)> {
        let conn = self.conn();
        let (time, id) = page.before.clone().unwrap_or((i64::MAX, String::new()));
        let of = match &page.within {
            Some(Within::Project(id) | Within::Chat(id)) => Some(id),
            Some(Within::Loose | Within::Leftovers) | None => None,
        };
        let row = match page.kind {
            RecordKind::Goal => run_row,
            RecordKind::Solo(_) => solo_row,
        };
        let mut stmt = conn.prepare(&page_sql(page))?;
        let statuses = page
            .statuses
            .as_ref()
            .map(|s| serde_json::to_string(&s.iter().map(|x| x.as_str()).collect::<Vec<_>>()).unwrap_or_default());
        let rows = stmt
            .query_map(params![page.kind.as_str(), of, time, id, page.limit as i64 + 1, statuses, page.loop_id], row)?;
        let mut runs: Vec<RecordRow> = rows.collect::<rusqlite::Result<_>>()?;
        let more = runs.len() > page.limit;
        runs.truncate(page.limit);
        Ok((runs, more))
    }

    fn record_heads(&self) -> Result<Vec<RecordHead>> {
        self.rows(
            &heads_sql(),
            params![LogOwner::Run.as_str(), LogOwner::Solo.as_str(), SoloKind::Chat.as_str()],
            |r| {
                Ok(RecordHead {
                    id: r.get(0)?,
                    owner: wire(r, 1, LogOwner::parse)?,
                    project: r.get::<_, Option<String>>(2)?.filter(|id| !id.is_empty()),
                    status: wire(r, 3, RecordStatus::parse)?,
                    chat_id: r.get(4)?,
                })
            },
        )
    }

    fn records_in(&self, project: &str) -> Result<Vec<(LogOwner, String)>> {
        self.rows(
            &format!(
                "SELECT ?2, id FROM solos WHERE {PROJECT_OF} = ?1
                 UNION ALL SELECT ?3, id FROM runs WHERE {PROJECT_OF} = ?1"
            ),
            params![project, LogOwner::Solo.as_str(), LogOwner::Run.as_str()],
            |r| Ok((wire(r, 0, LogOwner::parse)?, r.get(1)?)),
        )
    }

    fn orphaned_projects(&self) -> Result<Vec<(String, String)>> {
        // Only a snapshot that names the project is asked for its name: one that is no JSON has neither.
        let of = |table: &str| {
            format!(
                "SELECT {PROJECT_OF} AS project, created_at,
                        CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.name') END AS name
                 FROM {table}"
            )
        };
        let sql = format!(
            "SELECT project, name, MAX(created_at) FROM ({} UNION ALL {})
             WHERE {} GROUP BY project ORDER BY MAX(created_at) DESC",
            of("runs"),
            of("solos"),
            orphaned("project")
        );
        self.rows(&sql, [], |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default())))
    }

    fn last_logged(&self, ids: &[&str]) -> Result<std::collections::HashMap<String, i64>> {
        self.rows(
            "SELECT value, (SELECT ts FROM events WHERE record_id = value ORDER BY seq DESC LIMIT 1) AS at
             FROM json_each(?1) WHERE at IS NOT NULL",
            params![serde_json::to_string(ids)?],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    fn active_in(&self, workdir: &str) -> Result<Vec<RecordRow>> {
        let active = format!("WHERE workdir = ?1 AND status IN {}", sql_statuses(RecordStatus::is_active));
        let mut rows: Vec<RecordRow> = self.rows(&select_runs(&active), params![workdir], run_row)?;
        let solos: Vec<RecordRow> = self.rows(&select_solos(&active), params![workdir], solo_row)?;
        rows.extend(solos);
        rows.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        Ok(rows)
    }

    fn record(&self, id: &str) -> Result<Option<RecordRow>> {
        let conn = self.conn();
        match conn.query_row(&select_runs("WHERE id = ?1"), params![id], run_row).optional()? {
            Some(row) => Ok(Some(row)),
            None => Ok(conn.query_row(&select_solos("WHERE id = ?1"), params![id], solo_row).optional()?),
        }
    }

    fn records_of(&self, ids: &[&str]) -> Result<Vec<RecordRow>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let ids = serde_json::to_string(ids)?;
        let where_ = "WHERE id IN (SELECT value FROM json_each(?1))";
        let mut out: Vec<RecordRow> = self.rows(&select_runs(where_), params![ids], run_row)?;
        out.extend(self.rows::<_, Vec<_>>(&select_solos(where_), params![ids], solo_row)?);
        Ok(out)
    }

    fn record_sessions(&self, record_id: &str) -> Result<std::collections::HashSet<String>> {
        let conn = self.conn();
        let opened = sql_kinds(&[
            EventKind::AttemptStarted,
            EventKind::MemberStatus,
            EventKind::SessionPrompt,
            EventKind::SessionRewind,
        ]);
        // Some agents keep a subagent's session as one of its own.
        let handed = sql_kinds(&[EventKind::SubagentSpawned]);
        let mut stmt = conn.prepare(&format!(
            "SELECT json_extract(data, '$.session') FROM events WHERE record_id = ?1
               AND type IN ({opened})
               AND json_extract(data, '$.session') IS NOT NULL
             UNION SELECT json_extract(data, '$.id') FROM events WHERE record_id = ?1 AND type IN ({handed})"
        ))?;
        let found = stmt.query_map(params![record_id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(found)
    }

    fn dispatched(&self, project: &str, origin: RunOrigin, key: &str) -> Result<Option<DispatchedRecord>> {
        let conn = self.conn();
        for (table, owner) in [("runs", LogOwner::Run), ("solos", LogOwner::Solo)] {
            let id = conn
                .query_row(&dispatched_sql(table), params![project, origin.as_str(), key], |r| r.get(0))
                .optional()?;
            if let Some(id) = id {
                return Ok(Some(DispatchedRecord { id, owner }));
            }
        }
        Ok(None)
    }

    fn dispatched_by(&self, loop_id: &str, since: i64, limit: usize) -> Result<Vec<RecordRow>> {
        let rest = "WHERE loop_id = ?1 AND created_at >= ?2 ORDER BY created_at DESC, id DESC LIMIT ?3";
        let of = params![loop_id, since, most(limit)];
        let mut rows: Vec<RecordRow> = self.rows(&select_runs(rest), of, run_row)?;
        rows.extend(self.rows::<_, Vec<_>>(&select_solos(rest), of, solo_row)?);
        rows.sort_by(|a, b| (b.created_at, &b.id).cmp(&(a.created_at, &a.id)));
        rows.truncate(limit);
        Ok(rows)
    }

    fn dispatched_by_chat(&self, chat_id: &str) -> Result<Vec<RecordRow>> {
        let mut rows: Vec<RecordRow> = self.rows(&select_runs("WHERE chat_id = ?1"), [chat_id], run_row)?;
        rows.extend(self.rows::<_, Vec<_>>(&select_solos("WHERE chat_id = ?1"), [chat_id], solo_row)?);
        rows.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        Ok(rows)
    }

    fn handed_out_in(&self, project: &str, limit: usize) -> Result<Vec<RecordRow>> {
        let rest = |kind: &str| {
            format!("WHERE {kind} AND {PROJECT_OF} = ?1 AND origin != ?2 ORDER BY created_at DESC, id DESC LIMIT ?3")
        };
        let of = params![project, RunOrigin::User.as_str(), most(limit), SoloKind::Chat.as_str()];
        // A run's kind is always a goal (?4 named there only so both take the same parameters).
        let mut rows: Vec<RecordRow> = self.rows(&select_runs(&rest("?4 IS NOT NULL")), of, run_row)?;
        let chats: Vec<RecordRow> = self.rows(&select_solos(&rest("kind = ?4")), of, solo_row)?;
        rows.extend(chats.into_iter().filter(|row| !row.dispatches()));
        rows.sort_by(|a, b| (b.created_at, &b.id).cmp(&(a.created_at, &a.id)));
        rows.truncate(limit);
        Ok(rows)
    }

    fn taken_over(&self, id: &str) -> Result<bool> {
        // What the chat says there is Janus's to send, and marked (`Sessions::post_from_dispatcher`).
        Ok(self.conn().query_row(
            "SELECT EXISTS (SELECT 1 FROM events WHERE record_id = ?1 AND type = ?2 AND actor = ?3
               AND data ->> '$.by' IS NULL
               AND seq > COALESCE((SELECT MAX(seq) FROM events WHERE record_id = ?1 AND type = ?2 AND actor = ?4
                                     AND data ->> '$.by' IS NOT NULL), 0))",
            params![id, EventKind::UserMessage.as_str(), Actor::User.as_str(), Actor::Janus.as_str()],
            |r| r.get(0),
        )?)
    }

    fn delivered_after(&self, project: &str, after: i64, limit: usize) -> Result<Vec<RecordRow>> {
        let rest = format!(
            "JOIN (SELECT record_id, MAX(ts) AS delivered FROM events WHERE type = ?2 AND ts > ?3 GROUP BY record_id)
               ON record_id = id
             WHERE {PROJECT_OF} = ?1 AND status != ?4
             ORDER BY delivered DESC, id DESC LIMIT ?5"
        );
        let (delivered, cancelled) = (EventKind::RunDelivered.as_str(), RecordStatus::Cancelled.as_str());
        self.rows(&select_runs(&rest), params![project, delivered, after, cancelled, limit as i64], run_row)
    }

    fn dispatched_counts(&self, loop_id: &str) -> Result<Value> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT status, COUNT(*) FROM (
               SELECT status FROM runs WHERE loop_id = ?1 UNION ALL SELECT status FROM solos WHERE loop_id = ?1
             ) GROUP BY status",
        )?;
        let rows = stmt.query_map(params![loop_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut out = serde_json::Map::new();
        for row in rows {
            let (status, n) = row?;
            out.insert(status, n.into());
        }
        Ok(out.into())
    }

    fn set_title(&self, id: &str, owner: LogOwner, title: &str) -> Result<()> {
        let sql = format!("UPDATE {} SET title = ?2 WHERE id = ?1", table_of(owner));
        self.conn().execute(&sql, params![id, title])?;
        Ok(())
    }

    fn set_snapshot(&self, id: &str, owner: LogOwner, snapshot: &Value) -> Result<()> {
        let sql = format!("UPDATE {} SET snapshot = ?2 WHERE id = ?1", table_of(owner));
        self.conn().execute(&sql, params![id, snapshot.to_string()])?;
        Ok(())
    }

    fn delete_record(&self, id: &str, owner: LogOwner) -> Result<()> {
        let conn = self.conn();
        let tx = conn.unchecked_transaction()?;
        for table in ["events", "commands"] {
            tx.execute(&format!("DELETE FROM {table} WHERE record_id = ?1"), params![id])?;
        }
        tx.execute("DELETE FROM inbox_marks WHERE run = ?1", params![id])?;
        numbers::forget_place(&tx, id)?;
        match owner {
            LogOwner::Run => {
                for table in ["attempts", "outputs"] {
                    tx.execute(&format!("DELETE FROM {table} WHERE run_id = ?1"), params![id])?;
                }
                tx.execute("DELETE FROM runs WHERE id = ?1", params![id])?
            }
            LogOwner::Solo => tx.execute("DELETE FROM solos WHERE id = ?1", params![id])?,
        };
        tx.commit()?;
        Ok(())
    }
}

/// `RecordsDb::records_page`: ?1 is the kind, ?2 the project or the chat, ?3 and ?4 where the page before ended,
/// ?5 how many, ?6 the statuses and ?7 the Loop.
fn page_sql(page: &RecordsPage) -> String {
    let within = match &page.within {
        None => "?2 IS NULL".to_string(),
        Some(Within::Project(_)) => format!("{PROJECT_OF} = ?2"),
        Some(Within::Loose) => format!("?2 IS NULL AND COALESCE({PROJECT_OF}, '') = ''"),
        Some(Within::Leftovers) => format!("?2 IS NULL AND {}", orphaned(PROJECT_OF)),
        Some(Within::Chat(_)) => "chat_id = ?2".to_string(),
    };
    // A run's kind is always a goal (?1 named there only so both take the same parameters).
    let (select, of_kind): (fn(&str) -> String, _) = match page.kind {
        RecordKind::Goal => (select_runs, "?1 IS NOT NULL"),
        // By its kind and time SQLite would go through every chat there is for the few of one.
        RecordKind::Solo(_) if matches!(page.within, Some(Within::Chat(_))) => (select_solos, "+kind = ?1"),
        RecordKind::Solo(_) => (select_solos, "kind = ?1"),
    };
    select(&format!(
        "WHERE {of_kind} AND {within}
           AND (created_at < ?3 OR (created_at = ?3 AND ?4 != '' AND id < ?4))
           AND (?6 IS NULL OR status IN (SELECT value FROM json_each(?6)))
           AND (?7 IS NULL OR loop_id = ?7)
         ORDER BY created_at DESC, id DESC LIMIT ?5"
    ))
}

/// `RecordsDb::dispatched`, in one of the two tables.
fn dispatched_sql(table: &str) -> String {
    format!("SELECT id FROM {table} WHERE {PROJECT_OF} = ?1 AND origin = ?2 AND dispatch_key = ?3")
}

/// `RecordsDb::record_heads`. Left to choose, SQLite takes the indexes in order of time and opens
/// every snapshot.
fn heads_sql() -> String {
    format!(
        "SELECT id, ?1 AS owner, {PROJECT_OF} AS project, status, chat_id, created_at FROM runs INDEXED BY runs_heads
         UNION ALL
         SELECT id, ?2, {PROJECT_OF}, status, chat_id, created_at FROM solos INDEXED BY solos_heads WHERE kind = ?3
         ORDER BY created_at DESC, id DESC"
    )
}

/// `limit` as SQL counts, every row for more than it can.
fn most(limit: usize) -> i64 {
    i64::try_from(limit).unwrap_or(i64::MAX)
}

/// The table a record of `owner` is a row of.
fn table_of(owner: LogOwner) -> &'static str {
    match owner {
        LogOwner::Run => "runs",
        LogOwner::Solo => "solos",
    }
}

/// Run `?1`'s events that also match `filter`, oldest first. The rows are read under the
/// connection's lock and their JSON parsed after it is let go: a long run's log took the one
/// connection for as long as it took to parse every event, and held every other query up.
fn read_events(db: &Db, filter: &str, params: impl rusqlite::Params) -> Result<Vec<Event>> {
    let raw: Vec<(Event, Option<String>)> = {
        let conn = db.conn();
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT record_id, seq, ts, type, actor, to_member, subtask, attempt, text, data, owner
             FROM events WHERE record_id = ?1 AND {filter} ORDER BY seq"
        ))?;
        let rows = stmt.query_map(params, raw_event_row)?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    Ok(raw.into_iter().map(|(e, data)| with_data(e, data)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{TestRecords, temp_db};
    use serde_json::json;

    /// Paging walks every run once, newest first, also through runs created in the same
    /// millisecond, and keeps to one kind and one project when asked.
    #[test]
    fn pages_list_every_run_once() {
        let (db, path) = temp_db("pages");
        for i in 0..130 {
            let project = if i % 2 == 0 { "w1" } else { "w2" };
            // Three runs share each millisecond.
            db.insert_record(
                &format!("r{i:03}"),
                RecordKind::Goal,
                "g",
                "/tmp",
                &json!({ "project": { "id": project } }),
                i / 3,
            )
            .unwrap();
        }
        db.insert_record("c1", RecordKind::Solo(SoloKind::Chat), "", "/tmp", &json!({}), 5).unwrap();
        let walk = |project: Option<&str>, limit: usize| {
            let (mut seen, mut before) = (vec![], None);
            loop {
                let page = RecordsPage {
                    kind: RecordKind::Goal,
                    within: project.map(|id| Within::Project(id.into())),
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
        assert!(w1.iter().all(|id| id[1..].parse::<u32>().unwrap() % 2 == 0), "only the project's runs");
        // However many newer runs there are, one that waits on the person is still listed.
        db.set_run_status("r000", RecordStatus::Interrupted).unwrap();
        let waiting = RecordsPage {
            kind: RecordKind::Goal,
            within: None,
            statuses: Some(vec![RecordStatus::Interrupted, RecordStatus::Delivered]),
            loop_id: None,
            before: None,
            limit: 50,
        };
        let (runs, _) = db.records_page(&waiting).unwrap();
        assert_eq!(runs.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["r000"]);
        let _ = std::fs::remove_dir_all(path);
    }

    /// The heads are the goal runs and the chats, newest first, each with its project, and are read
    /// from the indexes alone: a snapshot is long, and there may be thousands.
    #[test]
    fn heads_are_read_without_opening_a_snapshot() {
        let (db, path) = temp_db("record-heads");
        let own = |id: &str| json!({ "project": { "id": id } });
        db.insert_record("r1", RecordKind::Goal, "g", "/tmp", &own("w1"), 1).unwrap();
        db.insert_record("c1", RecordKind::Solo(SoloKind::Chat), "", "/tmp", &own("w1"), 2).unwrap();
        db.insert_record("c2", RecordKind::Solo(SoloKind::Chat), "", "/tmp", &json!({}), 3).unwrap();
        db.insert_record("l1", RecordKind::Solo(SoloKind::Loop), "", "/tmp", &own("w1"), 4).unwrap();
        db.insert_record("m1", RecordKind::Solo(SoloKind::Consolidation), "", "/tmp", &own("w1"), 5).unwrap();
        let heads: Vec<_> =
            db.record_heads().unwrap().into_iter().map(|h| (h.id, h.owner.as_str(), h.project)).collect();
        let w1 = Some("w1".to_string());
        assert_eq!(
            heads,
            [("c2".into(), "solo", None), ("c1".into(), "solo", w1.clone()), ("r1".to_string(), "run", w1)],
            "no Loop's session, no consolidation"
        );
        let plan = plan(&db, &heads_sql(), params!["run", "solo", "chat"]);
        for index in ["runs_heads", "solos_heads"] {
            assert!(plan.contains(&format!("COVERING INDEX {index}")), "{index}: {plan}");
        }
        let _ = std::fs::remove_dir_all(path);
    }

    /// How SQLite means to answer `sql`.
    fn plan(db: &Db, sql: &str, of: impl rusqlite::Params) -> String {
        db.rows::<_, Vec<String>>(&format!("EXPLAIN QUERY PLAN {sql}"), of, |r| r.get(3)).unwrap().join("; ")
    }

    /// Asked for what is in one project or came of one chat, SQLite goes to those records by the index:
    /// for a project that takes the expression of the index (`PROJECT_OF`), word for word.
    #[test]
    fn the_records_of_a_project_or_a_chat_are_found_by_the_index() {
        let (db, path) = temp_db("project-index");
        let (goal, chat) = (RecordKind::Goal, RecordKind::Solo(SoloKind::Chat));
        let (project, dispatched) = (Within::Project("w".into()), Within::Chat("w".into()));
        for (kind, within, index) in [
            (goal, &project, "runs_heads"),
            (chat, &project, "solos_heads"),
            (goal, &dispatched, "runs_chat"),
            (chat, &dispatched, "solos_chat"),
        ] {
            let within = Some(within.clone());
            let page = RecordsPage { kind, within, statuses: None, loop_id: None, before: None, limit: 9 };
            let of = params![kind.as_str(), "w", i64::MAX, "", 10, None::<String>, None::<String>];
            let plan = plan(&db, &page_sql(&page), of);
            assert!(plan.contains("SEARCH") && plan.contains(index), "{index}: {plan}");
        }
        for (table, index) in [("runs", "runs_dispatch_key"), ("solos", "solos_dispatch_key")] {
            let plan = plan(&db, &dispatched_sql(table), params!["w", "loop", "k"]);
            assert!(plan.contains(index), "{index}: {plan}");
        }
        let _ = std::fs::remove_dir_all(path);
    }

    /// A snapshot that is no JSON puts its record in no project, and fails no question about one.
    #[test]
    fn a_snapshot_that_is_no_json_is_in_no_project() {
        let (db, path) = temp_db("no-json");
        let chat = RecordKind::Solo(SoloKind::Chat);
        for (id, kind) in [("r-bad", RecordKind::Goal), ("c-bad", chat), ("r", RecordKind::Goal), ("c", chat)] {
            db.insert_record(id, kind, "", "/tmp", &json!({ "project": { "id": "gone", "name": "Gone" } }), 1).unwrap();
        }
        db.conn()
            .execute_batch(
                "UPDATE runs SET snapshot = 'not json', dispatch_key = 'k' WHERE id = 'r-bad';
                 UPDATE solos SET snapshot = 'not json', dispatch_key = 'k' WHERE id = 'c-bad';",
            )
            .unwrap();
        let ids = |kind, within| {
            let page =
                RecordsPage { kind, within: Some(within), statuses: None, loop_id: None, before: None, limit: 9 };
            db.records_page(&page).unwrap().0.into_iter().map(|r| r.id).collect::<Vec<_>>()
        };
        for (kind, good, bad) in [(RecordKind::Goal, "r", "r-bad"), (chat, "c", "c-bad")] {
            assert_eq!(ids(kind, Within::Project("gone".into())), [good]);
            assert_eq!(ids(kind, Within::Leftovers), [good]);
            assert_eq!(ids(kind, Within::Loose), [bad]);
        }
        let found = db.records_in("gone").unwrap().into_iter().map(|(_, id)| id).collect::<Vec<_>>();
        assert_eq!(found, ["c", "r"]);
        assert_eq!(db.orphaned_projects().unwrap(), [("gone".to_string(), "Gone".to_string())]);
        assert!(db.dispatched("gone", RunOrigin::User, "k").unwrap().is_none());
        assert!(db.delivered_after("gone", 0, 9).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(path);
    }

    /// The temporary chats are a list of their own; when a record last logged anything is the end
    /// of its log, and a record with none has no time.
    #[test]
    fn loose_chats_page_apart_and_a_log_ends_at_its_last_event() {
        let (db, path) = temp_db("loose-page");
        let chat = RecordKind::Solo(SoloKind::Chat);
        db.insert_record("in", chat, "", "/tmp", &json!({ "project": { "id": "w" } }), 2).unwrap();
        db.insert_record("out", chat, "", "/tmp", &json!({}), 1).unwrap();
        let ids = |within| {
            let page = RecordsPage { kind: chat, within, statuses: None, loop_id: None, before: None, limit: 9 };
            db.records_page(&page).unwrap().0.into_iter().map(|r| r.id).collect::<Vec<_>>()
        };
        assert_eq!((ids(None), ids(Some(Within::Loose))), (vec!["in".into(), "out".to_string()], vec!["out".into()]));
        assert_eq!(ids(Some(Within::Project("w".into()))), ["in"]);
        for ts in [5, 7] {
            let e = janus_model::record::log::ev(EventKind::RunRenamed, janus_model::record::Actor::User, "");
            db.insert_event(&Event { ts, ..e.into_event("in", LogOwner::Solo) }).unwrap();
        }
        assert_eq!(db.last_logged(&["in", "out"]).unwrap(), [("in".to_string(), 7)].into());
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
                    owner: janus_model::record::LogOwner::Run,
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

    /// A project has one chat for a Loop's key, as it has one run, whatever Loop dispatches it; what
    /// a Loop dispatched is read from both, newest first.
    #[test]
    fn a_loops_key_names_one_chat_of_a_project() {
        let (db, path) = temp_db("loop-chats");
        for project in ["w", "x"] {
            db.put_config(ConfigKind::Project, project, &json!({ "id": project }), 1).unwrap();
        }
        let insert = |id: &str, project: &str, loop_id: &str, key: &str, now: i64| {
            let origin =
                RecordOrigin::Loop { loop_id: loop_id.into(), dispatch_key: Some(key.into()), source_url: None };
            db.insert_solo(id, (SoloKind::Chat, &origin), "t", "/tmp", &json!({ "project": { "id": project } }), now)
        };
        insert("c1", "w", "l", "k", 1).unwrap();
        assert!(insert("c2", "w", "other", "k", 2).is_err(), "the key is the project's");
        assert!(db.record("c2").unwrap().is_none());
        insert("c3", "x", "l", "k", 3).unwrap();
        insert("c4", "w", "l", "k2", 4).unwrap();
        let own = json!({ "project": { "id": "w" } });
        for id in ["mine", "mine-too"] {
            db.insert_solo(id, (SoloKind::Chat, &RecordOrigin::User), "t", "/tmp", &own, 5).unwrap();
        }
        let there = db.dispatched("w", RunOrigin::Loop, "k").unwrap().unwrap();
        assert_eq!(there, DispatchedRecord { id: "c1".into(), owner: LogOwner::Solo });
        assert!(db.dispatched("w", RunOrigin::Steward, "k").unwrap().is_none());
        let ids = |since, limit| -> Vec<String> {
            db.dispatched_by("l", since, limit).unwrap().into_iter().map(|r| r.id).collect()
        };
        assert_eq!((ids(0, 10), ids(2, 1)), (vec!["c4".into(), "c3".into(), "c1".into()], vec!["c4".to_string()]));
        assert_eq!(db.dispatched_counts("l").unwrap(), json!({ "starting": 3 }));
        let _ = std::fs::remove_dir_all(path);
    }
}
