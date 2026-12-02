//! The notifications macOS delivered: read from Notification Center's own database, which only a
//! process with Full Disk Access may open. Janus opens it read-only, reads the notifications of
//! the apps the person picked (none until they pick), and closes it; it never writes to it.
//!
//! The database (`~/Library/Group Containers/group.com.apple.usernoted/db2/db`) has a `record`
//! per notification, with its app (`app.identifier`, a bundle id), its delivery time (seconds
//! since 2001) and its content, a binary property list whose `req` holds the title (`titl`),
//! subtitle (`subt`) and body (`body`). The format is Apple's and undocumented: a macOS that
//! changes it shows up as an error on the source, never as wrong items.
// @project-doc docs/domains/20261202-assistant.md#notifications

use super::bplist;
use crate::db::Item;
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Seconds from 1970 to 2001, where Apple's times count from.
const APPLE_EPOCH: f64 = 978_307_200.0;
/// The most notifications one collection reads.
const MAX_READ: usize = 2000;

/// Where Notification Center keeps its database, under the person's home.
pub fn default_path(home: &Path) -> PathBuf {
    home.join("Library/Group Containers/group.com.apple.usernoted/db2/db")
}

fn open(path: &Path) -> Result<Connection> {
    if !path.exists() {
        // Without Full Disk Access the folder cannot even be listed, so the file looks missing.
        bail!("读不到系统通知：要在「设置 › 通用 › macOS 权限」给 Janus 完整磁盘访问，再重新打开 Janus");
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .context("打不开系统通知的数据库：要给 Janus 完整磁盘访问")?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    let tables: i64 = conn
        .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('record', 'app')", [], |r| {
            r.get(0)
        })
        .context("读不了系统通知的数据库：要给 Janus 完整磁盘访问")?;
    if tables != 2 {
        bail!("这个版本的 macOS 存通知的方式变了，Janus 还读不懂");
    }
    Ok(conn)
}

/// The apps that have notifications in the database, with how many each has, most first.
pub fn apps(path: &Path) -> Result<Vec<Value>> {
    let conn = open(path)?;
    let mut stmt = conn.prepare(
        "SELECT a.identifier, COUNT(r.rec_id) FROM app a LEFT JOIN record r ON r.app_id = a.app_id
         GROUP BY a.app_id HAVING COUNT(r.rec_id) > 0 ORDER BY 2 DESC, 1",
    )?;
    let rows = stmt.query_map([], |r| Ok(json!({ "app": r.get::<_, String>(0)?, "count": r.get::<_, i64>(1)? })))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The notifications of `apps` delivered after `since` (ms), oldest first, as items of `source`.
pub fn read(source: &str, path: &Path, apps: &[String], since: i64) -> Result<Vec<Item>> {
    if apps.is_empty() {
        return Ok(vec![]);
    }
    let conn = open(path)?;
    let marks = vec!["?"; apps.len()].join(", ");
    let sql = format!(
        "SELECT r.rec_id, a.identifier, r.data, r.delivered_date FROM record r JOIN app a ON a.app_id = r.app_id
         WHERE a.identifier IN ({marks}) AND r.delivered_date > ? ORDER BY r.delivered_date LIMIT {MAX_READ}"
    );
    let after = since as f64 / 1000.0 - APPLE_EPOCH;
    let mut args: Vec<rusqlite::types::Value> = apps.iter().map(|a| a.clone().into()).collect();
    args.push(after.into());
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args), |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Vec<u8>>(2)?, r.get::<_, f64>(3)?))
    })?;
    let mut items = vec![];
    for row in rows {
        let (id, app, data, delivered) = row?;
        // One notification the format does not fit is skipped, not the whole collection.
        let Ok(plist) = bplist::parse(&data) else { continue };
        let req = &plist["req"];
        let part = |k: &str| req[k].as_str().unwrap_or("").trim().to_string();
        let (title, subtitle, body) = (part("titl"), part("subt"), part("body"));
        if title.is_empty() && body.is_empty() {
            continue;
        }
        let text: Vec<&str> = [subtitle.as_str(), body.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
        items.push(Item {
            id: crate::util::new_id("i"),
            source: source.to_string(),
            key: id.to_string(),
            title: format!("{app} · {}", if title.is_empty() { &body } else { &title }),
            body: format!("{app}\n{title}\n{}", text.join("\n")),
            at: ((delivered + APPLE_EPOCH) * 1000.0) as i64,
        });
    }
    Ok(items)
}

/// A database shaped like Notification Center's, with `rows` of (app, title, body, seconds since
/// 1970), for tests.
#[cfg(test)]
pub(crate) fn fake_db(path: &Path, rows: &[(&str, &str, &str, f64)]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE app (app_id INTEGER PRIMARY KEY, identifier VARCHAR);
         CREATE TABLE record (rec_id INTEGER PRIMARY KEY, app_id INTEGER, uuid BLOB, data BLOB, request_date REAL,
                              request_last_date REAL, delivered_date REAL, presented Bool, style INTEGER, snooze_fire_date REAL);",
    )
    .unwrap();
    for (app, title, body, at) in rows {
        let app_id: i64 = match conn.query_row(
            "SELECT app_id FROM app WHERE identifier = ?1",
            rusqlite::params![app],
            |r| r.get(0),
        ) {
            Ok(id) => id,
            Err(_) => {
                conn.execute("INSERT INTO app (identifier) VALUES (?1)", rusqlite::params![app]).unwrap();
                conn.last_insert_rowid()
            }
        };
        conn.execute(
            "INSERT INTO record (app_id, data, delivered_date) VALUES (?1, ?2, ?3)",
            rusqlite::params![app_id, bplist::tests::notification(app, title, body), at - APPLE_EPOCH],
        )
        .unwrap();
    }
}
