//! The database of the sessions the steward keeps (`Layout::steward_sessions`): its own file with its
//! own version (`STEPS`), so the backup before an upgrade of `janus.db` does not copy it.
//!
//! A session's entries carry numbers that are never used again, across all sessions: they are what
//! the agent names one by. What can be read off the entries (when a session began, its first words) is
//! not kept beside them.
//!
//! What is deleted is found by nothing from then on, and soon after gone from the files too (`wipe`):
//! the full-text index only marks an entry as gone and keeps its words until it is written anew.
//! `words_left` has its one row while that is still to be done.

use crate::store::Place;
use anyhow::{Context, Result, bail};
use janus_agents::session_records::{Entry, EntryKind};
use janus_base::search;
use janus_base::text::clip;
use janus_base::wire_enum;
use janus_store::wire;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The versions of the database, each the SQL that brings it there from the one before. One that
/// was released is never changed; a new one goes at the end. A change to how text is split into
/// terms (`search`) needs one that fills `entries_terms` again.
const STEPS: &[&str] = &[
    "CREATE TABLE sessions (
       n INTEGER PRIMARY KEY AUTOINCREMENT,
       key TEXT NOT NULL UNIQUE,
       place_kind TEXT NOT NULL,
       place TEXT NOT NULL,
       state TEXT NOT NULL,
       agent TEXT NOT NULL DEFAULT '',
       title TEXT NOT NULL DEFAULT '',
       project TEXT NOT NULL DEFAULT '',
       read_to INTEGER NOT NULL DEFAULT 0,
       size INTEGER NOT NULL DEFAULT 0,
       modified INTEGER NOT NULL DEFAULT 0,
       mark TEXT NOT NULL DEFAULT ''
     );
     CREATE TABLE entries (
       n INTEGER PRIMARY KEY AUTOINCREMENT,
       session INTEGER NOT NULL REFERENCES sessions (n) ON DELETE CASCADE,
       kind TEXT NOT NULL,
       at INTEGER NOT NULL,
       text TEXT NOT NULL,
       chars INTEGER NOT NULL,
       tool TEXT NOT NULL,
       call TEXT NOT NULL,
       who TEXT NOT NULL,
       aside TEXT NOT NULL,
       origin INTEGER NOT NULL,
       part INTEGER NOT NULL
     );
     CREATE INDEX entries_session ON entries (session, n);
     CREATE INDEX entries_at ON entries (session, at);
     CREATE INDEX entries_kind ON entries (session, kind, n);
     CREATE VIRTUAL TABLE entries_terms USING fts5(
       words, content = '', contentless_delete = 1,
       tokenize = \"unicode61 remove_diacritics 0 categories 'L* N* Co M*'\"
     );
     CREATE TABLE words_left (one INTEGER PRIMARY KEY CHECK (one = 1));
     CREATE TRIGGER entries_gone AFTER DELETE ON entries BEGIN
       DELETE FROM entries_terms WHERE rowid = old.n;
       INSERT OR IGNORE INTO words_left VALUES (1);
     END;",
    // Whether the title is one the person gave.
    "ALTER TABLE sessions ADD COLUMN named INTEGER NOT NULL DEFAULT 0;",
];

/// The most kept of one entry, in characters, and of what a failed call came back with; the rest is
/// read again from where the session is.
const TEXT_MAX: usize = 100_000;
const FAILURE_MAX: usize = 8_000;
/// How many calls still out a session is gone on with.
const CALLS_OUT: usize = 200;

wire_enum! {
    /// What is kept of a session.
    pub(super) enum State {
        Kept = "kept",
        /// The person deleted what was kept of it: only that it was, so it is not read again.
        Dropped = "dropped",
        /// An agent's own, the person not in it: nothing is kept.
        Aside = "aside",
    }
}

/// How far a session was read.
#[derive(Clone, Debug)]
pub(super) struct Known {
    pub n: i64,
    pub place: Place,
    pub state: State,
    /// Up to where: a byte of its file, or the number of Janus's event.
    pub read_to: i64,
    /// The file as it was then.
    pub size: i64,
    pub modified: i64,
    /// What the file held up to there, in short (`files::mark`).
    pub mark: String,
}

/// An entry to keep: what it is, who said it when that is not the session's agent, the subtask it was
/// in, and where it is read again.
pub(super) struct New {
    pub entry: Entry,
    pub who: String,
    pub aside: String,
    pub origin: i64,
    pub part: i64,
}

/// What one read of a session brings.
pub(super) struct Batch<'a> {
    pub key: &'a str,
    pub place: &'a Place,
    pub agent: &'a str,
    /// The row it goes on from, and up to where that was read; none for a session not there yet.
    pub from: Option<(i64, i64)>,
    /// What was kept is of a file that was written anew: it goes first.
    pub anew: bool,
    /// When an entry was, while the record gives no time.
    pub when: i64,
    pub entries: Vec<New>,
    /// What the session is called, and the folder or project it is in, when this read says so.
    pub title: Option<String>,
    /// The person gave it that title: one that is not theirs does not replace it (`Taken::named`).
    pub named: bool,
    pub project: Option<String>,
    /// Messages the person took back, by their ids (`Entry::call`).
    pub taken_back: Vec<String>,
    pub aside: bool,
    pub read_to: i64,
    /// The file as it was read, once its end was reached.
    pub ended: Option<(i64, i64)>,
    pub mark: String,
}

/// A session, as the lists show it.
#[derive(Clone, Debug)]
pub(super) struct Session {
    pub n: i64,
    pub key: String,
    pub place: Place,
    pub agent: String,
    /// What it was called, else the first thing the person said.
    pub title: String,
    pub project: String,
    pub began: i64,
    pub last: i64,
    /// How often the person spoke.
    pub turns: i64,
}

/// An entry without its words.
#[derive(Clone, Debug)]
pub(super) struct Head {
    pub n: i64,
    pub kind: EntryKind,
    pub at: i64,
    /// How long all of it is, in characters.
    pub chars: usize,
    pub who: String,
    pub aside: String,
}

/// An entry's words, and where the rest of it is.
#[derive(Clone, Debug)]
pub(super) struct Words {
    pub text: String,
    pub tool: String,
    pub call: String,
    pub origin: i64,
    pub part: usize,
}

/// The database, opened when first asked for and not made before there is something to keep.
#[derive(Default)]
pub(crate) struct SessionsDb(Mutex<Option<Connection>>);

const SESSION: &str = "SELECT s.n, s.key, s.place_kind, s.place, s.agent,
    CASE WHEN s.title <> '' THEN s.title ELSE COALESCE(
      (SELECT substr(text, 1, 300) FROM entries WHERE session = s.n AND kind = ?1 ORDER BY n LIMIT 1), '') END,
    s.project,
    (SELECT MIN(at) FROM entries WHERE session = s.n) AS began,
    (SELECT MAX(at) FROM entries WHERE session = s.n) AS last,
    (SELECT COUNT(*) FROM entries WHERE session = s.n AND kind = ?1)
    FROM sessions s";

fn session_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<Session> {
    Ok(Session {
        n: r.get(0)?,
        key: r.get(1)?,
        place: Place::of(r, 2)?,
        agent: r.get(4)?,
        title: r.get(5)?,
        project: r.get(6)?,
        began: r.get(7)?,
        last: r.get(8)?,
        turns: r.get(9)?,
    })
}

/// The sessions with something kept of them, `s` in the query.
fn there() -> String {
    format!("s.state = '{}' AND EXISTS (SELECT 1 FROM entries WHERE session = s.n)", State::Kept)
}

impl SessionsDb {
    /// `f` over the database at `path`; none when nothing was ever kept.
    pub(super) fn read<T>(&self, path: &Path, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<Option<T>> {
        let mut open = self.0.lock().unwrap();
        if open.is_none() && !path.exists() {
            return Ok(None);
        }
        f(opened(&mut open, path)?).map(Some)
    }

    /// `f` over the database at `path`, made when it is not there.
    pub(super) fn write<T>(&self, path: &Path, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        f(opened(&mut self.0.lock().unwrap(), path)?)
    }

    /// Remove the database with all it holds.
    pub(super) fn forget(&self, path: &Path) -> Result<()> {
        let mut open = self.0.lock().unwrap();
        *open = None;
        for file in [path.to_path_buf(), beside(path, "-wal"), beside(path, "-shm")] {
            crate::remove_kept(&file)?;
        }
        Ok(())
    }
}

fn beside(path: &Path, end: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(end);
    p.into()
}

fn opened<'a>(open: &'a mut Option<Connection>, path: &Path) -> Result<&'a mut Connection> {
    if open.is_none() {
        *open = Some(connect(path).context("打不开存下的会话")?);
    }
    open.as_mut().context("打不开存下的会话")
}

fn connect(path: &Path) -> Result<Connection> {
    if !path.exists() {
        let dir = path.parent().context("没有所在目录")?;
        std::fs::create_dir_all(dir)?;
        janus_base::sys::owner_only(dir)?;
        // Closed to others from the start: what SQLite puts beside it takes its permissions after it.
        janus_base::sys::create_private(path)?;
    }
    let mut conn = Connection::open(path)?;
    // How room is given back is set before the first table, and stays.
    conn.execute_batch(
        "PRAGMA auto_vacuum = INCREMENTAL; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON; PRAGMA secure_delete = ON;",
    )?;
    let version = conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
    if version > STEPS.len() {
        bail!("它是更新版本的 Janus 存的，先更新 Janus");
    }
    for (i, step) in STEPS.iter().enumerate().skip(version) {
        let tx = conn.transaction()?;
        tx.execute_batch(step)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(conn)
}

/// Take what was deleted out of the files: its words out of the full-text index, which is written
/// anew for it, and its room given back, in the log too. That takes as long as the index is large, so
/// it is done once for all that was deleted; nothing is done when nothing was.
pub(super) fn wipe(conn: &mut Connection) -> Result<()> {
    if !conn.query_row("SELECT EXISTS (SELECT 1 FROM words_left)", [], |r| r.get(0))? {
        return Ok(());
    }
    conn.execute("INSERT INTO entries_terms (entries_terms) VALUES ('optimize')", [])?;
    for sql in ["PRAGMA incremental_vacuum", "PRAGMA wal_checkpoint(TRUNCATE)"] {
        let mut stmt = conn.prepare(sql)?;
        let mut rows = stmt.query([])?;
        // A page is given back each step.
        while rows.next()?.is_some() {}
    }
    // Last, so one cut short is done again.
    conn.execute("DELETE FROM words_left", [])?;
    Ok(())
}

/// How far each session was read, by key.
pub(super) fn known(conn: &Connection) -> Result<HashMap<String, Known>> {
    let mut stmt =
        conn.prepare("SELECT key, n, place_kind, place, state, read_to, size, modified, mark FROM sessions")?;
    let rows = stmt.query_map([], |r| {
        let known = Known {
            n: r.get(1)?,
            place: Place::of(r, 2)?,
            state: wire(r, 4, State::parse)?,
            read_to: r.get(5)?,
            size: r.get(6)?,
            modified: r.get(7)?,
            mark: r.get(8)?,
        };
        Ok((r.get(0)?, known))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The keys of the sessions the person deleted.
pub(super) fn dropped(conn: &Connection) -> Result<HashSet<String>> {
    let mut stmt = conn.prepare("SELECT key FROM sessions WHERE state = ?1")?;
    let rows = stmt.query_map([State::Dropped.as_str()], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The latest calls of session `n`, by id with their tool: what comes back next may be of one.
pub(super) fn calls_out(conn: &Connection, n: i64) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT call, tool FROM entries WHERE session = ?1 AND kind IN (?2, ?3) AND call <> '' ORDER BY n DESC LIMIT ?4",
    )?;
    let kinds = (EntryKind::Call.as_str(), EntryKind::Plan.as_str());
    let rows = stmt.query_map(params![n, kinds.0, kinds.1, CALLS_OUT as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What a listing shows of entry `e`: nothing of what is not kept, a call's line, the start of what a
/// failed call came back with.
pub(super) fn shown(e: &Entry) -> String {
    match e.kind {
        k if !k.kept() => String::new(),
        EntryKind::Failure => clip(&e.text, FAILURE_MAX),
        _ => clip(e.line.as_deref().unwrap_or(&e.text), TEXT_MAX),
    }
}

/// Keep what one read brought, with how far it came, all or nothing: cut short, the next read goes on
/// from where this one did. The session's number comes back; none, and nothing kept, when it is no
/// longer as it was when the read began: the person deleted it, or another read went on with it.
pub(super) fn keep(conn: &mut Connection, b: &Batch<'_>) -> Result<Option<i64>> {
    let tx = conn.transaction()?;
    let row: Option<(i64, i64, State)> = tx
        .query_row("SELECT n, read_to, state FROM sessions WHERE key = ?1", [b.key], |r| {
            Ok((r.get(0)?, r.get(1)?, wire(r, 2, State::parse)?))
        })
        .optional()?;
    let n = match (row, b.from) {
        (None, None) => {
            let (kind, place) = b.place.columns();
            tx.execute(
                "INSERT INTO sessions (key, place_kind, place, state) VALUES (?1, ?2, ?3, ?4)",
                params![b.key, kind, place, State::Kept.as_str()],
            )?;
            tx.last_insert_rowid()
        }
        (Some((n, read_to, State::Kept)), Some(from)) if (n, read_to) == from => n,
        _ => return Ok(None),
    };
    if b.anew || b.aside {
        tx.execute("DELETE FROM entries WHERE session = ?1", [n])?;
        tx.execute("UPDATE sessions SET title = '', named = 0, project = '' WHERE n = ?1", [n])?;
    }
    if !b.aside {
        let mut at: i64 =
            tx.query_row("SELECT COALESCE(MAX(at), 0) FROM entries WHERE session = ?1", [n], |r| r.get(0))?;
        let mut insert = tx.prepare(
            "INSERT INTO entries (session, kind, at, text, chars, tool, call, who, aside, origin, part)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )?;
        let mut index = tx.prepare("INSERT INTO entries_terms (rowid, words) VALUES (?1, ?2)")?;
        for new in &b.entries {
            let e = &new.entry;
            // One the record gives no time stands with the one before it.
            at = if e.at > 0 {
                e.at
            } else if at > 0 {
                at
            } else {
                b.when
            };
            let text = shown(e);
            let chars = e.text.trim().chars().count() as i64;
            insert.execute(params![
                n,
                e.kind.as_str(),
                at,
                text,
                chars,
                e.tool,
                e.call,
                new.who,
                new.aside,
                new.origin,
                new.part
            ])?;
            let words = search::indexed(&text);
            if !words.is_empty() {
                index.execute(params![tx.last_insert_rowid(), words])?;
            }
        }
        for id in &b.taken_back {
            tx.execute(
                "DELETE FROM entries WHERE session = ?1 AND kind = ?2 AND call = ?3",
                params![n, EntryKind::Person.as_str(), id],
            )?;
        }
    }
    let state = if b.aside { State::Aside } else { State::Kept };
    tx.execute(
        "UPDATE sessions SET state = ?2, agent = ?3, title = CASE WHEN named AND NOT ?10 THEN title ELSE COALESCE(?4, title) END,
           named = named OR ?10, project = COALESCE(?5, project),
           read_to = ?6, mark = ?7, size = COALESCE(?8, size), modified = COALESCE(?9, modified) WHERE n = ?1",
        params![
            n,
            state.as_str(),
            b.agent,
            b.title.as_deref().filter(|_| !b.aside),
            b.project.as_deref().filter(|_| !b.aside),
            b.read_to,
            b.mark,
            b.ended.map(|e| e.0),
            b.ended.map(|e| e.1),
            b.named && b.title.is_some() && !b.aside,
        ],
    )?;
    tx.commit()?;
    Ok(Some(n))
}

/// Janus's record `key` is read as another kind of its conversations from now on: a chat others were
/// brought into is a goal run.
pub(super) fn moved(conn: &Connection, key: &str, place: &Place) -> Result<()> {
    let (kind, place) = place.columns();
    conn.execute("UPDATE sessions SET place_kind = ?2, place = ?3 WHERE key = ?1", params![key, kind, place])?;
    Ok(())
}

/// Delete what was kept of the sessions `gone` picks; how many. Those the person deleted stay noted,
/// unless `noted` goes too: what they are of is gone for good.
pub(super) fn delete(conn: &mut Connection, noted: bool, gone: impl Fn(&str, &Place) -> bool) -> Result<usize> {
    let all = known(conn)?;
    let tx = conn.transaction()?;
    let mut n = 0;
    for (key, k) in all.iter().filter(|(key, k)| (noted || k.state != State::Dropped) && gone(key, &k.place)) {
        tx.execute("DELETE FROM entries WHERE session = ?1", [k.n])?;
        n += tx.execute("DELETE FROM sessions WHERE key = ?1", [key])?;
    }
    tx.commit()?;
    Ok(n)
}

/// Delete what was kept of session `n` and note that it is not to be read again; its key, none when
/// there is no such session.
pub(super) fn drop_one(conn: &mut Connection, n: i64) -> Result<Option<String>> {
    let tx = conn.transaction()?;
    let key: Option<String> = tx
        .query_row("SELECT key FROM sessions WHERE n = ?1 AND state = ?2", params![n, State::Kept.as_str()], |r| {
            r.get(0)
        })
        .optional()?;
    if key.is_some() {
        tx.execute("DELETE FROM entries WHERE session = ?1", [n])?;
        tx.execute(
            "UPDATE sessions SET state = ?2, agent = '', title = '', named = 0, project = '', mark = '' WHERE n = ?1",
            params![n, State::Dropped.as_str()],
        )?;
    }
    tx.commit()?;
    Ok(key)
}

/// How many sessions are kept.
pub(super) fn count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(&format!("SELECT COUNT(*) FROM sessions s WHERE {}", there()), [], |r| r.get(0))?)
}

/// The sessions that were last at something between `from` and `to`, the latest first, at most `limit`.
pub(super) fn latest(conn: &Connection, (from, to): (i64, i64), limit: usize) -> Result<Vec<Session>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT * FROM ({SESSION} WHERE {}) WHERE last BETWEEN ?2 AND ?3 ORDER BY last DESC, n DESC LIMIT ?4",
        there()
    ))?;
    let rows = stmt.query_map(params![EntryKind::Person.as_str(), from, to, limit as i64], session_of)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Session `n`; none when nothing of it is kept.
pub(super) fn session(conn: &Connection, n: i64) -> Result<Option<Session>> {
    let sql = format!("{SESSION} WHERE s.n = ?2 AND {}", there());
    Ok(conn.query_row(&sql, params![EntryKind::Person.as_str(), n], session_of).optional()?)
}

/// The session entry `n` is in.
pub(super) fn session_with(conn: &Connection, n: i64) -> Result<Option<i64>> {
    Ok(conn.query_row("SELECT session FROM entries WHERE n = ?1", [n], |r| r.get(0)).optional()?)
}

/// The entries that match `words` best, best first, as (session, entry, score): of one session, or
/// of all of them, between `from` and `to`.
pub(super) fn find(
    conn: &Connection,
    words: &str,
    session: Option<i64>,
    (from, to): (i64, i64),
    limit: usize,
) -> Result<Vec<(i64, i64, f64)>> {
    let Some(query) = search::fts_query(words) else { return Ok(vec![]) };
    let mut stmt = conn.prepare(
        "SELECT e.session, e.n, -bm25(entries_terms) FROM entries_terms t JOIN entries e ON e.n = t.rowid
         WHERE entries_terms MATCH ?1 AND (?2 IS NULL OR e.session = ?2) AND e.at BETWEEN ?3 AND ?4
         ORDER BY bm25(entries_terms), e.n DESC LIMIT ?5",
    )?;
    let rows =
        stmt.query_map(params![query, session, from, to, limit as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Session `n`'s entries in order, without their words.
pub(super) fn heads(conn: &Connection, n: i64) -> Result<Vec<Head>> {
    let mut stmt = conn.prepare("SELECT n, kind, at, chars, who, aside FROM entries WHERE session = ?1 ORDER BY n")?;
    let rows = stmt.query_map([n], |r| {
        Ok(Head {
            n: r.get(0)?,
            kind: wire(r, 1, EntryKind::parse)?,
            at: r.get(2)?,
            chars: r.get::<_, i64>(3)? as usize,
            who: r.get(4)?,
            aside: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The words of entry `n`.
pub(super) fn words(conn: &Connection, n: i64) -> Result<Words> {
    Ok(conn.query_row("SELECT text, tool, call, origin, part FROM entries WHERE n = ?1", [n], |r| {
        Ok(Words {
            text: r.get(0)?,
            tool: r.get(1)?,
            call: r.get(2)?,
            origin: r.get(3)?,
            part: r.get::<_, i64>(4)? as usize,
        })
    })?)
}
