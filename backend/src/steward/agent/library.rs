//! The library's skills and MCP servers as the steward's conversation reaches them, the same two
//! routes a run's sessions have, as tools of its own: the MCP router's `find_tools`, `call_tool`
//! and `run_code` (`engine::session::router`), served the library as it is now; and
//! `find_skills`, `read_skill` in place of the `janus-skills` catalog a session reads as files,
//! since the steward has no files of its own to read. Only the conversation's agent has them
//! (`Job::may_use`), only while the person lets it (`Settings::library`). A tool behind the router
//! runs as soon as it is called, done then reported: each call goes in the activity under the
//! reply (`UsedLog`), and nothing of it can be undone.
// @project-doc docs/domains/20261202-steward.md#library

use crate::app::App;
use crate::base::lang::{Lang, tr};
use crate::engine::session::router::{McpRouter, Reach, Routed};
use crate::library::skill::router::Entry;
use crate::library::{Resource, ResourceKind};
use crate::steward::agent::tools::{log_by, tool};
use crate::steward::agent::work::Wake;
use crate::steward::store::activity::{ActivityData, UsedLog, UsedTool};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

/// The router's tools, and the two that reach the skills.
pub(in crate::steward) const FIND_TOOLS: &str = "find_tools";
pub(in crate::steward) const CALL_TOOL: &str = "call_tool";
pub(in crate::steward) const RUN_CODE: &str = "run_code";
pub(in crate::steward) const FIND_SKILLS: &str = "find_skills";
pub(in crate::steward) const READ_SKILL: &str = "read_skill";
/// How much of what a tool, a script or a skill's file gave back the model reads.
const ANSWER_MAX: usize = 40_000;
/// The most skills `find_skills` lists for some words.
const FOUND_MAX: usize = 20;

/// The steward reaching the router: the whole library as it is now, its servers working in a
/// directory of its own and logging beside the sidecar's log, each call kept for the activity.
struct Steward {
    router: Arc<McpRouter>,
    lang: Lang,
    work: PathBuf,
    used: Mutex<Vec<UsedTool>>,
}

impl Reach for Steward {
    fn router(&self) -> &Arc<McpRouter> {
        &self.router
    }

    fn lang(&self) -> Lang {
        self.lang
    }

    fn resources(&self, app: &App) -> Vec<Resource> {
        app.items().unwrap_or_else(|e| {
            crate::base::config::log(format!("管家读不出资源库：{e:#}"));
            vec![]
        })
    }

    fn workdir(&self) -> PathBuf {
        self.work.clone()
    }

    fn server_log(&self, app: &App, server: &str) -> Result<std::fs::File> {
        crate::base::util::open_log(&app.cfg.layout.steward_server_log(server))
    }

    fn routed(&self, _app: &App, tool: &Routed, _ms: i64, error: Option<String>) {
        let mut used = self.used.lock().unwrap();
        match used.iter_mut().find(|u| u.server == tool.item.name && u.tool == tool.tool) {
            Some(u) => {
                u.count += 1;
                u.failed += usize::from(error.is_some());
            }
            None => used.push(UsedTool {
                server: tool.item.name.clone(),
                tool: tool.tool.clone(),
                count: 1,
                failed: usize::from(error.is_some()),
            }),
        }
    }
}

/// The skill tools, as the model reads them: `find_skills` naming the skills the library holds.
fn skill_definitions(entries: &[Entry], shell: bool, l: Lang) -> Vec<Value> {
    let n = entries.len();
    let head = tr!(
        l,
        "列出 Janus 资源库的 {n} 个 Skill（做某类事的方法）。用户要做的事可能有现成做法时先查，有相符的就用 read_skill 读它照着做；没有相符的就不用。words 只列描述里有这些词的，中英文和同义词都可以试。包括：",
        "List the {n} skills (ways to do a kind of task) in the Janus library. When what the person asks may have a ready way, look here first; read the one that fits with read_skill and follow it, or use none. `words` keeps those whose description has them; try English, other languages and synonyms. Includes: "
    );
    vec![
        tool(
            FIND_SKILLS,
            crate::library::skill::router::named(head, entries, l),
            json!({ "words": { "type": "string", "description": tr!(l, "空格分开的词", "Words separated by spaces") } }),
            &[],
        ),
        tool(
            READ_SKILL,
            if shell {
                tr!(
                    l,
                    "读资源库一个 Skill 的 SKILL.md，以及它列出的其他文件（file 写相对 Skill 目录的路径）。Skill 里要运行的命令用 shell 运行；带代码的 Skill 用 run_code 调用。",
                    "Read a library skill's SKILL.md, or another of its files (`file`, a path within the skill's folder). Run the commands it gives with shell; a skill with code runs in run_code."
                )
            } else {
                tr!(
                    l,
                    "读资源库一个 Skill 的 SKILL.md，以及它列出的其他文件（file 写相对 Skill 目录的路径）。你不能运行命令和脚本：要运行的步骤做不了时告诉用户；带代码的 Skill 用 run_code 调用。",
                    "Read a library skill's SKILL.md, or another of its files (`file`, a path within the skill's folder). You cannot run commands or scripts: say so when a step needs one; a skill with code runs in run_code."
                )
            },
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
    (crate::base::text::clip(&parts.join("\n"), ANSWER_MAX), v["isError"] == true)
}

impl App {
    /// The steward reaching the router, in `l`.
    fn steward_reach(&self, l: Lang) -> Result<Arc<Steward>> {
        let work = self.cfg.layout.steward_servers_work();
        std::fs::create_dir_all(&work)?;
        Ok(Arc::new(Steward { router: self.steward.router.clone(), lang: l, work, used: Mutex::default() }))
    }

    /// The library's skills, most read in runs first, then by name, each with what the catalog
    /// says of it.
    fn steward_skills(&self) -> Result<Vec<(Resource, Entry)>> {
        let uses = self.db.skill_uses()?;
        let mut out = vec![];
        for item in self.items()?.into_iter().filter(|i| i.kind() == ResourceKind::Skill) {
            let md = self.skill_text(&item).unwrap_or_default();
            let entry = Entry { code: self.skill_code(&item).is_some(), ..Entry::read(&item, &md) };
            out.push((uses.get(&item.id).map_or(0, |(n, _)| *n), item, entry));
        }
        out.sort_by(|(a_uses, _, a), (b_uses, _, b)| {
            crate::library::skill::list::by_use((*a_uses, &a.name), (*b_uses, &b.name))
        });
        Ok(out.into_iter().map(|(_, item, entry)| (item, entry)).collect())
    }

    /// The library's tools for the conversation's agent: the router's, while the library has an
    /// MCP server; the skills', while it has a skill, saying whether the agent can run a skill's
    /// commands (`shell`).
    pub(in crate::steward) async fn library_definitions(self: &Arc<Self>, l: Lang, shell: bool) -> Result<Vec<Value>> {
        let items = self.items()?;
        let mut out = vec![];
        if items.iter().any(|i| i.kind() == ResourceKind::Mcp) {
            let who = self.steward_reach(l)?;
            out.extend(self.router_tools(&who).await.into_iter().map(
                |t| json!({ "name": t["name"], "description": t["description"], "parameters": t["inputSchema"] }),
            ));
        }
        if items.iter().any(|i| i.kind() == ResourceKind::Skill) {
            let entries: Vec<Entry> = self.steward_skills()?.into_iter().map(|(_, e)| e).collect();
            out.extend(skill_definitions(&entries, shell, l));
        }
        Ok(out)
    }

    /// Answer one of the library's tools for `wake`. A call through the router can be stopped
    /// with the conversation (cleared, consent withdrawn); what it called is logged under the
    /// reply.
    pub(in crate::steward) async fn library_tool(
        self: &Arc<Self>,
        wake: &Wake,
        name: &str,
        args: &Value,
        l: Lang,
    ) -> Result<(String, bool)> {
        match name {
            FIND_SKILLS => return Ok((self.find_skills(args, l)?, false)),
            READ_SKILL => return Ok((self.read_skill(args, l)?, false)),
            _ => {}
        }
        let who = self.steward_reach(l)?;
        let stop = CancellationToken::new();
        let work = async {
            match name {
                FIND_TOOLS => Ok(self.find_routed(&who, args).await),
                CALL_TOOL => Ok(self.call_named(&who, args, &stop).await),
                RUN_CODE => Ok(self.run_code(&who, args, &stop).await),
                other => Err(anyhow::anyhow!("没有这个工具：{other}")),
            }
        };
        tokio::pin!(work);
        let ended = self.steward.talking.stop.notified();
        tokio::pin!(ended);
        let answer = loop {
            tokio::select! {
                answer = &mut work => break answer?,
                () = &mut ended, if !stop.is_cancelled() => stop.cancel(),
            }
        };
        let used = std::mem::take(&mut *who.used.lock().unwrap());
        if !used.is_empty() {
            // As every tool's log line: only while the consent holds.
            let _acting = self.steward.acting.lock().unwrap();
            if self.steward_settings().is_ok_and(|s| self.steward_ready(&s)) {
                log_by(self, ActivityData::Used(UsedLog { tools: used, code: name == RUN_CODE }), wake.by.clone())?;
            }
        }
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
            if crate::library::skill::router::listed(&entries, l) {
                let lines: Vec<String> =
                    entries.iter().map(|e| crate::library::skill::router::list_line(e, l)).collect();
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
            hits.into_iter().take(FOUND_MAX).map(|(_, e)| crate::library::skill::router::list_line(e, l)).collect();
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
        let dir = self.store_dir().join(&item.revision);
        let files = crate::library::skill::store::files(&dir)?;
        let file = args["file"].as_str().map(str::trim).filter(|f| !f.is_empty() && *f != "SKILL.md");
        let Some(file) = file else {
            let md = crate::library::skill::with_identity(&self.skill_text(&item)?, &item.name, &item.description);
            let others: Vec<&str> =
                files.iter().map(|(rel, _)| rel.as_str()).filter(|rel| *rel != "SKILL.md").collect();
            let mut out = crate::base::text::clip(&md, ANSWER_MAX);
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
        Ok(crate::base::text::clip(&text, ANSWER_MAX))
    }
}
