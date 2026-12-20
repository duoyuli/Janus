//! Chats: a conversation with one digital employee, a Solo of its own kind. The employee is the
//! Solo's one member and holds its session; there is no board, no goal and no delivery. The
//! conversation works in a scratch directory under Janus home made for it, and everything else
//! (messages, steering, approvals and forms, images, `@` files, controls, usage, reopening after a
//! restart) is the same as in the lead's conversation; only takeover is not: stopping a chat's turn
//! leaves it waiting for the next message.

use crate::chat::store::ChatsDb;
mod projects;
mod propose;
pub(crate) mod store;

pub(crate) use projects::project_name;
pub use propose::*;

use crate::app::App;
use crate::engine::solo::Solo;
use crate::engine::solo::create::created_data;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::wire_enum;
use janus_library::employee::Employee;
use janus_model::chat::{ChatDir, ChatPlace, ChatWith};
use janus_model::employee::file::EmployeeFile;
use janus_model::record::Actor;
use janus_model::record::SoloKind;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::record::status::RunOrigin;
use janus_session::action::By;
use janus_session::action::RecordAction;
use janus_session::action::SessionTarget;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

/// What a chat starts with: its id (the steward's chosen before it starts, so a draft starts it
/// once); who it is with, as the person or the steward picked them; the project it works in
/// (empty for a directory of its own); its first message.
pub(crate) struct ChatStart {
    pub id: String,
    pub with: ChatWith,
    pub employee: Employee,
    pub project: String,
    pub text: String,
    pub images: Vec<Value>,
}

/// A conversation with one Agent (`POST /api/chats`): who it is with, a digital employee (`employee`)
/// or an Agent itself (`agent`, an agent's id), exactly one of the two; the project it works
/// in (`project`, none for a directory of its own); and its first message, if the person
/// wrote one before it started (`text`, `images`), which goes to it as soon as its session is open.
// @project-doc docs/interfaces/20261216-http_api_solos.md#chats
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
        let start = ChatStart {
            id: janus_base::util::new_id("r"),
            with,
            employee,
            project: req.project,
            text: req.text,
            images: req.images,
        };
        self.start_chat(start, RunOrigin::User)
    }

    /// Start chat `c`, for the person or for the steward (`origin`), as `create_chat` says; its id.
    pub(crate) fn start_chat(self: &Arc<Self>, c: ChatStart, origin: RunOrigin) -> Result<String> {
        let ChatStart { id, with, employee, project, text, images } = c;
        let project = match project.trim() {
            "" => None,
            typed => Some(self.library.existing_folder(typed)?),
        };
        let member = self.single_member(&employee)?;
        let (dir, workdir) = match project {
            Some(project) => (ChatDir::Project, project),
            None => (ChatDir::Own, self.own_workdir(SoloKind::Chat, &id)?),
        };
        let place = ChatPlace { with, dir };
        // Titled by its first message, once there is one (`title_by_first_message`).
        let solo = self.new_solo((SoloKind::Chat, origin), &id, member, workdir, "", json!({ "chat": place }))?;
        let name = solo.hub.members[0].name.clone();
        let mut data = created_data(&solo, &employee.id);
        data["chat"] = json!(place);
        if with == ChatWith::Agent {
            data["agent"] = json!({ "id": employee.agent, "name": name });
            data.as_object_mut().map(|d| d.remove("employee"));
        }
        let line = match origin {
            RunOrigin::Steward => format!("管家替你和 {name} 开始对话"),
            _ => format!("和 {name} 开始对话"),
        };
        self.sessions.emit(&*solo, ev(EventKind::RunCreated, Actor::User, line).data(data));
        self.open_solo(solo.clone());
        if !text.trim().is_empty() || !images.is_empty() {
            let to = SessionTarget { member: "lead".into(), subtask: String::new() };
            let first = RecordAction::Message { text: text.clone(), images, to, by: By::Person };
            // The chat is there either way, so its id goes back and the page opens on it; the
            // person reads there why the first message did not go, with what it said.
            if let Err(err) = self.solo_action(&solo, &first) {
                self.sessions.emit(&*solo, unsent_first_message(solo.hub.lang, &format!("{err:#}"), &text));
            }
        }
        Ok(id)
    }

    /// Who the steward's chat with an Agent itself is with: the Agent, with the model, effort and
    /// session controls the person last chatted with it in, or its defaults when they never did.
    pub(crate) fn agent_as_last_chatted(&self, agent: &str) -> Result<Employee> {
        let mut employee = self.bare_agent(agent)?;
        if let Some(row) = self.k.db.last_chat_with_agent(agent)?
            && let Some(member) =
                janus_session::RecordSnapshot::of(&row.snapshot)?.members.and_then(|m| m.into_iter().next())
        {
            employee.model = member.model;
            employee.effort = member.effort;
            if member.session.is_object() {
                employee.session = member.session;
            }
        }
        Ok(employee)
    }

    /// Who chat `req` is with: the employee or the Agent itself, with the controls picked for
    /// this chat over its own (`with_picks`).
    fn chat_with(&self, req: &NewChat) -> Result<(ChatWith, Employee)> {
        let (with, employee) = match (req.employee.trim(), req.agent.trim()) {
            (employee, "") if !employee.is_empty() => (ChatWith::Employee, self.library.employee(employee)?),
            ("", agent) if !agent.is_empty() => (ChatWith::Agent, self.bare_agent(agent)?),
            _ => bail!("选一名数字员工或一个 Agent，只选一个"),
        };
        let options = self.agents.agent(&employee.agent).ok().and_then(|c| c.options).unwrap_or_default();
        Ok((with, with_picks(employee, &req.controls, &options)))
    }

    /// The session options chat `req` would open with (`POST /api/chats/draft`): its Agent's,
    /// each at the value the chat takes (the pick, else the employee's choice, else the Agent's
    /// default). Null before the Agent's first passing check.
    // @project-doc docs/domains/20261120-chats.md#chat_app
    pub fn chat_options(&self, req: &NewChat) -> Result<Value> {
        let (_, employee) = self.chat_with(req)?;
        let Ok(agent) = self.agents.agent(&employee.agent) else { return Ok(Value::Null) };
        let Some(mut options) = agent.options.clone() else { return Ok(Value::Null) };
        options["effort"] = janus_agents::session_options::effort_on(&options, &employee.model);
        for (cat, chosen) in [("model", &employee.model), ("effort", &employee.effort)] {
            if !chosen.is_empty() && options[cat].is_object() {
                options[cat]["current"] = json!(chosen);
            }
        }
        let session = janus_agents::session_options::member_session(&employee.session, &agent);
        for c in options["controls"].as_array_mut().into_iter().flatten() {
            if let Some(v) = session.get(c["id"].as_str().unwrap_or_default()) {
                c["current"] = v.clone();
            }
        }
        Ok(options)
    }

    /// An Agent itself, as a chat is with it: a digital employee named after it with no
    /// instructions, model or controls of its own, so it runs on the Agent's defaults.
    pub(crate) fn bare_agent(&self, agent: &str) -> Result<Employee> {
        let agent = self.agents.agent(agent)?;
        Ok(Employee { name: agent.name, agent: agent.id, session: json!({}), ..Employee::default() })
    }
}

/// What the chat says when its first message could not be sent (`start_chat`): a warning in the
/// chat, in `lang`, with why and what the message said, so the person can send it again.
fn unsent_first_message(lang: Lang, err: &str, text: &str) -> janus_model::record::log::Ev {
    let title = lang.pick("第一条消息没有发出，请再发一次", "The first message was not sent; please send it again");
    let description = match text.trim() {
        "" => err.to_string(),
        said => tr!(lang, "{err}。没发出的话：{said}", "{err}. What it said: {said}"),
    };
    ev(EventKind::SessionNotice, Actor::Janus, title)
        .data(json!({ "severity": "warning", "title": title, "description": description }))
}

/// `employee` with the controls picked for one chat over its own choices: the model and the effort
/// when the Agent offers the picked value (the effort on the model the chat takes), everything else
/// into its session controls (where `employee_session` keeps only what the Agent offers).
fn with_picks(mut employee: Employee, picks: &serde_json::Map<String, Value>, options: &Value) -> Employee {
    let offers =
        |offer: &Value, v: &Value| offer["options"].as_array().is_some_and(|o| o.iter().any(|x| x["value"] == *v));
    let picked =
        |cat: &str| options[cat]["id"].as_str().and_then(|id| picks.get(id)).filter(|v| offers(&options[cat], v));
    if let Some(v) = picked("model") {
        employee.model = v.as_str().unwrap_or_default().to_string();
    }
    let effort = janus_agents::session_options::effort_on(options, &employee.model);
    if let Some(v) = effort["id"].as_str().and_then(|id| picks.get(id)).filter(|v| offers(&effort, v)) {
        employee.effort = v.as_str().unwrap_or_default().to_string();
    }
    let ids = [&options["model"]["id"], &options["effort"]["id"], &effort["id"]];
    for (id, v) in picks.iter().filter(|(id, _)| !ids.iter().any(|x| x.as_str() == Some(id.as_str()))) {
        if !employee.session.is_object() {
            employee.session = json!({});
        }
        employee.session[id] = v.clone();
    }
    employee
}
