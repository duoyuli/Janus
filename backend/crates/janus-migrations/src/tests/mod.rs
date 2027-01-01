//! Data upgrade tests: old data reaches the latest shape, and a shape change cannot ship without
//! a migration.

use super::*;
use crate::testkit::*;
use janus_base::paths::Written;
use janus_model::record::LogOwner;
use janus_model::testkit::default_employees;
use serde_json::{Value, json};

// The upgrades of each area are in their own file under `migrations/tests/`; this file keeps the
// helpers and the checks of the whole: versions, backups, the data shape. A new migration's test
// goes into its area's file, or a new one.
mod acceptances;
mod agents;
mod calls;
mod employees;
mod issues;
mod runs;
mod settings;
mod steward;
mod usage;
mod verifications;

#[test]
fn versions_count_up_from_one() {
    for (i, m) in MIGRATIONS.iter().enumerate() {
        // Versions 177 to 186 were handed out to work done side by side; one it had no use for stays out.
        let next = i.checked_sub(1).map_or(1, |before| MIGRATIONS[before].version + 1);
        assert!(m.version == next || next > 176 && m.version > next && m.version <= 187, "{}", m.name);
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
    std::fs::create_dir_all(layout.db().parent().unwrap()).unwrap();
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
    let done = |copy: String| {
        upgrade_done(Some(&layout));
        copy
    };
    done(take(9));
    let (ten, eleven) = (done(take(10)), done(take(11)));
    assert_eq!(left(), [ten, eleven.clone()]);
    // The upgrade from 11 stops at 12, at each of three starts.
    take(12);
    take(12);
    let twelve = take(12);
    assert_eq!(left(), [eleven, twelve.clone()]);
    // A newer Janus gets it to 13, another to 14, each more than once: the copy from 12 stays.
    take(13);
    take(13);
    take(14);
    let fourteen = take(14);
    assert_eq!(left(), [twelve, fourteen.clone()]);
    // The person puts back a database older than that upgrade started from: a new upgrade.
    let eight = take(8);
    assert_eq!(left(), [fourteen, eight.clone()]);
    // Without its copy, the record of where the upgrade started says nothing.
    std::fs::remove_file(dir.join(eight)).unwrap();
    take(9);
    let ten = done(take(10));
    assert_eq!(left().len(), 2);
    assert!(left().contains(&ten));
}

/// An upgrade that stops at one version, then at a later one, then goes through, over several starts:
/// the copy from before all of it is there all along and after, with one other.
#[test]
fn the_copy_from_before_an_upgrade_outlives_its_failures() {
    let path = temp_path("backup-rounds");
    drop(open_db(&path).unwrap());
    let home = home_of(&path);
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 150);
    // What versions 151, 154 and 155 change, each held back by a trigger.
    conn.execute_batch(&format!(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('project_deletion', 'p', '{{}}', 0);
         INSERT INTO events (record_id, owner, seq, ts, type, actor, text) VALUES ('r', 'run', 1, 0, 'x', 'x', '{}');
         CREATE TRIGGER at151 BEFORE UPDATE ON configs WHEN NEW.kind = 'project_deletion' BEGIN SELECT RAISE(ABORT, 'at151'); END;
         CREATE TRIGGER at154 BEFORE INSERT ON configs WHEN NEW.kind = 'pinned_runtime' BEGIN SELECT RAISE(ABORT, 'at154'); END;
         CREATE TRIGGER at155 BEFORE UPDATE ON events BEGIN SELECT RAISE(ABORT, 'at155'); END;",
        home.at("work/consolidations/k").written()
    ))
    .unwrap();
    let runtime = home.join("cache/runtimes/claude");
    std::fs::create_dir_all(&runtime).unwrap();
    std::fs::write(runtime.join("pinned"), "1.0.0").unwrap();
    janus_base::sys::link("1.0.0", runtime.join("current")).unwrap();
    let backups = Layout::new(home).backups();
    std::fs::create_dir_all(&backups).unwrap();
    std::fs::write(backups.join("janus-v140-1.db"), "").unwrap();

    let versions = || -> Vec<String> {
        files(&backups, &backups).iter().map(|n| n.rsplit_once('-').unwrap().0.to_string()).collect()
    };
    for (stops_at, kept) in [
        ("at151", ["janus-v140", "janus-v150"]),
        ("at154", ["janus-v150", "janus-v153"]),
        ("at155", ["janus-v150", "janus-v154"]),
    ] {
        for _ in 0..3 {
            let err = format!("{:#}", open_db(&path).err().expect("stops"));
            assert!(err.contains(stops_at), "{err}");
            assert!(versions().contains(&"janus-v150".to_string()), "stopped {stops_at}: {:?}", versions());
        }
        assert_eq!(versions(), kept, "stopped {stops_at}");
        conn.execute_batch(&format!("DROP TRIGGER {stops_at}")).unwrap();
    }
    open_db(&path).unwrap();
    assert_eq!(versions(), ["janus-v150", "janus-v154"]);
    assert!(!Layout::new(home).upgrade_from().exists(), "the upgrade is over");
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
    let home_path = home.written();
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
            out.push(path.strip_prefix(root).unwrap().written());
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
