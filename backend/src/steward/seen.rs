//! What the app shows of proactive judging, in the person's words: today's counts on the
//! notifications source (worked out from the events' rows, never stored), and the messages it
//! wrote (a tell, a digest).
// @project-doc docs/interfaces/20261206-http_api_steward.md#steward

use super::{Settings, Source};
use crate::db::{BatchState, DecisionKind, Dropped, HOLD_MS, Listed, Message, MessageKind, SeenEvent};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::text::{Clock, one_line};
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::HashSet;

/// Where an event is. Worked out from its rows, never stored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Seen {
    Queued,
    Judging,
    Told,
    Skipped,
    Held,
    Digested,
    Failed,
    Expired,
    Revoked,
    /// Held past `HOLD_MS`: a digest counted it without listing it.
    Stale,
}

impl Seen {
    pub(super) fn of(e: &SeenEvent, now: i64) -> Seen {
        match e.dropped {
            Some(Dropped::Revoked) => return Seen::Revoked,
            Some(Dropped::Stale) => return Seen::Stale,
            None => {}
        }
        match e.decision {
            Some(DecisionKind::Tell) => return Seen::Told,
            Some(DecisionKind::Skip) => return Seen::Skipped,
            None => {}
        }
        if e.digested {
            return Seen::Digested;
        }
        match e.batch {
            Some(BatchState::Claimed) => return Seen::Judging,
            Some(BatchState::Failed) => return Seen::Failed,
            Some(BatchState::Released) => return Seen::Queued,
            _ => {}
        }
        if e.held.is_some() && now - e.created_at < HOLD_MS {
            Seen::Held
        } else if e.held.is_some() || now >= e.expires_at {
            Seen::Expired
        } else {
            Seen::Queued
        }
    }
}

impl App {
    /// Today's counts of what came in to be judged, in one line under the notifications source,
    /// with how judging goes now and what last went wrong. The parts add up to what it saw: what
    /// was revoked before it was judged is not counted, what waits or is being judged is.
    pub(super) fn seen_view(&self, s: &Settings, c: &Clock, l: Lang) -> Result<Value> {
        let (midnight, minute) = c.today();
        let mut today = [0usize; 5];
        for e in self.db.seen_events(midnight)?.iter().filter(|e| e.created_at >= midnight) {
            let part = match Seen::of(e, c.now) {
                Seen::Revoked => continue,
                Seen::Told => 1,
                Seen::Held | Seen::Digested | Seen::Failed | Seen::Expired | Seen::Stale => 2,
                Seen::Skipped => 3,
                Seen::Queued | Seen::Judging => 4,
            };
            today[0] += 1;
            today[part] += 1;
        }
        let line = match today {
            [0, ..] => tr!(l, "今天还没有要判断的事", "Nothing to judge today yet"),
            [n, told, held, skipped, 0] => tr!(
                l,
                "今天看了 {n} 件：告诉你 {told} 件、留下 {held} 件、没打扰 {skipped} 件",
                "Today: {n} seen, {told} told, {held} held, {skipped} let be"
            ),
            [n, told, held, skipped, waiting] => tr!(
                l,
                "今天看了 {n} 件：告诉你 {told} 件、留下 {held} 件、没打扰 {skipped} 件、{waiting} 件还在等",
                "Today: {n} seen, {told} told, {held} held, {skipped} let be, {waiting} waiting"
            ),
        };
        let failure = self.steward.failure.lock().unwrap().get(&super::work::Job::Judge).map(|f| f.why.clone());
        Ok(json!({
            "line": line,
            "failure": failure.map(|e| tr!(l, "上一次判断没做成：{e}", "The last judgment failed: {e}")),
            "today": [
                { "n": today[0], "label": tr!(l, "看了", "Seen") },
                { "n": today[1], "label": tr!(l, "告诉你", "Told") },
                { "n": today[2], "label": tr!(l, "留下的", "Held") },
                { "n": today[3], "label": tr!(l, "没打扰", "Let be") },
                { "n": today[4], "label": tr!(l, "还在等", "Waiting") },
            ],
            "caption": if s.quiet_at(minute) {
                tr!(l, "安静时段：来的事先留着，{} 后列一份「留下的事」给你。", "Quiet hours: what comes in is held, and listed after {}.", s.quiet_to.text())
            } else {
                tr!(
                    l,
                    "来了事情，等你 3 分钟没在和我说话再判断；你一开口我就停下。",
                    "What comes in is judged once you have not talked to me for 3 minutes; I stop as soon as you write."
                )
            },
        }))
    }

    /// What a tell, digest or team's message shows besides its text: its source line, the fact it
    /// rests on, the next step; the events it lists; the team and its run.
    pub(super) fn message_parts(&self, m: &Message, sources: &[Source], c: &Clock, l: Lang) -> Result<Value> {
        let kept: HashSet<&str> = sources.iter().map(|s| s.id.as_str()).collect();
        Ok(match m.kind {
            MessageKind::Tell => {
                let Some(parts) = self.db.tell_parts(&m.id)? else { return Ok(Value::Null) };
                let events = self.db.told_by(&m.id)?;
                let first = parts.evidence.first().cloned().or_else(|| events.first().map(|e| e.0.clone()));
                let words = match &first {
                    Some(v) => self.db.evidence_words(v)?,
                    None => None,
                };
                // Where the quoted words came from: the event of that evidence.
                let quoted = events.iter().find(|e| Some(&e.0) == first.as_ref()).or(events.first());
                let src = match quoted {
                    Some((_, app, at)) => format!("{app} · {}", c.time(*at)),
                    None => String::new(),
                };
                let gone = match &first {
                    Some(v) => self.db.evidence_source(v)?.is_some_and(|s| !kept.contains(s.as_str())),
                    None => false,
                };
                let fact = match words {
                    Some((title, subtitle, body)) => {
                        let parts: Vec<&str> = [title.as_str(), subtitle.as_str(), body.as_str()]
                            .into_iter()
                            .filter(|p| !p.is_empty())
                            .collect();
                        one_line(&parts.join(" · "), 120)
                    }
                    None if gone => tr!(l, "来源已删除", "Source removed"),
                    None => tr!(l, "原文已过期", "Words expired"),
                };
                json!({
                    "head": tr!(l, "✦ 主动告诉你", "✦ Telling you"),
                    "src": src,
                    "title": parts.title,
                    "fact": fact,
                    "next": parts.next,
                })
            }
            MessageKind::Team => self.team_note_parts(m, l)?,
            MessageKind::Digest => {
                let (items, more) = self.db.digest_of(&m.id)?.unwrap_or_default();
                json!({
                    "head": tr!(l, "◷ 留下的事", "◷ Held for you"),
                    "src": tr!(l, "按时间列出，Janus 自己列的，没有经过模型", "In order, listed by Janus without the model"),
                    "items": items
                        .iter()
                        .map(|(app, at, what, why)| {
                            let why = match why {
                                Listed::Quiet => tr!(l, "安静时段", "quiet hours"),
                                Listed::NotHandled => tr!(l, "没处理成", "not handled"),
                                Listed::Expired => tr!(l, "没等到你空闲", "you were busy"),
                            };
                            let (at, what) = (c.time(*at), one_line(what, 80));
                            let line = tr!(l, "{at} · {app} · {what}（{why}）", "{at} · {app} · {what} ({why})");
                            json!({ "at": at, "app": app, "what": what, "why": why, "line": line })
                        })
                        .collect::<Vec<_>>(),
                    "more": (more > 0).then(|| tr!(l, "另有 {more} 件，下一份再列", "{more} more, in the next one")),
                })
            }
            _ => Value::Null,
        })
    }
}
