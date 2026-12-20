//! Collecting a notifications source: every minute, the rows Notification Center delivered since
//! the last collection (`notifications::page`, from the source's cursor on), and the last half
//! hour again for notifications an app changed in place. Each notification read is an item, its
//! latest words replacing the ones before; the items and the cursor are kept page by page in one
//! transaction, so a collection cut short is read again without doubles.
//!
//! The cursor is a lower bound, not a row: the row it names may be gone (macOS keeps few
//! notifications) and reading goes on from it. A database file replaced (a new inode) starts over
//! from its last half hour. Words older than 30 days are never kept, and the items that grow older
//! are removed every minute, whatever the source's state.

use crate::app::App;
use crate::steward::sources::notifications::{self, Mark, Notification};
use crate::steward::store::Item;
use crate::steward::store::StewardDb;
use crate::steward::store::notifications::NotificationCursor;
use crate::steward::store::notifications::NotificationsDb;
use crate::steward::{Source, SourceKind};
use anyhow::Result;
use janus_base::util::{new_id, now_ms};
use std::path::Path;

/// Rows read at a time, and the most pages a collection reads: past them, the next minute goes on.
const PAGE_ROWS: usize = 500;
const PAGES_MAX: usize = 20;
/// How far back each collection reads again, for notifications changed in place.
pub const AGAIN_MS: i64 = 30 * 60 * 1000;
/// How long a notification's words are kept, in its item.
pub const KEEP_MS: i64 = 30 * 24 * 3600 * 1000;
/// What is kept of a notification's words.
const TITLE_MAX: usize = 200;
const BODY_MAX: usize = 1500;

/// The item a notification is, under what names it within its source: its own id (`uuid:…`), else
/// the row it was read from in which database file and when that row was delivered (`row:…`;
/// SQLite gives a dropped last row's id to the next one, and a file replaced starts its ids over).
/// Its latest words replace the ones before.
fn item(source: &str, n: &Notification, file: i64) -> Item {
    let key = match &n.uuid {
        Some(u) => format!("uuid:{u}"),
        None => format!("row:{file}:{}@{}", n.rec_id, n.delivered),
    };
    let title = janus_base::text::clip(if n.title.is_empty() { &n.body } else { &n.title }, TITLE_MAX);
    let subtitle = janus_base::text::clip(&n.subtitle, TITLE_MAX);
    let body = janus_base::text::clip(&n.body, BODY_MAX);
    let text: Vec<&str> = [subtitle.as_str(), body.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
    Item {
        id: new_id("i"),
        source: source.to_string(),
        key,
        title: format!("{} · {title}", n.app),
        body: format!("{}\n{}\n{}", n.app, janus_base::text::clip(&n.title, TITLE_MAX), text.join("\n")),
        summary: String::new(),
        at: n.delivered,
        link: String::new(),
        place: crate::steward::store::Place::Whole,
    }
}

impl App {
    /// Collect a notifications source, from Notification Center's database `db`: what was
    /// delivered since its cursor and in the last half hour, for the apps it collects. How many
    /// items are new or changed comes back.
    // @project-doc docs/domains/20261206-steward_sources.md#reading_notifications
    pub(in crate::steward) fn collect_notifications(&self, source: &Source, db: &Path) -> Result<usize> {
        let now = now_ms();
        let keep_from = now - KEEP_MS;
        let wanted: Vec<&str> = source.collected_apps().collect();
        // No app picked: the database is not even opened.
        if wanted.is_empty() {
            return Ok(0);
        }
        let (conn, file) = notifications::open_file(db, self.k.language())?;
        let window = Mark::at(now - AGAIN_MS);
        let keep = |read: &[Notification], cursor: Option<&NotificationCursor>| -> Result<usize> {
            let items: Vec<Item> =
                read.iter().filter(|n| n.delivered >= keep_from).map(|n| item(&source.id, n, file)).collect();
            self.k.db.keep_notifications(&source.id, &items, cursor)
        };
        let mut changed = 0;
        let mut after = match self.k.db.notification_cursor(&source.id)? {
            // The same file: the last half hour again, for notifications changed in place.
            Some(c) if c.file == file => {
                let after = Mark { delivered: c.delivered, rec_id: c.rec_id };
                changed += keep(&notifications::again(&conn, window, after, &wanted)?.notifications, None)?;
                after
            }
            // A new file, whose delivery times may even be earlier than where the old one stopped:
            // from its last half hour.
            Some(_) => window,
            // Never read: from the newest item it has on, or the last half hour if that is
            // earlier; with none, from the start.
            None => self.k.db.latest_item_at(&source.id)?.map_or(Mark::START, |at| Mark::at(at.min(now - AGAIN_MS))),
        };
        for _ in 0..PAGES_MAX {
            let page = notifications::page(&conn, after, PAGE_ROWS, &wanted)?;
            let Some(last) = page.last else { break };
            after = last;
            let cursor = NotificationCursor { delivered: after.delivered, rec_id: after.rec_id, file };
            changed += keep(&page.notifications, Some(&cursor))?;
            if page.rows < PAGE_ROWS {
                break;
            }
        }
        Ok(changed)
    }

    /// Remove the items of every notifications source's notifications past their 30 days, whether
    /// or not the source is on or consent given; the app hears of it when anything went.
    pub(in crate::steward) fn expire_steward_notifications(&self) -> Result<()> {
        let sources: Vec<String> = self
            .k
            .db
            .list::<Source>()?
            .into_iter()
            .filter(|s| s.kind() == SourceKind::Notifications)
            .map(|s| s.id)
            .collect();
        if self.k.db.expire_notifications(&sources, now_ms() - KEEP_MS)? > 0 {
            self.steward_changed();
        }
        Ok(())
    }
}
