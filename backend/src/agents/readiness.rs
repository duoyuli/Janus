//! What the setup screens read about whether work can start: why a digital employee cannot run,
//! what keeps a workspace's team from running (grouped by cause), and the team a new workspace
//! starts with. Worked out once here for every client.
// @project-doc docs/interfaces/20261031-http_api.md#setup

use crate::lang::{Lang, tr};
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

/// One thing that keeps a workspace's team from running, and where to fix it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Problem {
    pub text: String,
    /// The button that goes there.
    pub action: String,
    pub tab: FixAt,
}

/// The team a new workspace starts with, and each group's when one is taken as the team.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DefaultTeam {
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

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// The connection `id` names, when there is one.
fn connection<'a>(connections: &'a [Value], id: &str) -> Option<&'a Value> {
    connections.iter().find(|c| !id.is_empty() && s(&c["id"]) == id)
}

/// Why `employee` cannot run: no Agent bound, or its Agent has not passed its check.
pub fn unavailable(employee: &Value, connections: &[Value], lang: Lang) -> Option<String> {
    let Some(c) = connection(connections, s(&employee["connection"])) else {
        return Some(lang.pick("还没有绑定 Agent", "No Agent bound yet").into());
    };
    let name = s(&c["name"]);
    (s(&c["phase"]) != "ok").then(|| tr!(lang, "Agent「{name}」还没通过检查", "Agent “{name}” hasn't passed its check"))
}

/// What keeps `workspace`'s team from running, grouped by cause: members whose employee was deleted,
/// employees with no Agent, and each Agent that has not passed its check or is not signed in (one
/// problem however many employees use it).
pub fn problems(workspace: &Value, employees: &[Value], connections: &[Value], lang: Lang) -> Vec<Problem> {
    let l = lang;
    let and = l.pick("、", ", ");
    let fix = |text: String, action: &str, tab: FixAt| Problem { text, action: action.into(), tab };
    let members: Vec<Option<&Value>> = workspace["members"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| employees.iter().find(|r| s(&r["id"]) == s(&m["employee"])))
        .collect();
    let mut out = vec![];
    let deleted = members.iter().filter(|r| r.is_none()).count();
    let settings = l.pick("打开数字员工设置", "Open Digital Employee Settings");
    if deleted > 0 {
        out.push(fix(
            tr!(
                l,
                "有 {deleted} 个数字员工已被删除，去工作区设置里移除或换人。",
                "{deleted} digital employees were deleted. Remove or replace them in Workspace Settings."
            ),
            settings,
            FixAt::Employees,
        ));
    }
    let present: Vec<&Value> = members.into_iter().flatten().collect();
    let unbound: Vec<&str> = present
        .iter()
        .filter(|r| connection(connections, s(&r["connection"])).is_none())
        .map(|r| s(&r["name"]))
        .collect();
    if !unbound.is_empty() {
        let names = unbound.join(and);
        out.push(fix(tr!(l, "还没绑 Agent：{names}", "No Agent yet: {names}"), settings, FixAt::Employees));
    }
    let mut untested: Vec<(&str, Vec<&str>)> = vec![];
    for r in &present {
        let Some(c) = connection(connections, s(&r["connection"])) else { continue };
        if s(&c["phase"]) == "ok" {
            continue;
        }
        let name = s(&c["name"]);
        match untested.iter_mut().find(|(n, _)| *n == name) {
            Some((_, employees)) => employees.push(s(&r["name"])),
            None => untested.push((name, vec![s(&r["name"])])),
        }
    }
    for (agent, names) in untested {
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

/// The team a new workspace starts with, from the employees and the Agents they are bound to.
// @project-doc docs/domains/20261031-agents_and_employees.md#product_launch_employees
pub fn default_team(employees: &[Value], connections: &[Value]) -> DefaultTeam {
    let bound = |r: &&Value| connection(connections, s(&r["connection"])).is_some();
    let lead =
        employees.iter().find(|r| lead_choice(r, connections)).map(|r| s(&r["id"]).to_string()).unwrap_or_default();
    let has_agent: Vec<&Value> = employees.iter().filter(|r| !s(&r["connection"]).is_empty()).collect();
    let group = employees.iter().find(|r| s(&r["id"]) == lead).map(|r| s(&r["group"])).filter(|g| !g.is_empty());
    let members = has_agent
        .iter()
        .filter(|r| group.is_none_or(|g| s(&r["group"]) == g || s(&r["id"]) == lead))
        .map(|r| s(&r["id"]).to_string())
        .collect();
    let mut groups: BTreeMap<String, GroupTeam> = BTreeMap::new();
    for r in employees.iter().filter(|r| !s(&r["group"]).is_empty()) {
        let g = groups.entry(s(&r["group"]).to_string()).or_default();
        if bound(&r) {
            g.members.push(s(&r["id"]).to_string());
        }
        if lead_choice(r, connections) {
            g.leads.push(s(&r["id"]).to_string());
        }
    }
    DefaultTeam { lead, members, groups }
}

/// An employee's permission choices in its Agent's own words ("Sandbox Full access · Plan Off"): each
/// control the Agent marks as a permission, at the employee's value or the control's default.
pub fn perm_label(employee: &Value, connections: &[Value], lang: Lang) -> String {
    let Some(c) = connection(connections, s(&employee["connection"])) else { return String::new() };
    c["options"]["controls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| x["permission"] == true)
        .map(|x| {
            let v = match &employee["session"][s(&x["id"])] {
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
pub fn setup_line(employee: &Value, connections: &[Value], lang: Lang) -> String {
    let agent = connection(connections, s(&employee["connection"])).map(|c| s(&c["name"])).unwrap_or_default();
    let perms = perm_label(employee, connections, lang);
    [agent, s(&employee["model"]), perms.as_str()].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// Whether `employee` can be chosen to lead a workspace: marked to lead and bound to an Agent Janus
/// knows. Saving refuses the mark on an Agent without /goal (`Runtime::can_lead`), so the mark
/// says the Agent can lead.
pub fn lead_choice(employee: &Value, connections: &[Value]) -> bool {
    employee["lead"].as_bool().unwrap_or(false) && connection(connections, s(&employee["connection"])).is_some()
}

/// Which of the first steps one is: the app's guide has a page for each, and takes the person
/// where it is done (Settings › Agent, Settings › 数字员工, a new workspace).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepId {
    Agent,
    Employees,
    Workspace,
}

/// One step still to take before a first goal can run, and whether it is done.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Step {
    pub id: StepId,
    pub text: String,
    pub done: bool,
}

/// What a first goal needs, in order: an Agent that passed its check, digital employees bound to
/// an Agent (at least two, one of them able to lead), a workspace.
// @project-doc docs/architecture/20261206-macos_screens.md#screens
pub fn onboarding(connections: &[Value], employees: &[Value], workspaces: usize, lang: Lang) -> Vec<Step> {
    let bound: Vec<&Value> =
        employees.iter().filter(|r| connection(connections, s(&r["connection"])).is_some()).collect();
    let l = lang;
    vec![
        Step {
            id: StepId::Agent,
            text: l.pick("接入一个 Agent", "Connect an Agent").into(),
            done: connections.iter().any(|c| s(&c["phase"]) == "ok"),
        },
        Step {
            id: StepId::Employees,
            text: l.pick("定义数字员工（含一个负责人）", "Create Digital Employees, Including a Lead").into(),
            done: bound.iter().any(|r| r["lead"].as_bool().unwrap_or(false)) && bound.len() >= 2,
        },
        Step { id: StepId::Workspace, text: l.pick("新建工作区", "New Workspace").into(), done: workspaces > 0 },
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
/// ignored), then the employees in no group. Settings, the new-chat page and the workspace editor
/// list them this way.
// @project-doc docs/domains/20261031-agents_and_employees.md#employee_groups
pub fn employee_groups(employees: &[Value], lang: Lang) -> Vec<EmployeeGroup> {
    let mut named: Vec<&str> = employees.iter().map(|r| s(&r["group"])).filter(|g| !g.is_empty()).collect();
    named.sort_by(|a, b| natural(a, b));
    named.dedup();
    if employees.iter().any(|r| s(&r["group"]).is_empty()) {
        named.push("");
    }
    named
        .into_iter()
        .map(|g| EmployeeGroup {
            group: g.into(),
            title: if g.is_empty() { lang.pick("未分组", "No Group").into() } else { g.into() },
            employees: employees.iter().filter(|r| s(&r["group"]) == g).map(|r| s(&r["id"]).to_string()).collect(),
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

/// A workspace's team in a line: how many digital employees (and clones, when some have more
/// than one), and who leads.
pub fn team_line(workspace: &Value, employees: &[Value], lang: Lang) -> String {
    let l = lang;
    let lead = s(&workspace["lead"]);
    let members = workspace["members"].as_array().cloned().unwrap_or_default();
    let n = members.len();
    let clones: i64 = members
        .iter()
        .map(|m| if s(&m["employee"]) == lead { 1 } else { m["clones"].as_i64().unwrap_or(1).max(1) })
        .sum();
    let count = if clones > n as i64 {
        tr!(l, "{n} 个数字员工（共 {clones} 个分身）", "Digital employees: {n} · Clones: {clones}")
    } else {
        tr!(l, "{n} 个数字员工", "Digital employees: {n}")
    };
    let lead = match employees.iter().find(|r| !lead.is_empty() && s(&r["id"]) == lead).map(|r| s(&r["name"])) {
        None => String::new(),
        Some(name) if name == l.pick("负责人", "Lead") => l.pick(" · 有负责人", " · Lead assigned").into(),
        Some(name) => tr!(l, " · 负责人：{name}", " · Lead: {name}"),
    };
    format!("{count}{lead}")
}

/// How much shared context a workspace has: none yet, or how many characters.
pub fn shared_context_status(workspace: &Value, lang: Lang) -> String {
    let n = s(&workspace["sharedContext"]).trim().chars().count();
    if n == 0 { lang.pick("还没写", "Empty").into() } else { tr!(lang, "{n} 字", "{n} characters") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_first_steps_groups_and_team_lines_read_as_the_lists_show_them() {
        let employees = vec![
            json!({ "id": "pm", "name": "负责人", "connection": "c1", "lead": true, "group": "组10" }),
            json!({ "id": "dev", "name": "开发", "connection": "c1", "group": "组9" }),
            json!({ "id": "x", "name": "X", "connection": "", "group": "" }),
        ];
        let steps = onboarding(&conns(), &employees, 0, Lang::Zh);
        assert_eq!(steps.iter().map(|s| s.done).collect::<Vec<_>>(), [true, true, false]);
        assert_eq!(
            steps.iter().map(|s| s.id).collect::<Vec<_>>(),
            [StepId::Agent, StepId::Employees, StepId::Workspace]
        );
        assert_eq!(serde_json::to_value(&steps[2]).unwrap()["id"], "workspace");
        assert!(!onboarding(&conns(), &employees[1..], 1, Lang::En)[1].done);
        let groups = employee_groups(&employees, Lang::En);
        let names: Vec<(&str, &str)> = groups.iter().map(|g| (g.group.as_str(), g.title.as_str())).collect();
        assert_eq!(names, [("组9", "组9"), ("组10", "组10"), ("", "No Group")]);
        assert_eq!(groups[2].employees, ["x"]);
        let ws = json!({ "lead": "pm", "members": [{ "employee": "pm" }, { "employee": "dev", "clones": 3 }], "sharedContext": " 两个字 " });
        assert_eq!(team_line(&ws, &employees, Lang::Zh), "2 个数字员工（共 4 个分身） · 有负责人");
        let ws1 = json!({ "lead": "dev", "members": [{ "employee": "dev" }] });
        assert_eq!(team_line(&ws1, &employees, Lang::En), "Digital employees: 1 · Lead: 开发");
        assert_eq!(shared_context_status(&ws, Lang::Zh), "3 字");
        assert_eq!(shared_context_status(&ws1, Lang::En), "Empty");
    }

    #[test]
    fn a_employees_permission_line_reads_in_its_agents_words() {
        let conns = vec![json!({ "id": "c1", "options": { "controls": [
            { "id": "mode", "name": "模式", "permission": true, "default": "full",
              "options": [{ "value": "full", "name": "完全访问" }, { "value": "ro", "name": "只读" }] },
            { "id": "plan", "name": "Plan", "permission": true, "default": false },
            { "id": "model", "name": "模型", "permission": false, "default": "x" },
        ] } })];
        let employee = json!({ "connection": "c1", "lead": true, "session": { "mode": "ro" } });
        assert_eq!(perm_label(&employee, &conns, Lang::Zh), "只读 · Plan 关闭");
        assert_eq!(perm_label(&json!({ "connection": "c1", "session": {} }), &conns, Lang::En), "完全访问 · Plan Off");
        assert_eq!(perm_label(&json!({ "connection": "gone" }), &conns, Lang::Zh), "");
        assert!(lead_choice(&employee, &conns) && !lead_choice(&json!({ "lead": true, "connection": "" }), &conns));
        let named = vec![json!({ "id": "c1", "name": "Claude Code", "options": conns[0]["options"] })];
        assert_eq!(
            setup_line(&json!({ "connection": "c1", "model": "sonnet", "session": {} }), &named, Lang::Zh),
            "Claude Code · sonnet · 完全访问 · Plan 关闭"
        );
    }

    fn conns() -> Vec<Value> {
        vec![
            json!({ "id": "c1", "name": "Claude", "phase": "ok" }),
            json!({ "id": "c2", "name": "Codex", "phase": "untested" }),
        ]
    }

    #[test]
    fn a_workspaces_problems_are_grouped_by_cause() {
        let employees = vec![
            json!({ "id": "a", "name": "甲", "connection": "c2" }),
            json!({ "id": "b", "name": "乙", "connection": "c2" }),
            json!({ "id": "c", "name": "丙", "connection": "" }),
            json!({ "id": "d", "name": "丁", "connection": "c1" }),
        ];
        let ws = json!({ "members": [{ "employee": "a" }, { "employee": "b" }, { "employee": "c" }, { "employee": "d" }, { "employee": "gone" }] });
        let p = problems(&ws, &employees, &conns(), Lang::Zh);
        let texts: Vec<&str> = p.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "有 1 个数字员工已被删除，去工作区设置里移除或换人。",
                "还没绑 Agent：丙",
                "Agent「Codex」还没通过检查或没登录，这些数字员工跑不起来：甲、乙",
            ]
        );
        assert_eq!(p[2].action, "去检查");
        // An employee is fixed among the digital employees, an Agent's check among the Agents.
        assert_eq!(p.iter().map(|p| p.tab).collect::<Vec<_>>(), [FixAt::Employees, FixAt::Employees, FixAt::Agents]);
        assert_eq!(serde_json::to_value(&p[1]).unwrap()["tab"], "employees");
        assert!(problems(&json!({ "members": [{ "employee": "d" }] }), &employees, &conns(), Lang::Zh).is_empty());
        assert_eq!(
            unavailable(&employees[0], &conns(), Lang::En).as_deref(),
            Some("Agent “Codex” hasn't passed its check")
        );
        assert_eq!(unavailable(&employees[2], &conns(), Lang::Zh).as_deref(), Some("还没有绑定 Agent"));
        assert_eq!(unavailable(&employees[3], &conns(), Lang::Zh), None);
    }

    #[test]
    fn a_new_workspace_starts_with_the_leads_group() {
        let employees = vec![
            json!({ "id": "pm", "connection": "c1", "lead": true, "group": "产品研发" }),
            json!({ "id": "dev", "connection": "c1", "group": "产品研发" }),
            json!({ "id": "free", "connection": "c1", "group": "" }),
            json!({ "id": "w", "connection": "c1", "group": "写作", "lead": true }),
            json!({ "id": "none", "connection": "", "group": "写作" }),
        ];
        let t = default_team(&employees, &conns());
        assert_eq!((t.lead.as_str(), t.members.clone()), ("pm", vec!["pm".to_string(), "dev".to_string()]));
        assert_eq!(t.groups["写作"], GroupTeam { members: vec!["w".into()], leads: vec!["w".into()] });
        // A lead in no group takes every employee with an Agent.
        let mut ungrouped = employees.clone();
        ungrouped[0]["group"] = json!("");
        assert_eq!(default_team(&ungrouped, &conns()).members, ["pm", "dev", "free", "w"]);
        // No lead: every employee with an Agent.
        let t = default_team(&employees[1..3], &conns());
        assert_eq!((t.lead.as_str(), t.members.len()), ("", 2));
    }
}
