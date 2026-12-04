//! The assistant's tools: the only things its agent can do, each at a fixed level of autonomy that
//! this code enforces, whatever the model was told or read.
//!
//! | Tool | Level | What it does |
//! | --- | --- | --- |
//! | `search_items`, `read_item`, `memory`, `list_folder` | read | read items, its memory, a folder |
//! | `remember`, `forget` | automatic | keep, rewrite or drop a memory entry; logged, can be restored |
//! | `add_todo` | done then reported | note a todo; logged, can be taken back |
//! | `propose_folder_changes` | approved first | list changes to a folder; nothing changes until the person approves |
//! | `list_teams`, `team_status` | read | the teams the person lets it see, a run it passed on |
//! | `delegate` | done then reported, or approved first | pass the person's ask on to a team (`teams`) |
//! | `tell_team`, `answer_team`, `stop_team` | done then reported | the person's words to a run it passed on, or stop it |
//!
//! There is no tool to send, publish, delete or pay, nor to approve or accept a team's work. Each
//! kind of wake gets the tools its purpose needs (`Job::may_use`): the brief reads and notes todos,
//! organizing reads and keeps memory and proposes folder changes, an answer to the person may use
//! them all, and only it reaches the teams.
// @project-doc docs/domains/20261202-assistant.md#tools

use super::work::Job;
use super::{Source, SourceKind, changes, teams};
use crate::db::{FolderOp, Item, LogEntry, LogKind, MemoryEntry, Proposal, ProposalStatus, Todo};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::text::Clock;
use crate::util::{new_id, now_ms};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// The most items a search returns, and how much of an item's text a search shows.
const FOUND_MAX: usize = 20;
const SNIPPET: usize = 200;
/// How much of one item `read_item` returns.
const READ_MAX: usize = 8000;
/// The longest memory entry, and how many the assistant keeps.
const MEMORY_TEXT: usize = 400;
const MEMORY_MAX: usize = 200;

/// How many reading tools one wake may call. A model that keeps looking is told to stop and keep
/// what it found; writing is never held back by it.
const LOOKUPS_MAX: usize = 16;

/// What a tool is for, which decides the wakes that get it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Purpose {
    Read,
    Memory,
    Todo,
    Folder,
    /// The person's teams: only an answer to the person reaches them.
    Team,
}

/// What the tool `name` is for; none for a name that is no tool.
pub fn purpose(name: &str) -> Option<Purpose> {
    Some(match name {
        "search_items" | "read_item" | "memory" | "list_folder" => Purpose::Read,
        "remember" | "forget" => Purpose::Memory,
        "add_todo" => Purpose::Todo,
        "propose_folder_changes" => Purpose::Folder,
        "list_teams" | "team_status" | "delegate" | "tell_team" | "answer_team" | "stop_team" => Purpose::Team,
        _ => return None,
    })
}

/// The definitions of the tools `job` may use, as the sidecar hands them to the model; the
/// teams' only when the person lets it see a team (`teams`).
pub fn definitions(l: Lang, job: Job, teams: bool) -> Value {
    let all = all_definitions(l);
    let mine = all.as_array().into_iter().flatten().filter(|t| {
        purpose(t["name"].as_str().unwrap_or_default()).is_some_and(|p| job.may_use(p) && (teams || p != Purpose::Team))
    });
    Value::Array(mine.cloned().collect())
}

/// A tool's definition as the model reads it.
pub(super) fn tool(name: &str, description: String, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "parameters": { "type": "object", "properties": properties, "required": required, "additionalProperties": false },
    })
}

fn all_definitions(l: Lang) -> Value {
    let mut all = json!([
        tool(
            "search_items",
            tr!(
                l,
                "在信息源收集的条目里找：words 里的每个词都要出现（不分大小写），按时间从新到旧；不给 words 就列最新的。sinceDays 只看最近几天。",
                "Search the items the sources collected: every word in `words` must appear (any case), newest first; without words, the newest. `sinceDays` keeps the last days only."
            ),
            json!({
                "words": { "type": "string", "description": tr!(l, "空格分开的词", "Words separated by spaces") },
                "sinceDays": { "type": "integer", "minimum": 1 },
            }),
            &[],
        ),
        tool(
            "read_item",
            tr!(l, "读一个条目的全文。", "Read one item in full."),
            json!({ "id": { "type": "string" } }),
            &["id"],
        ),
        tool(
            "memory",
            tr!(l, "列出你记下的关于用户的全部条目。", "List everything you keep about the person."),
            json!({}),
            &[],
        ),
        tool(
            "remember",
            tr!(
                l,
                "记下或改写一条关于用户的长期信息（身份、工作、偏好、关系、习惯）。改写已有的条目时给 id。只记有依据的，basis 写依据的条目 id。",
                "Keep or rewrite a lasting fact about the person (who they are, work, preferences, people, habits). Give `id` to rewrite an entry. Keep only what items support; `basis` lists those item ids."
            ),
            json!({
                "id": { "type": "string" },
                "topic": { "type": "string", "description": tr!(l, "几个字的主题，例如 工作、偏好、家人", "A topic in a word or two, e.g. work, preferences, family") },
                "text": { "type": "string" },
                "basis": { "type": "array", "items": { "type": "string" } },
            }),
            &["topic", "text"],
        ),
        tool(
            "forget",
            tr!(l, "删掉一条不再成立或记错了的记忆。", "Drop a memory entry that no longer holds or was wrong."),
            json!({ "id": { "type": "string" } }),
            &["id"],
        ),
        tool(
            "add_todo",
            tr!(
                l,
                "给用户记一条待办（例如对别人许下的承诺、要回复的消息）。due 可选，写成 YYYY-MM-DD 或 YYYY-MM-DD HH:MM。",
                "Note a todo for the person (a promise they made, a message to answer). `due` is optional: YYYY-MM-DD or YYYY-MM-DD HH:MM."
            ),
            json!({ "text": { "type": "string" }, "due": { "type": "string" } }),
            &["text"],
        ),
        tool(
            "list_folder",
            tr!(
                l,
                "列出一个文件夹信息源里某个子文件夹的内容（文件夹名后面带 /）。path 相对于这个信息源的文件夹，不给就是最上层。",
                "List a folder inside a folder source (folders end in /). `path` is relative to the source's folder; none lists its top."
            ),
            json!({ "source": { "type": "string" }, "path": { "type": "string" } }),
            &["source"],
        ),
        tool(
            "propose_folder_changes",
            tr!(
                l,
                "提出整理一个文件夹信息源的改动方案：新建文件夹（mkdir）或移动、改名文件（move）。路径相对于信息源的文件夹。方案交给用户逐项审批，批准前什么都不会改；不能删除或覆盖文件。只在用户允许整理的文件夹上能用。",
                "Propose changes to a folder source: new folders (`mkdir`) or moving and renaming files (`move`). Paths are relative to the source's folder. The person approves them one by one; nothing changes before. Nothing can be deleted or overwritten. Only folders the person lets you organize."
            ),
            json!({
                "source": { "type": "string" },
                "title": { "type": "string", "description": tr!(l, "一句话说明要做什么", "What it does, in one line") },
                "why": { "type": "string", "description": tr!(l, "为什么要这样改，依据是什么", "Why, and what it rests on") },
                "changes": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "op": { "type": "string", "enum": ["mkdir", "move"] },
                            "path": { "type": "string" },
                            "from": { "type": "string" },
                            "to": { "type": "string" },
                        },
                        "required": ["op"],
                    },
                },
            }),
            &["source", "title", "why", "changes"],
        ),
    ]);
    if let Some(all) = all.as_array_mut() {
        all.extend(teams::definitions(l));
    }
    all
}

/// When an item happened, for the agent: the date and time in Janus's time zone.
fn when(ms: i64, c: &Clock) -> String {
    c.format(ms, "%Y-%m-%d %H:%M")
}

fn item_line(it: &Item, sources: &[Source], c: &Clock) -> String {
    let source = sources.iter().find(|s| s.id == it.source).map(|s| s.name.as_str()).unwrap_or("?");
    let snippet = crate::text::one_line(&it.body, SNIPPET);
    format!("[{}] {} · {} · {}\n  {}", it.id, when(it.at, c), source, it.title, snippet)
}

/// Log what a tool did, with the message of the wake that did it (`by`).
pub(super) fn log(app: &App, kind: LogKind, data: Value) -> Result<()> {
    let by = app.assistant.wake.lock().unwrap().clone();
    log_by(app, kind, data, by)
}

/// Log what was done, shown under message `by` (none: under no message).
pub(super) fn log_by(app: &App, kind: LogKind, mut data: Value, by: Option<String>) -> Result<()> {
    data["by"] = json!(by);
    app.db.add_log(&LogEntry { id: new_id("l"), kind, data, at: now_ms(), undone_at: None })
}

/// Text that looks like a credential, which the assistant never keeps in its memory.
fn looks_secret(text: &str) -> bool {
    const MARKS: &[&str] = &["-----BEGIN", "sk-ant-", "ghp_", "github_pat_", "xoxb-", "xoxp-", "AKIA", "AIza"];
    MARKS.iter().any(|m| text.contains(m))
        || text
            .split(|c: char| c.is_whitespace() || "=:'\"`,;".contains(c))
            .any(|w| w.starts_with("sk-") && w.len() > 30)
}

/// A due date as the agent writes it, in Janus's time zone.
fn due_ms(raw: &str, zone: &jiff::tz::TimeZone) -> Result<i64> {
    let raw = raw.trim();
    let text = if raw.len() == 10 { format!("{raw} 09:00") } else { raw.to_string() };
    let dt =
        jiff::civil::DateTime::strptime("%Y-%m-%d %H:%M", &text).with_context(|| format!("看不懂日期「{raw}」"))?;
    Ok(dt.to_zoned(zone.clone())?.timestamp().as_millisecond())
}

impl App {
    /// Call the tool `name` for a wake doing `job`, which has called `lookups` reading tools so far:
    /// what it says, and whether that is an error. A tool the job may not use is refused whatever
    /// the model was told.
    pub(crate) async fn assistant_tool(
        self: &Arc<Self>,
        job: Job,
        lookups: &mut usize,
        name: &str,
        args: &Value,
        l: Lang,
    ) -> (String, bool) {
        let p = purpose(name);
        if p.is_some_and(|p| !job.may_use(p)) {
            return (tr!(l, "这次唤醒不能用 {name}。", "This wake cannot use {name}."), true);
        }
        if p == Some(Purpose::Read) {
            *lookups += 1;
            if *lookups > LOOKUPS_MAX {
                let text = tr!(
                    l,
                    "这一轮已经查了 {LOOKUPS_MAX} 次，不要再查了：要记的现在用工具记下，然后回答。",
                    "You have looked {LOOKUPS_MAX} times this round; look no more: keep what you need with the tools now, then answer."
                );
                return (text, true);
            }
        }
        let withdrawn = || {
            let text = tr!(
                l,
                "助理的同意已经撤回，不再做这件事。",
                "The personal agent's consent was withdrawn; this is not done."
            );
            (text, true)
        };
        let ready = || self.assistant_settings().is_ok_and(|s| self.assistant_ready(&s));
        let done = if p == Some(Purpose::Team) {
            // What it does to a team is the team's, not the assistant's data a withdrawal clears:
            // checked as it begins, not held through (it waits on the run).
            if !ready() {
                return withdrawn();
            }
            self.assistant_team_tool(name, args, l).await
        } else {
            let _acting = self.assistant.acting.lock().unwrap();
            if !ready() {
                return withdrawn();
            }
            self.assistant_tool_inner(name, args, l)
        };
        match done {
            Ok(text) => (text, false),
            Err(e) => (format!("{e:#}"), true),
        }
    }

    /// The wake read words from outside (`sources` of these items are notifications or folders):
    /// a goal it writes from now on waits for the person's go (`teams`).
    fn note_outside_words<'a>(&self, sources: &[Source], items: impl IntoIterator<Item = &'a Item>) {
        let outside = |id: &str| {
            sources.iter().any(|s| s.id == id && matches!(s.kind, SourceKind::Notifications | SourceKind::Folder))
        };
        if items.into_iter().any(|it| outside(&it.source)) {
            self.assistant.outside.store(true, Ordering::SeqCst);
        }
    }

    fn assistant_tool_inner(&self, name: &str, args: &Value, l: Lang) -> Result<String> {
        let s = |k: &str| args[k].as_str().map(str::trim).unwrap_or_default().to_string();
        match name {
            "search_items" => {
                let words: Vec<String> = s("words").split_whitespace().map(str::to_string).collect();
                let since = args["sinceDays"].as_i64().map(|d| now_ms() - d * 24 * 3600 * 1000);
                let found = self.db.find_items(&words, since, FOUND_MAX)?;
                if found.is_empty() {
                    return Ok(tr!(l, "没有找到。", "Nothing found."));
                }
                let sources = self.db.list::<Source>()?;
                self.note_outside_words(&sources, &found);
                let c = self.clock();
                Ok(found.iter().map(|it| item_line(it, &sources, &c)).collect::<Vec<_>>().join("\n"))
            }
            "read_item" => {
                let it = self.db.item(&s("id"))?.context("没有这个条目")?;
                self.note_outside_words(&self.db.list::<Source>()?, [&it]);
                Ok(format!(
                    "{} · {}\n\n{}",
                    when(it.at, &self.clock()),
                    it.title,
                    crate::text::clip(&it.body, READ_MAX)
                ))
            }
            "memory" => {
                let all = self.db.assistant_memory()?;
                if all.is_empty() {
                    return Ok(tr!(l, "还没有记下任何东西。", "Nothing kept yet."));
                }
                Ok(all.iter().map(|m| format!("[{}] {}：{}", m.id, m.topic, m.text)).collect::<Vec<_>>().join("\n"))
            }
            "remember" => {
                let (topic, text) = (s("topic"), s("text"));
                if topic.is_empty() || text.is_empty() {
                    bail!("topic 和 text 都要写");
                }
                if text.chars().count() > MEMORY_TEXT {
                    bail!("一条记忆最多 {MEMORY_TEXT} 个字，拆开或写短一点");
                }
                if looks_secret(&text) {
                    bail!("记忆里不能放密钥或令牌");
                }
                let basis: Vec<String> = args["basis"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect();
                let id = s("id");
                let before = if id.is_empty() {
                    None
                } else {
                    Some(self.db.assistant_memory_entry(&id)?.context("没有这条记忆")?)
                };
                if before.is_none() && self.db.assistant_memory()?.len() >= MEMORY_MAX {
                    bail!("记忆已经有 {MEMORY_MAX} 条了：先合并或删掉过时的");
                }
                let now = now_ms();
                let entry = MemoryEntry {
                    id: before.as_ref().map(|b| b.id.clone()).unwrap_or_else(|| new_id("m")),
                    topic,
                    text,
                    basis,
                    created_at: before.as_ref().map(|b| b.created_at).unwrap_or(now),
                    updated_at: now,
                };
                self.db.put_assistant_memory(&entry)?;
                log(
                    self,
                    LogKind::Memory,
                    json!({ "before": before.as_ref().map(memory_json), "after": memory_json(&entry) }),
                )?;
                Ok(tr!(l, "已记下（{}）。", "Kept ({}).", entry.id))
            }
            "forget" => {
                let before = self.db.assistant_memory_entry(&s("id"))?.context("没有这条记忆")?;
                self.db.drop_assistant_memory(&before.id)?;
                log(self, LogKind::Memory, json!({ "before": memory_json(&before), "after": null }))?;
                Ok(tr!(l, "已删掉。", "Dropped."))
            }
            "add_todo" => {
                let text = s("text");
                if text.is_empty() {
                    bail!("text 要写");
                }
                let due = match s("due").as_str() {
                    "" => None,
                    raw => Some(due_ms(raw, &self.time_zone())?),
                };
                let todo = Todo {
                    id: new_id("t"),
                    text: crate::text::clip(&text, 300),
                    due,
                    done_at: None,
                    created_at: now_ms(),
                };
                self.db.put_todo(&todo)?;
                log(self, LogKind::Todo, json!({ "todo": todo.id, "text": todo.text }))?;
                Ok(tr!(l, "已记进待办，用户能看到也能撤回。", "Noted; the person sees it and can take it back."))
            }
            "list_folder" => {
                let source = self.folder_source(&s("source"))?;
                let names = changes::list(Path::new(&source.path), &s("path"), 300)?;
                // A file's name is words from outside too.
                self.assistant.outside.store(true, Ordering::SeqCst);
                Ok(if names.is_empty() { tr!(l, "（空）", "(empty)") } else { names.join("\n") })
            }
            "propose_folder_changes" => {
                let source = self.folder_source(&s("source"))?;
                if !source.organize {
                    bail!("用户没有允许整理这个文件夹，不能提改动");
                }
                let ops: Vec<FolderOp> = args["changes"]
                    .as_array()
                    .context("changes 要是一个数组")?
                    .iter()
                    .map(|c| {
                        let f = |k: &str| c[k].as_str().unwrap_or_default().to_string();
                        match c["op"].as_str() {
                            Some("mkdir") => Ok(FolderOp::Mkdir { path: f("path") }),
                            Some("move") => Ok(FolderOp::Move { from: f("from"), to: f("to") }),
                            _ => bail!("op 只能是 mkdir 或 move"),
                        }
                    })
                    .collect::<Result<_>>()?;
                changes::check(Path::new(&source.path), &ops)?;
                let (title, why) = (s("title"), s("why"));
                if title.is_empty() || why.is_empty() {
                    bail!("title 和 why 都要写");
                }
                let p = Proposal {
                    id: new_id("p"),
                    source: source.id.clone(),
                    title: crate::text::clip(&title, 120),
                    why: crate::text::clip(&why, 600),
                    ops,
                    status: ProposalStatus::Open,
                    created_at: now_ms(),
                    decided_at: None,
                };
                self.db.put_proposal(&p)?;
                log(self, LogKind::Proposed, json!({ "proposal": p.id, "title": p.title, "count": p.ops.len() }))?;
                Ok(tr!(
                    l,
                    "方案已交给用户审批。用户批准前文件夹里什么都不会改，可能只批准其中几项，也可能不批准。",
                    "The proposal is with the person. Nothing in the folder changes before they approve; they may approve some of it, or none."
                ))
            }
            other => bail!("没有这个工具：{other}"),
        }
    }

    /// A folder source by id.
    fn folder_source(&self, id: &str) -> Result<Source> {
        let source = self.db.get::<Source>(id)?.context("没有这个信息源")?;
        if source.kind != SourceKind::Folder || !source.enabled {
            bail!("这不是一个开着的文件夹信息源");
        }
        Ok(source)
    }
}

pub(crate) fn memory_json(m: &MemoryEntry) -> Value {
    json!({ "id": m.id, "topic": m.topic, "text": m.text, "basis": m.basis, "createdAt": m.created_at })
}
