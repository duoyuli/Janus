//! What the steward keeps in the database beside its wiki's files: each citation as it was when
//! cited (the words stay after the item they came from is gone), the changes it suggests to what
//! the person wrote, the follow-ups noted for the person, and when it last changed each page
//! and the person last opened it (the pages it changed that they have not seen).

use crate::settling::Resettle;
use janus_store::Db;

use anyhow::Result;
use janus_base::wire_enum;
use janus_store::wire;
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
        Adopted = "adopted",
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

wire_enum! {
    /// Where a follow-up stands. Every state but `Open` keeps it from being noted again.
    pub enum FollowUpState {
        Open = "open",
        /// The person did it.
        Done = "done",
        /// The person ignored it (「忽略」): not something to follow up.
        Dismissed = "dismissed",
        /// The steward closed it, on what it learned (`closed_why`).
        Closed = "closed",
        /// The person deleted it: in no list any more, kept so it is not noted again.
        Deleted = "deleted",
    }
}

impl FollowUpState {
    /// Settled by the person: done, ignored or deleted.
    pub fn by_person(self) -> bool {
        matches!(self, Self::Done | Self::Dismissed | Self::Deleted)
    }
}

/// Where a follow-up stands, with what each state holds: when it left open, and why the steward
/// closed it. Stored as `state`, `closed_at` and `closed_why`.
#[derive(Clone, Debug, PartialEq)]
pub enum Standing {
    Open,
    /// The person did it, at `at`.
    Done {
        at: i64,
    },
    /// The person ignored it, at `at`.
    Dismissed {
        at: i64,
    },
    /// The steward closed it at `at`, on what it learned (`why`).
    Closed {
        at: i64,
        why: String,
    },
    /// The person deleted it, at `at`.
    Deleted {
        at: i64,
    },
}

impl Standing {
    pub fn state(&self) -> FollowUpState {
        match self {
            Standing::Open => FollowUpState::Open,
            Standing::Done { .. } => FollowUpState::Done,
            Standing::Dismissed { .. } => FollowUpState::Dismissed,
            Standing::Closed { .. } => FollowUpState::Closed,
            Standing::Deleted { .. } => FollowUpState::Deleted,
        }
    }

    /// When it left open; none while open.
    pub fn closed_at(&self) -> Option<i64> {
        match self {
            Standing::Open => None,
            Standing::Done { at } | Standing::Dismissed { at } | Standing::Deleted { at } => Some(*at),
            Standing::Closed { at, .. } => Some(*at),
        }
    }

    fn why(&self) -> Option<&str> {
        match self {
            Standing::Closed { why, .. } => Some(why),
            _ => None,
        }
    }

    /// As stored: `state`, `closed_at` and `closed_why`.
    fn of(state: FollowUpState, at: Option<i64>, why: Option<String>) -> Standing {
        let at = at.unwrap_or_default();
        match state {
            FollowUpState::Open => Standing::Open,
            FollowUpState::Done => Standing::Done { at },
            FollowUpState::Dismissed => Standing::Dismissed { at },
            FollowUpState::Closed => Standing::Closed { at, why: why.unwrap_or_default() },
            FollowUpState::Deleted => Standing::Deleted { at },
        }
    }
}

wire_enum! {
    /// Who noted a follow-up. The steward sees and keeps every follow-up true whoever noted it.
    pub enum FollowUpSource {
        /// The steward, from the person's information (`add_follow_up`).
        Steward = "steward",
        /// Janus, from a consolidation of a project's memory.
        Consolidation = "consolidation",
    }
}

/// Who noted a follow-up, with what only that one has.
#[derive(Clone, Debug, PartialEq)]
pub enum NotedBy {
    /// The steward, from the person's information (`add_follow_up`).
    Steward,
    /// Janus, from consolidation `consolidation` (its Solo's id), with what it wrote of it for the
    /// goal (`detail`): the memories it kept of the person's corrections, what the person said and
    /// to whom, and what is asked.
    /// Kept as written, not worked out again when read: the memories may have changed since.
    Consolidation { consolidation: String, detail: String },
}

impl NotedBy {
    pub fn source(&self) -> FollowUpSource {
        match self {
            NotedBy::Steward => FollowUpSource::Steward,
            NotedBy::Consolidation { .. } => FollowUpSource::Consolidation,
        }
    }
}

/// Where a follow-up went: a goal run of a team, or a chat (a Solo, with the steward's dispatch
/// that says who it is with and where it works), by the run's or the chat's id.
#[derive(Clone, Debug, PartialEq)]
pub struct Sent {
    pub to: crate::store::projects::DispatchTarget,
    pub run: String,
}

/// Something the person has to follow up: done by them, or passed on as a goal run or as
/// a chat (`sent`) and followed there.
#[derive(Clone, Debug, PartialEq)]
pub struct FollowUp {
    pub id: String,
    pub text: String,
    pub due: Option<i64>,
    pub standing: Standing,
    pub created_at: i64,
    pub by: NotedBy,
    /// The project (its id) it is thought to be for, or that it went to; none for none of them.
    pub project: Option<String>,
    /// The wiki page it is about.
    pub page: Option<String>,
    /// The goal run or the chat it went to.
    pub sent: Option<Sent>,
}

impl FollowUp {
    pub fn is_open(&self) -> bool {
        self.standing == Standing::Open
    }

    pub fn state(&self) -> FollowUpState {
        self.standing.state()
    }
}

const CITATION: &str = "SELECT id, item, source, title, quote, body, at, created_at FROM steward_citations";
const SUGGESTION: &str =
    "SELECT id, page, item, action, was, text, why, refs, state, created_at, decided_at FROM steward_suggestions";
const FOLLOW_UP: &str = "SELECT id, text, due, state, closed_at, created_at, project, page, run_id, closed_why, source,
    sent_to, consolidation, detail FROM steward_follow_ups";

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
    Ok(Suggestion {
        id: r.get(0)?,
        page: r.get(1)?,
        item: r.get(2)?,
        action: wire(r, 3, SuggestionAction::parse)?,
        was: r.get(4)?,
        text: r.get(5)?,
        why: r.get(6)?,
        refs: super::json(r, 7)?,
        state: wire(r, 8, SuggestionState::parse)?,
        created_at: r.get(9)?,
        decided_at: r.get(10)?,
    })
}

fn follow_up_of(r: &rusqlite::Row) -> rusqlite::Result<FollowUp> {
    use crate::store::projects::DispatchTarget;
    let state = wire(r, 3, FollowUpState::parse)?;
    let sent = match (r.get::<_, Option<String>>(8)?, super::wire_or_none(r, 11, DispatchTarget::parse)?) {
        (Some(run), Some(to)) => Some(Sent { to, run }),
        _ => None,
    };
    Ok(FollowUp {
        id: r.get(0)?,
        text: r.get(1)?,
        due: r.get(2)?,
        standing: Standing::of(state, r.get(4)?, r.get(9)?),
        created_at: r.get(5)?,
        by: match (wire(r, 10, FollowUpSource::parse)?, r.get::<_, Option<String>>(12)?) {
            (FollowUpSource::Steward, _) => NotedBy::Steward,
            (FollowUpSource::Consolidation, Some(consolidation)) => {
                NotedBy::Consolidation { consolidation, detail: r.get(13)? }
            }
            (FollowUpSource::Consolidation, None) => {
                return Err(rusqlite::Error::InvalidColumnType(
                    12,
                    "consolidation".into(),
                    rusqlite::types::Type::Null,
                ));
            }
        },
        project: r.get(6)?,
        page: r.get(7)?,
        sent,
    })
}

/// The queries of the steward's wiki.
pub trait WikiDb {
    fn put_citation(&self, c: &Citation) -> Result<()>;

    fn citation(&self, id: &str) -> Result<Option<Citation>>;

    /// Keep suggestion `s`; an open one for the same page and item gives way to it.
    fn put_suggestion(&self, s: &Suggestion) -> Result<()>;

    fn suggestion(&self, id: &str) -> Result<Option<Suggestion>>;

    /// Whether the person already turned down this very suggestion: the same change to the same
    /// words of theirs.
    fn suggestion_dismissed(&self, s: &Suggestion) -> Result<bool>;

    /// Page `page` (its path) went: its open suggestions become void, its mark goes, and a
    /// follow-up naming it by `title` (when no page of that name is left) names none.
    fn wiki_page_gone(&self, page: &str, title: Option<&str>, at: i64) -> Result<()>;

    /// Page `from` (its path) goes by `to` now: its suggestions, those turned down too, and its mark go with it.
    fn wiki_page_renamed(&self, from: &str, to: &str) -> Result<()>;

    /// The suggestions waiting for the person, oldest first.
    fn open_suggestions(&self) -> Result<Vec<Suggestion>>;

    /// Keep follow-up `f`, newly noted: whether it was, none from the same consolidation being
    /// kept already.
    fn add_follow_up(&self, f: &FollowUp) -> Result<bool>;

    /// The follow-up Janus noted from consolidation `consolidation`, if it did.
    fn follow_up_of_consolidation(&self, consolidation: &str) -> Result<Option<FollowUp>>;

    /// Drop follow-up `id` for good while it is open: whether it was.
    fn drop_open_follow_up(&self, id: &str) -> Result<bool>;

    /// Put each follow-up where it is asked to stand, all in one transaction: those that stood as
    /// `from` says, which come back. One changed meanwhile stays as it is. Every change of where a
    /// follow-up stands goes through here.
    fn resettle_follow_ups(&self, asked: Vec<Resettle>) -> Result<Vec<Resettle>>;

    /// Change the words and due time of open follow-up `id`, while they are still `was`: whether
    /// they were.
    fn reword_follow_up(&self, id: &str, now: (&str, Option<i64>), was: (&str, Option<i64>)) -> Result<bool>;

    /// Follow-ups open, and those closed since `closed_since` but not deleted: the open ones
    /// first, by due time, then the closed ones, latest first.
    fn follow_ups(&self, closed_since: i64) -> Result<Vec<FollowUp>>;

    /// Every follow-up no longer open, deleted ones too, closed since `since`, latest first.
    fn closed_follow_ups(&self, since: i64) -> Result<Vec<FollowUp>>;

    /// The follow-ups a new one must not repeat: the open ones, those the person ignored or
    /// deleted, and the rest closed since `closed_since`.
    fn follow_ups_not_to_repeat(&self, closed_since: i64) -> Result<Vec<FollowUp>>;

    /// The open follow-ups whose due time has come by `now` and was not yet told the person of,
    /// due after `after`, oldest due first.
    fn follow_ups_due(&self, now: i64, after: i64) -> Result<Vec<FollowUp>>;

    /// Write `m`, telling the person each follow-up of `due` (its id and due time) is due, into the
    /// conversation (and the WeChat outbox as `wechat`), once for those due times: whether it was
    /// written. One of them settled or told of meanwhile, nothing is.
    fn add_due_note(
        &self,
        m: &super::Message,
        due: &[(&str, i64)],
        wechat: Option<crate::store::wechat::WechatDelivery>,
    ) -> Result<bool>;

    fn follow_up(&self, id: &str) -> Result<Option<FollowUp>>;

    /// Note that follow-up `id` goes to `sent`, a goal run or a chat in project `project` (or back to
    /// where it went before and the project it had), while it still goes to run or chat `was` (none:
    /// never sent; else the one that stopped, failed or was deleted, or the one it was about to go
    /// to): whether it was.
    fn follow_up_sent(&self, id: &str, to: (Option<&str>, Option<&Sent>), was: Option<&str>) -> Result<bool>;

    /// The steward changed page `page` (its path) at `at`.
    fn wiki_changed(&self, page: &str, at: i64) -> Result<()>;

    /// The person opened page `page` at `at`: whether the steward had changed it since they last
    /// did.
    fn wiki_seen(&self, page: &str, at: i64) -> Result<bool>;

    /// The pages the steward changed since the person last opened them.
    fn wiki_unseen(&self) -> Result<std::collections::HashSet<String>>;
}

impl WikiDb for Db {
    fn put_citation(&self, c: &Citation) -> Result<()> {
        self.conn().execute(
            "INSERT INTO steward_citations (id, item, source, title, quote, body, at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![c.id, c.item, c.source, c.title, c.quote, c.body, c.at, c.created_at],
        )?;
        Ok(())
    }

    fn citation(&self, id: &str) -> Result<Option<Citation>> {
        let conn = self.conn();
        Ok(conn.query_row(&format!("{CITATION} WHERE id = ?1"), params![id], citation_of).optional()?)
    }

    fn put_suggestion(&self, s: &Suggestion) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE steward_suggestions SET state = ?5, decided_at = ?3
             WHERE page = ?1 AND item IS ?2 AND state = ?6 AND id != ?4",
            params![
                s.page,
                s.item,
                s.created_at,
                s.id,
                SuggestionState::Replaced.as_str(),
                SuggestionState::Open.as_str()
            ],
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

    fn suggestion(&self, id: &str) -> Result<Option<Suggestion>> {
        let conn = self.conn();
        Ok(conn.query_row(&format!("{SUGGESTION} WHERE id = ?1"), params![id], suggestion_of).optional()?)
    }

    fn suggestion_dismissed(&self, s: &Suggestion) -> Result<bool> {
        let conn = self.conn();
        Ok(conn.query_row(
            "SELECT COUNT(*) > 0 FROM steward_suggestions
             WHERE state = ?6 AND page = ?1 AND item IS ?2 AND action = ?3 AND was = ?4 AND text = ?5",
            params![s.page, s.item, s.action.as_str(), s.was, s.text, SuggestionState::Dismissed.as_str()],
            |r| r.get(0),
        )?)
    }

    fn wiki_page_gone(&self, page: &str, title: Option<&str>, at: i64) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE steward_suggestions SET state = ?3, decided_at = ?2 WHERE page = ?1 AND state = ?4",
            params![page, at, SuggestionState::Void.as_str(), SuggestionState::Open.as_str()],
        )?;
        tx.execute("DELETE FROM steward_wiki_marks WHERE page = ?1", params![page])?;
        if let Some(title) = title {
            tx.execute("UPDATE steward_follow_ups SET page = NULL WHERE page = ?1", params![title])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn wiki_page_renamed(&self, from: &str, to: &str) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("UPDATE steward_suggestions SET page = ?2 WHERE page = ?1", params![from, to])?;
        tx.execute("UPDATE OR REPLACE steward_wiki_marks SET page = ?2 WHERE page = ?1", params![from, to])?;
        tx.commit()?;
        Ok(())
    }

    fn open_suggestions(&self) -> Result<Vec<Suggestion>> {
        self.rows(
            &format!("{SUGGESTION} WHERE state = ?1 ORDER BY created_at, id"),
            params![SuggestionState::Open.as_str()],
            suggestion_of,
        )
    }

    fn add_follow_up(&self, f: &FollowUp) -> Result<bool> {
        let s = &f.standing;
        let (consolidation, detail) = match &f.by {
            NotedBy::Steward => (None, ""),
            NotedBy::Consolidation { consolidation, detail } => (Some(consolidation), detail.as_str()),
        };
        let n = self.conn().execute(
            "INSERT INTO steward_follow_ups (id, text, due, state, closed_at, created_at, project, page, run_id, closed_why,
                 source, sent_to, consolidation, detail)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT (consolidation) WHERE consolidation IS NOT NULL DO NOTHING",
            params![
                f.id,
                f.text,
                f.due,
                s.state().as_str(),
                s.closed_at(),
                f.created_at,
                f.project,
                f.page,
                f.sent.as_ref().map(|t| &t.run),
                s.why(),
                f.by.source().as_str(),
                f.sent.as_ref().map(|t| t.to.as_str()),
                consolidation,
                detail
            ],
        )?;
        Ok(n > 0)
    }

    fn follow_up_of_consolidation(&self, consolidation: &str) -> Result<Option<FollowUp>> {
        let conn = self.conn();
        Ok(conn
            .query_row(&format!("{FOLLOW_UP} WHERE consolidation = ?1"), params![consolidation], follow_up_of)
            .optional()?)
    }

    fn drop_open_follow_up(&self, id: &str) -> Result<bool> {
        let n = self.conn().execute(
            "DELETE FROM steward_follow_ups WHERE id = ?1 AND state = ?2",
            params![id, FollowUpState::Open.as_str()],
        )?;
        Ok(n > 0)
    }

    fn resettle_follow_ups(&self, asked: Vec<Resettle>) -> Result<Vec<Resettle>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut changed = vec![];
        for c in asked {
            // One settled without a time reads as settled at 0 (`Standing::of`).
            let n = tx.execute(
                "UPDATE steward_follow_ups SET state = ?4, closed_at = ?5, closed_why = ?6
                 WHERE id = ?1 AND state = ?2 AND (?3 IS NULL OR COALESCE(closed_at, 0) = ?3)",
                params![
                    c.id,
                    c.from.state().as_str(),
                    c.from.closed_at(),
                    c.to.state().as_str(),
                    c.to.closed_at(),
                    c.to.why()
                ],
            )?;
            if n > 0 {
                changed.push(c);
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    fn reword_follow_up(&self, id: &str, (text, due): (&str, Option<i64>), was: (&str, Option<i64>)) -> Result<bool> {
        let n = self.conn().execute(
            "UPDATE steward_follow_ups SET text = ?2, due = ?3
             WHERE id = ?1 AND state = ?6 AND text = ?4 AND due IS ?5",
            params![id, text, due, was.0, was.1, FollowUpState::Open.as_str()],
        )?;
        Ok(n > 0)
    }

    fn follow_ups(&self, closed_since: i64) -> Result<Vec<FollowUp>> {
        self.rows(
            &format!(
                "{FOLLOW_UP} WHERE state = ?2 OR (state <> ?3 AND closed_at >= ?1)
             ORDER BY state <> ?2, CASE WHEN state = ?2 THEN COALESCE(due, created_at) ELSE -closed_at END"
            ),
            params![closed_since, FollowUpState::Open.as_str(), FollowUpState::Deleted.as_str()],
            follow_up_of,
        )
    }

    fn closed_follow_ups(&self, since: i64) -> Result<Vec<FollowUp>> {
        self.rows(
            &format!("{FOLLOW_UP} WHERE state <> ?2 AND closed_at >= ?1 ORDER BY closed_at DESC"),
            params![since, FollowUpState::Open.as_str()],
            follow_up_of,
        )
    }

    fn follow_ups_not_to_repeat(&self, closed_since: i64) -> Result<Vec<FollowUp>> {
        self.rows(
            &format!("{FOLLOW_UP} WHERE state IN (?2, ?3, ?4) OR closed_at >= ?1"),
            params![
                closed_since,
                FollowUpState::Open.as_str(),
                FollowUpState::Dismissed.as_str(),
                FollowUpState::Deleted.as_str()
            ],
            follow_up_of,
        )
    }

    fn follow_ups_due(&self, now: i64, after: i64) -> Result<Vec<FollowUp>> {
        self.rows(
            &format!(
                "{FOLLOW_UP} WHERE state = ?3 AND due <= ?1 AND due > ?2 AND reminded_due IS NOT due ORDER BY due"
            ),
            params![now, after, FollowUpState::Open.as_str()],
            follow_up_of,
        )
    }

    fn add_due_note(
        &self,
        m: &super::Message,
        due: &[(&str, i64)],
        wechat: Option<crate::store::wechat::WechatDelivery>,
    ) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for (id, due) in due {
            let n = tx.execute(
                "UPDATE steward_follow_ups SET reminded_due = ?2 \
                 WHERE id = ?1 AND due = ?2 AND state = ?3 AND reminded_due IS NOT ?2",
                params![id, due, FollowUpState::Open.as_str()],
            )?;
            if n == 0 {
                return Ok(false);
            }
        }
        crate::store::add_message_in(&tx, m)?;
        if let Some(w) = wechat {
            super::wechat::put_outbox_in(&tx, &m.id, crate::store::wechat::OutboxKind::Due, w, m.at)?;
        }
        tx.commit()?;
        Ok(true)
    }

    fn follow_up(&self, id: &str) -> Result<Option<FollowUp>> {
        let conn = self.conn();
        Ok(conn.query_row(&format!("{FOLLOW_UP} WHERE id = ?1"), params![id], follow_up_of).optional()?)
    }

    fn follow_up_sent(
        &self,
        id: &str,
        (project, sent): (Option<&str>, Option<&Sent>),
        was: Option<&str>,
    ) -> Result<bool> {
        let n = self.conn().execute(
            "UPDATE steward_follow_ups SET run_id = ?2, sent_to = ?5, project = ?3 WHERE id = ?1 AND run_id IS ?4",
            params![id, sent.map(|t| &t.run), project, was, sent.map(|t| t.to.as_str())],
        )?;
        Ok(n > 0)
    }

    fn wiki_changed(&self, page: &str, at: i64) -> Result<()> {
        self.conn().execute(
            "INSERT INTO steward_wiki_marks (page, changed_at) VALUES (?1, ?2)
             ON CONFLICT(page) DO UPDATE SET changed_at = ?2",
            params![page, at],
        )?;
        Ok(())
    }

    fn wiki_seen(&self, page: &str, at: i64) -> Result<bool> {
        let n = self.conn().execute(
            "UPDATE steward_wiki_marks SET seen_at = ?2 WHERE page = ?1 AND changed_at > COALESCE(seen_at, 0)",
            params![page, at],
        )?;
        Ok(n > 0)
    }

    fn wiki_unseen(&self) -> Result<std::collections::HashSet<String>> {
        self.rows("SELECT page FROM steward_wiki_marks WHERE changed_at > COALESCE(seen_at, 0)", [], |r| r.get(0))
    }
}
