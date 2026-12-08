//! Tidying the folders the person lets the steward tidy (`Source.tidy`). Daily or weekly, or when
//! the person asks, a wake of its own (`Job::Tidy`) looks at one folder with `list_folder` and
//! proposes a plan with `propose_tidy`: new folders, moves and renames, moves to the Trash. Nothing
//! changes until the person runs the plan from the app; Janus then makes each change that still
//! holds against the folder as it is (`ops`), logs what it did, and can undo it all.
// @project-doc docs/domains/20261206-steward_sources.md#tidy

pub(super) mod ops;
mod trash;

use super::work::{Job, Wake};
use super::{Source, SourceKind, TidyEvery};
use crate::db::{LogData, PlanState, TidiedLog, TidyLookedLog, TidyOp, TidyPlan};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::text::Clock;
use crate::util::{new_id, now_ms};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// How many entries of a folder a look's prompt and `list_folder` show.
const LIST_MAX: usize = 300;
/// A look that failed is tried again after this long, not every minute.
const RETRY_MS: i64 = 3600 * 1000;

/// What the person sends to run a plan (`POST /api/steward/plans/{id}/run`): the changes they
/// left out, by their place in the plan.
#[derive(Deserialize, Default)]
pub struct RunPlan {
    #[serde(default)]
    pub skip: Vec<usize>,
}

/// The tools of a look at a folder, as the model reads them.
pub(super) fn definitions(l: Lang) -> Vec<Value> {
    let tool = super::tools::tool;
    vec![
        tool(
            "list_folder",
            tr!(
                l,
                "列出一个允许整理的文件夹信息源里某个子文件夹的内容：文件夹名后面带 / 和里面有几项，文件带大小，都带最后修改的时间。path 相对于这个信息源的文件夹，不给就是最上层。",
                "List a folder inside a folder source you may tidy: folders end in / with how many entries they hold, files show their size, each with when it last changed. `path` is relative to the source's folder; none lists its top."
            ),
            json!({ "source": { "type": "string" }, "path": { "type": "string" } }),
            &["source"],
        ),
        tool(
            "propose_tidy",
            tr!(
                l,
                "提一份整理文件夹的方案，用户确认后由 Janus 执行：新建文件夹（mkdir，写 path）、移动或改名（move，写 from 和 to）、移到废纸篓（trash，写 path）。路径相对于信息源的文件夹，按顺序执行，所以要先建文件夹再往里移。每项写 group（属于哪一类）。不能永久删除或覆盖文件；最近 7 天改过的不能移到废纸篓。只在用户允许整理的文件夹上能用，一次唤醒提一份。",
                "Propose a plan to tidy a folder, which Janus makes once the person agrees: a new folder (`mkdir` with `path`), a move or rename (`move` with `from` and `to`), a move to the Trash (`trash` with `path`). Paths are relative to the source's folder and run in order, so make a folder before moving into it. Give each a `group` (the kind of thing it is). Nothing is deleted for good or overwritten; nothing changed in the last 7 days goes to the Trash. Only on folders the person lets you tidy, one plan a wake."
            ),
            json!({
                "source": { "type": "string" },
                "title": { "type": "string", "description": tr!(l, "一句话说这份方案做什么", "What the plan does, in one line") },
                "why": { "type": "string", "description": tr!(l, "为什么这样整理", "Why tidy it this way") },
                "changes": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "op": { "type": "string", "enum": ["mkdir", "move", "trash"] },
                            "path": { "type": "string" },
                            "from": { "type": "string" },
                            "to": { "type": "string" },
                            "group": { "type": "string" },
                        },
                        "required": ["op", "group"],
                    },
                },
            }),
            &["source", "title", "why", "changes"],
        ),
    ]
}

/// A change as the steward wrote it.
fn op_of(c: &Value) -> Result<(TidyOp, String)> {
    let f = |k: &str| c[k].as_str().map(str::trim).unwrap_or_default().to_string();
    let op = match c["op"].as_str() {
        Some("mkdir") => TidyOp::Mkdir { path: f("path") },
        Some("move") => TidyOp::Move { from: f("from"), to: f("to") },
        Some("trash") => TidyOp::Trash { path: f("path") },
        _ => bail!("op 只能是 mkdir、move 或 trash"),
    };
    let group = crate::text::clip(&f("group"), 40);
    if group.is_empty() {
        bail!("每一项都要写 group");
    }
    Ok((op, group))
}

/// How often a folder is looked at, as its card offers it.
fn every_label(e: TidyEvery, l: Lang) -> String {
    match e {
        TidyEvery::Off => tr!(l, "不整理", "Never"),
        TidyEvery::Daily => tr!(l, "每天", "Daily"),
        TidyEvery::Weekly => tr!(l, "每周", "Weekly"),
    }
}

/// A plan's group in a line: how many changes of each kind, and how much goes to the Trash.
fn group_line(changes: &[(usize, &crate::db::TidyChange)], l: Lang) -> String {
    let count = |f: fn(&TidyOp) -> bool| changes.iter().filter(|(_, c)| f(&c.op)).count();
    let (made, moved, trashed) = (
        count(|o| matches!(o, TidyOp::Mkdir { .. })),
        count(|o| matches!(o, TidyOp::Move { .. })),
        count(|o| matches!(o, TidyOp::Trash { .. })),
    );
    let bytes: u64 = changes.iter().filter(|(_, c)| matches!(c.op, TidyOp::Trash { .. })).map(|(_, c)| c.bytes).sum();
    super::view::joined(
        vec![
            (made, tr!(l, "新建 {made} 个文件夹", "{made} new folders")),
            (moved, tr!(l, "移动 {moved} 项", "{moved} moved")),
            (
                trashed,
                tr!(l, "{trashed} 项移到废纸篓（{}）", "{trashed} to the Trash ({})", crate::text::file_size(bytes)),
            ),
        ],
        l,
    )
    .unwrap_or_default()
}

impl App {
    /// Whether the steward may tidy any folder: an answer to the person gets the tools then.
    pub(super) fn tidies_any(&self) -> Result<bool> {
        Ok(self
            .db
            .list::<Source>()?
            .iter()
            .any(|s| s.kind == SourceKind::Folder && s.enabled && s.tidy != TidyEvery::Off))
    }

    /// Folder source `id`, when the steward may tidy it in this wake: a folder, on, that the person
    /// lets it tidy, and the one a look is for.
    fn tidy_source(&self, id: &str, wake: &Wake) -> Result<Source> {
        let source = self.db.get::<Source>(id)?.context("没有这个信息源")?;
        if source.kind != SourceKind::Folder || !source.enabled {
            bail!("这不是一个开着的文件夹信息源");
        }
        if source.tidy == TidyEvery::Off {
            bail!("用户没有允许整理这个文件夹");
        }
        if wake.tidy.as_deref().is_some_and(|t| t != id) {
            bail!("这次只整理另一个文件夹");
        }
        Ok(source)
    }

    /// A tool of a look at a folder (`list_folder`, `propose_tidy`).
    pub(super) fn tidy_tool(&self, wake: &mut Wake, name: &str, args: &Value, l: Lang) -> Result<String> {
        let s = |k: &str| args[k].as_str().map(str::trim).unwrap_or_default().to_string();
        let source = self.tidy_source(&s("source"), wake)?;
        let root = Path::new(&source.path);
        match name {
            "list_folder" => {
                let c = self.clock();
                let when = |ms: i64| c.format(ms, "%Y-%m-%d");
                let names = ops::list(root, &s("path"), LIST_MAX, &when, l)?;
                // A file's name is words from outside too: a goal written after it waits.
                wake.outside = true;
                Ok(if names.is_empty() { tr!(l, "（空）", "(empty)") } else { names.join("\n") })
            }
            "propose_tidy" => {
                if wake.planned.is_some() {
                    bail!("这次已经提了一份方案");
                }
                let (title, why) = (s("title"), s("why"));
                if title.is_empty() || why.is_empty() {
                    bail!("title 和 why 都要写");
                }
                let asked: Vec<(TidyOp, String)> = args["changes"]
                    .as_array()
                    .context("changes 要是一个数组")?
                    .iter()
                    .map(op_of)
                    .collect::<Result<_>>()?;
                let changes = ops::check(root, asked, now_ms())?;
                let p = TidyPlan {
                    id: new_id("p"),
                    source: source.id.clone(),
                    path: source.path.clone(),
                    title: crate::text::clip(&title, 120),
                    why: crate::text::clip(&why, 600),
                    changes,
                    state: PlanState::Open,
                    created_at: now_ms(),
                    decided_at: None,
                };
                self.db.add_tidy_plan(&p)?;
                wake.planned = Some(p.id.clone());
                let looked = TidyLookedLog {
                    source: source.id.clone(),
                    name: source.label(l),
                    plan: Some(p.id.clone()),
                    count: p.changes.len(),
                };
                super::tools::log(self, wake, LogData::TidyLooked(looked))?;
                Ok(tr!(
                    l,
                    "方案已交给用户。用户确认前文件夹里什么都不会改，可能去掉其中几项，也可能不用。",
                    "The plan is with the person. Nothing in the folder changes before they run it; they may leave some of it out, or none of it runs."
                ))
            }
            other => bail!("没有这个工具：{other}"),
        }
    }

    /// The first folder whose look to tidy it is due: on, allowed, and not looked at for its
    /// period (never, once just allowed); not one whose last try began within the hour.
    pub(super) fn tidy_due(&self) -> Result<Option<String>> {
        let now = now_ms();
        let mut looked: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        for e in self.db.log_between(now - 8 * 24 * 3600 * 1000, i64::MAX)? {
            if let LogData::TidyLooked(t) = &e.data {
                let at = looked.entry(t.source.clone()).or_insert(e.at);
                *at = (*at).max(e.at);
            }
        }
        let tried = self.steward.tidy_tried.lock().unwrap().clone();
        Ok(self
            .db
            .list::<Source>()?
            .into_iter()
            .filter(|s| s.kind == SourceKind::Folder && s.enabled)
            .find(|s| {
                let Some(period) = s.tidy.period_ms() else { return false };
                !tried.get(&s.id).is_some_and(|t| now - t < RETRY_MS)
                    && looked.get(&s.id).is_none_or(|at| now - at >= period)
            })
            .map(|s| s.id))
    }

    /// Look at folder source `id` to tidy it: wake the agent with the folder's top level; what it
    /// proposes waits for the person. Logged whether or not it proposed anything.
    pub(super) async fn steward_tidy(self: &Arc<Self>, id: &str) -> Result<()> {
        self.steward.tidy_tried.lock().unwrap().insert(id.to_string(), now_ms());
        let l = self.language();
        let c = self.clock();
        let source = self.db.get::<Source>(id)?.context("没有这个信息源")?;
        let when = |ms: i64| c.format(ms, "%Y-%m-%d");
        let listing = match ops::list(Path::new(&source.path), "", LIST_MAX, &when, l) {
            Ok(names) => names.join("\n"),
            Err(e) => {
                let failed = super::Failure { at: now_ms(), why: format!("{e:#}") };
                self.steward.failure.lock().unwrap().insert(Job::Tidy, failed);
                self.steward_changed();
                return Err(e);
            }
        };
        let waiting = self.db.open_tidy_plans()?.into_iter().find(|p| p.source == source.id).map(|p| p.title);
        let prompt = super::prompts::tidy(l, &source.label(l), &source.id, &source.path, &listing, waiting.as_deref());
        let one = self.steward.busy.lock().await;
        let mut wake = Wake { tidy: Some(source.id.clone()), ..Wake::new(Job::Tidy, None, None) };
        self.wake_held(&one, &mut wake, prompt, vec![], vec![], || Ok(true)).await?;
        if wake.planned.is_none() {
            let looked = TidyLookedLog { source: source.id.clone(), name: source.label(l), plan: None, count: 0 };
            super::tools::log(self, &wake, LogData::TidyLooked(looked))?;
        }
        drop(one);
        self.steward_changed();
        Ok(())
    }

    /// The person asks it to look at folder source `id` now: it goes on its own, and the page
    /// follows it through the steward's events.
    pub fn steward_tidy_now(self: &Arc<Self>, id: &str) -> Result<Value> {
        self.free_now()?;
        let source = self.db.get::<Source>(id)?.context("没有这个信息源")?;
        if source.kind != SourceKind::Folder || source.tidy == TidyEvery::Off {
            bail!("先在这个文件夹上选每天或每周整理");
        }
        let app = self.clone();
        let id = id.to_string();
        tokio::spawn(async move {
            crate::config::logged(app.steward_tidy(&id).await, "tidy now");
        });
        Ok(json!({ "ok": true }))
    }

    /// Run plan `id`, but the changes `ask` leaves out: each made in order that still holds
    /// against the folder as it is now, the others left alone and said why. What was done is
    /// logged, so it can be undone. Only the app's request runs a plan.
    pub fn run_tidy_plan(&self, id: &str, ask: RunPlan) -> Result<Value> {
        let _one = self.steward.tidying.lock().unwrap();
        let l = self.language();
        let p = self.db.tidy_plan(id)?.context("没有这个方案")?;
        if p.state != PlanState::Open {
            bail!("这个方案已经处理过了");
        }
        let source = self.db.get::<Source>(&p.source)?.context("这个方案的文件夹信息源已经删了")?;
        if source.path != p.path {
            bail!("这个信息源换了文件夹，方案不再适用");
        }
        let picked: Vec<&crate::db::TidyChange> =
            p.changes.iter().enumerate().filter(|(i, _)| !ask.skip.contains(i)).map(|(_, c)| c).collect();
        if picked.is_empty() {
            bail!("一项都没有选");
        }
        if !self.db.decide_tidy_plan(id, PlanState::Done, now_ms())? {
            bail!("这个方案已经处理过了");
        }
        let bin = trash::of(&self.cfg.trash_dir);
        let root = Path::new(&p.path);
        let (mut done, mut skipped) = (vec![], vec![]);
        for c in picked {
            match ops::make(root, c, &bin, now_ms(), l) {
                Ok(d) => done.push(d),
                Err(why) => skipped.push(why),
            }
        }
        let n = done.len();
        if n > 0 {
            let tidied = TidiedLog {
                plan: p.id.clone(),
                source: p.source.clone(),
                path: p.path.clone(),
                title: p.title,
                done,
                skipped: skipped.clone(),
            };
            super::tools::log_by(self, LogData::Tidied(tidied), None)?;
        }
        self.steward_changed();
        let line = match skipped.len() {
            0 => tr!(l, "整理好了：做了 {n} 项", "Tidied: {n} changes made"),
            m => tr!(l, "做了 {n} 项，跳过 {m} 项", "{n} changes made, {m} left alone"),
        };
        Ok(json!({ "done": n, "skipped": skipped, "line": line }))
    }

    /// Set plan `id` aside: nothing in the folder changes.
    pub fn dismiss_tidy_plan(&self, id: &str) -> Result<Value> {
        let _one = self.steward.tidying.lock().unwrap();
        if !self.db.decide_tidy_plan(id, PlanState::Dismissed, now_ms())? {
            bail!("这个方案已经处理过了");
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Undo a plan that was run, newest change first: what could not be put back, in words.
    /// Nothing put back is no undo.
    pub(super) fn undo_tidied(&self, t: &TidiedLog) -> Result<Vec<String>> {
        let _one = self.steward.tidying.lock().unwrap();
        let left = ops::undo(Path::new(&t.path), &t.done, self.language());
        if !t.done.is_empty() && left.len() == t.done.len() {
            bail!("一项都没能还原：{}", left.join("；"));
        }
        Ok(left)
    }

    /// Why a plan that was run cannot be undone now; none when it can.
    pub(super) fn tidied_undo_blocked(&self, t: &TidiedLog) -> Result<Option<String>> {
        Ok(match self.db.get::<Source>(&t.source)? {
            None => Some("这个文件夹信息源已经删了，没法撤销".into()),
            Some(s) if s.path != t.path => Some("这个文件夹信息源换了文件夹，没法撤销".into()),
            Some(_) => None,
        })
    }

    /// The plans waiting for the person, as the page shows them: each change in words, grouped
    /// as the steward grouped them, with what running it never does.
    pub(super) fn tidy_plans_view(&self, sources: &[Source], c: &Clock, l: Lang) -> Result<Vec<Value>> {
        Ok(self
            .db
            .open_tidy_plans()?
            .iter()
            .map(|p| {
                let source = sources.iter().find(|s| s.id == p.source).map(|s| s.label(l)).unwrap_or_default();
                let mut groups: Vec<(&str, Vec<(usize, &crate::db::TidyChange)>)> = vec![];
                for (i, ch) in p.changes.iter().enumerate() {
                    match groups.iter_mut().find(|(g, _)| *g == ch.group) {
                        Some((_, list)) => list.push((i, ch)),
                        None => groups.push((&ch.group, vec![(i, ch)])),
                    }
                }
                let groups: Vec<Value> = groups
                    .iter()
                    .map(|(name, list)| {
                        json!({
                            "name": name,
                            "line": group_line(list, l),
                            "changes": list.iter().map(|(i, ch)| json!({
                                "index": i,
                                "kind": match ch.op { TidyOp::Mkdir { .. } => "mkdir", TidyOp::Move { .. } => "move", TidyOp::Trash { .. } => "trash" },
                                "line": ops::line(&ch.op, l),
                            })).collect::<Vec<_>>(),
                        })
                    })
                    .collect();
                let all: Vec<(usize, &crate::db::TidyChange)> = p.changes.iter().enumerate().collect();
                json!({
                    "id": p.id,
                    "title": p.title,
                    "why": p.why,
                    "source": source,
                    "sourceId": p.source,
                    "at": c.date_time(p.created_at, l),
                    "count": p.changes.len(),
                    "line": group_line(&all, l),
                    "groups": groups,
                    "keeps": [
                        tr!(l, "不永久删除：移到废纸篓的能在 Finder 里放回", "Nothing is deleted for good: what goes to the Trash can be put back from the Finder"),
                        tr!(l, "不覆盖已有的文件，不改文件的内容", "Nothing is overwritten, no file's content changes"),
                        tr!(l, "执行前按文件夹现在的样子再查一遍，变了的跳过", "Checked again against the folder as it is; what changed is left alone"),
                        tr!(l, "做完可以在「操作记录」里整份撤销", "It can all be undone from the log afterwards"),
                    ],
                })
            })
            .collect())
    }

    /// What a folder source's card says of tidying: how often, the choices, and how it stands.
    pub(super) fn tidy_card(&self, s: &Source, plans: &[Value], c: &Clock, l: Lang) -> Result<Value> {
        if s.kind != SourceKind::Folder {
            return Ok(Value::Null);
        }
        let last = self
            .db
            .log_between(c.now - 8 * 24 * 3600 * 1000, i64::MAX)?
            .into_iter()
            .filter(|e| matches!(&e.data, LogData::TidyLooked(t) if t.source == s.id))
            .map(|e| e.at)
            .max();
        let waiting = plans.iter().any(|p| p["sourceId"] == s.id.as_str());
        let line = match (s.tidy, waiting, last) {
            (TidyEvery::Off, _, _) => tr!(l, "管家只读这个文件夹，不整理", "The steward only reads this folder"),
            (_, true, _) => tr!(l, "有一份整理方案等你看", "A plan to tidy it is waiting for you"),
            (_, false, Some(at)) => tr!(l, "上次 {} 看过", "Last looked at {}", c.date_time(at, l)),
            (_, false, None) => tr!(l, "很快会看一次", "It will look at it soon"),
        };
        Ok(json!({
            "every": s.tidy,
            "choices": TidyEvery::ALL.iter().map(|&e| json!({ "every": e, "label": every_label(e, l) })).collect::<Vec<_>>(),
            "line": line,
            "note": tr!(
                l,
                "管家按这个频率看一次文件夹，提一份整理方案：新建文件夹、移动、把用不着的移到废纸篓。你确认之后才执行，可以撤销。",
                "At this pace the steward looks at the folder and proposes a plan: new folders, moves, what is of no more use to the Trash. Nothing runs until you say so, and it can be undone."
            ),
        }))
    }
}
