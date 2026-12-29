//! Tidying the folders the person lets the steward tidy (`Source.tidy`). Once a folder's day or
//! week has passed, or when the person asks from its card, the next look over what came in
//! (`Job::Organize`) takes it along: it looks with `list_folder` and proposes a plan with
//! `propose_tidy`: new folders, moves and renames, moves to the Trash. The conversation's agent
//! has the same two tools while any folder may be tidied. Nothing changes until the person runs
//! the plan from the app; Janus then makes each change that still
//! holds against the folder as it is (`ops`), logs what it did, and can undo it all.

pub(super) mod ops;
mod trash;

#[cfg(test)]
mod tests;
use crate::Steward;
use crate::agent::tools::Tool;
use crate::agent::work::Wake;
use crate::store::StewardDb;
use crate::store::activity::{Activity, ActivityData, TidiedLog, TidyDone, TidyLookedLog};
use crate::store::tidy::TidyDb;
use crate::store::tidy::{PlanState, TidyOp, TidyPlan};
use crate::{Source, SourceKind, TidyEvery};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::sys::{Words, words};
use janus_base::text::Clock;
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

/// How many entries of a folder a look's prompt and `list_folder` show.
const LIST_MAX: usize = 300;

/// A folder a look takes along: its source, its name then, and its part of the prompt.
pub(super) struct TidyPart {
    pub source: String,
    pub name: String,
    pub prompt: String,
}

/// What the person sends to run a plan (`POST /api/steward/tidy-plans/{id}/run`): the changes they
/// left out, by their place in the plan.
#[derive(Deserialize, Default)]
pub struct RunTidyPlan {
    #[serde(default)]
    pub skip: Vec<usize>,
}

/// The tools of a look at a folder, as the model reads them.
pub(super) fn definitions(l: Lang) -> Vec<Value> {
    use crate::agent::tools::tool;
    let bin = words(l).trash;
    vec![
        tool(
            Tool::ListFolder,
            tr!(
                l,
                "列出一个允许收拾的文件夹信息源里某个子文件夹的内容：文件夹名后面带 / 和里面有几项，文件带大小，都带最后修改的时间。path 相对于这个信息源的文件夹，不给就是最上层。",
                "List a folder inside a folder source you may tidy: folders end in / with how many entries they hold, files show their size, each with when it last changed. `path` is relative to the source's folder; none lists its top."
            ),
            json!({ "source": { "type": "string" }, "path": { "type": "string" } }),
            &["source"],
        ),
        tool(
            Tool::ProposeTidy,
            tr!(
                l,
                "提一份收拾文件夹的方案，用户确认后由 Janus 执行：新建文件夹（mkdir，写 path）、移动或改名（move，写 from 和 to）、移到{bin}（trash，写 path）。路径相对于信息源的文件夹，按顺序执行，所以要先建文件夹再往里移。每项写 group（属于哪一类）。不能永久删除或覆盖文件；最近 7 天改过的不能移到{bin}。只在用户允许收拾的文件夹上能用，一次唤醒提一份。",
                "Propose a plan to tidy a folder, which Janus makes once the person agrees: a new folder (`mkdir` with `path`), a move or rename (`move` with `from` and `to`), a move to the {bin} (`trash` with `path`). Paths are relative to the source's folder and run in order, so make a folder before moving into it. Give each a `group` (the kind of thing it is). Nothing is deleted for good or overwritten; nothing changed in the last 7 days goes to the {bin}. Only on folders the person lets you tidy, one plan a wake."
            ),
            json!({
                "source": { "type": "string" },
                "title": { "type": "string", "description": tr!(l, "一句话说这份方案做什么", "What the plan does, in one line") },
                "why": { "type": "string", "description": tr!(l, "为什么这样收拾", "Why tidy it this way") },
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

/// `whys` as one message has room for: many files held open say the same thing one after another.
pub(crate) fn few(mut whys: Vec<String>, l: Lang) -> Vec<String> {
    const SAID: usize = 3;
    let more = whys.len().saturating_sub(SAID);
    if more > 0 {
        whys.truncate(SAID);
        whys.push(tr!(l, "还有 {more} 项", "and {more} more"));
    }
    whys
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
    let group = janus_base::text::clip(&f("group"), 40);
    if group.is_empty() {
        bail!("每一项都要写 group");
    }
    Ok((op, group))
}

/// How often a folder is looked at, as its card offers it.
fn every_label(e: TidyEvery, l: Lang) -> String {
    match e {
        TidyEvery::Off => tr!(l, "不收拾", "Never"),
        TidyEvery::Daily => tr!(l, "每天", "Daily"),
        TidyEvery::Weekly => tr!(l, "每周", "Weekly"),
    }
}

/// A plan's group in a line: how many changes of each kind, and how much goes to the Trash.
fn group_line(changes: &[(usize, &crate::store::tidy::TidyChange)], l: Lang) -> String {
    let count = |f: fn(&TidyOp) -> bool| changes.iter().filter(|(_, c)| f(&c.op)).count();
    let (made, moved, trashed) = (
        count(|o| matches!(o, TidyOp::Mkdir { .. })),
        count(|o| matches!(o, TidyOp::Move { .. })),
        count(|o| matches!(o, TidyOp::Trash { .. })),
    );
    let bytes: u64 = changes.iter().filter(|(_, c)| matches!(c.op, TidyOp::Trash { .. })).map(|(_, c)| c.bytes).sum();
    let (bin, size) = (words(l).trash, janus_base::text::file_size(bytes));
    crate::view::joined(
        vec![
            (made, tr!(l, "新建 {made} 个文件夹", "{made} new folders")),
            (moved, tr!(l, "移动 {moved} 项", "{moved} moved")),
            (trashed, tr!(l, "{trashed} 项移到{bin}（{size}）", "{trashed} to the {bin} ({size})")),
        ],
        l,
    )
    .unwrap_or_default()
}

impl Steward {
    /// Whether the steward may tidy any folder: the conversation and a look get the tools then.
    pub(super) fn tidies_any(&self) -> Result<bool> {
        Ok(self
            .k
            .db
            .list::<Source>()?
            .iter()
            .any(|s| s.kind() == SourceKind::Folder && s.enabled && s.tidy() != TidyEvery::Off))
    }

    /// Whether there is somewhere to move files to: without it no folder is tidied.
    pub(crate) fn has_a_trash(&self) -> bool {
        self.k.cfg.features.trash || !self.cfg.trash_dir.is_empty()
    }

    /// Folder source `id` and its folder, when the steward may tidy it: a folder, on, that the
    /// person lets it tidy.
    fn tidy_source(&self, id: &str) -> Result<(Source, String)> {
        let source = self.k.db.get::<Source>(id)?.context("没有这个信息源")?;
        let Some(path) = source.folder().filter(|_| source.enabled).map(str::to_string) else {
            bail!("这不是一个开着的文件夹信息源");
        };
        if source.tidy() == TidyEvery::Off {
            bail!("用户没有允许收拾这个文件夹");
        }
        Ok((source, path))
    }

    /// A folder's tool (`list_folder`, `propose_tidy`).
    pub(crate) fn tidy_tool(&self, wake: &mut Wake, tool: Tool, args: &Value, l: Lang) -> Result<String> {
        let s = |k: &str| args[k].as_str().map(str::trim).unwrap_or_default().to_string();
        let (source, path) = self.tidy_source(&s("source"))?;
        let root = Path::new(&path);
        match tool {
            Tool::ListFolder => {
                let c = self.k.clock();
                let when = |ms: i64| c.format(ms, "%Y-%m-%d");
                let names = ops::list(root, &s("path"), LIST_MAX, &when, l)?;
                Ok(if names.is_empty() { tr!(l, "（空）", "(empty)") } else { names.join("\n") })
            }
            Tool::ProposeTidy => {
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
                    path: path.clone(),
                    title: janus_base::text::clip(&title, 120),
                    why: janus_base::text::clip(&why, 600),
                    changes,
                    state: PlanState::Open,
                    created_at: now_ms(),
                    decided_at: None,
                };
                self.k.db.add_tidy_plan(&p)?;
                wake.planned = Some(p.id.clone());
                let looked = TidyLookedLog {
                    source: source.id.clone(),
                    name: source.label(l),
                    plan: Some(p.id.clone()),
                    count: p.changes.len(),
                };
                crate::agent::tools::log(self, wake, ActivityData::TidyLooked(looked))?;
                Ok(tr!(
                    l,
                    "方案已交给用户。用户确认前文件夹里什么都不会改，可能去掉其中几项，也可能不用。",
                    "The plan is with the person. Nothing in the folder changes before they run it; they may leave some of it out, or none of it runs."
                ))
            }
            other => bail!("没有这个工具：{other}"),
        }
    }

    /// The first folder due to be tidied: on, allowed, and not looked at for its period (never,
    /// once just allowed). A look that failed takes it again at the next interval.
    pub(super) fn tidy_due(&self) -> Result<Option<String>> {
        let now = now_ms();
        let mut looked: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        for e in self.k.db.activity_between(now - 8 * 24 * 3600 * 1000, i64::MAX)? {
            if let ActivityData::TidyLooked(t) = &e.data {
                let at = looked.entry(t.source.clone()).or_insert(e.at);
                *at = (*at).max(e.at);
            }
        }
        Ok(self
            .k
            .db
            .list::<Source>()?
            .into_iter()
            .filter(|s| s.kind() == SourceKind::Folder && s.enabled)
            .find(|s| {
                let Some(period) = s.tidy().period_ms() else { return false };
                looked.get(&s.id).is_none_or(|at| now - at >= period)
            })
            .map(|s| s.id))
    }

    /// Folder source `id` as a look takes it along: its top level and the plan still waiting,
    /// for the prompt.
    pub(super) fn tidy_part(&self, id: &str, c: &Clock, l: Lang) -> Result<TidyPart> {
        let (source, path) = self.tidy_source(id)?;
        let when = |ms: i64| c.format(ms, "%Y-%m-%d");
        let listing = ops::list(Path::new(&path), "", LIST_MAX, &when, l)?.join("\n");
        let waiting = self.k.db.open_tidy_plans()?.into_iter().find(|p| p.source == source.id).map(|p| p.title);
        let prompt = crate::agent::prompts::tidy(l, &source.label(l), &source.id, &path, &listing, waiting.as_deref());
        Ok(TidyPart { source: source.id.clone(), name: source.label(l), prompt })
    }

    /// Folder source `id` could not be listed for a look: noted as looked at, with no plan, so
    /// it is not due again before its period.
    pub(super) fn tidy_unlisted(&self, id: &str) -> Result<()> {
        let name = self.k.db.get::<Source>(id)?.map(|s| s.label(self.k.language())).unwrap_or_default();
        let looked = TidyLookedLog { source: id.to_string(), name, plan: None, count: 0 };
        crate::agent::tools::log_by(self, ActivityData::TidyLooked(looked), None)
    }

    /// A look that took folder `part` along ended well: when it proposed no plan for it, that is
    /// logged too, so the folder is not due again before its period.
    pub(super) fn tidy_looked(&self, part: &TidyPart, wake: &Wake) -> Result<()> {
        let planned = match &wake.planned {
            Some(id) => self.k.db.tidy_plan(id)?.is_some_and(|p| p.source == part.source),
            None => false,
        };
        if !planned {
            let looked = TidyLookedLog { source: part.source.clone(), name: part.name.clone(), plan: None, count: 0 };
            crate::agent::tools::log(self, wake, ActivityData::TidyLooked(looked))?;
        }
        Ok(())
    }

    /// Run plan `id`, but the changes `ask` leaves out: each made in order that still holds
    /// against the folder as it is now, the others left alone and said why. What was done is
    /// logged, so it can be undone. Only the app's request runs a plan.
    // @project-doc docs/domains/20261206-steward_sources.md#tidy
    pub fn run_tidy_plan(&self, id: &str, ask: RunTidyPlan) -> Result<Value> {
        let _one = self.state.tidying.lock().unwrap();
        let l = self.k.language();
        let p = self.k.db.tidy_plan(id)?.context("没有这个方案")?;
        if p.state != PlanState::Open {
            bail!("这个方案已经处理过了");
        }
        let source = self.k.db.get::<Source>(&p.source)?.context("这个方案的文件夹信息源已经删了")?;
        if source.folder() != Some(p.path.as_str()) {
            bail!("这个信息源换了文件夹，方案不再适用");
        }
        let picked: Vec<&crate::store::tidy::TidyChange> =
            p.changes.iter().enumerate().filter(|(i, _)| !ask.skip.contains(i)).map(|(_, c)| c).collect();
        if picked.is_empty() {
            bail!("一项都没有选");
        }
        if !self.k.db.decide_tidy_plan(id, PlanState::Done, now_ms())? {
            bail!("这个方案已经处理过了");
        }
        // The row is written before the first change and again after each: what was done is
        // always on it, to undo, however far the run got.
        let tidied = |done: &[TidyDone], skipped: &[String]| {
            ActivityData::Tidied(TidiedLog {
                plan: p.id.clone(),
                source: p.source.clone(),
                path: p.path.clone(),
                title: p.title.clone(),
                done: done.to_vec(),
                skipped: skipped.to_vec(),
            })
        };
        let mut row = Activity::new(tidied(&[], &[]), None, now_ms());
        self.k.db.add_activity(&row)?;
        let bin = trash::of(&self.cfg.trash_dir);
        let root = Path::new(&p.path);
        let (mut done, mut skipped) = (vec![], vec![]);
        for c in picked {
            match ops::make(root, c, &bin, now_ms(), l) {
                Ok(d) => done.push(d),
                Err(why) => skipped.push(why),
            }
            row.data = tidied(&done, &skipped);
            self.k.db.put_activity(&row)?;
        }
        let n = done.len();
        // Nothing done is nothing to undo.
        if n == 0 {
            self.k.db.remove_activity(&row.id)?;
        }
        self.steward_changed();
        let line = match skipped.len() {
            0 => tr!(l, "收拾好了：做了 {n} 项", "Tidied: {n} changes made"),
            m => tr!(l, "做了 {n} 项，跳过 {m} 项", "{n} changes made, {m} left alone"),
        };
        Ok(json!({ "done": n, "skipped": few(skipped, l), "line": line }))
    }

    /// Set plan `id` aside: nothing in the folder changes.
    pub fn dismiss_tidy_plan(&self, id: &str) -> Result<Value> {
        let _one = self.state.tidying.lock().unwrap();
        if !self.k.db.decide_tidy_plan(id, PlanState::Dismissed, now_ms())? {
            bail!("这个方案已经处理过了");
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Undo a plan that was run, newest change first: the changes that could not be put back,
    /// and why in words. Nothing put back is no undo.
    pub(super) fn undo_tidied(&self, t: &TidiedLog) -> Result<Vec<(TidyDone, String)>> {
        let _one = self.state.tidying.lock().unwrap();
        let left = ops::undo(Path::new(&t.path), &t.done, self.k.language());
        if !t.done.is_empty() && left.len() == t.done.len() {
            let why = left.iter().map(|(_, w)| w.clone()).collect();
            bail!("一项都没能还原：{}", few(why, self.k.language()).join("；"));
        }
        Ok(left)
    }

    /// Why a plan that was run cannot be undone now; none when it can.
    pub(super) fn tidied_undo_blocked(&self, t: &TidiedLog) -> Result<Option<String>> {
        Ok(match self.k.db.get::<Source>(&t.source)? {
            None => Some("这个文件夹信息源已经删了，没法撤销".into()),
            Some(s) if s.folder() != Some(t.path.as_str()) => Some("这个文件夹信息源换了文件夹，没法撤销".into()),
            Some(_) => None,
        })
    }

    /// The plans waiting for the person, as the page shows them: each change in words, grouped
    /// as the steward grouped them, with what running it never does.
    pub(super) fn tidy_plans_view(&self, sources: &[Source], c: &Clock, l: Lang) -> Result<Vec<Value>> {
        Ok(self
            .k.db
            .open_tidy_plans()?
            .iter()
            .map(|p| {
                let source = sources.iter().find(|s| s.id == p.source).map(|s| s.label(l)).unwrap_or_default();
                let mut groups: Vec<(&str, Vec<(usize, &crate::store::tidy::TidyChange)>)> = vec![];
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
                let Words { trash: bin, restorable, .. } = words(l);
                let all: Vec<(usize, &crate::store::tidy::TidyChange)> = p.changes.iter().enumerate().collect();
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
                        tr!(l, "不永久删除：移到{bin}的{restorable}", "Nothing is deleted for good: what goes to the {bin} {restorable}"),
                        tr!(l, "不覆盖已有的文件，不改文件的内容", "Nothing is overwritten, no file's content changes"),
                        tr!(l, "执行前按文件夹现在的样子再查一遍，变了的跳过", "Checked again against the folder as it is; what changed is left alone"),
                        tr!(l, "做完可以在「操作记录」里整份撤销", "It can all be undone from Activity afterwards"),
                    ],
                })
            })
            .collect())
    }

    /// What a folder source's card says of tidying: how often, the choices, and how it stands.
    pub(super) fn tidy_card(&self, s: &Source, plans: &[Value], c: &Clock, l: Lang) -> Result<Value> {
        if s.kind() != SourceKind::Folder {
            return Ok(Value::Null);
        }
        let last = self
            .k
            .db
            .activity_between(c.now - 8 * 24 * 3600 * 1000, i64::MAX)?
            .into_iter()
            .filter(|e| matches!(&e.data, ActivityData::TidyLooked(t) if t.source == s.id))
            .map(|e| e.at)
            .max();
        let waiting = plans.iter().any(|p| p["sourceId"] == s.id.as_str());
        let line = match (s.tidy(), waiting, last) {
            (TidyEvery::Off, _, _) => tr!(l, "管家只读这个文件夹，不收拾", "The steward only reads this folder"),
            (_, true, _) => tr!(l, "有一份收拾方案等你看", "A tidy plan is waiting for you"),
            (_, false, Some(at)) => tr!(l, "上次 {} 看过", "Last looked {}", c.date_time_within(at, l)),
            (_, false, None) => tr!(l, "很快会看一次", "It will look at it soon"),
        };
        let bin = words(l).trash;
        Ok(json!({
            "every": s.tidy(),
            "choices": TidyEvery::ALL.iter().map(|&e| json!({ "every": e, "label": every_label(e, l) })).collect::<Vec<_>>(),
            "line": line,
            // A look asked for now waits for the background work under way.
            "busy": self.state.doing.lock().unwrap().back.is_some(),
            "note": tr!(
                l,
                "管家按这个频率看一次文件夹，提一份收拾方案：新建文件夹、移动、把用不着的移到{bin}。你确认之后才执行，可以撤销。",
                "At this pace the steward looks at the folder and proposes a plan: new folders, moves, what is of no more use to the {bin}. Nothing runs until you say so, and it can be undone."
            ),
        }))
    }
}
