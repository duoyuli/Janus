//! What the setup screens show, written for the client's language on top of the setup objects:
//! each agent's line, its check as a list of steps, its environment as text and the icons of its
//! permission choices; each digital employee's initials, line and the line of its model (its
//! permission line and the groups the lists show are `agents::readiness`'s). The Mac app and the web client draw these as they come
//! (docs/decisions/20261126-backend_owns_derived_state.md).
// @project-doc docs/architecture/20261206-macos_screens.md#setup_lines

use crate::lang::{Lang, tr};
use serde_json::{Value, json};

pub mod adapters;
pub mod bill;
pub mod library;
pub mod mcp_draft;
pub mod picks;
pub mod status;

#[cfg(test)]
mod tests;

/// The steps of an agent's check, in order, by the name the check records them under.
const CHECK_STEPS: [(&str, &str); 6] = [
    ("运行组件", "Runtime"),
    ("运行时", "Runtime"),
    ("凭据", "Credentials"),
    ("启动 Agent", "Start Agent"),
    ("打开会话", "Open Session"),
    ("试运行", "Trial Run"),
];

/// A label of the agent catalog (`agents::catalog::kinds`) in `lang`.
fn catalog_label(lang: Lang, label: &str) -> String {
    let en = match label {
        "复制本机配置" => "Copy Local Settings",
        "自定义 API" => "Custom API",
        "Claude 订阅" => "Claude Subscription",
        other => other,
    };
    lang.pick(label, en).to_string()
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// What a library item as the library lists it is (`kind`), when it says something Janus knows.
fn item_kind(item: &Value) -> Option<crate::library::ItemKind> {
    serde::Deserialize::deserialize(&item["kind"]).ok()
}

/// The session controls the agent declared.
fn controls(c: &Value) -> Vec<&Value> {
    c["options"]["controls"].as_array().map(|a| a.iter().collect()).unwrap_or_default()
}

fn is_permission(x: &Value) -> bool {
    x["permission"] == true
}

/// The line under an agent's name: its kind, how it signs in, how many models it offers and its
/// permission modes in its own words.
pub fn connection_summary(c: &Value, kind: Option<&Value>, lang: Lang) -> String {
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
        let perms: Vec<&Value> = controls(c).into_iter().filter(|x| is_permission(x)).collect();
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
    let testing = c["status"] == "testing";
    CHECK_STEPS
        .iter()
        .filter_map(|(zh, en)| {
            let step = done.iter().find(|d| d["step"] == *zh);
            let state = match step.map(|d| &d["ok"]) {
                Some(Value::Bool(true)) => "ok",
                Some(Value::Bool(false)) => "failed",
                Some(_) => "running",
                None if testing => "pending",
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

/// One `KEY=value` line, the value quoted when it has a space or a `#`, or is quoted already.
fn env_line(k: &str, v: &str) -> String {
    let needs = v.chars().any(|c| c.is_whitespace() || c == '#');
    let quoted = v.chars().next().is_some_and(|q| (q == '"' || q == '\'') && v.ends_with(q));
    if needs || quoted { format!("{k}=\"{v}\"") } else { format!("{k}={v}") }
}

/// An agent's environment as the editor's text: one line per variable, by name, a private value
/// not shown (`null`) as its name alone, which keeps it when saved.
pub fn env_text(env: &Value) -> String {
    let mut vars: Vec<(&String, &Value)> = env.as_object().into_iter().flatten().collect();
    vars.sort_by(|a, b| a.0.cmp(b.0));
    vars.iter()
        .map(|(k, v)| match v {
            Value::Null => k.to_string(),
            v => env_line(k, v.as_str().unwrap_or("")),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The variable a line sets or keeps: `export KEY=value`, `KEY=value` or a bare `KEY`.
fn env_name(line: &str) -> Option<&str> {
    let l = line.trim();
    if l.is_empty() || l.starts_with('#') {
        return None;
    }
    let l = l.strip_prefix("export ").map(str::trim).unwrap_or(l);
    let name = l.split('=').next().unwrap_or("").trim();
    (!name.is_empty()).then_some(name)
}

/// The environment text with an auth's template brought in: its lines for variables the text does
/// not set yet go after what is there, so a value already typed or pasted is never replaced.
pub fn with_template(text: &str, template: &str) -> String {
    let have: std::collections::HashSet<&str> = text.lines().filter_map(env_name).collect();
    let add = template.lines().filter(|l| env_name(l).is_some_and(|n| !have.contains(n)));
    let kept = text.trim();
    (!kept.is_empty()).then_some(kept).into_iter().chain(add).collect::<Vec<_>>().join("\n")
}

/// The icon of a permission choice, and whether it lets the agent do more than the others; what a
/// choice means is the agent's own call, so this reads its value and name.
fn permission_icon(o: &Value) -> (&'static str, bool) {
    let v = format!("{} {}", s(&o["value"]), s(&o["name"])).to_lowercase();
    let read_only = ["readonly", "read-only", "read_only", "read only"].iter().any(|p| v.contains(p));
    if read_only {
        ("eye", false)
    } else if ["full", "bypass", "always", "yolo", "danger", "dontask"].iter().any(|p| v.contains(p)) {
        ("exclamationmark.shield", true)
    } else if v.contains("edit") {
        ("pencil", false)
    } else {
        ("checkmark.shield", false)
    }
}

/// The text a sign-in prints, without its terminal colors, and the links in it.
fn login_log(log: &str) -> (String, Vec<String>) {
    let mut clean = String::with_capacity(log.len());
    let mut chars = log.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            while let Some(&n) = chars.peek() {
                chars.next();
                if !(n.is_ascii_digit() || n == ';') {
                    break;
                }
            }
        } else {
            clean.push(c);
        }
    }
    let urls = clean
        .split(|c: char| c.is_whitespace() || c == '<')
        .filter(|w| w.starts_with("http://") || w.starts_with("https://"))
        .map(str::to_string)
        .collect();
    (clean, urls)
}

/// How the agent's last check ended, for the app to say when a check it watched stops running:
/// passed, failed and why, or cut off (a save of the agent or a restart); none while it runs.
fn check_note(c: &Value, lang: Lang) -> Option<String> {
    let name = s(&c["name"]);
    let error = s(&c["error"]);
    match s(&c["status"]) {
        "testing" => None,
        "ok" => Some(tr!(lang, "{name} 检查通过", "{name} passed the check")),
        "error" => Some(tr!(lang, "{name} 检查未通过：{error}", "{name} failed the check: {error}")),
        _ => Some(tr!(
            lang,
            "{name} 的检查没有完成，需要时重新检查",
            "The check of {name} did not finish. Check again if needed."
        )),
    }
}

/// What a failed check means and what to do: read from the step that failed (`problem::agent`).
fn check_problem(c: &Value, lang: Lang) -> Option<crate::problem::Problem> {
    if s(&c["status"]) != "error" {
        return None;
    }
    let (name, error) = (s(&c["name"]), s(&c["error"]));
    let who = crate::problem::agent::Who { name, connection: Some(s(&c["id"])) };
    let p = crate::problem::agent::failed(error, who, lang)
        .unwrap_or_else(|| crate::problem::Problem::failure(error, lang));
    Some(match s(&c["errorLog"]) {
        "" => p,
        log => {
            let detail = format!("{}\n\n{log}", p.detail);
            p.detail(&detail)
        }
    })
}

/// Add what the setup screens show of an agent (`c`, as `App::connections` gives it).
pub fn dress_connection(c: &mut Value, kinds: &Value, lang: Lang) {
    let kind = kinds.as_array().and_then(|k| k.iter().find(|k| k["id"] == c["kind"]));
    let phase = crate::agents::ConnPhase::parse(s(&c["phase"])).unwrap_or(crate::agents::ConnPhase::Untested);
    c["pill"] = json!(phase.pill(lang));
    c["checkNote"] = json!(check_note(c, lang));
    c["problem"] = json!(check_problem(c, lang));
    c["summary"] = json!(connection_summary(c, kind, lang));
    c["checks"] = json!(check_steps(c, lang));
    c["envText"] = json!(env_text(&c["env"]));
    let login = kind
        .and_then(|k| k["auths"].as_array())
        .and_then(|a| a.iter().find(|a| a["id"] == c["auth"] && a["login"] == true));
    c["loginLabel"] = login.map_or(Value::Null, |a| json!(catalog_label(lang, s(&a["label"]))));
    if let Some(log) = c["loginLog"].as_str() {
        let (clean, urls) = login_log(log);
        c["loginLog"] = json!(clean);
        c["loginUrls"] = json!(urls);
    }
    if let Some(ctrls) = c["options"]["controls"].as_array_mut() {
        for x in ctrls.iter_mut().filter(|x| x["permission"] == true) {
            for o in x["options"].as_array_mut().into_iter().flatten() {
                let (icon, widens) = permission_icon(o);
                o["icon"] = json!(icon);
                o["widens"] = json!(widens);
            }
        }
    }
}

/// A digital employee's initials as its tile shows them: its own, or the first two letters of its
/// name without spaces, in capitals.
pub fn initials(given: &str, name: &str) -> String {
    if !given.is_empty() {
        return given.to_string();
    }
    name.chars().filter(|c| *c != ' ').take(2).collect::<String>().to_uppercase()
}

/// Add what the lists show of a digital employee (`r`): its initials, its line (what it does, its
/// permission choices as `readiness::perm_label` words them, whether it has instructions) and the
/// line of its model.
pub fn dress_role(r: &mut Value, connections: &[Value], lang: Lang) {
    let c = connections.iter().find(|c| c["id"] == r["connection"] && !s(&r["connection"]).is_empty());
    r["displayInit"] = json!(initials(s(&r["init"]), s(&r["name"])));
    let desc = s(&r["desc"]);
    let permissions = crate::agents::readiness::perm_label(r, connections, lang);
    let mut line = vec![if desc.is_empty() {
        lang.pick("还没有填写职责", "No responsibilities specified").to_string()
    } else {
        desc.to_string()
    }];
    line.push(permissions);
    if !s(&r["prompt"]).is_empty() {
        line.push(lang.pick("提示词", "Prompt").into());
    }
    line.retain(|t| !t.is_empty());
    r["line"] = json!(line.join(" · "));
    r["modelLine"] = match c {
        None => Value::Null,
        Some(c) => {
            let current = s(&c["options"]["model"]["current"]);
            let model = match (s(&r["model"]), current) {
                (m, _) if !m.is_empty() => m.to_string(),
                (_, cur) if !cur.is_empty() => cur.to_string(),
                _ => lang.pick("默认模型", "Default Model").to_string(),
            };
            let effort = s(&r["effort"]);
            json!(if effort.is_empty() { model } else { format!("{model}{}", tr!(lang, "，{effort}", ", {effort}")) })
        }
    };
}

/// The line under a digital employee's name in its editor: how its subtasks went in the recent
/// runs, e.g. "最近 27 个任务：10 个子任务 · 首次通过 70% · 成功平均 5.2 分钟". None when it had none.
pub fn stat_line(x: &Value, runs: i64, lang: Lang) -> Option<String> {
    let tasks = x["tasks"].as_i64().filter(|t| *t > 0)?;
    let pct = (x["firstPass"].as_i64().unwrap_or(0) as f64 / tasks as f64 * 100.0).round() as i64;
    let mut parts = vec![
        tr!(lang, "{tasks} 个子任务", "Subtasks: {tasks}"),
        tr!(lang, "首次通过 {pct}%", "Passed first time: {pct}%"),
    ];
    let failed = x["failed"].as_i64().unwrap_or(0);
    if failed > 0 {
        parts.push(tr!(lang, "失败 {failed}", "Failures: {failed}"));
    }
    let unverified = x["verificationFailed"].as_i64().unwrap_or(0);
    if unverified > 0 {
        parts.push(tr!(lang, "验证没通过 {unverified}", "Verification failures: {unverified}"));
    }
    if let Some(m) = x["avgMinutes"].as_f64().filter(|m| *m > 0.0) {
        parts.push(tr!(lang, "成功平均 {m} 分钟", "Average successful run: {m} min"));
    }
    let parts = parts.join(" · ");
    Some(tr!(lang, "最近 {runs} 个任务：{parts}", "Last {runs} runs: {parts}"))
}

/// What the digital employee editor shows of the draft being edited (`POST /api/roles/draft`):
/// what its tile shows without a picture, whether it may lead (it is bound to an Agent that pursues goals with /goal: Codex and Claude
/// Code, not Pi, `Runtime::can_lead`) and the line under that switch, and its Agent's session controls split into permission
/// modes and other options, each with the value the draft gives it (the control's default when the
/// draft leaves it open). A select left with one option (Codex's Collaboration mode once Plan is
/// taken out) offers no choice and is not shown, as in a session's controls.
pub fn role_draft(draft: &Value, connections: &[Value], lang: Lang) -> Value {
    let c = connections.iter().find(|c| c["id"] == draft["connection"] && !s(&draft["connection"]).is_empty());
    let with_value = |x: &&Value| {
        let mut x = (*x).clone();
        let chosen = &draft["session"][s(&x["id"])];
        x["value"] = if chosen.is_null() { x["default"].clone() } else { chosen.clone() };
        x
    };
    let all: Vec<&Value> = c
        .map(controls)
        .unwrap_or_default()
        .into_iter()
        .filter(|x| x["type"] == "boolean" || x["options"].as_array().is_some_and(|o| o.len() > 1))
        .collect();
    let permissions: Vec<Value> = all.iter().filter(|x| is_permission(x)).map(with_value).collect();
    let others: Vec<Value> = all.iter().filter(|x| !is_permission(x)).map(with_value).collect();
    let runtime = c.and_then(|c| crate::agents::Runtime::of(s(&c["base"])).ok());
    json!({
        "displayInit": initials(s(&draft["init"]), s(&draft["name"])),
        "canLead": runtime.is_some_and(crate::agents::Runtime::can_lead),
        "leadNote": match runtime {
            Some(r) if r.can_lead() => {
                lang.pick("用 /goal 推进目标，需要时编排协作者", "Use /goal to pursue the goal and coordinate collaborators as needed")
            }
            Some(_) => lang.pick(
                "这个 Agent 不支持 /goal，不能担任负责人，只做协作者和对话",
                "This Agent has no /goal, so it can't lead; it works as a collaborator and in chats",
            ),
            None => lang.pick("绑定 Agent 后才能担任负责人", "Bind an Agent before this employee can lead"),
        },
        "permissions": permissions,
        "others": others,
    })
}

/// Everything the setup screens need in one answer (`GET /api/setup`): each role with why it
/// cannot run, each workspace with what keeps its team from running, the team a new workspace
/// starts with, the first steps still to take and the role groups.
// @project-doc docs/interfaces/20261031-http_api.md#setup
pub fn setup(mut connections: Vec<Value>, mut roles: Vec<Value>, mut workspaces: Vec<Value>, lang: Lang) -> Value {
    use crate::agents::{self, readiness};
    for r in roles.iter_mut() {
        r["unavailable"] = json!(readiness::unavailable(r, &connections, lang));
        r["permLabel"] = json!(readiness::perm_label(r, &connections, lang));
        r["setupLine"] = json!(readiness::setup_line(r, &connections, lang));
        r["leadChoice"] = json!(readiness::lead_choice(r, &connections));
    }
    for w in workspaces.iter_mut() {
        w["problems"] = json!(readiness::problems(w, &roles, &connections, lang));
        w["teamLine"] = json!(readiness::team_line(w, &roles, lang));
        w["briefStatus"] = json!(readiness::brief_status(w, lang));
    }
    let team = readiness::default_team(&roles, &connections);
    let onboarding = readiness::onboarding(&connections, &roles, workspaces.len(), lang);
    let role_groups = readiness::role_groups(&roles, lang);
    for r in roles.iter_mut() {
        dress_role(r, &connections, lang);
    }
    // An Agent itself, as a chat with it runs: on its default permission mode, if it can run.
    let itself: Vec<(Option<String>, String)> = connections
        .iter()
        .map(|c| {
            let bare = json!({ "connection": c["id"] });
            (readiness::unavailable(&bare, &connections, lang), readiness::perm_label(&bare, &connections, lang))
        })
        .collect();
    let kinds = agents::kinds();
    for (c, (unavailable, perm)) in connections.iter_mut().zip(itself) {
        dress_connection(c, &kinds, lang);
        c["unavailable"] = json!(unavailable);
        c["permLabel"] = json!(perm);
    }
    json!({
        "connections": connections, "roles": roles, "workspaces": workspaces, "team": team,
        "onboarding": onboarding, "roleGroups": role_groups,
        "limits": { "slots": agents::MAX_SLOTS, "brief": agents::BRIEF_LIMIT },
    })
}

/// A Git repository's branch and how many of its files have changes not committed.
pub struct GitState {
    pub branch: String,
    pub dirty: usize,
}

/// Folder `path`'s Git state; `None` outside a Git repository.
pub async fn git_state(path: &std::path::Path) -> Option<GitState> {
    let branch = crate::git::query(path, &["rev-parse", "--abbrev-ref", "HEAD"]).await.ok()?.trim().to_string();
    let dirty = crate::git::query(path, &["status", "--porcelain"]).await.map(|s| s.lines().count()).unwrap_or(0);
    Some(GitState { branch, dirty })
}

/// What the workspace editor shows about a folder (`GET /api/inspect`): whether it exists, its
/// Git branch and uncommitted changes, and that in a line (`text`) written in `lang`.
pub async fn folder(path: &std::path::Path, l: Lang) -> Value {
    if !path.is_dir() {
        return json!({ "exists": false, "path": path, "text": l.pick("目录不存在", "Directory does not exist") });
    }
    let git = git_state(path).await;
    let (branch, dirty) = (git.as_ref().map(|g| g.branch.clone()), git.as_ref().map_or(0, |g| g.dirty));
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
                    "⚠ Uncommitted changes: {dirty}. Tasks start without them."
                )
            } else {
                l.pick("工作区干净", "Clean working tree").to_string()
            };
            tr!(l, "✓ Git 仓库 · 当前分支 {b} · {tree}", "✓ Git repository · Branch: {b} · {tree}")
        }
    };
    json!({ "exists": true, "path": path, "git": branch.is_some(), "branch": branch, "dirty": dirty, "text": text })
}
