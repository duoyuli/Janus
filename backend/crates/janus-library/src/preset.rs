//! Teams as the library knows them: the presets the person named, which any project can use; and
//! who a piece of work goes to (`Who`), looked up and checked: a person with their Agent, or a team
//! with a lead who can lead. What a team does is above (`janus-runs`), and so are the members a run
//! makes of one (`members_for`, at the session layer).

use crate::Library;
use crate::employee::Employee;
use crate::loops::{LoopDef, kept_by_a_loop};
use crate::project::Project;
use anyhow::{Result, anyhow, bail};
use janus_agents::AgentPhase;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::{check_id, new_id, now_ms};
use janus_kernel::records::chats::ChatsDb;
use janus_model::who::{MAX_CLONES, One, Seat, Team, Who};
use janus_store::{ConfigKind, Setting};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// A team the person named (`configs` kind `preset`), for any project to use.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub lead: One,
    pub seats: Vec<Seat>,
}

impl Setting for Preset {
    const KIND: ConfigKind = ConfigKind::Preset;
    fn id(&self) -> &str {
        &self.id
    }
}

impl Preset {
    /// Its people, as a team that remembers it.
    pub fn team(&self) -> Team {
        Team { lead: self.lead.clone(), seats: self.seats.clone(), preset: Some(self.id.clone()) }
    }
}

/// A preset as the editor sends it (`POST /api/setup/presets`); an empty `id` makes a new one.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct PresetInput {
    pub id: String,
    pub name: String,
    pub lead: One,
    pub seats: Vec<Seat>,
}

/// Who a piece of work goes to, looked up: one person, or the people of a team.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Crew {
    One(One),
    Team(Team),
}

impl Crew {
    /// Everyone in it, the lead of a team first.
    pub fn people(&self) -> Vec<One> {
        match self {
            Crew::One(one) => vec![one.clone()],
            Crew::Team(team) => team.people().map(|s| s.who.clone()).collect(),
        }
    }
}

impl Library {
    pub fn presets(&self) -> Result<Vec<Preset>> {
        self.k.db.list::<Preset>()
    }

    pub fn find_preset(&self, id: &str) -> Result<Option<Preset>> {
        self.k.db.get::<Preset>(id)
    }

    pub fn preset(&self, id: &str) -> Result<Preset> {
        self.find_preset(id)?.ok_or_else(|| anyhow!("团队预设 {id} 不存在"))
    }

    /// Save a preset, new or changed, and tell the app.
    // @project-doc docs/domains/20261031-agents_and_employees.md#teams
    pub fn save_preset(&self, input: &PresetInput) -> Result<Preset> {
        let name = input.name.trim();
        if name.is_empty() {
            bail!("给团队起个名字");
        }
        let id = match input.id.as_str() {
            "" => new_id("p"),
            id => {
                check_id(id)?;
                id.to_string()
            }
        };
        let _one_at_a_time = self.placing();
        let team = self.checked_team(&Team { lead: input.lead.clone(), seats: input.seats.clone(), preset: None })?;
        let preset = Preset { id, name: name.to_string(), lead: team.lead, seats: team.seats };
        self.k.db.put(&preset, now_ms())?;
        let _ = self.k.changes.send(janus_kernel::Change::Projects);
        Ok(preset)
    }

    /// Delete a preset, unless a project's work goes to it by default or a Loop hands it what it
    /// finds: the person gives that someone else first. The runs it did keep its name.
    pub fn delete_preset(&self, id: &str) -> Result<()> {
        if let Some(p) = self.projects_and_to_come()?.into_iter().find(|p| p.who == Who::Preset(id.to_string())) {
            bail!("项目「{}」默认用它，先给项目换一个", p.name);
        }
        let handed = |def: &LoopDef| matches!(&def.to, Some(Who::Preset(p)) if p == id);
        if let Some(why) = kept_by_a_loop(&self.loop_defs()?, &self.projects()?, handed) {
            bail!(why);
        }
        self.k.db.delete_config(ConfigKind::Preset, id)?;
        let _ = self.k.changes.send(janus_kernel::Change::Projects);
        Ok(())
    }

    /// Who `who` is now: the person, or the team's people (a preset's as it is saved now).
    pub fn crew(&self, who: &Who) -> Result<Crew> {
        Ok(match who {
            Who::Employee(id) => Crew::One(One::Employee(id.clone())),
            Who::Agent(id) => Crew::One(One::Agent(id.clone())),
            Who::Preset(id) => Crew::Team(self.preset(id)?.team()),
            Who::Team(team) => Crew::Team(team.clone()),
        })
    }

    /// `who` as it can be started or kept: everyone in it is there, and a team is a team
    /// (`checked_team`).
    pub fn checked_who(&self, who: &Who) -> Result<Who> {
        match who {
            Who::Employee(id) => drop(self.person(&One::Employee(id.clone()))?),
            Who::Agent(id) => drop(self.person(&One::Agent(id.clone()))?),
            Who::Preset(id) => drop(self.preset(id)?),
            Who::Team(team) => return Ok(Who::Team(self.checked_team(team)?)),
        }
        Ok(who.clone())
    }

    /// `team` with everyone in it looked up, each once, the lead with one session; an error when it
    /// has no lead who can lead, or no one but the lead.
    pub fn checked_team(&self, team: &Team) -> Result<Team> {
        let mut seats: Vec<Seat> = vec![];
        for seat in &team.seats {
            self.person(&seat.who)?;
            if seats.iter().any(|s| s.who == seat.who) {
                bail!("同一个人只要放一次，想同时开几个就加分身");
            }
            let clones = if seat.who == team.lead { 1 } else { seat.clones.clamp(1, MAX_CLONES) };
            seats.push(Seat { who: seat.who.clone(), clones, job: seat.job.trim().to_string() });
        }
        if !seats.iter().any(|s| s.who == team.lead) {
            bail!("请从成员中选择一个负责人");
        }
        if let Some(why) = self.cannot_lead(&team.lead)? {
            bail!(why);
        }
        if seats.len() < 2 {
            bail!("除了负责人，至少还需要一名成员");
        }
        let preset = match &team.preset {
            Some(id) => self.find_preset(id)?.map(|p| p.id),
            None => None,
        };
        Ok(Team { lead: team.lead.clone(), seats, preset })
    }

    /// Why `one` cannot lead a team; `None` when it can: a digital employee marked to lead, on an
    /// Agent that runs `/goal`, or such an Agent itself.
    // @project-doc docs/domains/20261031-agents_and_employees.md#lead_capable
    pub fn cannot_lead(&self, one: &One) -> Result<Option<String>> {
        let person = self.person(one)?;
        if one.employee().is_some() && !person.lead {
            return Ok(Some(format!("数字员工「{}」没有开启「可以担任负责人」", person.name)));
        }
        if person.agent.is_empty() {
            return Ok(Some(format!("负责人「{}」还没有绑定 Agent", person.name)));
        }
        if !self.agents.agent(&person.agent)?.kind.profile().can_lead() {
            return Ok(Some(match one {
                One::Agent(_) => format!("「{}」不支持 /goal，不能担任负责人", person.name),
                One::Employee(_) => {
                    format!("数字员工「{}」的 Agent 不支持 /goal，不能担任负责人", person.name)
                }
            }));
        }
        Ok(None)
    }

    /// The person `one` is, for work to be given to: the digital employee, unless it is archived, or the Agent itself as an employee named after it
    /// with no id, instructions, model or controls of its own, so it runs on the Agent's defaults.
    // @project-doc docs/domains/20261120-chats.md#chat_model
    pub fn person(&self, one: &One) -> Result<Employee> {
        match one {
            One::Employee(id) => {
                let employee = self.employee(id)?;
                if employee.archived() {
                    bail!("数字员工「{}」已归档，先恢复再用", employee.name);
                }
                Ok(employee)
            }
            One::Agent(id) => {
                let agent = self.agents.agent(id)?;
                Ok(Employee { name: agent.name, agent: agent.id, session: json!({}), ..Employee::default() })
            }
        }
    }

    /// What `who` is called: the person's name, the preset's (said to be changed when this team has
    /// other people), or a team put together. Someone deleted since is called by their id.
    pub fn who_name(&self, who: &Who, lang: Lang) -> Result<String> {
        let ad_hoc = || lang.pick("临时队伍", "One-off team").to_string();
        Ok(match who {
            Who::Employee(id) => self.employee(id).map_or_else(|_| id.clone(), |e| e.name),
            Who::Agent(id) => self.person(&One::Agent(id.clone())).map_or_else(|_| id.clone(), |p| p.name),
            Who::Preset(id) => self.find_preset(id)?.map_or_else(ad_hoc, |p| p.name),
            Who::Team(team) => match &team.preset {
                None => ad_hoc(),
                Some(id) => match self.find_preset(id)? {
                    None => ad_hoc(),
                    Some(p) if p.team().same_people(team) => p.name,
                    Some(p) => tr!(lang, "{}（改过）", "{} (changed)", p.name),
                },
            },
        })
    }

    /// Who a temporary chat is with unless someone is named: the Agent the person chatted with
    /// last, else the first Agent that passed its check; `None` when none did.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#start_draft
    pub fn temporary_who(&self) -> Result<Option<One>> {
        let works: Vec<String> =
            self.agents.agents()?.into_iter().filter(|a| a.phase == AgentPhase::Ok).map(|a| a.agent.id).collect();
        let last = self.k.db.last_chat_agent()?.filter(|id| works.contains(id));
        Ok(last.or_else(|| works.into_iter().next()).map(One::Agent))
    }

    /// Who a new project's work goes to unless the person picks: the first team preset, else
    /// whoever a temporary chat is with.
    pub fn new_project_who(&self) -> Result<Option<Who>> {
        Ok(match self.presets()?.into_iter().next() {
            Some(preset) => Some(Who::Preset(preset.id)),
            None => self.temporary_who()?.map(Who::from),
        })
    }

    /// Where digital employee or Agent `one` is used, in words, for the refusal to take it away:
    /// the presets it is in, the projects whose work goes to it or whose memory it consolidates, the
    /// Loops it watches in or that hand it what they find.
    pub fn used_by(&self, one: &One) -> Result<Option<String>> {
        Ok(used_in(one, &self.presets()?, &self.projects_and_to_come()?, &self.loop_defs()?))
    }
}

/// `Library::used_by` among `presets`, `projects` and `loops`.
pub(crate) fn used_in(one: &One, presets: &[Preset], projects: &[Project], loops: &[LoopDef]) -> Option<String> {
    if let Some(p) = presets.iter().find(|p| p.team().has(one)) {
        return Some(format!("团队预设「{}」里还有它，先从预设里换掉", p.name));
    }
    if let Some(p) = projects.iter().find(|p| p.has(one)) {
        return Some(format!("项目「{}」还在用它，先给项目换一个", p.name));
    }
    kept_by_a_loop(loops, projects, |def| def.needs(one))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{library, people};
    use janus_agents::testkit::test_agent;
    use serde_json::Value;

    fn team(v: Value) -> Team {
        serde_json::from_value(v).unwrap()
    }

    /// A temporary chat is with an Agent that can work: never one whose check has not passed. A new
    /// project starts with the first preset there is, else the same.
    #[test]
    fn work_nobody_was_named_for_goes_to_someone_who_can() {
        let app = library(&janus_base::testkit::scratch::dir("default-who"));
        let put = |id: &str, status: &str| {
            let agent = test_agent(id, "codex", json!({ "status": status }));
            app.k.db.put_config(ConfigKind::Agent, id, &agent, now_ms()).unwrap();
        };
        for agent in app.agents.agents().unwrap() {
            put(&agent.agent.id, "error");
        }
        assert_eq!((app.temporary_who().unwrap(), app.new_project_who().unwrap()), (None, None));
        put("cx", "ok");
        assert_eq!(app.temporary_who().unwrap(), Some(One::Agent("cx".into())));
        assert_eq!(app.new_project_who().unwrap(), Some(Who::Agent("cx".into())));
        people(&app, &[("pm", true), ("dev", false)]);
        let seats = json!([{ "employee": "pm" }, { "employee": "dev" }]);
        let preset = json!({ "name": "队", "lead": { "employee": "pm" }, "seats": seats });
        let preset = app.save_preset(&janus_base::testkit::input(preset)).unwrap();
        assert_eq!(app.new_project_who().unwrap(), Some(Who::Preset(preset.id)));
    }

    /// A team has a lead who can lead, someone else, and each person once; the lead has one session
    /// and the others at most `MAX_CLONES`. An Agent itself may be in it, and lead when it runs
    /// `/goal`.
    #[test]
    fn a_team_is_checked_where_it_is_kept_or_started() {
        let dir = janus_base::testkit::scratch::dir("team-checked");
        let app = library(&dir);
        people(&app, &[("pm", true), ("dev", false)]);
        let pi = test_agent("pi-1", "pi", json!({ "name": "Pi", "options": { "controls": [] } }));
        app.k.db.put_config(ConfigKind::Agent, "pi-1", &pi, now_ms()).unwrap();
        let ok = team(json!({ "lead": { "employee": "pm" }, "seats": [
            { "employee": "pm", "clones": 4 }, { "employee": "dev", "clones": 99 }, { "agent": "pi-1", "job": " 查资料 " },
        ] }));
        let checked = app.checked_team(&ok).unwrap();
        assert_eq!(checked.seats.iter().map(|s| s.clones).collect::<Vec<_>>(), [1, MAX_CLONES, 1]);
        assert_eq!(checked.seats[2].job, "查资料");
        let by_agent =
            team(json!({ "lead": { "agent": "codex-1" }, "seats": [{ "agent": "codex-1" }, { "employee": "dev" }] }));
        assert!(app.checked_team(&by_agent).is_ok(), "an Agent that runs /goal leads");
        for (bad, why) in [
            (
                json!({ "lead": { "employee": "dev" }, "seats": [{ "employee": "pm" }, { "employee": "dev" }] }),
                "没有开启",
            ),
            (
                json!({ "lead": { "agent": "pi-1" }, "seats": [{ "agent": "pi-1" }, { "employee": "dev" }] }),
                "不支持 /goal",
            ),
            (json!({ "lead": { "employee": "pm" }, "seats": [{ "employee": "dev" }] }), "选择一个负责人"),
            (json!({ "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }] }), "至少还需要一名成员"),
            (
                json!({ "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }, { "employee": "dev" }, { "employee": "dev" }] }),
                "只要放一次",
            ),
            (json!({ "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }, { "employee": "gone" }] }), "gone"),
        ] {
            let err = app.checked_team(&team(bad)).unwrap_err().to_string();
            assert!(err.contains(why), "{why}: {err}");
        }
    }

    /// A preset is known by its name wherever its people are the same, by its name and that it was
    /// changed where they are not; it stays while a project's work goes to it, and so does everyone in it.
    #[test]
    fn a_preset_names_its_team_until_someone_else_is_in_it() {
        let dir = janus_base::testkit::scratch::dir("preset-names");
        let app = library(&dir);
        people(&app, &[("pm", true), ("dev", false), ("qa", false)]);
        let seats = json!([{ "employee": "pm" }, { "employee": "dev" }]);
        let input = json!({ "name": "研发", "lead": { "employee": "pm" }, "seats": seats });
        let preset = app.save_preset(&janus_base::testkit::input(input)).unwrap();
        let name = |who: &Who| app.who_name(who, Lang::Zh).unwrap();
        let mut same = preset.team();
        same.seats.reverse();
        assert_eq!(name(&Who::Preset(preset.id.clone())), "研发");
        assert_eq!(name(&Who::Team(same.clone())), "研发");
        same.seats.push(Seat { who: One::Employee("qa".into()), clones: 1, job: String::new() });
        assert_eq!(name(&Who::Team(same.clone())), "研发（改过）");
        assert_eq!(name(&Who::Team(Team { preset: None, ..same })), "临时队伍");
        assert_eq!(name(&Who::Employee("dev".into())), "dev");
        assert_eq!(name(&Who::Agent("codex-1".into())), "Codex");

        let project = json!({ "name": "官网", "path": dir.to_string_lossy(), "who": { "preset": preset.id } });
        let project = app.save_project(&janus_base::testkit::input(project)).unwrap();
        assert!(app.delete_preset(&preset.id).unwrap_err().to_string().contains("项目「官网」"));
        assert!(app.delete_employee("dev").unwrap_err().to_string().contains("团队预设「研发」"));
        app.delete_project(&project.id).unwrap();
        app.delete_preset(&preset.id).unwrap();
        app.delete_employee("dev").unwrap();
        assert_eq!(name(&Who::Preset(preset.id)), "临时队伍", "a deleted preset's team is one put together");
    }
}
