//! What the app shows of the assistant, written here in the person's language: where setting it up
//! stands, today (the brief, proposals waiting for approval with each change spelled out, todos,
//! what it did), the conversation, the sources, its memory with recent changes and the log. The app
//! only lays it out.
// @project-doc docs/interfaces/20261031-http_api.md#assistant

use super::sidecar::Install;
use super::work::Job;
use super::{Source, SourceKind};
use crate::db::{FolderOp, LogEntry, LogKind, MessageKind, Via, WeixinDelivery};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::text::Clock;
use anyhow::Result;
use serde_json::{Value, json};

const DAY_MS: i64 = 24 * 3600 * 1000;
/// How many log entries and conversation messages the view carries.
const LOG_MAX: usize = 100;
const MESSAGES_DAYS: i64 = 7;

/// One change of a proposal in words: what moves where, what folder is new.
fn op_line(op: &FolderOp, l: Lang) -> (&'static str, String) {
    match op {
        FolderOp::Mkdir { path } => ("mkdir", tr!(l, "新建文件夹 {path}/", "New folder {path}/")),
        FolderOp::Move { from, to } => {
            let (fa, fb) = (std::path::Path::new(from), std::path::Path::new(to));
            let line = if fa.parent() == fb.parent() {
                tr!(l, "{from} 改名为 {}", "Rename {from} to {}", fb.file_name().unwrap_or_default().to_string_lossy())
            } else {
                tr!(l, "{from} → {to}", "{from} → {to}")
            };
            ("move", line)
        }
    }
}

/// What approving a proposal never does, said on every card.
fn keeps(l: Lang) -> Vec<String> {
    vec![
        tr!(l, "不删除任何文件", "Nothing is deleted"),
        tr!(l, "不覆盖已有的文件", "Nothing is overwritten"),
        tr!(l, "不改文件的内容", "No file's content changes"),
        tr!(l, "列出的以外，别的文件都不动", "Nothing outside this list moves"),
    ]
}

fn log_line(e: &LogEntry, l: Lang) -> (String, bool) {
    let d = &e.data;
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    match e.kind {
        LogKind::Memory => {
            let by_person = d["byPerson"] == true;
            let (before, after) = (&d["before"], &d["after"]);
            let line = match (before.is_object(), after.is_object(), by_person) {
                (false, true, false) => tr!(l, "记下：{}", "Kept: {}", s(&after["text"])),
                (false, true, true) => tr!(l, "你写了：{}", "You wrote: {}", s(&after["text"])),
                (true, true, false) => {
                    tr!(l, "改写：{} → {}", "Rewrote: {} → {}", s(&before["text"]), s(&after["text"]))
                }
                (true, true, true) => tr!(l, "你改了：{}", "You changed: {}", s(&after["text"])),
                (true, false, false) => tr!(l, "删掉：{}", "Dropped: {}", s(&before["text"])),
                (true, false, true) => tr!(l, "你删了：{}", "You dropped: {}", s(&before["text"])),
                (false, false, _) => String::new(),
            };
            (line, true)
        }
        LogKind::Todo => (tr!(l, "记了一条待办：{}", "Noted a todo: {}", s(&d["text"])), true),
        LogKind::Proposed => (
            tr!(
                l,
                "提了整理方案「{}」，{} 项改动，等你审批",
                "Proposed \"{}\", {} changes, for your approval",
                s(&d["title"]),
                d["count"]
            ),
            false,
        ),
        LogKind::Applied => {
            let n = d["done"].as_array().map(Vec::len).unwrap_or(0);
            (
                tr!(
                    l,
                    "按你的批准整理了「{}」：{} 项改动",
                    "Made {1} changes of \"{0}\" you approved",
                    s(&d["title"]),
                    n
                ),
                true,
            )
        }
        LogKind::Collected => {
            (tr!(l, "从「{}」收进 {} 条新内容", "Collected {1} new from \"{0}\"", s(&d["name"]), d["count"]), false)
        }
        // The brief's title needs the clock: `log_page` writes this row.
        LogKind::Brief => (String::new(), false),
        LogKind::Judged => {
            let told = d["told"].as_array().map(Vec::len).unwrap_or(0);
            let skipped = d["skipped"].as_u64().unwrap_or(0);
            (
                tr!(
                    l,
                    "看了 {} 件新来的事：告诉你 {told} 件，{skipped} 件没打扰",
                    "Looked at {} things that came in: told you of {told}, let {skipped} be",
                    d["count"]
                ),
                false,
            )
        }
        LogKind::Digest => (
            tr!(
                l,
                "把留下的 {} 件事列进对话（没用模型）",
                "Listed {} held things in the conversation (no model)",
                d["count"]
            ),
            false,
        ),
        LogKind::Delegated => {
            (tr!(l, "交给「{}」团队：{}", "Passed to the {} team: {}", s(&d["team"]), s(&d["goal"])), true)
        }
        LogKind::Drafted => (
            tr!(
                l,
                "起草了给「{}」团队的目标（草稿 {}）：{}，等你确认",
                "Drafted a goal for the {} team (draft {}): {}, for your go",
                s(&d["team"]),
                d["code"],
                s(&d["goal"])
            ),
            false,
        ),
        LogKind::Relayed => {
            (tr!(l, "转给「{}」团队：{}", "Passed on to the {} team: {}", s(&d["team"]), s(&d["text"])), false)
        }
        LogKind::Answered => (
            tr!(
                l,
                "替你回答了「{}」团队的提问 #{}：{}",
                "Answered the {} team's question #{} for you: {}",
                s(&d["team"]),
                d["n"],
                s(&d["answer"])
            ),
            false,
        ),
        LogKind::Stopped => (tr!(l, "停止了「{}」团队的任务", "Stopped the {} team's run", s(&d["team"])), false),
    }
}

fn source_line(s: &Source, count: i64, collected: Option<&super::sources::Collected>, l: Lang, c: &Clock) -> String {
    if !s.enabled {
        return tr!(l, "已暂停", "Paused");
    }
    if let Some(e) = collected.and_then(|got| got.error.as_ref()) {
        return e.clone();
    }
    if s.kind == SourceKind::Notifications && s.apps.is_empty() {
        return tr!(l, "还没选读哪些应用的通知", "No apps picked yet");
    }
    if s.kind == SourceKind::Sessions && s.records.is_empty() && s.janus.is_empty() {
        return tr!(l, "还没有会话目录，加一个", "No session folders yet; add one");
    }
    match collected {
        Some(got) => tr!(l, "{count} 条 · {}收集", "{count} items · collected {}", c.date_time(got.at, l)),
        None => tr!(l, "{count} 条", "{count} items"),
    }
}

/// Counts in words, the ones above zero joined: 「记了 2 条待办、提了 1 个整理方案」.
pub(super) fn joined(parts: Vec<(usize, String)>, l: Lang) -> Option<String> {
    let parts: Vec<String> = parts.into_iter().filter(|(n, _)| *n > 0).map(|(_, s)| s).collect();
    (!parts.is_empty()).then(|| parts.join(&tr!(l, "、", ", ")))
}

/// The line under the page's title: how many sources it watches and when it last looked.
fn glance(enabled: usize, last: Option<i64>, c: &Clock, l: Lang) -> String {
    match (enabled, last) {
        (0, _) => tr!(l, "还没有在读的信息源", "No source is read yet"),
        (n, Some(at)) => {
            tr!(l, "看着 {n} 个信息源 · {}看过一遍", "Watching {n} sources · looked {}", c.date_time(at, l))
        }
        (n, None) => tr!(l, "看着 {n} 个信息源", "Watching {n} sources"),
    }
}

/// The cards at the head of the context page, one line each: how many sources it reads, how many
/// things it remembers, and how many things it did today (collections not counted, as the
/// operations log does not list them).
fn context_lines(reading: usize, remembered: usize, did_today: usize, l: Lang) -> Value {
    json!({
        "sources": match reading {
            0 => tr!(l, "还没有在读的", "None read yet"),
            n => tr!(l, "{n} 个在读", "{n} read"),
        },
        "memory": match remembered {
            0 => tr!(l, "还没有", "None yet"),
            n => tr!(l, "{n} 条", "{n} entries"),
        },
        "log": match did_today {
            0 => tr!(l, "今天还没有", "None today"),
            n => tr!(l, "今天 {n} 次", "{n} today"),
        },
    })
}

/// What a log entry is about, as the log page's column names it; none for a collection.
fn kind_label(kind: LogKind, l: Lang) -> Option<String> {
    Some(match kind {
        LogKind::Memory => tr!(l, "另一个我", "Another Me"),
        LogKind::Todo => tr!(l, "待办", "Todo"),
        LogKind::Proposed => tr!(l, "整理方案", "Proposal"),
        LogKind::Applied => tr!(l, "整理文件夹", "Folder"),
        LogKind::Brief => tr!(l, "简报", "Brief"),
        LogKind::Judged => tr!(l, "告诉你", "Told you"),
        LogKind::Digest => tr!(l, "留下的事", "Held"),
        LogKind::Delegated | LogKind::Drafted | LogKind::Relayed | LogKind::Answered | LogKind::Stopped => {
            tr!(l, "团队", "Teams")
        }
        LogKind::Collected => return None,
    })
}

/// What one wake kept, as a reply shows it under its text: each memory and todo change, each
/// proposal, to undo where it can be.
fn kept(entries: &[&LogEntry], l: Lang) -> Vec<Value> {
    entries
        .iter()
        .filter_map(|e| {
            let label = kind_label(e.kind, l)?;
            let d = &e.data;
            let text = match e.kind {
                LogKind::Memory => d["after"]["text"].as_str().map(str::to_string).unwrap_or_else(|| {
                    tr!(l, "删掉「{}」", "Dropped \"{}\"", d["before"]["text"].as_str().unwrap_or_default())
                }),
                LogKind::Todo => d["text"].as_str().unwrap_or_default().to_string(),
                LogKind::Proposed | LogKind::Applied => d["title"].as_str().unwrap_or_default().to_string(),
                _ => log_line(e, l).0,
            };
            let (_, can_undo) = log_line(e, l);
            Some(json!({
                "id": e.id,
                "label": label,
                "text": text,
                "canUndo": can_undo && e.undone_at.is_none(),
                "undone": e.undone_at.is_some(),
            }))
        })
        .collect()
}

impl App {
    /// Everything the app's assistant page shows; `brief` picks the brief it shows (the latest
    /// when none or unknown).
    pub fn assistant_view(&self, l: Lang, brief: Option<&str>) -> Result<Value> {
        let c = self.clock();
        let now = c.now;
        let s = self.assistant_settings()?;
        let key_set = self.assistant_key_set();
        let sources = self.db.list::<Source>()?;
        let step = if s.model.is_empty() || !key_set {
            Some("model")
        } else if s.consented_at.is_none() {
            Some("consent")
        } else if sources.is_empty() {
            Some("sources")
        } else {
            None
        };
        let doing = *self.assistant.doing.lock().unwrap();
        let install = self.sidecar_install();
        let working = match (&install, doing) {
            (Install::Installing, _) => Some(tr!(
                l,
                "第一次用，正在准备助理的运行组件（约 100 MB）…",
                "First use: getting the assistant ready (about 100 MB)…"
            )),
            (_, Some(Job::Brief)) => Some(tr!(l, "正在写今天的简报…", "Writing today's brief…")),
            (_, Some(Job::Organize)) => Some(tr!(l, "正在整理新内容…", "Looking over what came in…")),
            (_, Some(Job::Reply)) => Some(tr!(l, "正在想…", "Thinking…")),
            (_, Some(Job::Test)) => Some(tr!(l, "正在试连模型…", "Trying the model…")),
            (_, Some(Job::Judge)) => Some(tr!(l, "正在看刚来的事…", "Looking at what just came in…")),
            _ => None,
        };
        let failure = match &install {
            Install::Failed(e) => Some(e.clone()),
            // The judgment's failure is on its own page: it does not hold the rest back.
            _ => {
                let failure = self.assistant.failure.lock().unwrap();
                [Job::Reply, Job::Test, Job::Brief, Job::Organize].iter().find_map(|j| failure.get(j).cloned())
            }
        };

        let names: std::collections::HashMap<&str, &str> =
            sources.iter().map(|s| (s.id.as_str(), s.name.as_str())).collect();
        let proposals: Vec<Value> = self
            .db
            .open_proposals()?
            .iter()
            .map(|p| {
                let changes: Vec<Value> = p
                    .ops
                    .iter()
                    .enumerate()
                    .map(|(i, op)| {
                        let (kind, line) = op_line(op, l);
                        json!({ "index": i, "kind": kind, "line": line })
                    })
                    .collect();
                json!({
                    "id": p.id,
                    "title": p.title,
                    "why": p.why,
                    "source": names.get(p.source.as_str()).copied().unwrap_or_default(),
                    "at": c.date_time(p.created_at, l),
                    "changes": changes,
                    "keeps": keeps(l),
                })
            })
            .collect();
        let todos: Vec<Value> = self
            .db
            .todos(now - DAY_MS)?
            .iter()
            .map(|t| {
                json!({
                    "id": t.id,
                    "text": t.text,
                    "done": t.done_at.is_some(),
                    "due": t.due.map(|d| c.date_time(d, l)),
                    "overdue": t.done_at.is_none() && t.due.is_some_and(|d| d < now),
                })
            })
            .collect();
        let (midnight, _) = c.today();
        let entries = self.db.log(LOG_MAX)?;

        // The conversation: the person's messages and the replies, each reply with what its wake
        // kept. Briefs are not in it: they have their own place.
        let since = now - MESSAGES_DAYS * DAY_MS;
        let week = self.db.log_between(since, i64::MAX)?;
        // What became of the person's WeChat messages: under the answer, or under the message
        // when it got none.
        let (mut sent, mut unanswered) = (std::collections::HashMap::new(), std::collections::HashMap::new());
        for (said, reply, d) in self.db.weixin_outcomes(since)? {
            match reply {
                Some(r) => sent.insert(r, delivery(d, l)),
                None => unanswered.insert(said, unanswered_because(d, l)),
            };
        }
        let messages: Vec<Value> = self
            .db
            .messages(since)?
            .iter()
            .filter(|m| m.kind != MessageKind::Brief)
            .map(|m| {
                let by: Vec<&LogEntry> = week.iter().filter(|e| e.data["by"] == m.id.as_str()).collect();
                Ok(json!({
                    "id": m.id,
                    "kind": m.kind,
                    "text": m.text,
                    "at": c.time(m.at),
                    "day": c.day(m.at, l),
                    "kept": kept(&by, l),
                    "via": m.via,
                    // The person's messages from WeChat are marked so.
                    "viaLabel": (m.kind == MessageKind::User && m.via == Via::Weixin).then(|| tr!(l, "微信", "WeChat")),
                    // How an answer to WeChat went back; none while it is being answered or sent.
                    "delivery": sent.get(&m.id).or(unanswered.get(&m.id)).cloned().flatten(),
                    // The pictures the person sent with it, for the app to fetch and show.
                    "images": m.images.iter().enumerate().map(|(i, p)| json!({
                        "url": format!("/api/assistant/images/{}/{}", m.id, i + 1),
                        "mimeType": p.mime_type,
                        "size": p.size,
                    })).collect::<Vec<_>>(),
                    // A tell's or a digest's parts; null for the others.
                    "parts": self.message_parts(m, &sources, &c, l)?,
                }))
            })
            .collect::<Result<_>>()?;

        let counts = self.db.item_counts()?;
        let collected = self.assistant.collected.lock().unwrap().clone();
        let source_rows: Vec<Value> = sources
            .iter()
            .map(|s| {
                let count = counts.get(&s.id).copied().unwrap_or(0);
                json!({
                    "id": s.id,
                    "kind": s.kind,
                    "name": s.name,
                    "enabled": s.enabled,
                    "path": s.path,
                    "records": s.records.iter().map(|r| json!({ "of": r.of, "path": r.path, "agent": r.of.product_name() })).collect::<Vec<_>>(),
                    // Janus's own conversations, each read (`on`) or not, for a sessions source.
                    "janus": if s.kind == SourceKind::Sessions {
                        super::JanusRecords::ALL.iter().map(|&r| json!({ "of": r, "label": r.label(l), "on": s.janus.contains(&r) })).collect::<Vec<_>>()
                    } else {
                        vec![]
                    },
                    "apps": s.apps,
                    "organize": s.organize,
                    "count": count,
                    "line": source_line(s, count, collected.get(&s.id), l, &c),
                    "error": collected.get(&s.id).and_then(|c| c.error.clone()),
                })
            })
            .collect();
        let last_look = sources
            .iter()
            .filter(|s| s.enabled)
            .filter_map(|s| collected.get(&s.id).filter(|c| c.error.is_none()).map(|c| c.at))
            .max();
        let briefs = self.db.briefs()?;
        let no_brief = match s.brief_at.as_str() {
            "" => tr!(l, "还没有简报", "No brief yet"),
            at => tr!(l, "还没有简报，每天 {at} 写一份", "No brief yet; one is written daily at {at}"),
        };
        // Briefs in WeChat are turned on only while connected; off, always.
        let brief_weixin_enabled = s.brief_weixin || self.db.weixin_link()?.is_some();
        let (memory, remembered) = self.memory_page(&entries, midnight, &names, &c, l)?;
        let did_today = entries.iter().filter(|e| e.at >= midnight && kind_label(e.kind, l).is_some()).count();
        let reading = sources.iter().filter(|s| s.enabled).count();
        Ok(json!({
            "name": s.name(),
            "context": context_lines(reading, remembered, did_today, l),
            "setup": {
                "name": s.name,
                "step": step,
                "api": s.api,
                // The formats the settings offer, each with the path it requests and its defaults.
                "apis": super::ApiKind::ALL.iter().map(|&k| api_choice(k, l)).collect::<Vec<_>>(),
                "baseUrl": s.base_url,
                "model": s.model,
                "keySet": key_set,
                "consented": s.consented_at.map(|t| c.date_time(t, l)),
                "briefAt": s.brief_at,
                // The time the daily brief takes when it is turned back on.
                "briefDefault": super::Settings::default().brief_at,
                // The briefs page's button that opens the daily brief's settings.
                "briefLine": match s.brief_at.as_str() {
                    "" => tr!(l, "每日简报已关闭", "Daily brief off"),
                    at => tr!(l, "每天 {at}", "Daily at {at}"),
                },
                // Where else each brief goes, one row per channel, with the field that saves it.
                "briefTo": [{
                    "field": "briefWeixin",
                    "label": tr!(l, "微信", "WeChat"),
                    "on": s.brief_weixin,
                    "enabled": brief_weixin_enabled,
                    "note": if brief_weixin_enabled {
                        tr!(
                            l,
                            "简报全文会经过微信的服务器。微信只在你最后一条消息后的 24 小时内能发，超过时等你下次在微信里说话再发。",
                            "The whole brief goes through WeChat's servers. WeChat takes it only within 24 hours of your last message there; after that it waits until you next write."
                        )
                    } else {
                        tr!(l, "先在助理设置的「微信」里连上微信。", "Connect WeChat first, under WeChat in the assistant's settings.")
                    },
                }],
                "organizeMinutes": s.organize_minutes,
                "proactive": s.proactive,
                "quietFrom": s.quiet_from,
                "quietTo": s.quiet_to,
                // The tiers an app's notifications can be in, worded, and what judging sends where.
                "tiers": super::Tier::ALL.iter().map(|&t| json!({ "tier": t, "label": tier_label(t, l) })).collect::<Vec<_>>(),
                "tierNote": tr!(
                    l,
                    "每个应用选一档。「只收集」的进简报和你问它时的搜索，不会被主动判断。打开「主动判断」时，这个应用每条通知的应用名、标题、副标题、正文的前 1500 字和时间会发给 {}，打开之前收到的不算。",
                    "Pick a tier for each app. Apps only collected go in the brief and in searches when you ask, never judged. With judging on, each notification's app, title, subtitle, first 1500 characters of body and time are sent to {}; what came before is not.",
                    model_line(&s)
                ),
                "withdrawNote": tr!(l, "撤回从下一次请求开始生效，已经发出的那一次收不回。", "Withdrawing applies from the next request; one already sent cannot be taken back."),
                // The choices of how often it looks over what came in, worded.
                "organizeChoices": super::Settings::ORGANIZE_CHOICES.iter().map(|&m| json!({ "minutes": m, "label": organize_label(m, l) })).collect::<Vec<_>>(),
                // Each workspace and what the assistant may do with its team.
                "teams": self.teams_setup(&s, l)?,
            },
            // The goals waiting for the person's go, and the runs passed on this week.
            "teams": self.teams_view(&s, &c, l)?,
            "working": working,
            "failure": failure,
            "glance": glance(sources.iter().filter(|s| s.enabled).count(), last_look, &c, l),
            "today": {
                "proposals": proposals,
                "todos": todos,
            },
            "brief": self.brief_detail(&briefs, brief, &names, &c, l)?,
            "noBrief": no_brief,
            "briefs": super::review::brief_list(&briefs, &c, l),
            "messages": messages,
            "sources": source_rows,
            "sessions": super::sources::sessions_words(l),
            "memory": memory,
            "log": self.log_page(&entries, &briefs, &c, l)?,
            "seen": self.seen_view(&s, &sources, &c, l)?,
            "talkable": step.is_none() || step == Some("sources"),
            "weixin": self.weixin_view(&c, l)?,
        }))
    }

    /// 另一个我: the entries by topic, each with where it came from, when, and whether it is new or
    /// changed today (with what it was); and how many there are.
    fn memory_page(
        &self,
        entries: &[LogEntry],
        midnight: i64,
        names: &std::collections::HashMap<&str, &str>,
        c: &Clock,
        l: Lang,
    ) -> Result<(Value, usize)> {
        let memory = self.db.assistant_memory()?;
        let mut topics: Vec<(String, Vec<Value>)> = vec![];
        let (mut new, mut changed) = (0, 0);
        for m in &memory {
            let mut from: Vec<&str> = vec![];
            for id in &m.basis {
                if let Some(name) = self.db.item(id)?.and_then(|it| names.get(it.source.as_str()).copied())
                    && !from.contains(&name)
                {
                    from.push(name);
                }
            }
            let from = match (m.basis.is_empty(), from.is_empty()) {
                (true, _) => tr!(l, "你说的", "You said"),
                (false, true) => tr!(l, "依据的内容已经不在了", "What it rested on is gone"),
                (false, false) => from.join(&tr!(l, "、", ", ")),
            };
            // What it was before today's first change, from the log.
            let was = entries
                .iter()
                .rev()
                .find(|e| {
                    e.kind == LogKind::Memory
                        && e.at >= midnight
                        && e.data["after"]["id"] == m.id.as_str()
                        && e.data["before"].is_object()
                })
                .and_then(|e| e.data["before"]["text"].as_str())
                .filter(|t| *t != m.text);
            let tag = if m.created_at >= midnight {
                new += 1;
                Some(tr!(l, "今天", "Today"))
            } else if m.updated_at >= midnight {
                changed += 1;
                Some(tr!(l, "今天改过", "Changed today"))
            } else {
                None
            };
            let row = json!({
                "id": m.id,
                "topic": m.topic,
                "text": m.text,
                "from": from,
                "at": c.date_time(m.updated_at, l),
                "tag": tag,
                "was": was.map(|w| tr!(l, "原来是「{w}」", "Was \"{w}\"")),
            });
            match topics.iter_mut().find(|(t, _)| *t == m.topic) {
                Some((_, rows)) => rows.push(row),
                None => topics.push((m.topic.clone(), vec![row])),
            }
        }
        let today = joined(
            vec![
                (new, tr!(l, "今天新记 {new} 条", "{new} new today")),
                (changed, tr!(l, "今天改了 {changed} 条", "{changed} changed today")),
            ],
            l,
        );
        let line = match today {
            Some(t) => tr!(l, "{} 条 · {t}", "{} entries · {t}", memory.len()),
            None => tr!(l, "{} 条", "{} entries", memory.len()),
        };
        let page = json!({
            "line": line,
            "topics": topics.into_iter().map(|(topic, entries)| json!({ "topic": topic, "entries": entries })).collect::<Vec<_>>(),
        });
        Ok((page, memory.len()))
    }

    /// 操作记录: what it did, by day, newest first, with the briefs it wrote; each row with what
    /// can be done about it (undo it, see the brief while it is kept, see the proposal while it
    /// waits).
    fn log_page(&self, entries: &[LogEntry], briefs: &[crate::db::Message], c: &Clock, l: Lang) -> Result<Value> {
        let open: Vec<String> = self.db.open_proposals()?.into_iter().map(|p| p.id).collect();
        let rows: Vec<(i64, Value)> = entries
            .iter()
            .filter_map(|e| {
                let kind = kind_label(e.kind, l)?;
                if e.kind == LogKind::Brief {
                    let id = e.data["brief"].as_str().unwrap_or_default();
                    let wrote = tr!(l, "写了{}", "Wrote {}", super::review::title(e.at, c, l).to_lowercase());
                    let kept = briefs.iter().any(|b| b.id == id);
                    let line = if kept { wrote } else { tr!(l, "{wrote}（已删除）", "{wrote} (deleted)") };
                    return Some((
                        e.at,
                        json!({ "id": e.id, "at": c.time(e.at), "kind": kind, "line": line,
                                "action": kept.then_some("brief"), "target": kept.then_some(id), "undone": false }),
                    ));
                }
                let (line, can_undo) = log_line(e, l);
                let proposal =
                    e.data["proposal"].as_str().filter(|p| e.kind == LogKind::Proposed && open.iter().any(|o| o == p));
                let (action, target) = match (can_undo && e.undone_at.is_none(), proposal) {
                    (true, _) => (Some("undo"), Some(e.id.clone())),
                    (false, Some(p)) => (Some("proposal"), Some(p.to_string())),
                    _ => (None, None),
                };
                Some((
                    e.at,
                    json!({ "id": e.id, "at": c.time(e.at), "kind": kind, "line": line,
                            "action": action, "target": target, "undone": e.undone_at.is_some() }),
                ))
            })
            .collect();
        let mut days: Vec<(String, Vec<Value>)> = vec![];
        for (at, row) in rows {
            let day = c.day(at, l);
            match days.last_mut() {
                Some((d, rows)) if *d == day => rows.push(row),
                _ => days.push((day, vec![row])),
            }
        }
        Ok(json!(days.into_iter().map(|(day, rows)| json!({ "day": day, "rows": rows })).collect::<Vec<_>>()))
    }
}

/// How an answer went back to WeChat, as it is written under the answer: that it did, or why
/// not; none while it is on its way.
fn delivery(d: WeixinDelivery, l: Lang) -> Option<Value> {
    match (d, why_unsent(d, l)) {
        (WeixinDelivery::Pending, _) => None,
        (_, None) => Some(json!({ "ok": true, "text": tr!(l, "已发回微信", "Sent to WeChat") })),
        (_, Some(why)) => {
            Some(json!({ "ok": false, "text": tr!(l, "没发回微信：{why}", "Not sent to WeChat: {why}") }))
        }
    }
}

/// How a brief went to WeChat, as its page says it: sent, waiting, or why not.
pub(super) fn brief_delivery(d: WeixinDelivery, l: Lang) -> Value {
    match (d, why_unsent(d, l)) {
        (WeixinDelivery::Pending, _) => json!({ "ok": false, "text": tr!(
            l,
            "还没发到微信：微信只在你说话后的 24 小时内能发，你下次在微信里说话时先发它",
            "Not in WeChat yet: WeChat takes it only within 24 hours of your last message; it goes first when you next write there"
        ) }),
        (_, None) => json!({ "ok": true, "text": tr!(l, "已发到微信", "Sent to WeChat") }),
        (_, Some(why)) => json!({ "ok": false, "text": tr!(l, "没发到微信：{why}", "Not sent to WeChat: {why}") }),
    }
}

/// Why something did not go to WeChat; none when it went, or is still on its way.
fn why_unsent(d: WeixinDelivery, l: Lang) -> Option<String> {
    Some(match d {
        WeixinDelivery::Pending | WeixinDelivery::Sent => return None,
        WeixinDelivery::Partial => tr!(l, "只发出了前面一部分", "only its first part went"),
        WeixinDelivery::Expired => tr!(l, "已超过 24 小时", "more than 24 hours later"),
        WeixinDelivery::Lapsed => tr!(l, "微信连接失效了", "the WeChat connection lapsed"),
        WeixinDelivery::Network => tr!(l, "连不上微信", "WeChat could not be reached"),
        WeixinDelivery::Refused => tr!(l, "微信没有收下", "WeChat did not take it"),
        WeixinDelivery::Disconnected => tr!(l, "微信已断开", "WeChat was disconnected"),
        WeixinDelivery::Interrupted => tr!(l, "Janus 中途停了", "Janus stopped meanwhile"),
        WeixinDelivery::Failed => tr!(l, "助理出错了", "the assistant failed"),
    })
}

/// Why a message from WeChat got no answer; none while it waits for one.
fn unanswered_because(d: WeixinDelivery, l: Lang) -> Option<Value> {
    let why = match d {
        WeixinDelivery::Pending | WeixinDelivery::Sent | WeixinDelivery::Partial => return None,
        WeixinDelivery::Disconnected => tr!(l, "微信已断开", "WeChat was disconnected"),
        WeixinDelivery::Interrupted => {
            tr!(l, "Janus 中途停了，这条不再回答", "Janus stopped meanwhile; it is not answered")
        }
        WeixinDelivery::Failed => tr!(l, "助理出错了", "the assistant failed"),
        WeixinDelivery::Expired => tr!(l, "已超过 24 小时", "more than 24 hours later"),
        WeixinDelivery::Lapsed => tr!(l, "微信连接失效了", "the WeChat connection lapsed"),
        WeixinDelivery::Network => tr!(l, "连不上微信", "WeChat could not be reached"),
        WeixinDelivery::Refused => tr!(l, "微信没有收下", "WeChat did not take it"),
    };
    Some(json!({ "ok": false, "text": tr!(l, "没回答：{why}", "Not answered: {why}") }))
}

/// How often it looks over what came in, as the choices and the button say it.
/// What a tier is called.
fn tier_label(t: super::Tier, l: Lang) -> String {
    match t {
        super::Tier::Off => tr!(l, "不读", "Off"),
        super::Tier::Collect => tr!(l, "只收集", "Collect only"),
        super::Tier::Judge => tr!(l, "主动判断", "Judge"),
    }
}

/// The endpoint and model judging sends to: 「https://api.openai.com/v1 · gpt-5」.
/// One format the model settings offer: its name with the path it requests, what the address
/// field says, and the placeholders.
fn api_choice(k: super::ApiKind, l: Lang) -> Value {
    let (label, path, url) = (k.label(), k.path(), k.default_url());
    let detail = match k {
        super::ApiKind::Anthropic => {
            tr!(l, "请求「地址{path}」；留空用 {url}", "Requests <address>{path}; empty uses {url}")
        }
        _ => tr!(
            l,
            "请求「地址{path}」，地址一般以 /v1 结尾；留空用 {url}",
            "Requests <address>{path}; the address usually ends in /v1; empty uses {url}"
        ),
    };
    json!({
        "api": k,
        "label": tr!(l, "{label}（{path}）", "{label} ({path})"),
        "detail": detail,
        "urlHint": url,
        "modelHint": match k { super::ApiKind::Anthropic => "claude-sonnet-5-5", _ => "gpt-5" },
    })
}

fn model_line(s: &super::Settings) -> String {
    format!("{} · {}", s.endpoint(), s.model)
}

fn organize_label(minutes: u32, l: Lang) -> String {
    match minutes {
        1440 => tr!(l, "每天", "Daily"),
        60 => tr!(l, "每小时", "Hourly"),
        m if m % 60 == 0 => {
            let h = m / 60;
            tr!(l, "每 {h} 小时", "Every {h} hours")
        }
        m => tr!(l, "每 {m} 分钟", "Every {m} minutes"),
    }
}
