//! What the setup screens read about whether work can start: why a digital employee cannot run,
//! what keeps a team or a project's default from starting (grouped by cause), and the people a new
//! team starts with. Worked out once here for every client.

use janus_agents::{AgentPhase, AgentView};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::s;
use janus_library::employee::Employee;
use janus_library::project::Project;
use janus_model::who::{One, Team};
use serde::Serialize;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Where a problem is fixed: the settings page of the Agents or of the digital employees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FixAt {
    Agents,
    Employees,
}

/// One thing that keeps the people of a team from working, and where to fix it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Problem {
    pub text: String,
    /// The button that goes there.
    pub action: String,
    pub tab: FixAt,
}

/// The lead and members a new team starts with, and each group's when one is taken as a team's members.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct NewTeam {
    /// The first lead-capable employee marked to lead; empty when there is none.
    pub lead: String,
    /// The lead's group (the lead and everyone in its group who has an Agent); a lead in no
    /// group, or no lead, takes every employee that has an Agent.
    pub members: Vec<String>,
    /// By group: its members bound to an Agent, and of them the ones that can lead, in order.
    pub groups: BTreeMap<String, GroupTeam>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct GroupTeam {
    pub members: Vec<String>,
    pub leads: Vec<String>,
}

/// The agent `id` names, when there is one.
fn agent<'a>(agents: &'a [AgentView], id: &str) -> Option<&'a AgentView> {
    agents.iter().find(|c| !id.is_empty() && c.agent.id == id)
}

/// Whether the Agent has passed its check (and is signed in, where it signs in).
fn passed(c: &AgentView) -> bool {
    c.phase == AgentPhase::Ok
}

/// Why `employee` cannot run: it is archived, no Agent bound, or its Agent has not passed its check.
// @project-doc docs/interfaces/20261031-http_api.md#setup
pub fn unavailable(employee: &Employee, agents: &[AgentView], lang: Lang) -> Option<String> {
    if employee.archived() {
        return Some(lang.pick("已归档，恢复后才能用", "Archived. Restore it to use it").into());
    }
    let Some(c) = agent(agents, &employee.agent) else {
        return Some(lang.pick("还没有绑定 Agent", "No Agent bound yet").into());
    };
    let name = &c.agent.name;
    (!passed(c)).then(|| tr!(lang, "Agent「{name}」还没通过检查", "Agent “{name}” hasn't passed its check"))
}

/// The people `who` names now, the lead of a team first: a digital employee as one, an Agent itself
/// as an employee named after it, and `None` for one deleted since.
fn people<'a>(
    who: &[One],
    employees: &'a [impl AsRef<Employee>],
    agents: &[AgentView],
) -> Vec<Option<Cow<'a, Employee>>> {
    who.iter()
        .map(|one| match one {
            One::Employee(id) => employees.iter().map(AsRef::as_ref).find(|e| e.id == *id).map(Cow::Borrowed),
            One::Agent(id) => agent(agents, id)
                .map(|a| Cow::Owned(Employee { name: a.agent.name.clone(), agent: id.clone(), ..Employee::default() })),
        })
        .collect()
}

/// What keeps the people of `who` from working, grouped by cause: those deleted, employees with no
/// Agent, and each Agent that has not passed its check or is not signed in (one problem however
/// many of them use it).
pub fn problems(who: &[One], employees: &[impl AsRef<Employee>], agents: &[AgentView], lang: Lang) -> Vec<Problem> {
    let l = lang;
    let and = l.pick("、", ", ");
    let fix = |text: String, action: &str, tab: FixAt| Problem { text, action: action.into(), tab };
    let members = people(who, employees, agents);
    let mut out = vec![];
    let deleted = members.iter().filter(|employee| employee.is_none()).count();
    let settings = l.pick("打开数字员工设置", "Open Digital Employee Settings");
    if deleted > 0 {
        out.push(fix(
            tr!(
                l,
                "有 {deleted} 个人已被删除，换成别人。",
                "{deleted} of them were deleted. Put someone else in their place."
            ),
            settings,
            FixAt::Employees,
        ));
    }
    let present: Vec<&Employee> = members.iter().flatten().map(AsRef::as_ref).collect();
    let unbound: Vec<&str> = present
        .iter()
        .filter(|employee| agent(agents, &employee.agent).is_none())
        .map(|employee| employee.name.as_str())
        .collect();
    if !unbound.is_empty() {
        let names = unbound.join(and);
        out.push(fix(tr!(l, "还没绑 Agent：{names}", "No Agent yet: {names}"), settings, FixAt::Employees));
    }
    let mut unchecked: Vec<(&str, Vec<&str>)> = vec![];
    for employee in &present {
        let Some(c) = agent(agents, &employee.agent) else { continue };
        if passed(c) {
            continue;
        }
        let name = c.agent.name.as_str();
        match unchecked.iter_mut().find(|(n, _)| *n == name) {
            Some((_, employees)) => employees.push(&employee.name),
            None => unchecked.push((name, vec![&employee.name])),
        }
    }
    for (agent, names) in unchecked {
        let affected = names.join(and);
        out.push(fix(
            tr!(
                l,
                "Agent「{agent}」还没通过检查或没登录，用不了：{affected}",
                "Agent “{agent}” hasn't passed its check or isn't signed in, so they can't work: {affected}"
            ),
            l.pick("去检查", "Check"),
            FixAt::Agents,
        ));
    }
    out
}

/// The lead and members a new team starts with, from the employees and the Agents they are bound to.
// @project-doc docs/domains/20261031-agents_and_employees.md#product_launch_employees
pub fn new_team(employees: &[impl AsRef<Employee>], agents: &[AgentView]) -> NewTeam {
    let employees: Vec<&Employee> = employees.iter().map(AsRef::as_ref).collect();
    let lead = employees
        .iter()
        .find(|employee| lead_choice(employee, agents))
        .map(|employee| employee.id.clone())
        .unwrap_or_default();
    let group = employees
        .iter()
        .find(|employee| employee.id == lead)
        .map(|employee| employee.group.as_str())
        .filter(|g| !g.is_empty());
    let members = employees
        .iter()
        .filter(|employee| member_choice(employee, agents))
        .filter(|employee| group.is_none_or(|g| employee.group == g || employee.id == lead))
        .map(|employee| employee.id.clone())
        .collect();
    let mut groups: BTreeMap<String, GroupTeam> = BTreeMap::new();
    for employee in employees.iter().filter(|employee| !employee.group.is_empty()) {
        let g = groups.entry(employee.group.clone()).or_default();
        if member_choice(employee, agents) {
            g.members.push(employee.id.clone());
        }
        if lead_choice(employee, agents) {
            g.leads.push(employee.id.clone());
        }
    }
    NewTeam { lead, members, groups }
}

/// An employee's permission choices in its Agent's own words ("Sandbox Full access · Plan Off"): each
/// control the Agent marks as a permission, at the employee's value or the control's default.
pub fn perm_label(employee: &Employee, agents: &[AgentView], lang: Lang) -> String {
    let Some(c) = agent(agents, &employee.agent) else { return String::new() };
    c.options["controls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| x["permission"] == true)
        .map(|x| {
            let v = match &employee.session[s(&x["id"])] {
                Value::Null => &x["default"],
                v => v,
            };
            if let Some(b) = v.as_bool() {
                return format!(
                    "{} {}",
                    s(&x["name"]),
                    if b { lang.pick("开启", "On") } else { lang.pick("关闭", "Off") }
                );
            }
            x["options"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|o| &o["value"] == v)
                .map(|o| s(&o["name"]).to_string())
                .unwrap_or_else(|| s(v).to_string())
        })
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Who does an employee's work, in one line: its Agent, its model and its permission line
/// ("Claude Code · claude-sonnet · Bypass permissions").
pub fn setup_line(employee: &Employee, agents: &[AgentView], lang: Lang) -> String {
    let agent = agent(agents, &employee.agent).map(|c| c.agent.name.as_str()).unwrap_or_default();
    let perms = perm_label(employee, agents, lang);
    [agent, employee.model.as_str(), perms.as_str()]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Whether `employee` can be chosen to lead a team: marked to lead and bound to an Agent Janus
/// knows. Saving refuses the mark on an Agent without /goal (`Profile::can_lead`), so the mark
/// says the Agent can lead.
pub fn lead_choice(employee: &Employee, agents: &[AgentView]) -> bool {
    employee.lead && member_choice(employee, agents)
}

/// Whether `employee` can be taken into a team: not archived, and bound to an Agent Janus knows.
/// The team editor offers only these.
pub fn member_choice(employee: &Employee, agents: &[AgentView]) -> bool {
    !employee.archived() && agent(agents, &employee.agent).is_some()
}

/// Which step of 「开始使用 Janus」 (Get Started) one is: the app takes the person where it is done
/// (Settings › Agent, Settings › 数字员工, a new project).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GetStartedStep {
    Agent,
    Employees,
    Project,
}

/// One step of Get Started, as the app shows it, and whether it is done.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GetStartedProgress {
    pub id: GetStartedStep,
    pub text: String,
    pub done: bool,
}

/// Get Started: what a first goal needs, in order: an Agent that passed its check, digital
/// employees bound to an Agent (at least two, one of them able to lead), a project.
// @project-doc docs/architecture/20261217-macos_onboarding.md#guide
pub fn get_started(
    agents: &[AgentView],
    employees: &[impl AsRef<Employee>],
    projects: usize,
    lang: Lang,
) -> Vec<GetStartedProgress> {
    let bound: Vec<&Employee> =
        employees.iter().map(AsRef::as_ref).filter(|employee| agent(agents, &employee.agent).is_some()).collect();
    let l = lang;
    vec![
        GetStartedProgress {
            id: GetStartedStep::Agent,
            text: l.pick("接入一个 Agent", "Connect an Agent").into(),
            done: agents.iter().any(passed),
        },
        GetStartedProgress {
            id: GetStartedStep::Employees,
            text: l.pick("定义数字员工（含一个负责人）", "Create Digital Employees, Including a Lead").into(),
            done: bound.iter().any(|employee| employee.lead) && bound.len() >= 2,
        },
        GetStartedProgress {
            id: GetStartedStep::Project,
            text: l.pick("新建项目", "New Project").into(),
            done: projects > 0,
        },
    ]
}

/// A team in a line: how many people (and sessions, when some have several), and who leads.
pub fn team_line(team: &Team, employees: &[impl AsRef<Employee>], agents: &[AgentView], lang: Lang) -> String {
    let l = lang;
    let (n, size) = (team.seats.len(), team.size());
    let count = if size > n as i64 {
        tr!(l, "{n} 个人（共 {size} 个分身）", "People: {n} · Clones: {size}")
    } else {
        tr!(l, "{n} 个人", "People: {n}")
    };
    let lead = people(std::slice::from_ref(&team.lead), employees, agents).pop().flatten();
    let lead = lead.map(|p| p.name.clone()).filter(|n| !n.is_empty());
    let lead = lead.map(|name| tr!(l, " · 负责人：{name}", " · Lead: {name}")).unwrap_or_default();
    format!("{count}{lead}")
}

/// How much shared context a project has: none yet, or how many characters.
pub fn shared_context_status(project: &Project, lang: Lang) -> String {
    let n = project.shared_context.trim().chars().count();
    if n == 0 { lang.pick("还没写", "Empty").into() } else { tr!(lang, "{n} 字", "{n} characters") }
}

/// What the project page's 「关于你」 tile says: whether the project's runs get it.
pub fn about_you_status(project: &Project, lang: Lang) -> String {
    if project.about_you { lang.pick("带上", "On") } else { lang.pick("已关闭", "Off") }.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_agents::testkit::test_view;
    use janus_base::testkit::laid_over as with;
    use serde_json::json;

    fn employees(list: Vec<Value>) -> Vec<Employee> {
        list.into_iter().map(with).collect()
    }

    fn agents() -> Vec<AgentView> {
        vec![
            test_view("c1", "claude", AgentPhase::Ok, json!({ "name": "Claude" })),
            test_view("c2", "codex", AgentPhase::Unchecked, json!({ "name": "Codex" })),
        ]
    }

    #[test]
    fn get_started_and_project_lines_read_as_the_lists_show_them() {
        let employees = employees(vec![
            json!({ "id": "pm", "name": "负责人", "agent": "c1", "lead": true, "group": "组10" }),
            json!({ "id": "dev", "name": "开发", "agent": "c1", "group": "组9" }),
            json!({ "id": "x", "name": "X", "agent": "", "group": "" }),
        ]);
        let steps = get_started(&agents(), &employees, 0, Lang::Zh);
        assert_eq!(steps.iter().map(|s| s.done).collect::<Vec<_>>(), [true, true, false]);
        assert_eq!(
            steps.iter().map(|s| s.id).collect::<Vec<_>>(),
            [GetStartedStep::Agent, GetStartedStep::Employees, GetStartedStep::Project]
        );
        assert_eq!(serde_json::to_value(&steps[2]).unwrap()["id"], "project");
        assert!(!get_started(&agents(), &employees[1..], 1, Lang::En)[1].done);
        let team: Team = serde_json::from_value(json!({ "lead": { "employee": "pm" }, "seats": [
            { "employee": "pm" }, { "employee": "dev", "clones": 3 }, { "agent": "c2" },
        ] }))
        .unwrap();
        assert_eq!(team_line(&team, &employees, &agents(), Lang::Zh), "3 个人（共 5 个分身） · 负责人：负责人");
        let by_agent = Team { lead: One::Agent("c1".into()), seats: team.seats[2..].to_vec(), preset: None };
        assert_eq!(team_line(&by_agent, &employees, &agents(), Lang::En), "People: 1 · Lead: Claude");
        let project: Project = with(json!({ "sharedContext": " 两个字 ", "aboutYou": true }));
        let ws1: Project = with(json!({}));
        assert_eq!(shared_context_status(&project, Lang::Zh), "3 字");
        assert_eq!(shared_context_status(&ws1, Lang::En), "Empty");
        assert_eq!(
            (about_you_status(&project, Lang::Zh), about_you_status(&ws1, Lang::En)),
            ("带上".into(), "Off".into())
        );
    }

    #[test]
    fn a_employees_permission_line_reads_in_its_agents_words() {
        let options = json!({ "controls": [
            { "id": "mode", "name": "模式", "permission": true, "default": "full",
              "options": [{ "value": "full", "name": "完全访问" }, { "value": "ro", "name": "只读" }] },
            { "id": "plan", "name": "Plan", "permission": true, "default": false },
            { "id": "model", "name": "模型", "permission": false, "default": "x" },
        ] });
        let agents =
            vec![test_view("c1", "claude", AgentPhase::Ok, json!({ "name": "Claude Code", "options": options }))];
        let employee: Employee = with(json!({ "agent": "c1", "lead": true, "session": { "mode": "ro" } }));
        assert_eq!(perm_label(&employee, &agents, Lang::Zh), "只读 · Plan 关闭");
        let open: Employee = with(json!({ "agent": "c1", "session": {} }));
        assert_eq!(perm_label(&open, &agents, Lang::En), "完全访问 · Plan Off");
        assert_eq!(perm_label(&with(json!({ "agent": "gone" })), &agents, Lang::Zh), "");
        assert!(lead_choice(&employee, &agents) && !lead_choice(&with(json!({ "lead": true, "agent": "" })), &agents));
        assert!(member_choice(&open, &agents), "bound to an Agent Janus knows");
        assert!(
            !member_choice(&with(json!({ "agent": "" })), &agents)
                && !member_choice(&with(json!({ "agent": "gone" })), &agents)
        );
        assert_eq!(
            setup_line(&with(json!({ "agent": "c1", "model": "sonnet", "session": {} })), &agents, Lang::Zh),
            "Claude Code · sonnet · 完全访问 · Plan 关闭"
        );
    }

    #[test]
    fn a_teams_problems_are_grouped_by_cause() {
        let employees = employees(vec![
            json!({ "id": "a", "name": "甲", "agent": "c2" }),
            json!({ "id": "b", "name": "乙", "agent": "c2" }),
            json!({ "id": "c", "name": "丙", "agent": "" }),
            json!({ "id": "d", "name": "丁", "agent": "c1" }),
        ]);
        let one = |id: &str| One::Employee(id.into());
        let who =
            [one("a"), one("b"), one("c"), one("d"), one("gone"), One::Agent("c2".into()), One::Agent("off".into())];
        let p = problems(&who, &employees, &agents(), Lang::Zh);
        let texts: Vec<&str> = p.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "有 2 个人已被删除，换成别人。",
                "还没绑 Agent：丙",
                "Agent「Codex」还没通过检查或没登录，用不了：甲、乙、Codex",
            ]
        );
        assert_eq!(p[2].action, "去检查");
        // An employee is fixed among the digital employees, an Agent's check among the Agents.
        assert_eq!(p.iter().map(|p| p.tab).collect::<Vec<_>>(), [FixAt::Employees, FixAt::Employees, FixAt::Agents]);
        assert_eq!(serde_json::to_value(&p[1]).unwrap()["tab"], "employees");
        assert!(problems(&[one("d")], &employees, &agents(), Lang::Zh).is_empty());
        assert_eq!(
            unavailable(&employees[0], &agents(), Lang::En).as_deref(),
            Some("Agent “Codex” hasn't passed its check")
        );
        assert_eq!(unavailable(&employees[2], &agents(), Lang::Zh).as_deref(), Some("还没有绑定 Agent"));
        assert_eq!(unavailable(&employees[3], &agents(), Lang::Zh), None);
    }

    /// Someone archived is offered nowhere, and says why.
    #[test]
    fn someone_archived_cannot_be_picked() {
        let on = json!({ "id": "pm", "agent": "c1", "lead": true });
        let mut pm: Employee = with(on);
        assert!(lead_choice(&pm, &agents()) && unavailable(&pm, &agents(), Lang::Zh).is_none());
        pm.archived_at = Some(1);
        assert!(!lead_choice(&pm, &agents()) && !member_choice(&pm, &agents()));
        assert_eq!(unavailable(&pm, &agents(), Lang::Zh).as_deref(), Some("已归档，恢复后才能用"));
    }

    #[test]
    fn a_new_team_starts_with_the_leads_group() {
        let mut employees = employees(vec![
            json!({ "id": "pm", "agent": "c1", "lead": true, "group": "产品研发" }),
            json!({ "id": "dev", "agent": "c1", "group": "产品研发" }),
            json!({ "id": "free", "agent": "c1", "group": "" }),
            json!({ "id": "w", "agent": "c1", "group": "写作", "lead": true }),
            json!({ "id": "none", "agent": "", "group": "写作" }),
            json!({ "id": "stale", "agent": "gone", "group": "" }),
        ]);
        let t = new_team(&employees, &agents());
        assert_eq!((t.lead.as_str(), t.members.clone()), ("pm", vec!["pm".to_string(), "dev".to_string()]));
        assert_eq!(t.groups["写作"], GroupTeam { members: vec!["w".into()], leads: vec!["w".into()] });
        let t = new_team(&employees[1..3], &agents());
        assert_eq!((t.lead.as_str(), t.members.len()), ("", 2), "no lead: every employee with an Agent");
        // A lead in no group takes every employee with an Agent.
        employees[0].group = String::new();
        assert_eq!(new_team(&employees, &agents()).members, ["pm", "dev", "free", "w"]);
    }
}
