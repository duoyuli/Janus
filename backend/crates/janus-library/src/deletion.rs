//! Projects being deleted. The project itself goes first, in one write that leaves a mark
//! (`ProjectDeletion`) in its place: from then on no list has it and nothing starts in it. What was
//! done in it goes after that, part by part (`janus_holding::projects`), and the mark goes last,
//! so a deletion that failed or that Janus stopped in is finished later.
//!
//! Changes on no branch are kept as patches on the way. Where they are is said until the person has
//! seen it (`KeptPatches`), so however the deletion ends, and whoever is there to hear it: the
//! mark names what is to be deleted before any of it goes, and what of it left a patch is looked
//! up on the disk.

use crate::Library;
use crate::project::Project;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_kernel::told::Happened;
use janus_store::{ConfigKind, Db, Setting};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A project being deleted, as stored (`configs` kind `project_deletion`).
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDeletion {
    /// The project's id, which its records keep.
    pub id: String,
    pub name: String,
    pub started_at: i64,
    /// The records deleted with it, but for those in `said`.
    pub records: Vec<String>,
    /// Those that left a patch the person was told of (`KeptPatches`): not told of again when they
    /// are only deleted on a later try.
    pub said: Vec<String>,
}

impl Setting for ProjectDeletion {
    const KIND: ConfigKind = ConfigKind::ProjectDeletion;
    fn id(&self) -> &str {
        &self.id
    }
}

/// What the deletion of a project kept, until the person has seen where it is (`configs` kind
/// `kept_patches`).
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct KeptPatches {
    /// The deleted project's id and name.
    pub id: String,
    pub name: String,
    /// The records whose changes were kept, by id: the files are named for them.
    pub records: Vec<String>,
    /// When the last of them was.
    pub kept_at: i64,
}

impl Setting for KeptPatches {
    const KIND: ConfigKind = ConfigKind::KeptPatches;
    fn id(&self) -> &str {
        &self.id
    }
}

/// `KeptPatches` as the app shows it.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct KeptRow {
    pub id: String,
    pub line: String,
    /// Where each is, and what to show in Finder: the one there is, else their folder.
    pub files: Vec<String>,
    pub show: String,
    pub kept_at: i64,
}

/// What the person is told of `n` patches in `folder`.
pub fn kept_line(n: usize, folder: &std::path::Path, l: Lang) -> String {
    let folder = folder.display();
    match (l, n) {
        (Lang::Zh, _) => format!("还没合并回分支的改动存成了 {n} 个补丁，在 {folder}"),
        (Lang::En, 1) => format!("Changes not merged back to the branch were saved as a patch in {folder}"),
        (Lang::En, _) => format!("Changes not merged back to the branch were saved as {n} patches in {folder}"),
    }
}

impl Library {
    /// The projects being deleted.
    pub fn deletions(&self) -> Result<Vec<ProjectDeletion>> {
        self.k.db.list::<ProjectDeletion>()
    }

    /// Put a mark in the place of project `id`: it is gone for everyone, and what was done in it is
    /// to follow. The mark that is there when it is being deleted already; `None` for no such project.
    pub fn begin_deletion(&self, id: &str) -> Result<Option<ProjectDeletion>> {
        let mark = {
            // A save under way does not write it back.
            let _one_at_a_time = self.placing();
            let mut conn = self.k.db.conn();
            let tx = conn.transaction()?;
            let going = Db::list_in::<ProjectDeletion>(&tx)?.into_iter().find(|d| d.id == id);
            if going.is_some() {
                return Ok(going);
            }
            let project = Db::list_in::<Project>(&tx)?.into_iter().find(|p| p.id == id);
            let Some(Project { id, name, .. }) = project else { return Ok(None) };
            let mark = ProjectDeletion { id, name, started_at: now_ms(), records: vec![], said: vec![] };
            self.k.db.put_in(&tx, &mark, mark.started_at)?;
            Db::delete_config_in(&tx, ConfigKind::Project, &mark.id)?;
            tx.commit()?;
            mark
        };
        self.projects_changed();
        self.k.tell(Happened::ProjectGone(&mark.id));
        Ok(Some(mark))
    }

    /// Mark what is left of projects removed long ago, `(id, name)` each, as to be deleted.
    pub fn begin_deletion_of_leftovers(&self, of: Vec<(String, String)>) -> Result<Vec<ProjectDeletion>> {
        let marks: Vec<ProjectDeletion> = of
            .into_iter()
            .map(|(id, name)| ProjectDeletion { id, name, started_at: now_ms(), records: vec![], said: vec![] })
            .collect();
        {
            let mut conn = self.k.db.conn();
            let tx = conn.transaction()?;
            for mark in &marks {
                self.k.db.put_in(&tx, mark, mark.started_at)?;
            }
            tx.commit()?;
        }
        self.projects_changed();
        Ok(marks)
    }

    /// Note on the mark of project `id` that `records` are about to be deleted with it.
    pub fn deleting(&self, id: &str, records: Vec<String>) -> Result<()> {
        let mut conn = self.k.db.conn();
        let tx = conn.transaction()?;
        let Some(mut mark) = mark_in(&tx, id)? else { return Ok(()) };
        for record in records {
            if !mark.records.contains(&record) && !mark.said.contains(&record) {
                mark.records.push(record);
            }
        }
        self.k.db.put_in(&tx, &mark, now_ms())?;
        Ok(tx.commit()?)
    }

    /// Say where the changes that deleting project `id` kept so far are, until the person has seen
    /// it (`seen_kept`). Those kept since this was last asked.
    pub fn say_kept(&self, id: &str) -> Result<Vec<PathBuf>> {
        let found = {
            let mut conn = self.k.db.conn();
            let tx = conn.transaction()?;
            let Some(mut mark) = mark_in(&tx, id)? else { return Ok(vec![]) };
            let (kept, rest): (Vec<_>, Vec<_>) =
                std::mem::take(&mut mark.records).into_iter().partition(|r| self.patch_of(r).is_some());
            if kept.is_empty() {
                return Ok(vec![]);
            }
            let found: Vec<PathBuf> = kept.iter().filter_map(|r| self.patch_of(r)).collect();
            let before = Db::list_in::<KeptPatches>(&tx)?.into_iter().find(|k| k.id == id);
            let mut records = before.map(|k| k.records).unwrap_or_default();
            mark.said.extend(kept.iter().cloned());
            records.extend(kept);
            let now = now_ms();
            let said = KeptPatches { id: mark.id.clone(), name: mark.name.clone(), records, kept_at: now };
            self.k.db.put_in(&tx, &said, now)?;
            mark.records = rest;
            self.k.db.put_in(&tx, &mark, now)?;
            tx.commit()?;
            found
        };
        self.projects_changed();
        Ok(found)
    }

    /// Where the changes of deleted record `id` were kept, if any were: its patch, or its whole
    /// copy when the repository was gone (`worktrees::remove`).
    fn patch_of(&self, id: &str) -> Option<PathBuf> {
        let kept = self.k.cfg.layout.deleted_runs();
        [kept.join(format!("{id}.patch")), kept.join(id)].into_iter().find(|p| p.exists())
    }

    /// The changes kept that the person has not seen yet, the last first, written in `l`. Files
    /// moved away since are left out.
    pub fn kept_rows(&self, l: Lang) -> Result<Vec<KeptRow>> {
        let mut kept = self.k.db.list::<KeptPatches>()?;
        kept.sort_by_key(|k| std::cmp::Reverse(k.kept_at));
        let folder = self.k.cfg.layout.deleted_runs();
        Ok(kept
            .into_iter()
            .filter_map(|k| {
                let files: Vec<PathBuf> = k.records.iter().filter_map(|r| self.patch_of(r)).collect();
                let show = if files.len() == 1 { files.first()? } else { &folder }.display().to_string();
                let what = kept_line(files.len(), &folder, l);
                (!files.is_empty()).then(|| KeptRow {
                    id: k.id,
                    line: tr!(l, "删除项目「{}」时，{what}", "Deleting project “{}”: {what}", k.name),
                    files: files.iter().map(|f| f.display().to_string()).collect(),
                    show,
                    kept_at: k.kept_at,
                })
            })
            .collect())
    }

    /// The person has seen where the changes deleting project `id` kept until `until` are. What was
    /// kept since is still said.
    pub fn seen_kept(&self, id: &str, until: i64) -> Result<()> {
        {
            let mut conn = self.k.db.conn();
            let tx = conn.transaction()?;
            if Db::list_in::<KeptPatches>(&tx)?.iter().any(|k| k.id == id && k.kept_at <= until) {
                Db::delete_config_in(&tx, ConfigKind::KeptPatches, id)?;
            }
            tx.commit()?;
        }
        self.projects_changed();
        Ok(())
    }

    /// Nothing is left of project `id`: its mark goes.
    pub fn end_deletion(&self, id: &str) -> Result<()> {
        self.k.db.delete_config(ConfigKind::ProjectDeletion, id)?;
        self.projects_changed();
        Ok(())
    }
}

fn mark_in(conn: &Connection, id: &str) -> Result<Option<ProjectDeletion>> {
    Ok(Db::list_in::<ProjectDeletion>(conn)?.into_iter().find(|d| d.id == id))
}

#[cfg(test)]
mod tests {
    use crate::testkit::library;
    use serde_json::json;

    /// A project being deleted is no project any more, and its mark names it until the deletion is
    /// done; asked again meanwhile, it is the same deletion. No project, no deletion.
    #[test]
    fn a_mark_takes_the_projects_place() {
        let dir = janus_base::testkit::scratch::dir("project-deletion");
        let app = library(&dir);
        crate::testkit::people(&app, &[]);
        let input = json!({ "name": "官网", "path": dir.to_string_lossy(), "who": { "agent": "codex-1" } });
        let project = app.save_project(&janus_base::testkit::input(input)).unwrap();
        let mark = app.begin_deletion(&project.id).unwrap().unwrap();
        assert_eq!((mark.id.as_str(), mark.name.as_str()), (project.id.as_str(), "官网"));
        assert!(app.projects().unwrap().is_empty());
        let again = app.begin_deletion(&project.id).unwrap().unwrap();
        assert_eq!((again.started_at, app.deletions().unwrap().len()), (mark.started_at, 1));
        assert!(app.begin_deletion("nowhere").unwrap().is_none());
        app.end_deletion(&project.id).unwrap();
        assert!(app.deletions().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
