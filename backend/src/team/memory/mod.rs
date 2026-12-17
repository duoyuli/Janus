//! A team memory: memories the agents of its runs keep for the runs after them. Below the
//! shared context (the person's, followed as rules) it is the layer the team writes itself: every
//! memory says which run and which member wrote it (and first wrote it), which files it rests on and
//! whether its writer had read outside content; a session of the team searches the memories when
//! they may help (`janus.recall`; they are not put in its instructions, and what it was handed is
//! on record), and the team lead consolidates them now and then (a session of its own that
//! merges, corrects and prunes the memories, each change kept so it can be undone).
//!
//! The tools are in `tools`, the consolidation in `consolidation` (the repository's commits it is
//! told in `commits`, what was said in the runs it is told of in `said`), the person's changes and the
//! versions of a memory in `history`, the files a memory rests on in `refs`.

use crate::app::App;
use crate::app::Change;
use crate::app::told::{Happened, Listener};
use crate::base::lang::{Lang, tr};
use crate::base::pill::Tone;
use crate::base::text::clip;
use crate::base::util::now_ms;
use crate::base::wire::wire_enum;
use crate::employee::Employee;
use crate::engine::record::events::EventKind;
use crate::engine::record::status::RecordStatus;
use crate::engine::record::{Actor, RecordKind, SoloKind};
use crate::engine::session::Holder;
use crate::engine::tools::MemoryAccess;
use crate::team::memory::store::{Memory, MemoryBasis, MemoryKind, MemoryRevision};
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

mod commits;
pub(crate) mod consolidation;
mod history;
mod refs;
pub(crate) mod said;
pub(crate) mod store;
mod tools;

/// The longest title, hook and body a memory may have, in characters.
// @project-doc docs/domains/20261123-team_memory.md#memory_model
const TITLE_MAX: usize = 80;
const HOOK_MAX: usize = 150;
const BODY_MAX: usize = 4000;
/// The longest line the lead suggests for the team's shared context (`remember`'s `shared_context`).
const SHARED_CONTEXT_LINE_MAX: usize = 200;
/// How many memories a team keeps; past it a session updates memories or the lead consolidates.
const MEMORIES_MAX: usize = 300;

/// The kinds a memory can be, in the order the memory editor offers them.
const KINDS: [MemoryKind; 5] =
    [MemoryKind::Fact, MemoryKind::Decision, MemoryKind::Pitfall, MemoryKind::HowTo, MemoryKind::Preference];

/// How many memories a consolidation's index lists; the rest are found with `recall`.
const INDEX_MAX: usize = 200;
/// How many memories a search returns in full, and a listing names.
const FOUND_MAX: usize = 5;
const LIST_MAX: usize = 50;

const DAY_MS: i64 = 24 * 3600 * 1000;
/// How long a memory a consolidation took out can still be brought back.
const KEEP_TAKEN_OUT_MS: i64 = 30 * DAY_MS;
/// A memory at least this old, with at least this many runs delivered after it, that no session
/// was ever handed, is put to the consolidation to judge.
const UNUSED_AFTER_MS: i64 = 30 * DAY_MS;
const UNUSED_AFTER_RUNS: usize = 5;
/// A memory last handed to a session at least this long ago, with at least this many runs delivered
/// after that, is put to the consolidation to judge as well.
const LONG_UNUSED_AFTER_MS: i64 = 30 * DAY_MS;
const LONG_UNUSED_AFTER_RUNS: usize = 5;

wire_enum! {
    /// Why a memory needs a look, worked out from what is there whenever it is read (nothing is
    /// stored): a file it rests on is gone or changed since it was written, it was never handed to a
    /// session in a month of runs, or not for a month of runs since it last was. When more than one
    /// holds, the first in this order is the one given.
    // @project-doc docs/domains/20261123-team_memory.md#memory_attention
    pub(crate) enum MemoryAttention {
        RefsGone = "refs_gone",
        RefsChanged = "refs_changed",
        NeverUsed = "never_used",
        LongUnused = "long_unused",
        None = "none",
    }
}

impl MemoryAttention {
    /// The reason in a few words, for the app and the consolidation's index; empty for none.
    fn label(self, l: Lang) -> &'static str {
        match self {
            MemoryAttention::RefsGone => l.pick("依据的文件没了", "Its files are gone"),
            MemoryAttention::RefsChanged => l.pick("依据的文件变了", "Its files changed"),
            MemoryAttention::NeverUsed => l.pick("从没被用过", "Never used"),
            MemoryAttention::LongUnused => l.pick("很久没被用", "Not used for long"),
            MemoryAttention::None => "",
        }
    }

    /// The colour the reason is drawn in: a file that is gone stands out most, one that changed
    /// next; a memory nobody reads stays quiet.
    fn tone(self) -> Tone {
        match self {
            MemoryAttention::RefsGone => Tone::Red,
            MemoryAttention::RefsChanged => Tone::Amber,
            MemoryAttention::NeverUsed | MemoryAttention::LongUnused | MemoryAttention::None => Tone::Gray,
        }
    }
}

/// A memory's kind in a word.
pub(crate) fn kind_label(kind: MemoryKind, l: Lang) -> &'static str {
    match kind {
        MemoryKind::Fact => l.pick("事实", "Fact"),
        MemoryKind::Decision => l.pick("决定", "Decision"),
        MemoryKind::Pitfall => l.pick("坑", "Pitfall"),
        MemoryKind::HowTo => l.pick("做法", "How-to"),
        MemoryKind::Preference => l.pick("偏好", "Preference"),
    }
}

/// The colour a memory's kind is drawn in: a trap stands out, a request of the person's reads as
/// theirs, the rest stay quiet.
fn kind_tone(kind: MemoryKind) -> Tone {
    match kind {
        MemoryKind::Pitfall => Tone::Amber,
        MemoryKind::Preference => Tone::Violet,
        MemoryKind::Fact | MemoryKind::Decision | MemoryKind::HowTo => Tone::Gray,
    }
}

/// Whether a consolidation run is still at work.
fn working(run: &crate::store::db::RecordRow) -> bool {
    run.status.is_active()
}

/// What Janus knows about a team's memories besides the memories themselves, read once for a
/// listing, a search or an index: how often each was handed to a working session, the goal runs
/// delivered (when each began), each changed memory's first version, and how many memories were merged
/// into each.
struct MemoryFacts {
    /// Janus's time zone, for the days written.
    zone: jiff::tz::TimeZone,
    recalls: HashMap<String, (usize, i64)>,
    delivered: Vec<i64>,
    first: HashMap<String, MemoryRevision>,
    merged: HashMap<String, usize>,
}

/// Who wrote a version of a memory and where, for an agent or the person: 「张一鸣 在任务「…」中」.
fn writer(m: &Memory, lang: Lang) -> String {
    if m.by_user() {
        return lang.pick("用户", "the person").to_string();
    }
    let author = &m.author;
    match m.record_title.as_deref().map(|g| clip(g, 60)) {
        Some(goal) => tr!(lang, "{author} 在任务「{goal}」中", "{author} in run \"{goal}\""),
        None => author.clone(),
    }
}

impl MemoryFacts {
    /// A day, as memories and prompts write it: absolute, so it stays true.
    fn date(&self, ms: i64) -> String {
        crate::base::text::Clock { now: ms, zone: self.zone.clone() }.format(ms, "%Y-%m-%d")
    }

    /// How many goal runs were delivered after `at`.
    fn delivered_after(&self, at: i64) -> usize {
        self.delivered.iter().filter(|t| **t > at).count()
    }

    /// How often memory `id` was handed to a working session, and when last.
    fn recalled(&self, id: &str) -> (usize, Option<i64>) {
        self.recalls.get(id).map_or((0, None), |(n, at)| (*n, Some(*at)))
    }

    /// How often a memory was found, in words: 「被检索 7 次，最近 2026-12-03」, or 「还没被检索过」.
    fn usage(&self, m: &Memory, lang: Lang) -> String {
        match self.recalled(&m.id) {
            (0, _) | (_, None) => lang.pick("还没被检索过", "never found yet").to_string(),
            (n, Some(at)) => {
                let day = self.date(at);
                tr!(lang, "被检索 {n} 次，最近 {day}", "found {n} times, last {day}")
            }
        }
    }

    /// When this version was written and by whom, and how many runs were delivered since:
    /// 「张一鸣 在任务「…」中写于 2026-11-20（10 天前），之后交付了 3 个任务」.
    fn written(&self, m: &Memory, lang: Lang, now: i64) -> String {
        let (who, day, days, runs) = (
            writer(m, lang),
            self.date(m.updated_at),
            (now - m.updated_at).max(0) / DAY_MS,
            self.delivered_after(m.updated_at),
        );
        tr!(
            lang,
            "{who}写于 {day}（{days} 天前），之后交付了 {runs} 个任务",
            "written by {who} on {day} ({days} days ago); {runs} runs delivered since"
        )
    }

    /// Where a memory first came from, when that is not its last writer, and how many memories were
    /// merged into it: 「最初由 李彦宏 在任务「…」中写下（2026-11-02）；整理时并入了 2 条」. Empty for
    /// neither.
    fn origin(&self, m: &Memory, lang: Lang) -> String {
        let mut parts: Vec<String> = vec![];
        if let Some(first) = self.first.get(&m.id).map(|r| &r.memory)
            && (first.who != m.who || first.record_id != m.record_id)
        {
            let (who, day) = (writer(first, lang), self.date(first.updated_at));
            parts.push(tr!(lang, "最初由 {who}写下（{day}）", "first written by {who} ({day})"));
        }
        if let Some(n) = self.merged.get(&m.id) {
            parts.push(tr!(lang, "整理时并入了 {n} 条", "{n} memories merged into it"));
        }
        parts.join(lang.pick("；", "; "))
    }

    /// Why memory `m` needs a look, given how the files it rests on are now (`refs::states`): a
    /// file gone, then a file changed, then never handed to a session in a month with runs delivered
    /// since it was written, then not handed to one in a month with runs delivered since it last was.
    /// The files count only once the run that wrote the memory is over: until its work is merged
    /// back, the team's folder does not have it yet. Quiet time counts from the last time it was
    /// found or written, whichever came later: a memory a consolidation just rewrote is not stale.
    fn attention(&self, m: &Memory, files: &[(String, refs::RefState)], now: i64) -> MemoryAttention {
        let settled = !m.record_status.as_deref().and_then(RecordStatus::parse).is_some_and(RecordStatus::is_active);
        let has = |state| settled && files.iter().any(|(_, s)| *s == state);
        let quiet =
            |since: i64, after_ms, after_runs| now - since >= after_ms && self.delivered_after(since) >= after_runs;
        if has(refs::RefState::Gone) {
            return MemoryAttention::RefsGone;
        }
        if has(refs::RefState::Changed) {
            return MemoryAttention::RefsChanged;
        }
        match self.recalled(&m.id) {
            (_, Some(at)) if quiet(at.max(m.updated_at), LONG_UNUSED_AFTER_MS, LONG_UNUSED_AFTER_RUNS) => {
                MemoryAttention::LongUnused
            }
            (_, None) if quiet(m.updated_at, UNUSED_AFTER_MS, UNUSED_AFTER_RUNS) => MemoryAttention::NeverUsed,
            _ => MemoryAttention::None,
        }
    }
}

/// The line of a memory an agent reads when the memory's writer had read outside content.
fn external_line(lang: Lang) -> &'static str {
    lang.pick(
        "写这条记忆的会话之前读过外部内容（网页、资源库的 MCP 工具），或有这样的记忆并进来：核实后再用。",
        "The session that wrote this memory had read outside content (web pages, library MCP tools), or such a memory was merged into it: verify it before you use it.",
    )
}

/// What team memory does on what happened (`Happened`): a deleted team takes its memories and
/// their versions with it.
pub(crate) struct MemoryListener;

impl Listener for MemoryListener {
    fn heard(&self, app: &App, what: Happened<'_>) {
        if let Happened::TeamGone(team) = what {
            crate::base::config::logged(app.db.delete_team_memories(team), "deleting a deleted team's memories");
        }
    }
}

impl App {
    /// The team a run belongs to (a goal run, a Loop's session, a consolidation), from its
    /// snapshot; a chat has none.
    pub(crate) fn run_team(&self, run_id: &str) -> Option<String> {
        let row = self.db.record(run_id).ok()??;
        crate::engine::session::RecordSnapshot::of(&row.snapshot).ok()?.team_id().map(str::to_owned)
    }

    /// What Janus knows about a team's memories besides the memories themselves.
    fn memory_facts(&self, team: &str) -> Result<MemoryFacts> {
        let (delivered, _) = self.db.records_page(&crate::store::db::RecordsPage {
            kind: RecordKind::Goal,
            team: Some(team.to_string()),
            statuses: Some(vec![RecordStatus::Delivered, RecordStatus::Accepted]),
            loop_id: None,
            before: None,
            limit: 500,
        })?;
        Ok(MemoryFacts {
            zone: self.time_zone(),
            recalls: self.db.memory_recalls(team)?,
            delivered: delivered.iter().map(|r| r.created_at).collect(),
            first: self.db.first_memory_versions(team)?,
            merged: self.db.merged_into(team)?,
        })
    }

    /// A team's consolidation runs, newest first.
    pub(crate) fn consolidations(&self, team: &str) -> Result<Vec<crate::store::db::RecordRow>> {
        Ok(self
            .db
            .records_page(&crate::store::db::RecordsPage {
                kind: RecordKind::Solo(SoloKind::Consolidation),
                team: Some(team.to_string()),
                statuses: None,
                loop_id: None,
                before: None,
                limit: 20,
            })?
            .0)
    }

    /// What consolidation (or any run) `run` was created with: its `run.created` `data`.
    fn created_data(&self, run: &str) -> Option<Value> {
        crate::base::config::logged(self.db.events_of(run, EventKind::RunCreated, 0), "reading how a run was created")
            .and_then(|e| e.into_iter().next().and_then(|e| e.data))
    }

    /// How many of its repository's commits consolidation `run` was told (`run.created`'s
    /// `commits`); 0 for any other run.
    pub(crate) fn told_commits(&self, run: &str) -> usize {
        self.created_data(run).and_then(|d| d["commits"].as_u64()).unwrap_or(0) as usize
    }

    /// The goal runs of a team delivered (or accepted) since consolidation `last` began.
    pub(crate) fn delivered_runs_since(
        &self,
        team: &str,
        last: Option<&crate::store::db::RecordRow>,
    ) -> Result<Vec<crate::store::db::RecordRow>> {
        let since = last.map_or(0, |d| d.created_at);
        let (runs, _) = self.db.records_page(&crate::store::db::RecordsPage {
            kind: RecordKind::Goal,
            team: Some(team.to_string()),
            statuses: Some(vec![RecordStatus::Delivered, RecordStatus::Accepted]),
            loop_id: None,
            before: None,
            limit: 50,
        })?;
        Ok(runs.into_iter().filter(|r| r.created_at > since).collect())
    }

    /// What a session of the team is told about its team memory. A working session is told
    /// only that the memories are there and how much they weigh: the memories themselves are not in
    /// what it is told at the start (its collaboration text), and how and when to search and write
    /// them is in the memory tools' descriptions. A consolidation, whose job is all of them, gets
    /// their index, each memory with what it needs to judge it. Nothing for a run outside a team.
    // @project-doc docs/domains/20261123-team_memory.md#memory_read
    pub(crate) fn memory_section<H: Holder + ?Sized>(&self, h: &H, access: MemoryAccess) -> String {
        let Some(team) = self.run_team(&h.hub().id) else { return String::new() };
        let memories = self.db.memories(&team).unwrap_or_default();
        let lang = h.hub().lang;
        if access == MemoryAccess::Write {
            let n = memories.iter().filter(|m| m.in_use()).count();
            let there = if n == 0 {
                tr!(lang, "这个团队还没有记忆", "this team has no memories yet")
            } else {
                tr!(
                    lang,
                    "这个团队有 {n} 条之前的任务留下的记忆",
                    "this team has {n} memories that earlier runs kept for the runs after them"
                )
            };
            return tr!(
                lang,
                "\n\n团队记忆：{there}。记忆不是规则：团队共享资料、你的目标和用户的话优先；记忆也可能过时。",
                "\n\nTeam memory: {there}. Memories are not rules: the shared team context, your goal and the person's words take precedence, and a memory may be out of date."
            );
        }
        let Ok(facts) = self.memory_facts(&team) else { return String::new() };
        let root = self.team(&team).ok().map(|t| PathBuf::from(t.path));
        index(&memories, &facts, root.as_deref(), now_ms(), lang)
    }
}

/// A consolidation's index of `memories` (latest change first), each a line with its marks, how
/// often it was found, when it was written and how the files it rests on (under `root`, the team's
/// folder; none when it is gone) are now. The memories that need a look come first, in the order
/// `MemoryAttention` lists the reasons; within each reason, the order they came in. At most
/// `INDEX_MAX` lines.
fn index(memories: &[Memory], facts: &MemoryFacts, root: Option<&Path>, now: i64, lang: Lang) -> String {
    let mut judged: Vec<_> = memories
        .iter()
        .map(|m| {
            let files = root.map(|r| refs::states(r, &m.refs)).unwrap_or_default();
            let attention = facts.attention(m, &files, now);
            (m, files, attention)
        })
        .collect();
    judged.sort_by_key(|(_, _, a)| MemoryAttention::ALL.iter().position(|x| x == a));
    let shown = &judged[..judged.len().min(INDEX_MAX)];
    let total = memories.len();
    let mut out = tr!(lang, "\n\n记忆索引（{total} 条）：", "\n\nMemory index ({total}):");
    if shown.is_empty() {
        out.push_str(lang.pick("\n（还没有）", "\n(none yet)"));
    }
    for (m, files, attention) in shown {
        out.push_str(&format!("\n- {} · {} · {} — {}", m.id, m.kind, m.title, m.hook));
        if !m.in_use() {
            out.push_str(lang.pick("（来自被取消的任务）", " (from a cancelled run)"));
        }
        if m.by_user() {
            out.push_str(lang.pick("［用户改过］", " [the person's]"));
        }
        if m.external {
            out.push_str(lang.pick("［读过外部内容］", " [after outside content]"));
        }
        if *attention != MemoryAttention::None {
            let label = attention.label(lang);
            out.push_str(&tr!(lang, "［{label}］", " [{label}]"));
        }
        let (usage, day, runs) = (facts.usage(m, lang), facts.date(m.updated_at), facts.delivered_after(m.updated_at));
        out.push_str(&tr!(
            lang,
            " · {usage} · 写于 {day}，之后交付了 {runs} 个任务",
            " · {usage} · written {day}, {runs} runs delivered since"
        ));
        let files = refs::describe(files, lang);
        if !files.is_empty() {
            out.push_str(" · ");
            out.push_str(&files);
        }
    }
    if total > shown.len() {
        let more = total - shown.len();
        out.push_str(&tr!(
            lang,
            "\n……还有 {more} 条：用 janus.recall 搜索。",
            "\n…and {more} more: search them with janus.recall."
        ));
    }
    out
}

/// What the clients say about memory `m` (as `memories` lists it), written in `lang`: its kind in a
/// word (`kindLabel`), who wrote it last and in which run (`source`; the client adds when), and the
/// line it adds to the shared context (`sharedContextLine`).
/// What a memory rests on, in a few words: for the app and for an agent reading it.
fn basis_label(basis: MemoryBasis, l: Lang) -> &'static str {
    match basis {
        MemoryBasis::Said => l.pick("用户说的", "The person said it"),
        MemoryBasis::Checked => l.pick("核对过", "Checked"),
        MemoryBasis::Inferred => l.pick("推断的，没核对过", "Inferred, not checked"),
    }
}

fn memory_words(m: &Memory, v: &mut Value, lang: Lang) {
    let l = lang;
    let (tone, kind) = (kind_tone(m.kind), kind_label(m.kind, l));
    let author = &m.author;
    let source = if m.by_user() {
        l.pick("你", "You").to_string()
    } else if !m.in_use() {
        tr!(l, "{author} · 来自已取消的任务", "{author} · from a cancelled run")
    } else {
        let run = v["recordTitle"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| l.pick("已删除的任务", "Deleted run").into());
        format!("{author} · {run}")
    };
    let body: Vec<&str> = m.body.lines().map(str::trim).filter(|x| !x.is_empty()).collect();
    let line = format!("{}：{}", m.title, body.join(" "));
    v["kindLabel"] = json!(kind);
    v["kindTone"] = json!(tone);
    v["basisLabel"] = json!(basis_label(m.basis, l));
    v["source"] = json!(source);
    v["sharedContextLine"] = json!(line);
}

/// The memories that match `query`, best first (`base::search`): a term in a memory's title
/// counts most, then in its hook, then in its body; among equals, the order they came in.
// @project-doc docs/architecture/20261214-search.md#rank
fn search<'a>(memories: &'a [Memory], query: &str) -> Vec<&'a Memory> {
    use crate::base::search::{BODY, HOOK, TITLE, rank};
    let docs: Vec<Vec<(f64, &str)>> = memories
        .iter()
        .map(|m| vec![(TITLE, m.title.as_str()), (HOOK, m.hook.as_str()), (BODY, m.body.as_str())])
        .collect();
    rank(query, &docs).into_iter().map(|(i, _)| &memories[i]).collect()
}

/// Words too common in memories to tell two topics apart.
const COMMON: &[&str] = &[
    "the", "a", "an", "to", "of", "and", "or", "in", "on", "for", "is", "are", "be", "with", "it", "this", "that",
    "use", "run", "runs", "task", "user", "任务", "用户", "需要", "使用", "可以", "这个", "一个", "时候", "没有",
    "什么", "怎么", "之后", "以后", "之前", "如果", "我们", "不是", "就是", "时间",
];

/// Whether a new memory's title and hook are on the topic of memory `m`: at least two of their terms
/// (a pair of Chinese characters is a term, `base::search`), and at least a third of them, are in
/// `m`'s title or hook. Common words are taken out first, Chinese ones from the text itself so
/// the pairs of characters across them (「务需」 in 「任务需要」) are not terms either.
fn on_same_topic(title: &str, hook: &str, m: &Memory) -> bool {
    use crate::base::search::{query_terms, terms};
    let mut text = format!("{title} {hook}");
    for w in COMMON.iter().filter(|w| !w.is_ascii()) {
        text = text.replace(w, " ");
    }
    let new: Vec<String> = query_terms(&text).into_iter().filter(|t| !COMMON.contains(&t.as_str())).collect();
    if new.is_empty() {
        return false;
    }
    let there: std::collections::HashSet<String> = terms(&format!("{} {}", m.title, m.hook)).into_iter().collect();
    let hits = new.iter().filter(|t| there.contains(*t)).count();
    hits >= 2 && hits * 3 >= new.len()
}

// @project-doc docs/interfaces/20261031-board_mcp.md#memory_tools
wire_enum! {
    /// A tool on the team memory: reading and writing memories, and for a consolidation
    /// removing them.
    pub(crate) enum MemoryTool {
        Recall = "recall",
        Remember = "remember",
        Forget = "forget",
    }
}

impl MemoryAccess {
    /// How the `janus` server's instructions name the memory tools a session with this access has.
    pub(crate) fn lines(self) -> &'static [(&'static str, &'static str)] {
        match self {
            MemoryAccess::Read => &[(
                "recall：这个文件夹是一个团队的，它的任务给后来的任务留下了记忆；要了解这里的做法、坑和原因时查一下。",
                "recall: this folder is a team's, whose runs kept memories for the runs after them; search them for how things are done here, traps and reasons.",
            )],
            MemoryAccess::Write => &[(
                "recall、remember：开工前和卡住时（反复失败、行为奇怪）查团队记忆；记下之后的任务还用得上的事。",
                "recall, remember: search the team memory before you start and when stuck (repeated failures, odd behaviour); keep what later runs will need.",
            )],
            MemoryAccess::Consolidate => &[
                ("recall：搜记忆，读全文。", "recall: search the memories and read them in full."),
                ("remember：写一条记忆，或改写已有的一条。", "remember: write a memory, or rewrite one."),
                ("forget：删一条记忆，或把它并进另一条。", "forget: remove a memory, or merge it into another."),
            ],
        }
    }
}

impl MemoryTool {
    /// Whether a session with `access` has the tool: a chat only searches, and only a
    /// consolidation removes memories.
    pub(crate) fn allowed(self, access: MemoryAccess) -> bool {
        match access {
            MemoryAccess::Read => self == MemoryTool::Recall,
            MemoryAccess::Write => self != MemoryTool::Forget,
            MemoryAccess::Consolidate => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chat in a team's folder only searches; a working session reads and writes; only the
    /// consolidation removes.
    #[test]
    fn each_access_has_its_tools() {
        let has = |access| MemoryTool::ALL.iter().filter(|t| t.allowed(access)).map(|t| t.as_str()).collect::<Vec<_>>();
        assert_eq!(has(MemoryAccess::Read), ["recall"]);
        assert_eq!(has(MemoryAccess::Write), ["recall", "remember"]);
        assert_eq!(has(MemoryAccess::Consolidate), ["recall", "remember", "forget"]);
    }

    /// A query finds memories in other words than their own (a Chinese phrase by its pairs of
    /// characters), and a memory with the words in its title comes before one with them in its body.
    #[test]
    fn a_query_finds_memories_by_their_terms_title_first() {
        let mut body = sample("怎么发布", "先打标签");
        body.id = "body".into();
        body.body = "发布前确认端口".into();
        let mut title = sample("测试端口", "测试别用 7878");
        title.id = "title".into();
        let memories = vec![body, title];
        let ids = |q: &str| search(&memories, q).iter().map(|m| m.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids("端口被占用"), ["title", "body"]);
        assert_eq!(ids("打标签"), ["body"]);
        assert!(ids("数据库").is_empty());
    }

    /// A memory's kind is drawn in its colour: a trap stands out, the person's request reads as theirs.
    #[test]
    fn a_memorys_kind_has_its_colour() {
        let mut m = sample("端口", "");
        m.kind = MemoryKind::Pitfall;
        let v = history::memory_view(&m, Lang::Zh);
        assert_eq!((v["kindLabel"].as_str(), v["kindTone"].as_str()), (Some("坑"), Some("amber")));
        assert_eq!(kind_tone(MemoryKind::Preference), Tone::Violet);
        assert_eq!(kind_tone(MemoryKind::Fact), Tone::Gray);
    }

    fn sample(title: &str, hook: &str) -> Memory {
        Memory {
            id: "m1".into(),
            team: "ws".into(),
            kind: MemoryKind::Fact,
            title: title.into(),
            hook: hook.into(),
            body: String::new(),
            refs: vec![],
            external: false,
            basis: MemoryBasis::Inferred,
            record_id: None,
            who: Actor::Lead,
            author: "lead".into(),
            created_at: 0,
            updated_at: 0,
            record_title: None,
            record_status: None,
        }
    }

    /// A new memory close to an old one is pointed at it; common words alone do not make two memories
    /// alike.
    #[test]
    fn a_new_memory_on_an_old_topic_is_told_so() {
        let old = sample("测试端口被占用", "7878 常被占用，测试用空闲端口");
        assert!(on_same_topic("端口被占用", "测试别用 7878", &old));
        assert!(!on_same_topic("怎么发布", "发布前先打标签", &old));
        assert!(!on_same_topic("用户的任务", "这个任务需要用户", &sample("用户任务", "任务需要用户")), "common words");
        let en = sample("Port in use", "7878 is often taken; tests use a free port");
        assert!(on_same_topic("Free port for tests", "the port 7878 is taken", &en));
        assert!(!on_same_topic("Release steps", "tag before release", &en));
    }

    #[test]
    fn what_janus_says_of_a_memory_beside_it() {
        let now = 100 * DAY_MS;
        let mut m = sample("怎么跑测试", "先装依赖");
        m.updated_at = now - 40 * DAY_MS;
        m.author = "张一鸣".into();
        m.record_id = Some("r1".into());
        m.record_title = Some("加一个命令".into());
        let mut first = m.clone();
        first.author = "李彦宏".into();
        first.record_id = Some("r0".into());
        first.record_title = Some("第一个任务".into());
        first.updated_at = now - 50 * DAY_MS;
        let rev = MemoryRevision {
            seq: 1,
            memory: first,
            change: crate::team::memory::store::MemoryChange::Rewritten,
            changed_at: now - 40 * DAY_MS,
            changed_in: Some("r1".into()),
            reason: String::new(),
            into_id: None,
        };
        let facts = MemoryFacts {
            zone: jiff::tz::TimeZone::UTC,
            recalls: HashMap::new(),
            delivered: (0..6).map(|i| now - (30 - i) * DAY_MS).collect(),
            first: HashMap::from([("m1".to_string(), rev)]),
            merged: HashMap::from([("m1".to_string(), 2)]),
        };
        assert_eq!(facts.usage(&m, Lang::Zh), "还没被检索过");
        assert_eq!(
            facts.attention(&m, &[], now),
            MemoryAttention::NeverUsed,
            "40 days, 6 runs delivered since, never found"
        );
        let written = facts.written(&m, Lang::Zh, now);
        assert!(
            written.starts_with("张一鸣 在任务「加一个命令」中写于 ")
                && written.ends_with("（40 天前），之后交付了 6 个任务"),
            "{written}"
        );
        let origin = facts.origin(&m, Lang::Zh);
        assert!(
            origin.starts_with("最初由 李彦宏 在任务「第一个任务」中写下（")
                && origin.ends_with("）；整理时并入了 2 条"),
            "{origin}"
        );
        let found = MemoryFacts { recalls: HashMap::from([("m1".to_string(), (7, now))]), ..facts };
        assert!(found.usage(&m, Lang::Zh).starts_with("被检索 7 次，最近 "));
        assert_eq!(found.attention(&m, &[], now), MemoryAttention::None, "found just now is of use");
        m.who = Actor::User;
        assert!(found.written(&m, Lang::En, now).starts_with("written by the person on "));
    }

    /// Facts with runs delivered at `delivered` (days before `now`) and memory `m1` found as `recalls`.
    fn facts_at(now: i64, delivered: &[i64], recalls: Option<(usize, i64)>) -> MemoryFacts {
        MemoryFacts {
            zone: jiff::tz::TimeZone::UTC,
            recalls: recalls.map(|r| HashMap::from([("m1".to_string(), r)])).unwrap_or_default(),
            delivered: delivered.iter().map(|d| now - d * DAY_MS).collect(),
            first: HashMap::new(),
            merged: HashMap::new(),
        }
    }

    /// A memory needs a look when a file it rests on is gone or changed, when it was never found in a
    /// month with five runs delivered since, or not found in a month with five runs delivered since it
    /// last was; when several hold, the gone file wins, then the changed one, then not being used.
    #[test]
    fn a_memory_needing_a_look_says_why_the_worst_first() {
        use refs::RefState::{Changed, Gone, Same};
        let now = 100 * DAY_MS;
        let mut m = sample("怎么跑测试", "先装依赖");
        m.updated_at = now - 60 * DAY_MS;
        let five_since = [50, 40, 20, 10, 5];
        let files = |states: &[refs::RefState]| -> Vec<(String, refs::RefState)> {
            states.iter().enumerate().map(|(i, s)| (format!("f{i}"), *s)).collect()
        };
        let never = facts_at(now, &five_since, None);
        assert_eq!(never.attention(&m, &[], now), MemoryAttention::NeverUsed);
        assert_eq!(never.attention(&m, &files(&[Same]), now), MemoryAttention::NeverUsed);
        assert_eq!(never.attention(&m, &files(&[Same, Changed]), now), MemoryAttention::RefsChanged);
        assert_eq!(never.attention(&m, &files(&[Changed, Gone]), now), MemoryAttention::RefsGone);
        assert_eq!(facts_at(now, &five_since[1..], None).attention(&m, &[], now), MemoryAttention::None, "four runs");
        m.updated_at = now - 20 * DAY_MS;
        assert_eq!(never.attention(&m, &[], now), MemoryAttention::None, "not a month old");

        m.updated_at = now - 60 * DAY_MS;
        let long = facts_at(now, &[35, 30, 20, 10, 5], Some((3, now - 40 * DAY_MS)));
        assert_eq!(long.attention(&m, &files(&[Same]), now), MemoryAttention::LongUnused);
        assert_eq!(long.attention(&m, &files(&[Changed]), now), MemoryAttention::RefsChanged);
        let lately = facts_at(now, &[35, 30, 20, 10, 5], Some((3, now - 20 * DAY_MS)));
        assert_eq!(lately.attention(&m, &files(&[Same]), now), MemoryAttention::None, "found and its files the same");
        let few_since = facts_at(now, &[45, 42, 20, 10], Some((3, now - 40 * DAY_MS)));
        assert_eq!(few_since.attention(&m, &[], now), MemoryAttention::None, "four runs since it was found");
        m.updated_at = now - 2 * DAY_MS;
        assert_eq!(long.attention(&m, &[], now), MemoryAttention::None, "rewritten since it was last found");
        m.record_status = Some(RecordStatus::Running.as_str().into());
        assert_eq!(long.attention(&m, &files(&[Gone]), now), MemoryAttention::None, "its run is still at work");

        assert_eq!(
            MemoryAttention::ALL.iter().map(|a| (a.label(Lang::Zh), a.tone())).collect::<Vec<_>>(),
            [
                ("依据的文件没了", Tone::Red),
                ("依据的文件变了", Tone::Amber),
                ("从没被用过", Tone::Gray),
                ("很久没被用", Tone::Gray),
                ("", Tone::Gray)
            ]
        );
    }

    /// The consolidation's index puts the memories that need a look first, the worst reason first and
    /// otherwise in the order they came in, with how the files each rests on are now.
    #[test]
    fn the_index_lists_memories_that_need_a_look_first() {
        let root = crate::base::scratch::dir("memory-index");
        std::fs::write(root.join("a.md"), "a").unwrap();
        std::fs::write(root.join("b.md"), "b").unwrap();
        std::fs::write(root.join("c.md"), "c").unwrap();
        let now = 100 * DAY_MS;
        let refs_to = |path: &str| refs::take(&root, &[path.to_string()], Lang::Zh).unwrap();
        let memory = |id: &str, refs: Vec<crate::team::memory::store::MemoryRef>| {
            let mut m = sample(id, "");
            m.id = id.into();
            m.updated_at = now - 60 * DAY_MS;
            m.refs = refs;
            m
        };
        let memories = vec![
            memory("fine", refs_to("a.md")),
            memory("never", vec![]),
            memory("changed", refs_to("b.md")),
            memory("gone", refs_to("c.md")),
        ];
        std::fs::write(root.join("b.md"), "b, changed").unwrap();
        std::fs::remove_file(root.join("c.md")).unwrap();
        let mut facts = facts_at(now, &[50, 40, 20, 10, 5], None);
        facts.recalls = HashMap::from([("fine".to_string(), (2, now)), ("gone".to_string(), (1, now))]);
        let text = index(&memories, &facts, Some(&root), now, Lang::Zh);
        let ids: Vec<&str> = text.lines().skip(1).filter_map(|l| l.strip_prefix("- ")?.split(' ').next()).collect();
        assert_eq!(ids, ["gone", "changed", "never", "fine"], "{text}");
        let line = |id: &str| text.lines().find(|l| l.starts_with(&format!("- {id} "))).unwrap().to_string();
        assert!(
            line("gone").contains("［依据的文件没了］") && line("gone").ends_with("依据：c.md（不在了）"),
            "{text}"
        );
        assert!(
            line("changed").contains("［依据的文件变了］")
                && line("changed").ends_with("依据：b.md（和写下时不一样了）")
        );
        assert!(line("never").contains("［从没被用过］") && !line("never").contains("依据："));
        assert!(!line("fine").contains("］") && line("fine").ends_with("依据：a.md（没变）"), "{text}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
