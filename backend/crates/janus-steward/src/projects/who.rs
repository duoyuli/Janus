//! Where a piece of work is done and who does it: 接口人 in a project, an Agent in none; a project
//! and an Agent as the steward names them, by id or name; and what each is called.

use super::*;

/// The only one of `named` (things called `what`, each with its id), or an error saying there is
/// none, or which there are.
fn only<T>(mut named: Vec<(String, T)>, what: &str, name: &str, look: &str) -> Result<T> {
    match named.len() {
        1 => Ok(named.remove(0).1),
        0 => bail!("没有叫「{name}」的{what}：用 {look} 看有哪些"),
        n => {
            let ids: Vec<String> = named.into_iter().map(|(id, _)| id).collect();
            bail!("有 {n} 个{what}叫「{name}」：写 id（{}）", ids.join("、"))
        }
    }
}

impl Steward {
    /// The project the model calls `name`: its id, or its name.
    pub(crate) fn project_named(&self, name: &str) -> Result<Project> {
        let name = name.trim();
        let mut projects = self.library.projects()?;
        if let Some(i) = projects.iter().position(|p| p.id == name) {
            return Ok(projects.swap_remove(i));
        }
        let named = projects.into_iter().filter(|p| p.name == name).map(|p| (p.id.clone(), p)).collect();
        only(named, "项目", name, "list_projects")
    }

    /// The Agent the model calls `name`, by id or name, for a temporary chat; anyone else is refused
    /// with where their work goes instead.
    pub(super) fn agent_named(&self, name: &str) -> Result<Who> {
        let name = name.trim();
        let mut agents = self.k.db.list::<Agent>()?;
        if let Some(i) = agents.iter().position(|a| a.id == name) {
            return Ok(Who::Agent(agents.swap_remove(i).id));
        }
        agents.retain(|a| a.name == name);
        if agents.is_empty() && self.calls_another(name)? {
            bail!(
                "「{name}」是数字员工或团队：临时对话只能交给一个 Agent（list_projects 末尾列着）。要由「{name}」来做，就写明 project，把用户点名的写进 goal，由那里的接口人安排"
            );
        }
        only(agents.into_iter().map(|a| (a.id.clone(), Who::Agent(a.id))).collect(), " Agent", name, "list_projects")
    }

    /// Whether `name` is a digital employee's, by any of its names, or a team preset's.
    fn calls_another(&self, name: &str) -> Result<bool> {
        let l = self.k.language();
        let one = |e: &Employee| e.id == name || e.name == name || self.library.other_name(e, l) == Some(name);
        Ok(self.library.everyone(l)?.iter().any(one)
            || self.library.presets()?.iter().any(|p| p.id == name || p.name == name))
    }

    /// Whom work the steward hands off goes to: in project `project` always 接口人, who has the
    /// background to tell how big it is and who should do it; in none an Agent, the one `asked` or the
    /// default. Anyone else asked for is refused.
    // @project-doc docs/decisions/20261223-steward_handoff.md#to_whom
    pub(crate) fn goes_to(&self, project: &str, asked: Option<Who>) -> Result<Who> {
        if !project.is_empty() {
            let liaison = Who::Employee(self.liaison_ready()?.id);
            if asked.is_some_and(|who| who != liaison) {
                bail!("项目里的事只交给接口人，由接口人决定派给谁：想让谁来做，写进目标里");
            }
            return Ok(liaison);
        }
        match asked {
            None => Ok(self.default_agent()?.into()),
            Some(who @ Who::Agent(_)) => self.can_work(&who),
            Some(_) => bail!("临时对话只能交给一个 Agent：要数字员工或团队来做，选一个项目，交给接口人安排"),
        }
    }

    /// 接口人, when a chat with it can start now; else why not and where the person puts it right.
    /// Told by what it is, whatever the person calls it (`Library::liaison`).
    pub(crate) fn liaison_ready(&self) -> Result<Employee> {
        let l = self.k.language();
        let Some(e) = self.library.liaison(l)? else {
            bail!(tr!(
                l,
                "接口人已经删除，项目里的事没有人接：在 Janus 里打开项目，可以直接和 Agent 或团队开始",
                "The liaison was deleted, so nobody takes work in a project: open the project in Janus to start with an Agent or a team directly"
            ));
        };
        // Named only once the person calls it something else.
        let title = tr!(l, "接口人", "Liaison");
        let desk = match e.name == title {
            true => tr!(l, "接口人", "The liaison"),
            false => tr!(l, "接口人「{}」", "The liaison “{}”", e.name),
        };
        if e.archived() {
            bail!(tr!(
                l,
                "{desk}已归档，不能接项目里的事：请到「数字员工」页把它恢复",
                "{desk} is archived and takes no work in projects: bring it back on the Digital Employees page"
            ));
        }
        if e.agent.is_empty() {
            bail!(tr!(
                l,
                "{desk}还没有绑定 Agent，不能接项目里的事：请到「数字员工」页给它选一个",
                "{desk} has no Agent yet and takes no work in projects: pick one for it on the Digital Employees page"
            ));
        }
        if let Err(why) = self.sessions.spec_for(&e.agent) {
            let agent = self.who_name(&Who::Agent(e.agent.clone()), l);
            bail!(tr!(
                l,
                "{desk}用的 Agent「{agent}」现在用不了（{why:#}）：请到「设置 › Agent」里处理，或到「数字员工」页给它换一个",
                "{desk} runs on the Agent “{agent}”, which cannot run now ({why:#}): put it right in Settings › Agent, or pick another on the Digital Employees page"
            ));
        }
        Ok(e)
    }

    /// `who`, when they can be given work now: everyone there, and a digital employee with an Agent
    /// to run on.
    pub(crate) fn can_work(&self, who: &Who) -> Result<Who> {
        let who = self.library.checked_who(who)?;
        if let Some(one) = who.one() {
            let person = self.library.person(&one)?;
            if person.agent.is_empty() {
                bail!("数字员工「{}」还没有绑定 Agent", person.name);
            }
        }
        Ok(who)
    }

    /// The Agent a temporary chat is with unless someone is named (`Library::default_agent`).
    pub(crate) fn default_agent(&self) -> Result<JustAgent> {
        self.library.default_agent()?.context("还没有能用的 Agent：请用户先在设置里添加一个")
    }

    /// Whether project `project` (its id) is still there, or it is none: a temporary chat's place.
    pub(super) fn place_there(&self, project: &str) -> bool {
        project.is_empty() || self.library.find_project(project).is_ok_and(|p| p.is_some())
    }

    /// What `who` is called; someone gone since by their id.
    pub(crate) fn who_name(&self, who: &Who, l: Lang) -> String {
        janus_base::config::logged(self.library.who_name(who, l), "reading who does it").unwrap_or_default()
    }

    /// Dispatch `d` as run or chat `row`, which it became, stands now: in the project `row` is in,
    /// a temporary chat having been put in one since; and a team's, led by who it went to, once
    /// others were brought into the chat.
    pub(crate) fn as_it_stands(&self, mut d: Dispatch, row: &RecordRow) -> Dispatch {
        if let Some(project) = janus_session::project_of(row) {
            d.to.project = project;
        }
        if let (RecordKind::Goal, Some(lead)) = (row.kind, d.to.who.one()) {
            d.to.who = Who::Team(Team { lead, ..Team::default() });
        }
        d
    }

    /// Who dispatch `d` went or goes to, by name, as the activity rows keep it.
    pub(crate) fn passed(&self, d: &Dispatch, l: Lang) -> PassedTo {
        match d.to.target() {
            DispatchTarget::Team => PassedTo::Team { project: self.project_name(&d.to.project, l) },
            DispatchTarget::Chat => PassedTo::Chat { with: self.who_name(&d.to.who, l) },
        }
    }

    /// What project `id` is called: its name, that it was deleted once it is gone, or a temporary
    /// chat for none.
    pub(crate) fn project_name(&self, id: &str, l: Lang) -> String {
        if id.is_empty() {
            return tr!(l, "临时对话", "Temporary chat");
        }
        let found = janus_base::config::logged(self.library.find_project(id), "reading a project").flatten();
        found.map_or_else(|| tr!(l, "已删除的项目", "a deleted project"), |p| p.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::steward;
    use janus_library::testkit::people;

    /// The Agent of a temporary chat is named by id or name; a digital employee, by any of its
    /// names, and a team are refused with where their work goes, and a name nobody goes by with where
    /// to look.
    #[test]
    fn only_an_agent_is_named_for_a_temporary_chat() {
        let app = steward(&janus_base::testkit::scratch::dir("steward-agent-named"));
        people(&app.library, &[("ada", false)]);
        app.library.sync_seeds().unwrap();
        assert_eq!(app.agent_named(" codex-1 ").unwrap(), Who::Agent("codex-1".into()));
        for named in ["ada", "雷军", "Junzi", "lei-jun"] {
            let refused = app.agent_named(named).unwrap_err().to_string();
            assert!(refused.contains("临时对话只能交给一个 Agent") && refused.contains("接口人"), "{refused}");
        }
        let nobody = app.agent_named("nobody").unwrap_err().to_string();
        assert!(nobody.contains("没有叫「nobody」的 Agent"), "{nobody}");
    }

    /// Work in a project goes to 接口人 whatever the person calls it. When it can take none, the
    /// refusal says why and where to put it right, and nobody else gets the work.
    #[test]
    fn work_in_a_project_goes_to_the_liaison_or_nobody() {
        use janus_store::ConfigKind;
        let app = steward(&janus_base::testkit::scratch::dir("steward-liaison-ready"));
        let refused = |what: &str| {
            let why = app.goes_to("site", None).unwrap_err().to_string();
            assert!(why.contains(what), "{why}");
        };
        people(&app.library, &[("ada", false)]);
        app.library.sync_seeds().unwrap();
        let mut desk = app.k.db.get_config(ConfigKind::Employee, "liaison").unwrap().unwrap();
        let mut put = |key: &str, to: Value| {
            desk[key] = to;
            app.k.db.put_config(ConfigKind::Employee, "liaison", &desk, 2).unwrap();
        };
        put("archivedAt", Value::Null);
        refused("接口人还没有绑定 Agent，不能接项目里的事：请到「数字员工」页");
        put("agent", json!("gone"));
        refused("现在用不了");
        put("agent", json!("codex-1"));
        let mut renamed = json!(app.library.employee("liaison").unwrap());
        renamed["name"] = json!("小林");
        app.library.save_employee(&janus_base::testkit::input(renamed)).unwrap();
        let liaison = Who::Employee("liaison".into());
        assert_eq!(app.goes_to("site", None).unwrap(), liaison);
        assert_eq!(app.goes_to("site", Some(liaison)).unwrap(), Who::Employee("liaison".into()));
        for other in [Who::Employee("ada".into()), Who::Agent("codex-1".into()), Who::Preset("p".into())] {
            let why = app.goes_to("site", Some(other)).unwrap_err().to_string();
            assert!(why.contains("只交给接口人"), "{why}");
        }
        let mut desk = app.k.db.get_config(ConfigKind::Employee, "liaison").unwrap().unwrap();
        desk["archivedAt"] = json!(5);
        app.k.db.put_config(ConfigKind::Employee, "liaison", &desk, 3).unwrap();
        refused("「小林」已归档，不能接项目里的事：请到「数字员工」页把它恢复");
        app.k.db.conn().execute("DELETE FROM configs WHERE id = 'liaison'", []).unwrap();
        refused("接口人已经删除");
    }
}
