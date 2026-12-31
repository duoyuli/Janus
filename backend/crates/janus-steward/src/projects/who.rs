//! Where a piece of work is done and who does it: in a project its hub, or the Agent or the team
//! the person named; in none an Agent. A project as the steward names it, by id or name; and what each is
//! called.

use super::*;

impl Steward {
    /// The project the model calls `name`: its id, or its name; an error saying there is none, or which
    /// there are.
    pub(crate) fn project_named(&self, name: &str) -> Result<Project> {
        let name = name.trim();
        let mut projects = self.library.projects()?;
        if let Some(i) = projects.iter().position(|p| p.id == name) {
            return Ok(projects.swap_remove(i));
        }
        projects.retain(|p| p.name == name);
        match projects.len() {
            1 => Ok(projects.remove(0)),
            0 => bail!("没有叫「{name}」的项目：不写 id 调用 status，看有哪些"),
            n => {
                let ids: Vec<String> = projects.into_iter().map(|p| p.id).collect();
                bail!("有 {n} 个项目叫「{name}」：写编号（{}）", ids.join("、"))
            }
        }
    }

    /// Whom work the steward hands off goes to: whoever was `asked` for, an Agent or a team; else in
    /// project `project` its hub, who has the background to tell how big it is and who should do it,
    /// and in none the default Agent. A team works in a project only.
    // @project-doc docs/decisions/20261223-steward_handoff.md#to_whom
    pub(crate) fn goes_to(&self, project: &str, asked: Option<Who>) -> Result<Who> {
        let Some(who) = asked else {
            return match project {
                "" => Ok(self.default_agent()?.into()),
                _ => Ok(Who::Employee(self.project_hub_ready()?.id)),
            };
        };
        match &who {
            Who::Agent(_) => self.can_work(&who),
            Who::Preset(_) | Who::Team(_) if project.is_empty() => bail!("团队要在项目里做，请写项目"),
            Who::Preset(_) | Who::Team(_) => self.can_work(&who),
            Who::Employee(id) if !project.is_empty() && self.project_hub_ready()?.id == *id => Ok(who),
            Who::Employee(_) => bail!("只能交给 Agent 或团队；项目里不指定，就交给项目主控"),
        }
    }

    /// Whether `who` is the project hub, whatever the person calls it.
    pub(super) fn is_project_hub(&self, who: &Who) -> Result<bool> {
        Ok(self.library.project_hub(self.k.language())?.is_some_and(|e| *who == Who::Employee(e.id)))
    }

    /// 项目主控, when a chat with it can start now; else why not and where the person puts it right.
    /// Told by what it is, whatever the person calls it (`Library::project_hub`).
    pub(crate) fn project_hub_ready(&self) -> Result<Employee> {
        let l = self.k.language();
        let Some(e) = self.library.project_hub(l)? else {
            bail!(tr!(
                l,
                "项目主控已经删除，项目里的事没有人接：在 Janus 里打开项目，可以直接和 Agent 或团队开始",
                "The project hub was deleted, so nobody takes work in a project: open the project in Janus to start with an Agent or a team directly"
            ));
        };
        // Named only once the person calls it something else.
        let title = tr!(l, "项目主控", "Project Hub");
        let desk = match e.name == title {
            true => tr!(l, "项目主控", "The project hub"),
            false => tr!(l, "项目主控「{}」", "The project hub “{}”", e.name),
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
    pub(crate) fn place_there(&self, project: &str) -> bool {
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
        let who = self.who_name(&d.to.who, l);
        let project = (!d.to.project.is_empty()).then(|| self.project_name(&d.to.project, l));
        let project_hub =
            janus_base::config::logged(self.is_project_hub(&d.to.who), "reading the project hub").unwrap_or(false);
        match (project, d.to.target()) {
            (Some(project), _) if project_hub => PassedTo::ProjectHub { project },
            (project, DispatchTarget::Chat) => PassedTo::Chat { with: who, project },
            (project, DispatchTarget::Team) => PassedTo::Team { project: project.unwrap_or_default(), team: who },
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

    /// Work in a project nobody is named for goes to 项目主控 whatever the person calls it. When it can take none, the
    /// refusal says why and where to put it right, and nobody else gets the work.
    #[test]
    fn work_in_a_project_goes_to_the_project_hub_or_nobody() {
        use janus_store::ConfigKind;
        let app = steward(&janus_base::testkit::scratch::dir("steward-project-hub-ready"));
        let refused = |what: &str| {
            let why = app.goes_to("site", None).unwrap_err().to_string();
            assert!(why.contains(what), "{why}");
        };
        people(&app.library, &[("ada", false)]);
        app.library.sync_seeds().unwrap();
        let mut desk = app.k.db.get_config(ConfigKind::Employee, "project-hub").unwrap().unwrap();
        let mut put = |key: &str, to: Value| {
            desk[key] = to;
            app.k.db.put_config(ConfigKind::Employee, "project-hub", &desk, 2).unwrap();
        };
        put("archivedAt", Value::Null);
        refused("项目主控还没有绑定 Agent，不能接项目里的事：请到「数字员工」页");
        put("agent", json!("gone"));
        refused("现在用不了");
        put("agent", json!("codex-1"));
        let mut renamed = json!(app.library.employee("project-hub").unwrap());
        renamed["name"] = json!("小林");
        app.library.save_employee(&janus_base::testkit::input(renamed)).unwrap();
        let project_hub = Who::Employee("project-hub".into());
        assert_eq!(app.goes_to("site", None).unwrap(), project_hub);
        assert_eq!(app.goes_to("site", Some(project_hub.clone())).unwrap(), project_hub);
        // Named by the person, an Agent gets it itself, there and in no project; a digital employee does not.
        let agent = Who::Agent("codex-1".into());
        assert_eq!(app.goes_to("site", Some(agent.clone())).unwrap(), agent);
        assert_eq!(app.goes_to("", Some(agent.clone())).unwrap(), agent);
        for (project, who) in [("site", Who::Employee("ada".into())), ("", project_hub)] {
            let why = app.goes_to(project, Some(who)).unwrap_err().to_string();
            assert!(why.contains("只能交给 Agent 或团队"), "{why}");
        }
        let why = app.goes_to("", Some(Who::Preset("p".into()))).unwrap_err().to_string();
        assert_eq!(why, "团队要在项目里做，请写项目");
        let mut desk = app.k.db.get_config(ConfigKind::Employee, "project-hub").unwrap().unwrap();
        desk["archivedAt"] = json!(5);
        app.k.db.put_config(ConfigKind::Employee, "project-hub", &desk, 3).unwrap();
        refused("「小林」已归档，不能接项目里的事：请到「数字员工」页把它恢复");
        app.k.db.conn().execute("DELETE FROM configs WHERE id = 'project-hub'", []).unwrap();
        refused("项目主控已经删除");
    }
}
