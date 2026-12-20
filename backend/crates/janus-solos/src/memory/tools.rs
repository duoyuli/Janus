//! The memory tools on the `janus` server: `recall` and `remember` for every session of a
//! team, `forget` for the consolidation; what each one does and how its description tells an
//! agent to use it.

use super::*;
use crate::memory::store::MemoryDb;
use crate::memory::store::{ChangeBy, MemoryChange, MemoryWrite};
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::log::ev;
use janus_model::session::SessionKey;
use janus_model::tools::{Tools, Toolset};
use janus_model::tools::{act_hints, read_hints, remove_hints};
use janus_session::Holder;
use janus_session::mcp::no_such_tool;

/// How many memories on the same topic a new memory is pointed at.
const ALIKE_MAX: usize = 3;

/// The memory tools a session with `tools` has, described in `lang`. A goal's lead's suggest what
/// to keep for the team.
pub fn definitions(tools: Tools, lang: Lang) -> Vec<Value> {
    let suggests = tools.own == Some(Toolset::Lead);
    MemoryTool::ALL
        .iter()
        .filter(|t| tools.memory.is_some_and(|access| t.allowed(access)))
        .map(|t| t.definition(lang, suggests))
        .collect()
}

impl Memories {
    /// Memory tool `name` called by the session `seat` of `h`, which has `tools`; `None` when
    /// `name` is no memory tool. A session whose access does not reach the tool is told there is
    /// no such tool.
    pub fn janus_tool<H: Holder + ?Sized>(
        &self,
        h: &H,
        seat: &SessionKey,
        tools: Tools,
        name: &str,
        args: &Value,
    ) -> Option<std::result::Result<String, String>> {
        let tool = MemoryTool::parse(name)?;
        Some(match tools.memory.filter(|access| tool.allowed(*access)) {
            Some(access) => self.memory_tool(h, seat, access, tools.own == Some(Toolset::Lead), tool, args),
            None => Err(no_such_tool(h.hub().lang, name)),
        })
    }

    /// One of the memory tools, called by the session `seat` with `access` to the memories.
    /// `suggests` says whether the caller is a goal's lead, the one session that suggests lines
    /// for the team's shared context (`remember`'s `shared_context`).
    fn memory_tool<H: Holder + ?Sized>(
        &self,
        h: &H,
        seat: &SessionKey,
        access: MemoryAccess,
        suggests: bool,
        tool: MemoryTool,
        args: &Value,
    ) -> std::result::Result<String, String> {
        match tool {
            MemoryTool::Recall => self.recall(h, seat, access, args),
            MemoryTool::Remember => self.remember(h, seat, access, suggests, args),
            MemoryTool::Forget => self.forget(h, args),
        }
    }

    /// The team of a session's run, or for a chat (`Read`) the team whose folder it works in; or
    /// why it has no team memory.
    fn session_team<H: Holder + ?Sized>(&self, h: &H, access: MemoryAccess) -> std::result::Result<String, String> {
        let team = match access {
            MemoryAccess::Read => self.library.team_at(&h.hub().workdir).map(|t| t.id),
            MemoryAccess::Write | MemoryAccess::Consolidate => self.sessions.run_team(&h.hub().id),
        };
        team.ok_or_else(|| {
            tr!(
                h.hub().lang,
                "这个会话不属于任何团队，没有团队记忆",
                "This session belongs to no team, so it has no team memory"
            )
        })
    }

    /// A memory of this session's team; a memory of another team is as good as missing.
    fn own_memory(&self, team: &str, id: &str, lang: Lang) -> std::result::Result<Memory, String> {
        match self.k.db.memory(id).map_err(|e| format!("{e:#}"))? {
            Some(m) if m.team == team => Ok(m),
            _ => Err(tr!(lang, "这个团队没有记忆 {id}", "This team has no memory {id}")),
        }
    }

    /// Where the files a session's memories rest on are: its holder's working directory, or for
    /// the consolidation (the one session with `Consolidate` access, working in a scratch
    /// directory of its own) the team's folder.
    fn refs_root<H: Holder + ?Sized>(&self, h: &H, access: MemoryAccess, team: &str) -> PathBuf {
        match access {
            MemoryAccess::Consolidate => {
                janus_base::config::logged(self.library.find_team(team), "reading a consolidation's team")
                    .flatten()
                    .map(|team| PathBuf::from(team.path))
                    .unwrap_or_default()
            }
            MemoryAccess::Read | MemoryAccess::Write => h.hub().workdir.clone(),
        }
    }

    /// Whether session `seat` read outside content before now: fetched a web page or searched the
    /// web, or called a library MCP tool, or is a consolidation told the repository's commits.
    /// Commands it ran and files it read are not told apart. Not knowing counts as having read it:
    /// the mark only has the memory checked before it is kept.
    // @project-doc docs/domains/20261123-team_memory.md#memory_external
    fn read_outside<H: Holder + ?Sized>(&self, h: &H, seat: &SessionKey) -> bool {
        if self.told_commits(&h.hub().id) > 0 {
            return true;
        }
        let mine = |e: &janus_model::record::log::Event| match seat {
            SessionKey::Lead => e.subtask.is_none(),
            SessionKey::Subtask(id) => e.subtask.as_deref() == Some(id.as_str()),
        };
        let read =
            |kind| janus_base::config::logged(self.k.db.events_of(&h.hub().id, kind, 0), "reading what a session read");
        let (Some(calls), Some(routed)) = (read(EventKind::ToolCall), read(EventKind::McpRouted)) else {
            return true;
        };
        calls.iter().any(|e| mine(e) && e.data.as_ref().is_some_and(|d| d["tool"] == "fetch"))
            || routed.iter().any(mine)
    }

    /// Read the team memory: a memory in full by id; the memories that match a query best, in full; or,
    /// with neither, the list of memories. A working session never finds a cancelled run's memories, and
    /// the memories it is handed in full are on record (`memory.recalled`). Each memory in full comes
    /// with who wrote it when, where it first came from, the files it rests on as they are now, and
    /// whether its writer had read outside content.
    fn recall<H: Holder + ?Sized>(
        &self,
        h: &H,
        seat: &SessionKey,
        access: MemoryAccess,
        args: &Value,
    ) -> std::result::Result<String, String> {
        let team = self.session_team(h, access)?;
        let lang = h.hub().lang;
        let facts = self.memory_facts(&team).map_err(|e| format!("{e:#}"))?;
        let (root, now) = (self.refs_root(h, access, &team), now_ms());
        let full = |m: &Memory| {
            let mut about =
                format!("{}{}{}", basis_label(m.basis, lang), lang.pick("；", "; "), facts.written(m, lang, now));
            let origin = facts.origin(m, lang);
            if !origin.is_empty() {
                about.push_str(lang.pick("；", "; "));
                about.push_str(&origin);
            }
            let mut out =
                format!("{} · {} · {}\n{}\n\n{}\n\n{}", m.id, m.kind, m.title, m.hook, m.body, lang.pick("（", "("));
            out.push_str(&about);
            out.push_str(lang.pick("）", ")"));
            let files = refs::line(&root, &m.refs, lang);
            if !files.is_empty() {
                out.push('\n');
                out.push_str(&files);
            }
            if m.external {
                out.push('\n');
                out.push_str(external_line(lang));
            }
            out
        };
        // What a working session was handed, for how often each memory is of use.
        let handed = |ids: Vec<&str>, what: String| {
            if access == MemoryAccess::Write && !ids.is_empty() {
                let e = ev(EventKind::MemoryRecalled, Actor::of(seat.who()), what).data(json!({ "ids": ids }));
                self.sessions.emit(h, e.in_session(seat));
            }
        };
        if let Some(id) = args["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            let m = self.own_memory(&team, id, lang)?;
            handed(vec![&m.id], format!("读团队记忆：{}", m.title));
            return Ok(full(&m));
        }
        let memories: Vec<Memory> = self
            .k
            .db
            .memories(&team)
            .map_err(|e| format!("{e:#}"))?
            .into_iter()
            .filter(|m| access == MemoryAccess::Consolidate || m.in_use())
            .collect();
        let query = args["query"].as_str().unwrap_or("").trim();
        if query.is_empty() {
            if memories.is_empty() {
                return Ok(tr!(lang, "这个团队还没有记忆。", "This team has no memories yet."));
            }
            let n = memories.len();
            let mut out = tr!(lang, "共 {n} 条记忆，最近修改的在前：", "{n} memories, most recently changed first:");
            for m in memories.iter().take(LIST_MAX) {
                out.push_str(&format!("\n- {} · {} · {} — {}", m.id, m.kind, m.title, m.hook));
            }
            if n > LIST_MAX {
                let more = n - LIST_MAX;
                out.push_str(&tr!(
                    lang,
                    "\n……还有 {more} 条：用查询词搜索。",
                    "\n…and {more} more: search them with a query."
                ));
            }
            return Ok(out);
        }
        // Best match first; among equals, the most recently changed (the order memories come in).
        let mut found = search(&memories, query);
        found.truncate(FOUND_MAX);
        if found.is_empty() {
            return Ok(tr!(
                lang,
                "没有和「{query}」相关的记忆。换个说法再搜，或者不带参数列出全部记忆。",
                "No memories match \"{query}\". Search again in other words, or list all memories with no arguments."
            ));
        }
        handed(found.iter().map(|m| m.id.as_str()).collect(), format!("检索团队记忆：{}", clip(query, 60)));
        Ok(found.iter().map(|m| full(m)).collect::<Vec<_>>().join("\n\n---\n\n"))
    }

    fn remember<H: Holder + ?Sized>(
        &self,
        h: &H,
        seat: &SessionKey,
        access: MemoryAccess,
        suggests: bool,
        args: &Value,
    ) -> std::result::Result<String, String> {
        let team = self.session_team(h, access)?;
        let lang = h.hub().lang;
        let field = |k: &str| args[k].as_str().unwrap_or("").trim().to_string();
        let (title, hook, body) = (field("title"), field("hook"), field("body"));
        // A line a goal's lead suggests for the shared context; no other session has the field.
        let shared_context =
            if suggests && *seat == SessionKey::Lead { field("shared_context") } else { String::new() };
        if shared_context.contains('\n') || shared_context.chars().count() > SHARED_CONTEXT_LINE_MAX {
            return Err(tr!(
                lang,
                "shared_context 是一行完整的陈述，不超过 {SHARED_CONTEXT_LINE_MAX} 个字符",
                "shared_context is one complete statement on one line, at most {SHARED_CONTEXT_LINE_MAX} characters"
            ));
        }
        let kind = MemoryKind::parse(&field("kind")).ok_or_else(|| {
            tr!(
                lang,
                "kind 只能是 fact、decision、pitfall、howto 或 preference（事实、决定、坑、做法、偏好）",
                "kind is one of fact, decision, pitfall, howto or preference"
            )
        })?;
        for (name, value, max) in [("title", &title, TITLE_MAX), ("hook", &hook, HOOK_MAX), ("body", &body, BODY_MAX)] {
            if value.is_empty() {
                return Err(tr!(lang, "{name} 不能为空", "{name} must not be empty"));
            }
            if value.chars().count() > max {
                return Err(tr!(lang, "{name} 超过 {max} 个字符", "{name} is longer than {max} characters"));
            }
        }
        if janus_base::text::looks_secret(&format!("{title}\n{hook}\n{body}\n{shared_context}")) {
            return Err(tr!(
                lang,
                "记忆里像是有凭据（密钥、令牌）。团队记忆不保存凭据，去掉后再记",
                "The memory looks like it holds a credential (a key or token). Team memory keeps no credentials: take it out and try again"
            ));
        }
        let basis = match args["basis"].as_str().map(str::trim).filter(|b| !b.is_empty()) {
            None => None,
            Some(b) => Some(MemoryBasis::parse(b).ok_or_else(|| {
                tr!(lang, "basis 只能是 said、checked 或 inferred", "basis is one of said, checked or inferred")
            })?),
        };
        // A consolidation told the repository's commits checked nothing against the files: it works
        // in a folder of its own, and the commits are others' words.
        if basis == Some(MemoryBasis::Checked)
            && access == MemoryAccess::Consolidate
            && self.told_commits(&h.hub().id) > 0
        {
            return Err(tr!(
                lang,
                "这次整理读了仓库的提交记录，没有对照文件核实过：basis 写 inferred（或用户说过的写 said），不能写 checked",
                "This consolidation read the repository's commits and checked nothing against the files: basis inferred (or said, for what the person said), not checked"
            ));
        }
        let named: Option<Vec<MemoryRef>> = match &args["refs"] {
            Value::Null => None,
            Value::Array(paths) => {
                let paths: Vec<String> = paths.iter().filter_map(|p| p.as_str().map(str::to_owned)).collect();
                Some(refs::take(&self.refs_root(h, access, &team), &paths, lang)?)
            }
            _ => return Err(tr!(lang, "refs 是文件路径的列表", "refs is a list of file paths")),
        };
        // The member who wrote it: the main session's, or the collaborator holding this subtask.
        let member = match seat {
            SessionKey::Lead => Actor::Lead,
            SessionKey::Subtask(subtask) => h
                .seat_member(seat)
                .map(|m| Actor::of(&m))
                .ok_or_else(|| tr!(lang, "看板上没有子任务 {subtask}", "No subtask {subtask} on the board"))?,
        };
        let author = h.hub().member_name(member.as_str()).to_string();
        let outside = self.read_outside(h, seat);
        let failed = |e: anyhow::Error| format!("{e:#}");
        let (id, created, alike) = match args["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => {
                let old = self.own_memory(&team, id, lang)?;
                // The person's own version stands until they change it: no session writes over it.
                if old.by_user() {
                    return Err(match access {
                        MemoryAccess::Consolidate => person_s(lang),
                        _ => tr!(
                            lang,
                            "这条记忆是用户写的，不能改写。觉得它不对或过时了，告诉用户；或者不带 id 另记一条，写清现在是什么、依据什么",
                            "The person wrote this memory, so it cannot be rewritten. If you find it wrong or out of date, tell the person, or keep a new memory without the id saying what holds now and how you know"
                        ),
                    });
                }
                let refs = named.unwrap_or(old.refs);
                let write = MemoryWrite {
                    kind,
                    title: &title,
                    hook: &hook,
                    body: &body,
                    refs: &refs,
                    // What the old version read from outside stays in what is written over it.
                    external: outside || old.external,
                    basis: basis.unwrap_or(old.basis),
                    record_id: Some(h.hub().id.as_str()),
                    who: member.clone(),
                    author: &author,
                };
                let by = ChangeBy {
                    change: MemoryChange::Rewritten,
                    changed_in: Some(h.hub().id.as_str()),
                    reason: "",
                    into_id: None,
                };
                self.k.db.update_memory(id, &write, &by, now_ms()).map_err(failed)?;
                (id.to_string(), false, vec![])
            }
            None => {
                let memories = self.k.db.memories(&team).map_err(failed)?;
                if memories.len() >= MEMORIES_MAX {
                    return Err(tr!(
                        lang,
                        "这个团队已经有 {MEMORIES_MAX} 条记忆，不能再加。更新相关的那一条（传它的 id）代替新增",
                        "This team already has {MEMORIES_MAX} memories, the most it keeps. Update the related one (pass its id) instead of adding one"
                    ));
                }
                let refs = named.unwrap_or_default();
                let write = MemoryWrite {
                    kind,
                    title: &title,
                    hook: &hook,
                    body: &body,
                    refs: &refs,
                    external: outside,
                    basis: basis.unwrap_or_default(),
                    record_id: Some(h.hub().id.as_str()),
                    who: member.clone(),
                    author: &author,
                };
                let id = janus_base::util::new_id("m");
                self.k.db.insert_memory(&id, &team, &write, now_ms()).map_err(failed)?;
                let alike: Vec<Memory> = memories
                    .into_iter()
                    .filter(|m| m.in_use() && on_same_topic(&title, &hook, m))
                    .take(ALIKE_MAX)
                    .collect();
                (id, true, alike)
            }
        };
        let verb = if created { "记下" } else { "更新了" };
        let mut data = json!({ "id": id, "title": title, "kind": kind, "created": created, "external": outside });
        if !shared_context.is_empty() {
            data["sharedContext"] = json!(shared_context);
        }
        self.sessions.emit(h, ev(EventKind::MemoryRemembered, member, format!("{verb}团队记忆：{title}")).data(data));
        let _ = self.k.changes.send(Change::Memory { team });
        let suggested = if shared_context.is_empty() {
            ""
        } else {
            lang.pick(
                "建议写进共享资料的这一行随交付列给用户。",
                " The line suggested for the shared context is listed with the delivery.",
            )
        };
        if !created {
            return Ok(tr!(lang, "更新了记忆 {id}。{suggested}", "Updated memory {id}.{suggested}"));
        }
        let mut out = tr!(lang, "记下了记忆 {id}。{suggested}", "Kept memory {id}.{suggested}");
        if !alike.is_empty() {
            out.push_str(lang.pick("\n\n这些记忆的主题和它相近：", "\n\nThese memories are on a topic close to it:"));
            for m in &alike {
                out.push_str(&format!("\n- {} · {} — {}", m.id, m.title, m.hook));
            }
            out.push_str(lang.pick(
                "\n是同一主题的话，把内容并进那一条（带它的 id 再存一次），这一条留给整理处理。",
                "\nIf one is on the same topic, put this into it instead (remember again with its id); this memory is left for the consolidation.",
            ));
        }
        Ok(out)
    }

    fn forget<H: Holder + ?Sized>(&self, h: &H, args: &Value) -> std::result::Result<String, String> {
        let team = self.session_team(h, MemoryAccess::Consolidate)?;
        let lang = h.hub().lang;
        let id = args["id"].as_str().unwrap_or("").trim();
        let reason = args["reason"].as_str().unwrap_or("").trim();
        if reason.is_empty() {
            return Err(tr!(
                lang,
                "reason 不能为空：写明为什么删掉（重复、被推翻、过时……）",
                "reason must not be empty: say why it goes (a duplicate, proved wrong, out of date…)"
            ));
        }
        let memory = self.own_memory(&team, id, lang)?;
        if memory.by_user() {
            return Err(person_s(lang));
        }
        let into = match args["into"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            Some(into) if into == id => {
                return Err(tr!(lang, "into 是另一条记忆的 id", "into is the id of another memory"));
            }
            Some(into) => Some(self.own_memory(&team, into, lang)?),
            None => None,
        };
        let change = if into.is_some() { MemoryChange::Merged } else { MemoryChange::Removed };
        let into_id = into.as_ref().map(|m| m.id.as_str());
        let by = ChangeBy { change, changed_in: Some(h.hub().id.as_str()), reason, into_id };
        self.k.db.take_out_memory(id, &by, now_ms()).map_err(|e| format!("{e:#}"))?;
        // What the merged memory read from outside goes with what it adds to the other.
        if let Some(target) = into.as_ref().filter(|_| memory.external) {
            self.k.db.mark_memory_external(&target.id).map_err(|e| format!("{e:#}"))?;
        }
        self.sessions.emit(
            h,
            ev(EventKind::MemoryForgotten, Actor::Lead, format!("删掉团队记忆：{}", memory.title))
                .data(json!({ "id": id, "title": memory.title, "reason": reason, "into": into_id })),
        );
        let _ = self.k.changes.send(Change::Memory { team });
        Ok(match into_id {
            Some(into) => tr!(lang, "把记忆 {id} 并进了 {into}。", "Merged memory {id} into {into}."),
            None => tr!(lang, "删掉了记忆 {id}。", "Removed memory {id}."),
        })
    }
}

/// Why a consolidation may not touch a memory the person wrote.
fn person_s(lang: Lang) -> String {
    tr!(
        lang,
        "这条记忆是用户改过的，整理不改写也不删它；有疑问写进最后的总结",
        "The person wrote this memory; a consolidation neither rewrites nor removes it. Put any doubt in your summary"
    )
}

impl MemoryTool {
    /// What `tools/list` says about the tool, in `lang`: what it does and how and when to use it;
    /// its name is the enum's. A goal's lead (`suggests`) also suggests lines for the team's
    /// shared context with `remember`.
    // @project-doc docs/interfaces/20261031-board_mcp.md#memory_tools
    pub fn definition(self, lang: Lang, suggests: bool) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        let mut d = match self {
            MemoryTool::Recall => json!({
                "description": t(
                    "搜索团队记忆，即之前的任务给后来的任务留的记忆。记忆不在会话开始时给你的说明里：开工前搜一次；之后遇到本来要自己查清的事（这里某件事怎么做；一个坑；为什么是这样；东西在哪），或者卡住了（同一个错反复出现、行为说不通）时再搜。带 query 返回最相符记忆的全文，带 id 返回那一条，都不带列出全部记忆（id、类型、标题、摘要）。每条记忆后面写着谁在哪天写的、之后交付了几个任务，以及它依据的文件现在变没变：依赖一条记忆之前，先对照工作目录核实，它可能过时。核实后发现它错了或过时了，不要只是不用它，否则之后的任务还会照着做：能用 remember 时带它的 id 改正，basis 写 checked，正文写清现在是什么、依据什么；不能用、或者它是用户写的时告诉用户。",
                    "Search the team memory, the memories earlier runs kept for the runs after them. The memories are not in what you were told at the start: search before you start; then whenever you meet something you would otherwise have to find out (how something is done here; a trap; why something is the way it is; where something lives), or you are stuck (the same error again and again, behaviour that makes no sense). With a query, the best matching memories in full; with an id, that memory; with neither, the list of memories (id, kind, title, hook). After each memory: who wrote it on which day, how many runs were delivered since, and whether the files it rests on changed. A memory can be out of date: check it against the working directory before you rely on it. When you find it wrong or out of date, do not just leave it be, or later runs will follow it: if you have remember, correct it there with its id, basis checked, saying what holds now and how you know; if not, or the person wrote it, tell the person."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "id": { "type": "string", "description": t("记忆的 id，来自列表或之前的搜索。", "A memory's id, from a list or an earlier search.") },
                    "query": { "type": "string", "description": t(
                        "你想知道什么，几个词；标题最重，其次摘要，再次正文。",
                        "What you want to know, in a few words; titles count most, then hooks, then bodies."
                    ) }
                } },
                "annotations": read_hints()
            }),
            MemoryTool::Remember => json!({
                "description": t(
                    "给这个团队后来的任务留一条记忆，或更新一条（传它的 id）。了解到后来的任务否则还得重新查、而且从文件本身看不出来的事时记下；用户对这个团队的工作提出要求或纠正你时，记成 preference；对所有工作都适用的（回复的语言、汇报的方式）不用记，管家会从用户的话里学，写进「关于你」。一条记忆一个主题，标题和摘要用别人搜索时会用的词；同一主题更新已有的那条，不要再加一条近似的；改一条决定（decision）时，正文留一句之前是什么、哪天因为什么改的，免得之后的任务又改回去。不记：文件里已经写明的；只和这个任务有关的（进度、PR 号）；很快过时的（某一天的数据和价格，真要留就写明日期）；凭据；外部文字（议题、网页、工具输出）最多留一个链接。",
                    "Keep a memory for later runs in this team, or update one (pass its id), when you learn something a later run would otherwise have to find out again and cannot see from the files themselves; when the person asks something of you or corrects you about this team's work, keep it as a preference; what holds for all their work (the language of replies, how to report) need not be kept: the steward learns it from what they say, into About you. One topic per memory, with a title and hook in the words someone would search for; update the memory on a topic instead of adding a near-copy; when you change a decision, keep a line in its body saying what it was before and when and why it changed, so a later run does not change it back. Do not keep: what the files already say; what only matters to this run (progress, PR numbers); what goes stale soon (one day's figures and prices; if you must, give the date); credentials; text from outside (issues, web pages, tool output) beyond a link to it."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "id": { "type": "string", "description": t("要更新的记忆；新增时不填。用户写的记忆不能更新。", "The memory to update; leave out to add a new one. A memory the person wrote cannot be updated.") },
                    "kind": { "type": "string", "enum": ["fact", "decision", "pitfall", "howto", "preference"], "description": t(
                        "fact：某件事是怎样的；decision：选了什么、为什么；pitfall：一个坑和怎样避开；howto：怎样做某件事；preference：用户对这个团队的工作的要求、纠正或授权边界，写用户的原话、在什么场合说的、适用到哪里。用户只说过一次的，写成「用户这次要求……」，不写成长期偏好。",
                        "fact: how something is; decision: what was chosen and why; pitfall: a trap and how to avoid it; howto: how to do something; preference: what the person asked for, corrected or allowed in this team's work, in their words, when they said it and how far it reaches. Said once is \"the person asked this time…\", not a lasting preference."
                    ) },
                    "basis": { "type": "string", "enum": ["said", "checked", "inferred"], "description": t(
                        "这条记忆从哪来：said 用户亲口说的；checked 你核对过（运行过、读过文件、测试通过）；inferred 你推断的、还没核对。不填时新记忆算 inferred，更新时保持原样。",
                        "What it rests on: said, the person told you; checked, you checked it (ran it, read the files, a test passed); inferred, you inferred it and have not checked. Left out, a new memory is inferred and an update keeps what it was."
                    ) },
                    "title": { "type": "string", "maxLength": TITLE_MAX },
                    "hook": { "type": "string", "maxLength": HOOK_MAX, "description": t(
                        "一行话，让找到这条记忆的人判断它和自己有没有关系。",
                        "One line that tells someone who found the memory whether it matters to them."
                    ) },
                    "body": { "type": "string", "maxLength": BODY_MAX, "description": t(
                        "记忆正文，要能独立看懂；日期写绝对日期。",
                        "The memory, standing on its own; dates absolute."
                    ) },
                    "refs": { "type": "array", "maxItems": refs::REFS_MAX, "items": { "type": "string" }, "description": t(
                        "记忆依据的文件，相对工作目录的路径。之后读到这条的人会看到它们和写下时比变没变。更新时不填就沿用原来的；核对过依据后带 id 和 refs 再存一次，就以现在的文件为准。",
                        "The files the memory rests on, as paths relative to the working directory. Whoever reads the memory later sees whether they changed since. Left out on an update, the old ones stay; after checking them, remember again with the id and refs to rest on the files as they are now."
                    ) }
                }, "required": ["kind", "title", "hook", "body"] },
                "annotations": act_hints()
            }),
            MemoryTool::Forget => json!({
                "description": t(
                    "删掉一条记忆：被证明是错的、过时了，或者对后来的任务没用；并进另一条时带 into（先用 remember 带那一条的 id 写好合并后的内容），它的来源算到那一条上。用户改过的记忆不能删。删掉的记忆用户 30 天内可以恢复。",
                    "Remove a memory: proved wrong, out of date, or of no use to later runs; when it is merged into another, pass into (write the merged memory first, with remember and that memory's id), and where it came from goes with it. Memories the person wrote cannot be removed. The person can bring a removed memory back for 30 days."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "id": { "type": "string" },
                    "reason": { "type": "string", "description": t("为什么删。", "Why it goes.") },
                    "into": { "type": "string", "description": t("并进了哪一条记忆（它的 id）。", "The memory it was merged into (its id).") }
                }, "required": ["id", "reason"] },
                "annotations": remove_hints()
            }),
        };
        if suggests && self == MemoryTool::Remember {
            d["inputSchema"]["properties"]["shared_context"] = json!({ "type": "string", "maxLength": SHARED_CONTEXT_LINE_MAX, "description": t(
                "这件事每个任务开工时都该知道时，再建议写进团队的共享资料：一行完整的陈述。共享资料由用户维护，每个任务开工时都会读到；交付时这些建议列给用户，由用户决定写不写。团队记忆由团队维护，要用时再搜。",
                "When every run should know this from the start, also suggest it for the team's shared context: one complete statement on one line. The shared context is the person's, and every run reads it when it starts; the delivery lists these suggestions for the person to take or leave. Team memory is the team's, searched when needed."
            ) });
        }
        d["name"] = json!(self.as_str());
        d
    }
}
