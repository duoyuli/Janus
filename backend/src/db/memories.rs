//! A workspace's team memory (`memories`): notes its runs' agents keep for the runs after them,
//! each with where it came from, and the versions each note had before (`memory_revisions`). The
//! rules are the orchestrator's (`orchestrator/memory.rs`).
// @project-doc docs/domains/20261123-team_memory.md#memory_model

use super::Db;
use crate::status::RunStatus;
use crate::wire::wire_enum;
use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

wire_enum! {
    /// What a note is: a fact about the project, a decision and its reason, a trap someone fell
    /// into, how to do something, or what the person asked for or corrected.
    #[derive(Default)]
    pub enum MemoryKind {
        #[default]
        Fact = "fact",
        Decision = "decision",
        Pitfall = "pitfall",
        HowTo = "howto",
        Preference = "preference",
    }
}

wire_enum! {
    /// What ended a version of a note (`memory_revisions.change`).
    pub enum MemoryChange {
        /// A later write replaced it.
        Rewritten = "rewritten",
        /// The consolidation merged the note into another (`into`) and took it out.
        Merged = "merged",
        /// The consolidation took the note out.
        Removed = "removed",
        /// The person (or the undoing of a consolidation) brought an earlier version back over it.
        Restored = "restored",
        /// The person deleted the note: only its title stays, until the next consolidation is told.
        UserDeleted = "user_deleted",
    }
}

/// A file a note rests on: its path in the working directory, and a hash of what it held when the
/// note was written (`orchestrator/memory/refs.rs`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct NoteRef {
    pub path: String,
    pub hash: String,
}

/// One note, as stored and as the app and the agents read it. `run` and `who` say who wrote this
/// version: a member of that run (`who` is its member id, `author` its name), or the person
/// (`who` is `user`, no run); who wrote it first is in its revisions. `external`: a session that
/// wrote it, or a note merged into it, had read outside content first. `run_goal` and `run_status`
/// are read from the run beside it: a note from a cancelled run is not handed to later runs, and
/// the next consolidation removes it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub id: String,
    pub workspace: String,
    pub kind: MemoryKind,
    pub title: String,
    pub hook: String,
    pub body: String,
    pub refs: Vec<NoteRef>,
    pub external: bool,
    pub run: Option<String>,
    pub who: String,
    pub author: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub run_goal: Option<String>,
    pub run_status: Option<String>,
}

impl Memory {
    /// Whether later runs get it: not when the run that wrote it was cancelled.
    pub fn in_use(&self) -> bool {
        self.run_status.as_deref().and_then(RunStatus::parse) != Some(RunStatus::Cancelled)
    }

    /// Whether this version is the person's own.
    pub fn by_user(&self) -> bool {
        self.who == "user"
    }
}

/// What a write sets; who wrote it and when come with it.
pub struct MemoryWrite<'a> {
    pub kind: MemoryKind,
    pub title: &'a str,
    pub hook: &'a str,
    pub body: &'a str,
    pub refs: &'a [NoteRef],
    pub external: bool,
    pub run: Option<&'a str>,
    pub who: &'a str,
    pub author: &'a str,
}

/// An earlier version of a note (`note`: as it was then, with who wrote that version), and what
/// ended it: a change (`change`) at `changed_at`, in run `changed_in` (none: the person), for
/// `reason`, into note `into` for a merge. `seq` orders them.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRevision {
    pub seq: i64,
    pub note: Memory,
    pub change: MemoryChange,
    pub changed_at: i64,
    pub changed_in: Option<String>,
    pub reason: String,
    pub into: Option<String>,
}

/// Who changes a note and why, as its revision records it.
pub struct ChangeBy<'a> {
    pub change: MemoryChange,
    pub run: Option<&'a str>,
    pub reason: &'a str,
    pub into: Option<&'a str>,
}

const SELECT: &str = "SELECT m.id, m.workspace, m.kind, m.title, m.hook, m.body, m.refs, m.external, m.run_id, m.who,
        m.author, m.created_at, m.updated_at, r.goal, r.status
   FROM memories m LEFT JOIN runs r ON r.id = m.run_id";

const SELECT_REVISION: &str = "SELECT m.memory_id, m.workspace, m.kind, m.title, m.hook, m.body, m.refs, m.external,
        m.run_id, m.who, m.author, m.created_at, m.written_at, r.goal, r.status,
        m.seq, m.change, m.changed_at, m.changed_in, m.reason, m.into_id
   FROM memory_revisions m LEFT JOIN runs r ON r.id = m.run_id";

fn memory_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Memory> {
    Ok(Memory {
        id: r.get(0)?,
        workspace: r.get(1)?,
        kind: MemoryKind::parse(&r.get::<_, String>(2)?).unwrap_or_default(),
        title: r.get(3)?,
        hook: r.get(4)?,
        body: r.get(5)?,
        refs: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
        external: r.get(7)?,
        run: r.get(8)?,
        who: r.get(9)?,
        author: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
        run_goal: r.get(13)?,
        run_status: r.get(14)?,
    })
}

fn revision_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryRevision> {
    Ok(MemoryRevision {
        note: memory_row(r)?,
        seq: r.get(15)?,
        change: MemoryChange::parse(&r.get::<_, String>(16)?).unwrap_or(MemoryChange::Rewritten),
        changed_at: r.get(17)?,
        changed_in: r.get(18)?,
        reason: r.get(19)?,
        into: r.get(20)?,
    })
}

fn refs_json(refs: &[NoteRef]) -> String {
    serde_json::to_string(refs).unwrap_or_else(|_| "[]".into())
}

/// Keep note `id` as it is now as a revision ended by `by`; false when there is no such note.
fn keep_version(tx: &Transaction<'_>, id: &str, by: &ChangeBy<'_>, now: i64) -> Result<bool> {
    let n = tx.execute(
        "INSERT INTO memory_revisions (memory_id, workspace, kind, title, hook, body, refs, external, run_id, who, author,
                                       created_at, written_at, change, changed_at, changed_in, reason, into_id)
         SELECT id, workspace, kind, title, hook, body, refs, external, run_id, who, author, created_at, updated_at,
                ?2, ?3, ?4, ?5, ?6
           FROM memories WHERE id = ?1",
        params![id, by.change.as_str(), now, by.run, by.reason, by.into],
    )?;
    Ok(n > 0)
}

impl Db {
    /// A workspace's notes, the most recently changed first.
    pub fn memories(&self, workspace: &str) -> Result<Vec<Memory>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!("{SELECT} WHERE m.workspace = ?1 ORDER BY m.updated_at DESC, m.id"))?;
        let rows = stmt.query_map(params![workspace], memory_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn memory(&self, id: &str) -> Result<Option<Memory>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(&format!("{SELECT} WHERE m.id = ?1"), params![id], memory_row).optional()?)
    }

    pub fn insert_memory(&self, id: &str, workspace: &str, w: &MemoryWrite<'_>, now: i64) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO memories (id, workspace, kind, title, hook, body, refs, external, run_id, who, author, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
            params![
                id,
                workspace,
                w.kind.as_str(),
                w.title,
                w.hook,
                w.body,
                refs_json(w.refs),
                w.external,
                w.run,
                w.who,
                w.author,
                now
            ],
        )?;
        Ok(())
    }

    /// Rewrite a note: the version it had is kept as a revision ended by `by`, and this write's
    /// writer is who the note is from now.
    pub fn update_memory(&self, id: &str, w: &MemoryWrite<'_>, by: &ChangeBy<'_>, now: i64) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        if !keep_version(&tx, id, by, now)? {
            bail!("笔记 {id} 不存在");
        }
        tx.execute(
            "UPDATE memories SET kind = ?2, title = ?3, hook = ?4, body = ?5, refs = ?6, external = ?7, run_id = ?8,
                    who = ?9, author = ?10, updated_at = ?11
             WHERE id = ?1",
            params![
                id,
                w.kind.as_str(),
                w.title,
                w.hook,
                w.body,
                refs_json(w.refs),
                w.external,
                w.run,
                w.who,
                w.author,
                now
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Mark a note as written after reading outside content, without a new version: a note merged
    /// into it had been.
    pub fn mark_memory_external(&self, id: &str) -> Result<()> {
        self.0.lock().unwrap().execute("UPDATE memories SET external = 1 WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Take a note out, keeping it as its last revision (merged or removed by a consolidation), so
    /// it can be brought back.
    pub fn take_out_memory(&self, id: &str, by: &ChangeBy<'_>, now: i64) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        if !keep_version(&tx, id, by, now)? {
            bail!("笔记 {id} 不存在");
        }
        tx.execute("DELETE FROM memories WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    /// Put version `from` of a note back as the note: over the note as it is now (kept as a
    /// revision ended by `by`), or as the note again when it was taken out. It keeps the writer it
    /// had and is dated `now`.
    pub fn restore_memory(&self, from: &MemoryRevision, by: &ChangeBy<'_>, now: i64) -> Result<()> {
        let m = &from.note;
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        keep_version(&tx, &m.id, by, now)?;
        tx.execute(
            "INSERT INTO memories (id, workspace, kind, title, hook, body, refs, external, run_id, who, author, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT (id) DO UPDATE SET kind = excluded.kind, title = excluded.title, hook = excluded.hook,
                body = excluded.body, refs = excluded.refs, external = excluded.external, run_id = excluded.run_id,
                who = excluded.who, author = excluded.author, updated_at = excluded.updated_at",
            params![
                m.id,
                m.workspace,
                m.kind.as_str(),
                m.title,
                m.hook,
                m.body,
                refs_json(&m.refs),
                m.external,
                m.run,
                m.who,
                m.author,
                m.created_at,
                now
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The person deletes a note: it goes with every version it had, leaving only its title for
    /// the next consolidation (so it does not write it back).
    pub fn delete_memory(&self, id: &str, now: i64) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM memory_revisions WHERE memory_id = ?1", params![id])?;
        tx.execute(
            "INSERT INTO memory_revisions (memory_id, workspace, kind, title, hook, body, refs, external, run_id, who, author,
                                           created_at, written_at, change, changed_at, changed_in, reason, into_id)
             SELECT id, workspace, kind, title, '', '', '[]', 0, NULL, 'user', '', created_at, updated_at, ?2, ?3, NULL, '', NULL
               FROM memories WHERE id = ?1",
            params![id, MemoryChange::UserDeleted.as_str(), now],
        )?;
        tx.execute("DELETE FROM memories WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    /// The earlier versions of a note, oldest first.
    pub fn memory_revisions(&self, id: &str) -> Result<Vec<MemoryRevision>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!("{SELECT_REVISION} WHERE m.memory_id = ?1 ORDER BY m.seq"))?;
        let rows = stmt.query_map(params![id], revision_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The first version of each note of a workspace that has been changed since: who wrote it first.
    pub fn first_memory_versions(&self, workspace: &str) -> Result<HashMap<String, MemoryRevision>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "{SELECT_REVISION} WHERE m.workspace = ?1 AND m.change != 'user_deleted'
               AND m.seq = (SELECT MIN(seq) FROM memory_revisions WHERE memory_id = m.memory_id)"
        ))?;
        let rows = stmt.query_map(params![workspace], revision_row)?;
        Ok(rows.map(|r| r.map(|r| (r.note.id.clone(), r))).collect::<rusqlite::Result<_>>()?)
    }

    /// The versions run `run` ended, oldest first: what a consolidation changed.
    pub fn memory_revisions_changed_in(&self, run: &str) -> Result<Vec<MemoryRevision>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!("{SELECT_REVISION} WHERE m.changed_in = ?1 ORDER BY m.seq"))?;
        let rows = stmt.query_map(params![run], revision_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The versions run `run` wrote that a later change ended, oldest first.
    pub fn memory_revisions_written_in(&self, run: &str) -> Result<Vec<MemoryRevision>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!("{SELECT_REVISION} WHERE m.run_id = ?1 ORDER BY m.seq"))?;
        let rows = stmt.query_map(params![run], revision_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The notes of a workspace a consolidation took out and nobody brought back, each as its
    /// last version, the most recently taken out first.
    pub fn taken_out_memories(&self, workspace: &str) -> Result<Vec<MemoryRevision>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "{SELECT_REVISION}
             WHERE m.workspace = ?1 AND m.change IN ('merged', 'removed')
               AND m.seq = (SELECT MAX(seq) FROM memory_revisions WHERE memory_id = m.memory_id)
               AND m.memory_id NOT IN (SELECT id FROM memories)
             ORDER BY m.changed_at DESC, m.seq DESC"
        ))?;
        let rows = stmt.query_map(params![workspace], revision_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How many notes still taken out were merged into each note of a workspace.
    pub fn merged_into(&self, workspace: &str) -> Result<HashMap<String, usize>> {
        Ok(self
            .taken_out_memories(workspace)?
            .into_iter()
            .filter(|r| r.change == MemoryChange::Merged)
            .filter_map(|r| r.into)
            .fold(HashMap::new(), |mut acc, into| {
                *acc.entry(into).or_default() += 1;
                acc
            }))
    }

    /// The titles of the notes of a workspace the person deleted since its last consolidation.
    pub fn user_deleted_memories(&self, workspace: &str) -> Result<Vec<String>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT title FROM memory_revisions WHERE workspace = ?1 AND change = 'user_deleted' ORDER BY changed_at",
        )?;
        let rows = stmt.query_map(params![workspace], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A consolidation was told what the person deleted: the titles go.
    pub fn forget_user_deleted_memories(&self, workspace: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "DELETE FROM memory_revisions WHERE workspace = ?1 AND change = 'user_deleted'",
            params![workspace],
        )?;
        Ok(())
    }

    /// Drop the notes taken out before `before` that nobody brought back, with their versions.
    pub fn purge_taken_out_memories(&self, before: i64) -> Result<usize> {
        Ok(self.0.lock().unwrap().execute(
            "DELETE FROM memory_revisions WHERE memory_id IN (
               SELECT m.memory_id FROM memory_revisions m
                WHERE m.change IN ('merged', 'removed') AND m.changed_at < ?1
                  AND m.seq = (SELECT MAX(seq) FROM memory_revisions WHERE memory_id = m.memory_id)
                  AND m.memory_id NOT IN (SELECT id FROM memories))",
            params![before],
        )?)
    }

    /// How often each note was handed to a working session by `janus.recall`, and when last, from
    /// the `memory.recalled` events of every run.
    pub fn memory_recalls(&self) -> Result<HashMap<String, (usize, i64)>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT j.value, COUNT(*), MAX(e.ts) FROM events e, json_each(e.data, '$.ids') j
              WHERE e.type = 'memory.recalled' GROUP BY j.value",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)? as usize, r.get(2)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A deleted workspace takes its notes and their versions with it.
    pub fn delete_workspace_memories(&self, workspace: &str) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM memories WHERE workspace = ?1", params![workspace])?;
        tx.execute("DELETE FROM memory_revisions WHERE workspace = ?1", params![workspace])?;
        tx.commit()?;
        Ok(())
    }
}
