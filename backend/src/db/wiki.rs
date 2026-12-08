//! What the steward keeps in the database beside its wiki's files: each citation as it was when
//! cited (the words stay after the item they came from is gone), the changes it suggests to what
//! the person wrote, the follow-ups it noted for the person, and when it last changed each page
//! and the person last opened it (the pages it changed that they have not seen).
// @project-doc docs/domains/20261206-steward_storage.md#storage

use super::Db;
use crate::wire::wire_enum;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};

/// What a wiki footnote cites: an item's words as they were when the steward cited them.
#[derive(Clone, Debug, PartialEq)]
pub struct Citation {
    pub id: String,
    pub item: String,
    /// The source's name then.
    pub source: String,
    pub title: String,
    /// The words of the item the steward quoted, found in it.
    pub quote: String,
    /// The item's text then.
    pub body: String,
    /// When the item happened.
    pub at: i64,
    pub created_at: i64,
}

wire_enum! {
    /// What a suggestion would change of what the person wrote.
    pub enum SuggestionAction {
        /// Rewrite an item.
        Update = "update",
        /// Take an item out.
        Retract = "retract",
        /// Rewrite the summary.
        Summary = "summary",
    }
}

wire_enum! {
    pub enum SuggestionState {
        Open = "open",
        Accepted = "accepted",
        /// The person did not want it.
        Dismissed = "dismissed",
        /// A newer suggestion on the same words took its place.
        Replaced = "replaced",
        /// What it was against changed or went (the person edited it, the page was removed).
        Void = "void",
    }
}

/// A change the steward would make to what the person wrote, waiting for them.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub id: String,
    pub page: String,
    /// The item (`i3`); none for the summary.
    pub item: Option<String>,
    pub action: SuggestionAction,
    /// What the person's words were when it was suggested.
    pub was: String,
    /// The new words; empty to take the item out.
    pub text: String,
    pub why: String,
    /// The citations of the new words.
    pub refs: Vec<String>,
    pub state: SuggestionState,
    pub created_at: i64,
    pub decided_at: Option<i64>,
}

/// Something the person has to follow up, noted by the steward: done by them, or passed to a
/// team as a goal run (`run`) and followed there.
#[derive(Clone, Debug, PartialEq)]
pub struct FollowUp {
    pub id: String,
    pub text: String,
    pub due: Option<i64>,
    pub done_at: Option<i64>,
    pub created_at: i64,
    /// The team (workspace id) the steward thinks it is for.
    pub team: Option<String>,
    /// The wiki page it is about.
    pub page: Option<String>,
    /// The goal run it went to.
    pub run: Option<String>,
    /// Why the steward closed it, when it did: what it learned that settled it. None while open,
    /// or when the person ticked it off.
    pub closed_why: Option<String>,
}

const CITATION: &str = "SELECT id, item, source, title, quote, body, at, created_at FROM steward_citations";
const SUGGESTION: &str =
    "SELECT id, page, item, action, was, text, why, refs, state, created_at, decided_at FROM steward_suggestions";
const FOLLOW_UP: &str =
    "SELECT id, text, due, done_at, created_at, team, page, run, closed_why FROM steward_follow_ups";

fn citation_of(r: &rusqlite::Row) -> rusqlite::Result<Citation> {
    Ok(Citation {
        id: r.get(0)?,
        item: r.get(1)?,
        source: r.get(2)?,
        title: r.get(3)?,
        quote: r.get(4)?,
        body: r.get(5)?,
        at: r.get(6)?,
        created_at: r.get(7)?,
    })
}

fn suggestion_of(r: &rusqlite::Row) -> rusqlite::Result<Suggestion> {
    let (action, refs, state): (String, String, String) = (r.get(3)?, r.get(7)?, r.get(8)?);
    Ok(Suggestion {
        id: r.get(0)?,
        page: r.get(1)?,
        item: r.get(2)?,
        action: SuggestionAction::parse(&action).unwrap_or(SuggestionAction::Update),
        was: r.get(4)?,
        text: r.get(5)?,
        why: r.get(6)?,
        refs: serde_json::from_str(&refs).unwrap_or_default(),
        state: SuggestionState::parse(&state).unwrap_or(SuggestionState::Dismissed),
        created_at: r.get(9)?,
        decided_at: r.get(10)?,
    })
}

fn follow_up_of(r: &rusqlite::Row) -> rusqlite::Result<FollowUp> {
    Ok(FollowUp {
        id: r.get(0)?,
        text: r.get(1)?,
        due: r.get(2)?,
        done_at: r.get(3)?,
        created_at: r.get(4)?,
        team: r.get(5)?,
        page: r.get(6)?,
        run: r.get(7)?,
        closed_why: r.get(8)?,
    })
}

impl Db {
    pub fn put_citation(&self, c: &Citation) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO steward_citations (id, item, source, title, quote, body, at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![c.id, c.item, c.source, c.title, c.quote, c.body, c.at, c.created_at],
        )?;
        Ok(())
    }

    pub fn citation(&self, id: &str) -> Result<Option<Citation>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(&format!("{CITATION} WHERE id = ?1"), params![id], citation_of).optional()?)
    }

    /// Keep suggestion `s`; an open one for the same page and item gives way to it.
    pub fn put_suggestion(&self, s: &Suggestion) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE steward_suggestions SET state = 'replaced', decided_at = ?3
             WHERE page = ?1 AND item IS ?2 AND state = 'open' AND id != ?4",
            params![s.page, s.item, s.created_at, s.id],
        )?;
        tx.execute(
            "INSERT INTO steward_suggestions (id, page, item, action, was, text, why, refs, state, created_at, decided_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET state = ?9, decided_at = ?11",
            params![
                s.id,
                s.page,
                s.item,
                s.action.as_str(),
                s.was,
                s.text,
                s.why,
                serde_json::to_string(&s.refs)?,
                s.state.as_str(),
                s.created_at,
                s.decided_at
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn suggestion(&self, id: &str) -> Result<Option<Suggestion>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(&format!("{SUGGESTION} WHERE id = ?1"), params![id], suggestion_of).optional()?)
    }

    /// Whether the person already turned down this very suggestion: the same change to the same
    /// words of theirs.
    pub fn suggestion_dismissed(&self, s: &Suggestion) -> Result<bool> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(
            "SELECT COUNT(*) > 0 FROM steward_suggestions
             WHERE state = 'dismissed' AND page = ?1 AND item IS ?2 AND action = ?3 AND was = ?4 AND text = ?5",
            params![s.page, s.item, s.action.as_str(), s.was, s.text],
            |r| r.get(0),
        )?)
    }

    /// Page `page` (its path) went: its open suggestions become void, its mark goes, and a
    /// follow-up naming it by `title` (when no page of that name is left) names none.
    pub fn wiki_page_gone(&self, page: &str, title: Option<&str>, at: i64) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE steward_suggestions SET state = 'void', decided_at = ?2 WHERE page = ?1 AND state = 'open'",
            params![page, at],
        )?;
        tx.execute("DELETE FROM steward_wiki_marks WHERE page = ?1", params![page])?;
        if let Some(title) = title {
            tx.execute("UPDATE steward_follow_ups SET page = NULL WHERE page = ?1", params![title])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The suggestions waiting for the person, oldest first.
    pub fn open_suggestions(&self) -> Result<Vec<Suggestion>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!("{SUGGESTION} WHERE state = 'open' ORDER BY created_at, id"))?;
        let rows = stmt.query_map([], suggestion_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn put_follow_up(&self, f: &FollowUp) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO steward_follow_ups (id, text, due, done_at, created_at, team, page, run, closed_why)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET text = ?2, due = ?3, done_at = ?4, team = ?6, page = ?7, run = ?8, closed_why = ?9",
            params![f.id, f.text, f.due, f.done_at, f.created_at, f.team, f.page, f.run, f.closed_why],
        )?;
        Ok(())
    }

    pub fn drop_follow_up(&self, id: &str) -> Result<()> {
        self.0.lock().unwrap().execute("DELETE FROM steward_follow_ups WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Follow-ups not done, and those done since `done_since`, the open ones first.
    pub fn follow_ups(&self, done_since: i64) -> Result<Vec<FollowUp>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "{FOLLOW_UP} WHERE done_at IS NULL OR done_at >= ?1 ORDER BY done_at IS NOT NULL, COALESCE(due, created_at)"
        ))?;
        let rows = stmt.query_map(params![done_since], follow_up_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The open follow-ups whose due time has come by `now` and was not yet told the person of,
    /// due after `after`, oldest due first.
    pub fn follow_ups_due(&self, now: i64, after: i64) -> Result<Vec<FollowUp>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "{FOLLOW_UP} WHERE done_at IS NULL AND due <= ?1 AND due > ?2 AND reminded_due IS NOT due ORDER BY due"
        ))?;
        let rows = stmt.query_map(params![now, after], follow_up_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Write `m`, telling the person follow-up `id` is due at `due`, into the conversation (and
    /// the WeChat outbox as `weixin`), once for that due time: whether it was written.
    pub fn add_due_note(
        &self,
        m: &super::Message,
        id: &str,
        due: i64,
        weixin: Option<super::WeixinDelivery>,
    ) -> Result<bool> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let n = tx.execute(
            "UPDATE steward_follow_ups SET reminded_due = ?2 WHERE id = ?1 AND done_at IS NULL AND reminded_due IS NOT ?2",
            params![id, due],
        )?;
        if n > 0 {
            super::steward::add_message_in(&tx, m)?;
            if let Some(w) = weixin {
                super::weixin::put_outbox_in(&tx, &m.id, super::OutboxKind::Due, w, m.at)?;
            }
        }
        tx.commit()?;
        Ok(n > 0)
    }

    pub fn follow_up(&self, id: &str) -> Result<Option<FollowUp>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(&format!("{FOLLOW_UP} WHERE id = ?1"), params![id], follow_up_of).optional()?)
    }

    /// Note that follow-up `id` went to goal run `run`, while it still went to `was` (none: never
    /// sent; else the run that stopped or failed): whether it was.
    pub fn follow_up_sent(&self, id: &str, run: &str, was: Option<&str>) -> Result<bool> {
        let n = self
            .0
            .lock()
            .unwrap()
            .execute("UPDATE steward_follow_ups SET run = ?2 WHERE id = ?1 AND run IS ?3", params![id, run, was])?;
        Ok(n > 0)
    }

    /// The steward changed page `page` (its path) at `at`.
    pub fn wiki_changed(&self, page: &str, at: i64) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO steward_wiki_marks (page, changed_at) VALUES (?1, ?2)
             ON CONFLICT(page) DO UPDATE SET changed_at = ?2",
            params![page, at],
        )?;
        Ok(())
    }

    /// The person opened page `page` at `at`: whether the steward had changed it since they last
    /// did.
    pub fn wiki_seen(&self, page: &str, at: i64) -> Result<bool> {
        let n = self.0.lock().unwrap().execute(
            "UPDATE steward_wiki_marks SET seen_at = ?2 WHERE page = ?1 AND changed_at > COALESCE(seen_at, 0)",
            params![page, at],
        )?;
        Ok(n > 0)
    }

    /// The pages the steward changed since the person last opened them.
    pub fn wiki_unseen(&self) -> Result<std::collections::HashSet<String>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT page FROM steward_wiki_marks WHERE changed_at > COALESCE(seen_at, 0)")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
