//! The steward's routines (`steward_routines`): what the person asked it once to do from then on,
//! each a proposal until they agree, and every time one was done (`steward_routine_runs`). When one
//! was done last, what is due and how far it read are all read from its runs.

use super::channels::{ChannelKind, Delivery, OutboxKind, put_outbox_in};
use super::{Item, Message, Via, activity::Activity, item_of, json, wire_or_none};
use anyhow::{Context, Result, bail};
use janus_base::wire_enum;
use janus_kernel::when::Try;
use janus_store::{Db, wire};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

wire_enum! {
    /// Where a routine stands. A row is never removed while the steward's data is kept, so its
    /// number stays its own.
    pub enum RoutineState {
        /// The steward proposed it, or a change of another (`Routine::replaces`); it waits for the
        /// person.
        Proposed = "proposed",
        /// The person did not want it.
        Declined = "declined",
        /// No longer a routine of its own: a later proposal took its place, or it changed the one
        /// it was for.
        Replaced = "replaced",
        Active = "active",
        Paused = "paused",
        Deleted = "deleted",
    }
}

impl RoutineState {
    /// Whether the person agreed to it and has not deleted it.
    pub fn kept(self) -> bool {
        matches!(self, RoutineState::Active | RoutineState::Paused)
    }
}

/// When a routine is done.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Trigger {
    /// By the clock: a cron expression in Janus's time zone (`janus_model::schedule`).
    Schedule { cron: String },
    /// When items came in from one of `sources` (ids; none: any) that hold one of `words` (none:
    /// every item).
    Items { sources: Vec<String>, words: Vec<String> },
}

/// What a routine says: when it is done, what is looked at and what is written.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutineTerms {
    pub name: String,
    pub trigger: Trigger,
    pub look: String,
    pub deliver: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Routine {
    /// Its number, the N of 「同意N」.
    pub n: i64,
    pub terms: RoutineTerms,
    pub state: RoutineState,
    /// The routine this proposal changes; none for a new one.
    pub replaces: Option<i64>,
    /// The person's message it was proposed for, and where they said it: what it writes goes back
    /// there.
    pub said: String,
    pub via: Via,
    pub created_at: i64,
    /// Since when it counts: what came due or came in before is not its business. Set when the
    /// person agrees, resumes it or changes when it is done.
    pub since: i64,
}

wire_enum! {
    /// How one time a routine was done ended.
    pub enum RoutineOutcome {
        /// It wrote a draft.
        Drafted = "drafted",
        /// No draft, but follow-ups noted.
        Noted = "noted",
        /// Nothing worth writing: only the history says so.
        Nothing = "nothing",
        Failed = "failed",
        /// Paused, deleted or withdrawn while it was at it.
        Stopped = "stopped",
    }
}

impl RoutineOutcome {
    /// Whether it did what it was to do, so that time is done.
    pub fn done(self) -> bool {
        matches!(self, RoutineOutcome::Drafted | RoutineOutcome::Noted | RoutineOutcome::Nothing)
    }
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq)]
pub struct RoutineEnd {
    pub at: i64,
    pub outcome: RoutineOutcome,
    /// The draft whole, the follow-ups noted, why there was nothing, or what went wrong.
    pub words: String,
    /// Items that came in up to then are read; none when it read none of them, or not to an end.
    pub until: Option<i64>,
}

/// One time a routine was done.
#[derive(Clone, Debug, PartialEq)]
pub struct RoutineRun {
    /// The message its draft is has the same id.
    pub id: String,
    pub routine: i64,
    /// The time it was due for; none when the person asked for it.
    pub slot: Option<i64>,
    pub at: i64,
    pub made_up: bool,
    /// The items it was done for, by id, as they came in for it; none for one by the clock, or from before
    /// they were kept.
    pub items: Vec<String>,
    /// None while it is under way, or cut off with Janus.
    pub end: Option<RoutineEnd>,
}

impl RoutineRun {
    pub fn done(&self) -> bool {
        self.end.as_ref().is_some_and(|e| e.outcome.done())
    }
}

/// What a routine's runs say of when it is due.
#[derive(Clone, Debug, Default)]
pub struct RoutineRuns {
    pub last: Option<RoutineRun>,
    /// The last one begun because it was due, when it came to nothing.
    pub failed: Option<Try>,
    /// When the last that went well began, whoever asked for it.
    pub done_at: Option<i64>,
    /// Items up to when are read.
    pub until: Option<i64>,
}

const ROUTINE: &str = "SELECT n, name, trigger, look, deliver, state, replaces, said, via, created_at, since \
                       FROM steward_routines";
const RUN: &str =
    "SELECT id, routine, slot, at, made_up, ended_at, outcome, words, until, items FROM steward_routine_runs";

fn routine_of(r: &rusqlite::Row) -> rusqlite::Result<Routine> {
    Ok(Routine {
        n: r.get(0)?,
        terms: RoutineTerms { name: r.get(1)?, trigger: json(r, 2)?, look: r.get(3)?, deliver: r.get(4)? },
        state: wire(r, 5, RoutineState::parse)?,
        replaces: r.get(6)?,
        said: r.get(7)?,
        via: wire(r, 8, Via::parse)?,
        created_at: r.get(9)?,
        since: r.get(10)?,
    })
}

fn run_of(r: &rusqlite::Row) -> rusqlite::Result<RoutineRun> {
    let end = match (r.get(5)?, wire_or_none(r, 6, RoutineOutcome::parse)?) {
        (Some(at), Some(outcome)) => Some(RoutineEnd { at, outcome, words: r.get(7)?, until: r.get(8)? }),
        _ => None,
    };
    Ok(RoutineRun {
        id: r.get(0)?,
        routine: r.get(1)?,
        slot: r.get(2)?,
        at: r.get(3)?,
        made_up: r.get(4)?,
        items: json(r, 9)?,
        end,
    })
}

/// The queries of the steward's routines.
pub trait RoutineDb {
    /// Keep a proposal of `terms`, for the person's message `said` (its id and where): its number.
    /// A proposal still waiting that it takes the place of (`instead`), or that changes the same
    /// routine (`replaces`), waits no more.
    fn propose_routine(
        &self,
        terms: &RoutineTerms,
        replaces: Option<i64>,
        instead: Option<i64>,
        said: (&str, Via),
        at: i64,
    ) -> Result<i64>;

    fn routine(&self, n: i64) -> Result<Option<Routine>>;

    /// The routines the person agreed to (`active`, `paused`) and the proposals, oldest first.
    fn routines(&self) -> Result<Vec<Routine>>;

    /// The person agrees to proposal `n` at `at`, once: the number of the routine that then
    /// counts, itself or the one it changes; none when it waited no more.
    fn agree_routine(&self, n: i64, at: i64) -> Result<Option<i64>>;

    /// Set routine `n`, now `from`, to `to`; it counts anew from `at` when that is `Active`.
    /// Whether it was `from`.
    fn set_routine(&self, n: i64, from: RoutineState, to: RoutineState, at: i64) -> Result<bool>;

    /// Give a kept routine `n` new `terms`; it counts anew from `at` when it is now done at
    /// another time. Whether it was there.
    fn change_routine(&self, n: i64, terms: &RoutineTerms, at: i64) -> Result<bool>;

    fn begin_routine_run(&self, run: &RoutineRun) -> Result<()>;

    /// Run `id` ended as `end`, with what it leaves, all or nothing: the message its draft is, to
    /// go to a channel too when one is named, and the row of the activity.
    fn end_routine_run(
        &self,
        id: &str,
        end: &RoutineEnd,
        draft: Option<(&Message, Option<ChannelKind>, &Activity)>,
    ) -> Result<()>;

    /// What the runs of `n` since `since` say of when it is due; the last run whenever it was.
    fn routine_stands(&self, n: i64, since: i64) -> Result<RoutineRuns>;

    /// The newest runs of `n`, newest first; only those that wrote a draft with `drafts`.
    fn routine_runs(&self, n: i64, drafts: bool, limit: usize) -> Result<Vec<RoutineRun>>;

    /// The drafts of `n`, newest first: each one's id and when it was written.
    fn routine_drafts(&self, n: i64, limit: usize) -> Result<Vec<(String, i64)>>;

    /// The run `id` whose draft it is; none when it wrote none.
    fn routine_draft(&self, id: &str) -> Result<Option<RoutineRun>>;

    /// The routines whose drafts are among messages `ids`, by message.
    fn drafted_by(&self, ids: &[&str]) -> Result<std::collections::HashMap<String, Drafter>>;

    /// The person looked at brief or draft `id`: it and those before it of its kind are not new any more.
    /// Whether that changed anything.
    fn brief_seen(&self, id: &str) -> Result<bool>;

    /// What the person has not looked at yet: whether a daily brief is among it, and the routines with a
    /// draft that is.
    fn briefs_unseen(&self) -> Result<(bool, std::collections::HashSet<i64>)>;

    /// The items that came in after `from`, up to `to`, oldest first, each with when.
    fn items_between(&self, from: i64, to: i64) -> Result<Vec<(Item, i64)>>;
}

/// The routine that wrote a draft.
#[derive(Clone, Debug, PartialEq)]
pub struct Drafter {
    pub n: i64,
    pub name: String,
    /// Whether it is still there (`RoutineState::kept`).
    pub kept: bool,
}

fn change_in(tx: &rusqlite::Transaction, n: i64, terms: &RoutineTerms, at: i64) -> Result<bool> {
    let trigger = serde_json::to_string(&terms.trigger)?;
    let changed = tx.execute(
        "UPDATE steward_routines SET name = ?2, look = ?4, deliver = ?5, trigger = ?3,
             since = CASE WHEN trigger = ?3 THEN since ELSE ?6 END
         WHERE n = ?1 AND state IN (?7, ?8)",
        params![
            n,
            terms.name,
            trigger,
            terms.look,
            terms.deliver,
            at,
            RoutineState::Active.as_str(),
            RoutineState::Paused.as_str()
        ],
    )?;
    Ok(changed > 0)
}

/// The changes proposed of routine `n` no longer wait for the person.
fn drop_changes(tx: &rusqlite::Transaction, n: i64, at: i64) -> Result<()> {
    tx.execute(
        "UPDATE steward_routines SET state = ?1, decided_at = ?2 WHERE state = ?3 AND replaces = ?4",
        params![RoutineState::Replaced.as_str(), at, RoutineState::Proposed.as_str(), n],
    )?;
    Ok(())
}

impl RoutineDb for Db {
    fn propose_routine(
        &self,
        terms: &RoutineTerms,
        replaces: Option<i64>,
        instead: Option<i64>,
        said: (&str, Via),
        at: i64,
    ) -> Result<i64> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE steward_routines SET state = ?1, decided_at = ?2 WHERE state = ?3 AND (n = ?4 OR replaces = ?5)",
            params![RoutineState::Replaced.as_str(), at, RoutineState::Proposed.as_str(), instead, replaces],
        )?;
        tx.execute(
            "INSERT INTO steward_routines (name, trigger, look, deliver, state, replaces, said, via, created_at, since)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![
                terms.name,
                serde_json::to_string(&terms.trigger)?,
                terms.look,
                terms.deliver,
                RoutineState::Proposed.as_str(),
                replaces,
                said.0,
                said.1.as_str(),
                at
            ],
        )?;
        let n = tx.last_insert_rowid();
        tx.commit()?;
        Ok(n)
    }

    fn routine(&self, n: i64) -> Result<Option<Routine>> {
        let conn = self.conn();
        Ok(conn.query_row(&format!("{ROUTINE} WHERE n = ?1"), params![n], routine_of).optional()?)
    }

    fn routines(&self) -> Result<Vec<Routine>> {
        self.rows(
            &format!("{ROUTINE} WHERE state IN (?1, ?2, ?3) ORDER BY n"),
            params![RoutineState::Active.as_str(), RoutineState::Paused.as_str(), RoutineState::Proposed.as_str()],
            routine_of,
        )
    }

    fn agree_routine(&self, n: i64, at: i64) -> Result<Option<i64>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let proposal = tx
            .query_row(
                &format!("{ROUTINE} WHERE n = ?1 AND state = ?2"),
                params![n, RoutineState::Proposed.as_str()],
                routine_of,
            )
            .optional()?;
        let Some(p) = proposal else { return Ok(None) };
        let becomes = match p.replaces {
            None => RoutineState::Active,
            Some(changed) => {
                if !change_in(&tx, changed, &p.terms, at)? {
                    bail!("要改的那一份已经删掉了");
                }
                RoutineState::Replaced
            }
        };
        tx.execute(
            "UPDATE steward_routines SET state = ?2, decided_at = ?3, since = ?3 WHERE n = ?1",
            params![n, becomes.as_str(), at],
        )?;
        tx.commit()?;
        Ok(Some(p.replaces.unwrap_or(n)))
    }

    fn set_routine(&self, n: i64, from: RoutineState, to: RoutineState, at: i64) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let changed = tx.execute(
            "UPDATE steward_routines SET state = ?3, decided_at = ?4,
                 since = CASE WHEN ?3 = ?5 THEN ?4 ELSE since END
             WHERE n = ?1 AND state = ?2",
            params![n, from.as_str(), to.as_str(), at, RoutineState::Active.as_str()],
        )?;
        // A change proposed of one that is gone could not be agreed to.
        if changed > 0 && to == RoutineState::Deleted {
            drop_changes(&tx, n, at)?;
        }
        tx.commit()?;
        Ok(changed > 0)
    }

    fn change_routine(&self, n: i64, terms: &RoutineTerms, at: i64) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let changed = change_in(&tx, n, terms, at)?;
        // A change proposed before the person made their own would undo it.
        if changed {
            drop_changes(&tx, n, at)?;
        }
        tx.commit()?;
        Ok(changed)
    }

    fn begin_routine_run(&self, run: &RoutineRun) -> Result<()> {
        self.conn().execute(
            "INSERT INTO steward_routine_runs (id, routine, slot, at, made_up, items) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![run.id, run.routine, run.slot, run.at, run.made_up, serde_json::to_string(&run.items)?],
        )?;
        Ok(())
    }

    fn end_routine_run(
        &self,
        id: &str,
        end: &RoutineEnd,
        draft: Option<(&Message, Option<ChannelKind>, &Activity)>,
    ) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let ended = tx.execute(
            "UPDATE steward_routine_runs SET ended_at = ?2, outcome = ?3, words = ?4, until = ?5, seen = ?6 WHERE id = ?1",
            params![id, end.at, end.outcome.as_str(), end.words, end.until, end.outcome != RoutineOutcome::Drafted],
        )?;
        // Everything was forgotten meanwhile: nothing comes back.
        if ended == 0 {
            return Ok(());
        }
        if let Some((m, to, activity)) = draft {
            super::add_message_in(&tx, m)?;
            super::add_activity_in(&tx, activity)?;
            if let Some(to) = to {
                put_outbox_in(&tx, &m.id, to, OutboxKind::Routine, Delivery::Pending, m.at)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn routine_stands(&self, n: i64, since: i64) -> Result<RoutineRuns> {
        let conn = self.conn();
        let one = |sql: &str, p: &[&dyn rusqlite::ToSql]| conn.query_row(sql, p, run_of).optional();
        let last = one(&format!("{RUN} WHERE routine = ?1 ORDER BY at DESC, id DESC LIMIT 1"), &[&n])?;
        let tried = one(
            &format!("{RUN} WHERE routine = ?1 AND at >= ?2 AND slot IS NOT NULL ORDER BY at DESC, id DESC LIMIT 1"),
            &[&n, &since],
        )?;
        let (done_at, until) = conn
            .query_row(
                "SELECT max(at), max(until) FROM steward_routine_runs
                 WHERE routine = ?1 AND at >= ?2 AND outcome IN (?3, ?4, ?5)",
                params![
                    n,
                    since,
                    RoutineOutcome::Drafted.as_str(),
                    RoutineOutcome::Noted.as_str(),
                    RoutineOutcome::Nothing.as_str()
                ],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .context("读以前写过的记录")?;
        let failed =
            tried.filter(|t| !t.done()).and_then(|t| t.slot.map(|slot| Try { slot, at: t.at, made_up: t.made_up }));
        Ok(RoutineRuns { last, failed, done_at, until })
    }

    fn routine_runs(&self, n: i64, drafts: bool, limit: usize) -> Result<Vec<RoutineRun>> {
        self.rows(
            &format!("{RUN} WHERE routine = ?1 AND (NOT ?2 OR outcome = ?3) ORDER BY at DESC, id DESC LIMIT ?4"),
            params![n, drafts, RoutineOutcome::Drafted.as_str(), limit as i64],
            run_of,
        )
    }

    fn routine_drafts(&self, n: i64, limit: usize) -> Result<Vec<(String, i64)>> {
        self.rows(
            "SELECT id, COALESCE(ended_at, at) FROM steward_routine_runs WHERE routine = ?1 AND outcome = ?2
             ORDER BY at DESC, id DESC LIMIT ?3",
            params![n, RoutineOutcome::Drafted.as_str(), limit as i64],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    fn routine_draft(&self, id: &str) -> Result<Option<RoutineRun>> {
        let conn = self.conn();
        let drafted = RoutineOutcome::Drafted.as_str();
        Ok(conn.query_row(&format!("{RUN} WHERE id = ?1 AND outcome = ?2"), params![id, drafted], run_of).optional()?)
    }

    fn drafted_by(&self, ids: &[&str]) -> Result<std::collections::HashMap<String, Drafter>> {
        let rows: Vec<(String, Drafter)> = self.rows(
            "SELECT u.id, r.n, r.name, r.state FROM steward_routine_runs u JOIN steward_routines r ON r.n = u.routine
             WHERE u.id IN (SELECT value FROM json_each(?1))",
            params![serde_json::to_string(ids)?],
            |r| {
                let kept = wire(r, 3, RoutineState::parse)?.kept();
                Ok((r.get(0)?, Drafter { n: r.get(1)?, name: r.get(2)?, kept }))
            },
        )?;
        Ok(rows.into_iter().collect())
    }

    fn brief_seen(&self, id: &str) -> Result<bool> {
        let conn = self.conn();
        let brief = conn.execute(
            "UPDATE steward_messages SET seen = 1 WHERE seen = 0 AND kind = ?2
               AND at <= (SELECT at FROM steward_messages WHERE id = ?1 AND kind = ?2)",
            params![id, super::MessageKind::Brief.as_str()],
        )?;
        let draft = conn.execute(
            "UPDATE steward_routine_runs SET seen = 1 WHERE seen = 0
               AND routine = (SELECT routine FROM steward_routine_runs WHERE id = ?1)
               AND at <= (SELECT at FROM steward_routine_runs WHERE id = ?1)",
            params![id],
        )?;
        Ok(brief + draft > 0)
    }

    fn briefs_unseen(&self) -> Result<(bool, std::collections::HashSet<i64>)> {
        let daily = self.conn().query_row(
            "SELECT EXISTS (SELECT 1 FROM steward_messages WHERE kind = ?1 AND seen = 0)",
            params![super::MessageKind::Brief.as_str()],
            |r| r.get(0),
        )?;
        let routines: Vec<i64> =
            self.rows("SELECT DISTINCT routine FROM steward_routine_runs WHERE seen = 0", [], |r| r.get(0))?;
        Ok((daily, routines.into_iter().collect()))
    }

    fn items_between(&self, from: i64, to: i64) -> Result<Vec<(Item, i64)>> {
        self.rows(
            "SELECT id, source, key, title, body, summary, at, link, place_kind, place, seen_at FROM steward_items
             WHERE seen_at > ?1 AND seen_at <= ?2 ORDER BY seen_at, id",
            params![from, to],
            |r| Ok((item_of(r)?, r.get(10)?)),
        )
    }
}
