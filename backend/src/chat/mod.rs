//! Chats: a conversation with one digital employee, a Solo of its own kind. The employee is the
//! Solo's one member and holds its session; there is no board, no goal and no delivery. The
//! conversation works in a scratch directory under Janus home made for it, and everything else
//! (messages, steering, approvals and forms, images, `@` files, controls, usage, reopening after a
//! restart) is the same as in the lead's conversation; only takeover is not: stopping a chat's turn
//! leaves it waiting for the next message.
// @project-doc docs/domains/20261120-chats.md#chat_model

mod projects;
mod propose;

pub(crate) use projects::project_name;
pub use propose::*;

use crate::agent::action::ActionRequest;
use crate::agent::action::RecordAction;
use crate::agent::action::Refused;
use crate::agent::action::SessionTarget;
use crate::agent::record::chat::ChatDir;
use crate::agent::record::chat::ChatPlace;
use crate::agent::record::chat::ChatWith;
use crate::agent::record::events::EventKind;
use crate::agent::record::log::ev;
use crate::agent::solo::create::created_data;
use crate::agent::solo::{Solo, SoloKind};
use crate::app::App;
use crate::base::lang::{Lang, tr};
use crate::base::wire::wire_enum;
use crate::employee::Employee;
use crate::employee::employee_files::EmployeeFile;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

/// A conversation with one Agent (`POST /api/chats`): who it is with, a digital employee (`employee`)
/// or an Agent itself (`agent`, an agent's id), exactly one of the two; the project it works
/// in (`project`, none for a directory of its own); and its first message, if the person
/// wrote one before it started (`text`, `images`), which goes to it as soon as its session is open.
// @project-doc docs/interfaces/20261206-http_api_runs.md#chats
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct NewChat {
    #[serde(default)]
    pub employee: String,
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub images: Vec<Value>,
    /// The session controls picked on the new-chat page, by control id (the model and the effort
    /// by theirs): this chat's session opens with them, the employee keeps its own.
    #[serde(default)]
    pub controls: serde_json::Map<String, Value>,
}

impl App {
    /// Start a chat with a digital employee or an Agent itself (`NewChat`): snapshot it as the
    /// run's one member, work in the person's project or a directory made for the chat,
    /// and open its session, which takes the first message as soon as it is open (or waits for
    /// one). An Agent itself is a member with no instructions of its own, given the library the
    /// same way as an employee.
    // @project-doc docs/domains/20261120-chats.md#chat_model
    pub async fn create_chat(self: &Arc<Self>, req: NewChat) -> Result<String> {
        let (with, employee) = self.chat_with(&req)?;
        let project = match req.project.trim() {
            "" => None,
            typed => Some(self.existing_folder(typed)?),
        };
        let member = self.single_member(&employee)?;
        let id = crate::base::util::new_id("r");
        let (dir, workdir) = match project {
            Some(project) => (ChatDir::Project, project),
            None => (ChatDir::Own, self.own_workdir(SoloKind::Chat, &id)?),
        };
        let place = ChatPlace { with, dir };
        // Titled by its first message, once there is one (`title_chat`).
        let solo = self.new_solo(SoloKind::Chat, &id, member, workdir, "", json!({ "chat": place }))?;
        let name = solo.hub.members[0].name.clone();
        let mut data = created_data(&solo, &employee.id);
        data["chat"] = json!(place);
        if with == ChatWith::Agent {
            data["agent"] = json!({ "id": employee.agent, "name": name });
            data.as_object_mut().map(|d| d.remove("employee"));
        }
        self.emit(&*solo, ev(EventKind::RunCreated, "user", format!("和 {name} 开始对话")).data(data));
        self.open_solo(solo);
        if !req.text.trim().is_empty() || !req.images.is_empty() {
            let to = SessionTarget { member: "lead".into(), subtask: String::new() };
            let action = RecordAction::Message { text: req.text, images: req.images, to };
            let first = ActionRequest { command_id: None, expected_sequence: None, action };
            if let Err(refused) = self.request_action(&id, &first).await {
                let why = match refused {
                    Refused::NotFound => "对话不在了".to_string(),
                    Refused::Conflict(err) | Refused::Invalid(err) => err.to_string(),
                };
                bail!("对话已开始，第一条消息没有发出：{why}");
            }
        }
        Ok(id)
    }

    /// Who chat `req` is with: the employee or the Agent itself, with the controls picked for
    /// this chat over its own (`with_picks`).
    fn chat_with(&self, req: &NewChat) -> Result<(ChatWith, Employee)> {
        let (with, employee) = match (req.employee.trim(), req.agent.trim()) {
            (employee, "") if !employee.is_empty() => (ChatWith::Employee, self.employee(employee)?),
            ("", agent) if !agent.is_empty() => (ChatWith::Agent, self.bare_agent(agent)?),
            _ => bail!("选一名数字员工或一个 Agent，只选一个"),
        };
        let options = self.agent(&employee.agent).ok().and_then(|c| c.options).unwrap_or_default();
        Ok((with, with_picks(employee, &req.controls, &options)))
    }

    /// The session options chat `req` would open with (`POST /api/chats/draft`): its Agent's,
    /// each at the value the chat takes (the pick, else the employee's choice, else the Agent's
    /// default). Null before the Agent's first passing check.
    // @project-doc docs/domains/20261120-chats.md#chat_app
    pub fn chat_options(&self, req: &NewChat) -> Result<Value> {
        let (_, employee) = self.chat_with(req)?;
        let Ok(agent) = self.agent(&employee.agent) else { return Ok(Value::Null) };
        let Some(mut options) = agent.options.clone() else { return Ok(Value::Null) };
        for (cat, chosen) in [("model", &employee.model), ("effort", &employee.effort)] {
            if !chosen.is_empty() && options[cat].is_object() {
                options[cat]["current"] = json!(chosen);
            }
        }
        let session = crate::employee::session_options::member_session(&employee.session, &agent);
        for c in options["controls"].as_array_mut().into_iter().flatten() {
            if let Some(v) = session.get(c["id"].as_str().unwrap_or_default()) {
                c["current"] = v.clone();
            }
        }
        Ok(options)
    }

    /// An Agent itself, as a chat is with it: a digital employee named after it with no
    /// instructions, model or controls of its own, so it runs on the Agent's defaults.
    fn bare_agent(&self, agent: &str) -> Result<Employee> {
        let agent = self.agent(agent)?;
        Ok(Employee { name: agent.name, agent: agent.id, session: json!({}), ..Employee::default() })
    }
}

/// `employee` with the controls picked for one chat over its own choices: the model and the effort
/// when the Agent offers the picked value, everything else into its session controls (where
/// `employee_session` keeps only what the Agent offers).
fn with_picks(mut employee: Employee, picks: &serde_json::Map<String, Value>, options: &Value) -> Employee {
    for (id, v) in picks {
        let is = |cat: &str| options[cat]["id"].as_str() == Some(id.as_str());
        let offers = |cat: &str| options[cat]["options"].as_array().is_some_and(|o| o.iter().any(|x| x["value"] == *v));
        let value = v.as_str().unwrap_or_default().to_string();
        if is("model") {
            if offers("model") {
                employee.model = value;
            }
        } else if is("effort") {
            if offers("effort") {
                employee.effort = value;
            }
        } else {
            if !employee.session.is_object() {
                employee.session = json!({});
            }
            employee.session[id] = v.clone();
        }
    }
    employee
}
