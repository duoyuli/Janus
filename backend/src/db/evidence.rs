//! The notifications the steward read, kept as evidence: each version of a notification once,
//! never changed after (only its words cleared when they expire or the source goes), with where
//! the reading of the source's database got to and the gaps it saw.
// @project-doc docs/domains/20261202-steward.md#evidence

use super::{
    ConfigKind, Db, Item, Skipped,
    steward::{put_item_in, put_skipped_in, source_kept},
};
use crate::wire::wire_enum;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};

wire_enum! {
    /// What names the notification a version is of.
    pub enum RecordBy {
        /// The notification's own id (`uuid`): its versions are its changes in place.
        Uuid = "uuid",
        /// The row it was read from and its delivery time, for a notification with no id: never
        /// matched to another by its title.
        Row = "row",
    }
}

wire_enum! {
    /// Something reading a source's database showed may have been missed.
    pub enum GapKind {
        /// Row ids between `first` and `last` were never read: macOS dropped them, or the person
        /// cleared them, before a collection came. How many notifications that was is unknown.
        Rows = "rows",
        /// The database file was replaced: only its last half hour was read.
        Replaced = "replaced",
    }
}

/// One version of one notification: its words as delivered, or as an app changed them since.
#[derive(Clone, Debug, PartialEq)]
pub struct Evidence {
    pub id: String,
    pub source: String,
    /// The app's bundle id.
    pub app: String,
    /// The notification's id, or its row's (`record_by`).
    pub record: String,
    pub record_by: RecordBy,
    /// A hash of its title, subtitle and body, every run of whitespace one space: the same words
    /// are the same version.
    pub digest: String,
    /// Its words, cut to length; none once they expired or the source was removed.
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub body: Option<String>,
    /// The conversation it belongs to, when the app said, within its source and app.
    pub thread: Option<String>,
    pub delivered_at: i64,
    /// When Janus first read this version.
    pub observed_at: i64,
}

/// Where the reading of a source's database got to: the last row read (its delivery time as
/// stored, its row id), which file that was, and the highest row id read in it (none before any
/// row of a new file was).
#[derive(Clone, Debug, PartialEq)]
pub struct NoticeCursor {
    pub delivered: f64,
    pub rec_id: i64,
    pub file: i64,
    pub high_rec: Option<i64>,
}

/// A notification's item, with the key data version 42 kept it under (its row id): an item still
/// under that key, delivered at the same time and of the same app (its title starts with the
/// bundle id) is this one, taken over with its id (memory may rest on it) rather than kept twice.
pub struct NoticeItem {
    pub item: Item,
    pub app: String,
    pub was: String,
}

/// What one page of a source's notifications came to: the versions read, the items they make,
/// and what the rules of what is never read left aside (neither a version nor an item).
#[derive(Default)]
pub struct NoticesRead {
    pub versions: Vec<Evidence>,
    pub items: Vec<NoticeItem>,
    pub skipped: Vec<Skipped>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    pub kind: GapKind,
    pub first: Option<i64>,
    pub last: Option<i64>,
}

impl Db {
    pub fn notice_cursor(&self, source: &str) -> Result<Option<NoticeCursor>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT delivered, rec_id, file, high_rec FROM steward_notice_cursors WHERE source = ?1",
                params![source],
                |r| Ok(NoticeCursor { delivered: r.get(0)?, rec_id: r.get(1)?, file: r.get(2)?, high_rec: r.get(3)? }),
            )
            .optional()?)
    }

    /// Keep what one page of a source's notifications held, all or nothing: the new versions (one
    /// already kept is left alone), the items (`put_item`), what was left aside, the gaps seen, and
    /// then where reading got to; each new version of an app judged now becomes an event (`judge::add_events`), held
    /// for the digest if it was delivered in the quiet hours (`quiet` of its delivery).
    /// Reading the same rows again changes nothing; a source removed meanwhile (or all the
    /// steward's data) gets nothing. How many items are new or changed comes back.
    pub fn keep_notices(
        &self,
        source: &str,
        read: &NoticesRead,
        gaps: &[Gap],
        cursor: Option<&NoticeCursor>,
        quiet: impl Fn(i64) -> bool,
    ) -> Result<usize> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        if !source_kept(&tx, source)? {
            return Ok(0);
        }
        let mut new = vec![];
        for v in &read.versions {
            let kept = tx.execute(
                "INSERT OR IGNORE INTO steward_evidence (id, source, app, record, record_by, digest, title, subtitle, body,
                     thread, delivered_at, observed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    v.id,
                    v.source,
                    v.app,
                    v.record,
                    v.record_by.as_str(),
                    v.digest,
                    v.title,
                    v.subtitle,
                    v.body,
                    v.thread,
                    v.delivered_at,
                    v.observed_at
                ],
            )?;
            if kept > 0 {
                new.push((v.id.as_str(), v.app.as_str(), v.delivered_at));
            }
        }
        let now = crate::util::now_ms();
        super::judge::add_events(&tx, source, &new, quiet, now)?;
        let mut changed = 0;
        for NoticeItem { item, app, was } in &read.items {
            tx.execute(
                "UPDATE steward_items SET key = ?3 WHERE source = ?1 AND key = ?2 AND at = ?4
                 AND substr(title, 1, length(?5) + 3) = ?5 || ' · '
                 AND NOT EXISTS (SELECT 1 FROM steward_items WHERE source = ?1 AND key = ?3)",
                params![source, was, item.key, item.at, app],
            )?;
            changed += usize::from(put_item_in(&tx, item)?);
        }
        put_skipped_in(&tx, source, &read.skipped)?;
        for g in gaps {
            tx.execute(
                "INSERT INTO steward_gaps (id, source, kind, first, last, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![crate::util::new_id("g"), source, g.kind.as_str(), g.first, g.last, now],
            )?;
        }
        if let Some(c) = cursor {
            tx.execute(
                "INSERT INTO steward_notice_cursors (source, delivered, rec_id, file, high_rec, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(source) DO UPDATE SET delivered = ?2, rec_id = ?3, file = ?4, high_rec = ?5, at = ?6",
                params![source, c.delivered, c.rec_id, c.file, c.high_rec, now],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Clear the words of the notifications of `sources` delivered before `before`, in their
    /// evidence (the version keys, times and apps stay, so they are never taken for new) and in
    /// their items. How many items went comes back.
    pub fn expire_notices(&self, sources: &[String], before: i64) -> Result<usize> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let mut gone = 0;
        for source in sources {
            tx.execute(
                "UPDATE steward_evidence SET title = NULL, subtitle = NULL, body = NULL
                 WHERE source = ?1 AND delivered_at < ?2 AND body IS NOT NULL",
                params![source, before],
            )?;
            gone += tx.execute("DELETE FROM steward_items WHERE source = ?1 AND at < ?2", params![source, before])?;
        }
        tx.commit()?;
        Ok(gone)
    }

    /// Remove a source, all at once: its settings, its items, the words of its evidence (the version
    /// keys stay), where its reading got to and its gaps; the grant rises, so its events waiting
    /// are revoked. Whether there was one comes back.
    pub fn remove_source(&self, source: &str) -> Result<bool> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let had = tx.execute(
            "DELETE FROM configs WHERE kind = ?1 AND id = ?2",
            params![ConfigKind::StewardSource.as_str(), source],
        )?;
        tx.execute("DELETE FROM steward_items WHERE source = ?1", params![source])?;
        tx.execute("DELETE FROM steward_skipped WHERE source = ?1", params![source])?;
        tx.execute(
            "UPDATE steward_evidence SET title = NULL, subtitle = NULL, body = NULL WHERE source = ?1",
            params![source],
        )?;
        tx.execute("DELETE FROM steward_notice_cursors WHERE source = ?1", params![source])?;
        tx.execute("DELETE FROM steward_gaps WHERE source = ?1", params![source])?;
        if had > 0 {
            super::judge::bump_grant(&tx, crate::util::now_ms())?;
        }
        tx.commit()?;
        Ok(had > 0)
    }

    /// A source's evidence, in order of delivery.
    #[cfg(test)]
    pub fn evidence_of(&self, source: &str) -> Result<Vec<Evidence>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, source, app, record, record_by, digest, title, subtitle, body, thread, delivered_at, observed_at
             FROM steward_evidence WHERE source = ?1 ORDER BY delivered_at, record, observed_at",
        )?;
        let rows = stmt.query_map(params![source], |r| {
            let by: String = r.get(4)?;
            Ok(Evidence {
                id: r.get(0)?,
                source: r.get(1)?,
                app: r.get(2)?,
                record: r.get(3)?,
                record_by: RecordBy::parse(&by).unwrap_or(RecordBy::Row),
                digest: r.get(5)?,
                title: r.get(6)?,
                subtitle: r.get(7)?,
                body: r.get(8)?,
                thread: r.get(9)?,
                delivered_at: r.get(10)?,
                observed_at: r.get(11)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The gaps seen reading a source, oldest first.
    #[cfg(test)]
    pub fn gaps_of(&self, source: &str) -> Result<Vec<Gap>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT kind, first, last FROM steward_gaps WHERE source = ?1 ORDER BY at, id")?;
        let rows = stmt.query_map(params![source], |r| {
            let kind: String = r.get(0)?;
            Ok(Gap { kind: GapKind::parse(&kind).unwrap_or(GapKind::Rows), first: r.get(1)?, last: r.get(2)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
