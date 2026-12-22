//! Where the reading of each notifications source's database got to, and the items it read: kept
//! together, page by page.

use crate::store::{Item, put_item_in, source_kept};
use anyhow::Result;
use janus_store::ConfigKind;
use janus_store::Db;
use rusqlite::{OptionalExtension, params};

/// Where the reading of a source's database got to: the last row read (its delivery time as
/// stored, its row id), and which file that was.
#[derive(Clone, Debug, PartialEq)]
pub struct NotificationCursor {
    pub delivered: f64,
    pub rec_id: i64,
    pub file: i64,
}

/// The queries of the steward's notifications.
pub trait NotificationsDb {
    fn notification_cursor(&self, source: &str) -> Result<Option<NotificationCursor>>;

    /// Keep what one page of a source's notifications held, all or nothing: the items
    /// (`put_item`), then where reading got to. Reading the same rows again changes nothing; a
    /// source removed meanwhile (or all the steward's data) gets nothing. How many items are new
    /// or changed comes back.
    // @project-doc docs/domains/20261206-steward_sources.md#reading_notifications
    fn keep_notifications(&self, source: &str, items: &[Item], cursor: Option<&NotificationCursor>) -> Result<usize>;

    /// Remove the items of the notifications of `sources` delivered before `before`. How many went
    /// comes back.
    fn expire_notifications(&self, sources: &[String], before: i64) -> Result<usize>;

    /// Remove a source, all at once: its settings, its items, what it left aside, its plans to
    /// tidy and where its reading got to. Whether there was one comes back.
    fn remove_source(&self, source: &str) -> Result<bool>;
}

impl NotificationsDb for Db {
    fn notification_cursor(&self, source: &str) -> Result<Option<NotificationCursor>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT delivered, rec_id, file FROM steward_notification_cursors WHERE source = ?1",
                params![source],
                |r| Ok(NotificationCursor { delivered: r.get(0)?, rec_id: r.get(1)?, file: r.get(2)? }),
            )
            .optional()?)
    }

    fn keep_notifications(&self, source: &str, items: &[Item], cursor: Option<&NotificationCursor>) -> Result<usize> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if !source_kept(&tx, source)? {
            return Ok(0);
        }
        let mut changed = 0;
        for item in items {
            changed += usize::from(put_item_in(&tx, item)?);
        }
        if let Some(c) = cursor {
            tx.execute(
                "INSERT INTO steward_notification_cursors (source, delivered, rec_id, file, at) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(source) DO UPDATE SET delivered = ?2, rec_id = ?3, file = ?4, at = ?5",
                params![source, c.delivered, c.rec_id, c.file, janus_base::util::now_ms()],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    }

    fn expire_notifications(&self, sources: &[String], before: i64) -> Result<usize> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut gone = 0;
        for source in sources {
            gone += tx.execute("DELETE FROM steward_items WHERE source = ?1 AND at < ?2", params![source, before])?;
        }
        tx.commit()?;
        Ok(gone)
    }

    fn remove_source(&self, source: &str) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let had = tx.execute(
            "DELETE FROM configs WHERE kind = ?1 AND id = ?2",
            params![ConfigKind::StewardSource.as_str(), source],
        )?;
        tx.execute("DELETE FROM steward_items WHERE source = ?1", params![source])?;
        tx.execute("DELETE FROM steward_skips WHERE source = ?1", params![source])?;
        tx.execute("DELETE FROM steward_tidy_plans WHERE source = ?1", params![source])?;
        tx.execute("DELETE FROM steward_notification_cursors WHERE source = ?1", params![source])?;
        super::forget_checks_in(&tx, Some(source))?;
        tx.commit()?;
        Ok(had > 0)
    }
}
