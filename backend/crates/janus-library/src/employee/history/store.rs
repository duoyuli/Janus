//! The versions of the digital employees (`employee_revisions`): one row each time an employee is
//! saved with something changed, written in the same transaction as the employee itself.

use crate::employee::Employee;

use anyhow::Result;
use janus_store::ConfigKind;
use janus_store::Db;
use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Who saved a version of a digital employee (`employee_revisions.editor`, as JSON).
// @project-doc docs/domains/20261031-agents_and_employees.md#employee_history
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Editor {
    /// The person, in the app: the employee editor, a group's menu, its picture, or deleting the
    /// Agent it was on.
    User,
    /// The person saved what the digital employee of chat `chat` proposed (`propose_employees`,
    /// `propose_tidy`).
    Proposal { chat: String },
    /// A terminal agent, with `janus employee bind`.
    Cli,
    /// Janus's default employees: made on a first start, moved to a newer build's text the person
    /// never edited, or the newer text the person adopted (「采用新版」).
    Default,
    /// The person put version `version` back.
    Restore { version: i64 },
    /// The version the data upgrade that brought the history began it with.
    Migration,
}

/// Who saves a digital employee and why: kept with the version it makes.
#[derive(Clone, Debug)]
pub struct Edit {
    pub by: Editor,
    /// Why, when the one who changed it said (a proposal's reason); empty otherwise.
    pub reason: String,
}

impl Edit {
    pub fn by(by: Editor) -> Edit {
        Edit { by, reason: String::new() }
    }

    /// The person, in the app.
    pub fn user() -> Edit {
        Edit::by(Editor::User)
    }
}

/// One saved version of a digital employee.
#[derive(Clone, Debug)]
pub struct Revision {
    /// Counted from 1 for each employee.
    pub version: i64,
    /// The employee as that version saved it; `seed` (Janus's record of a default) is not kept.
    pub employee: Employee,
    pub by: Editor,
    pub reason: String,
    pub at: i64,
}

/// What a version keeps of an employee: every field but its id (the row's), `seed`, which is
/// Janus's record of where a default came from, not what the person set, and whether it is
/// archived, which changes nothing of how it works.
pub(crate) fn content(employee: &Employee) -> Result<Value> {
    let mut v = serde_json::to_value(employee)?;
    if let Some(o) = v.as_object_mut() {
        o.remove("id");
        o.remove("seed");
        o.remove("archivedAt");
    }
    Ok(v)
}

/// The employee version `data` of employee `id` keeps.
fn employee_of(id: &str, data: &str) -> rusqlite::Result<Employee> {
    let mut v: Value = serde_json::from_str(data).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    v["id"] = Value::from(id);
    serde_json::from_value(v).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))
}

fn revision_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Revision> {
    let id: String = r.get(0)?;
    let data: String = r.get(2)?;
    let editor: String = r.get(3)?;
    Ok(Revision {
        version: r.get(1)?,
        employee: employee_of(&id, &data)?,
        by: serde_json::from_str(&editor).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?,
        reason: r.get(4)?,
        at: r.get(5)?,
    })
}

const SELECT: &str = "SELECT employee_id, version, data, editor, reason, created_at FROM employee_revisions";

/// Keep `employee` as its next version in `tx`, unless it is what its latest version holds
/// already; the version it made, if any.
pub(crate) fn keep_version(tx: &Transaction<'_>, employee: &Employee, edit: &Edit, now: i64) -> Result<Option<i64>> {
    let data = content(employee)?;
    let latest: Option<(i64, String)> = tx
        .query_row(
            "SELECT version, data FROM employee_revisions WHERE employee_id = ?1 ORDER BY version DESC LIMIT 1",
            params![employee.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((_, kept)) = &latest
        && serde_json::from_str::<Value>(kept).ok().as_ref() == Some(&data)
    {
        return Ok(None);
    }
    let version = latest.map_or(1, |(v, _)| v + 1);
    tx.execute(
        "INSERT INTO employee_revisions (employee_id, version, data, editor, reason, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![employee.id, version, data.to_string(), serde_json::to_string(&edit.by)?, edit.reason, now],
    )?;
    Ok(Some(version))
}

/// The queries of a digital employee's versions.
pub trait EmployeeHistoryDb {
    /// Save digital employee `employee` and, when something changed, keep it as its next version,
    /// together: the version it made, if any.
    fn put_employee(&self, employee: &Employee, edit: &Edit, now: i64) -> Result<Option<i64>>;

    /// Take back a save that made version `version`: the employee is `before` again and that
    /// version goes, as if the save never happened. A save made since stands, with its version:
    /// putting `before` back over it would leave its version current on an employee it no longer
    /// describes. Whether one was made: the latest version is not the one taken back (or, for a
    /// save that kept none, no longer what `before` holds).
    fn take_back_employee(&self, before: &Employee, version: Option<i64>, now: i64) -> Result<()>;

    /// Digital employee `id`'s versions, the oldest first.
    fn employee_revisions(&self, id: &str) -> Result<Vec<Revision>>;

    /// Digital employee `id` as its version `version` has it; `None` when there is no such version.
    fn employee_at(&self, id: &str, version: i64) -> Result<Option<Employee>>;

    /// Its latest version's number: what it is now, as a run's member records it.
    fn employee_version(&self, id: &str) -> Result<Option<i64>>;

    /// Delete digital employee `id` with its versions: its id may be given to someone new, who
    /// starts a history of their own.
    fn delete_employee(&self, id: &str) -> Result<()>;
}

impl EmployeeHistoryDb for Db {
    fn put_employee(&self, employee: &Employee, edit: &Edit, now: i64) -> Result<Option<i64>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        self.put_config_in(&tx, ConfigKind::Employee, &employee.id, &serde_json::to_value(employee)?, now)?;
        let version = keep_version(&tx, employee, edit, now)?;
        tx.commit()?;
        Ok(version)
    }

    fn take_back_employee(&self, before: &Employee, version: Option<i64>, now: i64) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let latest: Option<(i64, String)> = tx
            .query_row(
                "SELECT version, data FROM employee_revisions WHERE employee_id = ?1 ORDER BY version DESC LIMIT 1",
                params![before.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let ours = match (version, &latest) {
            (Some(v), Some((l, _))) => v == *l,
            (Some(_), None) => false,
            (None, Some((_, kept))) => serde_json::from_str::<Value>(kept).ok() == Some(content(before)?),
            (None, None) => true,
        };
        if !ours {
            return Ok(());
        }
        self.put_config_in(&tx, ConfigKind::Employee, &before.id, &serde_json::to_value(before)?, now)?;
        if let Some(version) = version {
            tx.execute(
                "DELETE FROM employee_revisions WHERE employee_id = ?1 AND version = ?2",
                params![before.id, version],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn employee_revisions(&self, id: &str) -> Result<Vec<Revision>> {
        self.rows(&format!("{SELECT} WHERE employee_id = ?1 ORDER BY version"), params![id], revision_row)
    }

    fn employee_at(&self, id: &str, version: i64) -> Result<Option<Employee>> {
        let sql = format!("{SELECT} WHERE employee_id = ?1 AND version = ?2");
        let found: Vec<Revision> = self.rows(&sql, params![id, version], revision_row)?;
        Ok(found.into_iter().next().map(|r| r.employee))
    }

    fn employee_version(&self, id: &str) -> Result<Option<i64>> {
        let conn = self.conn();
        Ok(conn
            .query_row("SELECT MAX(version) FROM employee_revisions WHERE employee_id = ?1", params![id], |r| r.get(0))
            .optional()?
            .flatten())
    }

    fn delete_employee(&self, id: &str) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM configs WHERE kind = ?1 AND id = ?2", params![ConfigKind::Employee.as_str(), id])?;
        tx.execute("DELETE FROM employee_revisions WHERE employee_id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }
}
