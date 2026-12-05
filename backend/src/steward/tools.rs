//! The steward's tools: the only things its agent can do, each at a fixed level of autonomy that
//! this code enforces, whatever the model was told or read.
//!
//! | Tool | Level | What it does |
//! | --- | --- | --- |
//! | `search_items`, `read_item`, `list_folder` | read | read items, a folder |
//! | `wiki_pages`, `read_page`, `wiki_search` | read | read the wiki, but its private pages |
//! | `edit_page` | automatic, or approved first | change a page (`wiki::edit`): one commit, logged, can be undone; what the person wrote becomes a suggestion they decide on |
//! | `skip_page` | logged | note a page it chose not to make, and why, in the wiki's `log.md` |
//! | `add_follow_up` | done then reported | note a follow-up; logged, can be taken back |
//! | `propose_folder_changes` | approved first | list changes to a folder; nothing changes until the person approves |
//! | `list_teams`, `team_status` | read | the teams the person lets it see, a run it passed on |
//! | `delegate` | done then reported, or approved first | pass the person's ask on to a team (`teams`) |
//! | `tell_team`, `answer_team`, `stop_team` | done then reported | the person's words to a run it passed on, or stop it |
//!
//! There is no tool to send, publish, delete or pay, nor to approve or accept a team's work. Each
//! kind of wake gets the tools its purpose needs (`Job::may_use`): the brief reads and notes
//! follow-ups, organizing reads, keeps the wiki and proposes folder changes, an answer to the
//! person may use them all, and only it reaches the teams.
// @project-doc docs/domains/20261202-steward.md#tools

use super::work::Job;
use super::{Source, SourceKind, changes, teams};
use crate::db::{FolderOp, Item, LogEntry, LogKind, Proposal, ProposalStatus};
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
/// How many reading tools one wake may call. A model that keeps looking is told to stop and keep
/// what it found; writing is never held back by it.
const LOOKUPS_MAX: usize = 16;

/// What a tool is for, which decides the wakes that get it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Purpose {
    Read,
    Wiki,
    FollowUp,
    Folder,
    /// The person's teams: only an answer to the person reaches them.
    Team,
}

/// What the tool `name` is for; none for a name that is no tool.
pub fn purpose(name: &str) -> Option<Purpose> {
    Some(match name {
        "search_items" | "read_item" | "list_folder" | "wiki_pages" | "read_page" | "wiki_search" => Purpose::Read,
        "edit_page" | "skip_page" => Purpose::Wiki,
        "add_follow_up" => Purpose::FollowUp,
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
    let refs = json!({ "type": "array", "items": { "type": "object", "properties": {
        "item": { "type": "string" }, "quote": { "type": "string" },
    }, "required": ["item", "quote"] } });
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
            "wiki_pages",
            tr!(
                l,
                "列出 Wiki 的页：名字、种类、别名、摘要开头、几条。Wiki 是你对用户的了解：用户自己一页，项目、人、组织、主题各一页，每天一页日记。",
                "List the wiki's pages: name, kind, other names, the start of the summary, how many items. The wiki is what you know of the person: a page for them, one for each project, person, organization and topic, and a journal page a day."
            ),
            json!({}),
            &[],
        ),
        tool(
            "read_page",
            tr!(
                l,
                "读 Wiki 的一页：原文（条目末尾的 ^i3 是条目 id，[^e…] 是出处），以及哪些条目是用户自己写的。",
                "Read a page of the wiki: its text (^i3 at an item's end is its id, [^e…] its sources), and which items the person wrote."
            ),
            json!({ "page": { "type": "string" } }),
            &["page"],
        ),
        tool(
            "wiki_search",
            tr!(
                l,
                "在 Wiki 里找人、项目和事：按 words 里的词（空格分开）命中多少排序。",
                "Search the wiki for people, projects and things: ranked by how many of `words` (space separated) match."
            ),
            json!({ "words": { "type": "string" } }),
            &["words"],
        ),
        tool(
            "edit_page",
            tr!(
                l,
                "改 Wiki 的一页（page 写页名），没有就新建：新建要写 kind（project、person、org、topic、journal；用户自己那一页是 me），页会放进这一类的文件夹。summary 改写摘要；add 新增条目，section 只能用这一类页的小节（read_page 会列出）；update 按 id 改写；retract 按 id 撤回并写 why；merge 把同一小节的几条合成一条（来源合在一起）；move 把你写的一条挪到对的小节，写 to 就挪到另一页（出处跟着走）；into 把这一页并进另一页（只在巡检时，这一页全是你写的、条目已经挪空，它的名字成为那一页的别名）。提到别的页用 [[页名]]，那一页要已经有。每条新内容的 refs 写这次读到的条目 id 和从它原文逐字摘的一句；用户在对话里亲口说的不写 refs，算用户写的；一次调用里两种不要混着写。用户自己写的内容你改不了，要改就写 why，会作为建议交给用户；用户不要过的建议别再提。",
                "Change a page of the wiki (`page` is its name), or make it: a new page needs `kind` (project, person, org, topic, journal; the person's own page is me) and goes in that kind's folder. `summary` rewrites the summary; `add` adds items, `section` being one of the kind's sections (read_page lists them); `update` rewrites by id; `retract` takes out by id with `why`; `merge` makes items of one section one (their sources together); `move` puts an item of yours in the right section, or with `to` on another page (its sources go with it); `into` folds this page into another (only inspecting, a page wholly yours with its items moved out; its names become the other's). Mention another page as [[name]]; it must exist. Each new line's `refs` names an item read in this wake and a sentence copied word for word from it; what the person told you in the conversation has no refs and counts as theirs; do not mix the two in one call. What the person wrote is not yours to change: give `why` and it goes to them as a suggestion; do not suggest again what they turned down."
            ),
            json!({
                "page": { "type": "string" },
                "kind": { "type": "string", "enum": ["me", "project", "person", "org", "topic", "journal"] },
                "aliases": { "type": "array", "items": { "type": "string" }, "description": tr!(l, "新页的别名", "A new page's other names") },
                "summary": { "type": "string" },
                "why": { "type": "string", "description": tr!(l, "改用户写的摘要时写理由", "Why, when the summary is the person's") },
                "add": { "type": "array", "items": { "type": "object", "properties": {
                    "section": { "type": "string" }, "text": { "type": "string" }, "refs": refs.clone(),
                }, "required": ["section", "text"] } },
                "update": { "type": "array", "items": { "type": "object", "properties": {
                    "id": { "type": "string" }, "text": { "type": "string" }, "refs": refs.clone(), "why": { "type": "string" },
                }, "required": ["id", "text"] } },
                "retract": { "type": "array", "items": { "type": "object", "properties": {
                    "id": { "type": "string" }, "why": { "type": "string" },
                }, "required": ["id", "why"] } },
                "merge": { "type": "array", "items": { "type": "object", "properties": {
                    "ids": { "type": "array", "items": { "type": "string" } }, "text": { "type": "string" },
                }, "required": ["ids", "text"] } },
                "move": { "type": "array", "items": { "type": "object", "properties": {
                    "id": { "type": "string" }, "section": { "type": "string" },
                    "to": { "type": "string", "description": tr!(l, "挪到另一页时写那一页", "Another page to move it to") },
                }, "required": ["id", "section"] } },
                "into": { "type": "string", "description": tr!(l, "巡检时把这一页并进的那一页", "Inspecting: the page to fold this one into") },
            }),
            &["page"],
        ),
        tool(
            "skip_page",
            tr!(
                l,
                "记下你决定不建的页和原因（例如只出现过一次、和用户没有往来），写进这次整理的记录。",
                "Note a page you chose not to make and why (it came up once, the person has no dealings with it): it goes in this look's log."
            ),
            json!({ "page": { "type": "string" }, "why": { "type": "string" } }),
            &["page", "why"],
        ),
        tool(
            "add_follow_up",
            tr!(
                l,
                "给用户记一条跟进（对别人许下的承诺、别人在等他的、有截止时间的）。due 可选，写成 YYYY-MM-DD 或 YYYY-MM-DD HH:MM；team 可选，是哪个团队的事就写团队名，用户能一键派给它；page 可选，相关的 Wiki 页。",
                "Note a follow-up for the person (a promise they made, someone waiting on them, a deadline). `due` is optional: YYYY-MM-DD or YYYY-MM-DD HH:MM; `team`, optional, names the team it is for, which the person can pass it to in one step; `page`, optional, the wiki page it concerns."
            ),
            json!({ "text": { "type": "string" }, "due": { "type": "string" }, "team": { "type": "string" }, "page": { "type": "string" } }),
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

/// How many new items a brief's or a look's prompt lists; the rest it finds with `search_items`.
const NEW_MAX: usize = 60;

/// The items that came in or changed since `since`, for a brief's or a look's prompt: they are
/// what is new, whenever they happened. Empty when there are none.
pub(super) fn new_items(app: &App, since: i64, l: Lang) -> Result<String> {
    let (items, n) = app.db.items_seen_since(since, NEW_MAX)?;
    if items.is_empty() {
        return Ok(String::new());
    }
    let sources = app.db.list::<Source>()?;
    let c = app.clock();
    let lines: Vec<String> = items.iter().map(|it| item_line(it, &sources, &c)).collect();
    let more = match n > items.len() {
        true => tr!(
            l,
            "，下面是最新的 {}，其余用 search_items 找",
            "; the latest {} below, the rest with search_items",
            items.len()
        ),
        false => String::new(),
    };
    Ok(tr!(
        l,
        "\n\n这段时间收进或改过的条目共 {n} 条{more}（时间是事情发生的时间，用 read_item 读全文）：\n{}",
        "\n\nItems that came in or changed meanwhile: {n}{more} (the time is when it happened; read one in full with read_item):\n{}",
        lines.join("\n")
    ))
}

/// Log what a tool did, with the message of the wake that did it (`by`).
pub(super) fn log(app: &App, kind: LogKind, data: Value) -> Result<()> {
    let by = app.steward.wake.lock().unwrap().clone();
    log_by(app, kind, data, by)
}

/// Log what was done, shown under message `by` (none: under no message).
pub(super) fn log_by(app: &App, kind: LogKind, mut data: Value, by: Option<String>) -> Result<()> {
    data["by"] = json!(by);
    app.db.add_log(&LogEntry { id: new_id("l"), kind, data, at: now_ms(), undone_at: None })
}

/// Text that looks like a credential, which the steward never writes in the wiki.
pub(super) fn looks_secret(text: &str) -> bool {
    const MARKS: &[&str] = &["-----BEGIN", "sk-ant-", "ghp_", "github_pat_", "xoxb-", "xoxp-", "AKIA", "AIza"];
    MARKS.iter().any(|m| text.contains(m))
        || text
            .split(|c: char| c.is_whitespace() || "=:'\"`,;".contains(c))
            .any(|w| w.starts_with("sk-") && w.len() > 30)
}

/// A due date as the agent writes it, in Janus's time zone.
pub(super) fn due_ms(raw: &str, zone: &jiff::tz::TimeZone) -> Result<i64> {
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
    pub(crate) async fn steward_tool(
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
            let text =
                tr!(l, "管家的同意已经撤回，不再做这件事。", "The steward's consent was withdrawn; this is not done.");
            (text, true)
        };
        let ready = || self.steward_settings().is_ok_and(|s| self.steward_ready(&s));
        let done = if p == Some(Purpose::Team) {
            // What it does to a team is the team's, not the steward's data a withdrawal clears:
            // checked as it begins, not held through (it waits on the run).
            if !ready() {
                return withdrawn();
            }
            self.steward_team_tool(name, args, l).await
        } else {
            let _acting = self.steward.acting.lock().unwrap();
            if !ready() {
                return withdrawn();
            }
            self.steward_tool_inner(job, name, args, l)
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
            self.steward.outside.store(true, Ordering::SeqCst);
        }
    }

    /// The wake read these items: it may cite them in the wiki.
    fn note_read<'a>(&self, items: impl IntoIterator<Item = &'a Item>) {
        self.steward.read_items.lock().unwrap().extend(items.into_iter().map(|it| it.id.clone()));
    }

    fn steward_tool_inner(&self, job: Job, name: &str, args: &Value, l: Lang) -> Result<String> {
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
                self.note_read(&found);
                let c = self.clock();
                Ok(found.iter().map(|it| item_line(it, &sources, &c)).collect::<Vec<_>>().join("\n"))
            }
            "read_item" => {
                let it = self.db.item(&s("id"))?.context("没有这个条目")?;
                self.note_outside_words(&self.db.list::<Source>()?, [&it]);
                self.note_read([&it]);
                Ok(format!(
                    "{} · {}\n\n{}",
                    when(it.at, &self.clock()),
                    it.title,
                    crate::text::clip(&it.body, READ_MAX)
                ))
            }
            "wiki_pages" => Ok(self.wiki_pages_text(l)),
            "read_page" => self.read_page_text(&s("page"), l),
            "wiki_search" => Ok(self.wiki_search_text(&s("words"), l)),
            "edit_page" => self.edit_page(args, job, l),
            "skip_page" => self.skip_page(args, l),
            "add_follow_up" => self.add_follow_up(args, l),
            "list_folder" => {
                let source = self.folder_source(&s("source"))?;
                let names = changes::list(Path::new(&source.path), &s("path"), 300)?;
                // A file's name is words from outside too.
                self.steward.outside.store(true, Ordering::SeqCst);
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
                if self.db.open_proposals()?.iter().any(|p| p.source == source.id && p.ops == ops) {
                    bail!("同样的方案已经在等用户审批了，不用再提");
                }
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
