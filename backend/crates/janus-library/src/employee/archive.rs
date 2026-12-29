//! Archiving a digital employee and bringing it back. An archived one is chosen for nothing new
//! (`Library::person` refuses it) and leaves the lists people are picked from; its record, its
//! versions and what it did stay, and what it already works on goes on: a run has its members as
//! they were when it started.

use crate::Library;
use crate::clone::going_in;
use crate::employee::Employee;
use crate::preset::used_in;
use crate::project::Project;
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::util::now_ms;
use janus_model::who::One;
use janus_store::{ConfigKind, Db};
use rusqlite::Transaction;

impl Employee {
    pub fn archived(&self) -> bool {
        self.archived_at.is_some()
    }
}

impl Library {
    /// The digital employees people are picked from: those not archived, as
    /// `lang` calls them.
    pub fn employees_at_work(&self, lang: Lang) -> Result<Vec<Employee>> {
        Ok(self.everyone(lang)?.into_iter().filter(|e| !e.archived()).collect())
    }

    /// Archive digital employee `id`, unless it always stays (`fixed`), or a preset or a project
    /// still has it: the person puts someone else there first. One archived already stays as it is.
    pub fn archive_employee(&self, id: &str) -> Result<Employee> {
        self.set_archived(id, |tx, lang, now| self.archive_within(tx, id, lang, now))
    }

    /// Bring digital employee `id` back as it was when it was archived.
    pub fn unarchive_employee(&self, id: &str) -> Result<Employee> {
        self.set_archived(id, |tx, lang, now| {
            let employee = Employee { archived_at: None, ..self.employee_within(tx, id, lang)? };
            self.put_within(tx, &employee, now)?;
            Ok(employee)
        })
    }

    fn set_archived(
        &self,
        id: &str,
        change: impl FnOnce(&Transaction<'_>, Lang, i64) -> Result<Employee>,
    ) -> Result<Employee> {
        self.employee(id)?;
        let lang = self.k.language();
        let employee = {
            let _one_at_a_time = self.placing();
            let mut conn = self.k.db.conn();
            let tx = conn.transaction()?;
            let employee = change(&tx, lang, now_ms())?;
            tx.commit()?;
            employee
        };
        let _ = self.k.changes.send(janus_kernel::Change::Employees);
        Ok(employee)
    }

    /// Archive digital employee `id` in `tx` (`archive_employee`), checked against the presets,
    /// projects, those being cloned with them, and Loops as `tx` has them.
    pub(crate) fn archive_within(&self, tx: &Transaction<'_>, id: &str, lang: Lang, now: i64) -> Result<Employee> {
        let mut employee = self.employee_within(tx, id, lang)?;
        if let Some(why) = employee.stays(lang).filter(|_| !employee.archived()) {
            bail!(why);
        }
        let one = One::Employee(id.to_string());
        let mut projects = Db::list_in::<Project>(tx)?;
        projects.extend(going_in(tx)?.into_iter().map(|c| c.project));
        if let Some(why) = used_in(&one, &Db::list_in(tx)?, &projects, &Db::list_in(tx)?) {
            bail!("「{}」不能归档：{why}", employee.name);
        }
        if !employee.archived() {
            employee.archived_at = Some(now);
            self.put_within(tx, &employee, now)?;
        }
        Ok(employee)
    }

    /// `everyone` as `tx` has them.
    pub(crate) fn everyone_within(&self, tx: &Transaction<'_>, lang: Lang) -> Result<Vec<Employee>> {
        Ok(Db::list_in::<Employee>(tx)?.into_iter().map(|e| self.called(e, lang)).collect())
    }

    /// `employee_in` as `tx` has it.
    pub(crate) fn employee_within(&self, tx: &Transaction<'_>, id: &str, lang: Lang) -> Result<Employee> {
        let everyone = self.everyone_within(tx, lang)?;
        everyone.into_iter().find(|e| e.id == id).with_context(|| format!("数字员工 {id} 不存在"))
    }

    /// Write `employee`'s record in `tx`, with no version of its own.
    pub(crate) fn put_within(&self, tx: &Transaction<'_>, employee: &Employee, now: i64) -> Result<()> {
        let kept = serde_json::to_value(self.as_kept(employee))?;
        self.k.db.put_config_in(tx, ConfigKind::Employee, &employee.id, &kept, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::employee::history::store::EmployeeHistoryDb;
    use crate::testkit::{library, people};
    use janus_base::paths::Written;
    use janus_base::testkit::input;
    use janus_model::who::Who;
    use serde_json::json;

    /// An archived employee is given nothing new, alone or in a team, and keeps its name and its
    /// history; editing it does not bring it back, restoring it does.
    #[test]
    fn an_archived_employee_is_given_nothing_until_restored() {
        let app = library(&janus_base::testkit::scratch::dir("archive"));
        people(&app, &[("pm", true), ("dev", false)]);
        let dev = One::Employee("dev".into());
        let versions = app.k.db.employee_revisions("dev").unwrap().len();
        assert!(app.archive_employee("dev").unwrap().archived());
        let since = app.employee("dev").unwrap().archived_at;
        assert_eq!(app.archive_employee("dev").unwrap().archived_at, since, "archived once");
        let refused = |r: Result<()>| {
            let err = r.unwrap_err().to_string();
            assert!(err.contains("已归档，先恢复再用"), "{err}");
        };
        refused(app.person(&dev).map(drop));
        refused(app.checked_who(&Who::Employee("dev".into())).map(drop));
        let team = json!({ "name": "队", "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }, { "employee": "dev" }] });
        refused(app.save_preset(&input(team.clone())).map(drop));
        assert_eq!(app.who_name(&Who::Employee("dev".into()), Lang::Zh).unwrap(), "dev");
        app.save_employee(&input(json!({ "id": "dev", "name": "dev", "agent": "codex-1" }))).unwrap();
        assert_eq!(app.employee("dev").unwrap().archived_at, since, "an edit does not restore it");
        assert_eq!(app.k.db.employee_revisions("dev").unwrap().len(), versions, "no version of its own");
        assert!(!app.unarchive_employee("dev").unwrap().archived());
        assert!(app.save_preset(&input(team)).is_ok());
        assert!(app.archive_employee("nobody").is_err());
    }

    /// A picture takes a while to make: whoever is archived meanwhile stays archived, and a save of
    /// an employee as they were before is refused.
    #[test]
    fn a_save_under_way_does_not_bring_back_who_was_archived() {
        use crate::employee::employee_files::Saving;
        use crate::employee::history::Edit;
        use base64::Engine;
        let app = library(&janus_base::testkit::scratch::dir("archive-race"));
        people(&app, &[("dev", false)]);
        let before = app.employee("dev").unwrap();
        // Holding the write stands for the archive that comes first; the picture waits behind it.
        let archiving = app.placing();
        let png = base64::engine::general_purpose::STANDARD.encode(app.faces()[0].png);
        std::thread::scope(|s| {
            let picture = s.spawn(|| app.set_employee_avatar("dev", &png).unwrap());
            std::thread::sleep(std::time::Duration::from_millis(200));
            let mut conn = app.k.db.conn();
            let tx = conn.transaction().unwrap();
            app.archive_within(&tx, "dev", Lang::Zh, 1).unwrap();
            tx.commit().unwrap();
            drop(conn);
            drop(archiving);
            assert!(picture.join().unwrap().archived());
        });
        assert!(app.employee("dev").unwrap().archived());
        let stale = Saving { employee: before.clone(), before: Some(before), edit: Edit::user() };
        assert!(app.put_employees(&[stale]).err().unwrap().to_string().contains("刚被改过"));
    }

    /// Someone a preset or a project still has is not archived; the refusal names it.
    #[test]
    fn an_employee_in_use_is_not_archived() {
        let dir = janus_base::testkit::scratch::dir("archive-used");
        let app = library(&dir);
        people(&app, &[("pm", true), ("dev", false), ("qa", false)]);
        let team = json!({ "name": "队", "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }, { "employee": "dev" }] });
        app.save_preset(&input(team)).unwrap();
        app.save_project(&input(json!({ "name": "官网", "path": dir.written(), "who": { "agent": "codex-1" }, "keeper": { "employee": "qa" } })))
            .unwrap();
        for (id, place) in [("dev", "团队预设「队」"), ("qa", "项目「官网」")] {
            let err = app.archive_employee(id).unwrap_err().to_string();
            assert!(err.contains(place), "{err}");
            assert!(!app.employee(id).unwrap().archived());
        }
    }
}
