//! The registered shape of every object Janus stores, at the latest data version. A change to a
//! shape is a change of data: it comes with a migration (`migrations.rs`) and a new
//! `testdata/data_shape.json`. In tests every `put_config` is checked against these shapes, and
//! the upgrade tests check every object a migrated database holds.

use crate::store::db::ConfigKind;
use anyhow::Result;
use rusqlite::Connection;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

/// A setup object stored as plain JSON: the fields it always has and the ones it may have.
pub struct Shape {
    pub kind: ConfigKind,
    pub required: &'static [&'static str],
    pub optional: &'static [&'static str],
}

// @project-doc docs/architecture/20261213-data_migrations.md#migrations
pub const SHAPES: &[Shape] = &[
    Shape {
        kind: ConfigKind::Employee,
        required: &[
            "id",
            "name",
            "duty", // The group it is listed under; empty for none.
            "group",
            "prompt",
            "agent",
            "model",
            "effort",
            "session",
            "lead",
            // Whether it proposes digital employees in a chat (`propose_employees`).
            "proposeEmployees",
            "color",
            "initials",
            // The hash of its picture (`data/employees/<id>/avatar.png`); empty shows the initials.
            "avatar",
        ],
        // Default employees remember which default they came from (see `agents::sync_seeds`).
        optional: &["seed"],
    },
    Shape {
        kind: ConfigKind::Team,
        required: &["id", "name", "path", "lead", "members", "sharedContext", "aboutYou", "readCommits"],
        optional: &[],
    },
    // The paths of the person's home hidden from agents (`host_env`), one row; none means the defaults.
    Shape { kind: ConfigKind::HostEnv, required: &["paths"], optional: &[] },
    // The language the app is used in (`lang`), one row; none means Chinese.
    Shape { kind: ConfigKind::Language, required: &["language"], optional: &[] },
    // The time zone Janus keeps time in (`zone`, empty for the system's), one row; none follows the system.
    Shape { kind: ConfigKind::TimeZone, required: &["zone"], optional: &[] },
    // Code mode: whether the MCP router gives `run_code` (`enabled`), one row; none means on.
    Shape { kind: ConfigKind::CodeMode, required: &["enabled"], optional: &[] },
    // Whether a Git source with news is updated on its own, one row; none means on.
    Shape { kind: ConfigKind::LibrarySettings, required: &["autoUpdate"], optional: &[] },
    // Phone access: whether phones on the local network may reach Janus (`devices`), one row; none
    // means off.
    Shape { kind: ConfigKind::PhoneAccess, required: &["enabled"], optional: &[] },
    Shape {
        kind: ConfigKind::Agent,
        required: &["id", "kind", "name", "auth", "commandPath", "prompt", "env", "status", "createdAt"],
        // Plus the plain (non-secret) fields of the kind's sign-in methods; see `agent_fields`.
        optional: &[
            "importedEnv",
            "checkStartedAt",
            "check",
            "checkedAt",
            "elapsedMs",
            "error",
            "errorLog",
            "agentInfo",
            "options",
            "reply",
            "login",
        ],
    },
];

/// Fields of a team's member entries.
const MEMBER_ENTRY: (&[&str], &[&str]) = (&["employee"], &["clones"]);

/// The plain fields the agent catalog lets an agent store (e.g. `source`, `baseUrl`).
fn agent_fields() -> Vec<String> {
    let mut out: Vec<String> = crate::agents::kinds::AgentKind::ALL
        .iter()
        .flat_map(|kind| kind.profile().catalog.auths)
        .flat_map(|a| a.fields)
        .filter(|f| f.ty != crate::agents::catalog::FieldType::Secret)
        .map(|f| f.key.to_string())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// What is wrong with a stored object of `kind`, in words; empty when it has the latest shape.
pub fn check(kind: ConfigKind, data: &Value) -> Vec<String> {
    match kind {
        ConfigKind::Resource => round_trip::<crate::library::Resource>(data),
        ConfigKind::LibrarySource => round_trip::<crate::library::Source>(data),
        // A team Loop (`orchestrator/loops.rs`).
        ConfigKind::Loop => round_trip::<crate::team::loops::LoopDef>(data),
        ConfigKind::Meta => vec![],
        // The steward (`steward`).
        ConfigKind::Steward => round_trip::<crate::steward::Settings>(data),
        ConfigKind::StewardSource => round_trip::<crate::steward::Source>(data),
        ConfigKind::Employee
        | ConfigKind::Team
        | ConfigKind::HostEnv
        | ConfigKind::Language
        | ConfigKind::TimeZone
        | ConfigKind::CodeMode
        | ConfigKind::LibrarySettings
        | ConfigKind::PhoneAccess
        | ConfigKind::Agent => {
            let shape = SHAPES.iter().find(|s| s.kind == kind).expect("every plain JSON kind has a shape");
            let extra = if kind == ConfigKind::Agent { agent_fields() } else { vec![] };
            let extra: Vec<&str> = extra.iter().map(String::as_str).collect();
            let mut problems = fields(data, shape.required, &[shape.optional, &extra].concat());
            // A private variable is kept as its name with a null value, by the kinds whose
            // environment holds secrets (`Profile::env_holds_secrets`).
            let private_ok = data["kind"]
                .as_str()
                .and_then(|b| crate::agents::kinds::AgentKind::of(b).ok())
                .is_some_and(|k| k.profile().env_holds_secrets);
            if kind == ConfigKind::Agent
                && !data["env"]
                    .as_object()
                    .is_some_and(|env| env.values().all(|v| v.is_string() || (private_ok && v.is_null())))
            {
                use crate::agents::kinds::{AgentKind, Joined, names};
                let holding = AgentKind::ALL.iter().copied().filter(|k| k.profile().env_holds_secrets);
                let holding = names(holding, crate::base::lang::Lang::Zh, Joined::And);
                problems.push(format!("env 的值必须是字符串，{holding} 的私有变量用 null 记录变量名"));
            }
            if kind == ConfigKind::Team {
                for m in data["members"].as_array().into_iter().flatten() {
                    problems
                        .extend(fields(m, MEMBER_ENTRY.0, MEMBER_ENTRY.1).into_iter().map(|p| format!("members: {p}")));
                }
            }
            problems
        }
    }
}

/// What is wrong with one member of a run's snapshot.
pub fn check_member(data: &Value) -> Vec<String> {
    round_trip::<crate::engine::session::Member>(data)
}

fn fields(data: &Value, required: &[&str], optional: &[&str]) -> Vec<String> {
    let Some(o) = data.as_object() else { return vec!["不是 JSON 对象".into()] };
    let mut problems: Vec<String> =
        required.iter().filter(|k| !o.contains_key(**k)).map(|k| format!("缺少字段 {k}")).collect();
    problems.extend(
        o.keys()
            .filter(|k| !required.contains(&k.as_str()) && !optional.contains(&k.as_str()))
            .map(|k| format!("多出字段 {k}")),
    );
    problems
}

/// A struct-backed object has the latest shape when reading and writing it gives it back
/// unchanged: a missing field would be filled in, an unknown one dropped.
fn round_trip<T: Serialize + DeserializeOwned>(data: &Value) -> Vec<String> {
    let parsed = match serde_json::from_value::<T>(data.clone()) {
        Ok(v) => v,
        Err(e) => return vec![format!("读不出来：{e}")],
    };
    let back = serde_json::to_value(parsed).unwrap_or(Value::Null);
    if &back == data {
        return vec![];
    }
    let (Some(a), Some(b)) = (data.as_object(), back.as_object()) else { return vec!["写回后不同".into()] };
    let mut problems: Vec<String> = b.keys().filter(|k| !a.contains_key(*k)).map(|k| format!("缺少字段 {k}")).collect();
    problems.extend(a.keys().filter(|k| !b.contains_key(*k)).map(|k| format!("多出字段 {k}")));
    problems.extend(
        a.iter().filter(|(k, v)| b.get(*k).is_some_and(|w| w != *v)).map(|(k, _)| format!("字段 {k} 写回后不同")),
    );
    problems
}

/// A sample read as its kind's struct and written back.
type RoundTrip = fn(&Value) -> anyhow::Result<Value>;

/// Samples of the kinds kept as typed structs (`check` reads them by round trip), every optional
/// part and every variant filled in. Each is read as its struct and written back; the key paths of
/// what comes back are what the snapshot records of the kind, so a field added, dropped or renamed
/// changes the snapshot. A sample the struct no longer reads fails it: fill in the new field.
fn typed_samples() -> Vec<(ConfigKind, RoundTrip, Vec<Value>)> {
    fn back<T: Serialize + DeserializeOwned>(v: &Value) -> anyhow::Result<Value> {
        Ok(serde_json::to_value(serde_json::from_value::<T>(v.clone())?)?)
    }
    let connector = json!({
        "preset": "custom", "url": "https://kb.example.com/mcp", "transport": "sse", "login": "token",
        "header": "Authorization", "uses": "collect", "tools": ["t"], "known": ["t"], "readOnly": ["t"], "account": "a@b.c",
        "me": ["a@b.c"], "want": "w", "signedAt": 1, "every": "1h",
    });
    let item = |origin: Value, body: Value| {
        let mut v =
            json!({ "id": "i", "name": "n", "description": "", "origin": origin, "revision": "r", "updatedAt": 1 });
        v.as_object_mut().unwrap().extend(body.as_object().unwrap().clone());
        v
    };
    vec![
        (
            ConfigKind::Steward,
            back::<crate::steward::Settings>,
            vec![json!({
                "name": "", "api": "openai", "baseUrl": "", "model": "m", "thinking": "high", "consentedAt": 1, "briefAt": 510,
                "briefWechat": false, "organizeMinutes": 30, "revisitAt": 180, "keyVersion": "k", "teams": {}, "me": ["a@b.c"], "wikiRemote": "git@h:me/wiki.git",
                "library": true, "shell": true, "aboutYou": true, "otherRuns": true,
            })],
        ),
        (
            ConfigKind::StewardSource,
            back::<crate::steward::Source>,
            // One of each kind that has fields of its own: a source keeps only its kind's.
            vec![
                json!({
                    "id": "s", "kind": "connector", "name": "n", "enabled": true, "path": "",
                    "records": [], "janus": [], "apps": [], "connector": connector, "tidy": "off",
                    "createdAt": 1,
                }),
                json!({
                    "id": "s", "kind": "sessions", "name": "n", "enabled": true, "path": "",
                    "records": [{ "of": "claude", "path": "/p" }], "janus": ["chats"],
                    "apps": [], "connector": null, "tidy": "off", "createdAt": 1,
                }),
            ],
        ),
        (
            ConfigKind::Loop,
            back::<crate::team::loops::LoopDef>,
            vec![json!({
                "id": "l", "team": "w", "name": "n", "prompt": "p", "schedule": { "cron": "0 9 * * *" },
                "state": "active", "solo": "r",
            })],
        ),
        (
            ConfigKind::Resource,
            back::<crate::library::Resource>,
            vec![
                item(json!({ "type": "created" }), json!({ "kind": "skill" })),
                item(
                    json!({ "type": "folder", "path": "/p" }),
                    json!({ "kind": "mcp", "server": { "transport": "stdio", "command": "c", "args": ["a"], "envKeys": ["K"] } }),
                ),
                item(
                    json!({ "type": "git", "source": "s", "path": "p" }),
                    json!({ "kind": "mcp", "server": { "transport": "http", "url": "https://x", "headerKeys": ["H"] } }),
                ),
                item(
                    json!({ "type": "created" }),
                    json!({ "kind": "mcp", "server": { "transport": "sse", "url": "https://x", "headerKeys": ["H"] } }),
                ),
            ],
        ),
        (
            ConfigKind::LibrarySource,
            back::<crate::library::Source>,
            vec![json!({
                "id": "s", "url": "u", "cloneUrl": "c", "repo": "o/n", "gitRef": "", "path": "", "commit": "c",
                "fetchedAt": 1, "latest": "", "checkError": "", "checkedAt": 1, "updateError": "",
                "offers": [{ "kind": "skill", "path": "p", "name": "n", "description": "" }], "warnings": ["w"],
            })],
        ),
    ]
}

/// The key paths of `v` under `at`: each object's keys, and what an array's items hold (`[]`).
fn key_paths(v: &Value, at: &str, out: &mut std::collections::BTreeSet<String>) {
    match v {
        Value::Object(o) => {
            for (k, x) in o {
                let path = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
                out.insert(path.clone());
                key_paths(x, &path, out);
            }
        }
        Value::Array(items) => {
            for x in items {
                key_paths(x, &format!("{at}[]"), out);
            }
        }
        _ => {}
    }
}

/// The data shape as `testdata/data_shape.json` records it: the data version, the tables a fresh
/// database ends up with, the registered fields of each kind, and the key paths of each kind kept
/// as a typed struct.
pub fn snapshot() -> anyhow::Result<Value> {
    let mut conn = rusqlite::Connection::open_in_memory()?;
    crate::store::migrations::upgrade(&mut conn, None)?;
    let tables: Vec<String> = conn
        .prepare("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY type, name")?
        .query_map([], |r| r.get::<_, String>(0))?
        .map(|s| s.map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect::<rusqlite::Result<_>>()?;
    let kinds: Value = SHAPES
        .iter()
        .map(|s| (s.kind.to_string(), json!({ "required": s.required, "optional": s.optional })))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let mut typed = serde_json::Map::new();
    for (kind, back, samples) in typed_samples() {
        let mut paths = std::collections::BTreeSet::new();
        for s in &samples {
            let v = back(s).map_err(|e| anyhow::anyhow!("{kind} 的样本读不出来，按新的结构补上：{e}"))?;
            key_paths(&v, "", &mut paths);
        }
        typed.insert(kind.to_string(), json!(paths));
    }
    Ok(json!({
        "dataVersion": crate::store::migrations::latest(),
        "tables": tables,
        "kinds": kinds,
        "typedKinds": typed,
        "agentFields": agent_fields(),
        "teamMembers": { "required": MEMBER_ENTRY.0, "optional": MEMBER_ENTRY.1 },
    }))
}

/// Every stored setup object, member of a run or a Solo and version of a digital employee that does
/// not have the latest shape, as `kind id: problem`.
pub fn problems(conn: &Connection) -> Result<Vec<String>> {
    let mut out = vec![];
    let configs: Vec<(String, String, String)> = conn
        .prepare("SELECT kind, id, data FROM configs ORDER BY kind, id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (kind, id, data) in configs {
        let data: Value = serde_json::from_str(&data).unwrap_or(Value::Null);
        let problems = match ConfigKind::parse(&kind) {
            Some(k) => check(k, &data),
            None => vec![format!("没有登记的设置类型 {kind}")],
        };
        out.extend(problems.into_iter().map(|p| format!("{kind} {id}: {p}")));
    }
    for (table, what) in [("runs", "run"), ("solos", "solo")] {
        let records: Vec<(String, String)> = conn
            .prepare(&format!("SELECT id, snapshot FROM {table} ORDER BY id"))?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, snapshot) in records {
            let snapshot: Value = serde_json::from_str(&snapshot).unwrap_or(Value::Null);
            for m in snapshot["members"].as_array().into_iter().flatten() {
                let member = m["id"].as_str().unwrap_or("?");
                out.extend(check_member(m).into_iter().map(|p| format!("{what} {id} 成员 {member}: {p}")));
            }
        }
    }
    // A digital employee's versions keep it as it was saved, so a change to its fields reaches them
    // too (`employee::history`).
    let versions: Vec<(String, i64, String)> = conn
        .prepare("SELECT employee_id, version, data FROM employee_revisions ORDER BY employee_id, version")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, version, data) in versions {
        let mut data: Value = serde_json::from_str(&data).unwrap_or(Value::Null);
        if let Some(o) = data.as_object_mut() {
            o.insert("id".into(), Value::from(id.as_str()));
        }
        out.extend(
            check(ConfigKind::Employee, &data).into_iter().map(|p| format!("employee {id} 第 {version} 版: {p}")),
        );
    }
    Ok(out)
}
