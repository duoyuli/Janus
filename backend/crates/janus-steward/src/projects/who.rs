//! Where a piece of work is done and who does it, as the steward names them: a project, a digital
//! employee, an Agent or a team preset, each by its id or its name; and what each is called.

use super::*;
use janus_kernel::records::chats::ChatsDb;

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
    pub(super) fn who_named(&self, name: &str) -> Result<Who> {
        let name = name.trim();
        let employees = self.k.db.list::<Employee>()?.into_iter().map(|e| (e.id.clone(), e.name, Who::Employee(e.id)));
        let agents = self.k.db.list::<Agent>()?.into_iter().map(|a| (a.id.clone(), a.name, Who::Agent(a.id)));
        let presets = self.library.presets()?.into_iter().map(|p| (p.id.clone(), p.name, Who::Preset(p.id)));
        let mut all: Vec<(String, String, Who)> = employees.chain(agents).chain(presets).collect();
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

    /// Who a temporary chat is with unless someone is named: the Agent the person chatted with
    /// last, else the first Agent that can run.
    pub(crate) fn temporary_who(&self) -> Result<One> {
        if let Some(agent) = self.k.db.last_chat_agent()?.filter(|a| self.sessions.spec_for(a).is_ok()) {
            return Ok(One::Agent(agent));
        }
        self.k
            .db
            .list::<Agent>()?
            .into_iter()
            .find(|a| self.sessions.spec_for(&a.id).is_ok())
            .map(|a| One::Agent(a.id))
            .context("还没有能用的 Agent：请用户先在设置里添加一个")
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
