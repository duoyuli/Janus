//! Teams as the library knows them: the presets the person named, which any project can use; and
//! who a piece of work goes to (`Who`), looked up and checked: a person with their Agent, or a team
//! with a lead who can lead. What a team does is above (`janus-runs`), and so are the members a run
//! makes of one (`members_for`, at the session layer).

use crate::Library;
use crate::employee::Employee;
use crate::employee::fixed::not_in_a_team;
use crate::project::Project;
use anyhow::{Result, anyhow, bail};
use janus_agents::AgentPhase;
use janus_agents::kinds::AgentKind;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::{check_id, new_id, now_ms};
use janus_base::zh;
use janus_kernel::records::chats::ChatsDb;
use janus_kernel::records::give_waiting_runs_in;
use janus_model::who::{JustAgent, MAX_CLONES, One, Seat, Team, Who};
use janus_store::{ConfigKind, Db, Setting};
use serde::{Deserialize, Serialize};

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
        let team =
            self.checked_team(&Team { lead: input.lead.clone(), seats: input.seats.clone(), preset: None }, |_| false)?;
        let preset = Preset { id, name: name.to_string(), lead: team.lead, seats: team.seats };
        self.k.db.put(&preset, now_ms())?;
        let _ = self.k.changes.send(janus_kernel::Change::Projects);
        Ok(preset)
    }

    /// Delete a preset. A run that waits to start with it goes to the same people from now on, as a team put
    /// together, in the same write: nothing names a preset that is gone. The runs it did keep its name.
    pub fn delete_preset(&self, id: &str) -> Result<()> {
        let was = Who::Preset(id.to_string());
        {
            // A save under way does not put the preset back where it was.
            let _one_at_a_time = self.placing();
            let mut conn = self.k.db.conn();
            let tx = conn.transaction()?;
            let Some(preset) = Db::list_in::<Preset>(&tx)?.into_iter().find(|p| p.id == id) else { return Ok(()) };
            let people = Who::Team(Team { preset: None, ..preset.team() });
            give_waiting_runs_in(&tx, &was, &people)?;
            Db::delete_config_in(&tx, ConfigKind::Preset, id)?;
            tx.commit()?;
        }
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
    /// (`checked_team`). A preset kept from before is used as it is, whoever is in it, but for a lead who
    /// cannot lead.
    pub fn checked_who(&self, who: &Who) -> Result<Who> {
        match who {
            Who::Employee(id) => drop(self.person(&One::Employee(id.clone()))?),
            Who::Agent(id) => drop(self.person(&One::Agent(id.clone()))?),
            Who::Preset(id) => {
                if let Some(why) = self.cannot_lead(&self.preset(id)?.lead, self.k.language())? {
                    bail!(why);
                }
            }
            Who::Team(team) => {
                let preset = team.preset.as_deref().map(|id| self.find_preset(id)).transpose()?.flatten();
                let unchanged = preset.is_some_and(|p| p.team().same_people(team));
                return Ok(Who::Team(self.checked_team(team, |_| unchanged)?));
            }
        }
        Ok(who.clone())
    }

    /// `team` with everyone in it looked up, each once, the lead with one session; an error when it
    /// has no lead who can lead, or no one but the lead, or when it brings in someone who chats alone
    /// (`Employee::chats_alone`): anyone but those who are `there` already.
    pub fn checked_team(&self, team: &Team, there: impl Fn(&One) -> bool) -> Result<Team> {
        let mut seats: Vec<Seat> = vec![];
        let mut alone = vec![];
        for seat in &team.seats {
            let person = self.person(&seat.who)?;
            if person.chats_alone() && !there(&seat.who) {
                alone.push(person);
            }
            if seats.iter().any(|s| s.who == seat.who) {
                bail!("同一个人只要放一次，想同时开几个就加分身");
            }
            let clones = if seat.who == team.lead { 1 } else { seat.clones.clamp(1, MAX_CLONES) };
            seats.push(Seat { who: seat.who.clone(), clones, job: seat.job.trim().to_string() });
        }
        if let Some(why) = not_in_a_team(&alone.iter().collect::<Vec<_>>(), self.k.language()) {
            bail!(why);
        }
        if !seats.iter().any(|s| s.who == team.lead) {
            bail!("请从成员中选择一个负责人");
        }
        if let Some(why) = self.cannot_lead(&team.lead, self.k.language())? {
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

    /// Why `one` cannot lead a team (`why_not_lead`); `None` when it can.
    pub fn cannot_lead(&self, one: &One, lang: Lang) -> Result<Option<String>> {
        let person = self.person(one)?;
        let kind = match person.agent.as_str() {
            "" => None,
            agent => Some(self.agents.agent(agent)?.kind),
        };
        Ok(why_not_lead(one, &person, kind, lang))
    }

    /// What `who` is called: the person's name, the preset's (said to be changed when this team has
    /// other people), or a team put together. Someone deleted since is called by their id.
    pub fn who_name(&self, who: &Who, lang: Lang) -> Result<String> {
        let ad_hoc = || lang.pick("临时队伍", "One-off team").to_string();
        Ok(match who {
            Who::Employee(id) => self.employee_in(id, lang).map_or_else(|_| id.clone(), |e| e.name),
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

    /// The Agent work goes to where nothing says otherwise, a temporary chat's and the one a new
    /// project starts with: the one the person chatted with last, else the first that passed its check;
    /// `None` when none did.
    pub fn default_agent(&self) -> Result<Option<JustAgent>> {
        let works: Vec<String> =
            self.agents.agents()?.into_iter().filter(|a| a.phase == AgentPhase::Ok).map(|a| a.agent.id).collect();
        let last = self.k.db.last_chat_agent()?.filter(|id| works.contains(id));
        Ok(last.or_else(|| works.into_iter().next()).map(|agent| JustAgent { agent }))
    }

    /// Where digital employee or Agent `one` is used, in words, for the refusal to take it away:
    /// the presets it is in, the projects whose work goes to it or whose memory it consolidates.
    pub fn used_by(&self, one: &One) -> Result<Option<String>> {
        Ok(used_in(one, &self.presets()?, &self.projects_and_to_come()?))
    }
}

/// `Library::used_by` among `presets` and `projects`.
pub(crate) fn used_in(one: &One, presets: &[Preset], projects: &[Project]) -> Option<String> {
    if let Some(p) = presets.iter().find(|p| p.team().has(one)) {
        return Some(format!("团队预设「{}」里还有它，先从预设里换掉", p.name));
    }
    let p = projects.iter().find(|p| p.has(one))?;
    Some(format!("项目「{}」还在用它，先给项目换一个", p.name))
}

/// Why `one` of a team, who is `person` on an Agent of `kind` (none bound), cannot lead it, with who can
/// instead; `None` for one who can: a digital employee marked to lead, on an Agent of a kind that can
/// (`Profile::can_lead`), or such an Agent itself. What the Agent is comes first: marked or not, nobody
/// leads on it.
pub fn why_not_lead(one: &One, person: &Employee, kind: Option<AgentKind>, lang: Lang) -> Option<String> {
    let (name, employee) = (&person.name, one.employee().is_some());
    let Some(kind) = kind.map(AgentKind::profile) else {
        return Some(tr!(lang, "负责人「{name}」还没有绑定 Agent", "The lead “{name}” has no Agent yet"));
    };
    if !kind.can_lead() {
        let (kind, leads) = (kind.name(), AgentKind::lead_names(lang));
        return Some(match (employee, lang) {
            (true, Lang::Zh) => zh!("数字员工「{name}」的 Agent 是 {kind}，不能担任负责人，可以换成 {leads}"),
            (false, Lang::Zh) => zh!("「{name}」是 {kind}，不能担任负责人，可以换成 {leads}"),
            (true, Lang::En) => format!("“{name}” is on {kind}, which can't lead. Put {leads} in charge instead"),
            (false, Lang::En) => format!("“{name}” is {kind}, which can't lead. Put {leads} in charge instead"),
        });
    }
    (employee && !person.lead).then(|| {
        tr!(
            lang,
            "数字员工「{name}」没有开启「可以担任负责人」，请换一个负责人",
            "“{name}” is not marked as able to lead. Put someone else in charge"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{library, people};
    use janus_agents::testkit::test_agent;
    use serde_json::Value;
    use serde_json::json;

    fn team(v: Value) -> Team {
        serde_json::from_value(v).unwrap()
    }

    /// Where nothing says who, work goes to an Agent that can: never one whose check has not passed,
    /// and an Agent also when there is a team to give it to.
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
        assert_eq!(app.default_agent().unwrap(), None);
        put("cx", "ok");
        let cx = Some(JustAgent { agent: "cx".into() });
        assert_eq!(app.default_agent().unwrap(), cx);
        people(&app, &[("pm", true), ("dev", false)]);
        let seats = json!([{ "employee": "pm" }, { "employee": "dev" }]);
        let preset = json!({ "name": "队", "lead": { "employee": "pm" }, "seats": seats });
        app.save_preset(&janus_base::testkit::input(preset)).unwrap();
        assert_eq!(app.default_agent().unwrap(), cx);
    }

    /// Whoever is listed in 「对话」, shipped or the person's own, is not brought into a team, kept or
    /// put together; moved to another group, one's own can be. A preset that has them from before is
    /// used as it is, and says whom to remove once it is saved again.
    #[test]
    fn those_who_chat_alone_are_not_in_a_team() {
        let dir = janus_base::testkit::scratch::dir("team-chats-alone");
        let app = library(&dir);
        people(&app, &[("pm", true), ("dev", false), ("own", true), ("old", false)]);
        let set = |id: &str, more: Value| {
            let mut e = app.k.db.get_config(ConfigKind::Employee, id).unwrap().unwrap();
            e.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            app.k.db.put_config(ConfigKind::Employee, id, &e, now_ms()).unwrap();
        };
        // Told by the default it came from, whatever group its record says.
        set("old", json!({ "group": "别处", "seed": { "id": "friend", "duty": "", "prompt": "" } }));
        let with = |ids: &[&str]| {
            let seats: Vec<Value> = ids.iter().map(|id| json!({ "employee": id })).collect();
            json!({ "id": "p", "name": "队", "lead": { "employee": ids[0] }, "seats": seats })
        };
        let save = |ids: &[&str]| app.save_preset(&janus_base::testkit::input(with(ids)));
        let start = |ids: &[&str]| app.checked_who(&Who::Team(team(with(ids))));
        for group in ["对话", "Chats"] {
            set("own", json!({ "group": group }));
            for ids in [["pm", "own"], ["own", "pm"]] {
                for err in [save(&ids).map(drop).unwrap_err(), start(&ids).map(drop).unwrap_err()] {
                    let err = err.to_string();
                    assert!(err.contains("「own」在「对话」分组里") && err.contains("换个分组"), "{err}");
                }
            }
        }
        let err = save(&["pm", "dev", "old"]).map(drop).unwrap_err().to_string();
        assert!(err.contains("「old」在「对话」分组里") && !err.contains("换个分组"), "{err}");
        assert!(app.presets().unwrap().is_empty(), "nothing was kept");
        set("own", json!({ "group": "研发" }));
        let kept = save(&["pm", "own"]).unwrap();
        start(&["pm", "own"]).unwrap();

        set("own", json!({ "group": "对话" }));
        app.checked_who(&Who::Preset(kept.id.clone())).unwrap();
        app.checked_who(&Who::Team(kept.team())).expect("as the preset has it");
        let more = Team { preset: Some(kept.id.clone()), ..team(with(&["pm", "own", "dev"])) };
        assert!(app.checked_who(&Who::Team(more)).is_err(), "put together anew");
        assert!(save(&["pm", "own"]).map(drop).unwrap_err().to_string().contains("请先移掉"));
        app.checked_who(&Who::Employee("own".into())).expect("alone as before");
    }

    /// A team has a lead who can lead, someone else, and each person once; the lead has one session
    /// and the others at most `MAX_CLONES`. An Agent itself may be in it, and lead when its kind can;
    /// one that cannot is told what it is and which kinds can.
    #[test]
    fn a_team_is_checked_where_it_is_kept_or_started() {
        let dir = janus_base::testkit::scratch::dir("team-checked");
        let app = library(&dir);
        people(&app, &[("pm", true), ("dev", false)]);
        for (id, kind) in [("pi-1", "pi"), ("oc-1", "opencode"), ("gk-1", "grok")] {
            let agent = test_agent(id, kind, json!({ "name": id, "options": { "controls": [] } }));
            app.k.db.put_config(ConfigKind::Agent, id, &agent, now_ms()).unwrap();
        }
        let ok = team(json!({ "lead": { "employee": "pm" }, "seats": [
            { "employee": "pm", "clones": 4 }, { "employee": "dev", "clones": 99 }, { "agent": "oc-1", "job": " 查资料 " },
        ] }));
        let checked = app.checked_team(&ok, |_| false).unwrap();
        assert_eq!(checked.seats.iter().map(|s| s.clones).collect::<Vec<_>>(), [1, MAX_CLONES, 1]);
        assert_eq!(checked.seats[2].job, "查资料");
        let by_agent =
            team(json!({ "lead": { "agent": "codex-1" }, "seats": [{ "agent": "codex-1" }, { "employee": "dev" }] }));
        assert!(app.checked_team(&by_agent, |_| false).is_ok(), "an Agent of a kind that can leads");
        for (bad, why) in [
            (
                json!({ "lead": { "employee": "dev" }, "seats": [{ "employee": "pm" }, { "employee": "dev" }] }),
                "没有开启",
            ),
            (
                json!({ "lead": { "agent": "pi-1" }, "seats": [{ "agent": "pi-1" }, { "employee": "dev" }] }),
                "「pi-1」是 Pi，不能担任负责人",
            ),
            (
                json!({ "lead": { "agent": "oc-1" }, "seats": [{ "agent": "oc-1" }, { "employee": "dev" }] }),
                "「oc-1」是 OpenCode，不能担任负责人，可以换成 Codex 或 Claude Code",
            ),
            (
                json!({ "lead": { "agent": "gk-1" }, "seats": [{ "agent": "gk-1" }, { "employee": "dev" }] }),
                "「gk-1」是 Grok，不能担任负责人，可以换成 Codex 或 Claude Code",
            ),
            (json!({ "lead": { "employee": "pm" }, "seats": [{ "employee": "dev" }] }), "选择一个负责人"),
            (json!({ "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }] }), "至少还需要一名成员"),
            (
                json!({ "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }, { "employee": "dev" }, { "employee": "dev" }] }),
                "只要放一次",
            ),
            (json!({ "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }, { "employee": "gone" }] }), "gone"),
        ] {
            let err = app.checked_team(&team(bad), |_| false).unwrap_err().to_string();
            assert!(err.contains(why), "{why}: {err}");
        }
    }

    /// A preset is known by its name wherever its people are the same, by its name and that it was
    /// changed where they are not; everyone in it stays while it does.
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

        assert!(app.delete_employee("dev").unwrap_err().to_string().contains("团队预设「研发」"));
        app.delete_preset(&preset.id).unwrap();
        app.delete_employee("dev").unwrap();
        assert_eq!(name(&Who::Preset(preset.id)), "临时队伍", "a deleted preset's team is one put together");
    }

    /// A preset is deleted whatever it did, and its people can still be given work as a team put together.
    #[test]
    fn a_deleted_presets_people_can_still_be_given_work() {
        let dir = janus_base::testkit::scratch::dir("preset-deleted");
        let app = library(&dir);
        people(&app, &[("pm", true), ("dev", false)]);
        let seats = json!([{ "employee": "pm" }, { "employee": "dev", "clones": 3 }]);
        let input = json!({ "name": "研发", "lead": { "employee": "pm" }, "seats": seats });
        let gone = app.save_preset(&janus_base::testkit::input(input)).unwrap();
        app.delete_preset(&gone.id).unwrap();
        assert!(app.find_preset(&gone.id).unwrap().is_none());
        let people = Who::Team(Team { preset: None, ..gone.team() });
        assert_eq!(app.checked_who(&people).unwrap(), people);
    }
}
