//! Projects being deleted. The project itself goes first, in one write that leaves a mark
//! (`ProjectDeletion`) in its place: from then on no list has it and nothing starts in it. What was
//! done in it goes after that, part by part (`janus_holding::projects`), and the mark goes last,
//! so a deletion that failed or that Janus stopped in is finished later.

use crate::Library;
use crate::project::Project;
use anyhow::Result;
use janus_base::util::now_ms;
use janus_kernel::told::Happened;
use janus_store::{ConfigKind, Db, Setting};
use serde::{Deserialize, Serialize};

/// A project being deleted, as stored (`configs` kind `project_deletion`).
// @project-doc docs/domains/20261031-agents_and_employees.md#project_delete
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDeletion {
    /// The project's id, which its records keep.
    pub id: String,
    pub name: String,
    pub started_at: i64,
}

impl Setting for ProjectDeletion {
    const KIND: ConfigKind = ConfigKind::ProjectDeletion;
    fn id(&self) -> &str {
        &self.id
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
            let mark = ProjectDeletion { id, name, started_at: now_ms() };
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
        let marks: Vec<ProjectDeletion> =
            of.into_iter().map(|(id, name)| ProjectDeletion { id, name, started_at: now_ms() }).collect();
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

    /// Nothing is left of project `id`: its mark goes.
    pub fn end_deletion(&self, id: &str) -> Result<()> {
        self.k.db.delete_config(ConfigKind::ProjectDeletion, id)?;
        self.projects_changed();
        Ok(())
    }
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
