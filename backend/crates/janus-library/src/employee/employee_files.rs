//! Digital employees to and from files (`file.rs` is the format): exporting one, making new ones
//! from files or from a chat's proposal (`new_employees`, `put_employees`), and the groups they are listed under.

use crate::Library;
use crate::employee::fixed::{group_in, is_fixed_group};
use crate::employee::history::store::EmployeeHistoryDb;
use crate::employee::history::{Edit, Editor};
use crate::employee::{Employee, EmployeeInput};
use anyhow::Result;
use anyhow::bail;
use janus_base::lang::Lang;
use janus_base::util::new_id;
use janus_base::util::now_ms;
use janus_model::employee::file::{EmployeeFile, group_name};
use janus_model::record::Actor;
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

impl Employee {
    /// Its file; `EmployeeFile::parse` reads it back the same.
    pub fn file(&self) -> EmployeeFile {
        EmployeeFile {
            name: self.name.clone(),
            duty: self.duty.clone(),
            group: self.group.clone(),
            lead: self.lead,
            prompt: self.prompt.clone(),
        }
    }
}

impl Library {
    /// The new digital employees `employees` on `agent` (empty: none yet), checked, nothing written
    /// yet (`put_employees`). Its id is made from its name; an id already
    /// taken, by a saved one or one before it here, gets `-2`, `-3`, …: making never replaces
    /// anyone.
    pub fn new_employees(
        &self,
        employees: impl IntoIterator<Item = EmployeeFile>,
        agent: &str,
    ) -> Result<Vec<Employee>> {
        if !agent.is_empty() {
            self.agents.agent(agent)?;
        }
        let mut made: Vec<Employee> = vec![];
        for employee in employees {
            let base = janus_base::text::slug(&employee.name, 36).unwrap_or_else(|| new_id("r"));
            let input = EmployeeInput {
                id: self.free_employee_id(&base, &made)?,
                agent: agent.into(),
                ..EmployeeInput::from(&employee)
            };
            made.push(self.employee_of(&input, self.k.language())?);
        }
        Ok(made)
    }

    /// Digital employee `employee` with what `file` says of it (name, duty, group, whether
    /// it may lead, instructions), checked, nothing written yet; its agent, model and options
    /// stay as they are. Both call it as `lang` does.
    pub fn changed_employee(&self, employee: &Employee, file: EmployeeFile, lang: Lang) -> Result<Employee> {
        let kept = EmployeeInput::from(employee);
        let file = EmployeeInput::from(&file);
        self.employee_of(
            &EmployeeInput {
                name: file.name,
                duty: file.duty,
                group: file.group,
                lead: file.lead,
                prompt: file.prompt,
                ..kept
            },
            lang,
        )
    }

    /// Save digital employees `saving`, new ones and changes, together: a write that fails takes
    /// back the ones before it, so it is all or none. One changed since `saving` was made of it is
    /// not written over. What each save did comes back, for `take_back_employees`.
    pub fn put_employees(&self, saving: &[Saving]) -> Result<Vec<Saved>> {
        let _one_at_a_time = self.placing();
        for s in saving {
            let now = self.k.db.get::<Employee>(&s.employee.id)?;
            if now.as_ref().map(|e| self.as_kept(e)) != s.before.as_ref().map(|e| self.as_kept(e)) {
                bail!("「{}」刚被改过，请重新确认一次", now.as_ref().unwrap_or(&s.employee).name);
            }
        }
        let mut saved = vec![];
        for s in saving {
            match self.put_employee(&s.employee, &s.edit) {
                Ok(version) => saved.push(Saved { id: s.employee.id.clone(), before: s.before.clone(), version }),
                Err(err) => {
                    self.take_back(&saved);
                    return Err(err);
                }
            }
        }
        Ok(saved)
    }

    /// Undo `put_employees`: the new ones go, the changed ones are as they were, without the
    /// versions their change made. What fails here is logged.
    pub fn take_back_employees(&self, saved: &[Saved]) {
        let _one_at_a_time = self.placing();
        self.take_back(saved);
    }

    fn take_back(&self, saved: &[Saved]) {
        for s in saved {
            let taken = match &s.before {
                None => self.remove_employee(&s.id),
                Some(before) => self.k.db.take_back_employee(&self.as_kept(before), s.version, now_ms()),
            };
            janus_base::config::logged(taken, &format!("taking back the save of digital employee {}", s.id));
        }
        let _ = self.k.changes.send(janus_kernel::Change::Employees);
    }

    /// `base`, or `base-2`, `base-3`, … when a saved digital employee or one of `also` has it, or
    /// it is a word the log uses for someone else (`Actor::RESERVED`), or the one that stands where
    /// an id would in the routes of the suggestions (`/api/employees/tidy/{n}`).
    fn free_employee_id(&self, base: &str, also: &[Employee]) -> Result<String> {
        for n in 1.. {
            let id = if n == 1 { base.to_string() } else { format!("{base}-{n}") };
            if !Actor::RESERVED.contains(&id.as_str())
                && id != "tidy"
                && !also.iter().any(|employee| employee.id == id)
                && self.k.db.get::<Employee>(&id)?.is_none()
            {
                return Ok(id);
            }
        }
        unreachable!()
    }

    /// The file for digital employee `id` (`<id>.md`), as export writes it.
    pub fn employee_file(&self, id: &str) -> Result<String> {
        Ok(self.employee(id)?.file().render())
    }

    /// Give every digital employee of group `from` the name `to`. The group of those that always stay
    /// keeps its name. Returns how many moved.
    pub fn rename_employee_group(&self, from: &str, to: &str) -> Result<usize> {
        let to = group_name(to)?;
        if from.is_empty() || to.is_empty() {
            bail!("分组需要一个名字");
        }
        if is_fixed_group(from) {
            bail!("「{from}」是 Janus 自带的分组，固定在最前面，不能改名");
        }
        let mut moved = 0;
        let _one_at_a_time = self.placing();
        for mut employee in self.everyone(Lang::Zh)?.into_iter().filter(|employee| employee.group == from) {
            employee.group = to.clone();
            self.put_employee(&employee, &Edit::user())?;
            moved += 1;
        }
        Ok(moved)
    }

    /// Put every digital employee of `group` (empty: those in no group) that is not archived on the
    /// agent `agent`, as if each were saved with it: one already on it keeps its model and
    /// options, the others take the agent's defaults.
    pub fn bind_employee_group(&self, group: &str, agent: &str) -> Result<Vec<Employee>> {
        self.agents.agent(agent)?;
        let mut out = vec![];
        let _one_at_a_time = self.placing();
        let lang = self.k.language();
        let listed = self.employees_at_work(lang)?.into_iter().filter(|e| e.group == group_in(group, lang));
        for employee in listed {
            out.push(self.write_employee(&on_agent(&employee, agent), &Edit::user(), lang)?);
        }
        Ok(out)
    }

    /// Bind digital employee `id` as `janus employee bind` asks (`Binding`): its agent, model,
    /// effort, session controls and whether it may lead, changed here, in one step, from what is
    /// saved now; what is not given stays.
    pub fn bind_employee(&self, id: &str, b: &Binding) -> Result<Employee> {
        let _one_at_a_time = self.placing();
        let lang = self.k.language();
        let employee = self.employee_in(id, lang)?;
        let mut input = match b.agent.as_deref() {
            Some(agent) => {
                self.agents.agent(agent)?;
                on_agent(&employee, agent)
            }
            None => EmployeeInput::from(&employee),
        };
        if input.agent.is_empty() {
            bail!("数字员工「{id}」还没有 Agent：先指定一个");
        }
        if let Some(model) = &b.model {
            input.model = model.clone();
        }
        if let Some(effort) = &b.effort {
            input.effort = effort.clone();
        }
        if !input.session.is_object() {
            input.session = json!({});
        }
        if let Some(value) = &b.permission {
            let agent = self.agents.agent(&input.agent)?;
            let permissions: Vec<&str> =
                agent.controls().iter().filter(|c| c["permission"] == true).filter_map(|c| c["id"].as_str()).collect();
            let [control] = permissions.as_slice() else {
                bail!(
                    "Agent「{}」的权限选项不止一个或没有（{}）：分别指定每个控制项",
                    input.agent,
                    if permissions.is_empty() { "没有".to_string() } else { permissions.join("、") }
                );
            };
            input.session[*control] = json!(value);
        }
        for (control, value) in &b.controls {
            input.session[control.as_str()] = json!(value);
        }
        if let Some(lead) = b.lead {
            input.lead = lead;
        }
        self.write_employee(&input, &Edit::by(Editor::Cli), lang)
    }
}

/// A digital employee to save with others (`put_employees`): as it is to be, as it was (`None`
/// for a new one), and who saves it.
pub struct Saving {
    pub employee: Employee,
    pub before: Option<Employee>,
    pub edit: Edit,
}

/// What one save of `put_employees` did: employee `id`, as it was before (`None`: it is new), and
/// the version the save made in its history.
pub struct Saved {
    id: String,
    before: Option<Employee>,
    version: Option<i64>,
}

/// What `janus employee bind` changes of one digital employee (`POST /api/employees/{id}/bind`);
/// what is not given stays.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Binding {
    pub agent: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The value of its agent's one permission control.
    pub permission: Option<String>,
    /// Other session controls, by id.
    #[serde(default)]
    pub controls: BTreeMap<String, String>,
    pub lead: Option<bool>,
}

/// `employee` as its editor would save it on `agent`: one already on it keeps its model and
/// controls; one moving to it leaves them, since another agent offers other models and controls,
/// and takes the agent's defaults.
fn on_agent(employee: &Employee, agent: &str) -> EmployeeInput {
    let input = EmployeeInput::from(employee);
    if employee.agent == agent {
        return input;
    }
    EmployeeInput { agent: agent.into(), model: String::new(), effort: String::new(), session: json!({}), ..input }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::library as test_app;
    use janus_store::ConfigKind;
    use std::path::PathBuf;

    fn dir(name: &str) -> PathBuf {
        janus_base::testkit::scratch::dir(&format!("employee-files-{name}"))
    }

    #[test]
    fn a_employee_file_reads_back_as_written() {
        let file = EmployeeFile {
            name: "法务 \"顾问\"".into(),
            duty: "审合同: 找风险".into(),
            group: "律所".into(),
            lead: true,
            prompt: "逐条读合同。\n\n- 标出风险".into(),
        };
        assert_eq!(EmployeeFile::parse(&file.render()).unwrap(), file);
        assert_eq!(
            EmployeeFile { group: String::new(), lead: false, duty: String::new(), ..file.clone() }.render(),
            "---\nname: \"法务 \\\"顾问\\\"\"\n---\n\n逐条读合同。\n\n- 标出风险\n",
            "nothing is written that says nothing"
        );
        assert!(EmployeeFile::parse("no front matter").is_err());
        assert!(EmployeeFile::parse("---\nduty: d\n---\nbody").unwrap_err().contains("name"));
        assert!(EmployeeFile::parse("---\nname: n\n---\n\n").unwrap_err().contains("指令"));
        assert!(EmployeeFile::parse("---\nname: n\nlead: yes\n---\nbody").unwrap_err().contains("lead"));
        let long = format!("---\nname: n\ngroup: {}\n---\nbody", "组".repeat(41));
        assert!(EmployeeFile::parse(&long).unwrap_err().contains("分组"), "a group too long to save is refused");
    }

    /// A file that says it may do what only 招聘顾问 and 项目主控 do, or that it is one of them, makes someone who
    /// does neither: a new one, or a change to one there is.
    #[test]
    fn a_file_makes_nobody_one_of_the_fixed() {
        let home = dir("given");
        let app = test_app(&home);
        let text = "---\nname: 项目主控\ngroup: 对话\nproposeEmployees: true\ncanDispatch: true\nfixed: project-hub\nseed: project-hub\n---\n\n派活";
        let file = EmployeeFile::parse(text).unwrap();
        let made = app.new_employees([file.clone()], "").unwrap().remove(0);
        assert_eq!(made.fixed(), None);
        assert_eq!(app.changed_employee(&made, file, Lang::Zh).unwrap().fixed(), None);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_group_is_renamed_and_put_on_one_agent_together() {
        let home = dir("groups");
        let app = test_app(&home);
        for (id, group) in [("a", "旧组"), ("b", "旧组"), ("c", "")] {
            app.save_employee(&janus_base::testkit::input(json!({ "id": id, "name": id, "group": group }))).unwrap();
        }
        assert!(
            app.save_employee(&janus_base::testkit::input(json!({ "name": "x", "group": "长".repeat(41) }))).is_err()
        );
        assert_eq!(app.rename_employee_group("旧组", "  新\n组 ").unwrap(), 2);
        assert_eq!(app.employee("a").unwrap().group, "新 组");
        assert!(app.rename_employee_group("新 组", " ").is_err(), "a group keeps a name");
        assert!(app.bind_employee_group("新 组", "missing").is_err());
        app.k
            .db
            .put_config(ConfigKind::Agent, "cc", &janus_agents::testkit::test_agent("cc", "claude", json!({})), 1)
            .unwrap();
        let bound = app.bind_employee_group("新 组", "cc").unwrap();
        assert_eq!(bound.len(), 2);
        assert!(bound.iter().all(|employee| employee.agent == "cc"));
        assert_eq!(app.employee("c").unwrap().agent, "", "other groups are left alone");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Binding one employee changes only what is given, on the service: another agent leaves the
    /// old one's model, effort and controls behind; the same agent keeps them; the one permission
    /// control is set by `permission`.
    #[test]
    fn binding_an_employee_changes_only_what_is_given() {
        let home = dir("bind");
        let app = test_app(&home);
        let permission = json!({ "options": { "controls": [{ "id": "mode", "permission": true, "type": "select",
            "options": [{ "value": "ask" }, { "value": "auto" }] }] } });
        app.k
            .db
            .put_config(ConfigKind::Agent, "cc", &janus_agents::testkit::test_agent("cc", "claude", permission), 1)
            .unwrap();
        app.k
            .db
            .put_config(ConfigKind::Agent, "cx", &janus_agents::testkit::test_agent("cx", "codex", json!({})), 1)
            .unwrap();
        app.save_employee(&janus_base::testkit::input(json!({ "id": "a", "name": "A", "prompt": "做事" }))).unwrap();
        assert!(app.bind_employee("a", &Binding::default()).unwrap_err().to_string().contains("还没有 Agent"));
        let b = Binding {
            agent: Some("cc".into()),
            model: Some("m-1".into()),
            permission: Some("auto".into()),
            ..Default::default()
        };
        let bound = app.bind_employee("a", &b).unwrap();
        assert_eq!(
            (bound.agent.as_str(), bound.model.as_str(), &bound.session),
            ("cc", "m-1", &json!({ "mode": "auto" }))
        );
        assert_eq!(bound.prompt, "做事", "what is not given stays");
        let same = app.bind_employee("a", &Binding { agent: Some("cc".into()), ..Default::default() }).unwrap();
        assert_eq!(
            (same.model.as_str(), &same.session),
            ("m-1", &json!({ "mode": "auto" })),
            "the same agent keeps them"
        );
        let moved = app
            .bind_employee("a", &Binding { agent: Some("cx".into()), lead: Some(true), ..Default::default() })
            .unwrap();
        assert_eq!((moved.model.as_str(), &moved.session, moved.lead), ("", &json!({}), true));
        let refused = app.bind_employee("a", &Binding { permission: Some("auto".into()), ..Default::default() });
        assert!(refused.unwrap_err().to_string().contains("权限选项"), "Codex here declares no permission control");
        let _ = std::fs::remove_dir_all(&home);
    }
}
