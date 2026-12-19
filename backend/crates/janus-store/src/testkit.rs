//! The database a test starts from when it only needs one at this build's data version: a copy of
//! a template this test process builds once from `testdata/schema.sql`, the database a fresh Janus
//! ends up with (`dump`), so no test runs the migrations to get one. Tests of what opening and
//! upgrading a database does open theirs with the migrations.

use crate::{Check, Db};
use janus_base::layout::Layout;
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The database of `layout` for a test, checking every setup object written with `check`: one
/// already there (a test opening its home again) opened as it is, otherwise a copy of this
/// process's template. A copy is a file of its own, opened with its own connection: no test
/// writes to another's database or to the template. Its commits do not wait for the disk: it is
/// thrown away, and pages written before it goes never reach the disk.
// @project-doc docs/operations/20261031-testing.md#test_db_template
pub fn db(layout: &Layout, check: Check) -> Db {
    let path = layout.db();
    if !["", "-wal", "-shm"].iter().any(|s| with_suffix(&path, s).exists()) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // A copy, never a link; on APFS a clone that shares the template's blocks until written.
        std::fs::copy(template(), &path).unwrap();
    }
    let (mut db, ()) = Db::open_with(layout, |_, _| Ok(())).unwrap();
    db.conn().execute_batch("PRAGMA synchronous = OFF;").unwrap();
    db.check = Some(check);
    db
}

/// Let go of the database, as a service that exits does: whatever this handle is still asked to
/// read or write afterwards fails. Tests stop an `App` this way before another starts over the
/// same home, which the real service's home lock allows only once the first has exited.
pub fn detach(db: &Db) {
    *db.conn() = Connection::open_in_memory().unwrap();
}

/// Where the database a fresh Janus ends up with is written out, read when a test process makes
/// its template (not compiled in, so a new migration rebuilds no package but the migrations' and
/// the service's).
pub fn schema_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/schema.sql")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(suffix);
    p.into()
}

/// This process's template: a database built from `schema.sql` in a home of its own, its log
/// checkpointed into the file and its connection closed before the first copy.
fn template() -> &'static Path {
    static TEMPLATE: OnceLock<PathBuf> = OnceLock::new();
    TEMPLATE.get_or_init(|| {
        let layout = Layout::new(janus_base::testkit::scratch::dir(".db-template"));
        let schema = std::fs::read_to_string(schema_path()).unwrap();
        let (db, ()) = Db::open_with(&layout, |conn, _| Ok(conn.execute_batch(&schema)?)).unwrap();
        db.conn().query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).unwrap();
        drop(db);
        layout.db()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    fn home(name: &str) -> Layout {
        Layout::new(janus_base::testkit::scratch::dir(&format!("db-template-{name}")))
    }

    fn open(layout: &Layout) -> Db {
        db(layout, |_, _| vec![])
    }

    fn notes(db: &Db) -> Vec<String> {
        db.rows("SELECT name FROM t ORDER BY name", [], |r| r.get(0)).unwrap()
    }

    /// A copy is the database `schema.sql` describes, at its data version.
    #[test]
    fn a_copy_is_the_written_out_database() {
        let db = open(&home("schema"));
        let schema = std::fs::read_to_string(schema_path()).unwrap();
        assert_eq!(crate::dump::dump(&db.conn()).unwrap(), schema);
    }

    /// Copies made at once are each a database of their own: written apart, one deleted while
    /// the others stay usable, each keeping WAL and foreign keys on.
    #[test]
    fn copies_made_together_are_written_apart() {
        let layouts: Vec<Layout> = (0..8).map(|i| home(&format!("together-{i}"))).collect();
        let dbs: Vec<Db> = std::thread::scope(|s| {
            let opening: Vec<_> = layouts.iter().map(|l| s.spawn(|| open(l))).collect();
            opening.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for (i, db) in dbs.iter().enumerate() {
            let conn = db.conn();
            let mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
            let fk: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
            assert_eq!((mode.as_str(), fk), ("wal", 1));
            conn.execute_batch("CREATE TABLE t (name TEXT)").unwrap();
            conn.execute("INSERT INTO t VALUES (?1)", params![format!("db{i}")]).unwrap();
        }
        let mut dbs = dbs.into_iter();
        drop(dbs.next());
        std::fs::remove_dir_all(layouts[0].home()).unwrap();
        for (i, db) in dbs.enumerate() {
            assert_eq!(notes(&db), [format!("db{}", i + 1)], "each copy holds only its own writes");
            db.conn().execute("INSERT INTO t VALUES ('more')", []).unwrap();
        }
        let fresh = open(&home("after"));
        let tables: Vec<String> =
            fresh.rows("SELECT name FROM sqlite_master WHERE name = 't'", [], |r| r.get(0)).unwrap();
        assert!(tables.is_empty(), "the template took none of the copies' writes");
    }

    /// A home opened again keeps its database, written or not yet checkpointed: it is never
    /// replaced by the template.
    #[test]
    fn a_database_already_there_is_opened_as_it_is() {
        let layout = home("again");
        let db = open(&layout);
        db.conn().execute_batch("CREATE TABLE t (name TEXT); INSERT INTO t VALUES ('kept')").unwrap();
        let again = open(&layout);
        assert_eq!(notes(&again), ["kept"], "opened while the first connection is still open");
        drop((db, again));
        assert_eq!(notes(&open(&layout)), ["kept"], "and after both closed");
    }

    /// A test's database refuses a setup object its check finds wrong.
    #[test]
    #[should_panic(expected = "不符合登记的数据结构")]
    fn a_write_the_check_refuses_fails_the_test() {
        let db = db(&home("checked"), |_, _| vec!["缺少字段 id".into()]);
        db.put_config(crate::ConfigKind::Meta, "m", &serde_json::json!({}), 1).unwrap();
    }
}
