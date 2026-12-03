//! What the assistant's proactive judging keeps: the grant (one counter, raised by every change to
//! what may be sent where), the events (new notifications of apps in a judging tier), the batches
//! they are judged in with each attempt at it, the decision on each event, and the digests that
//! list what was held. Every state the page shows of an event is worked out from these rows, none
//! is stored as such.
// @project-doc docs/domains/20261202-assistant.md#judging

use super::{ConfigKind, Db, LogEntry, Message, Setting};
use crate::assistant::{Settings, Source, SourceKind, Tier};
use crate::wire::wire_enum;
use anyhow::Result;
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Value, json};
use std::collections::HashMap;

/// How long an event waits to be judged before it is held for the digest instead.
pub const EVENT_TTL_MS: i64 = 6 * 3600 * 1000;
/// The most events a batch holds.
pub const BATCH_MAX: usize = 8;
/// How long the first event of a new batch has waited, so a burst goes in one batch.
pub const FIRST_WAIT_MS: i64 = 60 * 1000;
/// Attempts at one batch before its events are given up on (two retries).
pub const ATTEMPTS_MAX: i64 = 3;
/// Model requests one attempt may make: its answer, and one correction.
pub const REQUESTS_MAX: i64 = 2;
/// How long a held event waits for a digest; older ones are only counted.
pub const HOLD_MS: i64 = 3 * 24 * 3600 * 1000;
/// The most events one digest lists.
pub const DIGEST_MAX: usize = 20;

wire_enum! {
    /// Why an event was held for the digest rather than judged, as it was when it was held.
    pub enum Hold {
        /// It came, or was due to be judged, in the quiet hours.
        Quiet = "quiet",
    }
}

wire_enum! {
    /// Why an event will never be judged nor listed.
    pub enum Dropped {
        /// Its app left the judging tiers, its source went, or proactive judging was turned off
        /// before it was judged.
        Revoked = "revoked",
    }
}

wire_enum! {
    /// Where a batch is. A batch's members never change; a retry is the same batch.
    pub enum BatchState {
        /// An attempt holds it (the one not ended).
        Claimed = "claimed",
        /// Its last attempt ended without deciding; it is tried again.
        Released = "released",
        /// An attempt's decisions were kept, one for each member.
        Committed = "committed",
        /// Every attempt failed: its members go to the digest as not handled.
        Failed = "failed",
        /// The grant changed (or a member expired) before it was decided: its members not
        /// revoked nor expired are batched anew.
        Voided = "voided",
    }
}

wire_enum! {
    /// How an attempt at a batch ended.
    pub enum Outcome {
        Committed = "committed",
        /// No valid decisions came back (an error, a timeout, a correction that still failed):
        /// counts towards `ATTEMPTS_MAX`.
        Failed = "failed",
        /// The person wrote to the assistant: their answer goes first. Not counted.
        Preempted = "preempted",
        /// The grant changed under it. Not counted.
        Voided = "voided",
        /// The service stopped under it. Not counted.
        Interrupted = "interrupted",
    }
}

wire_enum! {
    /// What was decided about an event.
    pub enum DecisionKind {
        /// The person was told, in a message of the conversation with the others of its group.
        Tell = "tell",
        /// Let be.
        Skip = "skip",
    }
}

wire_enum! {
    /// Why an event was let be, as the model said.
    pub enum SkipWhy {
        NotForYou = "not_for_you",
        LowValue = "low_value",
        /// With a note saying what.
        Other = "other",
    }
}

/// What an attempt is held to: the grant it was claimed under and the model it may ask, frozen
/// when it was claimed from the settings read with that grant (`Db::granted_settings`). The key
/// used is the one of the version those settings name, so it never goes to another endpoint; a
/// change since raises the grant and the attempt is refused (`Db::admit`).
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub grant: i64,
    pub api: String,
    pub base_url: String,
    pub model: String,
}

/// One event of a batch, with its evidence's words as the model gets them.
#[derive(Clone, Debug)]
pub struct Judged {
    pub event: String,
    pub evidence: String,
    pub app: String,
    pub delivered_at: i64,
    pub title: String,
    pub subtitle: String,
    pub body: String,
}

/// A batch claimed by a new attempt.
#[derive(Clone, Debug)]
pub struct Claim {
    pub batch: String,
    pub attempt: String,
    pub events: Vec<Judged>,
}

/// One tell group to keep: its message and the members it tells of.
pub struct TellWrite {
    pub message: Message,
    pub events: Vec<String>,
    /// The conclusion, the next step, and the evidence cited, as handed in.
    pub title: String,
    pub next: Option<String>,
    pub evidence: Vec<String>,
}

/// A tell message's parts: its conclusion, next step, and the evidence it cites.
pub struct TellParts {
    pub title: String,
    pub next: Option<String>,
    pub evidence: Vec<String>,
}

/// One event let be.
pub struct SkipWrite {
    pub event: String,
    pub why: SkipWhy,
    pub note: Option<String>,
}

/// Why a commit was not kept.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// The attempt no longer holds the batch (the person wrote, the grant changed, it timed out).
    Stale(String),
    /// The batch was decided by this attempt with different decisions.
    Conflict,
}

/// What was decided about an event: its kind, why it was let be and the note, the message that
/// told of it (none once the conversation was cleared).
#[derive(Clone, Debug)]
pub struct Decision {
    pub kind: DecisionKind,
    pub why: Option<SkipWhy>,
    pub note: Option<String>,
    pub message: Option<String>,
}

/// One tell group as handed in: its events, title, cited evidence, next step.
pub type TellAsked = (Vec<String>, String, Vec<String>, Option<String>);
/// One event let be as handed in: its id, why, note.
pub type SkipAsked = (String, SkipWhy, Option<String>);

/// One event a digest lists: its app, delivery, words and why it was not judged.
pub type DigestItem = (String, i64, String, Listed);

/// Why a digest lists an event, worked out from its rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Listed {
    /// It came in the quiet hours.
    Quiet,
    /// Every attempt at its batch failed.
    NotHandled,
    /// It waited longer than `EVENT_TTL_MS` for the person to be idle.
    Expired,
}

/// Everything the page needs of one event to say where it is.
#[derive(Clone, Debug)]
pub struct SeenEvent {
    pub id: String,
    pub source: String,
    pub app: String,
    pub delivered_at: i64,
    pub created_at: i64,
    pub expires_at: i64,
    pub held: Option<Hold>,
    pub dropped: Option<Dropped>,
    /// Its evidence's title and body; none once its words are gone.
    pub title: Option<String>,
    pub body: Option<String>,
    pub decision: Option<Decision>,
    pub digested: bool,
    /// The state of its batch, when one not voided holds it.
    pub batch: Option<BatchState>,
}

/// An event no decision, digest or revocation has settled.
const OPEN: &str = "NOT EXISTS (SELECT 1 FROM assistant_decisions d WHERE d.event = e.id)
     AND NOT EXISTS (SELECT 1 FROM assistant_digest_members g WHERE g.event = e.id)
     AND e.dropped IS NULL";

/// The state of the batch, not voided, that holds event `e` (none when no batch does).
const BATCH_OF: &str = "(SELECT b.state FROM assistant_batch_members m JOIN assistant_batches b ON b.id = m.batch
     WHERE m.event = e.id AND b.state != 'voided' LIMIT 1)";

/// The apps whose new notifications are judged now, by source and bundle id, with their tier and
/// since when: none without the person's consent or while proactive judging is off, none of a
/// paused source.
fn judged_apps(conn: &rusqlite::Connection) -> Result<HashMap<(String, String), (Tier, i64)>> {
    let settings = settings_in(conn)?;
    let mut out = HashMap::new();
    if !settings.proactive || settings.consented_at.is_none() {
        return Ok(out);
    }
    let mut stmt = conn.prepare("SELECT data FROM configs WHERE kind = ?1")?;
    let rows: Vec<String> = stmt
        .query_map(params![ConfigKind::AssistantSource.as_str()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for data in rows {
        let s: Source = serde_json::from_str(&data)?;
        if !s.enabled || s.kind != SourceKind::Notifications {
            continue;
        }
        for a in s.apps.iter().filter(|a| a.tier.judged()) {
            out.insert((s.id.clone(), a.app.clone()), (a.tier, a.since));
        }
    }
    Ok(out)
}

/// Raise the grant, in the transaction that changed what may be sent where: events no longer
/// judged as they were when they came (their app left the judging tiers or changed tier since,
/// consent was withdrawn, proactive judging turned off, the source paused or removed) are
/// revoked, and every batch not decided is voided with the attempt at it, so nothing claimed
/// before the change is sent or kept after it.
pub(super) fn bump_grant(tx: &Transaction, now: i64) -> Result<()> {
    tx.execute("UPDATE assistant_grant SET n = n + 1 WHERE id = 1", [])?;
    let judged = judged_apps(tx)?;
    let open: Vec<(String, String, String, i64)> = tx
        .prepare(&format!("SELECT e.id, e.source, e.app, e.delivered_at FROM assistant_events e WHERE {OPEN}"))?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, source, app, delivered) in open {
        if judged.get(&(source, app)).is_none_or(|&(_, since)| delivered <= since) {
            tx.execute(
                "UPDATE assistant_events SET dropped = ?2 WHERE id = ?1",
                params![id, Dropped::Revoked.as_str()],
            )?;
        }
    }
    tx.execute(
        "UPDATE assistant_attempts SET ended_at = ?1, outcome = ?2 WHERE ended_at IS NULL",
        params![now, Outcome::Voided.as_str()],
    )?;
    tx.execute("UPDATE assistant_batches SET state = 'voided' WHERE state IN ('claimed', 'released')", [])?;
    Ok(())
}

/// Whether an event of batch `batch` has expired.
fn expired_in(conn: &rusqlite::Connection, batch: &str, now: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM assistant_batch_members m JOIN assistant_events e ON e.id = m.event
             WHERE m.batch = ?1 AND e.expires_at <= ?2)",
        params![batch, now],
        |r| r.get(0),
    )?)
}

/// The assistant's settings; the defaults until some are saved.
fn settings_in(conn: &rusqlite::Connection) -> Result<Settings> {
    let data: Option<String> = conn
        .query_row(
            "SELECT data FROM configs WHERE kind = ?1 AND id = 'assistant'",
            params![ConfigKind::Assistant.as_str()],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match data {
        Some(s) => serde_json::from_str(&s)?,
        None => Settings::default(),
    })
}

fn grant_in(conn: &rusqlite::Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT n FROM assistant_grant WHERE id = 1", [], |r| r.get(0))?)
}

/// Keep the events of the versions just kept, in the collection's transaction: a version of an
/// app judged now, delivered after the app entered its tier, becomes one event (never two). In
/// the quiet hours (`quiet`) one of an app not judged then is held for the digest as it comes.
pub(super) fn add_events(
    tx: &Transaction,
    source: &str,
    new: &[(&str, &str, i64)],
    quiet: bool,
    now: i64,
) -> Result<usize> {
    if new.is_empty() {
        return Ok(0);
    }
    let judged = judged_apps(tx)?;
    let mut added = 0;
    for &(evidence, app, delivered) in new {
        let Some(&(tier, since)) = judged.get(&(source.to_string(), app.to_string())) else { continue };
        if delivered <= since {
            continue;
        }
        let held = (quiet && tier == Tier::Judge).then_some(Hold::Quiet.as_str());
        added += tx.execute(
            "INSERT OR IGNORE INTO assistant_events (id, source, app, evidence, delivered_at, created_at, expires_at, held)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![crate::util::new_id("e"), source, app, evidence, delivered, now, now + EVENT_TTL_MS, held],
        )?;
    }
    Ok(added)
}

/// End attempt `id` as `outcome` if it is still running, releasing its batch (failing it after
/// `ATTEMPTS_MAX` failures). Whether it was running.
fn end_attempt_in(tx: &Transaction, id: &str, outcome: Outcome, error: Option<&str>, now: i64) -> Result<bool> {
    let n = tx.execute(
        "UPDATE assistant_attempts SET ended_at = ?2, outcome = ?3, error = ?4 WHERE id = ?1 AND ended_at IS NULL",
        params![id, now, outcome.as_str(), error],
    )?;
    if n == 0 {
        return Ok(false);
    }
    let batch: String =
        tx.query_row("SELECT batch FROM assistant_attempts WHERE id = ?1", params![id], |r| r.get(0))?;
    let failures: i64 = tx.query_row(
        "SELECT COUNT(*) FROM assistant_attempts WHERE batch = ?1 AND outcome = 'failed'",
        params![batch],
        |r| r.get(0),
    )?;
    let state = match outcome {
        Outcome::Voided => BatchState::Voided,
        Outcome::Failed if failures >= ATTEMPTS_MAX => BatchState::Failed,
        _ => BatchState::Released,
    };
    tx.execute(
        "UPDATE assistant_batches SET state = ?2 WHERE id = ?1 AND state = 'claimed'",
        params![batch, state.as_str()],
    )?;
    Ok(true)
}

/// The request as a receipt keeps it: a digest of the decisions, so that the same decisions in
/// another order (of the groups, of a group's events, of the events let be) are the same request,
/// and none of the words the model wrote outlive the conversation they were shown in. The order
/// of a group's cited evidence counts: the first is the one quoted.
pub fn normalized(tells: &[TellAsked], skips: &[SkipAsked]) -> String {
    use sha2::{Digest, Sha256};
    let mut tells: Vec<Value> = tells
        .iter()
        .map(|(events, title, evidence, next)| {
            let mut events = events.clone();
            events.sort();
            json!({ "events": events, "title": title, "evidence": evidence, "next": next })
        })
        .collect();
    tells.sort_by_key(|t| t["events"].to_string());
    let mut skips: Vec<Value> =
        skips.iter().map(|(event, why, note)| json!({ "event": event, "why": why.as_str(), "note": note })).collect();
    skips.sort_by_key(|s| s["event"].to_string());
    let request = json!({ "tells": tells, "skips": skips }).to_string();
    crate::util::hex(&Sha256::digest(request.as_bytes()))
}

impl Db {
    /// The grant now.
    #[cfg(test)]
    pub fn grant(&self) -> Result<i64> {
        grant_in(&self.0.lock().unwrap())
    }

    /// Store a setting that decides what may be sent where (the assistant's settings, a source),
    /// raising the grant in the same transaction.
    pub fn put_granted<T: Setting>(&self, setting: &T, now: i64) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        super::put_config_in(&tx, T::KIND, setting.id(), &serde_json::to_value(setting)?, now)?;
        bump_grant(&tx, now)?;
        tx.commit()?;
        Ok(())
    }

    /// `replace` (only if it is still there), raising the grant in the same transaction.
    pub fn replace_granted<T: Setting>(&self, setting: &T, now: i64) -> Result<bool> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        if !super::replace_in(&tx, setting, now)? {
            return Ok(false);
        }
        bump_grant(&tx, now)?;
        tx.commit()?;
        Ok(true)
    }

    /// Hold for the digest the events waiting to be judged whose app is judged outside the quiet
    /// hours only: it is the quiet hours now. How many were held.
    pub fn hold_quiet(&self) -> Result<usize> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let judged = judged_apps(&tx)?;
        let waiting: Vec<(String, String, String)> = tx
            .prepare(&format!(
                "SELECT e.id, e.source, e.app FROM assistant_events e WHERE {OPEN} AND e.held IS NULL AND {BATCH_OF} IS NULL"
            ))?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut held = 0;
        for (id, source, app) in waiting {
            if judged.get(&(source, app)).is_some_and(|(t, _)| *t == Tier::Judge) {
                held += tx.execute(
                    "UPDATE assistant_events SET held = ?2 WHERE id = ?1",
                    params![id, Hold::Quiet.as_str()],
                )?;
            }
        }
        tx.commit()?;
        Ok(held)
    }

    /// Whether anything may be waiting to be judged: a batch to try again, or an event in no batch
    /// and not held. Cheap, and short of what `claim` checks.
    pub fn anything_to_judge(&self) -> Result<bool> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM assistant_batches WHERE state = 'released')
                     OR EXISTS (SELECT 1 FROM assistant_events e WHERE {OPEN} AND e.held IS NULL AND {BATCH_OF} IS NULL)"
            ),
            [],
            |r| r.get(0),
        )?)
    }

    /// The assistant's settings and the grant they were saved under, read together.
    pub fn granted_settings(&self) -> Result<(Settings, i64)> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        Ok((settings_in(&tx)?, grant_in(&tx)?))
    }

    /// Void the batches waiting for a retry that hold an expired event: its members not expired
    /// are batched anew, the expired ones go to the digest.
    pub fn void_stale_batches(&self, now: i64) -> Result<usize> {
        Ok(self.0.lock().unwrap().execute(
            "UPDATE assistant_batches SET state = 'voided' WHERE state = 'released' AND EXISTS (
                 SELECT 1 FROM assistant_batch_members m JOIN assistant_events e ON e.id = m.event
                 WHERE m.batch = assistant_batches.id AND e.expires_at <= ?1)",
            params![now],
        )?)
    }

    /// Claim a batch for a new attempt held to `snap`: the oldest batch waiting for a retry, else
    /// a new one of the oldest events waiting (up to `BATCH_MAX`) once the first has waited
    /// `FIRST_WAIT_MS`. In the quiet hours (`quiet`) only events of apps judged then too. None when
    /// there is nothing to judge, or the grant is no longer `snap`'s.
    pub fn claim(&self, snap: &Snapshot, quiet: bool, now: i64) -> Result<Option<Claim>> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        if grant_in(&tx)? != snap.grant {
            return Ok(None);
        }
        let judged = judged_apps(&tx)?;
        let allowed = |source: &str, app: &str| {
            judged.get(&(source.to_string(), app.to_string())).is_some_and(|(t, _)| !quiet || *t == Tier::JudgeAlways)
        };
        let members = |batch: &str| -> Result<Vec<(String, String, String)>> {
            Ok(tx
                .prepare(
                    "SELECT e.id, e.source, e.app FROM assistant_batch_members m JOIN assistant_events e ON e.id = m.event
                     WHERE m.batch = ?1 ORDER BY e.created_at, e.id",
                )?
                .query_map(params![batch], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?)
        };
        let released: Vec<String> = tx
            .prepare("SELECT id FROM assistant_batches WHERE state = 'released' ORDER BY created_at, id")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut batch = None;
        for id in released {
            if members(&id)?.iter().all(|(_, s, a)| allowed(s, a)) {
                batch = Some(id);
                break;
            }
        }
        let batch = match batch {
            Some(id) => {
                tx.execute("UPDATE assistant_batches SET state = 'claimed' WHERE id = ?1", params![id])?;
                id
            }
            None => {
                let waiting: Vec<(String, String, String, i64)> = tx
                    .prepare(&format!(
                        "SELECT e.id, e.source, e.app, e.created_at FROM assistant_events e
                         WHERE {OPEN} AND e.held IS NULL AND e.expires_at > ?1 AND {BATCH_OF} IS NULL
                         ORDER BY e.created_at, e.id"
                    ))?
                    .query_map(params![now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                let picked: Vec<&(String, String, String, i64)> =
                    waiting.iter().filter(|(_, s, a, _)| allowed(s, a)).take(BATCH_MAX).collect();
                match picked.first() {
                    Some(first) if first.3 <= now - FIRST_WAIT_MS => {}
                    _ => return Ok(None),
                }
                let id = crate::util::new_id("b");
                tx.execute(
                    "INSERT INTO assistant_batches (id, state, created_at) VALUES (?1, 'claimed', ?2)",
                    params![id, now],
                )?;
                for (event, ..) in &picked {
                    tx.execute(
                        "INSERT INTO assistant_batch_members (batch, event) VALUES (?1, ?2)",
                        params![id, event],
                    )?;
                }
                id
            }
        };
        let attempt = crate::util::new_id("t");
        tx.execute(
            "INSERT INTO assistant_attempts (id, batch, grant_n, api, base_url, model, requests, started_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)",
            params![attempt, batch, snap.grant, snap.api, snap.base_url, snap.model, now],
        )?;
        let events: Vec<Judged> = tx
            .prepare(
                "SELECT e.id, e.evidence, e.app, e.delivered_at, COALESCE(v.title, ''), COALESCE(v.subtitle, ''), COALESCE(v.body, '')
                 FROM assistant_batch_members m JOIN assistant_events e ON e.id = m.event
                 LEFT JOIN assistant_evidence v ON v.id = e.evidence
                 WHERE m.batch = ?1 ORDER BY e.delivered_at, e.id",
            )?
            .query_map(params![batch], |r| {
                Ok(Judged {
                    event: r.get(0)?,
                    evidence: r.get(1)?,
                    app: r.get(2)?,
                    delivered_at: r.get(3)?,
                    title: r.get(4)?,
                    subtitle: r.get(5)?,
                    body: r.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        tx.commit()?;
        Ok(Some(Claim { batch, attempt, events }))
    }

    /// Whether attempt `id` still holds its batch under grant `grant`.
    pub fn attempt_holds(&self, id: &str, grant: i64) -> Result<bool> {
        let conn = self.0.lock().unwrap();
        let open: Option<i64> = conn
            .query_row("SELECT grant_n FROM assistant_attempts WHERE id = ?1 AND ended_at IS NULL", params![id], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(open == Some(grant) && grant_in(&conn)? == grant)
    }

    /// Let attempt `id` make one more model request: it still holds its batch, the grant is the
    /// one it was claimed under, none of its events has expired, and it has made fewer than
    /// `REQUESTS_MAX`. Counted when let. An expired event voids the attempt: the others are
    /// batched anew, without a failure.
    pub fn admit(&self, id: &str, now: i64) -> Result<std::result::Result<(), String>> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let row: Option<(String, i64, i64, Option<i64>)> = tx
            .query_row(
                "SELECT batch, grant_n, requests, ended_at FROM assistant_attempts WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let refused = match &row {
            None | Some((.., Some(_))) => Some("this judgment was stopped"),
            Some((_, g, ..)) if *g != grant_in(&tx)? => Some("what may be sent changed; this judgment was stopped"),
            Some((batch, ..)) if expired_in(&tx, batch, now)? => {
                end_attempt_in(&tx, id, Outcome::Voided, None, now)?;
                tx.commit()?;
                return Ok(Err("an event of this judgment expired; it was stopped".into()));
            }
            Some((_, _, n, _)) if *n >= REQUESTS_MAX => Some("no more model requests in this judgment"),
            _ => None,
        };
        if let Some(why) = refused {
            return Ok(Err(why.to_string()));
        }
        tx.execute("UPDATE assistant_attempts SET requests = requests + 1 WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(Ok(()))
    }

    /// How many model requests attempt `id` was let make.
    #[cfg(test)]
    pub fn attempt_requests(&self, id: &str) -> Result<i64> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row("SELECT requests FROM assistant_attempts WHERE id = ?1", params![id], |r| r.get(0))?)
    }

    /// Keep attempt `attempt`'s decisions, all or none: only while it holds its batch under the
    /// grant it was claimed under. Each tell group's message, a decision for every member, the
    /// log, the receipt; the batch is committed and the attempt ended. The same request again (in
    /// any order) gets the receipt it got; a different one is a conflict.
    pub fn commit_decisions(
        &self,
        attempt: &str,
        request: &str,
        tells: &[TellWrite],
        skips: &[SkipWrite],
        log: &LogEntry,
        now: i64,
    ) -> Result<std::result::Result<Value, Refused>> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let (batch, grant, ended): (String, i64, Option<i64>) = tx.query_row(
            "SELECT batch, grant_n, ended_at FROM assistant_attempts WHERE id = ?1",
            params![attempt],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let (state, receipt): (String, Option<String>) =
            tx.query_row("SELECT state, receipt FROM assistant_batches WHERE id = ?1", params![batch], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        if let Some(receipt) = receipt {
            let receipt: Value = serde_json::from_str(&receipt)?;
            if receipt["attempt"] != attempt {
                return Ok(Err(Refused::Stale("another attempt decided this batch".into())));
            }
            return Ok(if receipt["request"] == request { Ok(receipt) } else { Err(Refused::Conflict) });
        }
        if ended.is_some() || state != BatchState::Claimed.as_str() {
            return Ok(Err(Refused::Stale("this judgment was stopped".into())));
        }
        if grant != grant_in(&tx)? {
            return Ok(Err(Refused::Stale("what may be sent changed; this judgment was stopped".into())));
        }
        if expired_in(&tx, &batch, now)? {
            end_attempt_in(&tx, attempt, Outcome::Voided, None, now)?;
            tx.commit()?;
            return Ok(Err(Refused::Stale("an event of this judgment expired; it was stopped".into())));
        }
        for (grp, t) in tells.iter().enumerate() {
            super::assistant::add_message_in(&tx, &t.message)?;
            tx.execute(
                "INSERT INTO assistant_tells (message, title, next, evidence) VALUES (?1, ?2, ?3, ?4)",
                params![t.message.id, t.title, t.next, serde_json::to_string(&t.evidence)?],
            )?;
            for e in &t.events {
                tx.execute(
                    "INSERT INTO assistant_decisions (event, batch, attempt, kind, grp, message, at) VALUES (?1, ?2, ?3, 'tell', ?4, ?5, ?6)",
                    params![e, batch, attempt, grp as i64, t.message.id, now],
                )?;
            }
        }
        for s in skips {
            tx.execute(
                "INSERT INTO assistant_decisions (event, batch, attempt, kind, why, note, at) VALUES (?1, ?2, ?3, 'skip', ?4, ?5, ?6)",
                params![s.event, batch, attempt, s.why.as_str(), s.note, now],
            )?;
        }
        super::assistant::add_log_in(&tx, log)?;
        let receipt = json!({
            "attempt": attempt,
            "batch": batch,
            "request": request,
            "messages": tells.iter().map(|t| t.message.id.as_str()).collect::<Vec<_>>(),
        });
        tx.execute(
            "UPDATE assistant_batches SET state = 'committed', receipt = ?2 WHERE id = ?1",
            params![batch, receipt.to_string()],
        )?;
        tx.execute(
            "UPDATE assistant_attempts SET ended_at = ?2, outcome = 'committed' WHERE id = ?1",
            params![attempt, now],
        )?;
        tx.commit()?;
        Ok(Ok(receipt))
    }

    /// End attempt `id` as `outcome` if it still runs; whether it did.
    pub fn end_attempt(&self, id: &str, outcome: Outcome, error: Option<&str>, now: i64) -> Result<bool> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let ended = end_attempt_in(&tx, id, outcome, error, now)?;
        tx.commit()?;
        Ok(ended)
    }

    /// The person wrote: the attempt running, if one is, ends as preempted and its batch is
    /// released without a failure. Which attempt that was.
    pub fn preempt(&self, now: i64) -> Result<Option<String>> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let open: Option<String> = tx
            .query_row("SELECT id FROM assistant_attempts WHERE ended_at IS NULL LIMIT 1", [], |r| r.get(0))
            .optional()?;
        if let Some(id) = &open {
            end_attempt_in(&tx, id, Outcome::Preempted, None, now)?;
        }
        tx.commit()?;
        Ok(open)
    }

    /// After a restart: every attempt still running was cut off; its batch is tried again.
    pub fn interrupt_judging(&self, now: i64) -> Result<usize> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let open: Vec<String> = tx
            .prepare("SELECT id FROM assistant_attempts WHERE ended_at IS NULL")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for id in &open {
            end_attempt_in(&tx, id, Outcome::Interrupted, None, now)?;
        }
        tx.commit()?;
        Ok(open.len())
    }

    /// Write a digest, all in one transaction, when one is `ready` (given when the last was) and
    /// anything is due: the events not settled, come in the last `HOLD_MS`, with no batch running
    /// or waiting for them, and held, expired or given up on. The oldest `DIGEST_MAX` are listed
    /// (an event by one digest only); the rest wait for the next. `words` writes its message and
    /// log entry from how many are listed and how many wait; the message holds no words of the
    /// notifications, which the page reads from their evidence while it is kept. Whether one was
    /// written.
    pub fn write_digest(
        &self,
        now: i64,
        ready: impl FnOnce(Option<i64>) -> bool,
        words: impl FnOnce(usize, usize) -> (Message, LogEntry),
    ) -> Result<bool> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let due: Vec<String> = tx
            .prepare(&format!(
                "SELECT e.id FROM assistant_events e
                 WHERE {OPEN} AND e.created_at > ?1
                   AND COALESCE({BATCH_OF}, '') NOT IN ('claimed', 'released')
                   AND (e.held IS NOT NULL OR e.expires_at <= ?2 OR {BATCH_OF} = 'failed')
                 ORDER BY e.delivered_at, e.id"
            ))?
            .query_map(params![now - HOLD_MS, now], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let last: Option<i64> = tx.query_row("SELECT MAX(at) FROM assistant_digests", [], |r| r.get(0))?;
        if due.is_empty() || !ready(last) {
            return Ok(false);
        }
        let listed = &due[..due.len().min(DIGEST_MAX)];
        let more = due.len() - listed.len();
        let (message, log) = words(listed.len(), more);
        let id = crate::util::new_id("d");
        tx.execute(
            "INSERT INTO assistant_digests (id, at, message, more) VALUES (?1, ?2, ?3, ?4)",
            params![id, message.at, message.id, more as i64],
        )?;
        for e in listed {
            tx.execute("INSERT INTO assistant_digest_members (digest, event) VALUES (?1, ?2)", params![id, e])?;
        }
        super::assistant::add_message_in(&tx, &message)?;
        super::assistant::add_log_in(&tx, &log)?;
        tx.commit()?;
        Ok(true)
    }

    /// The events of a digest's message, oldest delivery first, with their app, delivery and
    /// words; and how many more there were.
    pub fn digest_of(&self, message: &str) -> Result<Option<(Vec<DigestItem>, i64)>> {
        let conn = self.0.lock().unwrap();
        let Some((id, more)): Option<(String, i64)> = conn
            .query_row("SELECT id, more FROM assistant_digests WHERE message = ?1", params![message], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
        else {
            return Ok(None);
        };
        let mut stmt = conn.prepare(
            "SELECT e.app, e.delivered_at, COALESCE(NULLIF(v.title, ''), v.body, ''), e.held IS NOT NULL,
                    EXISTS (SELECT 1 FROM assistant_batch_members m JOIN assistant_batches b ON b.id = m.batch
                            WHERE m.event = e.id AND b.state = 'failed')
             FROM assistant_digest_members g
             JOIN assistant_events e ON e.id = g.event LEFT JOIN assistant_evidence v ON v.id = e.evidence
             WHERE g.digest = ?1 ORDER BY e.delivered_at, e.id",
        )?;
        let rows = stmt.query_map(params![id], |r| {
            let why = match (r.get::<_, bool>(3)?, r.get::<_, bool>(4)?) {
                (true, _) => Listed::Quiet,
                (_, true) => Listed::NotHandled,
                _ => Listed::Expired,
            };
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, why))
        })?;
        Ok(Some((rows.collect::<rusqlite::Result<_>>()?, more)))
    }

    /// The events that came since `since`, newest first, each with what settled it.
    pub fn seen_events(&self, since: i64) -> Result<Vec<SeenEvent>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT e.id, e.source, e.app, e.delivered_at, e.created_at, e.expires_at, e.held, e.dropped,
                    v.title, v.body, d.kind, d.why, d.note, d.message,
                    EXISTS (SELECT 1 FROM assistant_digest_members g WHERE g.event = e.id), {BATCH_OF}
             FROM assistant_events e LEFT JOIN assistant_evidence v ON v.id = e.evidence
             LEFT JOIN assistant_decisions d ON d.event = e.id
             WHERE e.created_at >= ?1 ORDER BY e.delivered_at DESC, e.id DESC"
        ))?;
        let rows = stmt.query_map(params![since], |r| {
            let held: Option<String> = r.get(6)?;
            let dropped: Option<String> = r.get(7)?;
            let kind: Option<String> = r.get(10)?;
            let why: Option<String> = r.get(11)?;
            let batch: Option<String> = r.get(15)?;
            Ok(SeenEvent {
                id: r.get(0)?,
                source: r.get(1)?,
                app: r.get(2)?,
                delivered_at: r.get(3)?,
                created_at: r.get(4)?,
                expires_at: r.get(5)?,
                held: held.as_deref().and_then(Hold::parse),
                dropped: dropped.as_deref().and_then(Dropped::parse),
                title: r.get(8)?,
                body: r.get(9)?,
                decision: match kind.as_deref().and_then(DecisionKind::parse) {
                    Some(kind) => Some(Decision {
                        kind,
                        why: why.as_deref().and_then(SkipWhy::parse),
                        note: r.get(12)?,
                        message: r.get(13)?,
                    }),
                    None => None,
                },
                digested: r.get(14)?,
                batch: batch.as_deref().and_then(BatchState::parse),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The tell messages' events' evidence, by message: what a tell message cites, and its
    /// app and delivery, for the line the message is headed with.
    pub fn told_by(&self, message: &str) -> Result<Vec<(String, String, i64)>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT e.evidence, e.app, e.delivered_at FROM assistant_decisions d JOIN assistant_events e ON e.id = d.event
             WHERE d.message = ?1 ORDER BY e.delivered_at, e.id",
        )?;
        let rows = stmt.query_map(params![message], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The words of evidence `id`: its title, subtitle and body, once each is still there.
    pub fn evidence_words(&self, id: &str) -> Result<Option<(String, String, String)>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT title, subtitle, body FROM assistant_evidence WHERE id = ?1 AND body IS NOT NULL",
                params![id],
                |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                        r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                        r.get(2)?,
                    ))
                },
            )
            .optional()?)
    }

    /// What tell message `message` is made of.
    pub fn tell_parts(&self, message: &str) -> Result<Option<TellParts>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row("SELECT title, next, evidence FROM assistant_tells WHERE message = ?1", params![message], |r| {
                let evidence: String = r.get(2)?;
                Ok(TellParts {
                    title: r.get(0)?,
                    next: r.get(1)?,
                    evidence: serde_json::from_str(&evidence).unwrap_or_default(),
                })
            })
            .optional()?)
    }

    /// The source evidence `id` was read from.
    pub fn evidence_source(&self, id: &str) -> Result<Option<String>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row("SELECT source FROM assistant_evidence WHERE id = ?1", params![id], |r| r.get(0))
            .optional()?)
    }

    /// The state of a batch and how many attempts at it ended each way, for tests.
    #[cfg(test)]
    pub fn batch_state(&self, id: &str) -> Result<(BatchState, Vec<Outcome>)> {
        let conn = self.0.lock().unwrap();
        let state: String =
            conn.query_row("SELECT state FROM assistant_batches WHERE id = ?1", params![id], |r| r.get(0))?;
        let mut stmt = conn.prepare(
            "SELECT outcome FROM assistant_attempts WHERE batch = ?1 AND outcome IS NOT NULL ORDER BY started_at, id",
        )?;
        let outcomes: Vec<String> = stmt.query_map(params![id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let state = BatchState::parse(&state).unwrap_or(BatchState::Voided);
        Ok((state, outcomes.iter().filter_map(|o| Outcome::parse(o)).collect()))
    }

    /// Move every event and message `ms` into the past, as if they came that long ago, for tests.
    #[cfg(test)]
    pub fn age_for_test(&self, ms: i64) -> Result<()> {
        let conn = self.0.lock().unwrap();
        conn.execute(
            "UPDATE assistant_events SET created_at = created_at - ?1, expires_at = expires_at - ?1",
            params![ms],
        )?;
        conn.execute("UPDATE assistant_messages SET at = at - ?1", params![ms])?;
        conn.execute("UPDATE assistant_digests SET at = at - ?1", params![ms])?;
        Ok(())
    }

    /// The batches, oldest first, for tests.
    #[cfg(test)]
    pub fn batches_for_test(&self) -> Result<Vec<String>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id FROM assistant_batches ORDER BY created_at, id")?;
        Ok(stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    /// The receipt of batch `id`, as kept, for tests.
    #[cfg(test)]
    pub fn receipt_for_test(&self, id: &str) -> Result<Option<String>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row("SELECT receipt FROM assistant_batches WHERE id = ?1", params![id], |r| r.get(0))?)
    }

    /// The attempt running, for tests.
    #[cfg(test)]
    pub fn open_attempt_for_test(&self) -> Result<Option<String>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row("SELECT id FROM assistant_attempts WHERE ended_at IS NULL", [], |r| r.get(0)).optional()?)
    }
}
