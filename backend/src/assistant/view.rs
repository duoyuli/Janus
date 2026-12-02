//! What the app shows of the assistant, written here in the person's language: where setting it up
//! stands, today (the brief, proposals waiting for approval with each change spelled out, todos,
//! what it did), the conversation, the sources, its memory with recent changes, the log, and the
//! levels of autonomy. The app only lays it out.
// @project-doc docs/interfaces/20261031-http_api.md#assistant

use super::sidecar::Install;
use super::work::Job;
use super::{Source, SourceKind};
use crate::db::{FolderOp, LogEntry, LogKind};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::util::now_ms;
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
                (false, true, _) => tr!(l, "记下：{}", "Kept: {}", s(&after["text"])),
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
    }
}

fn source_line(s: &Source, count: i64, collected: Option<&super::sources::Collected>, l: Lang, now: i64) -> String {
    if !s.enabled {
        return tr!(l, "已暂停", "Paused");
    }
    if let Some(e) = collected.and_then(|c| c.error.as_ref()) {
        return e.clone();
    }
    if s.kind == SourceKind::Notifications && s.apps.is_empty() {
        return tr!(l, "还没选读哪些应用的通知", "No apps picked yet");
    }
    if s.kind == SourceKind::Sessions && s.records.is_empty() {
        return tr!(l, "还没有会话目录，加一个", "No session folders yet; add one");
    }
    match collected {
        Some(c) => tr!(l, "{count} 条 · {}收集", "{count} items · collected {}", crate::text::date_time(c.at, now, l)),
        None => tr!(l, "{count} 条", "{count} items"),
    }
}

/// The levels of autonomy, each action at its level; the folder one cannot change.
fn levels(l: Lang) -> Value {
    let row = |action: String, level: &str, text: String, locked: bool| json!({ "action": action, "level": level, "text": text, "locked": locked });
    json!([
        row(
            tr!(l, "读条目、回答你的问题", "Read items, answer your questions"),
            "L0",
            tr!(l, "只读", "Read only"),
            true
        ),
        row(tr!(l, "每日简报、提醒承诺", "Daily brief, promises due"), "L1", tr!(l, "告诉你", "Tells you"), true),
        row(
            tr!(l, "改你配置的文件夹", "Change a folder you configured"),
            "L2",
            tr!(l, "先审批，逐项列出会改什么", "Approved first, each change listed"),
            true
        ),
        row(
            tr!(l, "记待办", "Note todos"),
            "L3",
            tr!(l, "先做后报，可撤销", "Done then reported, can be undone"),
            true
        ),
        row(
            tr!(l, "维护「关于我」", "Keep \"About me\""),
            "L4",
            tr!(l, "自动，可还原", "Automatic, can be restored"),
            true
        ),
        row(
            tr!(l, "发消息、发邮件、删除、付款", "Send, email, delete, pay"),
            "—",
            tr!(l, "没有这个能力", "Not possible"),
            true
        ),
    ])
}

impl App {
    /// Everything the app's assistant page shows.
    pub fn assistant_view(&self, l: Lang) -> Result<Value> {
        let now = now_ms();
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
            (_, Some(Job::Reply)) => Some(tr!(l, "正在想…", "Thinking…")),
            (_, Some(Job::Test)) => Some(tr!(l, "正在试连模型…", "Trying the model…")),
            _ => None,
        };
        let failure = match &install {
            Install::Failed(e) => Some(e.clone()),
            _ => self.assistant.failure.lock().unwrap().clone(),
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
                    "at": crate::text::date_time(p.created_at, now, l),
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
                    "due": t.due.map(|d| crate::text::date_time(d, now, l)),
                    "overdue": t.done_at.is_none() && t.due.is_some_and(|d| d < now),
                })
            })
            .collect();
        let log: Vec<Value> = self
            .db
            .log(LOG_MAX)?
            .iter()
            .map(|e| {
                let (line, can_undo) = log_line(e, l);
                json!({
                    "id": e.id,
                    "kind": e.kind,
                    "line": line,
                    "at": crate::text::date_time(e.at, now, l),
                    "today": now - e.at < DAY_MS,
                    "canUndo": can_undo && e.undone_at.is_none(),
                    "undone": e.undone_at.is_some(),
                })
            })
            .collect();
        let brief = self
            .db
            .latest_brief()?
            .map(|b| json!({ "id": b.id, "text": b.text, "at": crate::text::date_time(b.at, now, l) }));
        let messages: Vec<Value> = self
            .db
            .messages(now - MESSAGES_DAYS * DAY_MS)?
            .iter()
            .map(|m| json!({ "id": m.id, "kind": m.kind, "text": m.text, "at": crate::text::date_time(m.at, now, l) }))
            .collect();
        let counts = self.db.item_counts()?;
        let collected = self.assistant.collected.lock().unwrap().clone();
        let sources: Vec<Value> = sources
            .iter()
            .map(|s| {
                let count = counts.get(&s.id).copied().unwrap_or(0);
                json!({
                    "id": s.id,
                    "kind": s.kind,
                    "name": s.name,
                    "enabled": s.enabled,
                    "path": s.path,
                    "records": s.records,
                    "apps": s.apps,
                    "organize": s.organize,
                    "count": count,
                    "line": source_line(s, count, collected.get(&s.id), l, now),
                    "error": collected.get(&s.id).and_then(|c| c.error.clone()),
                })
            })
            .collect();
        let memory: Vec<Value> = self
            .db
            .assistant_memory()?
            .iter()
            .map(|m| {
                json!({
                    "id": m.id,
                    "topic": m.topic,
                    "text": m.text,
                    "basis": m.basis.len(),
                    "updated": crate::text::date_time(m.updated_at, now, l),
                })
            })
            .collect();
        let memory_log: Vec<&Value> = log.iter().filter(|e| e["kind"] == LogKind::Memory.as_str()).take(20).collect();
        Ok(json!({
            "setup": {
                "step": step,
                "api": s.api,
                "baseUrl": s.base_url,
                "model": s.model,
                "keySet": key_set,
                "consented": s.consented_at.map(|t| crate::text::date_time(t, now, l)),
                "briefAt": s.brief_at,
            },
            "working": working,
            "failure": failure,
            "today": {
                "brief": brief,
                "proposals": proposals,
                "todos": todos,
                "done": log.iter().filter(|e| e["today"] == true && e["kind"] != LogKind::Collected.as_str() && e["kind"] != LogKind::Proposed.as_str()).collect::<Vec<_>>(),
            },
            "messages": messages,
            "sources": sources,
            "memory": memory,
            "memoryLog": memory_log,
            "log": log,
            "levels": levels(l),
            "talkable": step.is_none() || step == Some("sources"),
        }))
    }
}
