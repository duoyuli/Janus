//! What the setup screens read about whether work can start: why a digital employee cannot run,
//! what keeps a team from running (grouped by cause), and the team a new team
//! starts with. Worked out once here for every client.

use janus_agents::{AgentPhase, AgentView};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::s;
use janus_library::employee::Employee;
use janus_library::team::Team;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// Where a problem is fixed: the settings page of the Agents or of the digital employees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FixAt {
    Agents,
    Employees,
}

/// One thing that keeps a team from running, and where to fix it.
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

/// Why `employee` cannot run: no Agent bound, or its Agent has not passed its check.
// @project-doc docs/interfaces/20261031-http_api.md#setup
pub fn unavailable(employee: &Employee, agents: &[AgentView], lang: Lang) -> Option<String> {
    let Some(c) = agent(agents, &employee.agent) else {
        return Some(lang.pick("还没有绑定 Agent", "No Agent bound yet").into());
    };
    let name = &c.agent.name;
    (!passed(c)).then(|| tr!(lang, "Agent「{name}」还没通过检查", "Agent “{name}” hasn't passed its check"))
}

/// What keeps `team` from running, grouped by cause: members whose employee was deleted,
/// employees with no Agent, and each Agent that has not passed its check or is not signed in (one
/// problem however many employees use it).
pub fn problems(team: &Team, employees: &[impl AsRef<Employee>], agents: &[AgentView], lang: Lang) -> Vec<Problem> {
    let l = lang;
    let and = l.pick("、", ", ");
    let fix = |text: String, action: &str, tab: FixAt| Problem { text, action: action.into(), tab };
    let members: Vec<Option<&Employee>> = team
        .members
        .iter()
        .map(|m| employees.iter().map(AsRef::as_ref).find(|employee| employee.id == m.employee))
        .collect();
    let mut out = vec![];
    let deleted = members.iter().filter(|employee| employee.is_none()).count();
    let settings = l.pick("打开数字员工设置", "Open Digital Employee Settings");
    if deleted > 0 {
        out.push(fix(
            tr!(
                l,
                "有 {deleted} 个数字员工已被删除，去团队设置里移除或换人。",
                "{deleted} digital employees were deleted. Remove or replace them in Team Settings."
            ),
            settings,
            FixAt::Employees,
        ));
    }
    let present: Vec<&Employee> = members.into_iter().flatten().collect();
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
                "Agent「{agent}」还没通过检查或没登录，这些数字员工跑不起来：{affected}",
                "Agent “{agent}” hasn't passed its check or isn't signed in, so these digital employees can't run: {affected}"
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
        .filter(|employee| !employee.agent.is_empty())
        .filter(|employee| group.is_none_or(|g| employee.group == g || employee.id == lead))
        .map(|employee| employee.id.clone())
        .collect();
    let mut groups: BTreeMap<String, GroupTeam> = BTreeMap::new();
    for employee in employees.iter().filter(|employee| !employee.group.is_empty()) {
        let g = groups.entry(employee.group.clone()).or_default();
        if agent(agents, &employee.agent).is_some() {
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
    employee.lead && agent(agents, &employee.agent).is_some()
}

/// Which step of 「开始使用 Janus」 (Get Started) one is: the app takes the person where it is done
/// (Settings › Agent, Settings › 数字员工, a new team).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GetStartedStep {
    Agent,
    Employees,
    Team,
}

/// One step of Get Started, as the app shows it, and whether it is done.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GetStartedProgress {
    pub id: GetStartedStep,
    pub text: String,
    pub done: bool,
}

/// Get Started: what a first goal needs, in order: an Agent that passed its check, digital
/// employees bound to an Agent (at least two, one of them able to lead), a team.
// @project-doc docs/architecture/20261217-macos_onboarding.md#guide
pub fn get_started(
    agents: &[AgentView],
    employees: &[impl AsRef<Employee>],
    teams: usize,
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
            id: GetStartedStep::Team, text: l.pick("新建团队", "New Team").into(), done: teams > 0
        },
    ]
}

/// The digital employees of one group, as the lists show them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EmployeeGroup {
    /// The group's name; empty for the employees in no group.
    pub group: String,
    /// Its name as the lists show it.
    pub title: String,
    /// Its employees by id, in the order they are listed.
    pub employees: Vec<String>,
}

/// The groups digital employees are listed under: named ones by name (numbers by value, case
/// ignored), then the employees in no group. Settings, the new-chat page and the team editor
/// list them this way.
// @project-doc docs/domains/20261031-agents_and_employees.md#employee_groups
pub fn employee_groups(employees: &[impl AsRef<Employee>], lang: Lang) -> Vec<EmployeeGroup> {
    let employees: Vec<&Employee> = employees.iter().map(AsRef::as_ref).collect();
    let mut named: Vec<&str> =
        employees.iter().map(|employee| employee.group.as_str()).filter(|g| !g.is_empty()).collect();
    named.sort_by(|a, b| natural(a, b));
    named.dedup();
    if employees.iter().any(|employee| employee.group.is_empty()) {
        named.push("");
    }
    named
        .into_iter()
        .map(|g| EmployeeGroup {
            group: g.into(),
            title: if g.is_empty() { lang.pick("未分组", "No Group").into() } else { g.into() },
            employees: employees
                .iter()
                .filter(|employee| employee.group == g)
                .map(|employee| employee.id.clone())
                .collect(),
        })
        .collect()
}

/// `a` before `b` as names read: case ignored, runs of digits by their value.
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    fn parts(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = vec![];
        for c in s.to_lowercase().chars() {
            let digit = c.is_ascii_digit();
            match out.last_mut() {
                Some((d, part)) if *d == digit => part.push(c),
                _ => out.push((digit, c.to_string())),
            }
        }
        out
    }
    let (x, y) = (parts(a), parts(b));
    for ((dx, px), (dy, py)) in x.iter().zip(y.iter()) {
        let o = match (dx, dy) {
            (true, true) => {
                let (nx, ny) = (px.trim_start_matches('0'), py.trim_start_matches('0'));
                nx.len().cmp(&ny.len()).then_with(|| nx.cmp(ny))
            }
            _ => px.cmp(py),
        };
        if o != std::cmp::Ordering::Equal {
            return o;
        }
    }
    x.len().cmp(&y.len()).then_with(|| a.cmp(b))
}

/// A team in a line: how many digital employees (and clones, when some have more
/// than one), and who leads.
pub fn team_line(team: &Team, employees: &[impl AsRef<Employee>], lang: Lang) -> String {
    let l = lang;
    let n = team.members.len();
    let clones: i64 =
        team.members.iter().map(|m| if m.employee == team.lead { 1 } else { m.clones.unwrap_or(1).max(1) }).sum();
    let count = if clones > n as i64 {
        tr!(l, "{n} 个数字员工（共 {clones} 个分身）", "Digital employees: {n} · Clones: {clones}")
    } else {
        tr!(l, "{n} 个数字员工", "Digital employees: {n}")
    };
    let lead = match employees
        .iter()
        .map(AsRef::as_ref)
        .find(|employee| !team.lead.is_empty() && employee.id == team.lead)
        .map(|employee| employee.name.as_str())
    {
        None => String::new(),
        Some(name) if name == l.pick("负责人", "Lead") => l.pick(" · 有负责人", " · Lead assigned").into(),
        Some(name) => tr!(l, " · 负责人：{name}", " · Lead: {name}"),
    };
    format!("{count}{lead}")
}

/// How much shared context a team has: none yet, or how many characters.
pub fn shared_context_status(team: &Team, lang: Lang) -> String {
    let n = team.shared_context.trim().chars().count();
    if n == 0 { lang.pick("还没写", "Empty").into() } else { tr!(lang, "{n} 字", "{n} characters") }
}

/// What the team page's 「关于你」 tile says: whether the team's runs get it.
pub fn about_you_status(team: &Team, lang: Lang) -> String {
    if team.about_you { lang.pick("带上", "On") } else { lang.pick("已关闭", "Off") }.into()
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
    fn get_started_groups_and_team_lines_read_as_the_lists_show_them() {
        let employees = employees(vec![
            json!({ "id": "pm", "name": "负责人", "agent": "c1", "lead": true, "group": "组10" }),
            json!({ "id": "dev", "name": "开发", "agent": "c1", "group": "组9" }),
            json!({ "id": "x", "name": "X", "agent": "", "group": "" }),
        ]);
        let steps = get_started(&agents(), &employees, 0, Lang::Zh);
        assert_eq!(steps.iter().map(|s| s.done).collect::<Vec<_>>(), [true, true, false]);
        assert_eq!(
            steps.iter().map(|s| s.id).collect::<Vec<_>>(),
            [GetStartedStep::Agent, GetStartedStep::Employees, GetStartedStep::Team]
        );
        assert_eq!(serde_json::to_value(&steps[2]).unwrap()["id"], "team");
        assert!(!get_started(&agents(), &employees[1..], 1, Lang::En)[1].done);
        let groups = employee_groups(&employees, Lang::En);
        let names: Vec<(&str, &str)> = groups.iter().map(|g| (g.group.as_str(), g.title.as_str())).collect();
        assert_eq!(names, [("组9", "组9"), ("组10", "组10"), ("", "No Group")]);
        assert_eq!(groups[2].employees, ["x"]);
        let team: Team = with(
            json!({ "lead": "pm", "members": [{ "employee": "pm" }, { "employee": "dev", "clones": 3 }], "sharedContext": " 两个字 ", "aboutYou": true }),
        );
        assert_eq!(team_line(&team, &employees, Lang::Zh), "2 个数字员工（共 4 个分身） · 有负责人");
        let ws1: Team = with(json!({ "lead": "dev", "members": [{ "employee": "dev" }] }));
        assert_eq!(team_line(&ws1, &employees, Lang::En), "Digital employees: 1 · Lead: 开发");
        assert_eq!(shared_context_status(&team, Lang::Zh), "3 字");
        assert_eq!(shared_context_status(&ws1, Lang::En), "Empty");
        assert_eq!(
            (about_you_status(&team, Lang::Zh), about_you_status(&ws1, Lang::En)),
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
        let team: Team = with(
            json!({ "members": [{ "employee": "a" }, { "employee": "b" }, { "employee": "c" }, { "employee": "d" }, { "employee": "gone" }] }),
        );
        let p = problems(&team, &employees, &agents(), Lang::Zh);
        let texts: Vec<&str> = p.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "有 1 个数字员工已被删除，去团队设置里移除或换人。",
                "还没绑 Agent：丙",
                "Agent「Codex」还没通过检查或没登录，这些数字员工跑不起来：甲、乙",
            ]
        );
        assert_eq!(p[2].action, "去检查");
        // An employee is fixed among the digital employees, an Agent's check among the Agents.
        assert_eq!(p.iter().map(|p| p.tab).collect::<Vec<_>>(), [FixAt::Employees, FixAt::Employees, FixAt::Agents]);
        assert_eq!(serde_json::to_value(&p[1]).unwrap()["tab"], "employees");
        let fine: Team = with(json!({ "members": [{ "employee": "d" }] }));
        assert!(problems(&fine, &employees, &agents(), Lang::Zh).is_empty());
        assert_eq!(
            unavailable(&employees[0], &agents(), Lang::En).as_deref(),
            Some("Agent “Codex” hasn't passed its check")
        );
        assert_eq!(unavailable(&employees[2], &agents(), Lang::Zh).as_deref(), Some("还没有绑定 Agent"));
        assert_eq!(unavailable(&employees[3], &agents(), Lang::Zh), None);
    }

    #[test]
    fn a_new_team_starts_with_the_leads_group() {
        let mut employees = employees(vec![
            json!({ "id": "pm", "agent": "c1", "lead": true, "group": "产品研发" }),
            json!({ "id": "dev", "agent": "c1", "group": "产品研发" }),
            json!({ "id": "free", "agent": "c1", "group": "" }),
            json!({ "id": "w", "agent": "c1", "group": "写作", "lead": true }),
            json!({ "id": "none", "agent": "", "group": "写作" }),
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
