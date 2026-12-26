//! Data upgrade tests: old data reaches the latest shape, and a shape change cannot ship without
//! a migration.

use super::*;
use crate::testkit::*;
use janus_model::record::LogOwner;
use janus_model::testkit::default_employees;
use serde_json::{Value, json};

// The upgrades of each area are in their own file under `migrations/tests/`; this file keeps the
// helpers and the checks of the whole: versions, backups, the data shape. A new migration's test
// goes into its area's file, or a new one.
mod acceptances;
mod agents;
mod employees;
mod issues;
mod runs;
mod settings;
mod steward;
mod verifications;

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
    let (db, report) = open_db(&path).unwrap();
    assert_eq!((report.from, report.to, db.data_version().unwrap()), (0, latest(), latest()));
    assert!(report.backup.is_none(), "nothing to back up");
    assert!(!home_of(&path).join("backups").exists());
}

#[test]
fn a_database_from_a_newer_janus_is_refused() {
    let path = temp_path("newer");
    open_db(&path).unwrap();
    Connection::open(&path).unwrap().pragma_update(None, "user_version", latest() + 1).unwrap();
    let err = open_db(&path).err().expect("refused").to_string();
    assert!(err.contains("更新的 Janus") && err.contains("backups"), "{err}");
}

/// Upgrades keep the two newest copies of the database; what the person put beside them stays.
#[test]
fn only_the_two_newest_backups_are_kept() {
    let home = janus_base::testkit::scratch::dir("backups");
    let layout = Layout::new(&home);
    let dir = layout.backups();
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["mine.db", "janus.db", "before-trip.db.zip"] {
        std::fs::write(dir.join(name), "").unwrap();
    }
    let conn = Connection::open_in_memory().unwrap();
    let take = |version: u32| {
        // Told apart by when they were written.
        std::thread::sleep(std::time::Duration::from_millis(5));
        let path = backup(&conn, &layout, version).unwrap();
        path.file_name().unwrap().to_string_lossy().into_owned()
    };
    let left = || -> Vec<String> {
        let all = files(&dir, &dir).into_iter().filter(|n| n.starts_with("janus-v")).collect();
        assert_eq!(files(&dir, &dir).len() - 3, Vec::len(&all), "the person's three stay");
        all
    };
    take(9);
    let (ten, eleven) = (take(10), take(11));
    assert_eq!(left(), [ten, eleven.clone()]);
    // The upgrade from 11 stops at 12, at each of three starts.
    take(12);
    take(12);
    let twelve = take(12);
    assert_eq!(left(), [eleven, twelve]);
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
    let changed: Vec<usize> = steps.iter().map(|s| apply(&tx, s, &given(None)).unwrap()).collect();
    assert_eq!(changed, [1, 0, 1, 0, 0], "an existing field keeps its value; a missing one is not dropped");
    let again: Vec<usize> = steps[..4].iter().map(|s| apply(&tx, s, &given(None)).unwrap()).collect();
    assert_eq!(again, [0, 0, 0, 0]);
    tx.commit().unwrap();
    let data: String = conn.query_row("SELECT data FROM configs WHERE id = 'w'", [], |r| r.get(0)).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&data).unwrap(), json!({ "id": "w", "keep": true, "limit": 4 }));
}

/// A fresh home opened the way the service opens it holds only the database, which names no path
/// in its home and is the one `testdata/schema.sql` writes out: the template a test's database is
/// copied from (`janus_store::testkit::db`). A new migration changes it: refresh the file with
/// `just data-shape`. The few rows a migration writes on a fresh database carry the time it ran,
/// which the file writes as one fixed time (`fixed_times`).
#[test]
fn a_fresh_database_is_the_written_out_schema() {
    let home = janus_base::testkit::scratch::dir("migrate-schema");
    let layout = Layout::new(&home);
    let (db, _) = super::open(&layout, default_employees()).unwrap();
    let dumped = janus_store::dump::dump(&db.conn()).unwrap();
    drop(db);
    assert_eq!(files(&home, &home), ["data/janus.db"], "opening a new database leaves only the database");
    let bytes = std::fs::read(layout.db()).unwrap();
    let home_path = home.to_string_lossy();
    assert!(
        !bytes.windows(home_path.len()).any(|w| w == home_path.as_bytes()),
        "a new database names no path in its home"
    );
    let schema = schema(default_employees()).unwrap();
    assert_eq!(fixed_times(&dumped), schema, "a database in a home and one in memory end up alike");
    let recorded = std::fs::read_to_string(janus_store::testkit::schema_path()).unwrap();
    assert!(recorded == schema, "新数据库的结构变了：运行 just data-shape 更新 testdata/schema.sql。");
}

/// Only the times in rows are fixed: a 13-digit number in the schema stays.
#[test]
fn only_the_times_of_rows_are_fixed() {
    let sql =
        "CREATE TABLE t (a DEFAULT 1797723806531);\nINSERT INTO \"t\" VALUES(1797723806531,12,'x 1797723806000');\n";
    assert_eq!(
        fixed_times(sql),
        "CREATE TABLE t (a DEFAULT 1797723806531);\nINSERT INTO \"t\" VALUES(1767225600000,12,'x 1767225600000');\n"
    );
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

/// A row of a log: its kind, actor, subtask, attempt and data.
type Event = (&'static str, &'static str, Option<&'static str>, Option<i64>, Value);

/// A log in a database at version `from`, upgraded: every event left, with its seq.
fn upgraded(from: u32, name: &str, events: &[Event]) -> (Connection, Vec<janus_model::record::log::Event>) {
    let path = temp_path(name);
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, from);
    for (i, (kind, actor, subtask, attempt, data)) in events.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (record_id, seq, ts, type, actor, subtask, attempt, text, data, owner)
             VALUES ('r', ?1, 0, ?2, ?3, ?4, ?5, '', ?6, 'run')",
            params![i as i64 + 1, kind, actor, subtask, attempt, data.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let after = conn
        .prepare("SELECT seq, type, actor, subtask, attempt, text, data FROM events ORDER BY seq")
        .unwrap()
        .query_map([], |r| {
            Ok(janus_model::record::log::Event {
                record_id: "r".into(),
                owner: LogOwner::Run,
                seq: r.get(0)?,
                ts: 0,
                kind: r.get(1)?,
                actor: r.get(2)?,
                to: None,
                subtask: r.get(3)?,
                attempt: r.get(4)?,
                text: r.get(5)?,
                data: r.get::<_, Option<String>>(6)?.and_then(|d| serde_json::from_str(&d).ok()),
            })
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    (conn, after)
}
