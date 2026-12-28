//! What the `janus` command shows of the setup (`GET /api/setup-status`): the three things the
//! person's own agent sets up from a terminal (the agents and how they sign in, the agent each
//! digital employee runs on, the steward's model), what each can be set to, and what
//! is still left, worded in `lang`. The lines are the setup screens' (`dress_agent`,
//! `agents::readiness`); this only picks them out and adds the list of what is left.

use super::{catalog_label, dress_agent};
use crate::readiness;
use janus_agents::kinds::AgentKind;
use janus_agents::{AgentCheck, AgentPhase, AgentView};
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::tr;
use janus_base::util::s;
use janus_library::employee::{Employee, EmployeeView};
use serde_json::{Value, json};

/// The choices of an option the agent declared: `{value, name}` each.
fn choices(option: &Value) -> Value {
    json!(
        option["options"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|o| json!({ "value": o["value"], "name": o["name"] }))
            .collect::<Vec<_>>()
    )
}

/// One agent: its sign-in, its check, and what a digital employee on it can choose.
fn agent(c: &Value) -> Value {
    let controls: Vec<&Value> = c["options"]["controls"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let control =
        |x: &&Value| json!({ "id": x["id"], "name": x["name"], "default": x["default"], "options": choices(x) });
    let login = c["loginLabel"].is_string().then(|| {
        let kind = AgentKind::parse(s(&c["kind"]));
        json!({
            "method": c["loginLabel"], "state": c["login"]["state"], "loggedIn": c["loggedIn"],
            // The page to sign in on, for a kind whose sign-in gives one while it is under way.
            "link": c["loginLink"],
            "givesLink": kind.and_then(|k| k.profile().account_login.as_ref()).is_some_and(|l| !l.pages.is_empty()),
            // What the person has to agree to before it starts, for an account the whole Mac shares.
            "confirm": c["loginLine"]["confirm"]["text"],
            "note": if c["phaseNote"].is_null() { &c["loginNote"] } else { &c["phaseNote"] },
        })
    });
    json!({
        "id": c["id"], "kind": c["kind"], "name": c["name"], "auth": c["auth"],
        "phase": c["phase"], "pill": c["pill"]["text"], "summary": c["summary"], "checkNote": c["checkNote"],
        "checks": c["checks"],
        "source": c["source"], "baseUrl": c["baseUrl"], "api": c["api"], "model": c["model"],
        // Private values are named, not given (`env_text`).
        "envText": c["envText"],
        "secretsSet": c["secretsSet"],
        "login": login,
        "canLead": AgentKind::parse(s(&c["kind"])).is_some_and(|k| k.profile().can_lead()),
        "models": choices(&c["options"]["model"]),
        "defaultModel": c["options"]["model"]["current"],
        "efforts": choices(&c["options"]["effort"]),
        // Each model's own levels, where the check read them: `efforts` is the default model's.
        "effortsByModel": c["options"]["effortByModel"].as_object().map(|by| {
            by.iter().map(|(model, effort)| (model.clone(), choices(effort))).collect::<serde_json::Map<_, _>>()
        }),
        "permissions": controls.iter().filter(|x| x["permission"] == true).map(control).collect::<Vec<_>>(),
        "otherControls": controls.iter().filter(|x| x["permission"] != true).map(control).collect::<Vec<_>>(),
        // The path of its command chosen for it and its standing instructions.
        "commandPath": c["commandPath"], "prompt": c["prompt"],
    })
}

/// The kinds of agent and how each signs in, with the fields each way takes.
fn kinds(lang: Lang) -> Value {
    let all = janus_agents::catalog::kinds(lang);
    json!(
        all.as_array()
            .into_iter()
            .flatten()
            .map(|k| {
                let auths: Vec<Value> = k["auths"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|a| {
                        json!({
                            "id": a["id"], "label": catalog_label(lang, s(&a["label"])), "desc": a["desc"],
                            "login": a["login"] == true, "env": a["env"] == true, "template": a["template"],
                            "fields": a["fields"],
                        })
                    })
                    .collect();
                json!({
                    "id": k["id"], "name": k["name"], "note": k["note"], "unavailable": k["unavailable"],
                    "canLead": AgentKind::parse(s(&k["id"])).is_some_and(|k| k.profile().can_lead()),
                    "auths": auths,
                })
            })
            .collect::<Vec<_>>()
    )
}

/// What is left of the three, first to last: an agent that passed its check, the digital
/// employees on agents (one of them able to lead), the steward's model; and what only the
/// person can do in the app.
fn left(
    agents: &[AgentView],
    employees: &[impl AsRef<Employee>],
    steward: &Value,
    projects: usize,
    lang: Lang,
) -> Vec<String> {
    let mut out = agents_left(agents, lang);
    out.extend(employees_left(employees, agents, lang));
    out.extend(steward_left(steward, lang));
    if projects == 0 {
        out.push(here!(
            lang,
            "还没有项目：请用户在 Janus 应用里新建，要选一个本机目录",
            "No project yet: the person creates one in the Janus app, choosing a folder on this Mac"
        ));
    }
    out
}

/// What is left of the agents: one that passed its check, and each one's own state.
fn agents_left(agents: &[AgentView], lang: Lang) -> Vec<String> {
    let mut out = vec![];
    if !agents.iter().any(|c| c.phase == AgentPhase::Ok) {
        out.push(tr!(lang, "还没有通过检查的 Agent：先接入一个", "No agent has passed its check yet: add one first"));
    }
    for c in agents {
        let name = &c.agent.name;
        match c.phase {
            AgentPhase::Error => {
                let error = match c.agent.check_state() {
                    AgentCheck::Error { error, .. } => error,
                    _ => String::new(),
                };
                out.push(tr!(lang, "Agent「{name}」检查没通过：{error}", "Agent \"{name}\" failed its check: {error}"))
            }
            AgentPhase::Checking => out.push(tr!(lang, "Agent「{name}」正在检查", "Agent \"{name}\" is being checked")),
            AgentPhase::LoggingIn => out.push(tr!(
                lang,
                "Agent「{name}」在等用户在浏览器里登录",
                "Agent \"{name}\" is waiting for the person to sign in in the browser"
            )),
            AgentPhase::LoggedOut => {
                out.push(tr!(lang, "Agent「{name}」还没有登录", "Agent \"{name}\" is not signed in yet"))
            }
            AgentPhase::Unchecked => {
                out.push(tr!(lang, "Agent「{name}」还没有检查", "Agent \"{name}\" has not been checked"))
            }
            AgentPhase::Ok => {}
        }
    }
    out
}

/// What is left of the digital employees: an agent for each, each able to work, one able to lead.
fn employees_left(employees: &[impl AsRef<Employee>], agents: &[AgentView], lang: Lang) -> Vec<String> {
    let employees: Vec<&Employee> = employees.iter().map(AsRef::as_ref).collect();
    let mut out = vec![];
    let unbound: Vec<&str> =
        employees.iter().filter(|employee| employee.agent.is_empty()).map(|employee| employee.name.as_str()).collect();
    if !unbound.is_empty() {
        let names = unbound.join(lang.pick("、", ", "));
        out.push(tr!(
            lang,
            "这些数字员工还没有绑定 Agent：{names}",
            "These digital employees have no agent yet: {names}"
        ));
    }
    for employee in employees.iter().filter(|employee| !employee.agent.is_empty()) {
        if let Some(why) = readiness::unavailable(employee, agents, lang) {
            out.push(tr!(
                lang,
                "数字员工「{name}」：{why}",
                "Digital employee \"{name}\": {why}",
                name = employee.name
            ));
        }
    }
    if !employees.iter().any(|employee| readiness::lead_choice(employee, agents)) {
        let kinds = AgentKind::lead_names(lang);
        out.push(tr!(
            lang,
            "还没有能当负责人的数字员工：给一名数字员工绑定 {kinds}，并让它可以担任负责人",
            "No digital employee can lead yet: bind one to {kinds} and let it lead"
        ));
    }
    out
}

/// What is left of the steward: its model, then the person's consent and sources, in the app.
fn steward_left(steward: &Value, lang: Lang) -> Option<String> {
    match s(&steward["step"]) {
        "model" => Some(tr!(
            lang,
            "管家还没有配模型：接口格式、地址、模型和 API Key",
            "The Steward has no model yet: its API format, address, model and API key"
        )),
        "consent" => Some(tr!(
            lang,
            "管家的模型配好了：请用户在 Janus 应用的管家页读过隐私说明后自己同意，命令行不能代替",
            "The Steward's model is set: the person reads the privacy note on the Steward page of the Janus app and agrees there; the command cannot do it for them"
        )),
        "sources" => Some(tr!(
            lang,
            "管家还没有信息源：请用户在 Janus 应用的管家页添加",
            "The Steward reads no sources yet: the person adds them on the Steward page of the Janus app"
        )),
        _ => None,
    }
}

/// The command that runs this Janus's `janus` subcommands: the program serving, as the shell
/// takes it (quoted when its path has a space).
pub fn command() -> String {
    let exe = std::env::current_exe().map(|p| p.written()).unwrap_or_else(|_| "janus".into());
    if exe.contains(|c: char| c.is_whitespace() || c == '\'') {
        format!("'{}'", exe.replace('\'', r"'\''"))
    } else {
        exe
    }
}

/// What the app offers to copy for the person's own agent (Claude Code, Codex) to set Janus up:
/// one fixed request that starts with the command's guide. The person adds nothing; the agent
/// reads what is set and what is left itself (`janus status`).
pub fn by_agent(lang: Lang) -> Value {
    let command = command();
    json!({
        "command": command,
        "prompt": tr!(
            lang,
            "帮我配置 Janus。先运行 `{command} guide` 看说明，照说明做。",
            "Help me set up Janus. First run `{command} guide` and follow what it says."
        ),
    })
}

/// The answer of `GET /api/setup-status`. `agents` and `employees` are as `App` lists them, and
/// the archived employees are left out: there is nothing to set up of them;
/// `steward` is the `setup` part of the steward's view.
pub fn status(
    agents: Vec<AgentView>,
    employees: Vec<EmployeeView>,
    steward: &Value,
    projects: usize,
    lang: Lang,
) -> Value {
    let catalog = janus_agents::catalog::kinds(lang);
    let employees: Vec<EmployeeView> = employees.into_iter().filter(|v| !v.employee.archived()).collect();
    let left = left(&agents, &employees, steward, projects, lang);
    let listed: Vec<Value> = employees
        .iter()
        .map(|view| {
            let employee = &view.employee;
            json!({
                "id": employee.id, "name": employee.name, "duty": employee.duty, "group": employee.group,
                "agent": employee.agent, "model": employee.model, "effort": employee.effort, "session": employee.session,
                "lead": employee.lead, "canLead": readiness::lead_choice(employee, &agents),
                "setupLine": readiness::setup_line(employee, &agents, lang),
                "unavailable": readiness::unavailable(employee, &agents, lang),
            })
        })
        .collect();
    let dressed: Vec<Value> = agents
        .iter()
        .map(|view| {
            let mut c = json!(view);
            dress_agent(&mut c, &catalog, lang);
            agent(&c)
        })
        .collect();
    json!({
        "agents": dressed,
        "kinds": kinds(lang),
        "employees": listed,
        "steward": {
            "step": steward["step"], "api": steward["api"], "apis": steward["apis"],
            "baseUrl": steward["baseUrl"], "model": steward["model"], "keySet": steward["keySet"],
            "consented": steward["consented"],
        },
        "left": left,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing set up lists every first step; each agent's own state, each employee that cannot
    /// work and each steward step add their line; all done leaves nothing.
    #[test]
    fn what_is_left_follows_the_agents_employees_steward_and_projects() {
        let agent = |id: &str, phase: &str| {
            let phase = AgentPhase::parse(phase).unwrap();
            let status = if phase == AgentPhase::Error { "error" } else { "unchecked" };
            janus_agents::testkit::test_view(
                id,
                "codex",
                phase,
                json!({ "name": id.to_uppercase(), "status": status, "error": "401" }),
            )
        };
        let employee = |name: &str, agent: &str, lead: bool| -> Employee {
            janus_base::testkit::laid_over(json!({ "name": name, "agent": agent, "lead": lead }))
        };
        let none = left(&[], &[] as &[Employee], &json!({ "step": "model" }), 0, Lang::En);
        assert_eq!(
            none,
            [
                "No agent has passed its check yet: add one first",
                "No digital employee can lead yet: bind one to Codex, Claude Code or Grok and let it lead",
                "The Steward has no model yet: its API format, address, model and API key",
                here!("No project yet: the person creates one in the Janus app, choosing a folder on this Mac")
                    .as_str(),
            ]
        );

        let agents: Vec<AgentView> = ["ok", "error", "checking", "logging_in", "logged_out", "unchecked"]
            .iter()
            .enumerate()
            .map(|(i, phase)| agent(&format!("a{i}"), phase))
            .collect();
        let employees = [employee("Ada", "a0", true), employee("Bob", "", false), employee("Cy", "a1", false)];
        let steps = |step: &str| left(&agents, &employees, &json!({ "step": step }), 1, Lang::En);
        assert_eq!(
            steps("consent")[..],
            [
                "Agent \"A1\" failed its check: 401",
                "Agent \"A2\" is being checked",
                "Agent \"A3\" is waiting for the person to sign in in the browser",
                "Agent \"A4\" is not signed in yet",
                "Agent \"A5\" has not been checked",
                "These digital employees have no agent yet: Bob",
                "Digital employee \"Cy\": Agent “A1” hasn't passed its check",
                "The Steward's model is set: the person reads the privacy note on the Steward page of the Janus app and agrees there; the command cannot do it for them",
            ]
        );
        assert_eq!(
            steps("sources").last().map(String::as_str),
            Some("The Steward reads no sources yet: the person adds them on the Steward page of the Janus app")
        );
        let ready = left(&agents[..1], &employees[..1], &json!({ "step": "done" }), 1, Lang::Zh);
        assert!(ready.is_empty(), "{ready:?}");
    }
}
