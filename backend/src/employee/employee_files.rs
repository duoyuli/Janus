//! A digital employee as a file: what the default employees ship as and what export writes. One
//! Markdown file per employee, `<id>.md`: front matter with its name, duty, group and avatar, then
//! its instructions. The same checks hold for the employees a chat proposes (`EmployeeFile::checked`),
//! and those are made the same way (`make_employees`).
// @project-doc docs/domains/20261031-agents_and_employees.md#employee_files

use crate::app::App;
use crate::base::front_matter;
use crate::base::util::new_id;
use crate::employee::{Employee, EmployeeInput};
use anyhow::Result;
use anyhow::bail;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// What an employee file says about one digital employee.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmployeeFile {
    /// Empty for a proposed employee: making it takes one from its name.
    pub id: String,
    pub name: String,
    pub duty: String,
    /// Empty for none.
    pub group: String,
    pub color: String,
    pub initials: String,
    pub lead: bool,
    pub prompt: String,
}

/// The longest group name: it heads a list and names an export's folder.
pub const MAX_GROUP: usize = 40;

impl EmployeeFile {
    /// Read an employee file: `---`, `key: value` lines (`name` and the instructions after the closing
    /// `---` are required), `---`, then the instructions.
    pub fn parse(text: &str) -> Result<EmployeeFile, String> {
        let text = text.replace("\r\n", "\n");
        if front_matter::yaml(&text).is_none() {
            return Err("开头没有 --- 包起来的元数据".into());
        }
        let get = |key: &str| front_matter::field(&text, key).unwrap_or_default();
        let name = get("name");
        if name.is_empty() {
            return Err("元数据里没有 name".into());
        }
        let duty = get("duty");
        let lead = match get("lead").as_str() {
            "" | "false" => false,
            "true" => true,
            other => return Err(format!("lead 应当是 true 或 false，而不是 {other}")),
        };
        let prompt = front_matter::body(&text).to_string();
        EmployeeFile {
            id: get("id"),
            name,
            duty,
            group: get("group"),
            color: get("color"),
            initials: get("initials"),
            lead,
            prompt,
        }
        .checked()
    }

    /// The same, checked the way every source of digital employees is (a file, a chat's
    /// proposal): a name and instructions, a `#rrggbb` color or none, a group name that fits.
    pub fn checked(self) -> Result<EmployeeFile, String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err("没有名字".into());
        }
        let prompt = self.prompt.trim().to_string();
        if prompt.is_empty() {
            return Err("没有指令正文".into());
        }
        if prompt.len() > MAX_PROMPT_BYTES {
            return Err(format!("指令超过 {} KB", MAX_PROMPT_BYTES / 1024));
        }
        let color = Some(self.color).filter(|c| is_hex_color(c)).unwrap_or_default();
        let group = group_name(&self.group).map_err(|e| e.to_string())?;
        Ok(EmployeeFile {
            name,
            prompt,
            color,
            group,
            duty: self.duty.trim().to_string(),
            initials: self.initials.trim().to_string(),
            ..self
        })
    }

    /// The file for a saved digital employee; `parse` reads it back the same.
    pub fn of(employee: &Employee) -> EmployeeFile {
        EmployeeFile {
            id: employee.id.clone(),
            name: employee.name.clone(),
            duty: employee.duty.clone(),
            group: employee.group.clone(),
            color: employee.color.clone(),
            initials: employee.initials.clone(),
            lead: employee.lead,
            prompt: employee.prompt.clone(),
        }
    }

    pub fn render(&self) -> String {
        let q = front_matter::quote;
        let mut head =
            vec![format!("id: {}", self.id), format!("name: {}", q(&self.name)), format!("duty: {}", q(&self.duty))];
        if !self.group.is_empty() {
            head.push(format!("group: {}", q(&self.group)));
        }
        head.extend([
            format!("color: {}", q(&self.color)),
            format!("initials: {}", q(&self.initials)),
            format!("lead: {}", self.lead),
        ]);
        format!("---\n{}\n---\n\n{}\n", head.join("\n"), self.prompt.trim())
    }
}

fn is_hex_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|h| h.is_ascii_hexdigit())
}

/// The longest instructions a digital employee is given: they go into every session it opens.
const MAX_PROMPT_BYTES: usize = 256 * 1024;

impl App {
    /// Save each of `employees` as a new digital employee on `agent` (empty: none
    /// yet). Its id is the one it names, or one made from its name; an id already taken gets
    /// `-2`, `-3`, …: making never replaces anyone. What it may do beyond its instructions
    /// (`propose_employees`) is never taken from it.
    pub fn make_employees(
        &self,
        employees: impl IntoIterator<Item = EmployeeFile>,
        agent: &str,
    ) -> Result<Vec<Employee>> {
        if !agent.is_empty() {
            self.agent(agent)?;
        }
        let mut made = vec![];
        for employee in employees {
            let base = [employee.id.as_str(), employee.name.as_str()]
                .into_iter()
                .find_map(|raw| crate::base::text::slug(raw, 36))
                .unwrap_or_else(|| new_id("r"));
            let input = EmployeeInput {
                id: self.free_employee_id(&base)?,
                agent: agent.into(),
                ..EmployeeInput::from(&employee)
            };
            made.push(self.save_employee(&input)?);
        }
        Ok(made)
    }

    /// Save the digital employee `employee` with what `file` says of it (name, duty, group, avatar,
    /// whether it may lead, instructions); its agent, model, options and what it may do beyond its
    /// instructions (`propose_employees`) stay as they are.
    pub fn change_employee(&self, employee: &Employee, file: EmployeeFile) -> Result<Employee> {
        let kept = EmployeeInput::from(employee);
        let file = EmployeeInput::from(&file);
        self.save_employee(&EmployeeInput {
            name: file.name,
            duty: file.duty,
            group: file.group,
            color: file.color,
            initials: file.initials,
            lead: file.lead,
            prompt: file.prompt,
            ..kept
        })
    }

    /// `base`, or `base-2`, `base-3`, … when a digital employee already has it.
    fn free_employee_id(&self, base: &str) -> Result<String> {
        for n in 1.. {
            let id = if n == 1 { base.to_string() } else { format!("{base}-{n}") };
            if self.db.get::<Employee>(&id)?.is_none() {
                return Ok(id);
            }
        }
        unreachable!()
    }

    /// The file for digital employee `id` (`<id>.md`), as export writes it.
    pub fn employee_file(&self, id: &str) -> Result<String> {
        Ok(EmployeeFile::of(&self.employee(id)?).render())
    }

    /// Give every digital employee of group `from` the name `to`. Returns how many moved.
    pub fn rename_employee_group(&self, from: &str, to: &str) -> Result<usize> {
        let to = group_name(to)?;
        if from.is_empty() || to.is_empty() {
            bail!("分组需要一个名字");
        }
        let mut moved = 0;
        for mut employee in self.db.list::<Employee>()?.into_iter().filter(|employee| employee.group == from) {
            employee.group = to.clone();
            self.put_employee(&employee)?;
            moved += 1;
        }
        Ok(moved)
    }

    /// Put every digital employee of `group` (empty: those in no group) on the agent
    /// `agent`, as if each were saved with it: one already on it keeps its model and
    /// options, the others take the agent's defaults.
    pub fn bind_employee_group(&self, group: &str, agent: &str) -> Result<Vec<Employee>> {
        self.agent(agent)?;
        let mut out = vec![];
        for employee in self.db.list::<Employee>()?.into_iter().filter(|employee| employee.group == group) {
            let same = employee.agent == agent;
            let input = EmployeeInput {
                agent: agent.into(),
                model: if same { employee.model.clone() } else { String::new() },
                effort: if same { employee.effort.clone() } else { String::new() },
                session: if same { employee.session.clone() } else { json!({}) },
                ..EmployeeInput::from(&employee)
            };
            out.push(self.save_employee(&input)?);
        }
        Ok(out)
    }
}

/// A group name as saved: one line, trimmed, at most `MAX_GROUP` characters.
pub fn group_name(raw: &str) -> Result<String> {
    let name = crate::base::text::squash(raw);
    if name.chars().count() > MAX_GROUP {
        bail!("分组名最多 {MAX_GROUP} 个字");
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_app;
    use crate::store::db::ConfigKind;
    use std::path::PathBuf;

    fn dir(name: &str) -> PathBuf {
        crate::base::scratch::dir(&format!("employee-files-{name}"))
    }

    #[test]
    fn a_employee_file_reads_back_as_written() {
        let file = EmployeeFile {
            id: "counsel".into(),
            name: "法务 \"顾问\"".into(),
            duty: "审合同: 找风险".into(),
            group: "律所".into(),
            color: "#11845a".into(),
            initials: "法".into(),
            lead: true,
            prompt: "逐条读合同。\n\n- 标出风险".into(),
        };
        assert_eq!(EmployeeFile::parse(&file.render()).unwrap(), file);
        assert!(EmployeeFile::parse("no front matter").is_err());
        assert!(EmployeeFile::parse("---\nduty: d\n---\nbody").unwrap_err().contains("name"));
        assert!(EmployeeFile::parse("---\nname: n\n---\n\n").unwrap_err().contains("指令"));
        assert!(EmployeeFile::parse("---\nname: n\nlead: yes\n---\nbody").unwrap_err().contains("lead"));
        let long = format!("---\nname: n\ngroup: {}\n---\nbody", "组".repeat(41));
        assert!(EmployeeFile::parse(&long).unwrap_err().contains("分组"), "a group too long to save is refused");
    }

    #[test]
    fn a_group_is_renamed_and_put_on_one_agent_together() {
        let home = dir("groups");
        let app = test_app(&home);
        for (id, group) in [("a", "旧组"), ("b", "旧组"), ("c", "")] {
            app.save_employee(&crate::base::testkit::input(json!({ "id": id, "name": id, "group": group }))).unwrap();
        }
        assert!(
            app.save_employee(&crate::base::testkit::input(json!({ "name": "x", "group": "长".repeat(41) }))).is_err()
        );
        assert_eq!(app.rename_employee_group("旧组", "  新\n组 ").unwrap(), 2);
        assert_eq!(app.employee("a").unwrap().group, "新 组");
        assert!(app.rename_employee_group("新 组", " ").is_err(), "a group keeps a name");
        assert!(app.bind_employee_group("新 组", "missing").is_err());
        app.db.put_config(ConfigKind::Agent, "cc", &crate::agent::test_agent("cc", "claude", json!({})), 1).unwrap();
        let bound = app.bind_employee_group("新 组", "cc").unwrap();
        assert_eq!(bound.len(), 2);
        assert!(bound.iter().all(|employee| employee.agent == "cc"));
        assert_eq!(app.employee("c").unwrap().agent, "", "other groups are left alone");
        let _ = std::fs::remove_dir_all(&home);
    }
}
