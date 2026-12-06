//! Proactive judging: the new notifications of apps the person put in a judging tier become events
//! (`db::judge`), and while the person is idle a short session of the agent decides on a batch of
//! them at once: each is told (a message in the conversation) or let be, weighed against what the
//! wiki says of the person and of the people and projects the events name (`wiki_slices`, its
//! private pages never). The session has one
//! tool, `submit_decisions`; every model request it makes is let through here first, under the
//! grant the batch was claimed with; its decisions are kept all at once or not at all, and the
//! process ends as soon as they are. The person writing stops it, without counting against the
//! batch. What was held (the quiet hours), expired or never handled is listed by Janus itself, in
//! a digest, without the model.
// @project-doc docs/domains/20261202-steward.md#judging

use super::work::Job;
use super::{prompts, sidecar::Talk};
use crate::db::{
    Claim, LogEntry, LogKind, Message, MessageKind, Outcome, REQUESTS_MAX, Refused, SkipAsked, SkipWhy, Snapshot,
    TellAsked, TellWrite, Via, normalized,
};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::text::Clock;
use crate::util::{new_id, now_ms};
use anyhow::{Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// How long the conversation is quiet (the person's last message, or the last answer) before
/// what came in is judged.
pub const QUIET_TALK: std::time::Duration = std::time::Duration::from_secs(3 * 60);
/// How long a "still typing" beat from the app holds judging off.
pub const TYPING_MS: i64 = 30 * 1000;
/// How often at most a digest is written outside the first after the quiet hours.
const DIGEST_EVERY_MS: i64 = 3 * 3600 * 1000;
/// How much of a notification the model gets: its body, and its title and subtitle.
const BODY_MAX: usize = 1500;
const LINE_MAX: usize = 200;
/// The longest title, next step and note of a decision, in characters.
const TITLE_MAX: usize = 40;
const NEXT_MAX: usize = 80;
const NOTE_MAX: usize = 60;
/// Tool calls one judgment may make: its decisions, and one correction.
const SUBMITS_MAX: usize = 2;

/// The judgment under way: what ends its process.
pub(crate) struct Judging {
    pub stop: Arc<tokio::sync::Notify>,
}

/// The person is writing or waiting for an answer: held while their message is answered, so no
/// judgment starts or goes on meanwhile.
pub(crate) struct Foreground<'a>(&'a App);

impl Drop for Foreground<'_> {
    fn drop(&mut self) {
        self.0.steward.foreground.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The definition of the one tool a judgment has.
fn submit_definition(l: Lang) -> Value {
    let text = |max: usize| json!({ "type": "string", "maxLength": max });
    json!([{
        "name": "submit_decisions",
        "description": tr!(
            l,
            "交回这一批的决定。每件事恰好出现一次：在 tells 的某一组里，或者在 skips 里。",
            "Hand in this batch's decisions. Every event appears exactly once: in one group of tells, or in skips."
        ),
        "parameters": {
            "type": "object",
            "properties": {
                "batch": { "type": "string" },
                "tells": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "events": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                            "title": text(TITLE_MAX),
                            "evidence": { "type": "array", "items": { "type": "string" } },
                            "next": text(NEXT_MAX),
                        },
                        "required": ["events", "title", "evidence"],
                        "additionalProperties": false,
                    },
                },
                "skips": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "event": { "type": "string" },
                            "why": { "type": "string", "enum": ["not_for_you", "low_value", "other"] },
                            "note": text(NOTE_MAX),
                        },
                        "required": ["event", "why"],
                        "additionalProperties": false,
                    },
                },
            },
            "required": ["batch", "tells", "skips"],
            "additionalProperties": false,
        },
    }])
}

/// The prompt of a judgment: the batch's events, each with its evidence, cut to length.
/// The words of a batch's events, to find the wiki pages they concern.
fn event_words(claim: &Claim) -> Vec<&str> {
    claim.events.iter().flat_map(|e| [e.title.as_str(), e.subtitle.as_str(), e.body.as_str()]).collect()
}

fn judge_prompt(claim: &Claim, c: &Clock, l: Lang) -> String {
    let mut out = tr!(l, "batch：{}\n\n", "batch: {}\n\n", claim.batch);
    for e in &claim.events {
        out.push_str(&format!(
            "<event id=\"{}\" evidence=\"{}\" app=\"{}\" at=\"{}\">\n",
            e.event,
            e.evidence,
            e.app,
            c.format(e.delivered_at, "%Y-%m-%d %H:%M")
        ));
        for (label, text, max) in
            [("title", &e.title, LINE_MAX), ("subtitle", &e.subtitle, LINE_MAX), ("body", &e.body, BODY_MAX)]
        {
            if !text.is_empty() {
                out.push_str(&format!("{label}: {}\n", crate::text::clip(text, max)));
            }
        }
        out.push_str("</event>\n");
    }
    out.push_str(&tr!(
        l,
        "\n为上面每件事决定去处，用 submit_decisions 交回。",
        "\nDecide where each event above goes and hand it in with submit_decisions."
    ));
    out
}

/// A `submit_decisions` call as the tool's schema has it: the three fields, nothing else.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Submitted {
    batch: String,
    tells: Vec<TellIn>,
    skips: Vec<SkipIn>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TellIn {
    events: Vec<String>,
    title: String,
    evidence: Vec<String>,
    next: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkipIn {
    event: String,
    why: String,
    note: Option<String>,
}

/// The longest id a decision may name, in characters (Janus's are much shorter).
const ID_MAX: usize = 64;

/// Read a `submit_decisions` call against the batch claimed: the tool's shape exactly, every
/// event of the batch once, nothing else, each text within its length, the evidence cited only of
/// the group's own events and each once. What is wrong comes back as a code, the field and up to
/// eight of the ids, for the model to correct.
fn check_submit(args: &Value, claim: &Claim) -> std::result::Result<(Vec<TellAsked>, Vec<SkipAsked>), String> {
    let wrong = |code: &str, field: &str, ids: &[&str]| {
        let ids: Vec<String> = ids.iter().take(8).map(|i| crate::text::clip(i, ID_MAX)).collect();
        json!({ "error": code, "field": crate::text::clip(field, 200), "ids": ids }).to_string()
    };
    let d: Submitted = serde_json::from_value(args.clone()).map_err(|e| wrong("bad_shape", &e.to_string(), &[]))?;
    if d.batch != claim.batch {
        return Err(wrong("wrong_batch", "batch", &[&claim.batch]));
    }
    let named = d.tells.iter().flat_map(|t| t.events.iter().chain(&t.evidence)).chain(d.skips.iter().map(|s| &s.event));
    if named.into_iter().any(|id| id.chars().count() > ID_MAX) {
        return Err(wrong("too_long", "ids", &[]));
    }
    let optional = |v: Option<String>, field: &str, max: usize| -> std::result::Result<Option<String>, String> {
        match v.as_deref().map(str::trim) {
            None | Some("") => Ok(None),
            Some(t) if t.chars().count() <= max => Ok(Some(t.to_string())),
            Some(_) => Err(wrong("too_long", field, &[])),
        }
    };
    let mut seen: Vec<String> = vec![];
    let mut tells = vec![];
    for (i, t) in d.tells.into_iter().enumerate() {
        let field = |f: &str| format!("tells[{i}].{f}");
        if t.events.is_empty() {
            return Err(wrong("no_events", &field("events"), &[]));
        }
        let title = t.title.trim();
        if title.is_empty() {
            return Err(wrong("no_title", &field("title"), &[]));
        }
        if title.chars().count() > TITLE_MAX {
            return Err(wrong("too_long", &field("title"), &[]));
        }
        let own: Vec<&str> =
            claim.events.iter().filter(|e| t.events.contains(&e.event)).map(|e| e.evidence.as_str()).collect();
        let foreign: Vec<&str> = t.evidence.iter().map(String::as_str).filter(|v| !own.contains(v)).collect();
        if !foreign.is_empty() {
            return Err(wrong("evidence_not_in_group", &field("evidence"), &foreign));
        }
        if t.evidence.iter().enumerate().any(|(j, v)| t.evidence[..j].contains(v)) {
            return Err(wrong("evidence_twice", &field("evidence"), &[]));
        }
        let next = optional(t.next, &field("next"), NEXT_MAX)?;
        seen.extend(t.events.iter().cloned());
        tells.push((t.events, title.to_string(), t.evidence, next));
    }
    let mut skips = vec![];
    for (i, s) in d.skips.into_iter().enumerate() {
        let field = |f: &str| format!("skips[{i}].{f}");
        let Some(why) = SkipWhy::parse(&s.why) else {
            return Err(wrong("unknown_why", &field("why"), &[&s.event]));
        };
        let note = optional(s.note, &field("note"), NOTE_MAX)?;
        if why == SkipWhy::Other && note.is_none() {
            return Err(wrong("other_needs_note", &field("note"), &[&s.event]));
        }
        seen.push(s.event.clone());
        skips.push((s.event, why, note));
    }
    if seen.is_empty() {
        return Err(wrong("empty", "tells", &[]));
    }
    let mut twice: Vec<&str> = vec![];
    for (i, e) in seen.iter().enumerate() {
        if seen[..i].contains(e) && !twice.contains(&e.as_str()) {
            twice.push(e);
        }
    }
    if !twice.is_empty() {
        return Err(wrong("decided_twice", "events", &twice));
    }
    let unknown: Vec<&str> =
        seen.iter().map(String::as_str).filter(|e| !claim.events.iter().any(|c| c.event == *e)).collect();
    if !unknown.is_empty() {
        return Err(wrong("not_in_batch", "events", &unknown));
    }
    let missing: Vec<&str> =
        claim.events.iter().map(|c| c.event.as_str()).filter(|e| !seen.iter().any(|s| s == e)).collect();
    if !missing.is_empty() {
        return Err(wrong("undecided", "events", &missing));
    }
    Ok((tells, skips))
}

/// What a judgment's process is answered with.
struct JudgeTalk<'a> {
    app: &'a App,
    claim: &'a Claim,
    l: Lang,
    submits: usize,
    /// Its decisions were kept; the process ends.
    committed: bool,
    /// It no longer holds its batch; the process ends.
    stale: Option<String>,
    /// Why its last hand-in was refused; after `SUBMITS_MAX` of them the process ends.
    refused: Option<String>,
}

impl JudgeTalk<'_> {
    fn submit(&mut self, args: &Value) -> Result<(String, bool)> {
        self.submits += 1;
        if self.submits > SUBMITS_MAX {
            return Ok(("no more corrections in this judgment".into(), true));
        }
        let (tells, skips) = match check_submit(args, self.claim) {
            Ok(d) => d,
            Err(e) => {
                self.refused = Some(e.clone());
                return Ok((e, true));
            }
        };
        let request = normalized(&tells, &skips);
        let now = now_ms();
        let tells: Vec<TellWrite> = tells
            .into_iter()
            .map(|(events, title, evidence, next)| {
                let text = match &next {
                    Some(n) => format!("{title}\n{n}"),
                    None => title.clone(),
                };
                TellWrite {
                    message: Message {
                        id: new_id("a"),
                        kind: MessageKind::Tell,
                        text,
                        at: now,
                        via: Via::App,
                        images: vec![],
                        looked: vec![],
                    },
                    events,
                    title,
                    next,
                    evidence,
                }
            })
            .collect();
        // Why each was let be goes into the receipt's request, not into the decisions: nothing
        // reads it after.
        let skips: Vec<String> = skips.into_iter().map(|(event, _, _)| event).collect();
        let log = LogEntry {
            id: new_id("l"),
            kind: LogKind::Judged,
            data: json!({
                "batch": self.claim.batch,
                "count": self.claim.events.len(),
                "told": tells.iter().map(|t| t.message.id.as_str()).collect::<Vec<_>>(),
                "skipped": skips.len(),
            }),
            at: now,
            undone_at: None,
        };
        Ok(match self.app.db.commit_decisions(&self.claim.attempt, &request, &tells, &skips, &log, now)? {
            Ok(receipt) => {
                self.committed = true;
                self.refused = None;
                (receipt.to_string(), false)
            }
            Err(Refused::Stale(why)) => {
                self.stale = Some(why.clone());
                (why, true)
            }
            Err(Refused::Conflict) => ("conflict: this batch was decided differently".into(), true),
        })
    }
}

impl Talk for JudgeTalk<'_> {
    async fn tool(&mut self, name: &str, args: &Value) -> (String, bool) {
        if name != "submit_decisions" {
            return (tr!(self.l, "这次只能用 submit_decisions", "Only submit_decisions can be used here"), true);
        }
        match self.submit(args) {
            Ok(r) => r,
            Err(e) => (format!("{e:#}"), true),
        }
    }

    fn admit(&mut self) -> std::result::Result<(), String> {
        self.app.judge_admit(&self.claim.attempt)
    }

    fn ended(&self) -> bool {
        self.committed || self.stale.is_some() || (self.refused.is_some() && self.submits >= SUBMITS_MAX)
    }
}

impl App {
    /// The person wrote to the steward: a judgment under way stops now (its batch is tried
    /// again, not counted as a failure), and none starts until they have their answer.
    pub(crate) fn steward_foreground(&self) -> Result<Foreground<'_>> {
        self.steward.foreground.fetch_add(1, Ordering::SeqCst);
        let guard = Foreground(self);
        if self.db.preempt(now_ms())?.is_some() {
            self.stop_judging();
            self.steward_changed();
        }
        Ok(guard)
    }

    /// Whether attempt `attempt` may make its next model request: the person is not talking to
    /// the steward, the quiet hours have not begun since it started, and the attempt still holds
    /// its batch (`Db::admit`).
    pub(crate) fn judge_admit(&self, attempt: &str) -> std::result::Result<(), String> {
        if self.steward.foreground.load(Ordering::SeqCst) > 0 {
            return Err("the person is talking to the steward".into());
        }
        let quiet = self.steward_settings().map(|s| s.quiet_at(self.clock().today().1));
        if quiet.unwrap_or(true) {
            return Err("the quiet hours began; this judgment waits for them to end".into());
        }
        match self.db.admit(attempt, now_ms()) {
            Ok(r) => r,
            Err(e) => Err(format!("{e:#}")),
        }
    }

    /// End the judgment's process, if one runs.
    pub(crate) fn stop_judging(&self) {
        if let Some(j) = self.steward.judging.lock().unwrap().as_ref() {
            j.stop.notify_one();
        }
    }

    /// The app says the person is writing to the steward: no judgment starts for a while.
    pub fn steward_typing(&self) -> Value {
        *self.steward.typing_at.lock().unwrap() = Some(now_ms());
        json!({ "ok": true })
    }

    /// After a restart: judgments cut off are tried again.
    pub fn steward_after_restart(&self) -> Result<()> {
        self.db.interrupt_judging(now_ms())?;
        Ok(())
    }

    /// Whether the person is away from the steward: not writing, not waiting for an answer,
    /// nothing said for `Config.steward_quiet`, and nothing else running.
    fn steward_idle(&self, now: i64) -> Result<bool> {
        if self.steward.foreground.load(Ordering::SeqCst) > 0 || self.steward.doing.lock().unwrap().is_some() {
            return Ok(false);
        }
        if self.steward.typing_at.lock().unwrap().is_some_and(|at| now - at < TYPING_MS) {
            return Ok(false);
        }
        Ok(self.db.last_talk_at()?.is_none_or(|at| now - at >= self.cfg.steward_quiet.as_millis() as i64))
    }

    /// Every minute: hold what came in the quiet hours; while the person is idle, list what was
    /// held when a digest is due, then judge one batch.
    pub async fn steward_judge_tick(self: &Arc<Self>) -> Result<()> {
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) {
            return Ok(());
        }
        let c = self.clock();
        let quiet = s.quiet_at(c.today().1);
        self.db.void_stale_batches(c.now)?;
        if s.proactive && quiet && self.db.hold_quiet(c.now)? > 0 {
            self.steward_changed();
        }
        if !self.steward_idle(c.now)? {
            return Ok(());
        }
        if !quiet {
            self.steward_digest(&s, &c)?;
        }
        if s.proactive && self.db.anything_to_judge(c.now)? {
            // Installed (or the install under way waited for) before anything is claimed, so
            // the person's answer never waits for a judgment's install.
            let app = self.clone();
            tokio::task::spawn_blocking(move || app.ensure_sidecar()).await??;
            self.judge_batch().await?;
        }
        Ok(())
    }

    /// List what was held, when a digest is due: the first idle minute after the quiet hours, or
    /// `DIGEST_EVERY_MS` after the last. Up to `DIGEST_MAX` events, oldest first; the rest wait,
    /// and those held past `HOLD_MS` are only counted. What is due and whether it is time are read
    /// in the transaction that writes it.
    fn steward_digest(&self, s: &super::Settings, c: &Clock) -> Result<()> {
        let quiet_end =
            super::work::brief_minute(&s.quiet_to).filter(|_| s.quiet_from != s.quiet_to).map(|m| c.last_at_minute(m));
        let ready = |last: Option<i64>| match last {
            None => true,
            Some(at) => quiet_end.is_some_and(|end| at < end) || c.now - at >= DIGEST_EVERY_MS,
        };
        let l = self.language();
        let words = |listed: usize, more: usize, stale: usize| {
            let mut parts = vec![];
            if listed > 0 {
                parts.push(tr!(l, "{listed} 件，按时间列在下面", "{listed}, listed below in order"));
            }
            if more > 0 {
                parts.push(tr!(l, "另有 {more} 件下次再列", "{more} more next time"));
            }
            if stale > 0 {
                parts.push(tr!(l, "{stale} 件留了 3 天以上，不再列出", "{stale} held over 3 days, no longer listed"));
            }
            let text = tr!(l, "留下的事：{}。", "Held for you: {}.", parts.join(&tr!(l, "；", "; ")));
            let m = Message {
                id: new_id("a"),
                kind: MessageKind::Digest,
                text,
                at: c.now,
                via: Via::App,
                images: vec![],
                looked: vec![],
            };
            let log = LogEntry {
                id: new_id("l"),
                kind: LogKind::Digest,
                data: json!({ "message": m.id, "count": listed }),
                at: c.now,
                undone_at: None,
            };
            (m, log)
        };
        if self.db.write_digest(c.now, ready, words)? {
            self.steward_changed();
        }
        Ok(())
    }

    /// Judge one batch, if one is waiting: read the settings with the grant they were saved
    /// under, and the key of their version; claim a batch under that grant; run the session; keep
    /// its decisions or release it.
    async fn judge_batch(self: &Arc<Self>) -> Result<()> {
        // Another wake, or the person's answer, goes first: judging never waits.
        let Ok(_one) = self.steward.busy.try_lock() else { return Ok(()) };
        let (s, grant) = self.db.granted_settings()?;
        if !self.steward_ready(&s) || !s.proactive {
            return Ok(());
        }
        // A key of another version is being saved: next minute.
        let Ok(key) = self.steward_key(&s) else { return Ok(()) };
        // Nothing is judged in the quiet hours: what comes is held for the digest.
        let c = self.clock();
        if s.quiet_at(c.today().1) {
            return Ok(());
        }
        let snap =
            Snapshot { grant, api: s.api.as_str().into(), base_url: s.endpoint().into(), model: s.model.clone() };
        let Some(claim) = self.db.claim(&snap, c.now, self.cfg.steward_first_wait)? else { return Ok(()) };
        let stop = Arc::new(tokio::sync::Notify::new());
        *self.steward.judging.lock().unwrap() = Some(Judging { stop: stop.clone() });
        // The person may have written, or started writing, while it was claimed.
        if !self.steward_idle(now_ms())? {
            self.db.end_attempt(&claim.attempt, Outcome::Preempted, None, now_ms())?;
            *self.steward.judging.lock().unwrap() = None;
            return Ok(());
        }
        *self.steward.doing.lock().unwrap() = Some(Job::Judge);
        self.steward_changed();
        let l = self.language();
        let result = async {
            let app = self.clone();
            let dir = tokio::task::spawn_blocking(move || app.ensure_sidecar()).await??;
            if !self.db.attempt_holds(&claim.attempt, grant)? {
                bail!("what may be sent changed while the steward was getting ready");
            }
            let start = json!({
                "type": "start",
                "api": s.api,
                "baseUrl": s.endpoint(),
                "model": s.model,
                "key": key,
                "admit": true,
                "system": prompts::judge_system(l, s.name(), &c.now_line()),
                "history": [],
                "prompt": self.wiki_slices(&event_words(&claim), l) + &judge_prompt(&claim, &c, l),
                "tools": submit_definition(l),
                "maxTurns": REQUESTS_MAX,
            });
            let mut talk =
                JudgeTalk { app: self, claim: &claim, l, submits: 0, committed: false, stale: None, refused: None };
            let out = self.run_sidecar(&dir, &start, &mut talk, Some(&stop)).await;
            match (talk.committed, talk.stale, talk.refused, out) {
                (true, ..) => Ok(()),
                (_, Some(why), ..) => bail!("{why}"),
                (_, _, Some(why), _) => {
                    bail!(
                        "{}",
                        tr!(l, "模型交回的判断两次都不合规：{why}", "The model's decisions were wrong twice: {why}")
                    )
                }
                (.., Err(e)) => Err(e),
                (.., Ok(_)) => bail!("{}", tr!(l, "模型没有交回判断", "The model handed in no decisions")),
            }
        }
        .await;
        *self.steward.judging.lock().unwrap() = None;
        *self.steward.doing.lock().unwrap() = None;
        let mut failure = self.steward.failure.lock().unwrap();
        match result {
            Ok(()) => {
                failure.remove(&Job::Judge);
            }
            Err(e) => {
                let e = format!("{e:#}");
                // Not getting to the model (no request made: the sidecar did not start, the
                // quiet hours began) is not the batch's failure; stopped or voided, it has ended
                // already.
                let asked = self.db.attempt_requests(&claim.attempt)? > 0;
                let outcome = if asked { Outcome::Failed } else { Outcome::Interrupted };
                if self.db.end_attempt(&claim.attempt, outcome, Some(&e), now_ms())? {
                    failure.insert(Job::Judge, super::Failure { at: now_ms(), why: e });
                }
            }
        }
        drop(failure);
        self.steward_changed();
        Ok(())
    }
}

#[cfg(test)]
pub(super) fn check_for_test(args: &Value, claim: &Claim) -> std::result::Result<usize, String> {
    check_submit(args, claim).map(|(t, s)| t.len() + s.len())
}
