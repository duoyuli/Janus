//! The memory tools on the `janus` server: `recall` and `remember` for every session of a
//! workspace, `forget` for the consolidation; what each one does and how its description tells an
//! agent to use it.
// @project-doc docs/interfaces/20261031-board_mcp.md#memory_tools

use super::*;
use crate::db::{ChangeBy, MemoryChange, MemoryWrite, NoteRef};

/// How many notes on the same topic a new note is pointed at.
const ALIKE_MAX: usize = 3;

impl App {
    /// One of the memory tools, called by the session `seat` with `access` to the notes.
    pub(in crate::orchestrator) fn memory_tool(
        &self,
        run: &Run,
        seat: &SessionKey,
        access: MemoryAccess,
        tool: MemoryTool,
        args: &Value,
    ) -> std::result::Result<String, String> {
        match tool {
            MemoryTool::Recall => self.recall(run, seat, access, args),
            MemoryTool::Remember => self.remember(run, seat, access, args),
            MemoryTool::Forget => self.forget(run, args),
        }
    }

    /// The workspace of a session's run, or why it has no team memory.
    fn session_workspace(&self, run: &Run) -> std::result::Result<String, String> {
        self.run_workspace(&run.id).ok_or_else(|| {
            tr!(
                run.lang,
                "这个会话不属于任何工作区，没有团队记忆",
                "This session belongs to no workspace, so it has no team memory"
            )
        })
    }

    /// A note of this session's workspace; a note of another workspace is as good as missing.
    fn own_note(&self, workspace: &str, id: &str, lang: Lang) -> std::result::Result<Memory, String> {
        match self.db.memory(id).map_err(|e| format!("{e:#}"))? {
            Some(m) if m.workspace == workspace => Ok(m),
            _ => Err(tr!(lang, "这个工作区没有笔记 {id}", "This workspace has no note {id}")),
        }
    }

    /// Where the files a session's notes rest on are: its run's working directory, or for a
    /// consolidation (which works in a scratch directory of its own) the workspace's folder.
    fn refs_root(&self, run: &Run, workspace: &str) -> PathBuf {
        match run.kind {
            RunKind::Consolidation => {
                crate::config::logged(self.find_workspace(workspace), "reading a consolidation's workspace")
                    .flatten()
                    .map(|w| PathBuf::from(w.path))
                    .unwrap_or_default()
            }
            _ => run.cwd.clone(),
        }
    }

    /// Whether session `seat` read outside content before now: fetched a web page or searched the
    /// web, or called a library MCP tool. Commands it ran and files it read are not told apart.
    /// Not knowing counts as having read it: the mark only has the note checked before it is kept.
    // @project-doc docs/domains/20261123-team_memory.md#memory_external
    fn read_outside(&self, run: &Run, seat: &SessionKey) -> bool {
        let mine = |e: &crate::db::Event| match seat {
            SessionKey::Lead => e.task.is_none(),
            SessionKey::Task(id) => e.task.as_deref() == Some(id.as_str()),
        };
        let read = |kind| crate::config::logged(self.db.events_of(&run.id, kind, 0), "reading what a session read");
        let (Some(calls), Some(routed)) = (read(EventKind::ToolCall), read(EventKind::McpRouted)) else {
            return true;
        };
        calls.iter().any(|e| mine(e) && e.data.as_ref().is_some_and(|d| d["tool"] == "fetch"))
            || routed.iter().any(mine)
    }

    /// Read the team memory: a note in full by id; the notes that match a query best, in full; or,
    /// with neither, the list of notes. A working session never finds a cancelled run's notes, and
    /// the notes it is handed in full are on record (`memory.recalled`). Each note in full comes
    /// with who wrote it when, where it first came from, the files it rests on as they are now, and
    /// whether its writer had read outside content.
    fn recall(
        &self,
        run: &Run,
        seat: &SessionKey,
        access: MemoryAccess,
        args: &Value,
    ) -> std::result::Result<String, String> {
        let workspace = self.session_workspace(run)?;
        let lang = run.lang;
        let facts = self.note_facts(&workspace).map_err(|e| format!("{e:#}"))?;
        let (root, now) = (self.refs_root(run, &workspace), now_ms());
        let full = |m: &Memory| {
            let mut about = facts.written(m, lang, now);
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
        // What a working session was handed, for how often each note is of use.
        let handed = |ids: Vec<&str>, what: String| {
            if access == MemoryAccess::Write && !ids.is_empty() {
                let e = ev(EventKind::MemoryRecalled, seat.who(), what).data(json!({ "ids": ids }));
                self.emit(run, e.in_session(seat));
            }
        };
        if let Some(id) = args["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            let m = self.own_note(&workspace, id, lang)?;
            handed(vec![&m.id], format!("读团队记忆：{}", m.title));
            return Ok(full(&m));
        }
        let notes: Vec<Memory> = self
            .db
            .memories(&workspace)
            .map_err(|e| format!("{e:#}"))?
            .into_iter()
            .filter(|m| access == MemoryAccess::Consolidate || m.in_use())
            .collect();
        let query = args["query"].as_str().unwrap_or("").trim();
        if query.is_empty() {
            if notes.is_empty() {
                return Ok(tr!(lang, "这个工作区还没有笔记。", "This workspace has no notes yet."));
            }
            let n = notes.len();
            let mut out = tr!(lang, "共 {n} 条笔记，最近修改的在前：", "{n} notes, most recently changed first:");
            for m in notes.iter().take(LIST_MAX) {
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
        let terms = search_terms(query);
        let mut found: Vec<(usize, &Memory)> =
            notes.iter().map(|m| (relevance(m, &terms), m)).filter(|(score, _)| *score > 0).collect();
        // Best match first; among equals, the most recently changed (the order notes come in).
        found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        found.truncate(FOUND_MAX);
        if found.is_empty() {
            return Ok(tr!(
                lang,
                "没有和「{query}」相关的笔记。换个说法再搜，或者不带参数列出全部笔记。",
                "No notes match \"{query}\". Search again in other words, or list all notes with no arguments."
            ));
        }
        handed(found.iter().map(|(_, m)| m.id.as_str()).collect(), format!("检索团队记忆：{}", clip(query, 60)));
        Ok(found.iter().map(|(_, m)| full(m)).collect::<Vec<_>>().join("\n\n---\n\n"))
    }

    fn remember(
        &self,
        run: &Run,
        seat: &SessionKey,
        access: MemoryAccess,
        args: &Value,
    ) -> std::result::Result<String, String> {
        let workspace = self.session_workspace(run)?;
        let lang = run.lang;
        let field = |k: &str| args[k].as_str().unwrap_or("").trim().to_string();
        let (title, hook, body) = (field("title"), field("hook"), field("body"));
        // A line a goal's lead suggests for the shared context; no other session has the field.
        let shared_context = if *seat == SessionKey::Lead && run.kind == RunKind::Goal {
            field("shared_context")
        } else {
            String::new()
        };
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
        if crate::text::looks_secret(&format!("{title}\n{hook}\n{body}\n{shared_context}")) {
            return Err(tr!(
                lang,
                "笔记里像是有凭据（密钥、令牌）。团队记忆不保存凭据，去掉后再记",
                "The note looks like it holds a credential (a key or token). Team memory keeps no credentials: take it out and try again"
            ));
        }
        let named: Option<Vec<NoteRef>> = match &args["refs"] {
            Value::Null => None,
            Value::Array(paths) => {
                let paths: Vec<String> = paths.iter().filter_map(|p| p.as_str().map(str::to_owned)).collect();
                Some(refs::take(&self.refs_root(run, &workspace), &paths, lang)?)
            }
            _ => return Err(tr!(lang, "refs 是文件路径的列表", "refs is a list of file paths")),
        };
        // The member who wrote it: the main session's, or the collaborator holding this task.
        let member = match seat {
            SessionKey::Lead => "lead".to_string(),
            SessionKey::Task(task) => run
                .st
                .lock()
                .unwrap()
                .tasks
                .iter()
                .find(|t| t.def.id == *task)
                .map(|t| t.agent.clone())
                .ok_or_else(|| tr!(lang, "看板上没有子任务 {task}", "No subtask {task} on the board"))?,
        };
        let author = run.member_name(&member).to_string();
        let outside = self.read_outside(run, seat);
        let failed = |e: anyhow::Error| format!("{e:#}");
        let (id, created, alike) = match args["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => {
                let old = self.own_note(&workspace, id, lang)?;
                if access == MemoryAccess::Consolidate && old.by_user() {
                    return Err(person_s(lang));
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
                    run: Some(&run.id),
                    who: &member,
                    author: &author,
                };
                let by = ChangeBy { change: MemoryChange::Rewritten, run: Some(&run.id), reason: "", into: None };
                self.db.update_memory(id, &write, &by, now_ms()).map_err(failed)?;
                (id.to_string(), false, vec![])
            }
            None => {
                let notes = self.db.memories(&workspace).map_err(failed)?;
                if notes.len() >= NOTES_MAX {
                    return Err(tr!(
                        lang,
                        "这个工作区已经有 {NOTES_MAX} 条笔记，不能再加。更新相关的那一条（传它的 id）代替新增",
                        "This workspace already has {NOTES_MAX} notes, the most it keeps. Update the related one (pass its id) instead of adding one"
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
                    run: Some(&run.id),
                    who: &member,
                    author: &author,
                };
                let id = crate::util::new_id("m");
                self.db.insert_memory(&id, &workspace, &write, now_ms()).map_err(failed)?;
                let alike: Vec<Memory> = notes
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
        self.emit(run, ev(EventKind::MemorySaved, &member, format!("{verb}团队记忆：{title}")).data(data));
        let _ = self.changes.send(Change::Memory { workspace });
        let suggested = if shared_context.is_empty() {
            ""
        } else {
            lang.pick(
                "建议写进共享资料的这一行随交付列给用户。",
                " The line suggested for the shared material is listed with the delivery.",
            )
        };
        if !created {
            return Ok(tr!(lang, "更新了笔记 {id}。{suggested}", "Updated note {id}.{suggested}"));
        }
        let mut out = tr!(lang, "记下笔记 {id}。{suggested}", "Kept note {id}.{suggested}");
        if !alike.is_empty() {
            out.push_str(lang.pick("\n\n这些笔记的主题和它相近：", "\n\nThese notes are on a topic close to it:"));
            for m in &alike {
                out.push_str(&format!("\n- {} · {} — {}", m.id, m.title, m.hook));
            }
            out.push_str(lang.pick(
                "\n是同一主题的话，把内容并进那一条（带它的 id 再存一次），这一条留给整理处理。",
                "\nIf one is on the same topic, put this into it instead (remember again with its id); this note is left for the consolidation.",
            ));
        }
        Ok(out)
    }

    fn forget(&self, run: &Run, args: &Value) -> std::result::Result<String, String> {
        let workspace = self.session_workspace(run)?;
        let lang = run.lang;
        let id = args["id"].as_str().unwrap_or("").trim();
        let reason = args["reason"].as_str().unwrap_or("").trim();
        if reason.is_empty() {
            return Err(tr!(
                lang,
                "reason 不能为空：写明为什么删掉（重复、被推翻、过时……）",
                "reason must not be empty: say why it goes (a duplicate, proved wrong, out of date…)"
            ));
        }
        let note = self.own_note(&workspace, id, lang)?;
        if note.by_user() {
            return Err(person_s(lang));
        }
        let into = match args["into"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            Some(into) if into == id => {
                return Err(tr!(lang, "into 是另一条笔记的 id", "into is the id of another note"));
            }
            Some(into) => Some(self.own_note(&workspace, into, lang)?),
            None => None,
        };
        let change = if into.is_some() { MemoryChange::Merged } else { MemoryChange::Removed };
        let into_id = into.as_ref().map(|m| m.id.as_str());
        let by = ChangeBy { change, run: Some(&run.id), reason, into: into_id };
        self.db.take_out_memory(id, &by, now_ms()).map_err(|e| format!("{e:#}"))?;
        // What the merged note read from outside goes with what it adds to the other.
        if let Some(target) = into.as_ref().filter(|_| note.external) {
            self.db.mark_memory_external(&target.id).map_err(|e| format!("{e:#}"))?;
        }
        self.emit(
            run,
            ev(EventKind::MemoryForgotten, "lead", format!("删掉团队记忆：{}", note.title))
                .data(json!({ "id": id, "title": note.title, "reason": reason, "into": into_id })),
        );
        let _ = self.changes.send(Change::Memory { workspace });
        Ok(match into_id {
            Some(into) => tr!(lang, "把笔记 {id} 并进了 {into}。", "Merged note {id} into {into}."),
            None => tr!(lang, "删掉了笔记 {id}。", "Removed note {id}."),
        })
    }
}

/// Why a consolidation may not touch a note the person wrote.
fn person_s(lang: Lang) -> String {
    tr!(
        lang,
        "这条笔记是用户改过的，整理不改写也不删它；有疑问写进最后的总结",
        "The person wrote this note; a consolidation neither rewrites nor removes it. Put any doubt in your summary"
    )
}

impl MemoryTool {
    /// What `tools/list` says about the tool, in `lang`: what it does and how and when to use it;
    /// its name is the enum's. A goal's lead (`suggests`) also suggests lines for the workspace's
    /// shared context with `remember`.
    // @project-doc docs/interfaces/20261031-board_mcp.md#memory_tools
    pub(in crate::orchestrator) fn definition(self, lang: Lang, suggests: bool) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        let mut d = match self {
            MemoryTool::Recall => json!({
                "description": t(
                    "搜索工作区的团队记忆，即之前的任务给后来的任务留的笔记。笔记不在你的指令里：开工前搜一次；之后遇到本来要自己查清的事（这里某件事怎么做；一个坑；为什么是这样；东西在哪），或者卡住了（同一个错反复出现、行为说不通）时再搜。带 query 返回最相符笔记的全文，带 id 返回那一条，都不带列出全部笔记（id、类型、标题、摘要）。每条笔记后面写着谁在哪天写的、之后交付了几个任务，以及它依据的文件现在变没变：依赖一条笔记之前，先对照工作目录核实，它可能过时。",
                    "Search the workspace's team memory, the notes earlier runs kept for the runs after them. The notes are not in your instructions: search before you start; then whenever you meet something you would otherwise have to find out (how something is done here; a trap; why something is the way it is; where something lives), or you are stuck (the same error again and again, behaviour that makes no sense). With a query, the best matching notes in full; with an id, that note; with neither, the list of notes (id, kind, title, hook). After each note: who wrote it on which day, how many runs were delivered since, and whether the files it rests on changed. A note can be out of date: check it against the working directory before you rely on it."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "id": { "type": "string", "description": t("笔记的 id，来自列表或之前的搜索。", "A note's id, from a list or an earlier search.") },
                    "query": { "type": "string", "description": t(
                        "你想知道什么，几个词；标题最重，其次摘要，再次正文。",
                        "What you want to know, in a few words; titles count most, then hooks, then bodies."
                    ) }
                } },
                "annotations": board_read()
            }),
            MemoryTool::Remember => json!({
                "description": t(
                    "给这个工作区后来的任务留一条笔记，或更新一条（传它的 id）。了解到后来的任务否则还得重新查、而且从文件本身看不出来的事时记下；用户提出要求或纠正你时，记成 preference。一条笔记一个主题，标题和摘要用别人搜索时会用的词；同一主题更新已有的那条，不要再加一条近似的。不记：文件里已经写明的；只和这个任务有关的（进度、PR 号）；很快过时的（某一天的数据和价格，真要留就写明日期）；凭据；外部文字（议题、网页、工具输出）最多留一个链接。",
                    "Keep a note for later runs in this workspace, or update one (pass its id), when you learn something a later run would otherwise have to find out again and cannot see from the files themselves; when the person asks something of you or corrects you, keep it as a preference. One topic per note, with a title and hook in the words someone would search for; update the note on a topic instead of adding a near-copy. Do not keep: what the files already say; what only matters to this run (progress, PR numbers); what goes stale soon (one day's figures and prices; if you must, give the date); credentials; text from outside (issues, web pages, tool output) beyond a link to it."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "id": { "type": "string", "description": t("要更新的笔记；新增时不填。", "The note to update; leave out to add a new one.") },
                    "kind": { "type": "string", "enum": ["fact", "decision", "pitfall", "howto", "preference"], "description": t(
                        "fact：某件事是怎样的；decision：选了什么、为什么；pitfall：一个坑和怎样避开；howto：怎样做某件事；preference：用户的要求、纠正或授权边界，写用户的原话、在什么场合说的、适用到哪里。用户只说过一次的，写成「用户这次要求……」，不写成长期偏好。",
                        "fact: how something is; decision: what was chosen and why; pitfall: a trap and how to avoid it; howto: how to do something; preference: what the person asked for, corrected or allowed, in their words, when they said it and how far it reaches. Said once is \"the person asked this time…\", not a lasting preference."
                    ) },
                    "title": { "type": "string", "maxLength": TITLE_MAX },
                    "hook": { "type": "string", "maxLength": HOOK_MAX, "description": t(
                        "一行话，让找到这条笔记的人判断它和自己有没有关系。",
                        "One line that tells someone who found the note whether it matters to them."
                    ) },
                    "body": { "type": "string", "maxLength": BODY_MAX, "description": t(
                        "笔记正文，要能独立看懂；日期写绝对日期。",
                        "The note, standing on its own; dates absolute."
                    ) },
                    "refs": { "type": "array", "maxItems": refs::REFS_MAX, "items": { "type": "string" }, "description": t(
                        "笔记依据的文件，相对工作目录的路径。之后读到这条的人会看到它们和写下时比变没变。更新时不填就沿用原来的；核对过依据后带 id 和 refs 再存一次，就以现在的文件为准。",
                        "The files the note rests on, as paths relative to the working directory. Whoever reads the note later sees whether they changed since. Left out on an update, the old ones stay; after checking them, remember again with the id and refs to rest on the files as they are now."
                    ) }
                }, "required": ["kind", "title", "hook", "body"] },
                "annotations": board_act()
            }),
            MemoryTool::Forget => json!({
                "description": t(
                    "删掉一条笔记：被证明是错的、过时了，或者对后来的任务没用；并进另一条时带 into（先用 remember 带那一条的 id 写好合并后的内容），它的来源算到那一条上。用户改过的笔记不能删。删掉的笔记用户 30 天内可以恢复。",
                    "Remove a note: proved wrong, out of date, or of no use to later runs; when it is merged into another, pass into (write the merged note first, with remember and that note's id), and where it came from goes with it. Notes the person wrote cannot be removed. The person can bring a removed note back for 30 days."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "id": { "type": "string" },
                    "reason": { "type": "string", "description": t("为什么删。", "Why it goes.") },
                    "into": { "type": "string", "description": t("并进了哪一条笔记（它的 id）。", "The note it was merged into (its id).") }
                }, "required": ["id", "reason"] },
                "annotations": board_remove()
            }),
        };
        if suggests && self == MemoryTool::Remember {
            d["inputSchema"]["properties"]["shared_context"] = json!({ "type": "string", "maxLength": SHARED_CONTEXT_LINE_MAX, "description": t(
                "这件事每个任务开工时都该知道时，再建议写进工作区的共享资料：一行完整的陈述。共享资料由用户维护，每个任务开工时都会读到；交付时这些建议列给用户，由用户决定写不写。团队记忆由团队维护，要用时再搜。",
                "When every run should know this from the start, also suggest it for the workspace's shared material: one complete statement on one line. The shared material is the person's, and every run reads it when it starts; the delivery lists these suggestions for the person to take or leave. Team memory is the team's, searched when needed."
            ) });
        }
        d["name"] = json!(self.as_str());
        d
    }
}
