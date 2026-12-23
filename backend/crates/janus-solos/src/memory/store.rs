//! A project memory (`memories`): memories its runs' agents keep for the runs after them,
//! each with where it came from, and the versions each memory had before (`memory_revisions`). The
//! rules are the orchestrator's (`orchestrator/memory.rs`).

use anyhow::{Result, bail};
use janus_base::wire_enum;
use janus_kernel::records::PROJECT_OF;
use janus_model::memory::{Memory, MemoryBasis, MemoryKind, MemoryRef};
use janus_model::record::events::EventKind;
use janus_model::record::status::RecordStatus;
use janus_model::record::{Actor, LogOwner};
use janus_store::Db;
use rusqlite::{OptionalExtension, Transaction, params};
use serde::Serialize;
use std::collections::HashMap;

wire_enum! {
    /// What ended a version of a memory (`memory_revisions.change`).
    pub enum MemoryChange {
        /// A later write replaced it.
        Rewritten = "rewritten",
        /// The consolidation merged the memory into another (`into`) and took it out.
        Merged = "merged",
        /// The consolidation took the memory out.
        Removed = "removed",
        /// The person (or the undoing of a consolidation) brought an earlier version back over it.
        Restored = "restored",
        /// The person deleted the memory: only its title stays, until the next consolidation is told.
        UserDeleted = "user_deleted",
    }
}

/// What a write sets; who wrote it and when come with it.
pub struct MemoryWrite<'a> {
    pub kind: MemoryKind,
    pub title: &'a str,
    pub hook: &'a str,
    pub body: &'a str,
    pub refs: &'a [MemoryRef],
    pub external: bool,
    pub basis: MemoryBasis,
    pub record_id: Option<&'a str>,
    pub who: Actor,
    pub author: &'a str,
}

/// An earlier version of a memory (`memory`: as it was then, with who wrote that version), and what
/// ended it: a change (`change`) at `changed_at`, in record `changed_in` (none: the person), for
/// `reason`, into memory `into` for a merge. `seq` orders them.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRevision {
    pub seq: i64,
    pub memory: Memory,
    pub change: MemoryChange,
    pub changed_at: i64,
    pub changed_in: Option<String>,
    pub reason: String,
    pub into_id: Option<String>,
}

/// Who changes a memory and why, as its revision records it.
pub struct ChangeBy<'a> {
    pub change: MemoryChange,
    pub changed_in: Option<&'a str>,
    pub reason: &'a str,
    pub into_id: Option<&'a str>,
}

const SELECT: &str = "SELECT m.id, m.project, m.kind, m.title, m.hook, m.body, m.refs, m.external, m.record_id, m.who,
        m.author, m.created_at, m.updated_at, r.goal, r.status, m.basis, r.solo
   FROM memories m LEFT JOIN (SELECT id, CASE WHEN title != '' THEN title ELSE goal END AS goal, status, FALSE AS solo FROM runs UNION ALL SELECT id, title, status, TRUE FROM solos) r ON r.id = m.record_id";

const SELECT_REVISION: &str = "SELECT m.memory_id, m.project, m.kind, m.title, m.hook, m.body, m.refs, m.external,
        m.record_id, m.who, m.author, m.created_at, m.written_at, r.goal, r.status, m.basis, r.solo,
        m.seq, m.change, m.changed_at, m.changed_in, m.reason, m.into_id
   FROM memory_revisions m LEFT JOIN (SELECT id, CASE WHEN title != '' THEN title ELSE goal END AS goal, status, FALSE AS solo FROM runs UNION ALL SELECT id, title, status, TRUE FROM solos) r ON r.id = m.record_id";

fn memory_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Memory> {
    Ok(Memory {
        id: r.get(0)?,
        project: r.get(1)?,
        kind: MemoryKind::parse(&r.get::<_, String>(2)?).unwrap_or_default(),
        title: r.get(3)?,
        hook: r.get(4)?,
        body: r.get(5)?,
        refs: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
        external: r.get(7)?,
        basis: MemoryBasis::parse(&r.get::<_, String>(15)?).unwrap_or_default(),
        record_id: r.get(8)?,
        who: Actor::of(&r.get::<_, String>(9)?),
        author: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
        record_owner: r.get::<_, Option<bool>>(16)?.map(|solo| if solo { LogOwner::Solo } else { LogOwner::Run }),
        record_title: r.get(13)?,
        record_status: r.get::<_, Option<String>>(14)?.as_deref().and_then(RecordStatus::parse),
    })
}

fn revision_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryRevision> {
    Ok(MemoryRevision {
        memory: memory_row(r)?,
        seq: r.get(17)?,
        change: MemoryChange::parse(&r.get::<_, String>(18)?).unwrap_or(MemoryChange::Rewritten),
        changed_at: r.get(19)?,
        changed_in: r.get(20)?,
        reason: r.get(21)?,
        into_id: r.get(22)?,
    })
}

fn refs_json(refs: &[MemoryRef]) -> String {
    serde_json::to_string(refs).unwrap_or_else(|_| "[]".into())
}

/// Keep memory `id` as it is now as a revision ended by `by`; false when there is no such memory.
fn keep_version(tx: &Transaction<'_>, id: &str, by: &ChangeBy<'_>, now: i64) -> Result<bool> {
    let n = tx.execute(
        "INSERT INTO memory_revisions (memory_id, project, kind, title, hook, body, refs, external, basis, record_id, who,
                                       author, created_at, written_at, change, changed_at, changed_in, reason, into_id)
         SELECT id, project, kind, title, hook, body, refs, external, basis, record_id, who, author, created_at, updated_at,
                ?2, ?3, ?4, ?5, ?6
           FROM memories WHERE id = ?1",
        params![id, by.change.as_str(), now, by.changed_in, by.reason, by.into_id],
    )?;
    Ok(n > 0)
}

/// The queries of the project memory's tables.
pub trait MemoryDb {
    /// A project's memories, the most recently changed first.
    fn memories(&self, project: &str) -> Result<Vec<Memory>>;

    fn memory(&self, id: &str) -> Result<Option<Memory>>;

    fn insert_memory(&self, id: &str, project: &str, w: &MemoryWrite<'_>, now: i64) -> Result<()>;

    /// Rewrite a memory: the version it had is kept as a revision ended by `by`, and this write's
    /// writer is who the memory is from now.
    fn update_memory(&self, id: &str, w: &MemoryWrite<'_>, by: &ChangeBy<'_>, now: i64) -> Result<()>;

    /// Mark a memory as written after reading outside content, without a new version: a memory merged
    /// into it had been.
    fn mark_memory_external(&self, id: &str) -> Result<()>;

    /// Take a memory out, keeping it as its last revision (merged or removed by a consolidation), so
    /// it can be brought back.
    fn take_out_memory(&self, id: &str, by: &ChangeBy<'_>, now: i64) -> Result<()>;

    /// Put version `from` of a memory back as the memory: over the memory as it is now (kept as a
    /// revision ended by `by`), or as the memory again when it was taken out. It keeps the writer it
    /// had and is dated `now`.
    fn restore_memory(&self, from: &MemoryRevision, by: &ChangeBy<'_>, now: i64) -> Result<()>;

    /// The person deletes a memory: it goes with every version it had, leaving only its title for
    /// the next consolidation (so it does not write it back).
    fn delete_memory(&self, id: &str, now: i64) -> Result<()>;

    /// The earlier versions of a memory, oldest first.
    fn memory_revisions(&self, id: &str) -> Result<Vec<MemoryRevision>>;

    /// The first version of each memory of a project that has been changed since: who wrote it first.
    fn first_memory_versions(&self, project: &str) -> Result<HashMap<String, MemoryRevision>>;

    /// The versions run `run` ended, oldest first: what a consolidation changed.
    fn memory_revisions_changed_in(&self, run: &str) -> Result<Vec<MemoryRevision>>;

    /// The versions run `run` wrote that a later change ended, oldest first.
    fn memory_revisions_written_in(&self, run: &str) -> Result<Vec<MemoryRevision>>;

    /// The memories of a project a consolidation took out and nobody brought back, each as its
    /// last version, the most recently taken out first.
    fn taken_out_memories(&self, project: &str) -> Result<Vec<MemoryRevision>>;

    /// How many memories still taken out were merged into each memory of a project.
    fn merged_into(&self, project: &str) -> Result<HashMap<String, usize>>;

    /// The titles of the memories of a project the person deleted since its last consolidation.
    fn user_deleted_memories(&self, project: &str) -> Result<Vec<String>>;

    /// A consolidation that began at `before` was told what the person had deleted by then, and went
    /// well: those titles go.
    fn forget_user_deleted_memories(&self, project: &str, before: i64) -> Result<()>;

    /// Drop the memories taken out before `before` that nobody brought back, with their versions.
    fn purge_taken_out_memories(&self, before: i64) -> Result<usize>;

    /// How often each memory of project `project` was handed to a working session by `janus.recall`, and
    /// when last, from the `memory.recalled` events of the project's runs and Solos (found by the event
    /// type's index, then kept to the project's records).
    fn memory_recalls(&self, project: &str) -> Result<HashMap<String, (usize, i64)>>;

    /// A deleted project takes its memories and their versions with it.
    fn delete_project_memories(&self, project: &str) -> Result<()>;
}

impl MemoryDb for Db {
    fn memories(&self, project: &str) -> Result<Vec<Memory>> {
        self.rows(
            &format!("{SELECT} WHERE m.project = ?1 ORDER BY m.updated_at DESC, m.id"),
            params![project],
            memory_row,
        )
    }

    fn memory(&self, id: &str) -> Result<Option<Memory>> {
        let conn = self.conn();
        Ok(conn.query_row(&format!("{SELECT} WHERE m.id = ?1"), params![id], memory_row).optional()?)
    }

    fn insert_memory(&self, id: &str, project: &str, w: &MemoryWrite<'_>, now: i64) -> Result<()> {
        self.conn().execute(
            "INSERT INTO memories (id, project, kind, title, hook, body, refs, external, record_id, who, author, created_at,
                                   updated_at, basis)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12, ?13)",
            params![
                id,
                project,
                w.kind.as_str(),
                w.title,
                w.hook,
                w.body,
                refs_json(w.refs),
                w.external,
                w.record_id,
                w.who.as_str(),
                w.author,
                now,
                w.basis.as_str()
            ],
        )?;
        Ok(())
    }

    fn update_memory(&self, id: &str, w: &MemoryWrite<'_>, by: &ChangeBy<'_>, now: i64) -> Result<()> {
        after_keeping_version(self, id, by, now, |tx| {
            tx.execute(
            "UPDATE memories SET kind = ?2, title = ?3, hook = ?4, body = ?5, refs = ?6, external = ?7, record_id = ?8,
                    who = ?9, author = ?10, updated_at = ?11, basis = ?12
             WHERE id = ?1",
            params![
                id,
                w.kind.as_str(),
                w.title,
                w.hook,
                w.body,
                refs_json(w.refs),
                w.external,
                w.record_id,
                w.who.as_str(),
                w.author,
                now,
                w.basis.as_str()
            ],
        )?;
            Ok(())
        })
    }

    fn mark_memory_external(&self, id: &str) -> Result<()> {
        self.conn().execute("UPDATE memories SET external = 1 WHERE id = ?1", params![id])?;
        Ok(())
    }

    fn take_out_memory(&self, id: &str, by: &ChangeBy<'_>, now: i64) -> Result<()> {
        after_keeping_version(self, id, by, now, |tx| {
            tx.execute("DELETE FROM memories WHERE id = ?1", params![id])?;
            Ok(())
        })
    }

    fn restore_memory(&self, from: &MemoryRevision, by: &ChangeBy<'_>, now: i64) -> Result<()> {
        let m = &from.memory;
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        keep_version(&tx, &m.id, by, now)?;
        tx.execute(
            "INSERT INTO memories (id, project, kind, title, hook, body, refs, external, record_id, who, author, created_at,
                                   updated_at, basis)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT (id) DO UPDATE SET kind = excluded.kind, title = excluded.title, hook = excluded.hook,
                body = excluded.body, refs = excluded.refs, external = excluded.external, record_id = excluded.record_id,
                who = excluded.who, author = excluded.author, updated_at = excluded.updated_at, basis = excluded.basis",
            params![
                m.id,
                m.project,
                m.kind.as_str(),
                m.title,
                m.hook,
                m.body,
                refs_json(&m.refs),
                m.external,
                m.record_id,
                m.who.as_str(),
                m.author,
                m.created_at,
                now,
                m.basis.as_str()
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn delete_memory(&self, id: &str, now: i64) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM memory_revisions WHERE memory_id = ?1", params![id])?;
        tx.execute(
            "INSERT INTO memory_revisions (memory_id, project, kind, title, hook, body, refs, external, record_id, who, author,
                                           created_at, written_at, change, changed_at, changed_in, reason, into_id)
             SELECT id, project, kind, title, '', '', '[]', 0, NULL, ?4, '', created_at, updated_at, ?2, ?3, NULL, '', NULL
               FROM memories WHERE id = ?1",
            params![id, MemoryChange::UserDeleted.as_str(), now, Actor::User.as_str()],
        )?;
        tx.execute("DELETE FROM memories WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    fn memory_revisions(&self, id: &str) -> Result<Vec<MemoryRevision>> {
        self.rows(&format!("{SELECT_REVISION} WHERE m.memory_id = ?1 ORDER BY m.seq"), params![id], revision_row)
    }

    fn first_memory_versions(&self, project: &str) -> Result<HashMap<String, MemoryRevision>> {
        self.rows(
            &format!(
                "{SELECT_REVISION} WHERE m.project = ?1 AND m.change != ?2
               AND m.seq = (SELECT MIN(seq) FROM memory_revisions WHERE memory_id = m.memory_id)"
            ),
            params![project, MemoryChange::UserDeleted.as_str()],
            |r| revision_row(r).map(|v| (v.memory.id.clone(), v)),
        )
    }

    fn memory_revisions_changed_in(&self, run: &str) -> Result<Vec<MemoryRevision>> {
        self.rows(&format!("{SELECT_REVISION} WHERE m.changed_in = ?1 ORDER BY m.seq"), params![run], revision_row)
    }

    fn memory_revisions_written_in(&self, run: &str) -> Result<Vec<MemoryRevision>> {
        self.rows(&format!("{SELECT_REVISION} WHERE m.record_id = ?1 ORDER BY m.seq"), params![run], revision_row)
    }

    fn taken_out_memories(&self, project: &str) -> Result<Vec<MemoryRevision>> {
        self.rows(
            &format!(
                "{SELECT_REVISION}
             WHERE m.project = ?1 AND m.change IN (?2, ?3)
               AND m.seq = (SELECT MAX(seq) FROM memory_revisions WHERE memory_id = m.memory_id)
               AND m.memory_id NOT IN (SELECT id FROM memories)
             ORDER BY m.changed_at DESC, m.seq DESC"
            ),
            params![project, MemoryChange::Merged.as_str(), MemoryChange::Removed.as_str()],
            revision_row,
        )
    }

    fn merged_into(&self, project: &str) -> Result<HashMap<String, usize>> {
        Ok(self
            .taken_out_memories(project)?
            .into_iter()
            .filter(|r| r.change == MemoryChange::Merged)
            .filter_map(|r| r.into_id)
            .fold(HashMap::new(), |mut acc, into| {
                *acc.entry(into).or_default() += 1;
                acc
            }))
    }

    fn user_deleted_memories(&self, project: &str) -> Result<Vec<String>> {
        self.rows(
            "SELECT title FROM memory_revisions WHERE project = ?1 AND change = ?2 ORDER BY changed_at",
            params![project, MemoryChange::UserDeleted.as_str()],
            |r| r.get(0),
        )
    }

    fn forget_user_deleted_memories(&self, project: &str, before: i64) -> Result<()> {
        self.conn().execute(
            "DELETE FROM memory_revisions WHERE project = ?1 AND change = ?2 AND changed_at <= ?3",
            params![project, MemoryChange::UserDeleted.as_str(), before],
        )?;
        Ok(())
    }

    fn purge_taken_out_memories(&self, before: i64) -> Result<usize> {
        Ok(self.conn().execute(
            "DELETE FROM memory_revisions WHERE memory_id IN (
               SELECT m.memory_id FROM memory_revisions m
                WHERE m.change IN (?2, ?3) AND m.changed_at < ?1
                  AND m.seq = (SELECT MAX(seq) FROM memory_revisions WHERE memory_id = m.memory_id)
                  AND m.memory_id NOT IN (SELECT id FROM memories))",
            params![before, MemoryChange::Merged.as_str(), MemoryChange::Removed.as_str()],
        )?)
    }

    fn memory_recalls(&self, project: &str) -> Result<HashMap<String, (usize, i64)>> {
        self.rows(
            &format!(
                "SELECT j.value, COUNT(*), MAX(e.ts) FROM events e, json_each(e.data, '$.ids') j
                  WHERE e.type = ?1 AND e.record_id IN (
                    SELECT id FROM runs WHERE {PROJECT_OF} = ?2
                    UNION ALL SELECT id FROM solos WHERE {PROJECT_OF} = ?2)
                  GROUP BY j.value"
            ),
            params![EventKind::MemoryRecalled.as_str(), project],
            |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)? as usize, r.get(2)?))),
        )
    }

    fn delete_project_memories(&self, project: &str) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM memories WHERE project = ?1", params![project])?;
        tx.execute("DELETE FROM memory_revisions WHERE project = ?1", params![project])?;
        tx.commit()?;
        Ok(())
    }
}

/// Keep memory `id`'s version as a revision ended by `by`, then `change` it, in one transaction.
fn after_keeping_version(
    db: &Db,
    id: &str,
    by: &ChangeBy<'_>,
    now: i64,
    change: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<()>,
) -> Result<()> {
    let mut conn = db.conn();
    let tx = conn.transaction()?;
    if !keep_version(&tx, id, by, now)? {
        bail!("记忆 {id} 不存在");
    }
    change(&tx)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_kernel::records::RecordsDb;
    use janus_kernel::testkit::TestRecords;

    /// A rewrite keeps the version it replaces as a revision, and taking a memory out keeps its last
    /// version, so either can be brought back; a memory that is not there is neither rewritten nor
    /// taken out, and nothing is recorded for it.
    #[test]
    fn a_memory_keeps_each_version_it_leaves() {
        let home = janus_base::testkit::scratch::dir("db-memory-versions");
        let db = crate::testkit::db(&janus_base::layout::Layout::new(&home));
        let write = |title| MemoryWrite {
            kind: MemoryKind::Fact,
            title,
            hook: "",
            body: "body",
            refs: &[],
            external: false,
            basis: MemoryBasis::Inferred,
            record_id: None,
            who: Actor::Lead,
            author: "Ada",
        };
        let by = |change, reason| ChangeBy { change, changed_in: None, reason, into_id: None };
        db.insert_memory("n1", "w", &write("first"), 1).unwrap();
        db.update_memory("n1", &write("second"), &by(MemoryChange::Rewritten, "newer"), 2).unwrap();
        assert_eq!(db.memory("n1").unwrap().unwrap().title, "second");
        let kept = db.memory_revisions("n1").unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(
            (kept[0].memory.title.as_str(), kept[0].change, kept[0].reason.as_str()),
            ("first", MemoryChange::Rewritten, "newer")
        );

        db.take_out_memory("n1", &by(MemoryChange::Removed, "stale"), 3).unwrap();
        assert!(db.memory("n1").unwrap().is_none());
        let out = db.taken_out_memories("w").unwrap();
        assert_eq!(
            out.iter().map(|r| (r.memory.title.as_str(), r.change)).collect::<Vec<_>>(),
            [("second", MemoryChange::Removed)]
        );

        let missing = db.update_memory("n1", &write("third"), &by(MemoryChange::Rewritten, ""), 4).unwrap_err();
        assert!(missing.to_string().contains("记忆 n1 不存在"), "{missing}");
        assert!(db.take_out_memory("n1", &by(MemoryChange::Removed, ""), 4).is_err());
        assert_eq!(db.memory_revisions("n1").unwrap().len(), 2, "nothing more was kept");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A memory says whose the record it was written in is, so a client opens the right page: a goal
    /// run's or a Solo's; one that is gone, or none, says nothing.
    #[test]
    fn a_memory_says_whose_record_it_was_written_in() {
        use janus_model::record::{RecordKind, SoloKind};
        let home = janus_base::testkit::scratch::dir("db-memory-owner");
        let db = crate::testkit::db(&janus_base::layout::Layout::new(&home));
        db.insert_record("r1", RecordKind::Goal, "g", "/tmp", &serde_json::json!({}), 1).unwrap();
        db.insert_record("c1", RecordKind::Solo(SoloKind::Chat), "c", "/tmp", &serde_json::json!({}), 1).unwrap();
        let owner = |record_id| {
            let write = MemoryWrite {
                kind: MemoryKind::Fact,
                title: "t",
                hook: "",
                body: "",
                refs: &[],
                external: false,
                basis: MemoryBasis::Inferred,
                record_id,
                who: Actor::Lead,
                author: "Ada",
            };
            let id = record_id.unwrap_or("none");
            db.insert_memory(id, "w", &write, 1).unwrap();
            db.memory(id).unwrap().unwrap().record_owner
        };
        assert_eq!(owner(Some("r1")), Some(LogOwner::Run));
        assert_eq!(owner(Some("c1")), Some(LogOwner::Solo));
        assert_eq!((owner(Some("gone")), owner(None)), (None, None));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// How often a memory was found counts the `memory.recalled` events of its own project's runs and
    /// Solos only: another project's events, and other kinds of events, are not read.
    #[test]
    fn recalls_count_the_projects_own_runs() {
        use janus_model::record::log::Event;
        use janus_model::record::{RecordKind, SoloKind};
        let home = janus_base::testkit::scratch::dir("db-memory-recalls");
        let db = crate::testkit::db(&janus_base::layout::Layout::new(&home));
        let in_project = |id: &str| serde_json::json!({ "project": { "id": id, "name": id, "path": "/tmp/x" } });
        db.insert_record("r1", RecordKind::Goal, "g", "/tmp", &in_project("w1"), 1).unwrap();
        db.insert_record("l1", RecordKind::Solo(SoloKind::Loop), "l", "/tmp", &in_project("w1"), 1).unwrap();
        db.insert_record("r2", RecordKind::Goal, "g", "/tmp", &in_project("w2"), 1).unwrap();
        let handed = |record: &str, owner, kind: EventKind, ts, ids: &[&str]| {
            db.insert_event(&Event {
                owner,
                record_id: record.into(),
                seq: 0,
                ts,
                kind: kind.as_str().into(),
                actor: "lead".into(),
                to: None,
                subtask: None,
                attempt: None,
                text: String::new(),
                data: Some(serde_json::json!({ "ids": ids })),
            })
            .unwrap();
        };
        handed("r1", LogOwner::Run, EventKind::MemoryRecalled, 10, &["a", "b"]);
        handed("l1", LogOwner::Solo, EventKind::MemoryRecalled, 20, &["a"]);
        handed("r1", LogOwner::Run, EventKind::MemoryRemembered, 30, &["a"]);
        handed("r2", LogOwner::Run, EventKind::MemoryRecalled, 40, &["a", "c"]);
        let w1 = db.memory_recalls("w1").unwrap();
        assert_eq!((w1.get("a"), w1.get("b"), w1.get("c")), (Some(&(2, 20)), Some(&(1, 10)), None));
        assert_eq!(db.memory_recalls("w2").unwrap().get("a"), Some(&(1, 40)));
        assert!(db.memory_recalls("w3").unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }
}
