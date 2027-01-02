//! The steward's tools: the only things its agent can do, each at a fixed level of autonomy that
//! this code enforces, whatever the model was told or read.
//!
//! | Group | Tool | Level | What it does |
//! | --- | --- | --- | --- |
//! | items | `search_items`, `read_item` | read | read items; in the conversation, the files the person sent from a chat app too |
//! | conversation | `search_conversation` | read | what was said earlier in this conversation, word for word (`earlier`); the sessions kept of the person's agents (`sessions::lookup`) |
//! | accounts | `source_tools`, `use_source_tool` | read | the read-only tools of the accounts the person connected (`connectors::lookup`) |
//! | wiki | `wiki_pages`, `read_page`, `wiki_search` | read | read the wiki, but its private pages |
//! | wiki | `edit_page` | automatic, or approved first | change a page (`wiki::edit`): one commit, logged, can be undone; what the person wrote becomes a suggestion they decide on |
//! | wiki | `skip_page` | logged | a look notes pages it chose not to make, and why, in the wiki's `log.md`: a line a reason |
//! | wiki | `resolve_conflicts` | automatic | pick, for each place the wiki and the person's repository both changed, this Mac's lines, the repository's or both (`wiki::merge`); no words of its own |
//! | follow-ups | `add_follow_up` | done then reported | note a follow-up; logged, can be taken back |
//! | follow-ups | `update_follow_up`, `close_follow_up` | done then reported | change or close an open follow-up as what came in says; logged, can be undone |
//! | handoffs | `status` | read | what is at work and waits on the person across every project and chat, which projects there are, one of them at a glance, or where one run or chat stands; in the conversation, what was said in it too (`projects::status`) |
//! | routines | `propose_routine` | approved first | propose what the person asks from now on, or a change of it; it holds once they agree, never by the model (`routines`) |
//! | routines | `set_routine` | done then reported | pause, resume or delete a routine, or do it once now, as the person said this turn; all but the last can be undone |
//! | routines | `write_draft`, `nothing_to_draft` | read | a routine's wake hands in its draft, which goes into the conversation and nowhere else, or says there was nothing to write |
//! | handoffs | `dispatch` | approved first, or done then reported | draft the person's ask for a project's 项目主控, for the Agent or the team they named, or for an Agent in no project, which goes once they say so; at once in a project they let it (`projects`) |
//! | handoffs | `send`, `stop` | done then reported | on a project's run or a chat it started, as the person said this turn: pass their words on, or their reply to a question or an approval, have a failed one go on, wake a Loop now; or stop it |
//! | folders | `list_folder` | read | a folder the person lets it tidy (`tidy`) |
//! | folders | `propose_tidy` | approved first | a plan to tidy that folder; nothing changes until the person runs it from the app |
//! | collecting | `keep_item`, `skip_item` | logged | a collection keeps what it read in a connected account as an item, or leaves it and says why (`collect`) |
//! | library | `find_tools`, `find_skills`, `read_skill` | read | find the tools of the library's MCP servers; list, search and read its skills (`library`) |
//! | library | `call_tool`, `run_code` | done then reported | run a tool of the library's MCP servers, or a script calling them, as soon as called; logged, cannot be undone |
//! | shell | `shell` | done then reported | run a command as the person, in their login shell and home folder, as soon as called; logged without its output, cannot be undone (`shell`) |
//! | chat apps | `send_file` | done then reported | while it answers what the person wrote in a chat app: send them a file there, after the answer; logged, cannot be undone (`send_file`) |
//!
//! Only the library's and the shell's tools, and `send_file` to the person alone, can send; only the first two can publish, delete for good or pay: what the
//! library's MCP tools do is up to the servers the person added, and the shell can do what the
//! person can in a terminal. None of the others does, nor has a run's result merged or runs a plan; a run's approval goes only as the person's own reply says (`send`),
//! never on the steward's judgment. The conversation's agent has one set of tools whatever it
//! answers, which changes only with what the person allows; each background wake gets what its
//! end needs (`Job::may_use`): a look notes follow-ups, keeps the wiki and proposes a plan for a
//! folder, the nightly revisit keeps the wiki and the open follow-ups true, a collection only has
//! the accounts' read-only tools and its own, a routine only reads, drafts and notes follow-ups, and only the conversation reaches its own earlier
//! messages, the projects and chats, the library and the shell, and sends a file.

use crate::Steward;
use crate::agent::work::{Job, Task, Wake};
use crate::store::StewardDb;
use crate::store::activity::{Activity, ActivityData};
use crate::store::files::FileId;
use crate::store::{Called, Item};
use crate::{Source, SourceKind, projects};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::text::Clock;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_base::wire_enum;
use janus_model::tools::CallEnd;
use janus_model::tools::common::CommonTool;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;

/// The most items a search returns, and how much of an item's text a search shows.
const FOUND_MAX: usize = 20;
const SNIPPET: usize = 200;
/// How much of one item `read_item` returns.
const READ_MAX: usize = 8000;

/// What a tool is for, which decides the wakes that get it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Purpose {
    Read,
    Wiki,
    /// Noting a page a look chose not to make: only a look writes `log.md`.
    Skip,
    FollowUp,
    /// Keeping the follow-ups already noted true: changing or closing them as what came in says.
    Keep,
    /// Handing work off to the person's projects and chats and moving their runs on: only the
    /// conversation does.
    Project,
    /// Seeing how the person's projects, runs and chats stand, and moving nothing.
    Standing,
    /// Proposing the person's routines and changing them as they say: only the conversation does.
    Routine,
    /// Handing in what a routine wrote: only in a wake for one (`routines`).
    Draft,
    /// Reading what was said earlier in the conversation, or in the person's sessions with their agents: only the
    /// conversation's own agent does (`earlier`, `sessions::lookup`).
    Conversation,
    /// Looking things up in the person's connected accounts.
    Look,
    /// A folder the person lets it tidy.
    Folder,
    /// Settling where the wiki and the person's Git repository changed the same lines: only in a
    /// wake for it (`wiki::merge`).
    Merge,
    /// The library's skills and MCP servers: only the conversation reaches them (`library`).
    Library,
    /// Running a command as the person: only the conversation does (`shell`).
    Shell,
    /// Sending the person a file in the chat app they asked for it in: only the conversation's agent, and only as it
    /// answers them there (`send_file`).
    Give,
}

wire_enum! {
    /// Every tool of the steward's agent, by the name the model calls it. A collection's own are
    /// `connectors::collect::CollectTool`.
    pub enum Tool {
        SearchItems = "search_items",
        ReadItem = "read_item",
        SearchConversation = "search_conversation",
        WikiPages = "wiki_pages",
        ReadPage = "read_page",
        WikiSearch = "wiki_search",
        EditPage = "edit_page",
        SkipPage = "skip_page",
        AddFollowUp = "add_follow_up",
        UpdateFollowUp = "update_follow_up",
        CloseFollowUp = "close_follow_up",
        /// These four are tools several roles hold (`janus_model::tools::common`).
        Dispatch = "dispatch",
        Send = "send",
        Status = "status",
        Stop = "stop",
        ProposeRoutine = "propose_routine",
        SetRoutine = "set_routine",
        WriteDraft = "write_draft",
        NothingToDraft = "nothing_to_draft",
        SourceTools = "source_tools",
        UseSource = "use_source_tool",
        ListFolder = "list_folder",
        ProposeTidy = "propose_tidy",
        ResolveConflicts = "resolve_conflicts",
        /// The library's router (`janus_library`) names these three.
        FindTools = "find_tools",
        Call = "call_tool",
        RunCode = "run_code",
        FindSkills = "find_skills",
        ReadSkill = "read_skill",
        Shell = "shell",
        SendFile = "send_file",
    }
}

impl Tool {
    /// What it is for, which decides the wakes that get it.
    pub fn purpose(self) -> Purpose {
        use Tool::*;
        match self {
            SearchItems | ReadItem | WikiPages | ReadPage | WikiSearch => Purpose::Read,
            SearchConversation => Purpose::Conversation,
            EditPage => Purpose::Wiki,
            SkipPage => Purpose::Skip,
            AddFollowUp => Purpose::FollowUp,
            UpdateFollowUp | CloseFollowUp => Purpose::Keep,
            Status => Purpose::Standing,
            Dispatch | Send | Stop => Purpose::Project,
            ProposeRoutine | SetRoutine => Purpose::Routine,
            WriteDraft | NothingToDraft => Purpose::Draft,
            SourceTools | UseSource => Purpose::Look,
            ListFolder | ProposeTidy => Purpose::Folder,
            ResolveConflicts => Purpose::Merge,
            FindTools | Call | RunCode | FindSkills | ReadSkill => Purpose::Library,
            Shell => Purpose::Shell,
            SendFile => Purpose::Give,
        }
    }
}

/// A tool's name as the model calls it: the steward's (`Tool`) or a collection's own.
pub(crate) trait ToolName: Copy {
    fn name(self) -> &'static str;
}

impl ToolName for Tool {
    fn name(self) -> &'static str {
        self.as_str()
    }
}

/// What the person gave the steward that some tools are of.
#[derive(Clone, Copy, Default)]
pub struct Given {
    /// An account with a read-only tool turned on.
    pub looks: bool,
    /// A folder it may tidy.
    pub folders: bool,
    /// A chat app connected.
    pub channels: bool,
}

/// The definitions of the tools `job` may use, as the sidecar hands them to the model; the
/// connectors', the folders' and the chat apps' only when there is one (`Given`).
pub fn definitions(l: Lang, job: Job, given: Given) -> Value {
    let all = all_definitions(l);
    let mine = all.as_array().into_iter().flatten().filter(|t| {
        Tool::parse(t["name"].as_str().unwrap_or_default()).map(Tool::purpose).is_some_and(|p| {
            job.may_use(p)
                && match p {
                    Purpose::Look => given.looks,
                    Purpose::Folder => given.folders,
                    Purpose::Give => given.channels,
                    _ => true,
                }
        })
    });
    Value::Array(mine.cloned().collect())
}

/// A tool's definition as the model reads it.
pub(crate) fn tool(name: impl ToolName, description: String, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name.name(),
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
            Tool::SearchItems,
            tr!(
                l,
                "在信息源收集的条目里找：有一个词对得上就算，最相关的在前（标题里有的最靠前）；中文不用空格分词。不给 words 就列最新的。since_days 只看最近几天。",
                "Search the items the sources collected: any word that matches counts, the most relevant first (a match in the title first). Without words, the newest. `since_days` keeps the last days only."
            ),
            json!({
                "words": { "type": "string", "description": tr!(l, "要找的词或一句话", "Words or a phrase to look for") },
                "since_days": { "type": "integer", "minimum": 1 },
            }),
            &[],
        ),
        tool(
            Tool::ReadItem,
            tr!(
                l,
                "读一个条目的全文，或用户从聊天应用发来的一个文件里的文字（id 写它的编号，像 m123/1）。一次读不完的，按返回里说的写 from 接着读。",
                "Read one item in full, or the text in a file the person sent from a chat app (`id` is its number, such as m123/1). What is too long for one call goes on from `from`, as the answer says."
            ),
            json!({ "id": { "type": "string" }, "from": { "type": "integer", "minimum": 0 } }),
            &["id"],
        ),
        tool(
            Tool::WikiPages,
            tr!(
                l,
                "列出 Wiki 的页：名字、种类、别名、摘要开头、几条。Wiki 是你对用户的了解：用户自己一页，项目、人、组织、主题各一页，每天一页日记。",
                "List the wiki's pages: name, kind, other names, the start of the summary, how many items. The wiki is what you know of the person: a page for them, one for each project, person, organization and topic, and a journal page a day."
            ),
            json!({}),
            &[],
        ),
        tool(
            Tool::ReadPage,
            tr!(
                l,
                "读 Wiki 的一页：原文（条目末尾的 ^i3 是条目 id，[^e…] 是出处），以及哪些条目是用户自己写的。",
                "Read a page of the wiki: its text (^i3 at an item's end is its id, [^e…] its sources), and which items the person wrote."
            ),
            json!({ "page": { "type": "string" } }),
            &["page"],
        ),
        tool(
            Tool::WikiSearch,
            tr!(
                l,
                "在 Wiki 里找人、项目和事：按 words 里的词（空格分开）命中多少排序。",
                "Search the wiki for people, projects and things: ranked by how many of `words` (space separated) match."
            ),
            json!({ "words": { "type": "string" } }),
            &["words"],
        ),
        tool(
            Tool::EditPage,
            tr!(
                l,
                "改 Wiki 的一页（page 写页名，不带种类），没有就新建：新建要写 kind（project、person、org、topic、journal；用户自己那一页是 me），页会放进这一类的文件夹。summary 改写摘要；add 新增条目，section 只能用这一类页的小节（read_page 会列出）；update 按 id 改写；retract 按 id 撤回并写 why；merge 把同一小节的几条合成一条（来源合在一起）；move 把你写的一条挪到对的小节，写 to 就挪到另一页（出处跟着走）；into 把这一页并进另一页（回看时，或用户要你并重复的页时；这一页全是你写的、条目已经挪空，它的名字成为那一页的别名；回答用户时挪到别的页、并页单独调用一次）。提到别的页用 [[页名]]，那一页要已经有。每条新内容的 refs 写这次读到的条目 id 和从它原文逐字摘的一句；用户在对话里亲口说的不写 refs，算用户写的；一次调用里两种不要混着写。用户自己写的内容你改不了，要改就写 why，会作为建议交给用户；用户不要过的建议别再提。",
                "Change a page of the wiki (`page` is its name, without its kind), or make it: a new page needs `kind` (project, person, org, topic, journal; the person's own page is me) and goes in that kind's folder. `summary` rewrites the summary; `add` adds items, `section` being one of the kind's sections (read_page lists them); `update` rewrites by id; `retract` takes out by id with `why`; `merge` makes items of one section one (their sources together); `move` puts an item of yours in the right section, or with `to` on another page (its sources go with it); `into` folds this page into another (revisiting, or when the person asks you to bring duplicate pages together; a page wholly yours with its items moved out; its names become the other's; answering the person, moving to another page and folding go in a call of their own). Mention another page as [[name]]; it must exist. Each new line's `refs` names an item read in this wake and a sentence copied word for word from it; what the person told you in the conversation has no refs and counts as theirs; do not mix the two in one call. What the person wrote is not yours to change: give `why` and it goes to them as a suggestion; do not suggest again what they turned down."
            ),
            json!({
                "page": { "type": "string" },
                "kind": { "type": "string", "enum": ["me", "project", "person", "org", "topic", "journal"] },
                "aliases": { "type": "array", "items": { "type": "string" }, "description": tr!(
                    l,
                    "别名：新页的别的叫法；已有的页写了就加上（只加不删，不能是别的页的名字或别名）",
                    "Other names: a new page's; for a page there is, added to it (never taken out; none another page goes by)"
                ) },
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
                "into": { "type": "string", "description": tr!(l, "把这一页并进的那一页", "The page to fold this one into") },
            }),
            &["page"],
        ),
        tool(
            Tool::SkipPage,
            tr!(
                l,
                "记下你决定不建的页和原因，写进这次归纳的记录。pages 列出名字，why 写原因；原因相同的一次列全，同一次归纳里原因相同的合成一行。",
                "Note pages you chose not to make and why, for this look's log. `pages` lists the names, `why` the reason; name all that share a reason at once: within a look, those of one reason share one line."
            ),
            json!({ "pages": { "type": "array", "items": { "type": "string" } }, "why": { "type": "string" } }),
            &["pages", "why"],
        ),
        tool(
            Tool::AddFollowUp,
            tr!(
                l,
                "给用户记一条跟进（对别人许下的承诺、别人在等他的、有截止时间的）。due 可选，写成 YYYY-MM-DD 或 YYYY-MM-DD HH:MM；project 可选，是哪个项目的事就写项目名，用户能一键交给它；page 可选，相关的 Wiki 页。",
                "Note a follow-up for the person (a promise they made, someone waiting on them, a deadline). `due` is optional: YYYY-MM-DD or YYYY-MM-DD HH:MM; `project`, optional, names the project it is for, which the person can pass it to in one step; `page`, optional, the wiki page it concerns."
            ),
            json!({ "text": { "type": "string" }, "due": { "type": "string" }, "project": { "type": "string" }, "page": { "type": "string" } }),
            &["text"],
        ),
        tool(
            Tool::UpdateFollowUp,
            tr!(
                l,
                "改一条还开着的跟进：新信息说事情的内容或截止时间变了，就改它，不要另记一条。id 是跟进列表里的 id；text、due 给要改的（due 写成 YYYY-MM-DD 或 YYYY-MM-DD HH:MM，写 none 去掉截止时间）；why 写依据（哪条信息说的）。",
                "Change an open follow-up: when new information says what it is or when it is due changed, change it rather than noting another. `id` is the follow-up's id from the list; give `text` and/or `due` (YYYY-MM-DD or YYYY-MM-DD HH:MM; `none` takes the due time away); `why` says what it rests on."
            ),
            json!({ "id": { "type": "string" }, "text": { "type": "string" }, "due": { "type": "string" }, "why": { "type": "string" } }),
            &["id", "why"],
        ),
        tool(
            Tool::CloseFollowUp,
            tr!(
                l,
                "关掉一条还开着的跟进：新信息表明它已经做完、不再需要，或被另一条取代。id 是跟进列表里的 id；why 写依据（哪条信息说的），用户会看到。拿不准就不关。",
                "Close an open follow-up: new information shows it is done, no longer needed, or overtaken by another. `id` is the follow-up's id from the list; `why` says what it rests on, and the person sees it. When unsure, leave it open."
            ),
            json!({ "id": { "type": "string" }, "why": { "type": "string" } }),
            &["id", "why"],
        ),
    ]);
    if let Some(all) = all.as_array_mut() {
        all.push(crate::agent::earlier::definition(l));
        all.extend(projects::definitions(l));
        all.extend(crate::routines::definitions(l));
        all.extend(crate::connectors::lookup::definitions(l));
        all.extend(crate::tidy::definitions(l));
        all.extend(crate::wiki::merge::definitions(l));
        all.push(crate::agent::send_file::definition(l));
    }
    all
}

/// When an item happened, for the agent: the date and time in Janus's time zone.
fn when(ms: i64, c: &Clock) -> String {
    c.format(ms, "%Y-%m-%d %H:%M")
}

fn item_line(it: &Item, sources: &[Source], c: &Clock, l: Lang) -> String {
    let source = sources.iter().find(|s| s.id == it.source).map_or_else(|| "?".to_string(), |s| s.label(l));
    // What a collection said of it first, when it said something; then its own words.
    let snippet = match it.summary.is_empty() {
        true => janus_base::text::one_line(&it.body, SNIPPET),
        false => {
            format!(
                "{} | {}",
                janus_base::text::one_line(&it.summary, SNIPPET),
                janus_base::text::one_line(&it.body, SNIPPET)
            )
        }
    };
    format!("[{}] {} · {} · {}\n  {}", it.id, when(it.at, c), source, it.title, snippet)
}

/// The notifications of one thread (`thread`), together: when the first and the last came, then
/// each with its id and time, in its own words without the app and title its body begins with.
fn thread_lines(thread: &[&Item], sources: &[Source], c: &Clock, l: Lang) -> String {
    let (first, last) = (thread[0], thread[thread.len() - 1]);
    let source = sources.iter().find(|s| s.id == first.source).map_or_else(|| "?".to_string(), |s| s.label(l));
    let end = match c.format(first.at, "%Y-%m-%d") == c.format(last.at, "%Y-%m-%d") {
        true => c.format(last.at, "%H:%M"),
        false => when(last.at, c),
    };
    let n = thread.len();
    let mut lines = vec![tr!(
        l,
        "{}–{end} · {source} · {} · {n} 条",
        "{}–{end} · {source} · {} · {n} items",
        when(first.at, c),
        first.title
    )];
    for it in thread {
        let words = it.body.splitn(3, '\n').nth(2).unwrap_or(&it.body);
        let words = janus_base::text::one_line(words, SNIPPET);
        lines.push(format!("  [{}] {} {words}", it.id, c.format(it.at, "%H:%M")));
    }
    lines.join("\n")
}

/// `items` a line each, for a prompt. A notifications source's items of one title (one chat, one
/// sender) come together, where the first of them is: one line each, several people's private chats
/// at the same hour read as one group chat, and a chat spread over thirty lines among the rest was
/// passed over.
pub(crate) fn item_lines(app: &Steward, items: &[Item], l: Lang) -> Result<String> {
    let sources = app.k.db.list::<Source>()?;
    let c = app.k.clock();
    let notified = |it: &Item| sources.iter().any(|s| s.id == it.source && s.kind() == SourceKind::Notifications);
    let mut threads: Vec<Vec<&Item>> = vec![];
    let mut thread_of: HashMap<(&str, &str), usize> = HashMap::new();
    for it in items {
        if notified(it) {
            match thread_of.entry((it.source.as_str(), it.title.as_str())) {
                Entry::Occupied(at) => {
                    threads[*at.get()].push(it);
                    continue;
                }
                Entry::Vacant(at) => {
                    at.insert(threads.len());
                }
            }
        }
        threads.push(vec![it]);
    }
    let lines: Vec<String> = threads
        .iter_mut()
        .map(|thread| match thread.as_mut_slice() {
            [one] => item_line(one, &sources, &c, l),
            many => {
                many.sort_by_key(|it| it.at);
                thread_lines(many, &sources, &c, l)
            }
        })
        .collect();
    Ok(lines.join("\n"))
}

/// The items a look reads, for its prompt: what came in or changed since the last look,
/// whenever it happened, oldest first (`item_lines`); `more` came in after them and waits for the
/// next look. Empty when there are none.
pub(crate) fn items_text(app: &Steward, items: &[Item], more: usize, l: Lang) -> Result<String> {
    if items.is_empty() {
        return Ok(String::new());
    }
    let n = items.len();
    let more = match more {
        0 => String::new(),
        m => tr!(l, "；之后还有 {m} 条，留给下一次", "; {m} more came in after them, for the next look"),
    };
    Ok(tr!(
        l,
        "\n\n上次归纳以来收进或改过的条目 {n} 条{more}（时间是事情发生的时间，用 read_item 读全文）：\n{}",
        "\n\nItems that came in or changed since the last look: {n}{more} (the time is when it happened; read one in full with read_item):\n{}",
        item_lines(app, items, l)?
    ))
}

/// Log what a tool did, with the message of the wake that did it (`by`).
pub(crate) fn log(app: &Steward, wake: &Wake, data: ActivityData) -> Result<()> {
    log_by(app, data, wake.by.clone())
}

/// Log what was done, shown under message `by` (none: under no message).
pub(crate) fn log_by(app: &Steward, data: ActivityData, by: Option<String>) -> Result<()> {
    app.k.db.add_activity(&Activity::new(data, by, now_ms()))
}

/// Note in the activity a call that cannot be taken back: `new` before it is made, for a turn that goes on
/// after Janus stopped meanwhile to know of it; not `new`, as it stands now. Whether it is noted: as
/// every tool's, only while the consent holds.
pub(crate) fn note_call(app: &Steward, row: &Activity, new: bool) -> Result<bool> {
    let _acting = app.state.acting.lock().unwrap();
    if !app.steward_settings().is_ok_and(|s| app.steward_ready(&s)) {
        return Ok(false);
    }
    if new {
        app.k.db.add_activity(row)?
    } else {
        app.k.db.put_activity(row)?
    }
    Ok(true)
}

/// A due date as the agent writes it, in Janus's time zone.
pub(crate) fn due_ms(raw: &str, zone: &jiff::tz::TimeZone) -> Result<i64> {
    let raw = raw.trim();
    let text = if raw.len() == 10 { format!("{raw} 09:00") } else { raw.to_string() };
    let dt =
        jiff::civil::DateTime::strptime("%Y-%m-%d %H:%M", &text).with_context(|| format!("看不懂日期「{raw}」"))?;
    Ok(dt.to_zoned_datetime(zone.clone())?.timestamp().as_millisecond())
}

impl Steward {
    /// Call the tool `name` for `wake`: what it says, and whether that is an error. A call that
    /// gave the same answer again and again is refused (`loops`); nothing else limits how many
    /// tools a wake calls.
    // @project-doc docs/domains/20261202-steward.md#tools
    pub(crate) async fn steward_tool(
        self: &Arc<Self>,
        wake: &mut Wake,
        name: &str,
        args: &Value,
        l: Lang,
    ) -> (String, bool) {
        if wake.repeats.refuses(name, args) {
            let text = tr!(
                l,
                "你已经用同样的参数调用了很多次 {name}，每次结果都一样，再调也不会变：换个做法，或者用已有的结果回答。",
                "You called {name} with the same arguments many times and it answered the same each time; it will not change: try another way, or answer with what you have."
            );
            wake.note_call(name, args, true);
            return (text, true);
        }
        let answer = self.call_steward_tool(wake, name, args, l).await;
        wake.repeats.note(name, args, &answer.0);
        wake.note_call(name, args, answer.1);
        answer
    }

    /// Call the tool `name` for a wake doing `job`. A tool the job may not use is refused
    /// whatever the model was told.
    async fn call_steward_tool(self: &Arc<Self>, wake: &mut Wake, name: &str, args: &Value, l: Lang) -> (String, bool) {
        // A collection has tools of its own (its accounts' read-only tools and keeping what they
        // return), and none of the others.
        if let Task::Collect(c) = &mut wake.task {
            let answer = match crate::connectors::collect::CollectTool::parse(name) {
                Some(t) => self.collect_tool(c, t, args, l).await,
                None => Err(anyhow::anyhow!("收集时没有这个工具：{name}")),
            };
            return answer.map(|text| (text, false)).unwrap_or_else(|e| (format!("{e:#}"), true));
        }
        let Some(tool) = Tool::parse(name) else {
            return (tr!(l, "没有这个工具：{name}", "There is no tool {name}."), true);
        };
        let p = tool.purpose();
        if !wake.job().may_use(p) {
            return (tr!(l, "这次唤醒不能用 {name}。", "This wake cannot use {name}."), true);
        }
        let ready = || self.steward_settings().is_ok_and(|s| self.steward_ready(&s));
        let file = args["id"].as_str().filter(|_| tool == Tool::ReadItem).and_then(FileId::parse);
        let done = match p {
            // A file is read by a program of its own, not under the lock a tool that writes holds.
            _ if file.is_some() && !ready() => return withdrawn(l),
            _ if let Some(id) = &file => match wake.job().may_use(Purpose::Conversation) {
                true => self.read_received(id, from_of(args), READ_MAX, l).await,
                false => Err(anyhow::anyhow!("没有这个条目")),
            },
            // What it does to a run is the project's, not the steward's data a withdrawal clears:
            // checked as it begins, not held through (it waits on the run).
            Purpose::Project | Purpose::Standing if !ready() => return withdrawn(l),
            Purpose::Project | Purpose::Standing => self.steward_project_tool(wake, tool, args, l).await,
            // The library's servers act out there, and a command acts as the person: the consent is
            // checked as a call begins; the activity it logs, as a tool's, only while it holds.
            Purpose::Library | Purpose::Shell if !ready() => return withdrawn(l),
            Purpose::Library | Purpose::Shell => {
                let answer = match p {
                    Purpose::Library => self.library_tool(wake, tool, args, l).await,
                    _ => self.shell_tool(wake, args, l).await,
                };
                return answer.unwrap_or_else(|e| (format!("{e:#}"), true));
            }
            // A connector answers over the network: consent is checked as it begins, and what it
            // brings back writes nothing.
            Purpose::Look if !ready() => return withdrawn(l),
            Purpose::Look => self.connector_tool(wake, tool, args, l).await,
            // A file is copied first, and lined up under the lock a tool that writes holds (`line_up_file`).
            Purpose::Give if !ready() => return withdrawn(l),
            Purpose::Give => self.send_file(wake, args, l).await,
            _ => {
                let _acting = self.state.acting.lock().unwrap();
                if !ready() {
                    return withdrawn(l);
                }
                if matches!(p, Purpose::Wiki | Purpose::Skip | Purpose::FollowUp | Purpose::Keep | Purpose::Draft) {
                    match wake.lost(&self.k.db) {
                        Ok(false) => {}
                        Ok(true) => {
                            wake.cut_short = true;
                            return lost(l);
                        }
                        Err(e) => return (format!("{e:#}"), true),
                    }
                }
                self.steward_tool_inner(wake, tool, args, l)
            }
        };
        match done {
            Ok(text) => (text, false),
            Err(e) => (format!("{e:#}"), true),
        }
    }

    fn steward_tool_inner(&self, wake: &mut Wake, tool: Tool, args: &Value, l: Lang) -> Result<String> {
        let s = |k: &str| args[k].as_str().map(str::trim).unwrap_or_default().to_string();
        match tool {
            Tool::SearchItems => {
                let since = args["since_days"].as_i64().map(|d| now_ms() - d * 24 * 3600 * 1000);
                let found = self.k.db.find_items(&s("words"), since, FOUND_MAX)?;
                if found.is_empty() {
                    return Ok(tr!(l, "没有找到。", "Nothing found."));
                }
                let sources = self.k.db.list::<Source>()?;
                wake.note_read(&found);
                let c = self.k.clock();
                Ok(found.iter().map(|it| item_line(it, &sources, &c, l)).collect::<Vec<_>>().join("\n"))
            }
            Tool::ReadItem => {
                let it = self.k.db.item(&s("id"))?.context("没有这个条目")?;
                wake.note_read([&it]);
                let summary = match it.summary.is_empty() {
                    true => String::new(),
                    false => tr!(l, "收集时的摘要：{}\n\n", "Summary when collected: {}\n\n", it.summary),
                };
                let body = crate::channels::reading::part(&it.body, from_of(args), READ_MAX, l)?;
                Ok(format!("{} · {}\n\n{summary}{body}", when(it.at, &self.k.clock()), it.title))
            }
            Tool::SearchConversation => match crate::sessions::Asked::of(args, &self.k.clock(), l)? {
                Some(asked) => self.search_sessions(wake, &asked, args, l),
                None => self.search_conversation(&wake.unanswered, args, l),
            },
            Tool::WikiPages => Ok(self.wiki_pages_text(l)),
            Tool::ReadPage => self.read_page_text(&s("page"), l),
            Tool::WikiSearch => Ok(self.wiki_search_text(&s("words"), l)),
            Tool::EditPage => self.edit_page(args, wake, l),
            Tool::SkipPage => crate::wiki::skip_page(args, wake, l),
            Tool::AddFollowUp => {
                let said = self.add_follow_up(args, wake, l)?;
                if let Task::Routine(d) = &mut wake.task {
                    d.noted(args["text"].as_str().unwrap_or_default());
                }
                Ok(said)
            }
            Tool::ProposeRoutine | Tool::SetRoutine => self.routine_tool(wake, tool, args, l),
            Tool::WriteDraft | Tool::NothingToDraft => match &mut wake.task {
                Task::Routine(d) => d.take(tool, args, l),
                _ => bail!("这次唤醒不是在写草稿"),
            },
            Tool::UpdateFollowUp => self.update_follow_up(args, wake, l),
            Tool::CloseFollowUp => self.close_follow_up(args, wake, l),
            Tool::ListFolder | Tool::ProposeTidy => self.tidy_tool(wake, tool, args, l),
            Tool::ResolveConflicts => match &mut wake.task {
                Task::Merge(m) => m.take(args, l),
                _ => bail!("这次唤醒没有要合并的冲突"),
            },
            other => bail!("没有这个工具：{other}"),
        }
    }
}

/// Where a call of `read_item` reads from.
fn from_of(args: &Value) -> usize {
    args["from"].as_u64().unwrap_or_default() as usize
}

/// The answer to a tool called after the steward's consent was withdrawn.
fn withdrawn(l: Lang) -> (String, bool) {
    (tr!(l, "管家的同意已经撤回，不再做这件事。", "The steward's consent was withdrawn; this is not done."), true)
}

/// The answer to a tool that would write, once a session this wake has read was deleted.
fn lost(l: Lang) -> (String, bool) {
    let text = l.pick(
        "这次看过的会话里有刚被用户删掉的，所以这一次不再改 Wiki 和跟进，也不收草稿，不用重试。没看完的 Janus 会另外安排。",
        "The person just deleted a session this wake has read, so this wake changes neither the wiki nor the follow-ups any more and hands in no draft. Do not try again; Janus sees to what is left.",
    );
    (text.to_string(), true)
}

impl Wake {
    /// Note a call of a collaboration tool, and whether it was refused, for the reply to say
    /// (`Message::calls`).
    fn note_call(&mut self, name: &str, args: &Value, refused: bool) {
        let ours = Tool::parse(name).is_some_and(|t| matches!(t.purpose(), Purpose::Project | Purpose::Standing));
        if let Some(tool) = CommonTool::parse(name).filter(|_| ours) {
            let end = if refused { CallEnd::Failed } else { CallEnd::Completed };
            self.calls.push(Called::of(tool, args, end));
        }
    }

    /// The wake read these items: it may cite them in the wiki.
    fn note_read<'a>(&mut self, items: impl IntoIterator<Item = &'a Item> + Clone) {
        self.read.extend(items.clone().into_iter().map(|it| it.id.clone()));
        self.note_seen(items);
    }

    /// The wake was shown these items, in its prompt or by a tool: those of sessions are what it
    /// may lose (`lost`).
    pub(crate) fn note_seen<'a>(&mut self, items: impl IntoIterator<Item = &'a Item>) {
        let of_session =
            |it: &&Item| matches!(it.place, crate::store::Place::Janus(_) | crate::store::Place::Records(_));
        self.sessions.extend(items.into_iter().filter(of_session).map(|it| it.id.clone()));
    }

    /// Whether the item of a session this background wake has seen is gone: the person deleted the
    /// session, the chat, run or project, or left its folder out. What the wake would still
    /// write could be what they deleted. The conversation's agent goes on: it answers the person,
    /// and keeps what it read from one run to the next.
    pub(crate) fn lost(&self, db: &janus_store::Db) -> Result<bool> {
        if matches!(self.job(), Job::Reply | Job::Brief) {
            return Ok(false);
        }
        for id in &self.sessions {
            if db.item(id)?.is_none() {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::{Purpose, Tool, all_definitions};
    use janus_base::lang::Lang;

    /// The tools given to the model and the registry are the same set: each given tool is a
    /// `Tool`, once, and each `Tool` is given (the library's are given as the library has them).
    #[test]
    fn every_tool_given_is_registered_and_every_registered_one_given() {
        let all = all_definitions(Lang::Zh);
        let mut given: Vec<&str> = all.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        let shell = crate::agent::shell::shell_definition(Lang::Zh);
        given.push(shell["name"].as_str().unwrap());
        for name in &given {
            assert!(Tool::parse(name).is_some(), "{name} is not registered");
        }
        let mut once = given.clone();
        once.sort();
        once.dedup();
        assert_eq!(once.len(), given.len(), "{given:?}");
        for t in Tool::ALL.iter().filter(|t| t.purpose() != Purpose::Library) {
            assert!(given.contains(&t.as_str()), "{t} is never given");
        }
    }
}
