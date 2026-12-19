//! A digital employee as a file: the format default employees ship in and export writes. One
//! Markdown file per employee, `<id>.md`: front matter with its name, duty, group and avatar, then
//! its instructions. The same checks hold for the employees a chat proposes
//! (`EmployeeFile::checked`). Reading and writing files needs nothing of the service.

use anyhow::{Result, bail};
use janus_base::front_matter;
use serde::{Deserialize, Serialize};

/// What an employee file says about one digital employee.
// @project-doc docs/domains/20261031-agents_and_employees.md#employee_files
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
pub(crate) const MAX_GROUP: usize = 40;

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

/// A group name as saved: one line, trimmed, at most `MAX_GROUP` characters.
pub fn group_name(raw: &str) -> Result<String> {
    let name = janus_base::text::squash(raw);
    if name.chars().count() > MAX_GROUP {
        bail!("分组名最多 {MAX_GROUP} 个字");
    }
    Ok(name)
}
