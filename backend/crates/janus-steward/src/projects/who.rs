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

    /// Who the model calls `name`: a digital employee, an Agent or a team preset, by id or name, a
    /// default digital employee by its name in either language.
    /// Someone archived is meant only where no one at work has the name, and refused then.
    pub(super) fn who_named(&self, name: &str) -> Result<Who> {
        let (name, lang) = (name.trim(), self.k.language());
        let (archived, at_work): (Vec<Employee>, Vec<Employee>) =
            self.library.everyone(lang)?.into_iter().partition(Employee::archived);
        let employee = |e: Employee| {
            let is_named = e.name == name || self.library.other_name(&e, lang) == Some(name);
            (e.id.clone(), is_named, Who::Employee(e.id))
        };
        let employees = at_work.into_iter().map(employee);
        let agents = self.k.db.list::<Agent>()?.into_iter().map(|a| (a.id.clone(), a.name == name, Who::Agent(a.id)));
        let presets = self.library.presets()?.into_iter().map(|p| (p.id.clone(), p.name == name, Who::Preset(p.id)));
        let mut all: Vec<(String, bool, Who)> = employees.chain(agents).chain(presets).collect();
        let known = all.iter().any(|(id, is_named, _)| id == name || *is_named);
        if !known {
            all.extend(archived.into_iter().map(employee));
        }
        let who = match all.iter().position(|(id, ..)| id == name) {
            Some(i) => all.swap_remove(i).2,
            None => {
                let named =
                    all.into_iter().filter(|(_, is_named, _)| *is_named).map(|(id, _, who)| (id, who)).collect();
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

    /// Who a temporary chat is with unless someone is named (`Library::temporary_who`).
    pub(crate) fn temporary_who(&self) -> Result<One> {
        self.library.temporary_who()?.context("还没有能用的 Agent：请用户先在设置里添加一个")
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

    /// An Agent can be given anything, and an employee nobody described says so.
    #[test]
    fn everyone_listed_says_what_they_are_for() {
        let app = steward(&janus_base::testkit::scratch::dir("steward-duties"));
        people(&app.library, &[("ada", false)]);
        for (lang, employee, agent) in [
            (Lang::Zh, "（ada）：未填写", "（codex-1）：通用，各类工作都能承担"),
            (Lang::En, "(ada): Unspecified", "(codex-1): general-purpose, can take on any kind of work"),
        ] {
            let listed = app.list_people(lang).unwrap();
            assert!(listed.contains(employee) && listed.contains(agent), "{listed}");
        }
    }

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

    /// A default digital employee is found by either of its names, and the list says both; one the
    /// person named, by that name alone.
    #[test]
    fn a_default_is_given_work_by_either_name() {
        let app = steward(&janus_base::testkit::scratch::dir("steward-names"));
        people(&app.library, &[("ada", false)]);
        app.library.sync_seeds().unwrap();
        let on = serde_json::from_value(json!({ "agent": "codex-1" })).unwrap();
        app.library.bind_employee("lei-jun", &on).unwrap();
        for lang in ["zh", "en"] {
            app.k.save_language(&json!({ "language": lang })).unwrap();
            for named in ["雷军", "Junzi", "lei-jun"] {
                assert_eq!(app.who_named(named).unwrap(), Who::Employee("lei-jun".into()), "{named} in {lang}");
            }
        }
        for (lang, name, also) in [(Lang::Zh, "雷军", "也叫 Junzi"), (Lang::En, "Junzi", "also 雷军")] {
            let listed = app.list_people(lang).unwrap();
            assert!(listed.lines().any(|l| l.contains(name) && l.contains(also)), "{listed}");
        }
        let mut renamed = json!(app.library.employee("lei-jun").unwrap());
        renamed["name"] = json!("老雷");
        app.library.save_employee(&janus_base::testkit::input(renamed)).unwrap();
        assert!(app.who_named("雷军").is_err() && app.who_named("Junzi").is_err());
        assert_eq!(app.who_named("老雷").unwrap(), Who::Employee("lei-jun".into()));
    }
}
