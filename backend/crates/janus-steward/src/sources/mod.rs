//! Collecting from the sources: each kind is a plugin that turns what it reads into items, and
//! collection keeps them in the database. A folder's files and the session records are read
//! again when they changed; notifications are read from the last one kept on.
//!
//! - Folder: every file under it (hidden ones and `node_modules` aside, a few levels deep, a few
//!   thousand files): its path, size and time, and the beginning of a text file. A file gone from
//!   the folder is dropped.
//! - Sessions: what the person said in each Claude Code, Codex and Pi session (not the agent's
//!   replies nor tools' output), with the project it was in; from the usual directories and any
//!   other the person adds (another profile's). The whole of each session is kept apart from the items, to be
//!   looked up in the conversation (`sessions`).
//! - Notifications: see `notifications` and `notification_items`, every minute; the others every quarter
//!   hour. A source is collected by one collection at a time.

pub(crate) mod bplist;
pub(crate) mod notification_items;
#[cfg(all(test, target_os = "macos"))]
mod notification_tests;
pub(crate) mod notifications;

use crate::Steward;
use crate::connectors::{CollectEvery, Preset, Use, Way};
use crate::store::StewardDb;
use crate::store::notifications::NotificationsDb;
use crate::store::{Check, Item, Place};
use crate::{JanusRecords, Reads, Records, Source, SourceKind};
use anyhow::{Context, Result, bail};
use janus_agents::kinds::{AgentKind, Fit};
use janus_base::lang::Lang;
use janus_base::paths::{Written, said_on};
use janus_base::sys::Os;
use janus_base::{here, tr};
use janus_kernel::when::Try;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How a source's last collection went, and when. One signed out is not collected, so has
/// none: that it needs signing in is read from its sign-in (`Secrets::signed`), not kept here.
#[derive(Clone, Debug)]
pub struct Collected {
    pub at: i64,
    pub outcome: Outcome,
}

/// What came of a collection.
#[derive(Clone, Debug)]
pub enum Outcome {
    /// It went well (whatever it kept).
    Went,
    /// It failed: the error itself, so the page can say what it means (`Problem::of_error`),
    /// and what that means for a connected account: sign in again, a limit, or down.
    Failed { error: Arc<anyhow::Error>, fault: crate::connectors::Fault },
    /// It failed or was cut off before Janus restarted: why is not kept.
    CameToNothing,
}

impl From<Check> for Collected {
    fn from(c: Check) -> Collected {
        match c.went {
            Some(at) if !c.failed() => Collected { at, outcome: Outcome::Went },
            _ => Collected { at: c.tried.at, outcome: Outcome::CameToNothing },
        }
    }
}

impl Collected {
    /// Why it failed; none when it went well.
    pub(crate) fn error(&self) -> Option<&Arc<anyhow::Error>> {
        match &self.outcome {
            Outcome::Went | Outcome::CameToNothing => None,
            Outcome::Failed { error, .. } => Some(error),
        }
    }

    /// What its failure means for a connected account; none when it went well.
    pub(crate) fn fault(&self) -> Option<crate::connectors::Fault> {
        match &self.outcome {
            Outcome::Went | Outcome::CameToNothing => None,
            Outcome::Failed { fault, .. } => Some(*fault),
        }
    }

    /// Whether it came to nothing before Janus restarted, with no word of why.
    pub(crate) fn came_to_nothing(&self) -> bool {
        matches!(self.outcome, Outcome::CameToNothing)
    }

    /// The error's own words, all its causes.
    pub(crate) fn said(&self) -> Option<String> {
        self.error().map(|e| format!("{e:#}"))
    }

    /// Whether the steward's page shows this collection otherwise than `before`: another error,
    /// or another minute in the times it writes ("收集", "看过一遍"), which are to the minute.
    pub(crate) fn shows_otherwise_than(&self, before: &Collected) -> bool {
        const MINUTE: i64 = 60_000;
        self.said() != before.said()
            || self.fault() != before.fault()
            || self.at.div_euclid(MINUTE) != before.at.div_euclid(MINUTE)
    }
}

/// How deep and how much of a folder is read.
const FOLDER_DEPTH: usize = 5;
const FOLDER_FILES: usize = 3000;
/// The beginning of a text file kept, in characters, and the largest file read for it.
const TEXT_HEAD: usize = 1500;
const TEXT_MAX_BYTES: u64 = 256 * 1024;
/// The files read as text.
const TEXT_EXTENSIONS: &[&str] =
    &["md", "markdown", "txt", "text", "org", "csv", "tsv", "json", "yaml", "yml", "toml", "html", "htm", "log"];
/// The newest session records read per directory, what is kept of each, and of each thing said.
const SESSIONS_MAX: usize = 300;
const SESSION_TEXT: usize = 6000;
const SAID_TEXT: usize = 1200;

/// Every file of a folder, as items, with a file's text head only when it changed since `known`;
/// and whether that is all of it. Each folder is read in name order, so a folder past
/// `FOLDER_FILES` gives the same files each time.
fn folder(source: &str, path: &str, known: &std::collections::HashMap<String, i64>) -> Result<(Vec<Item>, bool)> {
    let root = PathBuf::from(path);
    if !root.is_dir() {
        anyhow::bail!("文件夹 {} 不存在", root.display());
    }
    let mut items = vec![];
    let mut stack = vec![(root.clone(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<std::fs::DirEntry> = entries.flatten().collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            let path = e.path();
            if meta.is_dir() {
                if depth + 1 < FOLDER_DEPTH {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            if items.len() >= FOLDER_FILES {
                return Ok((items, false));
            }
            let rel = path.name_from(&root).unwrap_or_else(|| path.written());
            let at = janus_base::util::modified_ms(&meta);
            let ext = path.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            let size = janus_base::text::file_size(meta.len());
            let head = if known.get(&rel) == Some(&at) {
                None
            } else if TEXT_EXTENSIONS.contains(&ext.as_str()) && meta.len() <= TEXT_MAX_BYTES {
                std::fs::read(&path).ok().map(|b| janus_base::text::clip(&String::from_utf8_lossy(&b), TEXT_HEAD))
            } else {
                Some(String::new())
            };
            items.push(Item {
                id: janus_base::util::new_id("i"),
                source: source.to_string(),
                key: rel.clone(),
                title: rel.clone(),
                // An unchanged file keeps the text it has; `collect` leaves it alone.
                body: head.map(|h| format!("{rel}\n{size}\n{h}").trim_end().to_string()).unwrap_or_default(),
                summary: String::new(),
                at,
                link: String::new(),
                place: Place::Whole,
            });
        }
    }
    Ok((items, true))
}

/// The file of a session: where it is, when it last changed and how long it is.
pub(crate) struct RecordFile {
    pub path: PathBuf,
    pub at: i64,
    pub size: i64,
}

/// The record files of a directory, newest first.
pub(crate) fn record_files(records: &Records) -> Vec<RecordFile> {
    fn walk(dir: &Path, depth: u8, of: AgentKind, out: &mut Vec<RecordFile>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let Ok(meta) = e.metadata() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            if meta.is_dir() {
                // A Claude session's subagents are the agent talking to itself, not the person.
                if depth > 0 && name != "subagents" {
                    walk(&e.path(), depth - 1, of, out);
                }
            } else if of.profile().is_session_record(&name) {
                let at = janus_base::util::modified_ms(&meta);
                out.push(RecordFile { path: e.path(), at, size: meta.len() as i64 });
            }
        }
    }
    let mut out = vec![];
    let Some(depth) = records.of.profile().records.as_ref().map(|r| r.layout.depth) else { return vec![] };
    walk(Path::new(&records.path), depth, records.of, &mut out);
    out.sort_by_key(|f| std::cmp::Reverse(f.at));
    out
}

/// Text the person typed, not what a tool or the agent put in their turn.
fn typed(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() || t.starts_with('<') || t.starts_with("Caveat:") || t.starts_with("[Request interrupted") {
        return None;
    }
    Some(janus_base::text::clip(t, SAID_TEXT))
}

/// The text parts of a message's content the person typed: Claude Code's and Pi's messages hold
/// a string or a list of parts.
fn typed_parts(content: &Value) -> Vec<String> {
    match content {
        Value::String(s) => typed(s).into_iter().collect(),
        Value::Array(parts) => {
            parts.iter().filter(|p| p["type"] == "text").filter_map(|p| p["text"].as_str()).filter_map(typed).collect()
        }
        _ => vec![],
    }
}

/// What the person said in one session record, and the project it was in.
fn said(of: AgentKind, file: &Path) -> (Vec<String>, String) {
    let Some(read) = of.profile().records.as_ref().map(|r| r.line) else { return (vec![], String::new()) };
    let mut said = vec![];
    let mut project = String::new();
    let mut from = 0;
    // A part at a time: a session's file can be hundreds of megabytes.
    while let Ok(part) = crate::sessions::lines(file, from) {
        for (_, line) in &part.lines {
            let Ok(v) = serde_json::from_slice::<Value>(line) else { continue };
            let line = read(&v);
            if project.is_empty() {
                project = line.cwd.unwrap_or_default().to_string();
            }
            if let Some(content) = line.said {
                said.extend(typed_parts(content));
            }
        }
        if part.ended {
            break;
        }
        from = part.to;
    }
    (said, project)
}

/// The agents a sessions source reads, by name: every one whose records it can read
/// (`Profile::records`), so a new agent shows up by itself.
fn agent_names(l: Lang) -> String {
    AgentKind::ALL
        .iter()
        .filter(|r| r.profile().keeps_records())
        .map(|r| r.profile().name())
        .collect::<Vec<_>>()
        .join(l.pick("、", ", "))
}

/// Where a source sits on the sources page, and its entry in the add menu.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    /// Folders and agent sessions.
    Mac,
    /// Notifications, Calendar, Reminders and Notes.
    Apple,
    /// The services Janus has presets for: GitHub, Gmail, Notion.
    Accounts,
    /// The MCP servers the person adds.
    Services,
}

impl Part {
    const ALL: [Part; 4] = [Part::Mac, Part::Apple, Part::Accounts, Part::Services];

    fn of(kind: SourceKind, preset: Option<Preset>) -> Part {
        match (kind, preset) {
            (SourceKind::Notifications, _) => Part::Apple,
            (SourceKind::Connector, Some(Preset::Custom)) => Part::Services,
            (SourceKind::Connector, Some(p)) if p.on_this_mac() => Part::Apple,
            (SourceKind::Connector, _) => Part::Accounts,
            (SourceKind::Folder | SourceKind::Sessions, _) => Part::Mac,
        }
    }

    fn title(self, l: Lang) -> String {
        match self {
            Part::Mac => here!(l, "这台 Mac", "This Mac"),
            Part::Apple => tr!(l, "Apple 应用", "Apple apps"),
            Part::Accounts => tr!(l, "账号", "Accounts"),
            Part::Services => tr!(l, "服务", "Services"),
        }
    }

    /// How often its sources are looked at, and what they need: an account at what the person
    /// picked for it (`mine`), what a new one is collected at before there is any.
    fn how(self, mine: &[&Source], l: Lang) -> String {
        match self {
            Part::Mac => tr!(
                l,
                "每 15 分钟看一遍；会话整个存下来，供你问起时查，归纳只用你自己说的话",
                "Looked at every 15 minutes; whole sessions are kept to look up when you ask, and organizing uses only what you said"
            ),
            Part::Apple => tr!(
                l,
                "系统通知每分钟，日历和提醒事项每 5 分钟，备忘录每 15 分钟；系统通知要完整磁盘访问，其余由 macOS 先问你",
                "Notifications every minute, Calendar and Reminders every 5 minutes, Notes every 15; notifications need Full Disk Access, the rest macOS asks you about"
            ),
            Part::Accounts => {
                let paced: Vec<(String, CollectEvery)> = match mine {
                    [] => [Preset::Github, Preset::Gmail, Preset::Notion]
                        .iter()
                        .map(|p| (p.name(l), p.default_every()))
                        .collect(),
                    _ => mine.iter().filter_map(|s| s.connector().map(|c| (s.label(l), c.every))).collect(),
                };
                tr!(l, "{}看一遍；只请求读的权限", "{}; Janus asks only to read", paces(&paced, l))
            }
            Part::Services => tr!(
                l,
                "回答你时用勾上的只读工具查；选了「也收」的，收集的 Agent 按卡片上选的间隔、照你想收的去收",
                "Looked into with the read-only tools you ticked when answering you; set to collect, the collecting agent also collects what you want from it, as often as its card says"
            ),
        }
    }
}

/// Names with how often each is collected, those collected alike together, the most often first:
/// 「GitHub 和 Gmail 每 5 分钟、Notion 每 15 分钟」.
fn paces(paced: &[(String, CollectEvery)], l: Lang) -> String {
    CollectEvery::ALL
        .iter()
        .filter_map(|&every| {
            let names: Vec<&str> = paced.iter().filter(|(_, e)| *e == every).map(|(n, _)| n.as_str()).collect();
            let (last, rest) = names.split_last()?;
            let names = match rest {
                [] => last.to_string(),
                _ => format!("{}{}{last}", rest.join(l.pick("、", ", ")), l.pick(" 和 ", " and ")),
            };
            Some(format!("{names} {}", every.words(l)))
        })
        .collect::<Vec<_>>()
        .join(l.pick("、", ", "))
}

/// The sources page in parts, each with the sources in it and its entries in the add menu.
/// What there is one of on this Mac (notifications, each Apple app) is `added` once it is there,
/// its line saying so, and the app greys it; agent sessions, one source too, takes another
/// account's folder on the one there (`source`). Under a part the page offers (`suggest`, after
/// `hint`) everything when it holds nothing, else what there is one of and is not there yet.
/// Where there are no Apple apps their part is left out; `presets` has none of them then.
pub(super) fn parts(sources: &[Source], presets: &Value, apple_apps: bool, l: Lang) -> Value {
    let preset_of = |s: &Source| s.connector().map(|c| c.preset);
    let mut entries = vec![
        (SourceKind::Folder, None, tr!(l, "文件夹…", "Folder…"), tr!(l, "读里面的文件", "The files in it")),
        (SourceKind::Sessions, None, tr!(l, "Agent 会话", "Agent sessions"), agent_names(l)),
        (
            SourceKind::Notifications,
            None,
            tr!(l, "系统通知", "Notifications"),
            tr!(l, "你选的应用", "The apps you pick"),
        ),
    ];
    for p in presets.as_array().into_iter().flatten() {
        if let Some(preset) = p["preset"].as_str().and_then(Preset::parse) {
            let (name, sub) = (p["name"].as_str().unwrap_or_default(), p["sub"].as_str().unwrap_or_default());
            entries.push((SourceKind::Connector, Some(preset), name.to_string(), sub.to_string()));
        }
    }
    let parts: Vec<Value> = Part::ALL
        .iter()
        .filter(|part| apple_apps || **part != Part::Apple)
        .map(|&part| {
            let mine: Vec<&Source> = sources.iter().filter(|s| Part::of(s.kind(), preset_of(s)) == part).collect();
            let items: Vec<Value> = entries
                .iter()
                .filter(|(kind, preset, ..)| Part::of(*kind, *preset) == part)
                .map(|(kind, preset, name, sub)| {
                    let single = kind.only_one() || preset.is_some_and(Preset::on_this_mac);
                    let one = mine.iter().find(|s| single && s.kind() == *kind && preset_of(s) == *preset);
                    let (added, sub) = match one {
                        Some(_) if *kind == SourceKind::Sessions => {
                            (false, tr!(l, "加另一个账号的目录…", "Another account's folder…"))
                        }
                        Some(_) => (true, tr!(l, "已添加", "Added")),
                        None => (false, sub.clone()),
                    };
                    json!({
                        "kind": kind,
                        "preset": preset,
                        "name": name,
                        "sub": sub,
                        "added": added,
                        "source": one.map(|s| s.id.as_str()),
                        "suggest": mine.is_empty() || (single && one.is_none()),
                    })
                })
                .collect();
            let hint = if mine.is_empty() {
                Some(tr!(l, "还没有。加", "None yet. Add"))
            } else if items.iter().any(|i| i["suggest"] == true) {
                Some(tr!(l, "还能加", "You can also add"))
            } else {
                None
            };
            json!({
                "title": part.title(l),
                "how": part.how(&mine, l),
                "sources": mine.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
                "items": items,
                "hint": hint,
            })
        })
        .collect();
    json!(parts)
}

/// How the app words picking a folder of session records.
pub(super) fn sessions_words(home: &Path, l: Lang) -> Value {
    let all = agent_names(l);
    let homes = AgentKind::ALL
        .iter()
        .filter(|r| r.profile().keeps_records())
        .map(|r| said_on(Os::HERE, home, r.profile().home_folder()))
        .collect::<Vec<_>>()
        .join(l.pick("、", ", "));
    json!({
        "pick": tr!(
            l,
            "选 {all} 的目录（如 {homes}），另一个账号或 profile 的目录，或其中存会话记录的目录",
            "Pick the folder of {all} (like {homes}), another account's or profile's, or the session records in it"
        ),
    })
}

/// The key of a Janus run's item: which conversations and which run.
fn janus_key(records: JanusRecords, run: &str) -> String {
    format!("janus:{records}:{run}")
}

/// A source the person adds (`POST /api/steward/sources`): its kind and its fields.
#[derive(Deserialize)]
pub struct NewSource {
    pub kind: SourceKind,
    #[serde(flatten)]
    pub edit: SourceEdit,
}

/// What a change to a source names (`PUT /api/steward/sources/{id}`); the rest stays. `path` is a
/// folder's; `records` and `janus` a sessions source's; `apps` (every app it collects) and `app`
/// (one app collected or not) a notifications source's; `want` a connected account's.
#[derive(Deserialize, Default)]
pub struct SourceEdit {
    pub name: Option<String>,
    pub enabled: Option<bool>,
    pub path: Option<String>,
    pub records: Option<Vec<RecordsAsked>>,
    pub janus: Option<Vec<JanusRecords>>,
    pub apps: Option<Vec<String>>,
    pub app: Option<AppAsked>,
    /// What the person wants collected from a connected account (`Connector::want`).
    pub want: Option<String>,
    /// How a server of the person's own is used: only looked into, or collected from too.
    pub uses: Option<crate::connectors::Use>,
    /// How often the steward proposes tidying a folder.
    pub tidy: Option<crate::TidyEvery>,
    /// How often a connected account is collected (`Connector::every`).
    pub every: Option<CollectEvery>,
}

/// A folder of session records as the app sends it: one already read names its agent (`of`); one
/// the person just picked does not, and is worked out from the folder.
#[derive(Deserialize)]
pub struct RecordsAsked {
    of: Option<AgentKind>,
    path: String,
}

/// A folder the person gave for session records, as it is read: whichever agent's folder it is
/// (Claude Code's, Codex's or Pi's root, a profile's folder, or the records folder itself), the
/// records in it (`AgentKind::records_from`, `AgentKind::fits`). An empty `sessions` folder could be
/// Codex's or Pi's: its path says whose (`.codex`, `.pi`).
fn records_dir(r: RecordsAsked, home: &Path) -> Result<Records> {
    let p = janus_base::util::expand_home(r.path.trim(), home);
    if !p.is_absolute() || !p.is_dir() {
        anyhow::bail!("目录 {} 不存在", p.display());
    }
    let agents = r.of.map_or_else(|| AgentKind::ALL.to_vec(), |of| vec![of]);
    let found: Vec<(AgentKind, PathBuf, Fit)> = agents
        .into_iter()
        .flat_map(|of| of.profile().records_from(&p).into_iter().map(move |d| (of, d.clone(), of.profile().fits(&d))))
        .collect();
    // Records laid out as an agent's win over an empty folder that could be anyone's.
    let best = found.iter().map(|f| f.2).max().unwrap_or(Fit::No);
    let found: Vec<(AgentKind, PathBuf)> =
        found.into_iter().filter(|f| best > Fit::No && f.2 == best).map(|(of, d, _)| (of, d)).collect();
    let pick = match found.as_slice() {
        [one] => Some(one.clone()),
        many => {
            many.iter().find(|(of, d)| d.components().any(|c| c.as_os_str() == of.profile().home_folder())).cloned()
        }
    };
    let (of, dir) = match (pick, r.of) {
        (Some(found), _) => found,
        // A folder read before keeps its agent, laid out as it may be.
        (None, Some(of)) => (of, p),
        (None, None) => anyhow::bail!(
            "认不出 {} 是哪个 Agent 的会话目录：{}",
            p.display(),
            sessions_words(home, Lang::Zh)["pick"].as_str().unwrap_or_default()
        ),
    };
    Ok(Records { of, path: dir.written() })
}

/// The keys of the items collected of kept session `key`: a file's is its own, one of Janus's records'
/// is under what it is, a chat or a goal run.
pub(crate) fn item_keys_of(key: &str) -> Vec<String> {
    match key.strip_prefix(&crate::sessions::janus_session("")) {
        Some(id) => JanusRecords::ALL.iter().map(|r| janus_key(*r, id)).collect(),
        None => vec![key.to_string()],
    }
}

/// What the person said in each session of `records` that is new or changed since `known`, but those they
/// deleted what was kept of (`dropped`).
fn sessions(
    source: &str,
    records: &[Records],
    known: &std::collections::HashMap<String, i64>,
    dropped: &std::collections::HashSet<String>,
) -> Vec<Item> {
    let mut items = vec![];
    for records in records {
        let agent = records.of.profile().name();
        for RecordFile { path: file, at, .. } in record_files(records).into_iter().take(SESSIONS_MAX) {
            let key = file.written();
            if known.get(&key) == Some(&at) || dropped.contains(&key) {
                continue;
            }
            let (said, project) = said(records.of, &file);
            let Some(first) = said.first() else { continue };
            let body = format!("{agent} · {project}\n\n{}", said.join("\n---\n"));
            items.push(Item {
                id: janus_base::util::new_id("i"),
                source: source.to_string(),
                key,
                title: format!("{agent} · {}", janus_base::text::one_line(first, 80)),
                body: janus_base::text::clip(&body, SESSION_TEXT),
                summary: String::new(),
                at,
                link: String::new(),
                place: Place::Records(records.path.clone()),
            });
        }
    }
    items
}

/// When a connector is collected: on the minute's tick once it is due (its `every`),
/// or now, as the person asked or before a look (still not twice in a minute). Other sources are
/// read whenever they are collected. When one began on its own is on record, so a restart neither
/// starts its interval over nor leaves out one missed (`janus_kernel::when`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    WhenDue,
    Now,
    /// Just connected, or switched to collecting: at once, and on its own from then on.
    First,
}

/// One app of a notifications source collected or not, as the app sends it.
#[derive(Deserialize)]
pub struct AppAsked {
    app: String,
    collect: bool,
}

impl Steward {
    /// Collect every source now, as the person asked (「现在收一遍」): connected accounts too, by
    /// the collecting agent. One at a time; the page's button says it is under way (`look`) until
    /// it is done, even when the person's request went away before.
    pub async fn collect_steward_now(self: &Arc<Self>) -> Result<Value> {
        let Some(now) = self.state.collecting_now.raise() else { anyhow::bail!("正在收，等这一遍收完") };
        self.steward_changed();
        // Whole sessions take longer: the person does not wait for them.
        self.read_sessions_soon();
        let app = self.clone();
        let done = {
            let app = app.clone();
            now.then(move || app.steward_changed())
        };
        tokio::spawn(async move {
            let _done = done;
            app.collect_steward(SourceKind::ALL, Pace::Now).await
        })
        .await?
    }

    /// Collect every enabled source of `kinds` now, one after the other, and the connected
    /// accounts in one run of their agent, each connector at `pace`; how each went is kept for the
    /// view, which hears of it only when something came in or a source's error changed. Nothing is
    /// collected before the person consented.
    // @project-doc docs/domains/20261206-steward_sources.md#sources
    pub async fn collect_steward(self: &Arc<Self>, kinds: &[SourceKind], pace: Pace) -> Result<Value> {
        let mut total = self.collect_by_rules(kinds, pace).await?;
        if kinds.contains(&SourceKind::Connector) {
            total += self.collect_and_note_accounts(pace).await?;
        }
        let note = match total {
            0 => tr!(self.k.language(), "没有新内容", "Nothing new"),
            _ => tr!(self.k.language(), "收进 {total} 条新内容", "Collected {total} new items"),
        };
        Ok(json!({ "new": total, "note": note }))
    }

    /// `collect_steward`'s sources that are read by fixed rules, with no model: how many items are
    /// new.
    pub(crate) async fn collect_by_rules(self: &Arc<Self>, kinds: &[SourceKind], pace: Pace) -> Result<usize> {
        let settings = self.steward_settings()?;
        if settings.consented_at.is_none() {
            anyhow::bail!("还没有同意管家读取这些信息");
        }
        let mut went = vec![];
        for source in self.k.db.list::<Source>()?.into_iter().filter(|s| s.enabled && kinds.contains(&s.kind())) {
            went.extend(self.collect_and_note(&source.id, pace).await?);
        }
        Ok(self.tell_collected(&went))
    }

    /// The connected accounts due at `pace`, collected in one run of their agent and noted: how
    /// many items are new.
    pub(crate) async fn collect_and_note_accounts(self: &Arc<Self>, pace: Pace) -> Result<usize> {
        let mut went = vec![];
        for (id, result) in self.collect_accounts(None, pace).await? {
            went.extend(self.note_collected(&id, result.map(Some))?);
        }
        Ok(self.tell_collected(&went))
    }

    /// How many items came in over the sources that `went` (`note_collected`); the page hears of
    /// it when any did, or when a source shows otherwise.
    fn tell_collected(&self, went: &[(usize, bool)]) -> usize {
        let total = went.iter().map(|(n, _)| n).sum();
        if total > 0 || went.iter().any(|(_, changed)| *changed) {
            self.steward_changed();
        }
        total
    }

    /// Collect source `id` once, but a connected account (`collect_accounts` collects those
    /// together), and note how it went.
    async fn collect_and_note(self: &Arc<Self>, id: &str, pace: Pace) -> Result<Option<(usize, bool)>> {
        let Some(source) = self.k.db.get::<Source>(id)? else { return Ok(None) };
        let result = match source.connector().map(|c| &c.way) {
            Some(Way::Apple) => self.collect_apple(id, pace).await,
            Some(Way::Mail | Way::Mcp { .. }) => return Ok(None),
            None => {
                let app = self.clone();
                let id = id.to_string();
                tokio::task::spawn_blocking(move || app.collect_source(&id)).await?
            }
        };
        self.note_collected(id, result)
    }

    /// Note how collecting source `id` went (`result`: how many items are new, none when it was
    /// not collected): how many are new, and whether the page shows otherwise now.
    fn note_collected(&self, id: &str, result: Result<Option<usize>>) -> Result<Option<(usize, bool)>> {
        let now = janus_base::util::now_ms();
        let (n, collected) = match result {
            Ok(None) => return Ok(None),
            Ok(Some(n)) => {
                self.keep_check(id, |db| db.note_check_went(id, now))?;
                (n, Collected { at: now, outcome: Outcome::Went })
            }
            Err(e) => {
                let fault = crate::connectors::fault_of(&e);
                (0, Collected { at: now, outcome: Outcome::Failed { error: Arc::new(e), fault } })
            }
        };
        // Kept only while the source is: one removed while it was read leaves no state behind.
        let mut all = self.state.collected.lock().unwrap();
        if self.k.db.get::<Source>(id)?.is_none() {
            return Ok(None);
        }
        let before = all.insert(id.to_string(), collected.clone());
        // A look that found nothing still moves the time the page shows: the app hears of it
        // once that minute changes, not on every look.
        Ok(Some((n, before.is_none_or(|b| collected.shows_otherwise_than(&b)))))
    }

    /// Connector `id` begins to be collected at `pace`, for `t`: on record before it does, unless
    /// the person asked for it, so one cut off half way is known after a restart.
    pub(crate) fn note_collecting(&self, id: &str, pace: Pace, t: &Try) -> Result<()> {
        match pace {
            Pace::Now => Ok(()),
            Pace::WhenDue | Pace::First => self.keep_check(id, |db| db.note_check(id, t)),
        }
    }

    /// Write when connector `id` was collected, but not after the person removed it, signed it out
    /// or withdrew their consent meanwhile: those forget it. Other sources keep no such time: they
    /// are read by fixed rules from where they were, so reading them again costs nothing.
    fn keep_check(&self, id: &str, write: impl FnOnce(&janus_store::Db) -> Result<()>) -> Result<()> {
        let _acting = self.state.acting.lock().unwrap();
        let Some(source) = self.k.db.get::<Source>(id)? else { return Ok(()) };
        let Some(login) = source.connector().map(|c| c.login()) else { return Ok(()) };
        let on = self.steward_settings()?.consented_at.is_some();
        if on && self.connector_secrets(id, login).is_ok_and(|x| x.signed(login)) { write(&self.k.db) } else { Ok(()) }
    }

    /// Forget how and when connector `id` was collected (none: every one): it is signed in anew,
    /// signed out or removed, or the consent is withdrawn.
    pub(crate) fn forget_collected(&self, id: Option<&str>) -> Result<()> {
        self.state.collected.lock().unwrap().retain(|s, _| id.is_some_and(|id| id != s));
        self.k.db.forget_checks(id)
    }

    /// How each source's last collection went: as it was told this time, else what is on record of a
    /// connector from before Janus restarted, whose collection under way is not one that failed.
    pub(crate) fn collected(&self) -> Result<HashMap<String, Collected>> {
        let mut all: HashMap<String, Collected> = HashMap::new();
        for (id, c) in self.k.db.checks()? {
            let shown = match c.went {
                Some(at) if self.state.sources.is_held(&id) => Some(Collected { at, outcome: Outcome::Went }),
                None if self.state.sources.is_held(&id) => None,
                _ => Some(c.into()),
            };
            all.extend(shown.map(|c| (id, c)));
        }
        all.extend(self.state.collected.lock().unwrap().iter().map(|(id, c)| (id.clone(), c.clone())));
        Ok(all)
    }

    /// Collect source `id` now, as its first collection once it was connected.
    pub(crate) async fn collect_steward_one(self: &Arc<Self>, id: &str) -> Result<()> {
        let account = self.k.db.get::<Source>(id)?.is_some_and(|s| s.connector().is_some_and(|c| c.way != Way::Apple));
        let mut news = false;
        if account {
            for (id, result) in self.collect_accounts(Some(id), Pace::First).await? {
                news |= self.note_collected(&id, result.map(Some))?.is_some();
            }
        } else {
            news = self.collect_and_note(id, Pace::First).await?.is_some();
        }
        if news {
            self.steward_changed();
        }
        Ok(())
    }

    /// Collect one source, while no other collection does: keep what is new or changed, drop a
    /// folder's files that are gone. The source is read again once its turn comes, so a collection
    /// that waited uses what the person set meanwhile, and none comes after the source was turned
    /// off or removed, or consent withdrawn. How many items are new or changed comes back; none
    /// when it was not collected.
    fn collect_source(&self, id: &str) -> Result<Option<usize>> {
        let _one = self.state.sources.hold(id);
        let Some(source) = self.k.db.get::<Source>(id)?.filter(|s| s.enabled) else { return Ok(None) };
        if self.steward_settings()?.consented_at.is_none() {
            return Ok(None);
        }
        let new = match &source.reads {
            // Collected on its own (`collect_apple`, `collect_accounts`).
            Reads::Connector(_) => return Ok(None),
            Reads::Folder { path, .. } => {
                let known = self.k.db.item_keys(&source.id)?;
                let (items, whole) = folder(&source.id, path, &known)?;
                // A file is gone only when the whole folder was read: past the most it reads,
                // what it did not get to is not taken for removed.
                if whole {
                    let present: std::collections::HashSet<&str> = items.iter().map(|i| i.key.as_str()).collect();
                    let gone: Vec<String> = known.keys().filter(|k| !present.contains(k.as_str())).cloned().collect();
                    self.k.db.drop_items(&source.id, &gone)?;
                }
                // A file unchanged since it was kept is not read again.
                let items: Vec<_> = items.into_iter().filter(|i| !i.body.is_empty()).collect();
                self.k.db.keep_items(&source.id, &items, &[])?
            }
            Reads::Sessions { janus, records } => {
                let known = self.k.db.item_keys(&source.id)?;
                let dropped = self.dropped_sessions()?;
                let own = self.janus_items(&source.id, janus, &dropped)?;
                let files = sessions(&source.id, records, &known, &dropped);
                self.k.db.keep_record_items(&source.id, &own)? + self.k.db.keep_items(&source.id, &files, &[])?
            }
            Reads::Notifications { path, .. } => self.collect_notifications(&source, Path::new(path))?,
        };
        Ok(Some(new))
    }

    /// What the person said in Janus's own chats and goal runs that `source` reads, one item a
    /// run: a goal run's goal first, then their messages, without slash commands (a team's
    /// `/goal` is Janus wrapping the goal) or what they took back. Each is compared whole on
    /// saving, so only a run with something new is written again. Each comes with its run's id.
    pub(crate) fn janus_items(
        &self,
        source: &str,
        janus: &[JanusRecords],
        dropped: &std::collections::HashSet<String>,
    ) -> Result<Vec<(String, Item)>> {
        let l = self.k.language();
        let mut items = vec![];
        for &records in janus {
            let label = records.label(l);
            for w in self.k.db.person_words(records.record_kind(), SESSIONS_MAX)? {
                if dropped.contains(&crate::sessions::janus_session(&w.run)) {
                    continue;
                }
                let goal = (records == JanusRecords::Runs).then(|| (w.goal.clone(), w.created_at));
                let said: Vec<(String, i64)> = goal
                    .into_iter()
                    .chain(w.said)
                    .filter(|(t, _)| !t.trim().is_empty() && !t.trim_start().starts_with('/'))
                    .collect();
                let Some((first, _)) = said.first() else { continue };
                let at = said.iter().map(|s| s.1).max().unwrap_or(w.created_at);
                let texts: Vec<&str> = said.iter().map(|s| s.0.as_str()).collect();
                let body = format!("{label} · {}\n\n{}", w.place, texts.join("\n---\n"));
                let item = Item {
                    id: janus_base::util::new_id("i"),
                    source: source.to_string(),
                    key: janus_key(records, &w.run),
                    title: format!("{label} · {}", janus_base::text::one_line(first, 80)),
                    body: janus_base::text::clip(&body, SESSION_TEXT),
                    summary: String::new(),
                    at,
                    link: String::new(),
                    place: Place::Janus(records),
                };
                items.push((w.run, item));
            }
        }
        Ok(items)
    }

    /// Add a source from the app: `kind` and its fields. A sessions source without `records`
    /// reads Janus's chats and goal runs, and each agent's usual place in the person's home that
    /// is there; a notifications source reads Notification Center's database.
    pub fn add_steward_source(&self, ask: NewSource) -> Result<Value> {
        let _acting = self.state.acting.lock().unwrap();
        let kind = ask.kind;
        if kind == SourceKind::Notifications && !self.k.cfg.features.apple_apps {
            bail!("系统通知只能在 Mac 上收");
        }
        // One of each: two would read the same sessions or notifications, and tell each twice.
        if kind.only_one() && self.k.db.list::<Source>()?.iter().any(|s| s.kind() == kind) {
            match kind {
                SourceKind::Notifications => bail!("已经有一个系统通知信息源了：在它上面选要读的应用"),
                _ => bail!("已经有一个 Agent 会话信息源了：在它上面添加目录"),
            }
        }
        let home = &self.k.cfg.host_home;
        let reads = match kind {
            SourceKind::Folder => Reads::Folder { path: String::new(), tidy: crate::TidyEvery::Off },
            // The usual places, where they are; others (another profile's) the person adds.
            SourceKind::Sessions => Reads::Sessions {
                janus: JanusRecords::ALL.to_vec(),
                records: AgentKind::ALL
                    .iter()
                    .flat_map(|&of| {
                        of.profile()
                            .records_from(&home.at(of.profile().home.trim_start_matches("~/")))
                            .into_iter()
                            .map(move |p| Records { of, path: p.written() })
                    })
                    .collect(),
            },
            SourceKind::Notifications => {
                Reads::Notifications { path: notifications::default_path(home).written(), apps: vec![] }
            }
            // An account is connected through its sign-in (`connect_begin`), not added here.
            SourceKind::Connector => anyhow::bail!("连接账号要走「添加 › 连接」"),
        };
        let mut source = Source {
            id: janus_base::util::new_id("s"),
            name: String::new(),
            enabled: true,
            reads,
            created_at: janus_base::util::now_ms(),
        };
        self.edit_source(&mut source, ask.edit)?;
        self.k.db.put(&source, janus_base::util::now_ms())?;
        if source.kind() == SourceKind::Sessions {
            self.read_sessions_soon();
        }
        self.steward_changed();
        Ok(serde_json::to_value(&source)?)
    }

    /// Change a source: what `ask` names.
    pub fn update_steward_source(self: &Arc<Self>, id: &str, ask: SourceEdit) -> Result<Option<Value>> {
        let _acting = self.state.acting.lock().unwrap();
        // Changed between its collections: one under way, which read the source as it was, keeps
        // what it read before what is no longer read goes; the next reads it as changed.
        // A connected account's collection is a run of its agent: a change does not wait for it
        // (what it keeps is checked against the source as it is then).
        let local = self.k.db.get::<Source>(id)?.is_some_and(|s| s.kind() != SourceKind::Connector);
        let _collecting = local.then(|| self.state.sources.hold(id));
        let Some(mut source) = self.k.db.get::<Source>(id)? else { return Ok(None) };
        let was = source.connector().map(|c| c.uses);
        self.edit_source(&mut source, ask)?;
        if !self.k.db.replace(&source, janus_base::util::now_ms())? {
            return Ok(None);
        }
        // Switched to collecting: the first collection starts now, not at its next turn.
        let uses = source.connector().map(|c| c.uses);
        if uses == Some(Use::Collect) && was != uses {
            self.collect_first(id);
        }
        // What came from a directory or a kind of Janus conversation no longer read goes with
        // it, by the place each item came from; the rest stays, however old.
        if let Reads::Sessions { janus, records } = &source.reads {
            self.k.db.drop_items_unread(&source.id, janus, records)?;
            self.drop_sessions_unread(janus, records)?;
        }
        self.steward_changed();
        Ok(Some(serde_json::to_value(&source)?))
    }

    fn edit_source(&self, source: &mut Source, ask: SourceEdit) -> Result<()> {
        if let Some(name) = ask.name {
            source.name = name.trim().to_string();
        }
        if let Some(on) = ask.enabled {
            source.enabled = on;
        }
        if let Some(u) = ask.uses {
            let c = source.connector_mut().filter(|c| c.preset == Preset::Custom);
            c.context("只有自己加的 MCP 服务器能在只查和也收之间切换")?.uses = u;
        }
        // How often an account is collected, from its next collection on; an app on this Mac is
        // read at its preset's.
        if let Some(every) = ask.every {
            let c = source.connector_mut().filter(|c| c.preset.is_account());
            c.context("只有连接的账号能改多久收一次，本机应用按固定的间隔收")?.every = every;
        }
        // What the person wants of an account; emptied, what its preset wants at first.
        if let (Some(c), Some(want)) = (source.connector_mut(), ask.want) {
            c.want = crate::connectors::checked_want(&want)?;
            if c.want.is_empty() {
                c.want = c.preset.default_want(self.k.language());
            }
        }
        // The apps it collects as they are, for one turned on or off.
        let collected: Vec<String> = source.collected_apps().map(str::to_string).collect();
        match &mut source.reads {
            Reads::Folder { path: folder, tidy } => {
                if let Some(path) = &ask.path {
                    let p = janus_base::util::expand_home(path.trim(), &self.k.cfg.host_home);
                    if !p.is_absolute() || !p.is_dir() {
                        anyhow::bail!("文件夹 {} 不存在", p.display());
                    }
                    *folder = p.written();
                }
                if folder.is_empty() {
                    anyhow::bail!("要选一个文件夹");
                }
                if let Some(every) = ask.tidy {
                    if every != crate::TidyEvery::Off && !self.has_a_trash() {
                        bail!("这台电脑上还不能收拾文件夹：Janus 还不能把文件移到回收站");
                    }
                    *tidy = every;
                }
            }
            Reads::Sessions { janus, records } => {
                if let Some(asked) = ask.records {
                    records.clear();
                    for r in asked {
                        let r = records_dir(r, &self.k.cfg.host_home)?;
                        if !records.contains(&r) {
                            records.push(r);
                        }
                    }
                }
                if let Some(asked) = ask.janus {
                    // Always in the same order, whichever the person added back first.
                    *janus = JanusRecords::ALL.iter().copied().filter(|r| asked.contains(r)).collect();
                }
            }
            Reads::Notifications { apps, .. } if ask.apps.is_some() || ask.app.is_some() => {
                let asked: Vec<String> = match (ask.app, ask.apps) {
                    // One app on or off; the others stay as they are.
                    (Some(one), _) => {
                        let mut all: Vec<String> = collected.into_iter().filter(|a| *a != one.app).collect();
                        if one.collect {
                            all.push(one.app);
                        }
                        all
                    }
                    (None, apps) => apps.unwrap_or_default(),
                };
                apps.clear();
                for app in asked {
                    if notifications::over_red_line(&app) {
                        bail!("管家不读短信、通讯录和照片，它们的通知也不读");
                    }
                    if !apps.contains(&app) {
                        apps.push(app);
                    }
                }
            }
            Reads::Notifications { .. } | Reads::Connector(_) => {}
        }
        Ok(())
    }

    /// Remove a source, every item it collected and what it skipped, and its sign-in.
    pub fn remove_steward_source(&self, id: &str) -> Result<bool> {
        let _acting = self.state.acting.lock().unwrap();
        let sessions = self.k.db.get::<Source>(id)?.is_some_and(|s| s.kind() == SourceKind::Sessions);
        if !self.k.db.remove_source(id)? {
            return Ok(false);
        }
        if sessions {
            self.drop_sessions_unread(&[], &[])?;
        }
        self.state.collected.lock().unwrap().remove(id);
        // Its sign-in goes with it; the service's own grant the person revokes there.
        self.state.connectors.drop_source(id);
        crate::remove_kept(&self.k.cfg.layout.steward_source_secrets(id))?;
        self.steward_changed();
        Ok(true)
    }

    /// The apps with notifications, most first, for picking which a notifications source
    /// collects; then those it collects that have none left (count 0), so they stay in sight.
    /// `line` says when Notification Center has none at all; `note` what collecting one means.
    pub fn notification_apps(&self, id: &str) -> Result<Value> {
        let l = self.k.language();
        let source = self.k.db.get::<Source>(id)?.context("没有这个信息源")?;
        let Reads::Notifications { path, .. } = &source.reads else { bail!("这不是系统通知信息源") };
        let mut apps = notifications::apps(Path::new(path), l)?;
        let line =
            apps.is_empty().then(|| tr!(l, "通知中心里还没有通知", "Notification Center has no notifications yet"));
        let mut left: Vec<&str> = source.collected_apps().filter(|p| !apps.iter().any(|a| a["app"] == *p)).collect();
        left.sort();
        apps.extend(left.into_iter().map(|app| json!({ "app": app, "count": 0 })));
        let note = tr!(
            l,
            "勾上的应用，它的通知每分钟收进来一次，归纳时记成跟进和 Wiki。通知只存在这台 Mac 上，归纳时发给你选的模型。",
            "The notifications of the apps ticked come in every minute, and the looks over what came in turn them into follow-ups and the wiki. They stay on this Mac, and go to your model when looked over."
        );
        Ok(json!({ "apps": apps, "line": line, "note": note }))
    }
}
