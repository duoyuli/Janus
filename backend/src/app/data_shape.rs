//! Checking every object Janus stores against its shape at the latest data version: the plain
//! JSON kinds by their registered fields (`janus_store::shape::SHAPES`) plus what an agent's kind
//! adds, the kinds kept as typed structs by reading and writing them back. A change to a shape is
//! a change of data: it comes with a migration and a new `testdata/data_shape.json`. A test's
//! database checks every write with `check` (`app::testkit::db`), and the upgrade tests check every
//! object a migrated database holds.

use anyhow::Result;
use janus_base::zh;
use janus_store::ConfigKind;
use janus_store::shape::{SHAPES, round_trip};
use rusqlite::Connection;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

/// What is wrong with a stored object of `kind`, in words; empty when it has the latest shape.
/// The kinds of the parts in this package are checked here, the others by their package
/// (`janus_library::shape`, which hands the plain JSON kinds to `janus_agents::shape`).
pub fn check(kind: ConfigKind, data: &Value) -> Vec<String> {
    match kind {
        ConfigKind::Meta => vec![],
        // The steward (`steward`).
        ConfigKind::Steward => round_trip::<janus_steward::Settings>(data),
        ConfigKind::StewardSource => round_trip::<janus_steward::Source>(data),
        ConfigKind::Resource
        | ConfigKind::LibrarySource
        | ConfigKind::Project
        | ConfigKind::ProjectClone
        | ConfigKind::ProjectDeletion
        | ConfigKind::ProjectOrder
        | ConfigKind::KeptPatches
        | ConfigKind::Preset
        | ConfigKind::Loop
        | ConfigKind::Employee
        | ConfigKind::HostEnv
        | ConfigKind::Language
        | ConfigKind::TimeZone
        | ConfigKind::OtherDevices
        | ConfigKind::GetStarted
        | ConfigKind::LibrarySettings
        | ConfigKind::Agent
        | ConfigKind::AgentQuota
        | ConfigKind::PinnedRuntime => janus_library::shape::check(kind, data),
    }
}

/// What is wrong with one member of a run's snapshot.
pub fn check_member(data: &Value) -> Vec<String> {
    round_trip::<janus_session::Member>(data)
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
        "preset": "custom", "url": "https://kb.example.com/mcp", "transport": "http", "era": "modern", "login": "token",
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
            back::<janus_steward::Settings>,
            vec![json!({
                "name": "", "api": "openai", "baseUrl": "", "model": "m", "thinking": "high", "consentedAt": 1, "briefOn": true, "briefAt": 510,
                "briefPush": false, "pushTo": "wechat", "organizeMinutes": 30, "revisitAt": 180, "keyVersion": "k", "autoDispatch": [], "me": ["a@b.c"], "wikiRemote": "git@h:me/wiki.git",
                "aboutYou": true, "sessionsUntold": false, "chatsUntold": false,
            })],
        ),
        (
            ConfigKind::StewardSource,
            back::<janus_steward::Source>,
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
            ConfigKind::AgentQuota,
            back::<janus_agents::quota::account::AgentQuota>,
            vec![json!({
                "id": "a", "readAt": 1, "refused": { "at": 1, "resetsAt": 2 },
                "windows": [{ "of": "m", "label": "w", "minutes": 300, "used": 1, "resetsAt": 2, "state": "ok" }],
            })],
        ),
        (
            ConfigKind::PinnedRuntime,
            back::<janus_agents::runtimes::PinnedRuntime>,
            vec![json!({ "id": "claude", "version": "1.0.0" })],
        ),
        (
            ConfigKind::Loop,
            back::<janus_library::loops::LoopDef>,
            vec![json!({
                "id": "l", "project": "w", "name": "n", "prompt": "p",
                "schedule": { "cron": "0 9 * * *" }, "state": "active", "solo": "r",
            })],
        ),
        (
            ConfigKind::Project,
            back::<janus_library::project::Project>,
            vec![json!({
                "id": "w", "name": "n", "path": "/p", "who": { "agent": "a" }, "sharedContext": "", "aboutYou": true,
                "readCommits": true, "keeper": { "agent": "a" },
            })],
        ),
        (
            ConfigKind::ProjectClone,
            back::<janus_library::clone::ProjectClone>,
            vec![json!({
                "project": {
                    "id": "w", "name": "n", "path": "/p", "who": { "agent": "a" }, "sharedContext": "", "aboutYou": true,
                    "readCommits": true, "keeper": { "agent": "a" },
                },
                "url": "https://h/n.git", "startedAt": 1, "failure": { "said": "w" },
            })],
        ),
        (
            ConfigKind::ProjectDeletion,
            back::<janus_library::deletion::ProjectDeletion>,
            vec![json!({ "id": "w", "name": "n", "startedAt": 1, "records": ["r"], "said": ["s"] })],
        ),
        (
            ConfigKind::KeptPatches,
            back::<janus_library::deletion::KeptPatches>,
            vec![json!({ "of": "project", "id": "w", "name": "n", "records": ["r"], "keptAt": 1, "seen": false })],
        ),
        (
            ConfigKind::Preset,
            back::<janus_library::preset::Preset>,
            vec![json!({
                "id": "p", "name": "n", "lead": { "employee": "e" },
                "seats": [{ "employee": "e" }, { "agent": "a", "clones": 2, "job": "j" }],
            })],
        ),
        (
            ConfigKind::Resource,
            back::<janus_library::Resource>,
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
            back::<janus_library::Source>,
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
    janus_migrations::upgrade(&mut conn, None, &crate::app::ASSETS.employees)?;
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
        "dataVersion": janus_migrations::latest(),
        "tables": tables,
        "kinds": kinds,
        "typedKinds": typed,
        "agentFields": janus_agents::shape::agent_fields(),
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
                out.extend(check_member(m).into_iter().map(|p| zh!("{what} {id} 成员 {member}: {p}")));
            }
        }
    }
    // A digital employee's versions keep it as it was saved, so a change to its fields reaches them
    // too (`janus_library::employee::history`).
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
