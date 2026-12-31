//! Data version 173: 接口人 (Liaison) is called 项目主控 (Project Hub), and `project-hub` wherever its id,
//! or what it is, is on record.

use super::employees::{edit_naming, names_employee, same_id};
use anyhow::{Context, Result};
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Value, json};
use std::path::Path;

/// The id of its default, which the person's own record of it goes by too, and what a member is on record
/// as (`fixed`): then and now.
const ID: (&str, &str) = ("liaison", "project-hub");

/// What it is called until the person names it, in each language: then and now.
const NAMES: [(&str, &str); 2] = [("接口人", "项目主控"), ("Liaison", "Project Hub")];

/// The names it came with, of which `kept` is not one: what the person called it, or whoever of theirs has
/// its id.
struct Names<'a> {
    kept: Option<&'a str>,
}

impl Names<'_> {
    /// Give `name` the new one when it is one it came with; whether it was.
    fn renew(&self, name: Option<&mut Value>) -> bool {
        let Some(name) = name else { return false };
        let new = NAMES.iter().find(|(then, _)| *name == *then && self.kept != Some(*then)).map(|(_, now)| *now);
        if let Some(new) = new {
            *name = json!(new);
        }
        new.is_some()
    }
}

/// 接口人 becomes 项目主控, the way 张小龙 became 马化腾 in version 143: whoever still goes by the
/// default's name takes the new one, in its versions too, and a name the person gave it stays. Its id
/// follows everywhere it is named (`ids_follow`): a default is found by its id (`sync_seeds`). Someone of the
/// person's who has the new id makes room for it, under the first id that is free (`project-hub-2`), as whoever
/// is made with a name already taken gets; nothing else of theirs changes. One the person deleted takes
/// nobody's place. What it is follows too, as that is told by the default it came from: in its record, the
/// members of the records (`fixed`) and the steward's activity (`to`). It is the same one under another name,
/// so whoever shows it by the name on record does too: the members, who said or stopped something, who heard a
/// request first, who wrote a memory. What was said, and the text of the log, stay.
pub fn the_liaison_is_the_project_hub(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    let (then, now) = ID;
    let own: Option<(String, String)> = tx
        .query_row(
            "SELECT id, data FROM configs WHERE kind = 'employee' AND json_valid(data) AND data ->> '$.seed.id' = ?1",
            [then],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let own: Option<(String, Value)> =
        own.map(|(id, data)| Ok::<_, serde_json::Error>((id, serde_json::from_str(&data)?))).transpose()?;
    let row = |id: &str| -> Result<Option<Value>> {
        let data: Option<String> = tx
            .query_row("SELECT data FROM configs WHERE kind = 'employee' AND id = ?1", [id], |r| r.get(0))
            .optional()?;
        Ok(data.and_then(|d| serde_json::from_str(&d).ok()))
    };
    let is_there = |id: &str| -> Result<bool> {
        Ok(tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM configs WHERE kind = 'employee' AND id = ?1)
                 OR EXISTS (SELECT 1 FROM employee_revisions WHERE employee_id = ?1)",
            [id],
            |r| r.get(0),
        )?)
    };
    // Whose id becomes which, in order. One deleted before is still named by the records it worked in, by an id
    // that is nobody else's.
    let moves = match &own {
        Some((id, _)) if is_there(now)? => {
            let mut n = 2;
            while is_there(&format!("{now}-{n}"))? {
                n += 1;
            }
            vec![(now.to_string(), format!("{now}-{n}")), (id.clone(), now.to_string())]
        }
        Some((id, _)) => vec![(id.clone(), now.to_string())],
        None if !is_there(then)? && !is_there(now)? => vec![(then.to_string(), now.to_string())],
        None => vec![],
    };

    let called = match &own {
        Some((_, e)) => Some(e.clone()).filter(|e| e["defaultName"] != true),
        None => row(then)?,
    };
    let names = Names { kept: called.as_ref().and_then(|e| e["name"].as_str()) };

    let mut changed = 0;
    if let Some((id, was)) = &own {
        let mut e = was.clone();
        e["seed"]["id"] = json!(now);
        goes_by_the_new_name(&mut e);
        tx.execute("UPDATE configs SET data = ?1 WHERE kind = 'employee' AND id = ?2", params![e.to_string(), id])?;
        changed += 1;
        changed += edit_naming(tx, "employee_revisions", "data", ("employee_id = ?1", id), goes_by_the_new_name)?;
    }
    changed += records_say_what_it_is(tx, &names)?;
    changed += tx.execute(
        "UPDATE steward_activity SET data = json_set(data, '$.to', 'project_hub')
         WHERE json_valid(data) AND data ->> '$.to' = ?1",
        [then],
    )?;
    changed += the_log_names_it(tx, &names)?;
    for (from, to) in &moves {
        changed += ids_follow(tx, from, to)?;
    }
    // The files last: a failure above leaves the pictures where the database still says they are.
    if let Some(home) = home {
        let of = |id: &str| home.join("data/employees").join(id);
        if let [(theirs, room), (id, _)] = &moves[..] {
            let hub_waits = of(id).exists() || own.iter().all(|(_, e)| e["avatar"].as_str().is_none_or(str::is_empty));
            changed += make_room(&of(theirs), &of(room), hub_waits)?;
        }
        if let Some((from, to)) = moves.last() {
            changed += super::runs::move_folder(&of(from), &of(to))?;
        }
    }
    Ok(changed)
}

/// An employee still called by its default's name (`defaultName`) keeps the default's Chinese one.
fn goes_by_the_new_name(e: &mut Value) -> bool {
    let (_, now) = NAMES[0];
    let renamed = e["defaultName"] == true && e["name"] != now;
    if renamed {
        e["name"] = json!(now);
    }
    renamed
}

/// The members of the records that are it say so, by its name; and so do the memories it wrote there.
fn records_say_what_it_is(tx: &Transaction, names: &Names) -> Result<usize> {
    let (then, now) = ID;
    let mut changed = 0;
    for (old, new) in NAMES.iter().filter(|(old, _)| names.kept != Some(*old)) {
        for table in ["memories", "memory_revisions"] {
            changed += tx.execute(
                &format!(
                    "UPDATE {table} SET author = ?2 WHERE author = ?1 AND record_id IN (
                       SELECT id FROM solos WHERE CASE WHEN json_valid(snapshot) THEN EXISTS (
                         SELECT 1 FROM json_each(snapshot, '$.members') m WHERE m.value ->> '$.fixed' = ?3) END)"
                ),
                [*old, *new, then],
            )?;
        }
    }
    for table in ["runs", "solos"] {
        changed += edit_naming(tx, table, "snapshot", ("instr(snapshot, ?1) > 0", "\"liaison\""), |s| {
            let members = s.get_mut("members").and_then(Value::as_array_mut);
            members.into_iter().flatten().filter(|m| m["fixed"] == then).fold(false, |_, m| {
                m["fixed"] = json!(now);
                names.renew(m.get_mut("name"));
                true
            })
        })?;
    }
    Ok(changed)
}

/// The events that keep the name of who said or stopped something (`byName`), heard a request first
/// (`firstAsked`) or gave it back, watches a Loop, is in a chat, or is proposed a change to.
fn the_log_names_it(tx: &Transaction, names: &Names) -> Result<usize> {
    let mut changed = 0;
    // Only it hands work out in a chat, and is what a Loop's session is with; the lead of a run hears
    // what its own collaborators ask.
    let by_a_chat = |d: &mut Value| d["by"] == "chat" && names.renew(d.get_mut("byName"));
    let heard = |d: &mut Value| d["firstAsked"]["chat"].is_string() && names.renew(d.pointer_mut("/firstAsked/name"));
    let gave_back = |d: &mut Value| d["lead"] != true && names.renew(d.get_mut("name"));
    let watches = |d: &mut Value| d["by"]["employee"] == ID.0 && names.renew(d.get_mut("name"));
    let is_in = |d: &mut Value| d["employee"]["id"] == ID.0 && names.renew(d.pointer_mut("/employee/name"));
    let proposed = |d: &mut Value| {
        let list = d.get_mut("employees").and_then(Value::as_array_mut);
        list.into_iter().flatten().fold(false, |any, e| (e["changes"] == ID.0 && names.renew(e.get_mut("name"))) | any)
    };
    type Edit<'a> = &'a dyn Fn(&mut Value) -> bool;
    let edits: [(&[&str], Edit); 6] = [
        (&["user.message", "session.interrupted", "run.round_stopped", "run.cancelled"], &by_a_chat),
        (&["question.escalated", "approval.requested"], &heard),
        (&["question.returned"], &gave_back),
        (&["loop.handed_over", "loop.retuned"], &watches),
        (&["run.created"], &is_in),
        (&["employees.proposed"], &proposed),
    ];
    for (kinds, edit) in edits {
        for (old, _) in NAMES {
            let of = format!("type IN ('{}') AND instr(data, ?1) > 0", kinds.join("', '"));
            changed += edit_naming(tx, "events", "data", (&of, old), edit)?;
        }
    }
    Ok(changed)
}

/// The folder of the picture of whoever makes room goes from `theirs` to `room`. It is there from then on, empty
/// when they had none: when the database did not keep the move and it is done again, that says that what is in
/// `theirs` now is the hub's. While the hub's own is still to come (`hub_waits`), what is there is theirs, and
/// a `room` already there was left by someone deleted.
fn make_room(theirs: &Path, room: &Path, hub_waits: bool) -> Result<usize> {
    let left_over = room.exists() && theirs.exists() && hub_waits;
    if room.exists() && !left_over {
        return Ok(0);
    }
    if left_over {
        janus_base::sys::remove_dir_all(room).with_context(|| format!("没能删掉 {}", room.display()))?;
    }
    if theirs.exists() {
        return super::runs::move_folder(theirs, room);
    }
    std::fs::create_dir_all(room).with_context(|| format!("没能新建 {}", room.display()))?;
    Ok(0)
}

/// Whoever has the id `then` has `now`, in every place they are named by it: their record and its versions,
/// presets, projects and the ones being cloned, Loops, the records and the events that say who it was, the
/// steward's dispatches, and the recruiter's suggestions.
fn ids_follow(tx: &Transaction, then: &str, now: &str) -> Result<usize> {
    let mut changed = tx.execute(
        "UPDATE configs SET id = ?1, data = json_set(data, '$.id', ?1) WHERE kind = 'employee' AND id = ?2",
        [now, then],
    )?;
    changed += tx.execute("UPDATE employee_revisions SET employee_id = ?1 WHERE employee_id = ?2", [now, then])?;
    let who = |v: &mut Value| names_employee(v, then, now);
    for kind in ["preset", "project", "project_clone", "loop"] {
        changed += edit_naming(tx, "configs", "data", ("kind = ?1", kind), who)?;
    }
    let quoted = format!("\"{then}\"");
    for table in ["runs", "solos"] {
        changed += edit_naming(tx, table, "snapshot", ("instr(snapshot, ?1) > 0", &quoted), who)?;
    }
    // Kept as the service writes it, key for key: drafts are found by the whole text of it.
    changed += tx.execute(
        "UPDATE steward_dispatches SET who = replace(who, ?1, ?2) WHERE instr(who, ?1) > 0",
        [format!("\"employee\":\"{then}\""), format!("\"employee\":\"{now}\"")],
    )?;
    changed += edit_naming(tx, "employee_tidy", "change", ("instr(change, ?1) > 0", &quoted), |change| {
        let mut any = false;
        for one in ["/merge/into", "/archive/who"] {
            any |= change.pointer_mut(one).is_some_and(|id| same_id(id, then, now));
        }
        for from in change.pointer_mut("/merge/from").and_then(Value::as_array_mut).into_iter().flatten() {
            any |= same_id(from, then, now);
        }
        any
    })?;
    let of = "(type = 'run.created' OR type LIKE 'loop.%' OR type LIKE 'employees.%') AND instr(data, ?1) > 0";
    changed += edit_naming(tx, "events", "data", (of, &quoted), |d| {
        let mut any = names_employee(d, then, now);
        for list in ["employees", "updated"] {
            for e in d.get_mut(list).and_then(Value::as_array_mut).into_iter().flatten() {
                // One proposed says whom it changes; one made is `{id, name}`, or its id.
                any |= e.get_mut("changes").is_some_and(|id| same_id(id, then, now));
                any |= same_id(e, then, now) || e.get_mut("id").is_some_and(|id| same_id(id, then, now));
            }
        }
        any
    })?;
    Ok(changed)
}
