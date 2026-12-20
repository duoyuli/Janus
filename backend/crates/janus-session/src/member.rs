//! Who a session's agent is: the digital employee as its holder was created with it, made from the
//! employee and its agent (`employee_member`) with its skills copied for it (`bundle_members`); a
//! goal run's team and a Solo's one member are made the same way.

use crate::Sessions;
use anyhow::{Result, anyhow, bail};
use janus_agents::kinds::AgentKind;
use janus_agents::session_options::{member_session, session_label};
use janus_library::employee::Employee;
use janus_library::employee::history::store::EmployeeHistoryDb;
use janus_library::store::LibraryDb;
use janus_library::team::Team;
use janus_model::record::Actor;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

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
    pub resources: Vec<janus_library::Resource>,
    /// The digital employee it was made from (`configs` kind `employee`).
    pub employee: String,
    /// The version of that employee it was made from (`employee_revisions`); `None` for members
    /// of runs from before employees had a history.
    pub employee_version: Option<i64>,
    /// Whether the employee may propose digital employees, as it was when the run started: a chat
    /// with such a member gets `propose_employees`.
    pub propose_employees: bool,
}

impl Sessions {
    /// An employee as a run member: its agent, model, controls, standing instructions and the library
    /// pinned for the run. The id is the lead's fixed `lead` when `lead` is set, otherwise the
    /// employee's id; a team renames the instances of an employee with several clones.
    // @project-doc docs/domains/20261031-agents_and_employees.md#member_snapshot
    pub fn employee_member(
        &self,
        employee: &Employee,
        library: &[janus_library::Resource],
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
    pub fn bundle_members(
        &self,
        dirs: &janus_base::layout::RecordDirs,
        members: &[Member],
        lang: janus_base::lang::Lang,
    ) -> Result<()> {
        let uses = self.k.db.skill_uses()?.into_iter().map(|(id, (n, _))| (id, n)).collect();
        for m in members {
            janus_library::bundle(&self.library.store_dir(), m.kind, &m.resources, &uses, &dirs.bundle(&m.id), lang)?;
        }
        Ok(())
    }

    /// Snapshot the environment into the run's members. The lead keeps the fixed member id "lead";
    /// a collaborator employee with `clones > 1` expands into multiple independent members that all
    /// record the same `employee`. A member's id is never a word the log uses for someone else
    /// (`Actor::RESERVED`): an employee whose id is one (named User, say) is `<id>-employee`.
    pub fn members_for(&self, team: &Team) -> Result<(PathBuf, Vec<Member>)> {
        let member_id = |employee: &str| {
            if Actor::RESERVED.contains(&employee) { format!("{employee}-employee") } else { employee.to_string() }
        };
        let mut reserved: std::collections::HashSet<String> = Actor::RESERVED.iter().map(|w| w.to_string()).collect();
        for m in &team.members {
            if m.employee != team.lead && m.clones() <= 1 {
                reserved.insert(member_id(&m.employee));
            }
        }
        let mut members = vec![];
        // The library as it is now, pinned for every member: every item is for every digital
        // employee. Values are read when a session opens.
        let library = self.library.items()?;
        for m in &team.members {
            let employee =
                self.k.db.get::<Employee>(&m.employee)?.ok_or_else(|| anyhow!("数字员工 {} 已被删除", m.employee))?;
            let lead = m.employee == team.lead;
            if lead && !employee.lead {
                bail!("数字员工「{}」没有开启「可以担任负责人」，请在团队设置里换一个负责人", employee.name);
            }
            if lead {
                self.library.check_lead_runtime(&employee.name, &employee.agent)?;
            }
            let base = self.employee_member(&employee, &library, lead)?;
            let clones = if lead { 1 } else { m.clones() as usize };
            let base_id = member_id(&employee.id);
            for k in 1..=clones {
                let (id, name) = if lead {
                    (Actor::Lead.to_string(), base.name.clone())
                } else if clones == 1 {
                    (base_id.clone(), base.name.clone())
                } else {
                    let mut candidate = format!("{base_id}-{k}");
                    let mut n = 2usize;
                    while !reserved.insert(candidate.clone()) {
                        candidate = format!("{base_id}-{k}-{n}");
                        n += 1;
                    }
                    (candidate, format!("{} #{k}", base.name))
                };
                members.push(Member { id, name, ..base.clone() });
            }
        }
        if !members.iter().any(|m| m.lead) {
            bail!("团队没有负责人");
        }
        Ok((PathBuf::from(&team.path), members))
    }
}

/// A team's members as a run snapshots them (`members_for`).
#[cfg(test)]
mod members_for_tests {
    use crate::Member;
    use janus_agents::testkit::test_agent;
    use janus_base::util::now_ms;
    use janus_library::team::{Team, TeamMember};
    use janus_model::record::Actor;
    use janus_store::ConfigKind;
    use serde_json::json;

    /// The runtime alone is not enough: the employee must also allow being the lead.
    #[test]
    fn only_a_employee_that_may_lead_can_be_the_team_lead() {
        let dir = janus_base::testkit::scratch::dir("team-lead");
        let sessions = crate::testkit::sessions(&dir);
        // An agent written directly: copying the user's own agent config is not the subject.
        sessions
            .k
            .db
            .put_config(
                ConfigKind::Agent,
                "codex-1",
                &test_agent("codex-1", "codex", json!({ "name": "Codex", "options": { "controls": [] } })),
                now_ms(),
            )
            .unwrap();
        let c = json!({ "id": "codex-1" });
        let can = sessions
            .library
            .save_employee(&janus_base::testkit::input(
                json!({ "id": "can-lead", "name": "负责人", "agent": c["id"], "lead": true }),
            ))
            .unwrap();
        let cannot = sessions
            .library
            .save_employee(&janus_base::testkit::input(
                json!({ "id": "cannot-lead", "name": "成员", "agent": c["id"], "lead": false }),
            ))
            .unwrap();
        let members = json!([{ "employee": can.id }, { "employee": cannot.id }]);
        let saved = sessions
            .library
            .save_team(&janus_base::testkit::input(
                json!({ "name": "W", "path": dir.to_string_lossy(), "members": members, "lead": can.id }),
            ))
            .unwrap();
        assert_eq!(saved.lead, can.id);
        let err = sessions
            .library
            .save_team(&janus_base::testkit::input(
                json!({ "name": "W2", "path": dir.to_string_lossy(), "members": members, "lead": cannot.id }),
            ))
            .unwrap_err()
            .to_string();
        assert!(err.contains("没有开启「可以担任负责人」"), "{err}");
        // A team whose lead employee loses the flag cannot start a run either.
        sessions
            .library
            .save_employee(&janus_base::testkit::input(
                json!({ "id": "can-lead", "name": "负责人", "agent": c["id"], "lead": false }),
            ))
            .unwrap();
        let err = sessions.members_for(&saved).unwrap_err().to_string();
        assert!(err.contains("没有开启「可以担任负责人」"), "{err}");

        // An Agent without /goal (Pi) never leads: the editor refuses the switch, and an employee
        // recorded with it anyway (written straight to the database) leads neither a team
        // nor a run.
        let pi = test_agent("pi-1", "pi", json!({ "name": "Pi", "options": { "controls": [] } }));
        sessions.k.db.put_config(ConfigKind::Agent, "pi-1", &pi, now_ms()).unwrap();
        let err = sessions
            .library
            .save_employee(&janus_base::testkit::input(
                json!({ "id": "pi-lead", "name": "派", "agent": "pi-1", "lead": true }),
            ))
            .unwrap_err()
            .to_string();
        assert!(err.contains("不支持 /goal"), "{err}");
        let member = sessions
            .library
            .save_employee(&janus_base::testkit::input(
                json!({ "id": "pi-lead", "name": "派", "agent": "pi-1", "lead": false }),
            ))
            .unwrap();
        sessions.k.db.put(&janus_library::employee::Employee { lead: true, ..member }, now_ms()).unwrap();
        let members = json!([{ "employee": "pi-lead" }, { "employee": cannot.id }]);
        let err = sessions
            .library
            .save_team(&janus_base::testkit::input(
                json!({ "name": "W3", "path": dir.to_string_lossy(), "members": members, "lead": "pi-lead" }),
            ))
            .unwrap_err()
            .to_string();
        assert!(err.contains("不支持 /goal"), "{err}");
        let team = Team {
            lead: "pi-lead".into(),
            members: vec![
                TeamMember { employee: "pi-lead".into(), clones: None },
                TeamMember { employee: cannot.id.clone(), clones: None },
            ],
            ..saved
        };
        let err = sessions.members_for(&team).unwrap_err().to_string();
        assert!(err.contains("不支持 /goal"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn collaborator_clones_expand_with_shared_employee_and_avoid_id_collisions() {
        let dir = janus_base::testkit::scratch::dir("team-clones");
        let sessions = crate::testkit::sessions(&dir);
        sessions
            .k
            .db
            .put_config(
                ConfigKind::Agent,
                "codex-1",
                &test_agent("codex-1", "codex", json!({ "name": "Codex", "options": { "controls": [] } })),
                now_ms(),
            )
            .unwrap();
        sessions
            .library
            .save_employee(&janus_base::testkit::input(
                json!({ "id": "lead-r", "name": "PMO", "agent": "codex-1", "lead": true }),
            ))
            .unwrap();
        sessions
            .library
            .save_employee(&janus_base::testkit::input(json!({ "id": "dev", "name": "研发", "agent": "codex-1" })))
            .unwrap();
        sessions
            .library
            .save_employee(&janus_base::testkit::input(json!({ "id": "dev-1", "name": "专员", "agent": "codex-1" })))
            .unwrap();
        let team = sessions
            .library.save_team(&janus_base::testkit::input(json!({
                "name": "W", "path": dir.to_string_lossy(), "lead": "lead-r",
                "members": [{ "employee": "lead-r", "clones": 4 }, { "employee": "dev", "clones": 3 }, { "employee": "dev-1" }]
            })))
            .unwrap();
        assert!(team.members[0].clones.is_none(), "lead never stores >1 clones");
        assert_eq!(team.members[1].clones, Some(3));
        let (_, members) = sessions.members_for(&team).unwrap();
        let ids: Vec<&str> = members.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["lead", "dev-1-2", "dev-2", "dev-3", "dev-1"]);
        let devs: Vec<&Member> = members.iter().filter(|m| m.employee == "dev").collect();
        assert_eq!(devs.len(), 3);
        assert_eq!(devs[0].name, "研发 #1");
        assert!(members.iter().all(|m| m.employee_version == Some(1)), "a member records the version it was made from");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A digital employee whose id is a word the log uses for someone else (saved as `user`, or
    /// `janus`) is a member under another id: what it does is never read as the person's or
    /// Janus's.
    #[test]
    fn a_member_never_takes_a_word_the_log_uses_for_someone_else() {
        let dir = janus_base::testkit::scratch::dir("team-reserved");
        let sessions = crate::testkit::sessions(&dir);
        sessions
            .k
            .db
            .put_config(
                ConfigKind::Agent,
                "codex-1",
                &test_agent("codex-1", "codex", json!({ "name": "Codex", "options": { "controls": [] } })),
                now_ms(),
            )
            .unwrap();
        for (id, lead) in [("lead", true), ("user", false), ("janus", false), ("steward", false)] {
            sessions
                .library
                .save_employee(&janus_base::testkit::input(
                    json!({ "id": id, "name": id, "agent": "codex-1", "lead": lead }),
                ))
                .unwrap();
        }
        let team = sessions
            .library.save_team(&janus_base::testkit::input(json!({
                "name": "W", "path": dir.to_string_lossy(), "lead": "lead",
                "members": [{ "employee": "lead" }, { "employee": "user" }, { "employee": "janus", "clones": 2 }, { "employee": "steward" }]
            })))
            .unwrap();
        let (_, members) = sessions.members_for(&team).unwrap();
        let ids: Vec<&str> = members.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["lead", "user-employee", "janus-employee-1", "janus-employee-2", "steward-employee"]);
        assert!(ids.iter().skip(1).all(|id| matches!(Actor::of(id), Actor::Member(_))));

        // A new digital employee from a name that is one of those words gets another id.
        let made = sessions
            .library
            .new_employees(
                [janus_model::employee::file::EmployeeFile {
                    name: "User".into(),
                    prompt: "你是用户研究员。".into(),
                    ..Default::default()
                }],
                "",
            )
            .unwrap();
        assert_eq!(made[0].id, "user-2");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
