//! Who does what every Loop is for, the project hub, and what is said when it cannot: a Loop does not wake then
//! (`crate::loops`), and is not asked by what it handed out (`crate::chat`).

use crate::Solos;
use anyhow::{Result, bail};
use janus_base::lang::Lang;
use janus_base::problem::{Place, Problem, Target, open_label};
use janus_base::tr;
use janus_library::employee::Employee;

impl Solos {
    /// The project hub, who does what every Loop is for, called as `l` calls it.
    pub(crate) fn watcher(&self, l: Lang) -> Result<Employee> {
        match self.library.project_hub(l)?.filter(|e| !e.archived()) {
            Some(e) if !e.agent.is_empty() => Ok(e),
            Some(e) => bail!(tr!(
                l,
                "值班由「{}」来做，它还没有绑定 Agent：到「数字员工」页给它选一个，值班就会恢复",
                "Loops are done by “{}”, which has no Agent: pick one for it on the Digital Employees page and they go on",
                e.name
            )),
            None => bail!(l.pick(
                "值班由项目主控来做，现在没有主控：到「数字员工」页把它恢复，值班就会恢复",
                "Loops are done by the project hub, and there is none now: bring it back on the Digital Employees page and they go on",
            )),
        }
    }

    /// Why no Loop can work now and what the person can do about it; `None` while they can.
    // @project-doc docs/domains/20261121-loops.md#stopped
    pub(crate) fn loops_stopped(&self, l: Lang) -> Option<Problem> {
        let title = l.pick("值班停了", "Loops have stopped");
        let e = match self.watcher(l) {
            Ok(e) => e,
            Err(why) => return Some(Problem::user(title, why.to_string())),
        };
        let agents = janus_base::config::logged(self.agents.agents(), "reading the project hub's Agent")?;
        let agent = agents.into_iter().find(|a| a.agent.id == e.agent);
        let name = agent.as_ref().map_or(&e.agent, |a| &a.agent.name);
        let trouble = agent.as_ref().and_then(|a| a.problem(l));
        // One not checked yet may well work.
        let why = match (&trouble, self.sessions.spec_for(&e.agent)) {
            (Some(p), _) => p.title.clone(),
            (None, Err(err)) => format!("{err:#}"),
            (None, Ok(_)) => return None,
        };
        let fix = tr!(
            l,
            "值班由「{}」来做，它用的 Agent「{name}」现在用不了：{why}。把这个 Agent 处理好，或者到「数字员工」页给它换一个，值班就会恢复。",
            "Loops are done by “{}”, whose Agent “{name}” cannot work now: {why}. Put that Agent right, or pick another for it on the Digital Employees page, and they go on.",
            e.name
        );
        let to = Target::Open { place: Place::Agents, item: Some(e.agent.clone()) };
        Some(Problem::user(title, fix).action(open_label(Place::Agents, l), to))
    }
}
