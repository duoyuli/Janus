//! Chats: a conversation with one digital employee, a Solo of its own kind. The employee is the
//! Solo's one member and holds its session; there is no board, no goal and no delivery. The
//! conversation works in its project's folder, or in a copy of the repository when that is not free
//! (`solo::copy`), or for a temporary chat in a scratch directory under
//! Janus home made for it, and everything else
//! (messages, steering, approvals and forms, images, `@` files, controls, usage, reopening after a
//! restart) is the same as in the lead's conversation; only takeover is not: stopping a chat's turn
//! leaves it waiting for the next message.

use crate::Solos;
use janus_kernel::records::RecordOrigin;
use janus_kernel::records::chats::ChatsDb;
mod propose;
mod questions;
mod tidy;

pub use propose::*;

use crate::solo::Solo;
use crate::solo::copy::ChatPlace;
use crate::solo::create::created_data;
use crate::solo::kind::KindHooks;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use janus_agents::plan_mode;
use janus_agents::quota::Needs;
use janus_agents::session_options::session_label;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::wire_enum;
use janus_base::zh;
use janus_kernel::told::Happened;
use janus_library::employee::Employee;
use janus_library::project::{Wins, shared_context_section};
use janus_model::chat::NewChat;
use janus_model::employee::file::EmployeeFile;
use janus_model::record::Actor;
use janus_model::record::SoloKind;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::tools::MemoryAccess;
use janus_model::who::One;
use janus_model::worktrees::StartedBy;
use janus_session::action::By;
use janus_session::action::RecordAction;
use janus_session::action::SessionTarget;
use janus_session::converse::Next;
use janus_session::{Member, ProjectOf};
use serde::Deserialize;
use serde::Serialize;
use serde_json::json;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

impl Solos {
    /// Start chat `c`, for the person, the steward or a Loop (`origin`); its id. Whoever it is with is
    /// snapshotted as the Solo's one member, works in the project's folder or a directory made for
    /// the chat, and takes the first message as soon as its session is open (or waits for one). An
    /// Agent itself is a member with no instructions of its own, given the library the same way
    /// as an employee.
    // @project-doc docs/domains/20261120-chats.md#chat_model
    pub fn start_chat(self: &Arc<Self>, c: NewChat, origin: RecordOrigin) -> Result<String> {
        let employee = self.chat_with(&c.who, &c.controls, &c.swap)?;
        let project = match c.project.as_str() {
            "" => None,
            id => Some(self.library.project(id)?),
        };
        let NewChat { id, text, images, passed, controls: picks, .. } = c;
        let id = if id.is_empty() { janus_base::util::new_id("r") } else { id };
        let mut member = self.single_member(&employee)?;
        self.in_picked_plan_mode(&mut member, &employee, &picks)?;
        let lang = self.k.language();
        let said_by = if matches!(origin, RecordOrigin::Steward { .. }) { By::Steward } else { By::Person };
        let by = match origin {
            RecordOrigin::Loop { .. } | RecordOrigin::Chat { .. } => StartedBy::Dispatch,
            _ => StartedBy::person(member.fixed),
        };
        let (folder, mut snapshot) = match &project {
            Some(p) => (self.library.existing_folder(&p.path)?, json!({ "project": ProjectOf::of(p) })),
            None => (self.own_workdir(SoloKind::Chat, &id)?, json!({})),
        };
        let line = |name: &str| match origin {
            RecordOrigin::User => zh!("和 {name} 开始对话"),
            RecordOrigin::Steward { .. } => zh!("管家替你和 {name} 开始对话"),
            RecordOrigin::Loop { .. } => zh!("值班交给 {name} 一件事"),
            RecordOrigin::Chat { .. } => zh!("项目主控派给 {name} 一件事"),
        };
        let line = line(&member.name);
        // Titled by its first message, once there is one (`title_by_first_message`).
        // Held until the chat has its first message: of two that start at once, the second finds the first in
        // the folder.
        let _placing = project.is_some().then(|| self.worktree_writes.take());
        let place = match &project {
            Some(_) => Some(self.place_chat(&id, folder.clone(), by, lang)?),
            None => None,
        };
        if let (Some(all), Some(more)) = (snapshot.as_object_mut(), place.as_ref().map(ChatPlace::snapshot)) {
            all.extend(more.as_object().cloned().unwrap_or_default());
        }
        let workdir = place.as_ref().map_or(folder, |p| p.workdir.clone());
        let made = self.new_solo((SoloKind::Chat, origin), &id, member, workdir, "", snapshot);
        let solo = made.inspect_err(|_| {
            if let Some(place) = &place {
                self.take_back_copy(&id, place);
            }
        })?;
        let name = solo.hub.lead()?.name.clone();
        let mut data = created_data(&solo, &employee.id);
        if let (Some(data), Some(place)) = (data.as_object_mut(), &place) {
            data.extend(place.told().as_object().cloned().unwrap_or_default());
        }
        if let Some(p) = &project {
            data["project"] = json!({ "id": p.id, "name": p.name });
        }
        // An Agent itself has no employee's id.
        if employee.id.is_empty() {
            data["agent"] = json!({ "id": employee.agent, "name": name });
            data.as_object_mut().map(|d| d.remove("employee"));
        }
        self.sessions.emit(&*solo, ev(EventKind::RunCreated, Actor::User, line).data(data));
        self.open_solo(solo.clone());
        if !text.trim().is_empty() || !images.is_empty() {
            let to = SessionTarget { member: "lead".into(), subtask: String::new() };
            let first = RecordAction::Message { text: text.clone(), images, to, by: said_by, passed, comments: None };
            // The chat is there either way, so its id goes back and the page opens on it; the
            // person reads there why the first message did not go, with what it said.
            if let Err(err) = self.solo_action(&solo, &first) {
                self.sessions.emit(&*solo, unsent_first_message(solo.hub.lang, &format!("{err:#}"), &text));
            }
        }
        Ok(id)
    }

    /// Who a chat with `who` is with: the digital employee, or the Agent itself with the model,
    /// effort and controls the person last chatted with it in; on the Agent `swap` names for theirs, and
    /// with `picks` over them (`with_picks`).
    fn chat_with(&self, who: &One, picks: &Map<String, Value>, swap: &BTreeMap<String, String>) -> Result<Employee> {
        if who.id().is_empty() {
            bail!("选一名数字员工或一个 Agent");
        }
        // A chat with an Agent itself is with the other one instead.
        if let One::Agent(agent) = who
            && let Some(to) = swap.get(agent)
        {
            self.sessions.can_take_over(agent, to, &Needs::default())?;
            return self.chat_with(&One::Agent(to.clone()), picks, &BTreeMap::new());
        }
        let mut employee = self.library.person(who)?;
        if let Some(to) = swap.get(&employee.agent) {
            employee = self.sessions.employee_on(employee, to)?;
        }
        if let One::Agent(agent) = who
            && let Some(row) = self.k.db.last_chat_with_agent(agent)?
            && let Some(member) =
                janus_session::RecordSnapshot::of(&row.snapshot)?.members.and_then(|m| m.into_iter().next())
        {
            employee.model = member.model;
            employee.effort = member.effort;
            let began = member.began.unwrap_or(member.session);
            if began.is_object() {
                employee.session = began;
            }
        }
        let options = self.agents.agent(&employee.agent).ok().and_then(|c| c.options).unwrap_or_default();
        Ok(with_picks(employee, picks, &options))
    }

    /// Has the one in a chat about to start, made from `employee`, open in its agent's plan mode when that is
    /// among the `picks` for it: what an employee or the last chat kept never starts one.
    fn in_picked_plan_mode(&self, m: &mut Member, employee: &Employee, picks: &Map<String, Value>) -> Result<()> {
        let agent = self.agents.agent(&m.agent)?;
        m.session = plan_mode::chat_session(&employee.session, &json!(picks), &agent);
        m.permission = session_label(&m.session, agent.controls());
        Ok(())
    }

    /// The session options a chat with `who` would open with (`POST /api/start/draft`), on the Agent
    /// `swap` names for theirs: its
    /// Agent's, each at the value the chat takes (`chat_with`, else the Agent's default). Null
    /// before the Agent's first passing check.
    pub fn chat_options(
        &self,
        who: &One,
        picks: &Map<String, Value>,
        swap: &BTreeMap<String, String>,
    ) -> Result<Value> {
        let employee = self.chat_with(who, picks, swap)?;
        let Ok(agent) = self.agents.agent(&employee.agent) else { return Ok(Value::Null) };
        if agent.options.is_none() {
            return Ok(Value::Null);
        }
        let mut options = plan_mode::chat_options(&agent);
        options["effort"] = janus_agents::session_options::effort_on(&options, &employee.model);
        for (cat, chosen) in [("model", &employee.model), ("effort", &employee.effort)] {
            if !chosen.is_empty() && options[cat].is_object() {
                options[cat]["current"] = json!(chosen);
            }
        }
        let session = plan_mode::chat_session(&employee.session, &json!(picks), &agent);
        for c in options["controls"].as_array_mut().into_iter().flatten() {
            if let Some(v) = session.get(c["id"].as_str().unwrap_or_default()) {
                c["current"] = v.clone();
            }
        }
        Ok(options)
    }

    /// What the person should know of the plan mode they picked for a chat with `who` (`plan_mode::note`), which
    /// the start page says; none when they picked none, or the Agent's needs no words.
    pub fn plan_note(
        &self,
        who: &One,
        picks: &Map<String, Value>,
        swap: &BTreeMap<String, String>,
        l: Lang,
    ) -> Result<Option<&'static str>> {
        let employee = self.chat_with(who, picks, swap)?;
        let agent = self.agents.agent(&employee.agent)?;
        let session = plan_mode::chat_session(&employee.session, &json!(picks), &agent);
        Ok(session.as_object().into_iter().flatten().find_map(|(_, v)| plan_mode::note(agent.kind, v, l)))
    }
}

/// A chat as a kind of Solo (`Solos::kinds`): in a project it is told of the shared context and the
/// memory, as everyone who works there is; beyond that it works by its digital employee's
/// instructions alone, and so does a temporary one.
pub struct ChatHooks;

impl KindHooks for ChatHooks {
    fn collaboration(&self, solos: &Solos, solo: &Solo) -> String {
        let Some(id) = solos.sessions.run_project(&solo.hub.id) else { return String::new() };
        let lang = solo.hub.lang;
        let project = janus_base::config::logged(solos.library.find_project(&id), "reading a chat's project")
            .flatten()
            .unwrap_or_default();
        let shared = shared_context_section(&project.shared_context, Wins::Chat, lang);
        let memory = solos.memories.memory_section(solo, MemoryAccess::Write);
        let how = match solo.dispatches {
            true => Some(solos.dispatch_guide(solo)),
            false => solos.work_guide(solo, solo.copy.as_ref()).or_else(|| Some(solo.copy.as_ref()?.guide(lang))),
        };
        let how = how.map(|h| format!("\n\n{h}")).unwrap_or_default();
        format!("{shared}{memory}{how}")
    }

    /// Whoever opened it hears what it said: a Loop waits for the reply.
    fn turn_ended(&self, solos: &Solos, solo: &Solo, text: &str) -> Result<Next> {
        solos.k.tell(Happened::ChatReplied { id: &solo.hub.id, text });
        Ok(Next::GoOn)
    }

    fn broke_off(&self, solos: &Solos, solo: &Solo, error: &str) {
        solos.k.tell(Happened::ChatBrokeOff { id: &solo.hub.id, error });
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
fn with_picks(mut employee: Employee, picks: &Map<String, Value>, options: &Value) -> Employee {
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
