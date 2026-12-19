//! The database a test starts from when it only needs one at this build's data version. Opening a
//! new database runs the baseline and every migration, each in its own transaction; a test process
//! does that once, into a template, and each test gets its own copy of it. Tests of what opening
//! and upgrading a database does (`migrations`) still open theirs with `Db::open`.

use super::Db;
use janus_base::layout::Layout;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

impl Db {
    /// The database of `layout` for a test: one already there (a test opening its home again)
    /// opened as it is, otherwise a copy of this process's template. A copy is a file of its own,
    /// opened with its own connection: no test writes to another's database or to the template.
    // @project-doc docs/operations/20261031-testing.md#test_db_template
    pub(crate) fn open_for_test(layout: &Layout) -> Db {
        let path = layout.db();
        if !["", "-wal", "-shm"].iter().any(|s| with_suffix(&path, s).exists()) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            // A copy, never a link; on APFS a clone that shares the template's blocks until written.
            std::fs::copy(template(), &path).unwrap();
            let (db, report) = Db::open(layout).unwrap();
            assert_eq!((report.from, report.applied.len()), (report.to, 0), "the template is at this build's version");
            return db;
        }
        Db::open(layout).unwrap().0
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(suffix);
    p.into()
}

/// This process's template: a database opened in a home of its own and upgraded the way Janus
/// does it, its log checkpointed into the file and its connection closed before the first copy.
fn template() -> &'static Path {
    static TEMPLATE: OnceLock<PathBuf> = OnceLock::new();
    TEMPLATE.get_or_init(|| {
        let home = janus_base::testkit::scratch::dir(".db-template");
        let layout = Layout::new(&home);
        let db = Db::open(&layout).unwrap().0;
        db.0.lock().unwrap().query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).unwrap();
        drop(db);
        // A copy carries the database only: a migration that left a file in the home, or wrote the
        // home's path into a row, would make each copy differ from a database Janus opens there.
        assert_eq!(files(&home, &home), ["data/janus.db"], "opening a new database leaves only the database");
        let bytes = std::fs::read(layout.db()).unwrap();
        let home_path = home.to_string_lossy();
        assert!(
            !bytes.windows(home_path.len()).any(|w| w == home_path.as_bytes()),
            "a new database names no path in its home"
        );
        layout.db()
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    fn home(name: &str) -> Layout {
        Layout::new(janus_base::testkit::scratch::dir(&format!("db-template-{name}")))
    }

    fn notes(db: &Db) -> Vec<String> {
        db.rows("SELECT name FROM t ORDER BY name", [], |r| r.get(0)).unwrap()
    }

    /// Copies made at once are each a database of their own: written apart, one deleted while
    /// the others stay usable, each keeping WAL and foreign keys on.
    #[test]
    fn copies_made_together_are_written_apart() {
        let layouts: Vec<Layout> = (0..8).map(|i| home(&format!("together-{i}"))).collect();
        let dbs: Vec<Db> = std::thread::scope(|s| {
            let opening: Vec<_> = layouts.iter().map(|l| s.spawn(|| Db::open_for_test(l))).collect();
            opening.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for (i, db) in dbs.iter().enumerate() {
            let conn = db.0.lock().unwrap();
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
            db.0.lock().unwrap().execute("INSERT INTO t VALUES ('more')", []).unwrap();
        }
        let fresh = Db::open_for_test(&home("after"));
        let tables: Vec<String> =
            fresh.rows("SELECT name FROM sqlite_master WHERE name = 't'", [], |r| r.get(0)).unwrap();
        assert!(tables.is_empty(), "the template took none of the copies' writes");
    }

    /// A home opened again keeps its database, written or not yet checkpointed: it is never
    /// replaced by the template.
    #[test]
    fn a_database_already_there_is_opened_as_it_is() {
        let layout = home("again");
        let db = Db::open_for_test(&layout);
        db.0.lock().unwrap().execute_batch("CREATE TABLE t (name TEXT); INSERT INTO t VALUES ('kept')").unwrap();
        let again = Db::open_for_test(&layout);
        assert_eq!(notes(&again), ["kept"], "opened while the first connection is still open");
        drop((db, again));
        assert_eq!(notes(&Db::open_for_test(&layout)), ["kept"], "and after both closed");
    }
}
