//! What the setup screens show, written for the client's language on top of the setup objects:
//! each agent's line, its check as a list of steps, its environment as text and the icons of its
//! permission choices; each digital employee's line and the line of its model (its
//! permission line and the groups the lists show are `setup::readiness`'s). The Mac app draws these as they come.

use crate::readiness;
use janus_agents::AgentView;
use janus_agents::kinds::{Account, AgentKind};
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use janus_base::tr;
use janus_base::util::s;
use janus_library::employee::usage::Usage;
use janus_library::employee::{Employee, EmployeeView};
use janus_library::preset::Preset;
use janus_library::project::Project;
use janus_model::who::One;
use serde::Serialize;
use serde_json::{Value, json};

pub mod status;

#[cfg(test)]
mod tests;

/// The steps of an agent's check, in order, by the name the check records them under.
const CHECK_STEPS: [(&str, &str); 6] = [
    ("运行组件", "Runtime"),
    ("启动命令", "Launch Command"),
    ("凭据", "Credentials"),
    ("启动 Agent", "Start Agent"),
    ("打开会话", "Open Session"),
    ("试运行", "Trial Run"),
];

/// A label of the agent catalog (`agents::catalog::kinds`) in `lang`.
fn catalog_label(lang: Lang, label: &str) -> String {
    let en = match label {
        "复制本机配置" => "Copy Local Settings",
        "共用本机 Google 登录" => "This Mac's Google Sign-in",
        "共用这台电脑的 Google 登录" => "This Computer's Google Sign-in",
        "自定义 API" => "Custom API",
        "Claude 订阅" => "Claude Subscription",
        "Claude 账号" => "Claude Account",
        "Grok 账号" => "Grok Account",
        "Google 账号" => "Google Account",
        other => other,
    };
    lang.pick(label, en).to_string()
}

/// The session controls the agent declared, from its session `options`.
fn controls(options: &Value) -> Vec<&Value> {
    options["controls"].as_array().map(|a| a.iter().collect()).unwrap_or_default()
}

fn is_permission(x: &Value) -> bool {
    x["permission"] == true
}

/// The line under an agent's name: its kind, how it signs in, how many models it offers and its
/// permission modes in its own words.
pub fn agent_summary(c: &Value, kind: Option<&Value>, lang: Lang) -> String {
    let mut parts: Vec<String> = vec![];
    if let Some(k) = kind {
        parts.push(s(&k["name"]).to_string());
        if let Some(a) = k["auths"].as_array().and_then(|a| a.iter().find(|a| a["id"] == c["auth"])) {
            parts.push(catalog_label(lang, s(&a["label"])));
        }
    }
    let options = &c["options"];
    if !options["model"].is_null() {
        let n = options["model"]["options"].as_array().map_or(0, Vec::len);
        parts.push(tr!(lang, "{n} 个模型", "Models: {n}"));
    }
    if !options.is_null() {
        let perms: Vec<&Value> = controls(options).into_iter().filter(|x| is_permission(x)).collect();
        parts.push(if options["controls"].is_null() {
            lang.pick("未读取权限模式", "Permission modes not loaded").into()
        } else if perms.is_empty() {
            lang.pick("无权限模式", "No permission modes").into()
        } else {
            perms
                .iter()
                .map(|x| {
                    if x["type"] == "boolean" {
                        s(&x["name"]).to_string()
                    } else {
                        x["options"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|o| s(&o["name"]).to_string())
                            .collect::<Vec<_>>()
                            .join(" / ")
                    }
                })
                .collect::<Vec<_>>()
                .join(lang.pick("；", " · "))
        });
    }
    parts.join(lang.pick("，", ", "))
}

/// The steps of the agent's check as a list to show: each recorded step with how it went, and
/// while the check runs the steps still to come. Empty before any check.
pub fn check_steps(c: &Value, lang: Lang) -> Vec<Value> {
    let done = c["check"].as_array().cloned().unwrap_or_default();
    if done.is_empty() {
        return vec![];
    }
    let checking = c["status"] == "checking";
    CHECK_STEPS
        .iter()
        .filter_map(|(zh, en)| {
            let step = done.iter().find(|d| d["step"] == *zh);
            let state = match step.map(|d| &d["ok"]) {
                Some(Value::Bool(true)) => "ok",
                Some(Value::Bool(false)) => "failed",
                Some(_) => "running",
                None if checking => "pending",
                None => return None,
            };
            Some(json!({
                "step": lang.pick(zh, en),
                "state": state,
                "detail": step.map(|d| s(&d["detail"])).unwrap_or(""),
            }))
        })
        .collect()
}

/// The icon of a permission choice, and whether it lets the agent do more than the others; what a
/// choice means is the agent's own call, so this reads its value and name.
fn permission_icon(o: &Value) -> (&'static str, bool) {
    let v = format!("{} {}", s(&o["value"]), s(&o["name"])).to_lowercase();
    let read_only = ["readonly", "read-only", "read_only", "read only"].iter().any(|p| v.contains(p));
    if read_only {
        ("eye", false)
    } else if ["full", "bypass", "always", "yolo", "danger", "dontask", "skip"].iter().any(|p| v.contains(p)) {
        ("exclamationmark.shield", true)
    } else if v.contains("edit") {
        ("pencil", false)
    } else {
        ("checkmark.shield", false)
    }
}

/// How the agent's last check ended, for the app to say when a check it watched stops running:
/// passed, failed and why, or cut off (a save of the agent or a restart); none while it runs.
fn check_note(c: &Value, lang: Lang) -> Option<String> {
    let name = s(&c["name"]);
    let error = s(&c["error"]);
    match s(&c["status"]) {
        "checking" => None,
        "ok" => Some(tr!(lang, "{name} 检查通过", "{name} passed the check")),
        "error" => Some(tr!(lang, "{name} 检查未通过：{error}", "{name} failed the check: {error}")),
        _ => Some(tr!(
            lang,
            "{name} 的检查没有完成，需要时重新检查",
            "The check of {name} did not finish. Check again if needed."
        )),
    }
}

/// What the agent card says under its line in its phase, beside the button that moves it on:
/// how to finish a sign-in under way, that it is not signed in, that it has not been checked. None
/// in the other phases, which show the check's steps or what its failure means instead.
fn phase_note(phase: janus_agents::AgentPhase, login: &str, last: Option<String>, lang: Lang) -> Option<String> {
    use janus_agents::AgentPhase as P;
    match phase {
        P::LoggingIn => Some(tr!(
            lang,
            "在浏览器里登录 {login}，完成后自动检查。最多等 {minutes} 分钟。",
            "Finish signing in to {login} in the browser; it checks itself when you're done. It waits up to {minutes} minutes.",
            minutes = LOGIN_MINUTES
        )),
        P::LoggedOut => Some(last.unwrap_or_else(|| tr!(lang, "还没有登录 {login}。", "Not signed in to {login}."))),
        P::Unchecked => Some(
            lang.pick(
                "还没有检查配置，读到模型后才能给数字员工使用。",
                "Check the configuration to load the models available to digital employees.",
            )
            .into(),
        ),
        P::Checking | P::Ok | P::Error => None,
    }
}

/// A line the setup screens show of an agent's check where its results go, and whether it is the
/// link that starts a check (`check`) or only says how things stand.
#[derive(Serialize)]
pub struct Hint {
    pub text: String,
    pub tone: janus_base::pill::Tone,
    pub check: bool,
}

impl Hint {
    fn says(text: impl Into<String>) -> Hint {
        Hint { text: text.into(), tone: janus_base::pill::Tone::Gray, check: false }
    }
    fn checks(text: impl Into<String>) -> Hint {
        Hint { check: true, ..Hint::says(text) }
    }
}

/// Where the digital employee editor's model menu would be while the check has read no models:
/// that it is reading them, that the check failed, or that a check reads them. None once it has.
fn models_hint(c: &Value, lang: Lang) -> Option<Hint> {
    if c["options"]["model"]["options"].as_array().is_some_and(|o| !o.is_empty()) {
        return None;
    }
    Some(match s(&c["status"]) {
        "checking" => Hint::says(lang.pick("读取模型中…", "Loading models…")),
        "error" => Hint::checks(lang.pick("检查没通过，再查一次", "Check failed · Check again")),
        _ => Hint::checks(lang.pick("检查 Agent 以读取模型", "Check the Agent to load its models")),
    })
}

/// Where the editor's permission modes would be while the check has read none: that it is reading
/// them, or that they are not read yet (with the link to check). Once they are, only that
/// a kind takes them as a session opens (`Profile::opening_modes`).
fn permissions_hint(c: &Value, lang: Lang) -> Option<Hint> {
    let name = s(&c["name"]);
    if s(&c["status"]) == "checking" {
        Some(Hint::says(tr!(lang, "正在检查 {name}，读取它的权限模式…", "Checking {name} to load permission modes…")))
    } else if c["options"]["controls"].is_null() {
        Some(Hint {
            tone: janus_base::pill::Tone::Amber,
            ..Hint::checks(tr!(
                lang,
                "还没有读取 {name} 的权限模式。",
                "Permission modes for {name} have not been loaded."
            ))
        })
    } else if AgentKind::parse(s(&c["kind"])).is_some_and(|k| !k.profile().opening_modes.is_empty()) {
        Some(Hint::says(lang.pick(
            "改了权限，从新开的会话起生效；已经打开的会话不变。",
            "A changed permission mode takes effect in new sessions; open ones keep theirs.",
        )))
    } else {
        None
    }
}

/// Beside the Agent editor's check steps: that the check is running, or the link to run it again.
fn check_hint(c: &Value, lang: Lang) -> Hint {
    if s(&c["status"]) == "checking" {
        Hint::says(lang.pick("检查中…", "Checking…"))
    } else {
        Hint::checks(lang.pick("重新检查", "Check Again"))
    }
}

/// How long a sign-in waits, as the person reads it.
const LOGIN_MINUTES: u64 = janus_agents::login::LOGIN_WAIT.as_secs() / 60;

/// How the agent's last sign-in (`login`, the method's name) came to nothing: stopped, failed and
/// why, or not finished in time. None while one is under way, after one that worked and before any.
fn login_note(c: &Value, login: &str, lang: Lang) -> Option<String> {
    match janus_agents::LoginState::parse(s(&c["login"]["state"]))? {
        janus_agents::LoginState::Cancelled => Some(tr!(
            lang,
            "已取消登录 {login}，需要时再登录。",
            "Sign-in to {login} cancelled. Sign in when you need it."
        )),
        janus_agents::LoginState::Failed => Some(tr!(
            lang,
            "没能登录 {login}：{error}。可以再试一次。",
            "Signing in to {login} did not work: {error}. You can try again.",
            error = s(&c["login"]["error"])
        )),
        janus_agents::LoginState::Timeout => Some(tr!(
            lang,
            "{minutes} 分钟内没有在浏览器里登录 {login}，已经停下。可以再试一次。",
            "The sign-in to {login} was not finished in the browser within {minutes} minutes and was stopped. You can try again.",
            minutes = LOGIN_MINUTES
        )),
        janus_agents::LoginState::Running | janus_agents::LoginState::Done => None,
    }
}

/// What signing in to an account every agent of `kind` on this Mac shares changes; none for a kind
/// whose agents each have their own.
fn shared_note(kind: AgentKind, lang: Lang) -> Option<String> {
    let login = kind.profile().account_login.as_ref()?;
    matches!(login.account, Account::Shared { .. }).then(|| {
        here!(
            lang,
            "登录会改变这台 Mac 上 {0} 当前的账号，所有 {0} Agent 一起变（用 API Key 的除外）。",
            "Signing in changes the account {0} uses on this Mac, for every {0} Agent at once (except those with an API key).",
            kind.profile().name()
        )
    })
}

/// What the app asks before it starts a sign-in to a shared account.
fn login_confirm(note: &str, login: &str, lang: Lang) -> Value {
    json!({
        "title": tr!(lang, "登录 {login}？", "Sign in to {login}?"),
        "text": note,
        "ok": lang.pick("登录", "Sign In"),
    })
}

/// The words of an account sign-in (`login`, the method's name): whether it is signed in, the
/// editor's button and the card menu's item, neither while one is under way.
fn login_line(c: &Value, phase: janus_agents::AgentPhase, login: &str, lang: Lang) -> Value {
    if phase == janus_agents::AgentPhase::LoggingIn {
        json!({ "text": lang.pick("正在浏览器里登录。", "Signing in in the browser."), "button": null, "menu": null })
    } else if c["loggedIn"] == true {
        json!({
            "text": tr!(lang, "已登录 {login}。", "Signed in to {login}."),
            "button": lang.pick("重新登录", "Sign In Again"),
            "menu": tr!(lang, "重新登录 {login}", "Sign In Again to {login}"),
        })
    } else {
        json!({
            "text": lang.pick("还没有登录。", "Not signed in."),
            "button": lang.pick("现在登录", "Sign In Now"),
            "menu": tr!(lang, "登录 {login}", "Sign In to {login}"),
        })
    }
}

/// What deleting agent `id` does to the digital employees on it, for the confirmation: they lose
/// their Agent and need another. None when no employee uses it.
fn delete_note(id: &str, employees: &[impl AsRef<Employee>], lang: Lang) -> Option<String> {
    let used: Vec<&str> =
        employees.iter().map(AsRef::as_ref).filter(|e| e.agent == id).map(|e| e.name.as_str()).collect();
    if used.is_empty() {
        return None;
    }
    let names = used.join(lang.pick("、", ", "));
    Some(tr!(
        lang,
        "这些数字员工正在使用它，删除后会变成未绑定，需要重新选择 Agent：{names}",
        "Deleting this Agent removes it from these digital employees. Assign them another Agent: {names}"
    ))
}

/// What keeps an agent from working and what to do (`janus_agents::sign_in`): its check failed, or
/// its sign-in was refused since it passed (`expired`).
fn agent_problem(c: &Value, expired: bool, lang: Lang) -> Option<janus_base::problem::Problem> {
    let who = janus_base::problem::agent::Who { name: s(&c["name"]), agent: Some(s(&c["id"])) };
    if expired {
        return Some(janus_agents::sign_in::refused(who, lang));
    }
    (s(&c["status"]) == "error")
        .then(|| janus_agents::sign_in::check_failed(s(&c["error"]), s(&c["errorLog"]), who, lang))
}

/// Add what the setup screens show of an agent (`c`, as `App::agents` gives it).
pub fn dress_agent(c: &mut Value, kinds: &Value, lang: Lang) {
    let kind = kinds.as_array().and_then(|k| k.iter().find(|k| k["id"] == c["kind"]));
    let phase = janus_agents::AgentPhase::parse(s(&c["phase"])).unwrap_or(janus_agents::AgentPhase::Unchecked);
    let ok = phase == janus_agents::AgentPhase::Ok;
    let expired = ok && !c["signedOutAt"].is_null();
    c["pill"] = json!(if expired {
        janus_agents::sign_in::pill(lang)
    } else if ok && !c["outOfQuotaAt"].is_null() {
        janus_agents::quota::pill(lang)
    } else {
        phase.pill(lang)
    });
    c["checkNote"] = json!(check_note(c, lang));
    c["problem"] = json!(agent_problem(c, expired, lang));
    c["summary"] = json!(agent_summary(c, kind, lang));
    c["checks"] = json!(check_steps(c, lang));
    c["envText"] = json!(janus_agents::env_text::env_text(&c["env"]));
    let login = kind
        .and_then(|k| k["auths"].as_array())
        .and_then(|a| a.iter().find(|a| a["id"] == c["auth"] && a["login"] == true));
    c["loginLabel"] = login.map_or(Value::Null, |a| json!(catalog_label(lang, s(&a["label"]))));
    let last = c["loginLabel"].as_str().and_then(|label| login_note(c, label, lang));
    let shared = AgentKind::parse(s(&c["kind"])).filter(|_| login.is_some()).and_then(|kind| shared_note(kind, lang));
    let mut note = phase_note(phase, s(&c["loginLabel"]), last.clone(), lang);
    if let (janus_agents::AgentPhase::LoggedOut, Some(note), Some(shared)) = (phase, &mut note, &shared) {
        note.push_str(lang.pick("", " "));
        note.push_str(shared);
    }
    c["phaseNote"] = json!(note);
    // Signed out, the phase says it; signed in, it is what became of signing in again.
    c["loginNote"] = json!(last.filter(|_| c["loggedIn"] == true));
    c["loginLine"] = match c["loginLabel"].as_str() {
        Some(label) => login_line(c, phase, label, lang),
        None => Value::Null,
    };
    if let (Some(note), Some(label)) = (shared, c["loginLabel"].as_str()) {
        c["loginLine"]["confirm"] = login_confirm(&note, label, lang);
    }
    c["modelsHint"] = json!(models_hint(c, lang));
    c["permissionsHint"] = json!(permissions_hint(c, lang));
    c["checkHint"] = json!(check_hint(c, lang));
    let opening_modes = AgentKind::parse(s(&c["kind"])).map_or(&[][..], |k| k.profile().opening_modes);
    if let Some(ctrls) = c["options"]["controls"].as_array_mut() {
        for x in ctrls.iter_mut().filter(|x| x["permission"] == true) {
            for o in x["options"].as_array_mut().into_iter().flatten() {
                let (icon, widens) = permission_icon(o);
                o["icon"] = json!(icon);
                o["widens"] = json!(widens);
                if let Some(mode) = opening_modes.iter().find(|m| o["value"] == m.value) {
                    o["desc"] = json!(lang.pick(mode.says.0, mode.says.1));
                }
            }
        }
    }
}

/// What the lists show of a digital employee besides its record: its line (what it
/// does, its permission choices as `readiness::perm_label` words them, whether it has
/// instructions) and the line of its model (none when it has no Agent).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeLines {
    pub line: String,
    pub model_line: Option<String>,
}

pub fn employee_lines(employee: &Employee, agents: &[AgentView], lang: Lang) -> EmployeeLines {
    let c = agents.iter().find(|c| !employee.agent.is_empty() && c.agent.id == employee.agent);
    let mut line = vec![if employee.duty.is_empty() {
        lang.pick("还没有填写职责", "No duty specified").to_string()
    } else {
        employee.duty.clone()
    }];
    line.push(readiness::perm_label(employee, agents, lang));
    if !employee.prompt.is_empty() {
        line.push(lang.pick("提示词", "Prompt").into());
    }
    line.retain(|t| !t.is_empty());
    let model_line = c.map(|c| {
        let current = s(&c.options["model"]["current"]);
        let model = match (employee.model.as_str(), current) {
            (m, _) if !m.is_empty() => m.to_string(),
            (_, cur) if !cur.is_empty() => cur.to_string(),
            _ => lang.pick("默认模型", "Default Model").to_string(),
        };
        let effort = &employee.effort;
        if effort.is_empty() { model } else { format!("{model}{}", tr!(lang, "，{effort}", ", {effort}")) }
    });
    EmployeeLines { line: line.join(" · "), model_line }
}

/// What the digital employee editor shows of the draft being edited (`POST /api/employees/draft`):
/// whether it may lead (it is bound to an Agent of a kind that can, `Profile::can_lead`) and the
/// line under that switch, and its Agent's session controls split into permission
/// modes and other options, each with the value the draft gives it (the control's default when the
/// draft leaves it open); and the one of `employees` whose duty reads much the same (`similar`),
/// for the person to use instead. A select left with one option (Codex's Collaboration mode once Plan is
/// taken out) offers no choice and is not shown, as in a session's controls.
pub fn employee_draft(draft: &Value, agents: &[AgentView], employees: &[impl AsRef<Employee>], lang: Lang) -> Value {
    let c = agents.iter().find(|c| !s(&draft["agent"]).is_empty() && c.agent.id == s(&draft["agent"]));
    let with_value = |x: &&Value| {
        let mut x = (*x).clone();
        let chosen = &draft["session"][s(&x["id"])];
        x["value"] = if chosen.is_null() { x["default"].clone() } else { chosen.clone() };
        x
    };
    let all: Vec<&Value> = c
        .map(|c| controls(&c.options))
        .unwrap_or_default()
        .into_iter()
        .filter(|x| x["type"] == "boolean" || x["options"].as_array().is_some_and(|o| o.len() > 1))
        .collect();
    let permissions: Vec<Value> = all.iter().filter(|x| is_permission(x)).map(with_value).collect();
    let others: Vec<Value> = all.iter().filter(|x| !is_permission(x)).map(with_value).collect();
    let kind = c.map(|c| c.agent.kind);
    json!({
        "canLead": kind.is_some_and(|k| k.profile().can_lead()),
        "leadNote": match kind {
            Some(r) if r.profile().can_lead() => lang
                .pick("用 /goal 推进目标，需要时编排协作者", "Use /goal to pursue the goal and coordinate collaborators as needed")
                .to_string(),
            Some(r) => tr!(
                lang,
                "{} 不能担任负责人，可以做协作者、对话和值班",
                "{} can't lead; it works as a collaborator, in chats and on Loops",
                r.profile().name()
            ),
            None => lang.pick("绑定 Agent 后才能担任负责人", "Bind an Agent before this employee can lead").to_string(),
        },
        "permissions": permissions,
        "others": others,
        "similar": janus_library::employee::similar::similar(s(&draft["id"]), s(&draft["duty"]), employees)
            .map(|e| SimilarEmployee {
                line: tr!(lang, "和「{}」很像：{}", "Much like {}: {}", e.name, e.duty),
                id: &e.id,
                name: &e.name,
                duty: &e.duty,
            }),
    })
}

/// Someone who already does much what the draft is for, and that in a line.
#[derive(Serialize)]
struct SimilarEmployee<'a> {
    id: &'a str,
    name: &'a str,
    duty: &'a str,
    line: String,
}

/// A project with what the Agent its work goes to is called (`Library::who_name`).
pub struct ProjectWho {
    pub project: Project,
    pub name: String,
}

/// Everything the setup screens need in one answer (`GET /api/setup`): each employee with why it
/// cannot run, how much it is used and what keeps it from being deleted (`use_of`), those most at
/// work lately first, each project and team preset with what keeps its Agent or its people from working, and the
/// employee groups, none of which has anyone archived, and the way into a chat with 项目主控
/// (`projectHub`), null when it is not there.
pub fn setup(
    agents: Vec<AgentView>,
    employees: Vec<EmployeeView>,
    use_of: impl Fn(&Employee) -> (Usage, Option<Problem>),
    projects: Vec<ProjectWho>,
    presets: Vec<Preset>,
    lang: Lang,
) -> Value {
    // Who is put in charge does not change with who worked most.
    let leads = readiness::leads(&employees, &agents);
    let mut used: Vec<_> = employees
        .into_iter()
        .map(|view| {
            let of = use_of(&view.employee);
            (view, of)
        })
        .collect();
    used.sort_by_key(|(_, (usage, _))| std::cmp::Reverse(usage.runs30));
    let (employees, uses): (Vec<EmployeeView>, Vec<(Usage, Option<Problem>)>) = used.into_iter().unzip();
    let listed: Vec<SetupEmployee> = employees
        .iter()
        .zip(uses)
        .map(|(view, (usage, in_use))| {
            let employee = &view.employee;
            let presets: Vec<Named> = presets
                .iter()
                .filter(|p| p.seats.iter().any(|s| s.who.employee() == Some(&employee.id)))
                .map(|p| Named { id: &p.id, name: &p.name })
                .collect();
            SetupEmployee {
                unavailable: readiness::unavailable(employee, &agents, lang),
                lead_note: readiness::lead_note(&One::Employee(employee.id.clone()), &employees, &agents, lang),
                perm_label: readiness::perm_label(employee, &agents, lang),
                setup_line: readiness::setup_line(employee, &agents, lang),
                member_choice: readiness::member_choice(employee, &agents),
                lines: employee_lines(employee, &agents, lang),
                usage,
                in_use,
                spare: presets.is_empty() && !employee.archived(),
                presets,
                archived: employee.archived(),
                employee: view,
            }
        })
        .collect();
    let project_views: Vec<SetupProject> = projects
        .iter()
        .map(|p| SetupProject {
            who_name: &p.name,
            problems: readiness::problems(&[p.project.who.clone().into()], &employees, &agents, lang),
            shared_context_status: readiness::shared_context_status(&p.project, lang),
            about_you_status: readiness::about_you_status(&p.project, lang),
            project: &p.project,
        })
        .collect();
    let preset_views: Vec<SetupPreset> = presets
        .iter()
        .map(|preset| {
            let team = preset.team();
            SetupPreset {
                line: readiness::team_line(&team, &employees, &agents, lang),
                problems: readiness::team_problems(&team, &employees, &agents, lang),
                delete_note: lang.pick("做过的事不受影响。", "Work already done is not affected.").into(),
                preset,
            }
        })
        .collect();
    let kinds = janus_agents::catalog::kinds(lang);
    // An Agent itself, as a chat with it runs: on its default permission mode, if it can run.
    let agent_views: Vec<Value> = agents
        .iter()
        .map(|view| {
            let bare = Employee { agent: view.agent.id.clone(), ..Employee::default() };
            let mut c = json!(view);
            dress_agent(&mut c, &kinds, lang);
            c["computerUse"] = json!(view.computer_use.as_ref().map(|s| janus_agents::computer_use::view::line(
                s,
                janus_base::sys::Os::HERE,
                lang
            )));
            c["quota"] = json!(view.quota.as_ref().and_then(|q| janus_agents::quota::view::shown(q, lang)));
            c["unavailable"] = json!(readiness::unavailable(&bare, &agents, lang));
            let note = readiness::lead_note(&One::Agent(view.agent.id.clone()), &employees, &agents, lang);
            c["duty"] = json!(match &note {
                None => lang.pick("Agent 本身，不带额外指令", "The agent itself, with no extra instructions"),
                Some(_) => lang.pick("Agent 本身，不能当负责人", "The agent itself; it cannot lead"),
            });
            c["leadNote"] = json!(note);
            c["permLabel"] = json!(readiness::perm_label(&bare, &agents, lang));
            c["deleteNote"] = json!(delete_note(&view.agent.id, &employees, lang));
            c
        })
        .collect();
    let at_work: Vec<&Employee> = employees.iter().map(AsRef::as_ref).filter(|e: &&Employee| !e.archived()).collect();
    json!({
        "leads": leads,
        "agents": agent_views, "employees": listed, "projects": project_views, "presets": preset_views,
        "projectHub": janus_library::employee::fixed::project_hub(&employees, lang),
        "employeeGroups": janus_library::employee::groups::employee_groups(&at_work, lang),
        "limits": {
            "clones": janus_model::who::MAX_CLONES,
            "sharedContext": janus_library::project::SHARED_CONTEXT_LIMIT,
        },
    })
}

/// A digital employee as `GET /api/setup` lists it: the record, why it cannot run, its permission
/// and setup lines, whether it can be taken into a team, what the lists show of it, how
/// much it is used, what keeps it from being deleted, the team presets it is in, if any, and whether
/// it is archived.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SetupEmployee<'a> {
    #[serde(flatten)]
    employee: &'a EmployeeView,
    unavailable: Option<String>,
    /// Why it cannot lead a team (`readiness::lead_note`).
    lead_note: Option<String>,
    perm_label: String,
    setup_line: String,
    member_choice: bool,
    #[serde(flatten)]
    lines: EmployeeLines,
    usage: Usage,
    in_use: Option<Problem>,
    presets: Vec<Named<'a>>,
    /// In no team preset, for the list's 「没编队」.
    spare: bool,
    archived: bool,
}

#[derive(Serialize)]
struct Named<'a> {
    id: &'a str,
    name: &'a str,
}

/// A project as `GET /api/setup` lists it: the record, what the Agent its work goes to is called,
/// what keeps that from working and its lines.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SetupProject<'a> {
    #[serde(flatten)]
    project: &'a Project,
    who_name: &'a str,
    problems: Vec<readiness::Problem>,
    shared_context_status: String,
    about_you_status: String,
}

/// A team preset as `GET /api/setup` lists it: the record, its people in a line, what keeps them
/// from working, and what deleting it does, for the confirmation.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SetupPreset<'a> {
    #[serde(flatten)]
    preset: &'a Preset,
    line: String,
    problems: Vec<readiness::Problem>,
    delete_note: String,
}

/// What the project editor shows about a folder (`GET /api/projects/inspect`): whether it exists, its
/// Git branch and uncommitted changes, and that in a line (`text`) written in `lang`.
pub async fn folder(path: &std::path::Path, l: Lang) -> Value {
    if !path.is_dir() {
        return json!({ "exists": false, "path": path, "text": l.pick("目录不存在", "Directory does not exist") });
    }
    let git = janus_base::git::state(path).await;
    let (branch, dirty) = (git.as_ref().map(|g| g.branch.clone()), git.as_ref().map_or(0, |g| g.changed.len()));
    let text = match &branch {
        None => l
            .pick(
                "不是 Git 仓库：直接改这个目录，没有 diff",
                "Not a Git repository: work happens right in this folder, with no diff",
            )
            .to_string(),
        Some(b) => {
            let tree = if dirty > 0 {
                tr!(
                    l,
                    "⚠ 有 {dirty} 个未提交改动（不会带进任务）",
                    "⚠ Uncommitted changes: {dirty}. Runs start without them."
                )
            } else {
                l.pick("工作区干净", "Clean working tree").to_string()
            };
            tr!(l, "✓ Git 仓库 · 当前分支 {b} · {tree}", "✓ Git repository · Branch: {b} · {tree}")
        }
    };
    json!({ "exists": true, "path": path, "git": branch.is_some(), "branch": branch, "dirty": dirty, "text": text })
}
