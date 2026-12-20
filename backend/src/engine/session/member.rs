//! Who a session's agent is: the digital employee as its holder was created with it, made from the
//! employee and its agent (`employee_member`) with its skills copied for it (`bundle_members`); a
//! goal run's team and a Solo's one member are made the same way.

use crate::app::App;
use crate::employee::Employee;
use crate::employee::history::store::EmployeeHistoryDb;
use crate::library::store::LibraryDb;
use anyhow::{Result, bail};
use janus_agents::kinds::AgentKind;
use janus_agents::session_options::{member_session, session_label};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub id: String,
    pub name: String,
    pub duty: String,
    /// The agent it runs on (`configs` kind `agent`), and its name then.
    pub agent: String,
    pub agent_name: String,
    pub lead: bool,
    pub color: String,
    pub initials: String,
    /// Model and reasoning effort chosen on the employee; applied with session/set_config_option.
    pub model: String,
    pub effort: String,
    /// Session controls the employee chose from what its agent declares (permission mode, plan, ...),
    /// by control id. Applied to every session this member opens.
    pub session: Value,
    /// The permission mode in the agent's own words, e.g. "Full access", shown in the run's audit
    /// view; Janus itself does not check it.
    pub permission: String,
    /// What its agent runs (`AgentKind`).
    pub kind: AgentKind,
    /// The agent's custom prompt, appended to every prompt this member receives.
    pub prompt: String,
    /// The employee's instructions.
    pub employee_prompt: String,
    /// The library items the employee uses, as they were when the run started. Skills are copied into
    /// the member's bundle (`RecordDirs::bundle`); MCP values are read when a session opens and never
    /// appear here.
    pub resources: Vec<crate::library::Resource>,
    /// The digital employee it was made from (`configs` kind `employee`).
    pub employee: String,
    /// The version of that employee it was made from (`employee_revisions`); `None` for members
    /// of runs from before employees had a history.
    pub employee_version: Option<i64>,
    /// Whether the employee may propose digital employees, as it was when the run started: a chat
    /// with such a member gets `propose_employees`.
    pub propose_employees: bool,
}

impl App {
    /// An employee as a run member: its agent, model, controls, standing instructions and the library
    /// pinned for the run. The id is the lead's fixed `lead` when `lead` is set, otherwise the
    /// employee's id; a team renames the instances of an employee with several clones.
    // @project-doc docs/domains/20261031-agents_and_employees.md#member_snapshot
    pub fn employee_member(
        &self,
        employee: &Employee,
        library: &[crate::library::Resource],
        lead: bool,
    ) -> Result<Member> {
        let agent_id = employee.agent.as_str();
        if agent_id.is_empty() {
            bail!("数字员工「{}」还没有绑定 Agent", employee.name);
        }
        let agent = self.agents.agent(agent_id)?;
        let session = member_session(&employee.session, &agent);
        let permission = session_label(&session, agent.controls());
        Ok(Member {
            id: if lead { "lead".into() } else { employee.id.clone() },
            name: employee.name.clone(),
            duty: employee.duty.clone(),
            agent: agent_id.into(),
            lead,
            color: employee.color.clone(),
            initials: employee.initials.clone(),
            model: employee.model.clone(),
            effort: employee.effort.clone(),
            session,
            permission,
            kind: agent.kind,
            prompt: agent.prompt.clone(),
            employee_prompt: employee.prompt.clone(),
            resources: library.to_vec(),
            employee: employee.id.clone(),
            employee_version: self.k.db.employee_version(&employee.id)?,
            agent_name: agent.name,
            propose_employees: employee.propose_employees,
        })
    }

    /// Copy each member's skills into its bundle, so later edits to the library do not change
    /// the run and no agent reads the library itself.
    // @project-doc docs/domains/20261116-resource_library.md#delivery
    pub(crate) fn bundle_members(
        &self,
        dirs: &janus_base::layout::RecordDirs,
        members: &[Member],
        lang: janus_base::lang::Lang,
    ) -> Result<()> {
        let uses = self.k.db.skill_uses()?.into_iter().map(|(id, (n, _))| (id, n)).collect();
        for m in members {
            crate::library::bundle(&self.store_dir(), m.kind, &m.resources, &uses, &dirs.bundle(&m.id), lang)?;
        }
        Ok(())
    }
}
