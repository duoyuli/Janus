//! What a digital employee is called. A default one goes by the name its file gives it in the
//! language it is read in, until the person gives it a name of their own (`Employee::default_name`):
//! the record keeps the Chinese one, and everything that reads employees for someone reads them
//! here, already called by the right name. Work keeps the name someone had when it began, in the
//! language of that work.

use super::history::Edit;
use super::history::store::EmployeeHistoryDb;
use super::{Employee, EmployeeInput};
use crate::Library;
use anyhow::{Result, anyhow, bail};
use janus_base::lang::Lang;
use janus_model::employee::seeds::EmployeeSeed;
use janus_model::who::One;
use serde_json::json;

impl Library {
    fn default_of(&self, id: &str) -> Option<&'static EmployeeSeed> {
        self.k.assets.employees.iter().find(|d| d.id == id)
    }

    /// `employee` by the name it goes by in `lang`.
    // @project-doc docs/domains/20261031-agents_and_employees.md#employee_names
    pub(crate) fn called(&self, mut employee: Employee, lang: Lang) -> Employee {
        if employee.default_name
            && let Some(default) = self.default_of(&employee.id)
        {
            employee.name = default.name(lang).to_string();
        }
        employee
    }

    /// `employee` as its record keeps it, whatever language it was read in.
    pub(crate) fn as_kept(&self, employee: &Employee) -> Employee {
        self.called(employee.clone(), Lang::Zh)
    }

    /// The name of `employee` in the language that is not `lang`, when it has another one there:
    /// people look for it by that one too.
    pub fn other_name(&self, employee: &Employee, lang: Lang) -> Option<&'static str> {
        let other = match lang {
            Lang::Zh => Lang::En,
            Lang::En => Lang::Zh,
        };
        let default = self.default_of(&employee.id).filter(|_| employee.default_name)?;
        Some(default.name(other)).filter(|name| *name != default.name(lang))
    }

    /// Whether `employee`, called `name` in `lang` from now on, goes by its default's name: as it
    /// does now when the name is the one it has, else when the person gave the default's own back.
    pub(super) fn takes_default_name(&self, was: Option<&Employee>, name: &str, lang: Lang) -> bool {
        let Some(was) = was.filter(|e| e.seed.is_some()) else { return false };
        if self.called(was.clone(), lang).name == name {
            return was.default_name;
        }
        self.default_of(&was.id).is_some_and(|d| d.name(lang) == name)
    }

    /// Every digital employee, archived ones too, as `lang` calls them.
    pub fn everyone(&self, lang: Lang) -> Result<Vec<Employee>> {
        Ok(self.k.db.list::<Employee>()?.into_iter().map(|e| self.called(e, lang)).collect())
    }

    /// The digital employee `id`, as the app calls it now.
    pub fn employee(&self, id: &str) -> Result<Employee> {
        self.employee_in(id, self.k.language())
    }

    /// The digital employee `id`, as `lang` calls it.
    pub fn employee_in(&self, id: &str, lang: Lang) -> Result<Employee> {
        let employee = self.k.db.get::<Employee>(id)?.ok_or_else(|| anyhow!("数字员工 {id} 不存在"))?;
        Ok(self.called(employee, lang))
    }

    /// What the digital employee `id` was called in its version `version`, in each language; as it is
    /// now when that is not known.
    pub fn names_at(&self, id: &str, version: Option<i64>) -> Result<Vec<String>> {
        let then = version.map(|v| self.k.db.employee_at(id, v)).transpose()?.flatten();
        let Some(then) = then.map_or_else(|| self.k.db.get::<Employee>(id), |e| Ok(Some(e)))? else {
            return Ok(vec![]);
        };
        Ok([Lang::Zh, Lang::En].map(|l| self.called(Employee { id: id.into(), ..then.clone() }, l).name).to_vec())
    }

    /// The digital employee `named`: by its id, or by either name when it is the only one with it.
    pub fn employee_named(&self, named: &str) -> Result<Employee> {
        let lang = self.k.language();
        let mut found: Vec<Employee> = self.everyone(lang)?;
        if let Some(i) = found.iter().position(|e| e.id == named) {
            return Ok(found.swap_remove(i));
        }
        found.retain(|e| e.name == named || self.other_name(e, lang) == Some(named));
        match found.len() {
            1 => Ok(found.remove(0)),
            0 => bail!("没有数字员工「{named}」"),
            n => {
                let ids: Vec<&str> = found.iter().map(|e| e.id.as_str()).collect();
                bail!("有 {n} 个数字员工叫「{named}」：写 id（{}）", ids.join("、"))
            }
        }
    }

    /// The person `one` is, for work to be given to, as the app calls them now (`person_in`).
    pub fn person(&self, one: &One) -> Result<Employee> {
        self.person_in(one, self.k.language())
    }

    /// The person `one` is, for work in `lang` to be given to: the digital employee, unless it is
    /// archived, or the Agent itself as an employee named after it with no id, instructions, model or
    /// controls of its own, so it runs on the Agent's defaults.
    // @project-doc docs/domains/20261120-chats.md#chat_model
    pub fn person_in(&self, one: &One, lang: Lang) -> Result<Employee> {
        match one {
            One::Employee(id) => {
                let employee = self.employee_in(id, lang)?;
                if employee.archived() {
                    bail!("数字员工「{}」已归档，先恢复再用", employee.name);
                }
                Ok(employee)
            }
            One::Agent(id) => {
                let agent = self.agents.agent(id)?;
                Ok(Employee { name: agent.name, agent: agent.id, session: json!({}), ..Employee::default() })
            }
        }
    }

    /// Save the digital employee `input` as the person saves it in the editor, open in `lang`.
    pub fn save_employee_in(&self, input: &EmployeeInput, lang: Lang) -> Result<Employee> {
        self.save_employee_as(input, &Edit::user(), lang)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::employee::Editor;
    use crate::testkit::library;
    use janus_base::testkit::input;
    use std::path::PathBuf;
    use std::sync::Arc;

    const ID: &str = "zhang-yiming";

    fn seeded(name: &str) -> (Arc<Library>, PathBuf) {
        let dir = janus_base::testkit::scratch::dir(&format!("names-{name}"));
        let app = library(&dir);
        app.sync_seeds().unwrap();
        (app, dir)
    }

    fn speak(app: &Library, lang: &str) {
        app.k.save_language(&json!({ "language": lang })).unwrap();
    }

    fn both(app: &Library, id: &str) -> [String; 2] {
        [Lang::Zh, Lang::En].map(|l| app.employee_in(id, l).unwrap().name)
    }

    /// What the editor open in `lang` sends back of `id`, with `change` typed in.
    fn edited(app: &Library, id: &str, lang: Lang, change: serde_json::Value) -> Employee {
        let seen = app.employees(lang).unwrap().into_iter().find(|e| e.employee.id == id).unwrap();
        let mut draft = json!(seen);
        for (k, v) in change.as_object().unwrap() {
            draft[k] = v.clone();
        }
        app.save_employee_in(&input(draft), lang).unwrap()
    }

    /// Every default has a name in each language, and the app's language says which it goes by
    /// wherever it is named.
    #[test]
    fn a_default_is_called_by_its_name_in_the_language_read_in() {
        let (app, dir) = seeded("read");
        for (id, zh, en) in [
            (ID, "张一鸣", "Yiming"),
            ("li-yanhong", "李彦宏", "Robin"),
            ("ma-huateng", "马化腾", "Pony"),
            ("qiu-bojun", "求伯君", "Bojun"),
            ("lei-jun", "雷军", "Junzi"),
            ("friend", "老友", "Old Friend"),
            ("recruiter", "招聘顾问", "Recruiter"),
        ] {
            assert_eq!(both(&app, id), [zh, en]);
            let one = One::Employee(id.into());
            speak(&app, "en");
            assert_eq!((app.employee(id).unwrap().name.as_str(), app.person(&one).unwrap().name.as_str()), (en, en));
            assert_eq!(app.who_name(&one.clone().into(), Lang::Zh).unwrap(), zh);
            speak(&app, "zh");
            assert_eq!((app.employee(id).unwrap().name.as_str(), app.face(&one, Lang::En).name.as_str()), (zh, en));
        }
        let shown = json!(app.employees(Lang::En).unwrap().into_iter().find(|e| e.employee.id == ID).unwrap());
        assert_eq!((&shown["name"], &shown["otherName"]), (&json!("Yiming"), &json!("张一鸣")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Saving anything else, in either language, names nobody; only another name does, also when it
    /// is the one the other language has. The default's own name back is no name of the person's.
    #[test]
    fn only_another_name_is_the_persons() {
        let (app, dir) = seeded("save");
        speak(&app, "en");
        assert_eq!(edited(&app, ID, Lang::En, json!({ "duty": "Leads" })).name, "Yiming");
        assert_eq!(both(&app, ID), ["张一鸣", "Yiming"], "the duty alone changed");
        app.bind_employee(ID, &serde_json::from_value(json!({ "agent": "codex-1" })).unwrap()).unwrap_err();
        app.rename_employee_group("产品研发", "Product").unwrap();
        app.archive_employee(ID).unwrap();
        app.unarchive_employee(ID).unwrap();
        assert_eq!(both(&app, ID), ["张一鸣", "Yiming"], "nor what else changes it");
        assert_eq!(app.k.db.employee_revisions(ID).unwrap().len(), 3, "no version for the language");

        edited(&app, ID, Lang::En, json!({ "name": "张一鸣" }));
        assert_eq!(both(&app, ID), ["张一鸣", "张一鸣"], "typed in English, it is theirs");
        edited(&app, ID, Lang::En, json!({ "name": "Yiming" }));
        assert_eq!(both(&app, ID), ["张一鸣", "Yiming"], "the default's own again");
        edited(&app, ID, Lang::Zh, json!({ "name": "老张" }));
        edited(&app, ID, Lang::En, json!({ "duty": "Leads on" }));
        assert_eq!(both(&app, ID), ["老张", "老张"], "their name is the same in both");
        assert!(app.employees(Lang::En).unwrap().iter().all(|e| e.employee.id != ID || e.other_name.is_none()));

        // One of the person's own called like a default is nobody's default.
        app.save_employee(&input(json!({ "id": "mine", "name": "Robin" }))).unwrap();
        assert_eq!(both(&app, "mine"), ["Robin", "Robin"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The history says a version's name as it was called then, and one put back is called so.
    #[test]
    fn a_version_put_back_is_called_as_it_was() {
        let (app, dir) = seeded("history");
        edited(&app, ID, Lang::Zh, json!({ "name": "老张" }));
        let named = app.employee_revision(ID, 2, Lang::En).unwrap().unwrap();
        assert_eq!((&named["fields"][0]["before"], &named["fields"][0]["after"]), (&json!("Yiming"), &json!("老张")));
        speak(&app, "en");
        assert_eq!(app.restore_employee(ID, 1).unwrap().unwrap().name, "Yiming");
        assert_eq!(both(&app, ID), ["张一鸣", "Yiming"]);
        app.restore_employee(ID, 2).unwrap();
        assert_eq!(both(&app, ID), ["老张", "老张"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Either name finds a default, in either language; a name two have finds nobody, their ids do.
    #[test]
    fn either_name_finds_a_default() {
        let (app, dir) = seeded("find");
        for lang in ["zh", "en"] {
            speak(&app, lang);
            for named in [ID, "张一鸣", "Yiming"] {
                assert_eq!(app.employee_named(named).unwrap().id, ID, "{named} in {lang}");
            }
        }
        assert!(app.employee_named("Nobody").unwrap_err().to_string().contains("没有数字员工「Nobody」"));
        app.save_employee(&input(json!({ "id": "mine", "name": "Yiming" }))).unwrap();
        let two = app.employee_named("Yiming").unwrap_err().to_string();
        assert!(two.contains("mine") && two.contains(ID), "{two}");
        app.save_employee_as(&input(json!({ "id": ID, "name": "老张" })), &Edit::by(Editor::User), Lang::Zh).unwrap();
        assert!(app.employee_named("张一鸣").is_err(), "renamed, it is found by the new name alone");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
