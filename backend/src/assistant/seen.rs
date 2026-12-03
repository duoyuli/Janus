//! What the app shows of proactive judging, in the person's words: 「它看到的事」 (every event and
//! where it went, its state worked out from its rows), today's counts, and the messages it wrote
//! (a tell, a digest).
// @project-doc docs/interfaces/20261031-http_api.md#assistant

use super::{Settings, Source, SourceKind};
use crate::db::{BatchState, DecisionKind, Dropped, HOLD_MS, Listed, Message, MessageKind, SeenEvent, SkipWhy};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::text::{Clock, one_line};
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::HashSet;

/// How far back the page lists events: past the `HOLD_MS` an event waits for a digest, so one held
/// too long is seen expired.
const SEEN_MS: i64 = 7 * 24 * 3600 * 1000;

/// Where an event is, as the page names it. Worked out from its rows, never stored.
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
}

impl Seen {
    fn of(e: &SeenEvent, now: i64) -> Seen {
        if e.dropped == Some(Dropped::Revoked) {
            return Seen::Revoked;
        }
        match e.decision.as_ref().map(|d| d.kind) {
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

    fn key(self) -> &'static str {
        match self {
            Seen::Queued => "queued",
            Seen::Judging => "judging",
            Seen::Told => "told",
            Seen::Skipped => "skipped",
            Seen::Held => "held",
            Seen::Digested => "digested",
            Seen::Failed => "failed",
            Seen::Expired => "expired",
            Seen::Revoked => "revoked",
        }
    }

    /// The tone of its pill: told violet, held amber, not handled red, the rest quiet.
    fn tone(self) -> &'static str {
        match self {
            Seen::Told => "violet",
            Seen::Held | Seen::Digested => "amber",
            Seen::Failed | Seen::Expired => "red",
            Seen::Queued | Seen::Judging => "blue",
            Seen::Skipped | Seen::Revoked => "gray",
        }
    }

    /// Which of the page's lists it is in: what to look at, what was let be, what was not
    /// handled; what was withdrawn is only in the list of all.
    fn group(self) -> &'static str {
        match self {
            Seen::Skipped => "skipped",
            Seen::Failed | Seen::Expired => "failed",
            Seen::Revoked => "revoked",
            _ => "main",
        }
    }

    fn label(self, l: Lang) -> String {
        match self {
            Seen::Queued => tr!(l, "等你空闲", "Waiting for you"),
            Seen::Judging => tr!(l, "判断中", "Judging"),
            Seen::Told => tr!(l, "告诉了", "Told"),
            Seen::Skipped => tr!(l, "没打扰", "Let be"),
            Seen::Held => tr!(l, "留到摘要", "Held"),
            Seen::Digested => tr!(l, "已收入摘要", "In a digest"),
            Seen::Failed => tr!(l, "没处理成", "Not handled"),
            Seen::Expired => tr!(l, "过期", "Expired"),
            Seen::Revoked => tr!(l, "作废", "Withdrawn"),
        }
    }
}

fn why_label(why: SkipWhy, l: Lang) -> String {
    match why {
        SkipWhy::NotForYou => tr!(l, "和你无关", "Not for you"),
        SkipWhy::LowValue => tr!(l, "价值不高", "Of little value"),
        SkipWhy::Other => tr!(l, "其他", "Other"),
    }
}

/// The line under an event: why it is where it is.
fn why_line(e: &SeenEvent, state: Seen, now: i64, l: Lang) -> String {
    match state {
        Seen::Skipped => {
            let why = e.decision.as_ref().and_then(|d| d.why).map(|w| why_label(w, l)).unwrap_or_default();
            match e.decision.as_ref().and_then(|d| d.note.as_deref()) {
                Some(note) => tr!(l, "{why}：{note}", "{why}: {note}"),
                None => why,
            }
        }
        Seen::Held => tr!(l, "安静时段留下，结束后列进「留下的事」", "Held in the quiet hours; listed when they end"),
        Seen::Digested if e.held.is_some() => {
            tr!(l, "安静时段留下，已列进「留下的事」", "Held in the quiet hours; listed since")
        }
        Seen::Digested if e.batch == Some(BatchState::Failed) => tr!(
            l,
            "判断了三次都没交回合法结果，已列进「留下的事」",
            "Three judgments handed in nothing valid; listed since"
        ),
        Seen::Digested => {
            tr!(l, "6 小时内没等到你空闲，已列进「留下的事」", "You were not idle within 6 hours; listed since")
        }
        Seen::Failed => tr!(
            l,
            "判断了三次都没交回合法结果，会列进下一次「留下的事」",
            "Three judgments handed in nothing valid; it goes in the next digest"
        ),
        Seen::Expired if now - e.created_at >= HOLD_MS => tr!(
            l,
            "过期未处理：等了 3 天没列进「留下的事」",
            "Expired, not handled: not listed in a digest within 3 days"
        ),
        Seen::Expired => tr!(
            l,
            "6 小时内没等到你空闲，会列进下一次「留下的事」",
            "You were not idle within 6 hours; it goes in the next digest"
        ),
        Seen::Revoked => tr!(
            l,
            "主动判断撤回了（改了档位、删了来源或关了主动提醒），不再处理",
            "Judging was withdrawn (tier changed, source removed or proactive off); not handled"
        ),
        Seen::Queued | Seen::Judging | Seen::Told => String::new(),
    }
}

/// What an event says: its title, else its body; or why its words are gone.
fn what(title: Option<&str>, body: Option<&str>, source_gone: bool, l: Lang) -> String {
    match (title.filter(|t| !t.is_empty()), body) {
        (Some(t), _) => one_line(t, 60),
        (None, Some(b)) if !b.is_empty() => one_line(b, 60),
        _ if source_gone => tr!(l, "来源已删除", "Source removed"),
        _ => tr!(l, "原文已过期", "Words expired"),
    }
}

impl App {
    /// 「它看到的事」 and today's counts, when any app is judged or anything was.
    pub(super) fn seen_view(&self, s: &Settings, sources: &[Source], c: &Clock, l: Lang) -> Result<Value> {
        let kept: HashSet<&str> = sources.iter().map(|s| s.id.as_str()).collect();
        let events = self.db.seen_events(c.now - SEEN_MS)?;
        let (midnight, minute) = c.today();
        let judged_apps = sources
            .iter()
            .filter(|s| s.enabled && s.kind == SourceKind::Notifications)
            .flat_map(|s| s.apps.iter())
            .filter(|a| a.tier.judged())
            .count();
        let mut today = [0usize; 4];
        let (mut skipped, mut failed) = (0, 0);
        let rows: Vec<Value> = events
            .iter()
            .map(|e| {
                let state = Seen::of(e, c.now);
                match state.group() {
                    "skipped" => skipped += 1,
                    "failed" => failed += 1,
                    _ => {}
                }
                if e.created_at >= midnight {
                    today[0] += 1;
                    match state {
                        Seen::Told => today[1] += 1,
                        Seen::Held | Seen::Digested => today[2] += 1,
                        Seen::Skipped => today[3] += 1,
                        _ => {}
                    }
                }
                let gone = !kept.contains(e.source.as_str());
                let mut why = why_line(e, state, c.now, l);
                if gone && state != Seen::Revoked {
                    why = match why.is_empty() {
                        true => tr!(l, "来源已删除", "Source removed"),
                        false => tr!(l, "{why} · 来源已删除", "{why} · source removed"),
                    };
                }
                json!({
                    "id": e.id,
                    "at": if e.delivered_at >= midnight { c.time(e.delivered_at) } else { c.date_time(e.delivered_at, l) },
                    "what": what(e.title.as_deref(), e.body.as_deref(), gone, l),
                    "app": e.app,
                    "why": why,
                    "state": state.key(),
                    "group": state.group(),
                    "pill": { "text": state.label(l), "tone": state.tone() },
                    "message": e.decision.as_ref().and_then(|d| d.message.clone()),
                    "sourceGone": gone,
                })
            })
            .collect();
        // Each list a row's `group` names; the one of what was not handled only when it has any.
        let filters: Vec<Value> = [
            Some(json!({ "key": "main", "label": tr!(l, "要看的", "To look at") })),
            Some(json!({ "key": "skipped", "label": tr!(l, "没打扰 {skipped}", "Let be {skipped}") })),
            (failed > 0)
                .then(|| json!({ "key": "failed", "label": tr!(l, "没处理成 {failed}", "Not handled {failed}") })),
            Some(json!({ "key": "all", "label": tr!(l, "全部", "All") })),
        ]
        .into_iter()
        .flatten()
        .collect();
        let quiet = s.quiet_at(minute);
        let failure = self.assistant.failure.lock().unwrap().get(&super::work::Job::Judge).cloned();
        Ok(json!({
            "on": s.proactive && judged_apps > 0,
            "events": rows,
            "skipped": skipped,
            "filters": filters,
            "skippedLine": (skipped > 0).then(|| tr!(l, "没打扰的 {skipped} 件折叠了", "{skipped} let be, folded")),
            "note": tr!(
                l,
                "只列「主动判断」档的应用来的事，最近 7 天。只收集的应用不在这里。",
                "Only what came from apps in a judging tier, the last 7 days. Apps only collected are not here."
            ),
            "empty": tr!(l, "还没有。", "Nothing yet."),
            "failure": failure.map(|e| tr!(l, "上一次判断没做成：{e}", "The last judgment failed: {e}")),
            "today": [
                { "n": today[0], "label": tr!(l, "看了", "Seen") },
                { "n": today[1], "label": tr!(l, "告诉你", "Told") },
                { "n": today[2], "label": tr!(l, "留下的", "Held") },
                { "n": today[3], "label": tr!(l, "没打扰", "Let be") },
            ],
            "caption": if quiet {
                tr!(l, "安静时段：来的事先留着，{} 后列一份「留下的事」给你。", "Quiet hours: what comes in is held, and listed after {}.", s.quiet_to)
            } else {
                tr!(
                    l,
                    "来了事情，等你 3 分钟没在和我说话再判断；你一开口我就停下。",
                    "What comes in is judged once you have not talked to me for 3 minutes; I stop as soon as you write."
                )
            },
        }))
    }

    /// What a tell or digest message shows besides its text: its source line, the fact it rests
    /// on, the next step; or the events it lists.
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
                    "more": (more > 0).then(|| tr!(l, "另有 {more} 件，在「它看到的事」里", "{more} more, in What it saw")),
                })
            }
            _ => Value::Null,
        })
    }
}
