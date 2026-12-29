//! The versions of each digital employee: every save that changes something keeps one, with who
//! saved it and why; the history lists them with what each changed from the one before, and any
//! earlier one can be put back.

pub(crate) mod diff;
pub mod store;
#[cfg(test)]
mod tests;

pub use store::{Edit, Editor, Revision};

use crate::Library;
use crate::employee::history::store::EmployeeHistoryDb;
use crate::employee::{Employee, EmployeeInput};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::wire_enum;
use janus_kernel::records::RecordsDb;
use janus_store::ConfigKind;
use serde_json::{Value, json};

wire_enum! {
    /// A field of a digital employee as its history compares two versions, in the editor's order.
    /// The instructions are compared line by line instead (`diff::lines`).
    pub enum VersionField {
        Name = "name",
        Duty = "duty",
        Group = "group",
        Lead = "lead",
        ProposeEmployees = "proposeEmployees",
        CanDispatch = "canDispatch",
        Agent = "agent",
        Model = "model",
        Effort = "effort",
        Session = "session",
        Avatar = "avatar",
    }
}

impl VersionField {
    fn label(self, lang: Lang) -> &'static str {
        match self {
            VersionField::Name => lang.pick("名称", "Name"),
            VersionField::Duty => lang.pick("职责", "Duty"),
            VersionField::Group => lang.pick("分组", "Group"),
            VersionField::Lead => lang.pick("可以担任负责人", "May lead"),
            VersionField::ProposeEmployees => {
                lang.pick("可以在对话里提议数字员工", "May propose digital employees in a chat")
            }
            VersionField::CanDispatch => lang.pick("可以派活", "May dispatch work"),
            VersionField::Agent => "Agent",
            VersionField::Model => lang.pick("模型", "Model"),
            VersionField::Effort => lang.pick("推理强度", "Effort"),
            VersionField::Session => lang.pick("权限和会话选项", "Permissions and session options"),
            VersionField::Avatar => lang.pick("头像图片", "Picture"),
        }
    }

    /// Whether `a` and `b` differ in this field.
    fn differs(self, a: &Employee, b: &Employee) -> bool {
        match self {
            VersionField::Name => (&a.name, a.default_name) != (&b.name, b.default_name),
            VersionField::Duty => a.duty != b.duty,
            VersionField::Group => a.group != b.group,
            VersionField::Lead => a.lead != b.lead,
            VersionField::ProposeEmployees => a.propose_employees != b.propose_employees,
            VersionField::CanDispatch => a.can_dispatch != b.can_dispatch,
            VersionField::Agent => a.agent != b.agent,
            VersionField::Model => a.model != b.model,
            VersionField::Effort => a.effort != b.effort,
            VersionField::Session => a.session != b.session,
            VersionField::Avatar => a.avatar != b.avatar,
        }
    }
}

impl Employee {
    /// Whether it works as `other` does: on the same Agent, with the same model, effort, session
    /// controls and instructions. What it is called, looks like or is listed under changes nothing.
    pub fn works_as(&self, other: &Employee) -> bool {
        const HOW: [VersionField; 4] =
            [VersionField::Agent, VersionField::Model, VersionField::Effort, VersionField::Session];
        self.prompt == other.prompt && !HOW.iter().any(|f| f.differs(self, other))
    }
}

impl Library {
    /// Digital employee `id`'s versions, the newest first, as its history lists them: when, who,
    /// why and what changed from the one before. The newest is what it is now.
    pub fn employee_history(&self, id: &str, lang: Lang) -> Result<Value> {
        self.employee(id)?;
        let revisions = self.revisions(id, lang)?;
        let versions: Vec<Value> = revisions
            .iter()
            .enumerate()
            .rev()
            .map(|(i, r)| self.version_line(r, i.checked_sub(1).map(|p| &revisions[p]), i + 1 == revisions.len(), lang))
            .collect();
        Ok(json!({ "versions": versions }))
    }

    /// Version `version` of digital employee `id` with what it changed from the version before:
    /// each other field before and after, the instructions line by line. `None` when there is no
    /// such version.
    pub fn employee_revision(&self, id: &str, version: i64, lang: Lang) -> Result<Option<Value>> {
        self.employee(id)?;
        let revisions = self.revisions(id, lang)?;
        let Some(i) = revisions.iter().position(|r| r.version == version) else { return Ok(None) };
        let (r, before) = (&revisions[i], i.checked_sub(1).map(|p| &revisions[p]));
        let mut v = self.version_line(r, before, i + 1 == revisions.len(), lang);
        let empty = Employee::default();
        let was = before.map_or(&empty, |b| &b.employee);
        let fields: Vec<Value> = VersionField::ALL
            .iter()
            .filter(|f| f.differs(was, &r.employee))
            .map(|f| {
                json!({
                    "field": f.as_str(),
                    "label": f.label(lang),
                    "before": self.field_words(*f, was, before.is_none(), lang),
                    "after": self.field_words(*f, &r.employee, false, lang),
                })
            })
            .collect();
        v["fields"] = json!(fields);
        v["prompt"] = json!(diff::lines(&was.prompt, &r.employee.prompt, lang));
        Ok(Some(v))
    }

    /// Put version `version` of digital employee `id` back, saved as the person's restoring it: a
    /// new version. Its picture stays as it is now (pictures are not kept), and an Agent deleted
    /// since leaves it unbound, as deleting the Agent did. `None` when there is no such version.
    pub fn restore_employee(&self, id: &str, version: i64) -> Result<Option<Employee>> {
        self.employee(id)?;
        let lang = self.k.language();
        let Some(r) = self.revisions(id, lang)?.into_iter().find(|r| r.version == version) else {
            return Ok(None);
        };
        let mut input = EmployeeInput::from(&r.employee);
        if !input.agent.is_empty() && self.k.db.get_config(ConfigKind::Agent, &input.agent)?.is_none() {
            input = EmployeeInput {
                agent: String::new(),
                model: String::new(),
                effort: String::new(),
                session: json!({}),
                ..input
            };
        }
        let _one_at_a_time = self.placing();
        let employee = Employee { default_name: r.employee.default_name, ..self.employee_of(&input, lang)? };
        self.put_employee(&employee, &Edit::by(Editor::Restore { version }))?;
        Ok(Some(employee))
    }

    /// Digital employee `id`'s versions, the oldest first, each called as `lang` called it then.
    fn revisions(&self, id: &str, lang: Lang) -> Result<Vec<Revision>> {
        let revisions = self.k.db.employee_revisions(id)?.into_iter();
        Ok(revisions.map(|r| Revision { employee: self.called(r.employee, lang), ..r }).collect())
    }

    /// Chat `id`'s title as its list shows it, `None` once it is deleted: the history names the
    /// chat a proposal was saved from.
    fn chat_title(&self, id: &str) -> Option<String> {
        let row = janus_base::config::logged(self.k.db.record(id), "reading the chat a proposal came from")??;
        Some(janus_model::record::goal_title(&row.goal))
    }

    /// One version as the history lists it.
    fn version_line(&self, r: &Revision, before: Option<&Revision>, current: bool, lang: Lang) -> Value {
        let changed = match before {
            None => lang.pick("最早的一版", "The first version").to_string(),
            Some(b) => {
                // In the editor's order: the instructions come after whether it may propose.
                let (head, rest) = VersionField::ALL.split_at(5);
                let label = |f: &VersionField| f.differs(&b.employee, &r.employee).then(|| f.label(lang));
                let prompt = (b.employee.prompt != r.employee.prompt).then(|| lang.pick("指令", "Instructions"));
                let names: Vec<&str> =
                    head.iter().filter_map(label).chain(prompt).chain(rest.iter().filter_map(label)).collect();
                if names.is_empty() {
                    // It set the color or the text of the avatar, which employees had until data version 145.
                    lang.pick("只改了现在已经没有的设置", "Only a setting that is no longer there").to_string()
                } else {
                    tr!(lang, "改了：{}", "Changed: {}", names.join(lang.list_sep()))
                }
            }
        };
        json!({
            "version": r.version,
            "title": tr!(lang, "第 {} 版", "Version {}", r.version),
            "when": self.k.clock().format(r.at, "%Y-%m-%d %H:%M"),
            "by": editor_words(&r.by, lang, &|id| self.chat_title(id)),
            "reason": r.reason,
            "changed": changed,
            "current": current,
        })
    }

    /// Field `f` of `e` in words; `none` says it is a first version's before, which had nothing.
    fn field_words(&self, f: VersionField, e: &Employee, none: bool, lang: Lang) -> String {
        if none {
            return lang.pick("（无）", "(none)").into();
        }
        let or_default =
            |s: &str| if s.is_empty() { lang.pick("默认", "Default").to_string() } else { s.to_string() };
        let yes_no = |b: bool| lang.pick(if b { "是" } else { "否" }, if b { "Yes" } else { "No" }).to_string();
        match f {
            VersionField::Name => e.name.clone(),
            VersionField::Duty => e.duty.clone(),
            VersionField::Group => {
                if e.group.is_empty() {
                    lang.pick("不分组", "No group").into()
                } else {
                    e.group.clone()
                }
            }
            VersionField::Lead => yes_no(e.lead),
            VersionField::ProposeEmployees => yes_no(e.propose_employees),
            VersionField::CanDispatch => yes_no(e.can_dispatch),
            VersionField::Agent => match e.agent.as_str() {
                "" => lang.pick("未选择", "None").into(),
                agent => self.agents.agent(agent).map(|a| a.name).unwrap_or_else(|_| agent.to_string()),
            },
            VersionField::Model => or_default(&e.model),
            VersionField::Effort => or_default(&e.effort),
            VersionField::Session => match e.session.as_object().filter(|o| !o.is_empty()) {
                None => lang.pick("默认", "Default").into(),
                Some(o) => o
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", v.as_str().map_or_else(|| v.to_string(), str::to_string)))
                    .collect::<Vec<_>>()
                    .join(lang.list_sep()),
            },
            VersionField::Avatar => {
                if e.avatar.is_empty() {
                    lang.pick("没有图片", "No picture").into()
                } else {
                    tr!(lang, "图片 {}", "Picture {}", &e.avatar[..e.avatar.len().min(6)])
                }
            }
        }
    }
}

/// Who saved a version, for the person.
fn editor_words(by: &Editor, lang: Lang, chat: &dyn Fn(&str) -> Option<String>) -> String {
    match by {
        Editor::User => lang.pick("你", "You").into(),
        Editor::Proposal { chat: id } => match chat(id) {
            Some(title) => {
                tr!(lang, "你保存了对话「{title}」里的提议", "You saved a proposal from the chat \"{title}\"")
            }
            None => lang.pick("你保存了一个已删除的对话里的提议", "You saved a proposal from a deleted chat").into(),
        },
        Editor::Cli => lang.pick("终端里的 Agent（janus 命令）", "An agent in the terminal (janus command)").into(),
        Editor::Default => lang.pick("Janus 的默认数字员工", "Janus's default digital employee").into(),
        Editor::Restore { version } => tr!(lang, "你恢复了第 {version} 版", "You restored version {version}"),
        Editor::Migration => {
            lang.pick("升级 Janus 时记下的起始版本", "The first version, kept when Janus was upgraded").into()
        }
    }
}
