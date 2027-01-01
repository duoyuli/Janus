//! Who a session's agent is: the digital employee as its holder was created with it, made from the
//! employee and its agent (`employee_member`) with its skills copied for it (`bundle_members`); a
//! goal run's team and a Solo's one member are made the same way.

use crate::Sessions;
use anyhow::{Result, bail};
use janus_agents::kinds::AgentKind;
use janus_agents::session_options::{member_session, session_label};
use janus_base::lang::Lang;
use janus_library::employee::Employee;
use janus_library::employee::history::store::EmployeeHistoryDb;
use janus_library::store::LibraryDb;
use janus_model::employee::fixed::Fixed;
use janus_model::record::Actor;
use janus_model::who::{MAX_CLONES, One, Seat, Team};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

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
    /// Model and reasoning effort chosen on the employee; applied with session/set_config_option.
    pub model: String,
    pub effort: String,
    /// Session controls the employee chose from what its agent declares (permission mode, plan, ...),
    /// by control id. Applied to every session this member opens.
    pub session: Value,
    /// The `session` its chat began with, once the chat was switched to another mode: what the next chat with
    /// the same Agent begins with. `None` while it is as it began.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub began: Option<Value>,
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
    /// Which of those that always stay the employee is: a chat with the recruiter gets
    /// `propose_employees`, one with the project hub in a project `dispatch`. `None` for anyone else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<Fixed>,
    /// The Agent it is in the team as, for an Agent itself: `agent` is what it runs on now, which
    /// may be another (`Sessions::settle_quota`). `None` for a digital employee.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_agent: Option<String>,
    /// It left the goal run's team (`Sessions::recrew`): kept for what it did, with nothing more to do.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left: bool,
}

impl Member {
    /// Whether it is `one`, or one of its clones.
    pub fn is(&self, one: &One) -> bool {
        match one {
            One::Employee(id) => self.employee == *id,
            One::Agent(id) => self.own_agent.as_ref() == Some(id),
        }
    }

    /// What it is called without the number that tells it from its other clones (`开发 #2`).
    /// `names` are the ones whoever it was made from had: a number in one of those is theirs.
    fn own_name(&self, names: &[String]) -> &str {
        match self.name.rsplit_once(" #") {
            Some((name, n)) if n.parse::<usize>().is_ok() && !names.contains(&self.name) => name,
            _ => &self.name,
        }
    }
}

impl Sessions {
    /// An employee as a run member: its agent, model, controls, standing instructions and the library
    /// pinned for the run. The id is the lead's fixed `lead` when `lead` is set, otherwise the
    /// employee's id; a project renames the instances of an employee with several clones.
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
            model: employee.model.clone(),
            effort: employee.effort.clone(),
            session,
            began: None,
            permission,
            kind: agent.kind,
            prompt: agent.prompt.clone(),
            employee_prompt: employee.prompt.clone(),
            resources: library.to_vec(),
            employee: employee.id.clone(),
            employee_version: self.k.db.employee_version(&employee.id)?,
            agent_name: agent.name,
            fixed: employee.fixed(),
            own_agent: employee.id.is_empty().then(|| agent_id.into()),
            left: false,
        })
    }

    /// How many sessions used each skill so far, by its id.
    fn skill_counts(&self) -> Result<HashMap<String, u64>> {
        Ok(self.k.db.skill_uses()?.into_iter().map(|(id, (n, _))| (id, n)).collect())
    }

    /// Copy each member's skills into its bundle, so later edits to the library do not change
    /// the run and no agent reads the library itself.
    pub fn bundle_members(&self, dirs: &janus_base::layout::RecordDirs, members: &[Member], lang: Lang) -> Result<()> {
        let uses = self.skill_counts()?;
        for m in members {
            janus_library::bundle(&self.library.store_dir(), m.kind, &m.resources, &uses, &dirs.bundle(&m.id), lang)?;
        }
        Ok(())
    }

    /// Lay the skills members `moved` already have out as the Agents they are on now read them, as
    /// they were when the record began, whatever the library did to them since.
    pub(crate) fn rebundle_members(
        &self,
        dirs: &janus_base::layout::RecordDirs,
        moved: &[Member],
        lang: Lang,
    ) -> Result<()> {
        let uses = self.skill_counts()?;
        for m in moved {
            janus_library::rebundle(&self.library.store_dir(), m.kind, &m.resources, &uses, &dirs.bundle(&m.id), lang)?;
        }
        Ok(())
    }

    /// The members of `team`, when each one's agent can run now (`members_for`).
    pub fn startable_members(&self, team: &Team, lang: Lang) -> Result<Vec<Member>> {
        self.startable(self.members_for(team, lang)?)
    }

    /// `members`, when each one's agent can run now.
    pub(crate) fn startable(&self, members: Vec<Member>) -> Result<Vec<Member>> {
        for m in &members {
            self.spec_for(&m.agent)?;
        }
        Ok(members)
    }

    /// The members of a goal run in `lang` that `team` works on: everyone in it as they are now, the lead first.
    /// The lead keeps the fixed member id "lead"; a collaborator with several clones becomes as many
    /// members that all record the same `employee`. An Agent itself is a member with no
    /// instructions of its own, whose duty is what it is there for this time (`Seat::job`). A
    /// member's id is never a word the log uses for someone else (`Actor::RESERVED`), nor another
    /// member's: one that would be is `<id>-employee` or `<id>-agent`.
    // @project-doc docs/domains/20261031-agents_and_employees.md#member_snapshot
    pub fn members_for(&self, team: &Team, lang: Lang) -> Result<Vec<Member>> {
        if let Some(why) = self.library.cannot_lead(&team.lead, lang)? {
            bail!(why);
        }
        self.newcomers(team, &[], lang)
    }

    /// The members `team` has places for beyond those of `now` still in it, each a digital employee
    /// or Agent as it is today, called as the run, which is in `lang`, calls them already if it does.
    /// Their ids are nobody else's in `now`, those who left included: only the same person comes
    /// back under the id they had.
    pub(crate) fn newcomers(&self, team: &Team, now: &[Member], lang: Lang) -> Result<Vec<Member>> {
        let mut taken: HashSet<String> = Actor::RESERVED.iter().map(|w| w.to_string()).collect();
        let others = |id: &str, who: &One| now.iter().any(|m| m.id == id && !m.is(who));
        // An id for each: as it is unless it is taken, by a word of the log or someone before it.
        let mut own_id = |who: &One| {
            let kind = match who {
                One::Employee(_) => "employee",
                One::Agent(_) => "agent",
            };
            let mut id = who.id().to_string();
            while others(&id, who) || !taken.insert(id.clone()) {
                id = format!("{id}-{kind}");
            }
            id
        };
        let seats: Vec<(&Seat, String)> =
            team.people().map(|s| (s, if s.who == team.lead { String::new() } else { own_id(&s.who) })).collect();
        // The library as it is now, pinned for every member: every item is for everyone. Values are
        // read when a session opens.
        let library = self.library.items()?;
        let mut members = vec![];
        for (seat, base_id) in seats {
            let lead = seat.who == team.lead;
            let clones = if lead { 1 } else { seat.clones.clamp(1, MAX_CLONES) } as usize;
            let here: Vec<&Member> = now.iter().filter(|m| !m.left && m.is(&seat.who)).collect();
            if here.len() >= clones {
                continue;
            }
            let mut person = self.library.person_in(&seat.who, lang)?;
            if let Some(known) = now.iter().find(|m| m.is(&seat.who)) {
                let names = match &seat.who {
                    One::Employee(id) => self.library.names_at(id, known.employee_version)?,
                    One::Agent(_) => vec![person.name.clone()],
                };
                person.name = known.own_name(&names).to_string();
            }
            if person.duty.is_empty() {
                person.duty = seat.job.clone();
            }
            let base = self.employee_member(&person, &library, lead)?;
            if lead || clones == 1 {
                let id = if lead { Actor::Lead.to_string() } else { base_id };
                members.push(Member { id, ..base });
                continue;
            }
            // The numbers nobody has: one who was alone until now is the first.
            let numbered = |k: usize| format!("{} #{k}", base.name);
            let free = (1..)
                .filter(|&k| !here.iter().any(|m| m.name == numbered(k) || k == 1 && m.name == base.name))
                .take(clones - here.len());
            for k in free {
                let mut id = format!("{base_id}-{k}");
                let mut n = 2usize;
                while others(&id, &seat.who) || here.iter().any(|m| m.id == id) || !taken.insert(id.clone()) {
                    id = format!("{base_id}-{k}-{n}");
                    n += 1;
                }
                members.push(Member { id, name: numbered(k), ..base.clone() });
            }
        }
        Ok(members)
    }
}

/// A team's members as a run snapshots them (`members_for`).
#[cfg(test)]
mod members_for_tests {
    use crate::Member;
    use janus_agents::kinds::AgentKind;
    use janus_agents::testkit::test_agent;
    use janus_base::lang::Lang;
    use janus_base::util::now_ms;
    use janus_library::testkit::people;
    use janus_model::record::Actor;
    use janus_model::who::Team;
    use janus_store::ConfigKind;
    use serde_json::{Value, json};

    fn team(lead: Value, seats: Value) -> Team {
        serde_json::from_value(json!({ "lead": lead, "seats": seats })).unwrap()
    }

    /// The Agent alone is not enough: a digital employee must also be marked to lead, and one whose
    /// mark was taken off since, or whose Agent is of a kind that cannot lead, starts no run.
    #[test]
    fn a_run_starts_only_under_a_lead_who_may_lead() {
        let dir = janus_base::testkit::scratch::dir("members-lead");
        let sessions = crate::testkit::sessions(&dir);
        people(&sessions.library, &[("pm", true), ("dev", false)]);
        let of = |id: &str| team(json!({ "employee": id }), json!([{ "employee": "pm" }, { "employee": "dev" }]));
        assert_eq!(sessions.members_for(&of("pm"), Lang::Zh).unwrap()[0].id, "lead");
        let refused = |id: &str| sessions.members_for(&of(id), Lang::Zh).unwrap_err().to_string();
        assert!(refused("dev").contains("没有开启「可以担任负责人」"), "{}", refused("dev"));

        // Every kind either leads or is refused: saving refuses the mark, and an employee recorded
        // with it anyway (written straight to the database) leads no run, but still works in one.
        for kind in AgentKind::ALL {
            let (id, name) = (kind.as_str(), kind.profile().name());
            let agent = test_agent(id, id, json!({ "name": id, "options": { "controls": [] } }));
            sessions.k.db.put_config(ConfigKind::Agent, id, &agent, now_ms()).unwrap();
            let save = |lead: bool| {
                let input = json!({ "id": "pm", "name": "派", "agent": id, "lead": lead });
                sessions.library.save_employee(&janus_base::testkit::input(input))
            };
            if matches!(kind, AgentKind::Codex | AgentKind::Claude) {
                save(true).unwrap();
                assert_eq!(sessions.members_for(&of("pm"), Lang::Zh).unwrap()[0].id, "lead", "{name} leads");
                continue;
            }
            let why = format!("{name}，不能担任负责人");
            let said = save(true).unwrap_err().to_string();
            assert!(said.contains(&why) && said.contains("换成 Codex 或 Claude Code"), "{said}");
            let pm = save(false).unwrap();
            sessions.k.db.put(&janus_library::employee::Employee { lead: true, ..pm }, now_ms()).unwrap();
            assert!(refused("pm").contains(&why), "{}", refused("pm"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Clones are members of their own that record the same employee, under ids no one else has;
    /// the lead comes first and once. An Agent itself is a member with no instructions, there for
    /// what this team has it for.
    #[test]
    fn everyone_in_the_team_is_a_member_under_an_id_of_their_own() {
        let dir = janus_base::testkit::scratch::dir("members-clones");
        let sessions = crate::testkit::sessions(&dir);
        people(&sessions.library, &[("lead-r", true), ("dev", false), ("dev-1", false), ("codex-1", false)]);
        let members = sessions
            .members_for(&team(
                json!({ "employee": "lead-r" }),
                json!([
                    { "employee": "dev", "clones": 3 }, { "employee": "lead-r", "clones": 4 }, { "employee": "dev-1" },
                    { "employee": "codex-1" }, { "agent": "codex-1", "job": "写测试" },
                ]),
            ), Lang::Zh)
            .unwrap();
        let ids: Vec<&str> = members.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["lead", "dev-1-2", "dev-2", "dev-3", "dev-1", "codex-1", "codex-1-agent"]);
        let devs: Vec<&Member> = members.iter().filter(|m| m.employee == "dev").collect();
        assert_eq!((devs.len(), devs[0].name.as_str()), (3, "dev #1"));
        let agent = members.last().unwrap();
        assert_eq!(
            (agent.name.as_str(), agent.duty.as_str(), agent.employee.as_str(), agent.employee_prompt.as_str()),
            ("Codex", "写测试", "", "")
        );
        assert_eq!(agent.employee_version, None);
        assert!(members[..6].iter().all(|m| m.employee_version == Some(1)), "the version each was made from");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A digital employee whose id is a word the log uses for someone else (saved as `user`, or
    /// `janus`) is a member under another id: what it does is never read as the person's or
    /// Janus's.
    #[test]
    fn a_member_never_takes_a_word_the_log_uses_for_someone_else() {
        let dir = janus_base::testkit::scratch::dir("members-reserved");
        let sessions = crate::testkit::sessions(&dir);
        people(&sessions.library, &[("lead", true), ("user", false), ("janus", false), ("steward", false)]);
        let members = sessions
            .members_for(
                &team(
                    json!({ "employee": "lead" }),
                    json!([
                        { "employee": "lead" }, { "employee": "user" }, { "employee": "janus", "clones": 2 },
                        { "employee": "steward" },
                    ]),
                ),
                Lang::Zh,
            )
            .unwrap();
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
