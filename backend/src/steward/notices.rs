//! Collecting a notifications source: every minute, the rows Notification Center delivered since
//! the last collection (`notifications::page`, from the source's cursor on), and the last half
//! hour again for notifications an app changed in place. Each notification read becomes a version
//! of evidence (a new one only when its words changed) and the item the brief and the answers
//! search; both are kept, and the cursor moved, page by page in one transaction, so a collection
//! cut short is read again without doubles.
//!
//! The cursor is a lower bound, not a row: the row it names may be gone (macOS keeps few
//! notifications) and reading goes on from it. Row ids never seen between those read are kept as
//! a gap, with the page they were seen at: a fact about the reading, never a count of
//! notifications missed. A database file replaced (a new inode) starts over from the last half
//! hour, and that is a gap too, kept as soon as it is seen. Words older than 30 days are never
//! kept, and those that grow older are cleared every minute, whatever the source's state.
// @project-doc docs/domains/20261202-steward.md#evidence

use super::notifications::{self, Mark, Notice};
use super::privacy::{self, Seen, Sorted, Verdict};
use super::{Source, SourceKind, Tier};
use crate::db::{Evidence, Gap, GapKind, Item, NoticeCursor, NoticeItem, NoticesRead, RecordBy};
use crate::orchestrator::App;
use crate::util::{new_id, now_ms};
use anyhow::Result;
use std::path::Path;

/// Rows read at a time, and the most pages a collection reads: past them, the next minute goes on.
const PAGE_ROWS: usize = 500;
const PAGES_MAX: usize = 20;
/// How far back each collection reads again, for notifications changed in place.
pub const AGAIN_MS: i64 = 30 * 60 * 1000;
/// How long a notification's words are kept, in its evidence and its item.
pub const KEEP_MS: i64 = 30 * 24 * 3600 * 1000;
/// What is kept of a notification's words.
const TITLE_MAX: usize = 200;
const BODY_MAX: usize = 1500;

/// A hash of a notification's words, whitespace made single spaces: the same words, the same
/// version.
fn digest(n: &Notice) -> String {
    use sha2::{Digest, Sha256};
    let words = [&n.title, &n.subtitle, &n.body].map(|w| crate::text::squash(w)).join("\u{1f}");
    crate::util::hex(&Sha256::digest(words.as_bytes()))
}

/// What names a notification within its source: its own id, else the row it was read from in
/// which database file, and when that row was delivered (SQLite gives a dropped last row's id to
/// the next one, and a file replaced starts its ids over).
fn record(n: &Notice, file: i64) -> (String, RecordBy) {
    match &n.uuid {
        Some(u) => (u.clone(), RecordBy::Uuid),
        None => (format!("{file}:{}@{}", n.rec_id, n.delivered), RecordBy::Row),
    }
}

/// A version of a notification; delivered before `keep_from`, only its key, times and app; with
/// `title_only` (it holds a card or ID number), only its title, the numbers masked.
fn version(source: &str, n: &Notice, file: i64, now: i64, keep_from: i64, title_only: bool) -> Evidence {
    let (record, record_by) = record(n, file);
    let words = |w: &str, max: usize| match (n.delivered >= keep_from, title_only) {
        (false, _) => None,
        (true, false) => Some(crate::text::clip(w, max)),
        (true, true) => Some(String::new()),
    };
    let title = (n.delivered >= keep_from).then(|| {
        let title = crate::text::clip(&n.title, TITLE_MAX);
        if title_only { privacy::mask_numbers(&title) } else { title }
    });
    Evidence {
        id: new_id("v"),
        source: source.to_string(),
        app: n.app.clone(),
        record,
        record_by,
        digest: digest(n),
        title,
        subtitle: words(&n.subtitle, TITLE_MAX),
        body: words(&n.body, BODY_MAX),
        thread: n.thread.clone(),
        delivered_at: n.delivered,
        observed_at: now,
    }
}

/// The item a notification is, under its record and what names it (`uuid:…`, `row:…`, so the two
/// never meet): its latest words replace the ones before.
fn item(source: &str, n: &Notice, file: i64) -> NoticeItem {
    let text: Vec<&str> = [n.subtitle.as_str(), n.body.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
    let (record, by) = record(n, file);
    let item = Item {
        id: new_id("i"),
        source: source.to_string(),
        key: format!("{}:{record}", by.as_str()),
        title: format!("{} · {}", n.app, if n.title.is_empty() { &n.body } else { &n.title }),
        body: format!("{}\n{}\n{}", n.app, n.title, text.join("\n")),
        at: n.delivered,
        link: String::new(),
    };
    NoticeItem { item, app: n.app.clone(), was: n.rec_id.to_string() }
}

/// The row ids never read between `high` (the highest read before) and the ones read now.
fn holes(high: i64, read: &[i64]) -> Vec<Gap> {
    let mut ids: Vec<i64> = read.iter().copied().filter(|&id| id > high).collect();
    ids.sort_unstable();
    ids.dedup();
    let mut gaps = vec![];
    let mut prev = high;
    for id in ids {
        if id > prev + 1 {
            gaps.push(Gap { kind: GapKind::Rows, first: Some(prev + 1), last: Some(id - 1) });
        }
        prev = id;
    }
    gaps
}

impl App {
    /// Collect a notifications source: what was delivered since its cursor and in the last half
    /// hour, for the apps it reads. How many items are new or changed comes back.
    pub(super) fn collect_notices(&self, source: &Source) -> Result<usize> {
        let now = now_ms();
        let keep_from = now - KEEP_MS;
        let wanted: Vec<&str> = source.tiers().filter(|a| a.tier != Tier::Off).map(|a| a.app.as_str()).collect();
        // No app picked: the database is not even opened.
        if wanted.is_empty() {
            return Ok(0);
        }
        let (conn, file) = notifications::open_file(Path::new(&source.path))?;
        let window = Mark::at(now - AGAIN_MS);
        // What was delivered in the quiet hours is held as it comes, for apps not judged then.
        let (settings, clock) = (self.steward_settings()?, self.clock());
        let quiet = |at: i64| settings.quiet_at(clock.minute_of(at));
        // What is never read is neither a version nor an item: only the row that says so.
        let rules = self.never_rules()?;
        let keep = |notices: &[Notice], gaps: &[Gap], cursor: Option<&NoticeCursor>| -> Result<usize> {
            let mut read = NoticesRead::default();
            for n in notices {
                let fresh = n.delivered >= keep_from;
                let NoticeItem { item, app, was } = item(&source.id, n, file);
                let text = [n.subtitle.as_str(), n.body.as_str()].join("\n");
                let verdict = rules.judge(&Seen { title: &item.title, body: &text, from: &n.app });
                let title_only = matches!(verdict, Verdict::TitleOnly(_));
                match verdict.sort(item, &n.app) {
                    Sorted::Skip(s) => read.skipped.extend(fresh.then_some(s)),
                    Sorted::Keep(item) => {
                        read.versions.push(version(&source.id, n, file, now, keep_from, title_only));
                        read.items.extend(fresh.then_some(NoticeItem { item, app, was }));
                    }
                }
            }
            let changed = self.db.keep_notices(&source.id, &read, gaps, cursor, quiet)?;
            self.db.expire_skipped(now - privacy::SKIPPED_MS)?;
            Ok(changed)
        };
        let mut changed = 0;
        // Where reading goes on from, the highest row id read in this file, and the row ids read
        // that the gaps have not been worked out with yet.
        let (mut after, mut high, mut read) = match self.db.notice_cursor(&source.id)? {
            // The same file: the last half hour again, for notifications changed in place; the rows
            // it holds were read too.
            Some(c) if c.file == file => {
                let after = Mark { delivered: c.delivered, rec_id: c.rec_id };
                let again = notifications::again(&conn, window, after, &wanted)?;
                changed += keep(&again.notices, &[], None)?;
                (after, c.high_rec, again.rec_ids)
            }
            // A new file, whose delivery times may even be earlier than where the old one stopped:
            // from its last half hour, which is kept at once with the gap it means.
            Some(_) => {
                let cursor = NoticeCursor { delivered: window.delivered, rec_id: window.rec_id, file, high_rec: None };
                keep(&[], &[Gap { kind: GapKind::Replaced, first: None, last: None }], Some(&cursor))?;
                (window, None, vec![])
            }
            // Never read: from the newest item it has on, or the last half hour if that is
            // earlier (items kept before data version 43 are taken over, `NoticeItem`); with
            // none, from the start.
            None => {
                let from =
                    self.db.latest_item_at(&source.id)?.map_or(Mark::START, |at| Mark::at(at.min(now - AGAIN_MS)));
                (from, None, vec![])
            }
        };
        // What one page (or the rows read again, at the end) adds to the gaps and the cursor.
        let mut step = |after: Mark, read: &mut Vec<i64>| -> (Vec<Gap>, NoticeCursor) {
            let gaps = high.map_or(vec![], |h| holes(h, read));
            high = high.max(read.iter().copied().max());
            read.clear();
            (gaps, NoticeCursor { delivered: after.delivered, rec_id: after.rec_id, file, high_rec: high })
        };
        for _ in 0..PAGES_MAX {
            let page = notifications::page(&conn, after, PAGE_ROWS, &wanted)?;
            let Some(last) = page.last else { break };
            after = last;
            read.extend(&page.rec_ids);
            let (gaps, cursor) = step(after, &mut read);
            changed += keep(&page.notices, &gaps, Some(&cursor))?;
            if page.rec_ids.len() < PAGE_ROWS {
                break;
            }
        }
        if !read.is_empty() {
            let (gaps, cursor) = step(after, &mut read);
            keep(&[], &gaps, Some(&cursor))?;
        }
        Ok(changed)
    }

    /// Clear the words of every notifications source's notifications past their 30 days, in their
    /// evidence and items, and remove what judging kept past its time (`Db::prune_judging`),
    /// whether or not the source is on or consent given; the app hears of it when anything went.
    pub(super) fn expire_steward_notices(&self) -> Result<()> {
        let sources: Vec<String> = self
            .db
            .list::<Source>()?
            .into_iter()
            .filter(|s| s.kind == SourceKind::Notifications)
            .map(|s| s.id)
            .collect();
        let gone = self.db.expire_notices(&sources, now_ms() - KEEP_MS)? + self.db.prune_judging(now_ms())?;
        if gone > 0 {
            self.steward_changed();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holes_are_the_row_ids_between_those_read() {
        assert_eq!(holes(10, &[11, 12, 13]), vec![]);
        let g = |a, b| Gap { kind: GapKind::Rows, first: Some(a), last: Some(b) };
        assert_eq!(holes(10, &[14, 12, 9, 20]), vec![g(11, 11), g(13, 13), g(15, 19)]);
        assert_eq!(holes(10, &[]), vec![]);
    }

    #[test]
    fn the_same_words_are_the_same_version() {
        let n = |title: &str, body: &str| Notice {
            rec_id: 1,
            app: "a".into(),
            uuid: None,
            delivered: 0,
            title: title.into(),
            subtitle: String::new(),
            body: body.into(),
            thread: None,
        };
        assert_eq!(digest(&n("王总", "明天  十点\n开会")), digest(&n("王总", "明天 十点 开会")));
        assert_ne!(digest(&n("王总", "明天十点开会")), digest(&n("王总", "明天九点开会")));
        // A word moved from the title to the body is another version.
        assert_ne!(digest(&n("ab", "c")), digest(&n("a", "bc")));
    }
}
