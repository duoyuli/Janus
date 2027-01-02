//! The library's skills and MCP servers as the steward's conversation reaches them, the same two
//! routes a run's sessions have, as tools of its own: the MCP router's `find_tools`, `call_tool`
//! and `run_code` (`janus_session::router`), served the library as it is now; and
//! `find_skills`, `read_skill` in place of the `janus-skill-router` catalog a session reads as files,
//! since the steward has no files of its own to read. Only the conversation's agent has them
//! (`Job::may_use`), and always, once the person consented. A tool behind the router runs as soon as
//! it is called: each call goes in the activity under the reply (`UsedLog`) before it is made,
//! and nothing of it can be undone.

use crate::Steward;
use crate::agent::tools::{Tool, note_call, tool};
use crate::agent::work::Wake;
use crate::store::activity::{Activity, ActivityData, UsedLog, UsedTool};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_library::skill::router::Entry;
use janus_library::store::LibraryDb;
use janus_library::{Resource, ResourceKind};
use janus_session::Sessions;
use janus_session::router::{McpRouter, Reach, Routed};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

/// How much of what a tool, a script or a skill's file gave back the model reads.
const ANSWER_MAX: usize = 40_000;
/// The most skills `find_skills` lists for some words.
const FOUND_MAX: usize = 20;

/// The steward reaching the router: the whole library as it is now, its servers working in a
/// directory of its own and logging beside the sidecar's log, each call noted in the activity (`note`).
struct StewardReach {
    app: Arc<Steward>,
    lang: Lang,
    work: PathBuf,
    /// What one call of the agent's ran so far: its row in the activity, once it ran anything.
    used: Mutex<Activity>,
}

impl StewardReach {
    /// Note in the activity that `tool` ran once more, `change` saying how that stands: the row is
    /// written before its first tool runs, and again with each.
    fn note(&self, tool: &Routed, change: impl FnOnce(&mut UsedTool)) -> Result<bool> {
        let mut row = self.used.lock().unwrap();
        let ActivityData::Used(log) = &mut row.data else { return Ok(false) };
        let first = log.tools.is_empty();
        let (server, name) = (&tool.item.name, &tool.tool);
        let i = log.tools.iter().position(|u| u.server == *server && u.tool == *name).unwrap_or_else(|| {
            log.tools.push(UsedTool { server: server.clone(), tool: name.clone(), count: 0, failed: 0, open: 0 });
            log.tools.len() - 1
        });
        change(&mut log.tools[i]);
        note_call(&self.app, &row, first)
    }
}

impl Reach for StewardReach {
    fn router(&self) -> &Arc<McpRouter> {
        &self.app.state.router
    }

    fn lang(&self) -> Lang {
        self.lang
    }

    fn resources(&self, s: &Sessions) -> Vec<Resource> {
        s.library.items().unwrap_or_else(|e| {
            janus_base::config::log(format!("管家读不出资源库：{e:#}"));
            vec![]
        })
    }

    fn workdir(&self) -> PathBuf {
        self.work.clone()
    }

    fn server_log(&self, s: &Sessions, server: &str) -> Result<std::fs::File> {
        janus_base::util::open_log(&s.k.cfg.layout.steward_server_log(server))
    }

    /// On record before it runs: were Janus stopped meanwhile, whoever goes on would otherwise run it
    /// again. One that cannot be noted does not run.
    fn routing(&self, _s: &Sessions, tool: &Routed) -> Result<()> {
        let noted = self.note(tool, |u| {
            u.count += 1;
            u.open += 1;
        })?;
        anyhow::ensure!(noted, tr!(self.lang, "对话已经结束，没有运行", "The conversation has ended; it did not run"));
        Ok(())
    }

    fn routed(&self, _s: &Sessions, tool: &Routed, _ms: i64, error: Option<String>) {
        let noted = self.note(tool, |u| {
            u.open -= 1;
            u.failed += usize::from(error.is_some());
        });
        janus_base::config::logged(noted, "how a library tool ended not noted");
    }
}

/// The skill tools, as the model reads them: `find_skills` naming the skills the library holds.
fn skill_definitions(entries: &[Entry], l: Lang) -> Vec<Value> {
    let n = entries.len();
    let head = tr!(
        l,
        "列出 Janus 资源库的 {n} 个 Skill（做某类事的方法）。用户要做的事可能有现成做法时先查，有相符的就用 read_skill 读它照着做；没有相符的就不用。words 只列描述里有这些词的，中英文和同义词都可以试。包括：",
        "List the {n} skills (ways to do a kind of task) in the Janus library. When what the person asks may have a ready way, look here first; read the one that fits with read_skill and follow it, or use none. `words` keeps those whose description has them; try English, other languages and synonyms. Includes: "
    );
    vec![
        tool(
            Tool::FindSkills,
            janus_library::skill::router::named(head, entries, l),
            json!({ "words": { "type": "string", "description": tr!(l, "空格分开的词", "Words separated by spaces") } }),
            &[],
        ),
        tool(
            Tool::ReadSkill,
            tr!(
                l,
                "读资源库一个 Skill 的 SKILL.md，以及它列出的其他文件（file 写相对 Skill 目录的路径）。Skill 里要运行的命令用 shell 运行；带代码的 Skill 用 run_code 调用。",
                "Read a library skill's SKILL.md, or another of its files (`file`, a path within the skill's folder). Run the commands it gives with shell; a skill with code runs in run_code."
            ),
            json!({
                "name": { "type": "string" },
                "file": { "type": "string", "description": tr!(l, "不写就是 SKILL.md", "SKILL.md when left out") },
            }),
            &["name"],
        ),
    ]
}

/// What the router gave back (MCP content), as the text the sidecar hands the model, and whether
/// it is an error.
fn answer_text(v: &Value) -> (String, bool) {
    let mut parts: Vec<String> = v["content"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| match c["type"].as_str() {
            Some("text") => c["text"].as_str().unwrap_or_default().to_string(),
            Some(other) => format!("[{other}]"),
            None => String::new(),
        })
        .filter(|t| !t.is_empty())
        .collect();
    if parts.is_empty()
        && let Some(s) = v.get("structuredContent")
    {
        parts.push(s.to_string());
    }
    (janus_base::text::clip(&parts.join("\n"), ANSWER_MAX), v["isError"] == true)
}

impl Steward {
    /// The steward reaching the router, in `l`: what runs by it is noted under message `by`, as run from
    /// a script when `code`.
    fn steward_reach(self: &Arc<Self>, by: Option<String>, code: bool, l: Lang) -> Result<Arc<StewardReach>> {
        let work = self.k.cfg.layout.steward_servers_work();
        std::fs::create_dir_all(&work)?;
        let used = Activity::new(ActivityData::Used(UsedLog { tools: vec![], code }), by, now_ms());
        Ok(Arc::new(StewardReach { app: self.clone(), lang: l, work, used: Mutex::new(used) }))
    }

    /// The library's skills, most read in runs first, then by name, each with what the catalog
    /// says of it.
    fn steward_skills(&self) -> Result<Vec<(Resource, Entry)>> {
        let uses = self.k.db.skill_uses()?;
        let mut out = vec![];
        for item in self.library.items()?.into_iter().filter(|i| i.kind() == ResourceKind::Skill) {
            let md = self.library.skill_text(&item).unwrap_or_default();
            let entry = Entry { code: self.library.skill_code(&item).is_some(), ..Entry::read(&item, &md) };
            out.push((uses.get(&item.id).map_or(0, |(n, _)| *n), item, entry));
        }
        out.sort_by(|(a_uses, _, a), (b_uses, _, b)| {
            janus_library::skill::list::by_use((*a_uses, &a.name), (*b_uses, &b.name))
        });
        Ok(out.into_iter().map(|(_, item, entry)| (item, entry)).collect())
    }

    /// The library's tools for the conversation's agent: the router's, while the library has an
    /// MCP server; the skills', while it has a skill.
    pub(crate) async fn library_definitions(self: &Arc<Self>, l: Lang) -> Result<Vec<Value>> {
        let items = self.library.items()?;
        let mut out = vec![];
        if items.iter().any(|i| i.kind() == ResourceKind::Mcp) {
            let who = self.steward_reach(None, false, l)?;
            out.extend(self.sessions.router_tools(&who).await.into_iter().map(
                |t| json!({ "name": t["name"], "description": t["description"], "parameters": t["inputSchema"] }),
            ));
        }
        if items.iter().any(|i| i.kind() == ResourceKind::Skill) {
            let entries: Vec<Entry> = self.steward_skills()?.into_iter().map(|(_, e)| e).collect();
            out.extend(skill_definitions(&entries, l));
        }
        Ok(out)
    }

    /// Answer one of the library's tools for `wake`. A call through the router can be stopped
    /// with the conversation (cleared, consent withdrawn); what it called is logged under the
    /// reply.
    pub(crate) async fn library_tool(
        self: &Arc<Self>,
        wake: &Wake,
        tool: Tool,
        args: &Value,
        l: Lang,
    ) -> Result<(String, bool)> {
        match tool {
            Tool::FindSkills => return Ok((self.find_skills(args, l)?, false)),
            Tool::ReadSkill => return Ok((self.read_skill(args, l)?, false)),
            _ => {}
        }
        let stops = &self.state.talking.stops;
        if stops.stopped(wake.era) {
            bail!(tr!(l, "对话已经结束，没有运行", "The conversation has ended; it did not run"));
        }
        let who = self.steward_reach(wake.by.clone(), tool == Tool::RunCode, l)?;
        let stop = CancellationToken::new();
        let work = async {
            match tool {
                Tool::FindTools => Ok(self.sessions.find_routed(&who, args).await),
                Tool::Call => Ok(self.sessions.call_named(&who, args, &stop).await),
                Tool::RunCode => Ok(self.sessions.run_code(&who, args, &stop).await),
                other => Err(anyhow::anyhow!("没有这个工具：{other}")),
            }
        };
        tokio::pin!(work);
        let ended = stops.wait(wake.era);
        tokio::pin!(ended);
        let answer = loop {
            tokio::select! {
                answer = &mut work => break answer?,
                () = &mut ended, if !stop.is_cancelled() => stop.cancel(),
            }
        };
        Ok(answer_text(&answer))
    }

    /// `find_skills`: every skill with its description while they fit, else their names; with
    /// words, the skills whose line has most of them.
    fn find_skills(&self, args: &Value, l: Lang) -> Result<String> {
        let entries: Vec<Entry> = self.steward_skills()?.into_iter().map(|(_, e)| e).collect();
        if entries.is_empty() {
            return Ok(tr!(l, "资源库里没有 Skill。", "The library has no skills."));
        }
        let words: Vec<String> =
            args["words"].as_str().unwrap_or_default().split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            if janus_library::skill::router::listed(&entries, l) {
                let lines: Vec<String> =
                    entries.iter().map(|e| janus_library::skill::router::list_line(e, l)).collect();
                return Ok(lines.join("\n"));
            }
            let names = entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join(l.pick("、", ", "));
            return Ok(tr!(
                l,
                "Skill 较多，这里只列名字；用 words 按关键词查描述。\n{names}",
                "There are many skills, so only their names; give `words` to search their descriptions.\n{names}"
            ));
        }
        let mut hits: Vec<(usize, &Entry)> = entries
            .iter()
            .filter_map(|e| {
                let line = e.line(" ", l).to_lowercase();
                let n = words.iter().filter(|w| line.contains(w.as_str())).count();
                (n > 0).then_some((n, e))
            })
            .collect();
        // The most words first; the order of the catalog otherwise.
        hits.sort_by_key(|h| std::cmp::Reverse(h.0));
        if hits.is_empty() {
            return Ok(tr!(l, "没有描述里有这些词的 Skill。", "No skill's description has these words."));
        }
        let lines: Vec<String> =
            hits.into_iter().take(FOUND_MAX).map(|(_, e)| janus_library::skill::router::list_line(e, l)).collect();
        Ok(lines.join("\n"))
    }

    /// `read_skill`: a skill's SKILL.md as a run's agent gets it, and the other files it has; or
    /// one of those files. Only a file the skill holds is read, whatever path was asked for.
    fn read_skill(&self, args: &Value, l: Lang) -> Result<String> {
        let name = args["name"].as_str().unwrap_or_default().trim();
        let (item, _) = self
            .steward_skills()?
            .into_iter()
            .find(|(i, _)| i.name == name)
            .with_context(|| tr!(l, "资源库里没有 Skill {name}", "The library has no skill {name}"))?;
        let dir = self.library.store_dir().join(&item.revision);
        let files = janus_library::skill::store::files(&dir)?;
        let file = args["file"].as_str().map(str::trim).filter(|f| !f.is_empty() && *f != "SKILL.md");
        let Some(file) = file else {
            let md =
                janus_library::skill::with_identity(&self.library.skill_text(&item)?, &item.name, &item.description);
            let others: Vec<&str> =
                files.iter().map(|(rel, _)| rel.as_str()).filter(|rel| *rel != "SKILL.md").collect();
            let mut out = janus_base::text::clip(&md, ANSWER_MAX);
            if !others.is_empty() {
                out += &tr!(
                    l,
                    "\n\n这个 Skill 还有这些文件（用 file 读）：{}",
                    "\n\nThe skill's other files (read one with `file`): {}",
                    others.join(", ")
                );
            }
            return Ok(out);
        };
        let file = file.trim_start_matches("./");
        let Some((_, path)) = files.iter().find(|(rel, _)| rel == file) else {
            bail!(tr!(l, "Skill {name} 没有文件 {file}", "The skill {name} has no file {file}"));
        };
        let bytes = std::fs::read(path)?;
        let text = String::from_utf8(bytes)
            .map_err(|_| anyhow::anyhow!(tr!(l, "{file} 不是文本文件", "{file} is not a text file")))?;
        Ok(janus_base::text::clip(&text, ANSWER_MAX))
    }
}
