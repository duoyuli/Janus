//! Where a piece of work is done and who does it, as the steward names them: a project, a digital
//! employee, an Agent or a team preset, each by its id or its name; and what each is called.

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

    /// The project the model calls `name`, when the steward may start work there.
    pub(super) fn open_project(&self, s: &Settings, name: &str) -> Result<Project> {
        let project = self.project_named(name)?;
        if !s.open(&project.id) {
            bail!("用户没有让你在「{}」项目里派活：你只能看", project.name);
        }
        Ok(project)
    }

    /// Who the model calls `name`: a digital employee, an Agent or a team preset, by id or name.
    /// Someone archived is meant only where no one at work has the name, and refused then.
    pub(super) fn who_named(&self, name: &str) -> Result<Who> {
        let name = name.trim();
        let (archived, at_work): (Vec<Employee>, Vec<Employee>) =
            self.k.db.list::<Employee>()?.into_iter().partition(Employee::archived);
        let employee = |e: Employee| (e.id.clone(), e.name, Who::Employee(e.id));
        let employees = at_work.into_iter().map(employee);
        let agents = self.k.db.list::<Agent>()?.into_iter().map(|a| (a.id.clone(), a.name, Who::Agent(a.id)));
        let presets = self.library.presets()?.into_iter().map(|p| (p.id.clone(), p.name, Who::Preset(p.id)));
        let mut all: Vec<(String, String, Who)> = employees.chain(agents).chain(presets).collect();
        let known = all.iter().any(|(id, called, _)| id == name || called == name);
        if !known {
            all.extend(archived.into_iter().map(employee));
        }
        let who = match all.iter().position(|(id, ..)| id == name) {
            Some(i) => all.swap_remove(i).2,
            None => {
                let named = all.into_iter().filter(|(_, n, _)| n == name).map(|(id, _, who)| (id, who)).collect();
                only(named, "数字员工、Agent 或团队预设", name, "list_people")?
            }
        };
        self.can_work(&who)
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

    /// Who a temporary chat is with unless someone is named (`Sessions::temporary_who`).
    pub(crate) fn temporary_who(&self) -> Result<One> {
        self.sessions.temporary_who()?.context("还没有能用的 Agent：请用户先在设置里添加一个")
    }

    /// Whether the steward may start work in project `project` (its id, empty for none) and move on
    /// what is there: turned on and still there. A temporary chat needs no switch.
    pub(super) fn place_open(&self, project: &str, s: &Settings) -> bool {
        project.is_empty() || s.open(project) && self.library.find_project(project).is_ok_and(|p| p.is_some())
    }

    /// What `who` is called; someone gone since by their id.
    pub(crate) fn who_name(&self, who: &Who, l: Lang) -> String {
        janus_base::config::logged(self.library.who_name(who, l), "reading who does it").unwrap_or_default()
    }

    /// Dispatch `d` as run or chat `row`, which it became, stands now: in the project `row` is in,
    /// a temporary chat having been put in one since; and a team's, led by who it went to, once
    /// others were brought into the chat.
    // @project-doc docs/domains/20261206-steward_projects.md#chats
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

    /// What project `id` is called: its name, its id once it is gone, or a temporary chat for none.
    pub(crate) fn project_name(&self, id: &str, l: Lang) -> String {
        if id.is_empty() {
            return tr!(l, "临时对话", "Temporary chat");
        }
        let found = janus_base::config::logged(self.library.find_project(id), "reading a project").flatten();
        found.map_or_else(|| id.to_string(), |p| p.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::steward;
    use janus_library::testkit::people;

    /// Someone archived is not among the people the steward may give work to; named, they are
    /// refused with what to do, unless someone at work has the same name.
    #[test]
    fn someone_archived_is_given_no_work() {
        let app = steward(&janus_base::testkit::scratch::dir("steward-archived"));
        people(&app.library, &[("ada", false), ("bob", false)]);
        app.library.archive_employee("ada").unwrap();
        let listed = app.list_people(Lang::Zh).unwrap();
        assert!(listed.contains("（bob）") && !listed.contains("（ada）"), "{listed}");
        let refused = app.who_named("ada").unwrap_err().to_string();
        assert!(refused.contains("「ada」已归档，先恢复再用"), "{refused}");
        assert!(app.who_named("nobody").unwrap_err().to_string().contains("没有叫「nobody」"));
        let namesake = json!({ "id": "ada-2", "name": "ada", "agent": "codex-1" });
        app.library.save_employee(&janus_base::testkit::input(namesake)).unwrap();
        assert_eq!(app.who_named("ada").unwrap(), Who::Employee("ada-2".into()));
    }
}
