//! Data version 132: a team was a folder and its people at once; now the folder is a project and
//! the people are a preset any project may use. Everything that named a team by id names the
//! project; the steward's own tables are in `projects_steward`. Data version 165: a project's work
//! goes to an Agent by default, to nobody else. Data version 175: the person puts them in an order.

use super::super::left_alone;
use super::projects_steward::{self, Moved};
use super::rename_column;
use anyhow::Result;
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// One of the old teams, with when a goal last began in it.
struct Team {
    id: String,
    data: Map<String, Value>,
    used: i64,
}

impl Team {
    fn text(&self, key: &str) -> &str {
        self.data.get(key).and_then(Value::as_str).unwrap_or_default()
    }

    /// A switch that is on unless it was turned off.
    fn on(&self, key: &str) -> bool {
        self.data.get(key).and_then(Value::as_bool).unwrap_or(true)
    }

    fn preset(&self) -> String {
        preset_id(&self.id)
    }
}

/// The id of the preset team `id`'s people become.
fn preset_id(id: &str) -> String {
    format!("p-{id}")
}

/// Teams become projects and presets (see above). Teams in one folder become one project, the one
/// used last keeping its id: their shared contexts follow one another, their memories are together,
/// and a switch one of them had off is off. A folder a chat worked in that no team had becomes a
/// project of its own, whose work goes to whom the latest chat there was with.
pub fn teams_become_projects_and_presets(tx: &Transaction) -> Result<usize> {
    let teams = old_teams(tx)?;
    let mut moved = Moved::default();
    let mut changed = 0;
    let mut folders: Vec<(String, Vec<&Team>)> = vec![];
    for team in &teams {
        moved.presets.insert(team.id.clone(), team.preset());
        changed += put_config(tx, "preset", &team.preset(), &preset(team))?;
        match folders.iter_mut().find(|(path, _)| path == team.text("path")) {
            Some((_, there)) => there.push(team),
            None => folders.push((team.text("path").to_string(), vec![team])),
        }
    }
    for (path, there) in &folders {
        // `teams` has the ones used last first.
        let kept = there[0];
        for team in there {
            moved.projects.insert(team.id.clone(), kept.id.clone());
        }
        moved.folders.insert(path.clone(), kept.id.clone());
        let contexts: Vec<&str> =
            there.iter().map(|t| t.text("sharedContext").trim()).filter(|c| !c.is_empty()).collect();
        let project = json!({
            "id": kept.id, "name": kept.text("name"), "path": path, "who": { "preset": kept.preset() },
            "sharedContext": contexts.join("\n\n"),
            "aboutYou": there.iter().all(|t| t.on("aboutYou")), "readCommits": there.iter().all(|t| t.on("readCommits")),
        });
        changed += put_config(tx, "project", &kept.id, &project)?;
    }
    for team in &teams {
        changed += tx.execute("DELETE FROM configs WHERE kind = 'team' AND id = ?1", [&team.id])?;
    }
    changed += chat_folders_become_projects(tx, &mut moved)?;
    changed += loops_name_their_project(tx, &moved)?;
    changed += runs_name_their_project(tx, &moved)?;
    changed += solos_name_their_project(tx, &moved)?;
    changed += memories_name_their_project(tx, &moved)?;
    changed += events_name_their_project(tx, &moved)?;
    projects_steward::run(tx, &moved)?;
    Ok(changed)
}

/// The teams stored, those a goal began in last first, then the newest saved. One that cannot be
/// read stays where it is (`left_alone`).
fn old_teams(tx: &Transaction) -> Result<Vec<Team>> {
    let rows: Vec<(String, String, i64)> = tx
        .prepare(
            "SELECT c.id, c.data, COALESCE((SELECT MAX(r.created_at) FROM runs r
               WHERE json_valid(r.snapshot) AND json_extract(r.snapshot, '$.team.id') = c.id), 0)
             FROM configs c WHERE c.kind = 'team' ORDER BY c.updated_at DESC, c.id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut teams: Vec<Team> = rows
        .into_iter()
        .filter_map(|(id, data, used)| match serde_json::from_str(&data) {
            Ok(Value::Object(data)) => Some(Team { id, data, used }),
            _ => {
                left_alone("team", &id);
                None
            }
        })
        .collect();
    teams.sort_by_key(|t| -t.used);
    Ok(teams)
}

/// The people of `team` as a preset: a member is a seat, one with a single clone says nothing of it.
fn preset(team: &Team) -> Value {
    let seats: Vec<Value> = team
        .data
        .get("members")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|m| match m["clones"].as_i64() {
            Some(n) if n > 1 => json!({ "employee": m["employee"], "clones": n }),
            _ => json!({ "employee": m["employee"] }),
        })
        .collect();
    json!({ "id": team.preset(), "name": team.text("name"), "lead": { "employee": team.text("lead") }, "seats": seats })
}

fn put_config(tx: &Transaction, kind: &str, id: &str, data: &Value) -> Result<usize> {
    Ok(tx.execute(
        "INSERT OR IGNORE INTO configs (kind, id, data, updated_at)
         VALUES (?1, ?2, ?3, CAST(strftime('%s', 'now') AS INTEGER) * 1000)",
        params![kind, id, data.to_string()],
    )?)
}

/// The rows of `table` with a snapshot that is an object, for `f` to change by id and working
/// directory; how many it changed.
fn edit_snapshots(
    tx: &Transaction,
    table: &str,
    mut f: impl FnMut(&str, &str, &mut Map<String, Value>) -> bool,
) -> Result<usize> {
    let rows: Vec<(String, String, String)> = tx
        .prepare(&format!("SELECT id, workdir, snapshot FROM {table}"))?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, workdir, snapshot) in rows {
        let Ok(Value::Object(mut s)) = serde_json::from_str::<Value>(&snapshot) else { continue };
        if f(&id, &workdir, &mut s) {
            changed += tx.execute(
                &format!("UPDATE {table} SET snapshot = ?1 WHERE id = ?2"),
                params![Value::Object(s).to_string(), id],
            )?;
        }
    }
    Ok(changed)
}

/// Every folder a chat worked in that is no project yet becomes one.
fn chat_folders_become_projects(tx: &Transaction, moved: &mut Moved) -> Result<usize> {
    let mut found: Vec<(String, String, Value)> = vec![];
    let rows: Vec<(String, String, String)> = tx
        .prepare("SELECT id, workdir, snapshot FROM solos WHERE kind = 'chat' ORDER BY created_at DESC, id DESC")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, workdir, snapshot) in rows {
        let Ok(s) = serde_json::from_str::<Value>(&snapshot) else { continue };
        if s["chat"]["dir"] != "project" || found.iter().any(|(path, ..)| *path == workdir) {
            continue;
        }
        let member = &s["members"][0];
        let who = match member["employee"].as_str().filter(|e| !e.is_empty()) {
            Some(employee) => json!({ "employee": employee }),
            None => json!({ "agent": member["agent"].as_str().unwrap_or_default() }),
        };
        found.push((workdir, format!("w-{id}"), who));
    }
    let mut made = 0;
    for (path, id, who) in found {
        if moved.folders.contains_key(&path) {
            continue;
        }
        let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned());
        let project = json!({
            "id": id, "name": name.unwrap_or_else(|| path.clone()), "path": path, "who": who, "sharedContext": "",
            "aboutYou": true, "readCommits": true,
        });
        made += put_config(tx, "project", &id, &project)?;
        moved.folders.insert(path, id);
    }
    Ok(made)
}

/// The project old team `id` became, or for a team deleted since the one its folder has now; its
/// own id when there is none: a record of a project that is gone.
fn project_of(moved: &Moved, id: &str, folder: &str) -> String {
    let there = moved.projects.get(id).or_else(|| moved.folders.get(folder));
    there.cloned().unwrap_or_else(|| id.to_string())
}

fn loops_name_their_project(tx: &Transaction, moved: &Moved) -> Result<usize> {
    super::super::edit_configs(tx, "loop", |_, l| {
        let Some(team) = l.remove("team") else { return false };
        let team = team.as_str().unwrap_or_default();
        l.insert("project".into(), json!(project_of(moved, team, "")));
        // Its own team goes on with what it finds, also where another team's is the project's.
        if let Some(preset) = moved.presets.get(team) {
            l.insert("to".into(), json!({ "preset": preset }));
        }
        true
    })
}

/// A snapshot's `team`, the whole team or its id and name, as the `project` it is of; one that
/// names none is of the project whose folder it worked in, if any.
fn take_project(moved: &Moved, workdir: &str, s: &mut Map<String, Value>) -> Option<Map<String, Value>> {
    if s.contains_key("project") {
        return None;
    }
    let team = match s.remove("team") {
        Some(Value::Object(team)) => team,
        // A run from when it kept its team's name alone.
        Some(Value::String(name)) => Map::from_iter([("name".to_string(), json!(name))]),
        _ => Map::new(),
    };
    let text = |k: &str| team.get(k).and_then(Value::as_str).unwrap_or_default();
    let folder = Some(text("path")).filter(|p| !p.is_empty()).unwrap_or(workdir);
    let id = match text("id") {
        "" => moved.folders.get(folder).cloned(),
        id => Some(project_of(moved, id, folder)),
    };
    if let Some(id) = id {
        let mut project = Map::from_iter([("id".to_string(), json!(id))]);
        for key in ["name", "path", "sharedContext"] {
            if let Some(v) = team.get(key) {
                project.insert(key.into(), v.clone());
            }
        }
        s.insert("project".into(), Value::Object(project));
    }
    Some(team)
}

/// A goal run names its project, and the preset its people were: what the run was given is who it
/// is for, and its team is called what the team was.
fn runs_name_their_project(tx: &Transaction, moved: &Moved) -> Result<usize> {
    tx.execute_batch("DROP INDEX IF EXISTS runs_dispatch_key;")?;
    let changed = edit_snapshots(tx, "runs", |_, workdir, s| {
        let before = s.clone();
        let Some(team) = take_project(moved, workdir, s) else { return false };
        let id = team.get("id").and_then(Value::as_str).unwrap_or_default();
        if let Some(preset) = moved.presets.get(id) {
            s.insert("who".into(), json!({ "preset": preset }));
        }
        if s.contains_key("members")
            && let Some(name) = team.get("name")
        {
            s.insert("team".into(), json!({ "name": name, "changed": false }));
        }
        *s != before
    })?;
    one_key_per_project(tx)?;
    tx.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS runs_dispatch_key
           ON runs (CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END, origin, dispatch_key) WHERE dispatch_key IS NOT NULL;",
    )?;
    Ok(changed)
}

/// Two teams of one folder may have been given the same thing (a Loop of each, or the steward one
/// message): the older run's key says it is an earlier one.
fn one_key_per_project(tx: &Transaction) -> Result<()> {
    let rows: Vec<(String, Option<String>, Option<String>, String)> = tx
        .prepare(
            "SELECT id, json_extract(snapshot, '$.project.id'), origin, dispatch_key FROM runs
             WHERE dispatch_key IS NOT NULL AND json_valid(snapshot) ORDER BY created_at DESC, id DESC",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut seen = HashSet::new();
    for (id, project, origin, key) in rows {
        if project.is_some() && !seen.insert((project, origin, key.clone())) {
            tx.execute("UPDATE runs SET dispatch_key = ?1 WHERE id = ?2", params![format!("{key} ({id})"), id])?;
        }
    }
    Ok(())
}

/// A Loop's session and a consolidation name their project; a chat in a folder too, and it no
/// longer says separately who it is with and where: its member and its project say so.
fn solos_name_their_project(tx: &Transaction, moved: &Moved) -> Result<usize> {
    edit_snapshots(tx, "solos", |_, workdir, s| match s.remove("chat") {
        Some(chat) => {
            if chat["dir"] == "project"
                && let Some(id) = moved.folders.get(workdir)
            {
                s.insert("project".into(), json!({ "id": id, "name": folder_name(workdir), "path": workdir }));
            }
            true
        }
        None => s.contains_key("team") && take_project(moved, workdir, s).is_some(),
    })
}

fn folder_name(path: &str) -> String {
    std::path::Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

/// Every memory and each of its versions is its project's.
fn memories_name_their_project(tx: &Transaction, moved: &Moved) -> Result<usize> {
    let mut changed = 0;
    for table in ["memories", "memory_revisions"] {
        changed += rename_column(tx, table, "team", "project")?;
        for (team, project) in moved.projects.iter().filter(|(team, project)| team != project) {
            changed += tx.execute(&format!("UPDATE {table} SET project = ?1 WHERE project = ?2"), [project, team])?;
        }
    }
    tx.execute_batch(
        "DROP INDEX IF EXISTS memories_team;
         CREATE INDEX IF NOT EXISTS memories_project ON memories (project, updated_at);
         DROP INDEX IF EXISTS memory_revisions_team;
         CREATE INDEX IF NOT EXISTS memory_revisions_project ON memory_revisions (project, change);",
    )?;
    Ok(changed)
}

/// What a goal was queued with names its project, and what a chat began with its project in place
/// of the two choices it was made of.
fn events_name_their_project(tx: &Transaction, moved: &Moved) -> Result<usize> {
    let mut changed = 0;
    let rows: Vec<(String, i64, String, String)> = tx
        .prepare(
            "SELECT record_id, seq, type, data FROM events WHERE json_valid(data)
               AND ((type = 'run.queued' AND json_type(data, '$.team') IS NOT NULL)
                 OR (type = 'run.created' AND json_type(data, '$.chat') IS NOT NULL))",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (record, seq, kind, data) in rows {
        let Ok(Value::Object(mut d)) = serde_json::from_str::<Value>(&data) else { continue };
        if kind == "run.queued" {
            let Some(mut team) = d.remove("team") else { continue };
            if let Some(id) = team["id"].as_str() {
                team["id"] = json!(project_of(moved, id, ""));
            }
            d.entry("project").or_insert(team);
        } else {
            let Some(chat) = d.remove("chat") else { continue };
            let workdir = d.get("workdir").and_then(Value::as_str).unwrap_or_default().to_string();
            if chat["dir"] == "project"
                && let Some(id) = moved.folders.get(&workdir)
            {
                d.insert("project".into(), json!({ "id": id, "name": folder_name(&workdir) }));
            }
        }
        changed += tx.execute(
            "UPDATE events SET data = ?1 WHERE record_id = ?2 AND seq = ?3",
            params![Value::Object(d).to_string(), record, seq],
        )?;
    }
    Ok(changed)
}

/// A project, one still being cloned too, keeps an Agent as who its work goes to: the one itself,
/// the one a digital employee runs on, the one the lead of a team runs on. Where that one or whoever
/// ran on it is gone, it is the Agent the person chatted with last, else one that passed its check,
/// else any; with no Agent at all, one by no id, which the app says to change. A goal run not set up
/// yet that named nobody was for its project's team, and names that first: the upgrade gives it to
/// nobody else. Done already, nothing is left to do.
pub fn work_goes_to_an_agent(tx: &Transaction) -> Result<usize> {
    let mut changed = waiting_runs_name_their_team(tx)?;
    let agents = Agents::read(tx)?;
    let keep = |project: &mut Map<String, Value>| {
        let was = project.get("who").cloned().unwrap_or_default();
        let who = json!({ "agent": agents.of(&was) });
        project.insert("who".into(), who.clone());
        who != was
    };
    changed += super::super::edit_configs(tx, "project", |_, p| keep(p))?;
    changed += super::super::edit_configs(tx, "project_clone", |_, c| {
        c.get_mut("project").and_then(Value::as_object_mut).is_some_and(&keep)
    })?;
    Ok(changed)
}

/// The Agents there are, and which one whoever work was given to runs on.
pub(super) struct Agents {
    ids: Vec<String>,
    employees: Vec<(String, Value)>,
    presets: Vec<(String, Value)>,
    /// The one the person chatted with last, else one that passed its check, else any; empty with none.
    instead: String,
}

impl Agents {
    pub(super) fn read(tx: &Transaction) -> Result<Agents> {
        let agents = configs(tx, "agent")?;
        let last: Option<String> = tx
            .query_row(
                "SELECT CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.members[0].agent') END FROM solos
                 WHERE kind = 'chat' AND origin = 'user' ORDER BY created_at DESC, id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        let ok = agents.iter().find(|(_, a)| a["status"] == "ok").or(agents.first()).map(|(id, _)| id.clone());
        let ids: Vec<String> = agents.into_iter().map(|(id, _)| id).collect();
        let instead = last.filter(|id| ids.contains(id)).or(ok).unwrap_or_default();
        Ok(Agents { ids, employees: configs(tx, "employee")?, presets: configs(tx, "preset")?, instead })
    }

    /// The Agent `who` is, or runs on, a team's being its lead's; `instead` where that one or whoever
    /// ran on it is gone.
    pub(super) fn of(&self, who: &Value) -> String {
        let of_one = |one: &Value| match one["employee"].as_str() {
            Some(id) => self.employees.iter().find(|(e, _)| e == id).map(|(_, e)| e["agent"].clone()),
            None => Some(one["agent"].clone()),
        };
        let agent = match who["preset"].as_str() {
            Some(id) => self.presets.iter().find(|(p, _)| p == id).and_then(|(_, p)| of_one(&p["lead"])),
            None if who["team"].is_object() => of_one(&who["team"]["lead"]),
            None => of_one(who),
        };
        let there = agent.as_ref().and_then(Value::as_str).filter(|id| self.ids.iter().any(|a| a == id));
        there.unwrap_or(&self.instead).to_string()
    }
}

/// Goal runs with no members yet that say nothing of who they are for take their project's team, as
/// starting one did. One of a project whose work went to one person never started, and still says so
/// when it is.
fn waiting_runs_name_their_team(tx: &Transaction) -> Result<usize> {
    let teams: HashMap<String, Value> = configs(tx, "project")?
        .into_iter()
        .map(|(id, p)| (id, p["who"].clone()))
        .filter(|(_, who)| who["preset"].is_string() || who["team"].is_object())
        .collect();
    edit_snapshots(tx, "runs", |_, _, s| {
        if s.contains_key("members") || s.get("who").is_some_and(|who| !who.is_null()) {
            return false;
        }
        let project = s.get("project").and_then(|p| p["id"].as_str());
        let Some(team) = project.and_then(|id| teams.get(id)) else { return false };
        s.insert("who".into(), team.clone());
        true
    })
}

/// The order of the projects is kept: the one the sidebar had them in, the newest first.
pub fn the_order_they_show_in(tx: &Transaction) -> Result<usize> {
    let ids: Vec<String> = configs(tx, "project")?.into_iter().rev().map(|(id, _)| id).collect();
    if ids.is_empty() {
        return Ok(0);
    }
    Ok(tx.execute(
        "INSERT OR IGNORE INTO configs (kind, id, data, updated_at) VALUES ('project_order', 'app', ?1, 0)",
        [json!({ "ids": ids }).to_string()],
    )?)
}

/// The setup objects of `kind`, by id, those first that were made first; one that does not read is
/// nobody.
pub(super) fn configs(tx: &Transaction, kind: &str) -> Result<Vec<(String, Value)>> {
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, data FROM configs WHERE kind = ?1 ORDER BY rowid")?
        .query_map([kind], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows.into_iter().map(|(id, data)| (id, serde_json::from_str(&data).unwrap_or_default())).collect())
}
