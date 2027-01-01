//! Digital employees' data versions, called roles until data version 86: where a default came
//! from (2), defaults added after the person's data was seeded (15, 26), the defaults' new ids
//! (17), groups (25), who proposes digital employees (27), the general digital employee leaving the
//! defaults (28, which undoes 6), the defaults named after people (32, 33, and once more in 143) and
//! named in either language (144), `role` becoming `employee` everywhere (86) and the fields named as
//! the screens name them (96), and who dispatches work (161), with the default that does (162), and who leads on an Agent that no longer can (176). Defaults are named as they were at each version and get today's text
//! (`seed_once_named`).

use crate::Given;
use anyhow::Result;
use janus_model::employee::seeds::EmployeeSeed;
use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;

/// The hash a default text is remembered by (`seed`): the first 16 hex digits of its SHA-256.
pub fn text_hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    janus_base::util::hex(&Sha256::digest(text.as_bytes())[..8])
}

/// Every `desc` and `prompt` each default role has shipped with, newest first, by hash. Data
/// version 2 uses it to tell an untouched default role from one the person edited.
const SEED_HISTORY: &[(&str, &str, &[&str])] = &[
    ("coordinator", "desc", &["11c26d05577fd4dd", "c073bc2d506f6974"]),
    (
        "coordinator",
        "prompt",
        &["e65ffc65888ae583", "a81c047b83d8845d", "00dfa19b6610feb6", "0cad66d4ff1444f7", "7dfaede38661aa89"],
    ),
    ("researcher", "desc", &["8f15e8966e580c22", "3c1578d280be92ab"]),
    ("researcher", "prompt", &["07d89d72db780be3", "ecde922ff521160c", "f371c15c3915aeb9"]),
    ("product-manager", "desc", &["55820f7da51d1b35", "6575fe20b36ad7cb"]),
    ("product-manager", "prompt", &["c1e2e315f041c00e", "7c9157e10580d1c8", "0c45315e34958031", "8432df1724ece14d"]),
    ("implementer", "desc", &["3f1d72fd83df989f", "0cff94e51cadbae7"]),
    ("implementer", "prompt", &["e688dd4dbc6bc43d", "a256fd34f7e21459", "e3dabe553ae3b911"]),
    ("reviewer", "desc", &["3a457fb394888f0b", "b91cafdf208c7a65"]),
    ("reviewer", "prompt", &["9cc3fe77d56480b7", "7ffd4c34321ef2e0"]),
];

/// Data version 2: default roles created before roles remembered their origin get a `seed`. A
/// field whose text is one Janus shipped counts as untouched (and moves to the current text on
/// start); an edited one is marked as given the newest earlier text, so the app offers the
/// current one instead of replacing it. Only the default roles of that time count (those in
/// `SEED_HISTORY`): a role of the person's under the id of a later default is theirs.
pub fn record_seed_origins(tx: &rusqlite::Transaction, given: &Given) -> Result<usize> {
    super::super::edit_configs(tx, "role", |id, role| {
        if !SEED_HISTORY.iter().any(|h| h.0 == id) {
            return false;
        }
        let Some(r) = seed_once_named(given.defaults, id) else { return false };
        if role.contains_key("seed") {
            return false;
        }
        // Under the id it had then: data version 17 moves it to the current one.
        let mut seed = json!({ "id": id });
        for (field, text) in [("desc", &r.file.duty), ("prompt", &r.file.prompt)] {
            let shipped = text_hash(text);
            let history: Vec<&str> =
                SEED_HISTORY.iter().filter(|h| h.0 == id && h.1 == field).flat_map(|h| h.2.iter().copied()).collect();
            let now = text_hash(role.get(field).and_then(Value::as_str).unwrap_or_default());
            seed[field] = json!(if now == shipped || history.contains(&now.as_str()) {
                now
            } else {
                history.iter().find(|h| **h != shipped).map_or(shipped.clone(), |h| h.to_string())
            });
        }
        role.insert("seed".into(), seed);
        true
    })
}

/// Default roles whose id changed in data version 17, the id they had then first: ids name what
/// each one does (项目管理, 市场运营, 开发, 质量, 老友).
const RENAMED: &[(&str, &str)] = &[
    ("coordinator", "pmo"),
    ("researcher", "marketing"),
    ("implementer", "developer"),
    ("reviewer", "qa"),
    ("inner-grill", "friend"),
];

/// Default roles that took a person's name in data version 32: the id they had, the id they have now,
/// the pinyin of the name, and what they were called before.
const NAMED_AFTER_PEOPLE: &[(&str, &str, &str)] = &[
    ("pmo", "zhang-yiming", "PMO"),
    ("marketing", "li-yanhong", "市场运营"),
    ("product-manager", "zhang-xiaolong", "产品经理"),
    ("developer", "qiu-bojun", "研发工程师"),
    ("qa", "zhang-ruimin", "质量工程师"),
];

/// Default roles that took another person's name in data version 33: the id and name they
/// had, then the id they have now. The name now is the default's own.
const RENAMED_PEOPLE: &[(&str, &str, &str)] = &[("zhang-ruimin", "张瑞敏", "lei-jun")];

/// The default employee that took another person's name in data version 143, in the same order.
const XIAOLONG: (&str, &str, &str) = ("zhang-xiaolong", "张小龙", "ma-huateng");

/// The default 接口人, which became 项目主控 in data version 173: the id it had, then the one it has now
/// (`super::project_hub`).
const LIAISON: (&str, &str) = ("liaison", "project-hub");

/// The default role that went by `id` at some data version: older migrations name roles as they
/// were then, and get today's text. Today's, not the text shipped with that version, on purpose:
/// the build keeps no older text, and a default the person has not changed is brought to today's
/// text at the next start anyway (`sync_seeds`), so an older migration writing today's text only
/// gets there first. Comparing with today's text also means a role that is the text shipped
/// then but not now is taken for the person's own (`add_seed`), which keeps their copy theirs.
/// Today's defaults are `defaults`, which the service passes in (`Given`).
pub fn seed_once_named<'a>(defaults: &'a [EmployeeSeed], id: &str) -> Option<&'a EmployeeSeed> {
    let next = |id: &str| -> Option<&'static str> {
        RENAMED
            .iter()
            .find(|(then, _)| *then == id)
            .map(|(_, now)| *now)
            .or_else(|| NAMED_AFTER_PEOPLE.iter().find(|(then, ..)| *then == id).map(|(_, now, ..)| *now))
            .or_else(|| RENAMED_PEOPLE.iter().find(|(then, ..)| *then == id).map(|(.., now)| *now))
            .or_else(|| (XIAOLONG.0 == id).then_some(XIAOLONG.2))
            .or_else(|| (LIAISON.0 == id).then_some(LIAISON.1))
    };
    let mut now = id;
    while let Some(next) = next(now) {
        now = next;
    }
    defaults.iter().find(|r| r.id == now)
}

/// Data version 26: 招聘顾问, for data seeded before it existed (`add_seed`).
pub fn add_recruiter(tx: &rusqlite::Transaction, given: &Given) -> Result<usize> {
    add_seed(tx, given.defaults, "recruiter")
}

/// Data version 27: the default 招聘顾问 proposes digital employees in its chats; nobody else
/// does until the person turns it on.
pub fn recruiter_hires(tx: &rusqlite::Transaction) -> Result<usize> {
    super::super::edit_configs(tx, "role", |_, role| {
        if role.get("seed").and_then(|s| s["id"].as_str()) != Some("recruiter") || role["hires"] == true {
            return false;
        }
        role.insert("hires".into(), json!(true));
        true
    })
}

/// Data version 15: 老友, for data seeded before it existed (`add_seed`), under the id it had then.
pub fn add_old_friend(tx: &rusqlite::Transaction, given: &Given) -> Result<usize> {
    add_seed(tx, given.defaults, "inner-grill")
}

/// Data version 17: the default roles move to ids that name what they do (`RENAMED`). A default
/// role (its `seed` says so) takes its new id everywhere it is named: its record, workspaces
/// (members and lead), the members of runs and chats, and its picture's folder. A role of the
/// person's own under an old id, or one whose new id is taken, is left as it is.
pub fn rename_default_roles(tx: &rusqlite::Transaction, home: Option<&Path>) -> Result<usize> {
    rename_roles(tx, home, RENAMED, |_, _, _| {})
}

/// Data version 32: the five defaults of the 产品研发 group are named after the people they stand
/// for (`NAMED_AFTER_PEOPLE`). Their ids and file names become the pinyin of those names; a
/// default role still carrying the name it shipped with takes the new one, while a
/// name the person chose stays. Like version 17, the new id reaches every place the role is named.
pub fn name_default_roles_after_people(tx: &rusqlite::Transaction, given: &Given) -> Result<usize> {
    let map: Vec<(&str, &str)> = NAMED_AFTER_PEOPLE.iter().map(|(then, now, ..)| (*then, *now)).collect();
    rename_roles(tx, given.home, &map, |then, now, role| {
        let Some(&(_, _, old_name)) = NAMED_AFTER_PEOPLE.iter().find(|(id, ..)| *id == then) else {
            return;
        };
        // The default's name today: a later version may have renamed it again (`seed_once_named`).
        let Some(r) = seed_once_named(given.defaults, now) else { return };
        take_name(role, old_name, r);
    })
}

/// Data version 33: 张瑞敏 becomes 雷军 (`RENAMED_PEOPLE`), the same way as version 32: a default
/// role still carrying the old name takes the new one, a name the person chose
/// stays, and the new id reaches every place the role is named.
pub fn rename_people(tx: &rusqlite::Transaction, given: &Given) -> Result<usize> {
    let map: Vec<(&str, &str)> = RENAMED_PEOPLE.iter().map(|(then, .., now)| (*then, *now)).collect();
    rename_roles(tx, given.home, &map, |then, now, role| {
        let Some(&(_, old_name, _)) = RENAMED_PEOPLE.iter().find(|(id, ..)| *id == then) else { return };
        let Some(r) = seed_once_named(given.defaults, now) else { return };
        take_name(role, old_name, r);
    })
}

/// Give a default role the default's name when it still carries the old one it shipped with; a name
/// the person chose stays.
fn take_name(role: &mut Value, old_name: &str, r: &EmployeeSeed) {
    if role["name"] == old_name {
        role["name"] = json!(r.file.name);
    }
}

/// Move each default role in `map` (the id it has first, the one it takes second) to its new id
/// everywhere it is named, giving it `edit` on the way.
fn rename_roles(
    tx: &rusqlite::Transaction,
    home: Option<&Path>,
    map: &[(&str, &str)],
    edit: impl Fn(&str, &str, &mut Value),
) -> Result<usize> {
    let mut moved = vec![];
    for &(then, now) in map {
        let row = |id: &str| -> Result<Option<Value>> {
            let data: Option<String> = tx
                .query_row("SELECT data FROM configs WHERE kind = ?1 AND id = ?2", rusqlite::params!["role", id], |r| {
                    r.get(0)
                })
                .optional()?;
            Ok(data.map(|d| serde_json::from_str(&d)).transpose()?)
        };
        let Some(mut role) = row(then)? else { continue };
        if role["seed"]["id"] != then || row(now)?.is_some() {
            continue;
        }
        role["id"] = json!(now);
        role["seed"]["id"] = json!(now);
        edit(then, now, &mut role);
        tx.execute("DELETE FROM configs WHERE kind = ?1 AND id = ?2", rusqlite::params!["role", then])?;
        tx.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params!["role", now, role.to_string(), janus_base::util::now_ms()],
        )?;
        if let Some(home) = home {
            // Where version 16 kept pictures (`Layout::role`).
            let (from, to) = (home.join("data/roles").join(then), home.join("data/roles").join(now));
            if from.exists() && !to.exists() {
                janus_base::sys::rename(&from, &to)?;
            }
        }
        moved.push((then, now));
    }
    if moved.is_empty() {
        return Ok(0);
    }
    let renamed = |id: &str| moved.iter().find(|(then, _)| *then == id).map(|(_, now)| *now);
    let mut changed = moved.len();
    changed += super::super::edit_configs(tx, "workspace", |_, w| {
        let mut any = false;
        if let Some(now) = w.get("lead").and_then(Value::as_str).and_then(renamed) {
            w.insert("lead".into(), json!(now));
            any = true;
        }
        for m in w.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(now) = m["role"].as_str().and_then(renamed) {
                m["role"] = json!(now);
                any = true;
            }
        }
        any
    })?;
    changed += super::super::edit(tx, super::super::Target::RunMember, |m| {
        match m.get("role_id").and_then(Value::as_str).and_then(renamed) {
            Some(now) => {
                m.insert("role_id".into(), json!(now));
                true
            }
            None => false,
        }
    })?;
    Ok(changed)
}

/// A default role that came after the data was first seeded, made as a first start would make it
/// (`sync_seeds` keeps its text current afterwards). Data never seeded gets it on its first start
/// instead. A role the person already has under this id stays theirs, unless it is the very text
/// shipped (one they copied in by hand): that one becomes the default role. One deleted later
/// stays deleted.
pub fn add_seed(tx: &rusqlite::Transaction, defaults: &[EmployeeSeed], id: &str) -> Result<usize> {
    let seeded: bool = tx
        .query_row("SELECT COUNT(*) FROM configs WHERE kind = 'meta' AND id = 'seeded'", [], |r| r.get::<_, i64>(0))?
        > 0;
    if !seeded {
        return Ok(0);
    }
    let r = seed_once_named(defaults, id).expect("a default role");
    let origin = json!({ "id": id, "desc": text_hash(&r.file.duty), "prompt": text_hash(&r.file.prompt) });
    let existing: Option<String> = tx
        .query_row("SELECT data FROM configs WHERE kind = ?1 AND id = ?2", rusqlite::params!["role", id], |row| {
            row.get(0)
        })
        .optional()?;
    let role = match existing {
        Some(data) => {
            let mut role: Value = serde_json::from_str(&data)?;
            if role.get("seed").is_some() || role["desc"] != r.file.duty || role["prompt"] != r.file.prompt {
                return Ok(0);
            }
            role["seed"] = origin;
            role
        }
        None => json!({
            "id": id, "name": r.file.name, "desc": r.file.duty, "group": r.file.group, "prompt": r.file.prompt, "connection": "",
            "model": "", "effort": "", "session": {}, "lead": r.file.lead, "avatar": "", "seed": origin
        }),
    };
    tx.execute(
        "INSERT OR REPLACE INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params!["role", id, role.to_string(), janus_base::util::now_ms()],
    )?;
    Ok(1)
}

/// Data version 25: digital employees are listed by group. A default role takes the group it
/// ships in (its `seed` says which default it is); everyone else starts in no group.
pub fn add_role_groups(tx: &rusqlite::Transaction, given: &Given) -> Result<usize> {
    super::super::edit_configs(tx, "role", |_, role| {
        if role.contains_key("group") {
            return false;
        }
        let seed = role.get("seed").and_then(|s| s["id"].as_str());
        let group = seed.and_then(|id| seed_once_named(given.defaults, id)).map_or("", |r| r.file.group.as_str());
        role.insert("group".into(), json!(group));
        true
    })
}

/// Data version 28: the defaults keep two groups. 「产品上线」 is now 「产品研发」 (everyone in it
/// moves along, so the group stays whole). The general digital employee is no longer a default: one
/// no workspace uses and the person never edited goes, with its picture; one in use or edited
/// stays as the person's own, out of the 「通用」 group.
pub fn retire_generalist(tx: &rusqlite::Transaction, home: Option<&Path>) -> Result<usize> {
    const ID: &str = "generalist";
    let mut used = false;
    super::super::edit_configs(tx, "workspace", |_, w| {
        used |= w.get("lead").and_then(Value::as_str) == Some(ID)
            || w.get("members").and_then(Value::as_array).into_iter().flatten().any(|m| m["role"] == ID);
        false
    })?;
    let data: Option<String> = tx
        .query_row("SELECT data FROM configs WHERE kind = ?1 AND id = ?2", rusqlite::params!["role", ID], |r| r.get(0))
        .optional()?;
    let mut changed = 0;
    if let Some(mut role) = data.map(|d| serde_json::from_str::<Value>(&d)).transpose()?
        && role["seed"]["id"] == ID
    {
        let edited = ["desc", "prompt"]
            .iter()
            .any(|f| role["seed"][f].as_str() != Some(text_hash(role[f].as_str().unwrap_or("")).as_str()));
        if used || edited {
            let o = role.as_object_mut().expect("a role is an object");
            o.remove("seed");
            if o.get("group").and_then(Value::as_str) == Some("通用") {
                o.insert("group".into(), json!(""));
            }
            tx.execute(
                "UPDATE configs SET data = ?1 WHERE kind = ?2 AND id = ?3",
                rusqlite::params![role.to_string(), "role", ID],
            )?;
        } else {
            tx.execute("DELETE FROM configs WHERE kind = ?1 AND id = ?2", rusqlite::params!["role", ID])?;
            if let Some(home) = home {
                // Where its picture was kept then.
                janus_base::layout::remove(&home.join("data/roles").join(ID));
            }
        }
        changed += 1;
    }
    changed += super::super::edit_configs(tx, "role", |_, role| {
        if role.get("group").and_then(Value::as_str) != Some("产品上线") {
            return false;
        }
        role.insert("group".into(), json!("产品研发"));
        true
    })?;
    Ok(changed)
}

/// Rename the key `old` of object `o` to `new`, keeping a value already under `new`; whether it
/// changed.
fn rename_key(o: &mut serde_json::Map<String, Value>, old: &str, new: &str) -> bool {
    let Some(v) = o.remove(old) else { return false };
    o.entry(new).or_insert(v);
    true
}

/// Every member of the workspace `ws` names its digital employee under `employee`; whether any
/// changed.
fn members_name_their_employee(ws: &mut serde_json::Map<String, Value>) -> bool {
    let mut any = false;
    for m in ws.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
        any |= m.as_object_mut().is_some_and(|m| rename_key(m, "role", "employee"));
    }
    any
}

/// Data version 86: a digital employee is an `employee` everywhere, as the screens call it
/// (数字员工, Digital Employee); it was a `role`. Its records (`configs` kind `role`), the
/// members of workspaces and of the copy of its workspace each run keeps (`{role}`), the members
/// of each run's snapshot (`role_id`, `role_prompt`), whom a chat is with (`chat.with` `role`), the
/// events a chat's proposals are recorded as (`roles.*`, and the `roles` the person created), the
/// employee a single-member run was created with (`run.created`'s `role`) and the folder of their
/// pictures (`data/roles/`) all change. A record already under the new kind is left alone, so it
/// can run again.
pub fn roles_become_employees(tx: &rusqlite::Transaction, home: Option<&Path>) -> Result<usize> {
    let mut changed = tx.execute(
        "UPDATE configs SET kind = 'employee' WHERE kind = 'role'
           AND NOT EXISTS (SELECT 1 FROM configs e WHERE e.kind = 'employee' AND e.id = configs.id)",
        [],
    )?;
    changed += super::super::edit_configs(tx, "workspace", |_, ws| members_name_their_employee(ws))?;
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, config FROM runs")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, config) in rows {
        let Ok(mut config) = serde_json::from_str::<Value>(&config) else { continue };
        let mut any = false;
        if let Some(ws) = config.get_mut("workspace").and_then(Value::as_object_mut) {
            any |= members_name_their_employee(ws);
        }
        for m in config.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
            let Some(m) = m.as_object_mut() else { continue };
            any |= rename_key(m, "role_id", "employee_id");
            any |= rename_key(m, "role_prompt", "employee_prompt");
        }
        if config["chat"]["with"] == "role" {
            config["chat"]["with"] = json!("employee");
            any = true;
        }
        if any {
            changed +=
                tx.execute("UPDATE runs SET config = ?1 WHERE id = ?2", rusqlite::params![config.to_string(), id])?;
        }
    }
    for kind in ["proposed", "created", "declined"] {
        changed += tx.execute(
            "UPDATE events SET type = ?1 WHERE type = ?2",
            rusqlite::params![format!("employees.{kind}"), format!("roles.{kind}")],
        )?;
    }
    changed += tx.execute(
        "UPDATE events SET data = json_remove(json_set(data, '$.employees', json_extract(data, '$.roles')), '$.roles')
         WHERE type = 'employees.created' AND json_valid(data) AND json_type(data, '$.roles') IS NOT NULL",
        [],
    )?;
    changed += tx.execute(
        "UPDATE events SET data = json_remove(json_set(data, '$.employee', json_extract(data, '$.role')), '$.role')
         WHERE type = 'run.created' AND json_valid(data) AND json_type(data, '$.role') IS NOT NULL",
        [],
    )?;
    changed += tx.execute(
        "UPDATE events SET data = json_set(data, '$.chat.with', 'employee')
         WHERE type = 'run.created' AND json_valid(data) AND json_extract(data, '$.chat.with') = 'role'",
        [],
    )?;
    let Some(home) = home else { return Ok(changed) };
    // The files last: a failure above leaves the pictures where the database still says they are.
    changed += super::runs::move_folder(&home.join("data/roles"), &home.join("data/employees"))?;
    Ok(changed)
}

/// Rename the keys `pairs` (old, new) of each object in the array `list`; whether any changed.
fn rename_in_each(list: Option<&mut Value>, pairs: &[(&str, &str)]) -> bool {
    let mut any = false;
    for o in list.and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
        for (old, new) in pairs {
            any |= rename_key(o, old, new);
        }
    }
    any
}

/// Data version 96: a digital employee's fields take the names the screens give them. Its duty
/// (职责, Duty) was `desc`, the text on its avatar was `init`, and whether it proposes digital
/// employees in a chat (可以在对话里提议数字员工, the `propose_employees` tool) was `hires`; the
/// hash of the duty a default employee was given, kept in its `seed`, moves along. The members of
/// each run's snapshot carry the same three (`duty`, `initials`, `proposeEmployees`), and the
/// employees a chat proposed carry the first two, in `employees.proposed` and in the arguments of
/// the `propose_employees` calls that proposed them (`tool.started`, `tool.completed`). A key
/// already under its new name stays, so it can run again.
pub fn employee_fields_follow_the_screens(tx: &rusqlite::Transaction) -> Result<usize> {
    const PROPOSED: &[(&str, &str)] = &[("desc", "duty"), ("init", "initials")];
    const MEMBERS: &[(&str, &str)] = &[("desc", "duty"), ("init", "initials"), ("hires", "proposeEmployees")];
    let mut changed = super::super::edit_configs(tx, "employee", |_, e| {
        let mut any = rename_key(e, "desc", "duty");
        any |= rename_key(e, "init", "initials");
        any |= rename_key(e, "hires", "proposeEmployees");
        if let Some(seed) = e.get_mut("seed").and_then(Value::as_object_mut) {
            any |= rename_key(seed, "desc", "duty");
        }
        any
    })?;
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, snapshot FROM runs")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, config) in rows {
        let Ok(mut config) = serde_json::from_str::<Value>(&config) else { continue };
        if rename_in_each(config.get_mut("members"), MEMBERS) {
            changed +=
                tx.execute("UPDATE runs SET snapshot = ?1 WHERE id = ?2", rusqlite::params![config.to_string(), id])?;
        }
    }
    let events: Vec<(i64, String)> = tx
        .prepare(
            "SELECT rowid, data FROM events
             WHERE json_valid(data) AND (type = 'employees.proposed'
               OR (type IN ('tool.started', 'tool.completed') AND json_extract(data, '$.tool') = 'janus.propose_employees'))",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (rowid, data) in events {
        let Ok(mut d) = serde_json::from_str::<Value>(&data) else { continue };
        // A call keeps them in its arguments; the proposal itself, at the top.
        let at = if d.get("args").is_some() { &mut d["args"] } else { &mut d };
        if rename_in_each(at.get_mut("employees"), PROPOSED) {
            changed +=
                tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", rusqlite::params![d.to_string(), rowid])?;
        }
    }
    Ok(changed)
}

/// Data version 120: every save of a digital employee that changes it keeps a version in
/// `employee_revisions`: the employee as saved, without its id (the row's) and `seed`, with who
/// saved it (`editor`, JSON: `{"kind": "user"}`, `{"kind": "proposal", "chat": …}`, …) and why.
/// Each employee there is begins its history with what it is now, kept by the upgrade
/// (`{"kind": "migration"}`), at the time it was last saved.
pub const EMPLOYEE_REVISIONS: &str = "CREATE TABLE IF NOT EXISTS employee_revisions (
       employee_id TEXT NOT NULL,
       version INTEGER NOT NULL,
       data TEXT NOT NULL,
       editor TEXT NOT NULL,
       reason TEXT NOT NULL,
       created_at INTEGER NOT NULL,
       PRIMARY KEY (employee_id, version)
     );
     INSERT OR IGNORE INTO employee_revisions (employee_id, version, data, editor, reason, created_at)
       SELECT id, 1, json_remove(data, '$.id', '$.seed'), '{\"kind\":\"migration\"}', '', updated_at
         FROM configs WHERE kind = 'employee' AND json_valid(data);";

/// Data version 120: each member of a run's or a Solo's snapshot records the version of its
/// digital employee it was made from (`employeeVersion`); the ones already there were made before
/// employees had versions: `null`. Members that have it are left alone, so it can run again.
pub fn members_record_their_employee_version(tx: &rusqlite::Transaction) -> Result<usize> {
    let mut changed = 0;
    for table in ["runs", "solos"] {
        let rows: Vec<(String, String)> = tx
            .prepare(&format!("SELECT id, snapshot FROM {table}"))?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, snapshot) in rows {
            let Ok(mut snapshot) = serde_json::from_str::<Value>(&snapshot) else { continue };
            let mut any = false;
            for m in snapshot.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
                if let Some(m) = m.as_object_mut()
                    && !m.contains_key("employeeVersion")
                {
                    m.insert("employeeVersion".into(), Value::Null);
                    any = true;
                }
            }
            if any {
                changed += tx.execute(
                    &format!("UPDATE {table} SET snapshot = ?1 WHERE id = ?2"),
                    rusqlite::params![snapshot.to_string(), id],
                )?;
            }
        }
    }
    Ok(changed)
}

/// Data version 133: what the recruiter suggests to tidy the digital employees up (`employee_tidy`),
/// one row until the person decides on it: what it does (`change`, JSON: `{"merge": {from, into,
/// duty?}}` or `{"archive": {who}}`), why, and the chat it was suggested in. A number is never given
/// twice: a page opened on a set since replaced cannot decide on one of the new set.
pub const EMPLOYEE_TIDY: &str = "CREATE TABLE IF NOT EXISTS employee_tidy (
       n INTEGER PRIMARY KEY AUTOINCREMENT,
       change TEXT NOT NULL,
       why TEXT NOT NULL,
       chat TEXT NOT NULL,
       created_at INTEGER NOT NULL
     );";

/// Data version 143: 张小龙 becomes 马化腾 (`XIAOLONG`), the way 张瑞敏 became 雷军 in version 33, on
/// the data as it is laid out now. A default still carrying the old name takes the new one, in its
/// versions too: an older version put back does not bring the old name along. A name the person
/// chose stays. The new id reaches every place the employee is named: presets, projects and the ones
/// being cloned, Loops, the records and what they were made for (their members' own ids are the
/// record's and stay), the events that say who it was, the steward's dispatches, the recruiter's
/// suggestions, the versions and the folder of the picture. One that is not the default, or whose new
/// id is taken, is left as it is. What was said in a record keeps the name it was said under.
pub fn xiaolong_becomes_ma_huateng(tx: &rusqlite::Transaction, given: &Given) -> Result<usize> {
    let (then, old_name, now) = XIAOLONG;
    let taken: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM configs WHERE kind = 'employee' AND id = ?1)
             OR EXISTS (SELECT 1 FROM employee_revisions WHERE employee_id = ?1)",
        [now],
        |r| r.get(0),
    )?;
    let data: Option<String> = tx
        .query_row("SELECT data FROM configs WHERE kind = 'employee' AND id = ?1", [then], |r| r.get(0))
        .optional()?;
    let Some(mut employee) = data.map(|d| serde_json::from_str::<Value>(&d)).transpose()? else { return Ok(0) };
    let Some(today) = seed_once_named(given.defaults, now) else { return Ok(0) };
    if taken || employee["seed"]["id"] != then {
        return Ok(0);
    }
    let rename = |e: &mut Value| -> bool {
        if e["name"] != old_name {
            return false;
        }
        e["name"] = json!(today.file.name);
        true
    };
    employee["id"] = json!(now);
    employee["seed"]["id"] = json!(now);
    rename(&mut employee);
    tx.execute(
        "UPDATE configs SET id = ?1, data = ?2 WHERE kind = 'employee' AND id = ?3",
        rusqlite::params![now, employee.to_string(), then],
    )?;
    let mut changed = 1;
    changed += edit_naming(tx, "employee_revisions", "data", ("employee_id = ?1", then), rename)?;
    changed += tx.execute("UPDATE employee_revisions SET employee_id = ?1 WHERE employee_id = ?2", [now, then])?;

    let quoted = format!("%\"{then}\"%");
    let who = |v: &mut Value| names_employee(v, then, now);
    for kind in ["preset", "project", "project_clone", "loop"] {
        changed += edit_naming(tx, "configs", "data", ("kind = ?1", kind), who)?;
    }
    for table in ["runs", "solos"] {
        changed += edit_naming(tx, table, "snapshot", ("snapshot LIKE ?1", &quoted), who)?;
    }
    // Kept as the service writes it, key for key: drafts are found by the whole text of it.
    changed += tx.execute(
        "UPDATE steward_dispatches SET who = replace(who, ?1, ?2) WHERE instr(who, ?1) > 0",
        [format!("\"employee\":\"{then}\""), format!("\"employee\":\"{now}\"")],
    )?;
    changed += edit_naming(tx, "employee_tidy", "change", ("change LIKE ?1", &quoted), |change| {
        let mut any = false;
        for one in ["/merge/into", "/archive/who"] {
            any |= change.pointer_mut(one).is_some_and(|id| same_id(id, then, now));
        }
        for from in change.pointer_mut("/merge/from").and_then(Value::as_array_mut).into_iter().flatten() {
            any |= same_id(from, then, now);
        }
        any
    })?;
    let kinds: Vec<String> = tx
        .prepare("SELECT DISTINCT type FROM events WHERE type = 'run.created' OR type LIKE 'loop.%' OR type LIKE 'employees.%'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for kind in kinds {
        changed += edit_naming(tx, "events", "data", ("type = ?1", &kind), |d| {
            let mut any = names_employee(d, then, now);
            for list in ["employees", "updated"] {
                for e in d.get_mut(list).and_then(Value::as_array_mut).into_iter().flatten() {
                    // One proposed is there whole, with whom it changes; one made is `{id, name}`, or its id.
                    if e.get_mut("changes").is_some_and(|id| same_id(id, then, now)) {
                        rename(e);
                        any = true;
                    }
                    any |= same_id(e, then, now) || e.get_mut("id").is_some_and(|id| same_id(id, then, now));
                }
            }
            any
        })?;
    }
    // The files last: a failure above leaves the picture where the database still says it is.
    if let Some(home) = given.home {
        let of = |id: &str| home.join("data/employees").join(id);
        changed += super::runs::move_folder(&of(then), &of(now))?;
    }
    Ok(changed)
}

/// Data version 144: a default employee has a name in each language, and goes by the one of the
/// language it is read in until the person names it: `defaultName` says it still does. It is set on
/// every default still called what its default is called in Chinese, the only name there was, and on
/// its versions called so. A change to one still waiting for the person in a chat in English holds
/// the whole employee, so it is called by its English name there too: else the change would name it.
/// Set already, it stays, so it can run again.
pub fn defaults_go_by_their_names(tx: &rusqlite::Transaction, given: &Given) -> Result<usize> {
    let mut changed = 0;
    for default in given.defaults {
        let (id, name) = (default.id.as_str(), default.file.name.as_str());
        let is_default: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM configs WHERE kind = 'employee' AND id = ?1
                 AND json_valid(data) AND data ->> '$.seed.id' = ?1)",
            [id],
            |r| r.get(0),
        )?;
        if !is_default {
            continue;
        }
        for (table, of) in [("configs", "kind = 'employee' AND id"), ("employee_revisions", "employee_id")] {
            changed += tx.execute(
                &format!(
                    "UPDATE {table} SET data = json_set(data, '$.defaultName', json('true'))
                     WHERE {of} = ?1 AND json_valid(data) AND data ->> '$.name' = ?2 AND data ->> '$.defaultName' IS NULL"
                ),
                [id, name],
            )?;
        }
        let named: bool = tx.query_row(
            "SELECT data ->> '$.defaultName' IS NULL FROM configs WHERE kind = 'employee' AND id = ?1",
            [id],
            |r| r.get(0),
        )?;
        if named {
            continue;
        }
        // Settled ones say what was saved then.
        let open = "type = 'employees.proposed'
             AND (SELECT s.snapshot ->> '$.language' FROM solos s WHERE s.id = record_id AND json_valid(s.snapshot)) = ?1
             AND NOT EXISTS (SELECT 1 FROM events e WHERE e.record_id = events.record_id
                 AND e.type IN ('employees.created', 'employees.declined')
                 AND json_valid(e.data) AND e.data ->> '$.proposal' = events.seq)";
        changed += edit_naming(tx, "events", "data", (open, "en"), |d| {
            d.get_mut("employees").and_then(Value::as_array_mut).into_iter().flatten().fold(false, |any, e| {
                let theirs = e["changes"] == id && e["name"] == name;
                if theirs {
                    e["name"] = json!(default.name_en);
                }
                theirs | any
            })
        })?;
    }
    Ok(changed)
}

/// Data version 145: a digital employee has no color and no text on its avatar of its own
/// (`color`, `initials`): the color comes from its picture. They leave every record that kept an
/// employee whole: the employees and their versions, the members of the records, and what a chat
/// proposed, on its card and in the call that proposed it. A version that changed nothing else
/// stays, so the numbers the records name still say the same version. Gone already, there is
/// nothing to do, so it can run again.
pub fn employees_have_no_color_or_initials(tx: &rusqlite::Transaction) -> Result<usize> {
    fn plain(v: &mut Value) -> bool {
        v.as_object_mut().is_some_and(|o| o.remove("color").is_some() | o.remove("initials").is_some())
    }
    fn each(list: Option<&mut Value>) -> bool {
        list.and_then(Value::as_array_mut).into_iter().flatten().fold(false, |any, v| plain(v) | any)
    }
    let mut changed = edit_naming(tx, "configs", "data", ("kind = ?1", "employee"), plain)?;
    changed += edit_naming(tx, "employee_revisions", "data", ("employee_id != ?1", ""), plain)?;
    for table in ["runs", "solos"] {
        let had = ("snapshot LIKE ?1 OR snapshot LIKE '%\"initials\"%'", "%\"color\"%");
        changed += edit_naming(tx, table, "snapshot", had, |s| each(s.get_mut("members")))?;
    }
    changed +=
        edit_naming(tx, "events", "data", ("type = ?1", "employees.proposed"), |d| each(d.get_mut("employees")))?;
    changed += edit_naming(
        tx,
        "events",
        "data",
        (
            "type IN ('tool.started', 'tool.completed') AND json_valid(data) AND json_extract(data, '$.tool') = ?1",
            "janus.propose_employees",
        ),
        |d| each(d.get_mut("args").and_then(|a| a.get_mut("employees"))),
    )?;
    Ok(changed)
}

/// Data version 161: who may dispatch work (`canDispatch`) is on record; nobody could, so every version
/// of an employee and every member of a record says so. What has it already stays, so it can run again.
pub fn nobody_dispatched_yet(tx: &rusqlite::Transaction) -> Result<usize> {
    fn cannot(v: &mut Value) -> bool {
        v.as_object_mut().is_some_and(|o| {
            let new = !o.contains_key("canDispatch");
            if new {
                o.insert("canDispatch".into(), json!(false));
            }
            new
        })
    }
    let mut changed = edit_naming(tx, "employee_revisions", "data", ("employee_id != ?1", ""), cannot)?;
    for table in ["runs", "solos"] {
        changed += edit_naming(tx, table, "snapshot", ("snapshot LIKE ?1", "%\"members\"%"), |s| {
            let members = s.get_mut("members").and_then(Value::as_array_mut);
            members.into_iter().flatten().fold(false, |any, m| cannot(m) | any)
        })?;
    }
    Ok(changed)
}

/// Data version 162: 接口人, for data seeded before it existed; data never seeded gets it on its first
/// start instead. Under the id it had then, with today's text (`seed_once_named`), as a first start makes it (its picture comes with the next one, `sync_seeds`), with
/// the version its history begins with. A digital employee the person has under this id stays theirs.
pub fn add_liaison(tx: &rusqlite::Transaction, given: &Given) -> Result<usize> {
    const ID: &str = LIAISON.0;
    let there: bool = tx.query_row(
        "SELECT NOT EXISTS (SELECT 1 FROM configs WHERE kind = 'meta' AND id = 'seeded')
             OR EXISTS (SELECT 1 FROM configs WHERE kind = 'employee' AND id = ?1)",
        [ID],
        |r| r.get(0),
    )?;
    if there {
        return Ok(0);
    }
    let r = seed_once_named(given.defaults, ID).expect("a default employee");
    let kept = json!({
        "name": r.file.name, "defaultName": true, "duty": r.file.duty, "group": r.file.group,
        "prompt": r.file.prompt, "agent": "", "model": "", "effort": "", "session": {}, "lead": r.file.lead,
        "proposeEmployees": false, "canDispatch": true, "avatar": "",
    });
    let mut employee = kept.clone();
    employee["id"] = json!(ID);
    employee["seed"] =
        json!({ "id": ID, "duty": text_hash(&r.file.duty), "prompt": text_hash(&r.file.prompt), "avatar": null });
    let now = janus_base::util::now_ms();
    tx.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('employee', ?1, ?2, ?3)",
        rusqlite::params![ID, employee.to_string(), now],
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO employee_revisions (employee_id, version, data, editor, reason, created_at)
         VALUES (?1, 1, ?2, '{\"kind\":\"migration\"}', '', ?3)",
        rusqlite::params![ID, kept.to_string(), now],
    )?;
    Ok(1)
}

/// Data version 164: only 招聘顾问 proposes digital employees and only 接口人 hands work out, because of
/// who they are: whether someone may (`proposeEmployees`, `canDispatch`) leaves the employees, their
/// versions and the members of the records. A member is on record as which of those that always stay it
/// is (`fixed`), so its chats have what is theirs whatever the person had switched, and nobody else's
/// do. Which one it is is told by the default the employee came from; a deleted one is known only by the
/// id defaults have. A version that changed nothing else stays, so the numbers the records name still say
/// the same version. Done already, nothing is left to do, so it can run again.
pub fn abilities_go_with_who_they_are(tx: &rusqlite::Transaction) -> Result<usize> {
    const FIXED: [&str; 3] = ["friend", "recruiter", "liaison"];
    fn plain(v: &mut Value) -> bool {
        v.as_object_mut().is_some_and(|o| o.remove("proposeEmployees").is_some() | o.remove("canDispatch").is_some())
    }
    // Whom each employee there is came from; `None` for the person's own.
    let from: HashMap<String, Option<String>> = tx
        .prepare(
            "SELECT id, CASE WHEN json_valid(data) THEN data ->> '$.seed.id' END FROM configs WHERE kind = 'employee'",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let member = |m: &mut Value| {
        let had = plain(m);
        let id = m["employee"].as_str().unwrap_or_default();
        let default = from.get(id).map_or(Some(id), Option::as_deref);
        let Some(which) = FIXED.into_iter().find(|f| Some(*f) == default) else { return had };
        if m["fixed"] == which {
            return had;
        }
        m["fixed"] = json!(which);
        true
    };
    let mut changed = edit_naming(tx, "configs", "data", ("kind = ?1", "employee"), plain)?;
    changed += edit_naming(tx, "employee_revisions", "data", ("employee_id != ?1", ""), plain)?;
    for table in ["runs", "solos"] {
        changed += edit_naming(tx, table, "snapshot", ("snapshot LIKE ?1", "%\"members\"%"), |s| {
            let members = s.get_mut("members").and_then(Value::as_array_mut);
            members.into_iter().flatten().fold(false, |any, m| member(m) | any)
        })?;
    }
    Ok(changed)
}

/// Data version 176: an Agent of kind `grok` leads nothing any more, so a digital employee bound to one is not
/// marked to lead (`lead`), archived or not, and the change is a version of its history, kept by the upgrade:
/// what the person set stays in the one before. The teams it leads in presets, drafts and records stay as they
/// are; the service says whom to put in charge where one is used. Not marked, it is left alone, so it can run
/// again.
pub fn nobody_leads_on_grok(tx: &rusqlite::Transaction) -> Result<usize> {
    let grok: Vec<String> = tx
        .prepare("SELECT id FROM configs WHERE kind = 'agent' AND json_valid(data) AND data ->> '$.kind' = 'grok'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let now = janus_base::util::now_ms();
    super::super::try_edit_configs(tx, "employee", |id, employee| {
        let on_grok = employee.get("agent").and_then(Value::as_str).is_some_and(|a| grok.iter().any(|g| g == a));
        if !on_grok || employee.get("lead") != Some(&json!(true)) {
            return Ok(false);
        }
        employee.insert("lead".into(), json!(false));
        let mut kept = employee.clone();
        for not_kept in ["id", "seed", "archivedAt"] {
            kept.remove(not_kept);
        }
        tx.execute(
            "INSERT INTO employee_revisions (employee_id, version, data, editor, reason, created_at)
             SELECT ?1, COALESCE(MAX(version), 0) + 1, ?2, '{\"kind\":\"migration\"}', '', ?3
               FROM employee_revisions WHERE employee_id = ?1",
            rusqlite::params![id, Value::Object(kept).to_string(), now],
        )?;
        Ok(true)
    })
}

/// Edit the JSON in `column` of the rows of `table` that `at` picks (a condition on `?1`, and what
/// that is); how many `f` changed. JSON that does not read is left alone.
pub(super) fn edit_naming(
    tx: &rusqlite::Transaction,
    table: &str,
    column: &str,
    at: (&str, &str),
    f: impl Fn(&mut Value) -> bool,
) -> Result<usize> {
    let rows: Vec<(i64, String)> = tx
        .prepare(&format!("SELECT rowid, {column} FROM {table} WHERE ({}) AND {column} IS NOT NULL", at.0))?
        .query_map([at.1], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (rowid, data) in rows {
        let Ok(mut v) = serde_json::from_str::<Value>(&data) else { continue };
        if f(&mut v) {
            tx.execute(
                &format!("UPDATE {table} SET {column} = ?1 WHERE rowid = ?2"),
                rusqlite::params![v.to_string(), rowid],
            )?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// Give the id `v` the new one when it is `then`; whether it was.
pub(super) fn same_id(v: &mut Value, then: &str, now: &str) -> bool {
    let same = v == then;
    if same {
        *v = json!(now);
    }
    same
}

/// Everywhere in `v` an `employee` is named by `then`, on its own or as the `id` of `{id, name}`,
/// name it by `now`; whether any was.
pub(super) fn names_employee(v: &mut Value, then: &str, now: &str) -> bool {
    match v {
        Value::Array(list) => list.iter_mut().fold(false, |any, v| names_employee(v, then, now) | any),
        Value::Object(o) => o.iter_mut().fold(false, |any, (k, v)| {
            any | match v {
                Value::String(_) if k == "employee" => same_id(v, then, now),
                Value::Object(e) if k == "employee" => e.get_mut("id").is_some_and(|id| same_id(id, then, now)),
                v => names_employee(v, then, now),
            }
        }),
        _ => false,
    }
}
