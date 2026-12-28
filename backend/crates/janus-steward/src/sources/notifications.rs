//! The notifications macOS delivered: read from Notification Center's own database, which only a
//! process with Full Disk Access may open. Janus opens it read-only, reads it in order of delivery
//! from where the last collection stopped (`Mark`), and closes it; it never writes to it.
//!
//! The database (`~/Library/Group Containers/group.com.apple.usernoted/db2/db`) has a `record`
//! per notification, with its app (`app.identifier`, a bundle id), its delivery time (seconds
//! since 2001), its `uuid` and its content, a binary property list whose `req` holds the title
//! (`titl`), subtitle (`subt`) and body (`body`). The format is
//! Apple's and undocumented: a macOS that changes it shows up as an error on the source, never as
//! wrong items. macOS keeps few notifications and drops them as it likes, so a row read once may be
//! gone the next minute; what is read is kept in Janus's database as items (`notification_items`).

use crate::sources::bplist;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::problem::{Place, Problem, open_label};
use janus_base::tr;
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Seconds from 1970 to 2001, where Apple's times count from.
const APPLE_EPOCH: f64 = 978_307_200.0;
/// Janus's own app (`frontend/macos/Info.plist`): its notifications are never read, or what the
/// steward tells the person would come back to it as something that happened.
pub const JANUS_APP: &str = "io.github.duoyuli.janus";
/// The apps over the person's red lines: the steward never reads Messages (and its older name),
/// Contacts or Photos (and the services that notify for it), whatever the person ticked. By app, not
/// by what a notification says: rules on the words miss some and stop others for nothing.
// @project-doc docs/decisions/20261223-steward_scope.md#red_lines
pub const RED_LINES: &[&str] = &[
    "com.apple.MobileSMS",
    "com.apple.iChat",
    "com.apple.AddressBook",
    "com.apple.Photos",
    "com.apple.photoanalysisd",
    "com.apple.cloudphotod",
];

/// Whether `app` is over a red line.
pub fn over_red_line(app: &str) -> bool {
    RED_LINES.contains(&app)
}

/// The apps whose notifications are never read nor listed, as a JSON array for the queries'
/// `json_each`: Janus's own and those over a red line.
fn never_read() -> String {
    serde_json::to_string(&[&[JANUS_APP][..], RED_LINES].concat()).unwrap_or_default()
}

/// Where Notification Center keeps its database, under the person's home.
pub fn default_path(home: &Path) -> PathBuf {
    home.join("Library/Group Containers/group.com.apple.usernoted/db2/db")
}

/// Milliseconds since 1970 as Apple's seconds since 2001.
pub fn apple_time(ms: i64) -> f64 {
    ms as f64 / 1000.0 - APPLE_EPOCH
}

fn unix_ms(apple: f64) -> i64 {
    ((apple + APPLE_EPOCH) * 1000.0) as i64
}

/// The database cannot be read: almost always Full Disk Access not given. `raw` is what the system
/// said, when it said anything.
fn no_access(raw: &str, l: Lang) -> anyhow::Error {
    let p = Problem::user(
        tr!(l, "读不到系统通知", "Can't read the system notifications"),
        tr!(
            l,
            "在「设置 › 权限」给 Janus 完整磁盘访问，再重新打开 Janus。",
            "Give Janus Full Disk Access in Settings › Permissions, then reopen Janus."
        ),
    )
    .open(open_label(Place::Permissions, l), Place::Permissions, None)
    .detail(raw);
    anyhow::Error::new(p)
}

// @project-doc docs/domains/20261206-steward_sources.md#notifications
pub fn open(path: &Path, l: Lang) -> Result<Connection> {
    if !path.exists() {
        // Without Full Disk Access the folder cannot even be listed, so the file looks missing.
        return Err(no_access("", l));
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|e| no_access(&e.to_string(), l))?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    let tables: i64 = conn
        .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('record', 'app')", [], |r| {
            r.get(0)
        })
        .map_err(|e| no_access(&e.to_string(), l))?;
    if tables != 2 {
        let p = Problem::janus(
            tr!(
                l,
                "这个版本的 macOS 存通知的方式变了，Janus 还读不懂",
                "This macOS stores notifications in a way Janus can't read yet"
            ),
            "",
            l,
        );
        return Err(anyhow::Error::new(p));
    }
    Ok(conn)
}

/// The database opened, with which file it is: when macOS replaces it (a new inode), the rows
/// start over and the last collection's mark says nothing about them. A file replaced while it was
/// being opened is not read this time, so the rows read are always the file's they are said to be.
pub fn open_file(path: &Path, l: Lang) -> Result<(Connection, i64)> {
    let inode = || janus_base::sys::file_number(path).map_err(|e| no_access(&e.to_string(), l));
    let before = inode()?;
    let conn = open(path, l)?;
    if inode()? != before {
        let p = Problem::wait(
            tr!(l, "系统通知的数据库刚被换掉", "The notifications database was just replaced"),
            tr!(l, "下一分钟会再读。", "It's read again in a minute."),
        );
        return Err(anyhow::Error::new(p));
    }
    Ok((conn, before))
}

/// The apps that have notifications in the database, with how many each has, most first; Janus
/// itself and the apps over a red line are never among them.
pub fn apps(path: &Path, l: Lang) -> Result<Vec<Value>> {
    let conn = open(path, l)?;
    let mut stmt = conn.prepare(
        "SELECT a.identifier, COUNT(r.rec_id) FROM app a LEFT JOIN record r ON r.app_id = a.app_id
         WHERE a.identifier NOT IN (SELECT value FROM json_each(?1))
         GROUP BY a.app_id HAVING COUNT(r.rec_id) > 0 ORDER BY 2 DESC, 1",
    )?;
    let rows = stmt.query_map(params![never_read()], |r| {
        Ok(json!({ "app": r.get::<_, String>(0)?, "count": r.get::<_, i64>(1)? }))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A place in the database's order of delivery: a delivery time (Apple's seconds, exact as stored)
/// and a row id among the rows delivered at that time. Rows after a mark are those not read yet;
/// the row a mark names may be gone since (macOS dropped it), and reading on from it still works.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub delivered: f64,
    pub rec_id: i64,
}

impl Mark {
    /// Before every row.
    pub const START: Mark = Mark { delivered: f64::MIN, rec_id: i64::MIN };

    /// Before every row delivered at `ms` or later.
    pub fn at(ms: i64) -> Mark {
        Mark { delivered: apple_time(ms), rec_id: i64::MIN }
    }
}

/// One notification read: the app's, delivered when, and what it said.
#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub rec_id: i64,
    pub app: String,
    /// The notification's own id, as hex; none when the row has none.
    pub uuid: Option<String>,
    /// Milliseconds since 1970.
    pub delivered: i64,
    pub title: String,
    pub subtitle: String,
    pub body: String,
}

/// What one page of rows held: the place after its last row, how many rows it had, and the
/// notifications of the apps asked for that could be read.
pub struct Page {
    pub last: Option<Mark>,
    pub rows: usize,
    pub notifications: Vec<Notification>,
}

/// Every delivered row, with its id and delivery time; its notification's own id and words only
/// when its app is one asked for (`?2`, a JSON array) and not one never read (`?1`, Janus's own and
/// those over a red line): the others' words are never read out of the database.
/// A row whose delivery time is not a finite number is not one: it could not be placed in the order
/// (nor become a mark every later row would come before).
const ROWS: &str = "SELECT r.rec_id, COALESCE(a.identifier, ''), r.delivered_date,
         CASE WHEN a.identifier NOT IN (SELECT value FROM json_each(?1)) AND a.identifier IN (SELECT value FROM json_each(?2)) THEN r.uuid END,
         CASE WHEN a.identifier NOT IN (SELECT value FROM json_each(?1)) AND a.identifier IN (SELECT value FROM json_each(?2)) THEN r.data END
     FROM record r JOIN app a ON a.app_id = r.app_id WHERE typeof(r.delivered_date) IN ('real', 'integer')
         AND abs(r.delivered_date) < 1e12";

/// The next `limit` rows after `after`, in order of delivery, with the notifications of the apps
/// `wanted` (never Janus's own, nor those over a red line).
pub fn page(conn: &Connection, after: Mark, limit: usize, wanted: &[&str]) -> Result<Page> {
    let sql =
        format!("{ROWS} AND (r.delivered_date, r.rec_id) > (?3, ?4) ORDER BY r.delivered_date, r.rec_id LIMIT {limit}");
    rows(conn, &sql, wanted, after.delivered, after.rec_id, None)
}

/// The rows delivered from `from` up to and including `upto`: those already read, read again for
/// a notification an app changed in place.
pub fn again(conn: &Connection, from: Mark, upto: Mark, wanted: &[&str]) -> Result<Page> {
    let sql = format!(
        "{ROWS} AND r.delivered_date >= ?5 AND (r.delivered_date, r.rec_id) <= (?3, ?4) ORDER BY r.delivered_date, r.rec_id"
    );
    rows(conn, &sql, wanted, upto.delivered, upto.rec_id, Some(from.delivered))
}

fn rows(conn: &Connection, sql: &str, wanted: &[&str], at: f64, rec_id: i64, from: Option<f64>) -> Result<Page> {
    use rusqlite::types::Value as Sql;
    let wanted = serde_json::to_string(wanted)?;
    let mut stmt = conn.prepare(sql)?;
    let map = |r: &rusqlite::Row| -> rusqlite::Result<(i64, String, f64, Sql, Sql)> {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
    };
    let raw: Vec<_> = match from {
        Some(from) => stmt.query_map(params![never_read(), wanted, at, rec_id, from], map)?.collect(),
        None => stmt.query_map(params![never_read(), wanted, at, rec_id], map)?.collect(),
    };
    let mut page = Page { last: None, rows: 0, notifications: vec![] };
    for row in raw {
        let (rec_id, app, delivered, uuid, data) = row?;
        page.last = Some(Mark { delivered, rec_id });
        page.rows += 1;
        // An app not asked for has no words here; one notification the format does not fit is
        // skipped, not the whole collection.
        let Sql::Blob(data) = data else { continue };
        let Ok(plist) = bplist::parse(&data) else { continue };
        let req = &plist["req"];
        let part = |k: &str| req[k].as_str().unwrap_or("").trim().to_string();
        let (title, subtitle, body) = (part("titl"), part("subt"), part("body"));
        if title.is_empty() && body.is_empty() {
            continue;
        }
        let uuid = match uuid {
            Sql::Blob(b) if !b.is_empty() => Some(janus_base::util::hex(&b)),
            Sql::Text(t) if !t.trim().is_empty() => Some(t.trim().to_lowercase()),
            _ => None,
        };
        page.notifications.push(Notification {
            rec_id,
            app,
            uuid,
            delivered: unix_ms(delivered),
            title,
            subtitle,
            body,
        });
    }
    Ok(page)
}

/// A notification of a database shaped like Notification Center's, for tests.
#[cfg(all(test, target_os = "macos"))]
#[derive(Clone)]
pub(crate) struct Fake<'a> {
    pub app: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    /// Seconds since 1970.
    pub at: f64,
    pub uuid: Option<&'a [u8]>,
}

#[cfg(all(test, target_os = "macos"))]
impl<'a> Fake<'a> {
    pub(crate) fn new(app: &'a str, title: &'a str, body: &'a str, at: f64) -> Fake<'a> {
        Fake { app, title, body, at, uuid: None }
    }
}

/// A database shaped like Notification Center's with `rows`, for tests; the row ids of the rows
/// come back, in order.
#[cfg(all(test, target_os = "macos"))]
pub(crate) fn fake_db(path: &Path, rows: &[Fake]) -> Vec<i64> {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS app (app_id INTEGER PRIMARY KEY, identifier VARCHAR);
         CREATE TABLE IF NOT EXISTS record (rec_id INTEGER PRIMARY KEY, app_id INTEGER, uuid BLOB, data BLOB, request_date REAL,
                              request_last_date REAL, delivered_date REAL, presented Bool, style INTEGER, snooze_fire_date REAL);",
    )
    .unwrap();
    let mut ids = vec![];
    for f in rows {
        let app_id: i64 = match conn.query_row(
            "SELECT app_id FROM app WHERE identifier = ?1",
            rusqlite::params![f.app],
            |r| r.get(0),
        ) {
            Ok(id) => id,
            Err(_) => {
                conn.execute("INSERT INTO app (identifier) VALUES (?1)", rusqlite::params![f.app]).unwrap();
                conn.last_insert_rowid()
            }
        };
        conn.execute(
            "INSERT INTO record (app_id, uuid, data, delivered_date) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![
                app_id,
                f.uuid,
                bplist::tests::notification(f.app, f.title, f.body, None),
                f.at - APPLE_EPOCH
            ],
        )
        .unwrap();
        ids.push(conn.last_insert_rowid());
    }
    ids
}
