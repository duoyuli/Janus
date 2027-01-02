//! What reaches a session from the resource library, as `/janus:mcp` and `/janus:skills` show it
//! over its composer: each MCP server the run's router serves it, how preparing it went, how often
//! this session called it and the tools it listed; each skill it was given, where it came from and
//! how often this session read it; and why one was not given. View only: nothing here turns a
//! resource on or off.

use janus_base::lang::Lang;
use janus_base::tr;
use janus_library::view::{WarmStatus, origin, tools_title, warm_status};
use janus_library::{McpTool, Warm};
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

/// The session's resources, in the reader's words.
#[derive(Clone, Debug, Serialize)]
pub struct Resources {
    pub mcp: Section<McpRow>,
    pub skills: Section<SkillRow>,
    /// The footer that opens Settings › Library.
    pub manage: String,
}

/// One kind of resource: its title, a line on how it reaches the session, what shows without
/// any, and a line at the end.
#[derive(Clone, Debug, Serialize)]
pub struct Section<R> {
    pub title: String,
    pub caption: String,
    pub empty: Option<String>,
    pub rows: Vec<R>,
    pub footer: Option<String>,
}

/// An MCP server of the session.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpRow {
    /// Its library item, while the library still has it: 「重新准备」 prepares it.
    pub item: Option<String>,
    pub name: String,
    /// How preparing it went, the line the library shows too.
    pub status: Option<WarmStatus>,
    /// Instead of a status: why the session was not given it, or that it left the library.
    pub note: Option<String>,
    /// 「本会话调用 3 次」.
    pub calls: String,
    pub last_error: Option<String>,
    pub tools_title: String,
    pub tools: Vec<McpTool>,
}

/// A skill of the session.
#[derive(Clone, Debug, Serialize)]
pub struct SkillRow {
    /// Its library item, while the library still has it: its SKILL.md opens from it.
    pub item: Option<String>,
    pub name: String,
    pub description: String,
    /// Where it came from.
    pub origin: String,
    /// 「本会话用过 2 次」.
    pub used: String,
    /// Why the session was not given it.
    pub skipped: Option<String>,
}

/// The resources of a session. `delivered` is what its opening recorded (`config.resources`),
/// none before it opened; `events` its own `mcp.routed` and `skill.used`; `library` the library's
/// items now, by id; `agent_mcp`: its Agent offers its own `/mcp`.
pub fn resources(
    delivered: Option<&Value>,
    events: &[&Event],
    library: &HashMap<String, Value>,
    warm: &dyn Fn(&str, &str) -> Option<Warm>,
    agent_mcp: bool,
    l: Lang,
) -> Resources {
    let given: &[Value] = delivered.and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let of = |kind: &str| given.iter().filter(|d| d["kind"] == kind).collect::<Vec<_>>();
    let data = |e: &&Event| e.data.clone().unwrap_or_default();
    let mcp_rows: Vec<McpRow> = of("mcp")
        .into_iter()
        .map(|d| {
            let name = text(&d["name"]);
            let calls: Vec<Value> = events
                .iter()
                .filter(|e| e.kind() == EventKind::McpRouted)
                .map(data)
                .filter(|c| c["server"] == name.as_str())
                .collect();
            let last_error = calls
                .iter()
                .rev()
                .find_map(|c| c["error"].as_str().filter(|e| !e.is_empty()))
                .map(|e| tr!(l, "上次出错：{e}", "Last error: {e}"));
            let item = library.get(&text(&d["item"])).filter(|i| i["kind"] == "mcp");
            let tools: Vec<McpTool> =
                item.and_then(|i| serde_json::from_value(i["tools"].clone()).ok()).unwrap_or_default();
            let note = skipped(d, l)
                .or_else(|| item.is_none().then(|| l.pick("已从资源库删除", "Deleted from the library").to_string()));
            let status = item.filter(|_| note.is_none()).map(|i| {
                let warm = warm(&text(&i["id"]), &text(&i["revision"]));
                warm_status(warm.as_ref(), i["server"]["transport"] == "stdio", l)
            });
            McpRow {
                item: item.map(|i| text(&i["id"])),
                name,
                status,
                note,
                calls: times(calls.len(), l.pick("本会话还没调用过", "Not called in this session yet"), |n| {
                    tr!(l, "本会话调用 {n} 次", "Called {n} times in this session")
                }),
                last_error,
                tools_title: tools_title(tools.len(), l),
                tools,
            }
        })
        .collect();
    let skill_rows: Vec<SkillRow> = of("skill")
        .into_iter()
        .map(|d| {
            let id = text(&d["item"]);
            let item = library.get(&id).filter(|i| i["kind"] == "skill");
            let used = events
                .iter()
                .filter(|e| e.kind() == EventKind::SkillUsed)
                .filter(|e| data(e)["item"] == id.as_str())
                .count();
            SkillRow {
                item: item.map(|_| id.clone()),
                name: text(&d["name"]),
                description: item.map(|i| text(&i["description"])).unwrap_or_default(),
                origin: item
                    .map_or_else(|| l.pick("已从资源库删除", "Deleted from the library").to_string(), |i| origin(i, l)),
                used: times(used, l.pick("本会话还没用过", "Not used in this session yet"), |n| {
                    tr!(l, "本会话用过 {n} 次", "Used {n} times in this session")
                }),
                skipped: skipped(d, l),
            }
        })
        .collect();
    let empty = |none: (&str, &str)| -> Option<String> {
        Some(
            if delivered.is_none() {
                l.pick("会话打开后才知道给了哪些", "Known once the session opens")
            } else {
                l.pick(none.0, none.1)
            }
            .to_string(),
        )
    };
    Resources {
        mcp: Section {
            title: l.pick("MCP 服务器", "MCP servers").into(),
            caption: l
                .pick("经 janus-mcp-router 转接，用到才启动", "Reached through janus-mcp-router, started when used")
                .into(),
            empty: if mcp_rows.is_empty() {
                empty(("这个会话没有经 Janus 接入的 MCP 服务器", "No MCP server reaches this session through Janus"))
            } else {
                None
            },
            rows: mcp_rows,
            footer: agent_mcp.then(|| {
                l.pick("Agent 自己配的服务器，用 /mcp 看", "Servers the Agent set up itself: see /mcp").to_string()
            }),
        },
        skills: Section {
            title: l.pick("Skill", "Skills").into(),
            caption: l
                .pick(
                    "经 janus-skill-router 交给会话，用到才读",
                    "Handed over through janus-skill-router, read when needed",
                )
                .into(),
            empty: if skill_rows.is_empty() {
                empty(("这个会话没有资源库的 Skill", "This session has no skills from the library"))
            } else {
                None
            },
            rows: skill_rows,
            footer: None,
        },
        manage: l.pick("在设置 › 资源库里管理", "Manage in Settings › Library").into(),
    }
}

/// Why a delivery was not made (`Via::Skipped`), in words.
fn skipped(d: &Value, l: Lang) -> Option<String> {
    (d["via"] == "skipped").then(|| {
        let why = text(&d["why"]);
        tr!(l, "没有给这个会话：{why}", "Not given to this session: {why}")
    })
}

/// `n` times in words, or `never` for none.
fn times(n: usize, never: &str, some: impl Fn(usize) -> String) -> String {
    if n == 0 { never.to_string() } else { some(n) }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}
