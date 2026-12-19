//! Data upgrade tests: old data reaches the latest shape, and a shape change cannot ship without
//! a migration.

use super::*;
use crate::app::data_shape::problems;
use serde_json::json;

// The upgrades of each area are in their own file under `migrations/tests/`; this file keeps the
// helpers and the checks of the whole: versions, backups, the data shape. A new migration's test
// goes into its area's file, or a new one.
mod agents;
mod employees;
mod runs;
mod steward;
mod teams;

/// What a reopen changed: the migrations that changed rows, with how many each. It must have run
/// up to the latest migration; one added later that changes nothing in a test's data leaves the
/// test as it is.
pub(super) fn changed(report: &Report) -> Vec<(u32, usize)> {
    assert_eq!(report.applied.last().map(|a| a.0), Some(latest()), "it runs up to the latest migration");
    report.applied.iter().filter(|a| a.2 > 0).map(|a| (a.0, a.2)).collect()
}

/// Where the database of a fresh home for `name` is (`data/janus.db`).
pub(super) fn temp_path(name: &str) -> PathBuf {
    let dir = janus_base::testkit::scratch::dir(&format!("migrate-{name}"));
    let db = Layout::new(&dir).db();
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    db
}

/// The home a test database belongs to.
pub(super) fn home_of(db: &Path) -> &Path {
    db.parent().and_then(Path::parent).unwrap()
}

/// Open the database the way the service does, upgrading it.
pub(super) fn open(db: &Path) -> Result<(janus_store::Db, Report)> {
    super::open(&Layout::new(home_of(db)))
}

/// A database as Janus 2026.11.18 left it (`testdata/upgrade/v0.sql`, written by that release).
fn old_database(name: &str) -> PathBuf {
    let path = temp_path(name);
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(BASELINE).unwrap();
    conn.execute_batch(include_str!("../../../../testdata/upgrade/v0.sql")).unwrap();
    path
}

pub(super) fn config(conn: &Connection, kind: &str, id: &str) -> Value {
    let data: String = conn
        .query_row("SELECT data FROM configs WHERE kind = ?1 AND id = ?2", params![kind, id], |r| r.get(0))
        .unwrap();
    serde_json::from_str(&data).unwrap()
}

/// The steward's tables version 75 dropped, as they were before it, empty, under `prefix`
/// (`assistant_` before version 53): a database set back before 75 has them, for the versions in
/// between to read and 75 to drop again.
pub(super) fn tables_before_judging_went(conn: &Connection, prefix: &str) {
    let sql = "CREATE TABLE IF NOT EXISTS steward_evidence (
             id TEXT PRIMARY KEY, source TEXT NOT NULL, app TEXT NOT NULL, record TEXT NOT NULL, record_by TEXT NOT NULL,
             digest TEXT NOT NULL, title TEXT, subtitle TEXT, body TEXT, thread TEXT,
             delivered_at INTEGER NOT NULL, UNIQUE (source, record_by, record, digest));
         CREATE TABLE IF NOT EXISTS steward_gaps (
             id TEXT PRIMARY KEY, source TEXT NOT NULL, kind TEXT NOT NULL, first INTEGER, last INTEGER, at INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS steward_grant (id INTEGER PRIMARY KEY CHECK (id = 1), n INTEGER NOT NULL);
         INSERT OR IGNORE INTO steward_grant (id, n) VALUES (1, 0);
         CREATE TABLE IF NOT EXISTS steward_events (
             id TEXT PRIMARY KEY, source TEXT NOT NULL, app TEXT NOT NULL, evidence TEXT NOT NULL UNIQUE,
             delivered_at INTEGER NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL,
             held TEXT, dropped TEXT);
         CREATE TABLE IF NOT EXISTS steward_batches (
             id TEXT PRIMARY KEY, state TEXT NOT NULL, created_at INTEGER NOT NULL, receipt TEXT);
         CREATE TABLE IF NOT EXISTS steward_batch_members (batch TEXT NOT NULL, event TEXT NOT NULL, PRIMARY KEY (batch, event));
         CREATE TABLE IF NOT EXISTS steward_attempts (
             id TEXT PRIMARY KEY, batch TEXT NOT NULL, grant_n INTEGER NOT NULL, api TEXT NOT NULL,
             base_url TEXT NOT NULL, model TEXT NOT NULL, requests INTEGER NOT NULL,
             started_at INTEGER NOT NULL, ended_at INTEGER, outcome TEXT, error TEXT);
         CREATE TABLE IF NOT EXISTS steward_decisions (
             event TEXT PRIMARY KEY, batch TEXT NOT NULL, attempt TEXT NOT NULL, kind TEXT NOT NULL,
             message TEXT, at INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS steward_digests (id TEXT PRIMARY KEY, at INTEGER NOT NULL, message TEXT, more INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS steward_digest_members (digest TEXT NOT NULL, event TEXT NOT NULL UNIQUE);
         CREATE TABLE IF NOT EXISTS steward_tells (
             message TEXT PRIMARY KEY, title TEXT NOT NULL, next TEXT, evidence TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS steward_skipped (
             source TEXT NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL, who TEXT NOT NULL,
             why TEXT NOT NULL, at INTEGER NOT NULL, seen_at INTEGER NOT NULL, PRIMARY KEY (source, key));";
    conn.execute_batch(&sql.replace("steward_", prefix)).unwrap();
}

/// Set a database at the latest version back to `version`, for a test of a later migration: the
/// tables dropped since are there again (`tables_before_judging_went`), under the names of then.
pub(super) fn rewind(conn: &Connection, version: u32) {
    let has_pages: bool = conn
        .query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('steward_messages') WHERE name = 'pages'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let has_places: bool = conn
        .query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('steward_items') WHERE name = 'place'", [], |r| r.get(0))
        .unwrap();
    let has = |table: &str, column: &str| -> bool {
        conn.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info(?1) WHERE name = ?2",
            rusqlite::params![table, column],
            |r| r.get(0),
        )
        .unwrap()
    };
    if version < 128 && has("runs", "lead_read_to") {
        conn.execute_batch("ALTER TABLE runs DROP COLUMN lead_read_to;").unwrap();
    }
    if version < 124 {
        conn.execute_batch("DROP INDEX IF EXISTS steward_follow_ups_consolidation;").unwrap();
        for column in ["consolidation", "detail"] {
            if has("steward_follow_ups", column) {
                conn.execute_batch(&format!("ALTER TABLE steward_follow_ups DROP COLUMN {column};")).unwrap();
            }
        }
    }
    if version < 123 {
        for (table, column) in [
            ("steward_follow_ups", "source"),
            ("steward_follow_ups", "sent_to"),
            ("steward_dispatches", "source"),
            ("steward_dispatches", "follow_up"),
        ] {
            if has(table, column) {
                conn.execute_batch(&format!("ALTER TABLE {table} DROP COLUMN {column};")).unwrap();
            }
        }
    }
    if version < 120 {
        before_employee_versions(conn);
    }
    if version < 114 {
        conn.execute("UPDATE configs SET id = 'steward' WHERE kind = 'steward' AND id = 'app'", []).unwrap();
    }
    if version < 112 && has_places {
        conn.execute_batch(
            "ALTER TABLE steward_items DROP COLUMN place_kind; ALTER TABLE steward_items DROP COLUMN place;",
        )
        .unwrap();
    }
    if version < 111 {
        conn.execute("UPDATE configs SET id = 'settings' WHERE kind IN ('code_mode', 'library_settings')", []).unwrap();
    }
    if version < 110 {
        conn.execute_batch(
            "DROP INDEX runs_dispatch_key;
             CREATE UNIQUE INDEX runs_dispatch_key ON runs (json_extract(snapshot, '$.team.id'), dispatch_key)
               WHERE dispatch_key IS NOT NULL;",
        )
        .unwrap();
    }
    if version < 109 {
        conn.execute(
            "UPDATE configs SET data = json_set(data, '$.status', 'ok') WHERE kind = 'agent' AND data ->> '$.status' = 'outdated'",
            [],
        )
        .unwrap();
    }
    if version < 108 {
        conn.execute("UPDATE configs SET data = json_remove(data, '$.updateError') WHERE kind = 'library_source'", [])
            .unwrap();
    }
    if version < 107 {
        before_inbox_runs(conn);
    }
    if version < 106 && has_pages {
        conn.execute_batch("ALTER TABLE steward_messages DROP COLUMN pages;").unwrap();
    }
    if version < 103 {
        conn.execute_batch("ALTER TABLE memories DROP COLUMN basis; ALTER TABLE memory_revisions DROP COLUMN basis;")
            .unwrap();
    }
    if version < 98 {
        before_record_ids(conn);
    }
    if version < 97 {
        before_solos(conn);
    }
    if version < 96 {
        before_employee_fields(conn);
    }
    if version < 95 {
        before_run_records(conn);
    }
    if version < 93 {
        before_steward_names(conn);
    }
    if version < 92 {
        conn.execute_batch("ALTER TABLE attempts RENAME COLUMN agent TO runtime;").unwrap();
    }
    if version < 91 {
        before_subtasks(conn);
    }
    if version < 89 {
        conn.execute_batch(
            "ALTER TABLE attempts RENAME COLUMN member TO agent;
             ALTER TABLE events RENAME COLUMN to_member TO to_agent;",
        )
        .unwrap();
    }
    if version < 88 {
        before_teams(conn);
    }
    if version < 87 {
        conn.execute_batch("ALTER TABLE attempts RENAME COLUMN workdir TO workspace;").unwrap();
    }
    if version < 86 {
        before_employees(conn);
    }
    if version < 77 {
        conn.execute_batch("ALTER TABLE outputs RENAME TO artifacts;").unwrap();
    }
    if version < 75 {
        let assistant: bool = conn
            .query_row(
                "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'assistant_items'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        tables_before_judging_went(conn, if assistant { "assistant_" } else { "steward_" });
    }
    conn.pragma_update(None, "user_version", version).unwrap();
}

/// Undo version 120 on a database at the latest version: no digital employee has versions, and
/// no member of a run or a Solo records the one it was made from.
fn before_employee_versions(conn: &Connection) {
    conn.execute_batch("DROP TABLE IF EXISTS employee_revisions;").unwrap();
    for table in ["runs", "solos"] {
        let there: bool = conn
            .query_row("SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = ?1", [table], |r| {
                r.get(0)
            })
            .unwrap();
        let snapshot: bool = conn
            .query_row(
                &format!("SELECT COUNT(*) > 0 FROM pragma_table_info('{table}') WHERE name = 'snapshot'"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        if !there || !snapshot {
            continue;
        }
        let rows: Vec<(String, String)> = conn
            .prepare(&format!("SELECT id, snapshot FROM {table}"))
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        for (id, snapshot) in rows {
            let Ok(mut snapshot) = serde_json::from_str::<Value>(&snapshot) else { continue };
            for m in snapshot.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
                if let Some(m) = m.as_object_mut() {
                    m.remove("employeeVersion");
                }
            }
            conn.execute(&format!("UPDATE {table} SET snapshot = ?1 WHERE id = ?2"), params![snapshot.to_string(), id])
                .unwrap();
        }
    }
}

/// Undo version 107 on a database at the latest version: the inbox's marks are a snooze time and
/// an `ignored` flag again, with no run. A database undone already is left as it is.
pub(super) fn before_inbox_runs(conn: &Connection) {
    let undone: bool = conn
        .query_row("SELECT COUNT(*) = 0 FROM pragma_table_info('inbox_marks') WHERE name = 'run'", [], |r| r.get(0))
        .unwrap();
    if undone {
        return;
    }
    conn.execute_batch(
        "CREATE TABLE inbox_marks_old (key TEXT PRIMARY KEY, snoozed_until INTEGER, ignored INTEGER NOT NULL DEFAULT 0);
         INSERT INTO inbox_marks_old SELECT key, snoozed_until, state = 'ignored' FROM inbox_marks;
         DROP TABLE inbox_marks;
         ALTER TABLE inbox_marks_old RENAME TO inbox_marks;",
    )
    .unwrap();
}

/// Undo version 98 on a database at the latest version: the columns naming the run or Solo of an
/// event, a command, a memory and a memory's version are `run_id` again. A database undone already
/// is left as it is.
fn before_record_ids(conn: &Connection) {
    for table in ["events", "commands", "memories", "memory_revisions"] {
        let renamed: bool = conn
            .query_row(
                &format!("SELECT COUNT(*) > 0 FROM pragma_table_info('{table}') WHERE name = 'record_id'"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        if renamed {
            conn.execute_batch(&format!("ALTER TABLE {table} RENAME COLUMN record_id TO run_id;")).unwrap();
        }
    }
}

/// Undo version 97 on a database at the latest version, for a test of an earlier migration: a chat,
/// a Loop's session and a consolidation are runs again (`runs.kind`, `goal` for their title), the
/// events say no owner, and a Loop names its session `run`. A test that puts in runs of a kind
/// calls it before it does; a database undone already is left as it is.
pub(super) fn before_solos(conn: &Connection) {
    let undone: bool = conn
        .query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('runs') WHERE name = 'kind'", [], |r| r.get(0))
        .unwrap();
    if undone {
        return;
    }
    before_record_ids(conn);
    conn.execute_batch(
        "ALTER TABLE runs ADD COLUMN kind TEXT NOT NULL DEFAULT 'goal';
         INSERT INTO runs (id, goal, workdir, snapshot, status, created_at, kind)
           SELECT id, title, workdir, snapshot, status, created_at, kind FROM solos;
         DROP TABLE solos;
         DROP INDEX runs_listed;
         CREATE INDEX runs_listed ON runs (kind, created_at, id);
         ALTER TABLE events DROP COLUMN owner;
         UPDATE configs SET data = json_remove(json_set(data, '$.run', json_extract(data, '$.solo')), '$.solo')
           WHERE kind = 'loop' AND json_extract(data, '$.solo') IS NOT NULL;",
    )
    .unwrap();
}

/// The fields version 96 renamed in each digital employee and in the members of each run's
/// snapshot, under their names of before: `desc`, `init` and `hires`.
fn before_employee_fields(conn: &Connection) {
    let back = |o: &mut Map<String, Value>| {
        for (new, old) in [("duty", "desc"), ("initials", "init"), ("proposeEmployees", "hires")] {
            if let Some(v) = o.remove(new) {
                o.insert(old.into(), v);
            }
        }
    };
    let rows = |sql: &str| -> Vec<(String, String)> {
        conn.prepare(sql).unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    };
    for (id, data) in rows("SELECT id, data FROM configs WHERE kind = 'employee'") {
        let mut e: Value = serde_json::from_str(&data).unwrap();
        let Some(o) = e.as_object_mut() else { continue };
        back(o);
        if let Some(seed) = o.get_mut("seed").and_then(Value::as_object_mut)
            && let Some(v) = seed.remove("duty")
        {
            seed.insert("desc".into(), v);
        }
        conn.execute("UPDATE configs SET data = ?1 WHERE kind = 'employee' AND id = ?2", params![e.to_string(), id])
            .unwrap();
    }
    for (id, snapshot) in rows("SELECT id, snapshot FROM runs") {
        let mut snapshot: Value = serde_json::from_str(&snapshot).unwrap();
        for m in snapshot.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(m) = m.as_object_mut() {
                back(m);
            }
        }
        conn.execute("UPDATE runs SET snapshot = ?1 WHERE id = ?2", params![snapshot.to_string(), id]).unwrap();
    }
}

/// The columns version 95 renamed in `runs`, under their names of before, `cwd` and `config`, with
/// the dispatch key's index of then: what the versions before it read. The data a test puts in is
/// of its own version's shape, and its folders are the test's to place.
pub(super) fn before_run_records(conn: &Connection) {
    conn.execute_batch(
        "DROP INDEX IF EXISTS runs_dispatch_key;
         ALTER TABLE runs RENAME COLUMN workdir TO cwd;
         ALTER TABLE runs RENAME COLUMN snapshot TO config;
         CREATE UNIQUE INDEX runs_dispatch_key ON runs (json_extract(config, '$.team.id'), dispatch_key)
           WHERE dispatch_key IS NOT NULL;",
    )
    .unwrap();
}

/// The columns version 91 renamed `subtask`, under their name of before, `task`.
pub(super) fn before_subtasks(conn: &Connection) {
    for table in ["attempts", "events", "outputs", "verifications"] {
        conn.execute_batch(&format!("ALTER TABLE {table} RENAME COLUMN subtask TO task;")).unwrap();
    }
}

/// Undo version 93 on a database at the latest version, for a test of an earlier migration: the
/// steward's tables, their run columns and indexes, the values it keeps and its settings take the
/// names they had then. A database undone already (its activity table under its old name) is left
/// as it is, so `before_steward` can undo it first and `rewind` again.
pub(super) fn before_steward_names(conn: &Connection) {
    let has: bool = conn
        .query_row(
            "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'steward_activity'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    if !has {
        return;
    }
    conn.execute_batch(
        "DROP INDEX steward_wechat_outbox_kind;
         DROP INDEX steward_dispatches_run_id;
         DROP INDEX steward_activity_at;
         ALTER TABLE steward_dispatches RENAME COLUMN run_id TO run;
         ALTER TABLE steward_follow_ups RENAME COLUMN run_id TO run;
         ALTER TABLE steward_team_messages RENAME COLUMN run_id TO run;
         ALTER TABLE steward_wechat RENAME TO steward_weixin;
         ALTER TABLE steward_wechat_outbox RENAME TO steward_weixin_outbox;
         ALTER TABLE steward_wechat_seen RENAME TO steward_weixin_seen;
         ALTER TABLE steward_dispatches RENAME TO steward_delegations;
         ALTER TABLE steward_team_messages RENAME TO steward_team_notes;
         ALTER TABLE steward_activity RENAME TO steward_log;
         ALTER TABLE steward_conversation RENAME TO steward_context;
         CREATE INDEX steward_weixin_outbox_kind ON steward_weixin_outbox (kind, outcome);
         CREATE INDEX steward_delegations_run ON steward_delegations (run);
         CREATE INDEX steward_log_at ON steward_log (at);
         UPDATE steward_messages SET via = 'weixin' WHERE via = 'wechat';
         UPDATE steward_delegations SET via = 'weixin' WHERE via = 'wechat';
         UPDATE steward_log SET kind = 'delegated' WHERE kind = 'dispatched';
         UPDATE steward_log SET kind = 'reviewed' WHERE kind = 'revisited';
         UPDATE steward_log
           SET data = json_remove(json_set(data, '$.delegation', json_extract(data, '$.dispatch')), '$.dispatch')
           WHERE kind IN ('delegated', 'drafted') AND json_type(data, '$.dispatch') IS NOT NULL;
         UPDATE steward_suggestions SET state = 'accepted' WHERE state = 'adopted';
         UPDATE steward_items SET key = 'janus:teams:' || substr(key, length('janus:runs:') + 1)
           WHERE key LIKE 'janus:runs:%';",
    )
    .unwrap();
    let rows: Vec<(String, String, String)> = conn
        .prepare("SELECT kind, id, data FROM configs WHERE kind IN ('steward', 'steward_source')")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for (kind, id, data) in rows {
        let mut v: Value = serde_json::from_str(&data).unwrap();
        let Some(o) = v.as_object_mut() else { continue };
        if let Some(on) = o.remove("briefWechat") {
            o.insert("briefWeixin".into(), on);
        }
        for r in o.get_mut("janus").and_then(Value::as_array_mut).into_iter().flatten() {
            if r == "runs" {
                *r = json!("teams");
            }
        }
        conn.execute("UPDATE configs SET data = ?1 WHERE kind = ?2 AND id = ?3", params![v.to_string(), kind, id])
            .unwrap();
    }
}

/// Undo version 88 on a database at the latest version, for a test of an earlier migration: a team
/// is a `workspace` again, in its records, its Loops, the runs' snapshots, the notes, the steward's
/// drafts and the queued runs' events, with the indexes of then.
pub(super) fn before_teams(conn: &Connection) {
    let rows = |sql: &str| -> Vec<(String, String)> {
        conn.prepare(sql).unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    };
    let back = |data: &str| -> String {
        let mut v: Value = serde_json::from_str(data).unwrap();
        // A run's members were its `team` before version 81: only a team, never a list, goes back.
        if let Some(o) = v.as_object_mut()
            && o.get("team").is_some_and(|t| !t.is_array())
            && let Some(t) = o.remove("team")
        {
            o.insert("workspace".into(), t);
        }
        v.to_string()
    };
    for (id, data) in rows("SELECT id, data FROM configs WHERE kind = 'loop'") {
        conn.execute("UPDATE configs SET data = ?1 WHERE kind = 'loop' AND id = ?2", params![back(&data), id]).unwrap();
    }
    for (id, config) in rows("SELECT id, config FROM runs") {
        conn.execute("UPDATE runs SET config = ?1 WHERE id = ?2", params![back(&config), id]).unwrap();
    }
    conn.execute_batch(
        "UPDATE configs SET kind = 'workspace' WHERE kind = 'team';
         DROP INDEX IF EXISTS runs_dispatch_key;
         CREATE UNIQUE INDEX runs_dispatch_key ON runs (json_extract(config, '$.workspace.id'), dispatch_key)
           WHERE dispatch_key IS NOT NULL;
         DROP INDEX IF EXISTS memories_team;
         DROP INDEX IF EXISTS memory_revisions_team;
         UPDATE events SET data = json_remove(json_set(data, '$.workspace', json_extract(data, '$.team')), '$.team')
           WHERE type = 'run.queued' AND json_type(data, '$.team') IS NOT NULL;",
    )
    .unwrap();
    // A test may have put the steward's tables back under the assistant's names already.
    for table in ["memories", "memory_revisions", "steward_delegations", "assistant_delegations"] {
        let has: bool = conn
            .query_row("SELECT COUNT(*) > 0 FROM pragma_table_info(?1) WHERE name = 'team'", [table], |r| r.get(0))
            .unwrap();
        if has {
            conn.execute_batch(&format!("ALTER TABLE {table} RENAME COLUMN team TO workspace;")).unwrap();
        }
    }
    conn.execute_batch(
        "CREATE INDEX memories_workspace ON memories (workspace, updated_at);
         CREATE INDEX memory_revisions_workspace ON memory_revisions (workspace, change);",
    )
    .unwrap();
}

/// Undo version 86 on a database at the latest version, for a test of an earlier migration: a
/// digital employee is a `role` again, in its records, the members of workspaces and of runs, and
/// the events that name one. The pictures' folder is the test's to place.
fn before_employees(conn: &Connection) {
    let rename = |o: &mut Map<String, Value>, new: &str, old: &str| {
        if let Some(v) = o.remove(new) {
            o.insert(old.into(), v);
        }
    };
    let roles = |ws: &mut Value| {
        for m in ws.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(m) = m.as_object_mut() {
                rename(m, "employee", "role");
            }
        }
    };
    conn.execute("UPDATE configs SET kind = 'role' WHERE kind = 'employee'", []).unwrap();
    let rows = |sql: &str| -> Vec<(String, String)> {
        conn.prepare(sql).unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    };
    for (id, data) in rows("SELECT id, data FROM configs WHERE kind = 'workspace'") {
        let mut ws: Value = serde_json::from_str(&data).unwrap();
        roles(&mut ws);
        conn.execute("UPDATE configs SET data = ?1 WHERE kind = 'workspace' AND id = ?2", params![ws.to_string(), id])
            .unwrap();
    }
    for (id, config) in rows("SELECT id, config FROM runs") {
        let mut config: Value = serde_json::from_str(&config).unwrap();
        if let Some(ws) = config.get_mut("workspace") {
            roles(ws);
        }
        for m in config.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
            let Some(m) = m.as_object_mut() else { continue };
            rename(m, "employee_id", "role_id");
            rename(m, "employee_prompt", "role_prompt");
        }
        if config["chat"]["with"] == "employee" {
            config["chat"]["with"] = json!("role");
        }
        conn.execute("UPDATE runs SET config = ?1 WHERE id = ?2", params![config.to_string(), id]).unwrap();
    }
    conn.execute_batch(
        "UPDATE events SET type = 'roles.' || substr(type, length('employees.') + 1) WHERE type LIKE 'employees.%';
         UPDATE events SET data = json_remove(json_set(data, '$.roles', json_extract(data, '$.employees')), '$.employees')
           WHERE type = 'roles.created' AND json_type(data, '$.employees') IS NOT NULL;
         UPDATE events SET data = json_remove(json_set(data, '$.role', json_extract(data, '$.employee')), '$.employee')
           WHERE type = 'run.created' AND json_type(data, '$.employee') IS NOT NULL;
         UPDATE events SET data = json_set(data, '$.chat.with', 'role')
           WHERE type = 'run.created' AND json_extract(data, '$.chat.with') = 'employee';",
    )
    .unwrap();
}

/// Undo version 53 on a database at the latest version, for a test of an earlier migration: the
/// steward's tables, settings and sources take the assistant's names they had then.
fn before_steward(conn: &Connection) {
    // The full-text index of the items came at version 101 (its own tables are renamed with it).
    conn.execute_batch("DROP TABLE IF EXISTS steward_items_terms;").unwrap();
    before_steward_names(conn);
    let named = |kind: &str| -> Vec<(String, Option<String>)> {
        conn.prepare("SELECT name, sql FROM sqlite_master WHERE type = ?1 AND name LIKE 'steward\\_%' ESCAPE '\\'")
            .unwrap()
            .query_map([kind], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    };
    let indexes = named("index");
    for (name, _) in &indexes {
        conn.execute_batch(&format!("DROP INDEX \"{name}\";")).unwrap();
    }
    for (name, _) in named("table") {
        conn.execute_batch(&format!(
            "ALTER TABLE \"{name}\" RENAME TO \"{}\";",
            name.replacen("steward_", "assistant_", 1)
        ))
        .unwrap();
    }
    for (_, sql) in indexes {
        conn.execute_batch(&sql.unwrap().replace("steward_", "assistant_")).unwrap();
    }
    conn.execute_batch(
        "UPDATE configs SET kind = 'assistant', id = 'assistant' WHERE kind = 'steward';
         UPDATE configs SET kind = 'assistant_source' WHERE kind = 'steward_source';",
    )
    .unwrap();
    tables_before_judging_went(conn, "assistant_");
}

#[test]
fn versions_count_up_from_one() {
    for (i, m) in MIGRATIONS.iter().enumerate() {
        assert_eq!(m.version as usize, i + 1, "{}", m.name);
        assert!(!m.name.is_empty() && !m.steps.is_empty());
        for step in m.steps {
            if let Step::UndoneBy(later) = step {
                assert!(*later > m.version && MIGRATIONS.iter().any(|n| n.version == *later), "{}", m.name);
                assert_eq!(undone_by(m.version), Some(*later));
            }
        }
    }
}

#[test]
fn a_new_database_starts_at_the_latest_version_without_a_backup() {
    let path = temp_path("fresh");
    let (db, report) = open(&path).unwrap();
    assert_eq!((report.from, report.to, db.data_version().unwrap()), (0, latest(), latest()));
    assert!(report.backup.is_none(), "nothing to back up");
    assert!(!home_of(&path).join("backups").exists());
}

/// What 2026.11.18 wrote reaches the latest shape: the role label is gone from roles and run
/// members, default roles know their origin, the custom command agent is gone, everything else
/// is as it was.
#[test]
fn old_data_upgrades_with_a_backup_and_ends_in_the_latest_shape() {
    let path = old_database("old");
    let before = Connection::open(&path).unwrap();
    let workspace_before: String =
        before.query_row("SELECT data FROM configs WHERE kind = 'workspace'", [], |r| r.get(0)).unwrap();
    // A past run whose members ran on a custom command agent.
    before
        .execute("UPDATE runs SET config = replace(config, '\"kind\": \"claude\"', '\"kind\": \"custom\"') WHERE id = 'run-old'", [])
        .unwrap();
    drop(before);

    let (_db, report) = open(&path).unwrap();
    assert_eq!((report.from, report.to), (0, latest()));
    let backup = report.backup.expect("a backup before upgrading");
    assert!(backup.exists() && backup.file_name().unwrap().to_string_lossy().starts_with("janus-v0-"));
    assert_eq!(report.applied.iter().map(|a| a.0).collect::<Vec<_>>(), (1..=latest()).collect::<Vec<_>>());

    let conn = Connection::open(&path).unwrap();
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new(), "every object has the latest shape");
    let custom: String = conn
        .query_row("SELECT id FROM configs WHERE kind = 'employee' AND data LIKE '%测试员%'", [], |r| r.get(0))
        .unwrap();
    let custom = config(&conn, "employee", &custom);
    assert!(custom.get("role").is_none() && custom.get("seed").is_none() && custom["prompt"] == "只写测试");
    // Version 9: the custom command agent is gone, and the role bound to it is unbound.
    assert_eq!(custom["agent"], "", "the role is left without an agent");
    let agents: Vec<String> = conn
        .prepare("SELECT id FROM configs WHERE kind = 'agent'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(agents, ["claude"], "only the Claude Code agent is left");
    let workspace_after: String =
        conn.query_row("SELECT data FROM configs WHERE kind = 'team'", [], |r| r.get(0)).unwrap();
    // Version 17 renames the default roles it names, version 82 a collaborator's `slots` to
    // `clones`, version 85 its `brief` to `sharedContext`, version 86 each member's `role` to
    // `employee`, version 88 its kind to `team`, version 102 adds `aboutYou` and version 117
    // `readCommits`; nothing else in it changes.
    let mut expected: Value = serde_json::from_str(&workspace_before).unwrap();
    expected["lead"] = json!("zhang-yiming");
    for (i, m) in expected["members"].as_array_mut().unwrap().iter_mut().enumerate() {
        let m = m.as_object_mut().unwrap();
        let then = m.remove("role").expect("the old data names each member's role");
        let now = ["zhang-yiming", "qiu-bojun", "lei-jun"].get(i).map_or(then, |now| json!(now));
        m.insert("employee".into(), now);
    }
    let tester = expected["members"][3].as_object_mut().unwrap();
    let clones = tester.remove("slots").expect("the old data gives its tester two slots");
    tester.insert("clones".into(), clones);
    let shared_context =
        expected.as_object_mut().unwrap().remove("brief").expect("the old data has its shared context");
    expected["sharedContext"] = shared_context;
    expected["aboutYou"] = json!(true);
    expected["readCommits"] = json!(true);
    assert_eq!(
        serde_json::from_str::<Value>(&workspace_after).unwrap(),
        expected,
        "the rest of the workspace is left alone"
    );
    let snapshot: Value = serde_json::from_str(
        &conn.query_row("SELECT snapshot FROM runs WHERE id = 'run-old'", [], |r| r.get::<_, String>(0)).unwrap(),
    )
    .unwrap();
    for m in snapshot["members"].as_array().unwrap() {
        assert!(m.get("role").is_none() && m.get("model_label").is_none() && m["employee"].is_string(), "{m}");
        assert_eq!(m["kind"], "claude", "a member that ran on a custom command reads as Claude Code: {m}");
    }
    let members: Vec<crate::engine::session::Member> = serde_json::from_value(snapshot["members"].clone())
        .unwrap_or_else(|e| panic!("the past run's team reads: {e}"));
    assert!(!members.is_empty() && members.iter().all(|m| m.employee_version.is_none()), "made before versions");
    // Version 120: every employee begins its history with what it is now, kept by the upgrade.
    let versions: Vec<(String, i64, String)> = conn
        .prepare("SELECT employee_id, version, editor FROM employee_revisions ORDER BY employee_id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let employees: i64 =
        conn.query_row("SELECT count(*) FROM configs WHERE kind = 'employee'", [], |r| r.get(0)).unwrap();
    assert_eq!(versions.len() as i64, employees);
    assert!(versions.iter().all(|(_, v, by)| *v == 1 && by == r#"{"kind":"migration"}"#), "{versions:?}");
    for id in ["zhang-yiming", "li-yanhong", "zhang-xiaolong", "qiu-bojun", "lei-jun", "friend", "recruiter"] {
        assert_eq!(config(&conn, "employee", id)["seed"]["id"], id, "{id} knows its origin");
    }
    drop(conn);

    // Opening again changes nothing and takes no second backup; a table a migration dropped
    // (the run leases) does not come back with the baseline.
    let (_db, again) = open(&path).unwrap();
    assert!(again.applied.is_empty() && again.backup.is_none());
    assert_eq!(std::fs::read_dir(backup.parent().unwrap()).unwrap().count(), 1);
    let leases: i64 = Connection::open(&path)
        .unwrap()
        .query_row("SELECT count(*) FROM sqlite_master WHERE name = 'leases'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(leases, 0);
}

#[test]
fn a_database_from_a_newer_janus_is_refused() {
    let path = temp_path("newer");
    open(&path).unwrap();
    Connection::open(&path).unwrap().pragma_update(None, "user_version", latest() + 1).unwrap();
    let err = open(&path).err().expect("refused").to_string();
    assert!(err.contains("更新的 Janus") && err.contains("backups"), "{err}");
}

#[test]
fn the_preview_leaves_the_database_alone() {
    let path = old_database("dry-run");
    let text = dry_run(&path, problems).unwrap();
    assert!(text.contains(&format!("数据版本 0 → {}", latest())) && text.contains("所有数据都符合"), "{text}");
    let conn = Connection::open(&path).unwrap();
    assert_eq!(conn.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0)).unwrap(), 0);
    assert!(!home_of(&path).join("backups").exists());
}

/// Field steps change only what they apply to, so running one again changes nothing.
#[test]
fn field_steps_apply_once() {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(BASELINE).unwrap();
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('workspace', 'w', ?1, 1)",
        params![json!({ "id": "w", "old": 1, "keep": true }).to_string()],
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    let steps = [
        Step::Add { at: Target::Config("workspace"), field: "limit", default: || json!(4) },
        Step::Add { at: Target::Config("workspace"), field: "keep", default: || json!(false) },
        Step::Drop { at: Target::Config("workspace"), field: "old" },
        Step::Drop { at: Target::Config("workspace"), field: "gone" },
        Step::Sql("CREATE TABLE extra (id TEXT)"),
    ];
    let changed: Vec<usize> = steps.iter().map(|s| apply(&tx, s, None).unwrap()).collect();
    assert_eq!(changed, [1, 0, 1, 0, 0], "an existing field keeps its value; a missing one is not dropped");
    let again: Vec<usize> = steps[..4].iter().map(|s| apply(&tx, s, None).unwrap()).collect();
    assert_eq!(again, [0, 0, 0, 0]);
    tx.commit().unwrap();
    let data: String = conn.query_row("SELECT data FROM configs WHERE id = 'w'", [], |r| r.get(0)).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&data).unwrap(), json!({ "id": "w", "keep": true, "limit": 4 }));
}

/// A fresh home opened the way the service opens it holds only the database, which names no path
/// in its home and is the one `testdata/schema.sql` writes out: the template a test's database is
/// copied from (`janus_store::testkit::db`). A new migration changes it: refresh the file with
/// `just data-shape`. The few rows a migration writes on a fresh database carry the time it ran,
/// which is not compared (`without_times`).
#[test]
fn a_fresh_database_is_the_written_out_schema() {
    let home = janus_base::testkit::scratch::dir("migrate-schema");
    let layout = Layout::new(&home);
    let (db, _) = super::open(&layout).unwrap();
    let dumped = janus_store::dump::dump(&db.conn()).unwrap();
    drop(db);
    assert_eq!(files(&home, &home), ["data/janus.db"], "opening a new database leaves only the database");
    let bytes = std::fs::read(layout.db()).unwrap();
    let home_path = home.to_string_lossy();
    assert!(
        !bytes.windows(home_path.len()).any(|w| w == home_path.as_bytes()),
        "a new database names no path in its home"
    );
    let dumped = without_times(&dumped);
    assert_eq!(dumped, without_times(&schema().unwrap()), "a database in a home and one in memory end up alike");
    let recorded = std::fs::read_to_string(janus_store::testkit::schema_path()).unwrap();
    assert!(dumped == without_times(&recorded), "新数据库的结构变了：运行 just data-shape 更新 testdata/schema.sql。");
}

/// `sql` with every time in milliseconds (a number of 13 digits) written `<ms>`.
fn without_times(sql: &str) -> String {
    let (mut out, mut digits) = (String::new(), String::new());
    for c in sql.chars().chain(['\n']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        out.push_str(if digits.len() == 13 { "<ms>" } else { &digits });
        digits.clear();
        out.push(c);
    }
    out.pop();
    out
}

/// Every file under `dir`, as a path relative to `root`.
fn files(root: &Path, dir: &Path) -> Vec<String> {
    let mut out = vec![];
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(files(root, &path));
        } else {
            out.push(path.strip_prefix(root).unwrap().to_string_lossy().into_owned());
        }
    }
    out.sort();
    out
}

/// The registered shapes and the tables match `testdata/data_shape.json`. A change to either is a
/// change of stored data: add a migration, then refresh the file with `just data-shape`.
#[test]
fn the_data_shape_matches_its_snapshot() {
    let recorded: Value = serde_json::from_str(include_str!("../../../../testdata/data_shape.json")).unwrap();
    let now = crate::app::data_shape::snapshot().unwrap();
    if recorded == now {
        return;
    }
    if recorded["dataVersion"] == now["dataVersion"] {
        panic!(
            "存储的数据结构变了，但没有新的迁移。在 backend/src/store/migrations/mod.rs 的 MIGRATIONS 末尾加一条迁移，让旧数据变成新的结构，再运行 just data-shape 更新 testdata/data_shape.json。"
        );
    }
    panic!("有新的迁移：运行 just data-shape 更新 testdata/data_shape.json。");
}
