//! A database written out as the SQL that builds it again: what `testdata/schema.sql` holds, the
//! database a fresh Janus ends up with, from which a test's database is made (`testkit::db`)
//! without running the migrations.

use anyhow::Result;
use rusqlite::Connection;
use rusqlite::types::ValueRef;
use std::fmt::Write;

/// The schema, rows and data version of the database on `conn`, as SQL run in one transaction:
/// the tables, views, indexes and triggers in the order they were made, then each table's rows in
/// rowid order, then `PRAGMA user_version`. SQLite's own tables and the tables a virtual table
/// keeps for itself are made again by the statements that made them; a virtual table with rows
/// is refused, as its rows are not written out.
pub fn dump(conn: &Connection) -> Result<String> {
    let objects: Vec<(String, String, String)> = conn
        .prepare(
            "SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'
             ORDER BY CASE type WHEN 'table' THEN 0 WHEN 'view' THEN 1 WHEN 'index' THEN 2 ELSE 3 END, rowid",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let is_virtual = |sql: &str| sql.starts_with("CREATE VIRTUAL TABLE");
    let virtuals: Vec<&str> =
        objects.iter().filter(|(_, _, sql)| is_virtual(sql)).map(|(_, name, _)| name.as_str()).collect();
    let own = |name: &str| virtuals.iter().any(|v| name.strip_prefix(v).is_some_and(|rest| rest.starts_with('_')));
    let mut out = String::from("BEGIN TRANSACTION;\n");
    let mut tables = vec![];
    for (ty, name, sql) in &objects {
        if own(name) {
            continue;
        }
        writeln!(out, "{sql};")?;
        if ty == "table" {
            tables.push((name.as_str(), is_virtual(sql), sql.contains("WITHOUT ROWID")));
        }
    }
    for (table, virtual_table, without_rowid) in tables {
        let quoted = format!("\"{}\"", table.replace('"', "\"\""));
        if virtual_table {
            let n: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {quoted}"), [], |r| r.get(0))?;
            anyhow::ensure!(n == 0, "虚拟表 {table} 有 {n} 行，写不出来");
            continue;
        }
        let order = if without_rowid { "" } else { " ORDER BY rowid" };
        let mut stmt = conn.prepare(&format!("SELECT * FROM {quoted}{order}"))?;
        let columns = stmt.column_count();
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let values: Vec<String> =
                (0..columns).map(|i| row.get_ref(i).map(literal)).collect::<rusqlite::Result<_>>()?;
            writeln!(out, "INSERT INTO {quoted} VALUES({});", values.join(","))?;
        }
    }
    let sequences: Vec<(String, i64)> = match conn.prepare("SELECT name, seq FROM sqlite_sequence ORDER BY name") {
        Ok(mut stmt) => stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?,
        Err(_) => vec![],
    };
    // The rows above moved the sequences on as they went in; they are set to what they were.
    if !sequences.is_empty() {
        out.push_str("DELETE FROM sqlite_sequence;\n");
    }
    for (name, seq) in sequences {
        writeln!(out, "INSERT INTO sqlite_sequence VALUES({},{seq});", literal(ValueRef::Text(name.as_bytes())))?;
    }
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    writeln!(out, "PRAGMA user_version = {version};\nCOMMIT;")?;
    Ok(out)
}

/// A value as an SQL literal.
fn literal(v: ValueRef<'_>) -> String {
    match v {
        ValueRef::Null => "NULL".into(),
        ValueRef::Integer(i) => i.to_string(),
        ValueRef::Real(f) => format!("{f:?}"),
        ValueRef::Text(t) => format!("'{}'", String::from_utf8_lossy(t).replace('\'', "''")),
        ValueRef::Blob(b) => format!("X'{}'", janus_base::util::hex(b)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database built from its dump dumps the same: schema, rows of every kind of value, the
    /// sequence of an autoincrement table and the data version; a full-text index is made again
    /// without its own tables written out.
    #[test]
    fn a_dump_builds_the_same_database() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE t (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, n REAL, b BLOB);
             CREATE INDEX t_name ON t (name);
             CREATE TABLE k (key TEXT PRIMARY KEY, v TEXT) WITHOUT ROWID;
             CREATE VIRTUAL TABLE f USING fts5 (body);
             CREATE TRIGGER t_gone AFTER DELETE ON t BEGIN DELETE FROM k WHERE key = old.name; END;
             INSERT INTO t (name, n, b) VALUES ('it''s', 1.5, X'00ff'), (NULL, NULL, NULL);
             INSERT INTO k VALUES ('a', '中文');
             PRAGMA user_version = 7;",
        )
        .unwrap();
        let first = dump(&conn).unwrap();
        assert!(!first.contains("f_data"), "the index's own tables are not written out: {first}");
        let again = Connection::open_in_memory().unwrap();
        again.execute_batch(&first).unwrap();
        assert_eq!(dump(&again).unwrap(), first);
        conn.execute("INSERT INTO f (body) VALUES ('x')", []).unwrap();
        assert!(dump(&conn).is_err(), "a full-text index with rows is refused");
    }
}
