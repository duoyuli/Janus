//! Codex, started through its official ACP runtime (`codex-acp`).

use super::refusal::{self, NotReopened, Refusal};
use super::{
    Account, AccountLogin, ApiCheck, BoardWait, ConfigDir, Copied, Driver, Goal, HttpMcp, InstructionChannel, Kept,
    NativeWait, Place, Profile, RecordLayout, RecordLine, Records, Retrying, Rewind,
};
use crate::agent_records::{UsageRecords, counts, find, of_session};
use crate::catalog::{API_KEY, Auth, Field, FieldKey, FieldType, Kind};
use crate::local_config::rewrite;
use crate::runtimes::{RuntimeDef, Source};
use crate::usage::Tokens;
use crate::{Agent, AuthMethod};
use anyhow::{Context, Result};
use janus_base::paths::Written;
use janus_base::sys::{Os, RealPath, program};
use janus_base::util::expand_home;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

struct Codex;

const RUNTIME: RuntimeDef = RuntimeDef { name: "Codex", source: Source::Npm("@agentclientprotocol/codex-acp") };

pub(super) static PROFILE: Profile = Profile {
    catalog: Kind {
        name: "Codex",
        desc: "OpenAI Codex",
        color: "#1f2937",
        init: "CX",
        note: None,
        auths: &[
            Auth::import(""),
            Auth { login: true, ..Auth::new(AuthMethod::Chatgpt, "ChatGPT", "创建后在浏览器里登录。", &[]) },
            Auth::new(
                AuthMethod::Apikey,
                "自定义 API",
                "OpenAI API，或兼容 Responses API 的网关。",
                &[
                    Field::new(FieldKey::BaseUrl, "Base URL", FieldType::Text).placeholder("https://api.openai.com/v1"),
                    API_KEY,
                ],
            ),
        ],
    },
    runtime: &RUNTIME,
    command: "codex",
    home: "~/.codex",
    // `.agents` holds the skills it shares with other agents.
    host_paths: &[".codex", ".agents"],
    never_linked: &[".config/codex"],
    driver: &Codex,
    config_dir: ConfigDir::Var("CODEX_HOME"),
    command_var: Some("CODEX_PATH"),
    default_env: &[],
    fixed_env: &[],
    api_key_var: Some("OPENAI_API_KEY"),
    // A ChatGPT account: `codex login`, into the agent's own `CODEX_HOME`.
    account_login: Some(AccountLogin {
        auth: AuthMethod::Chatgpt,
        args: &["cli", "login"],
        account: Account::Own(|config| config.join("auth.json").exists()),
        // It stays when the agent signs in another way, for when it comes back to ChatGPT.
        keeps: |_| Kept::default(),
        pages: &["https://auth.openai.com/oauth/authorize?"],
    }),
    copied: Copied { settings: &[("config.toml", CODEX_KEEP)], files: &[CATALOG] },
    api_check: ApiCheck::Key,
    // Full access.
    default_mode: "agent-full-access",
    // Codex's runtime applies a mode only to the prompts it sends; `/goal`, and the turns Codex
    // continues a goal with, run under the thread's own approval and sandbox settings, which come
    // from its config (`CODEX_CONFIG`) and otherwise default to asking and to a workspace-write
    // sandbox. So the thread starts with the settings of the member's mode, one of the presets
    // Codex's runtime declares.
    mode_settings: &[
        ("read-only", &[("approval_policy", "on-request"), ("sandbox_mode", "read-only")]),
        ("workspace-write", &[("approval_policy", "on-request"), ("sandbox_mode", "workspace-write")]),
        (
            "agent",
            &[
                ("approval_policy", "on-request"),
                ("approvals_reviewer", "auto_review"),
                ("sandbox_mode", "workspace-write"),
            ],
        ),
        ("agent-full-access", &[("approval_policy", "never"), ("sandbox_mode", "danger-full-access")]),
    ],
    lists_modes: true,
    opening_modes: &[],
    // Under the AIR metadata of the official runtimes, sent to a client that declares AIR.
    goal: Some(Goal {
        report: AIR_GOAL,
        // Its MCP client gives a call 300 seconds. Its `sleep` tool is on for a lead whatever
        // the model; a steered message ends it.
        board_wait: BoardWait {
            limit_secs: 280,
            env: &[],
            config: &[("features.sleep_tool.mode", "always_on")],
            native: NativeWait::Sleep,
        },
    }),
    plan_call: None,
    retrying: Some(retrying),
    turn_failed: None,
    turn_usage: None,
    account_notice: None,
    instructions: InstructionChannel::Developer,
    launch_opening: None,
    own_server: None,
    trusts_workspaces: false,
    refuses,
    // Tried on 2027-01-01: with its rollout file deleted it answers as for any session, and the next prompt
    // fails with "thread not found".
    reopens_gone: true,
    loads_elsewhere: true,
    rewind: Some(Rewind::Cursor),
    loads_with_options: true,
    loads_new_skills: false,
    loads_new_servers: true,
    http_mcp: HttpMcp::Declared,
    computer_use: Some(bundled_cli),
    plan_pool: Some("codex"),
    // Codex reads `.agents/skills` under each additional root.
    skills_dir: ".agents/skills",
    bundle_is_plugin: false,
    // By year, month and day, as `rollout-…` files.
    records: Some(Records {
        layout: RecordLayout { dir: "sessions", depth: 4, by_year: true, prefix: "rollout-" },
        line: record_line,
        reader: |again| Box::new(super::codex_sessions::Reader::new(again)),
        usage: Some(|| Box::new(Usage::default())),
        carries: true,
    }),
    session_dirs: &["sessions"],
    session_folders: None,
};

/// Its runtime says why in `data.reason`.
fn refuses(r: &Refusal) -> NotReopened {
    match r.data["reason"].as_str() {
        Some("thread_active_writer") => NotReopened::InUse,
        _ => refusal::as_acp(r),
    }
}

/// Whether the Codex set up in `config` is signed in with a ChatGPT account, not with a key.
pub(crate) fn signed_in_to_chatgpt(config: &Path) -> bool {
    let auth = std::fs::read(config.join("auth.json")).ok();
    auth.and_then(|a| serde_json::from_slice::<Value>(&a).ok()).is_some_and(|a| a["auth_mode"] == "chatgpt")
}

/// The folder with the `codex` that the runtime's version `dir` brings.
fn bundled_cli(dir: &Path) -> Option<PathBuf> {
    let bin = codex_bin(dir);
    bin.join(program("codex")).is_file().then_some(bin)
}

/// Where a version of the runtime has its `codex` for this machine.
pub(crate) fn codex_bin(dir: &Path) -> PathBuf {
    let (package, platform) = match (Os::HERE, std::env::consts::ARCH) {
        (Os::Macos, "aarch64") => ("codex-darwin-arm64", "aarch64-apple-darwin"),
        (Os::Macos, _) => ("codex-darwin-x64", "x86_64-apple-darwin"),
        (Os::Windows, "aarch64") => ("codex-win32-arm64", "aarch64-pc-windows-msvc"),
        (Os::Windows, _) => ("codex-win32-x64", "x86_64-pc-windows-msvc"),
    };
    dir.join("node_modules/@openai").join(package).join("vendor").join(platform).join("bin")
}

/// Where the official runtimes report a goal: under their AIR metadata, sent to a client that
/// declares AIR. Claude Code's runtime reports it there too.
pub(super) const AIR_GOAL: &[&str] = &["jetbrains", "air", "goal"];

/// `_meta.codex.error` of a `session_info_update`: Codex reports an error of the turn there, and
/// `willRetry` says it tries again by itself. Nothing says when it got through; the turn goes on.
fn retrying(update: &Value) -> Option<Retrying> {
    let error = &update["_meta"]["codex"]["error"];
    if update["sessionUpdate"] != "session_info_update" || error["willRetry"] != true {
        return None;
    }
    let said = |v: &Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let step = said(&error["message"])?;
    Some(Retrying { reason: said(&error["additionalDetails"]).unwrap_or_else(|| step.clone()), step })
}

impl Driver for Codex {
    /// A custom API with a Base URL is a model provider of Janus's own in the runtime's config.
    fn sign_in_env(&self, agent: &Agent, _secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        let base_url = agent.base_url.as_deref().unwrap_or_default();
        if agent.auth != AuthMethod::Apikey || base_url.is_empty() {
            return vec![];
        }
        let provider = json!({
            "model_provider": "janus",
            "model_providers": { "janus": { "name": "Janus gateway", "base_url": base_url, "env_key": "OPENAI_API_KEY", "wire_api": "responses", "requires_openai_auth": false } }
        });
        vec![("CODEX_CONFIG", provider.to_string()), ("MODEL_PROVIDER", "janus".into())]
    }

    fn prepare_config(&self, _agent: &Agent, place: &Place<'_>) -> Result<()> {
        match Os::HERE {
            Os::Macos => Ok(()),
            Os::Windows => fit_windows(place),
        }
    }

    /// Nothing: Codex reads the board tools' read-only annotations, so they need no approval,
    /// and its system layer goes in at launch.
    fn open_meta(&self, _meta: &mut Value, _system: Option<&str>) {}

    /// The session may also reach the files in these folders, so only the bundle goes here.
    fn bundle_meta(&self, path: &Path) -> Value {
        json!({ "additionalRoots": [path.written()] })
    }

    fn import_plan(&self, src: &Path, _person: &Path) -> Vec<(String, String)> {
        let has = |f: &str| src.join(f).is_file();
        let mut out = vec![];
        if has("config.toml") {
            let t: Option<toml::Table> =
                std::fs::read_to_string(src.join("config.toml")).ok().and_then(|s| s.parse().ok());
            let get = |k: &str| t.as_ref()?.get(k)?.as_str();
            let named: Vec<&str> = ["model", "model_provider"].into_iter().filter_map(get).collect();
            let note = if named.is_empty() { "模型和服务商设置".to_string() } else { named.join(" · ") };
            out.push(("config.toml".into(), note));
        }
        if has("auth.json") {
            let mode = std::fs::read_to_string(src.join("auth.json"))
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v["auth_mode"].as_str().map(str::to_owned))
                .unwrap_or_default();
            out.push((
                "auth.json".into(),
                if mode == "chatgpt" { "ChatGPT 登录令牌".into() } else { "API Key".into() },
            ));
        }
        out
    }
    fn import_file(&self, _src: &Path, _file: &str) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
    /// The model catalog `config.toml` names comes along.
    fn tidy_import(&self, home: &Path, person: &Path) -> Result<()> {
        rewrite(home, "config.toml", &|t| bring_catalog(t, home, person))
    }
    /// The standard ones, and any a model provider in its config names as its `env_key`.
    fn credential_vars(&self, src: &Path) -> Vec<String> {
        let mut vars: Vec<String> =
            ["OPENAI_API_KEY", "OPENAI_BASE_URL", "OPENAI_ORG_ID", "OPENAI_PROJECT_ID"].map(str::to_owned).to_vec();
        let t: Option<toml::Table> = std::fs::read_to_string(src.join("config.toml")).ok().and_then(|s| s.parse().ok());
        if let Some(providers) = t.as_ref().and_then(|t| t.get("model_providers")).and_then(|v| v.as_table()) {
            for p in providers.values() {
                if let Some(k) = p.get("env_key").and_then(|v| v.as_str()) {
                    vars.push(k.to_string());
                }
            }
        }
        vars
    }
}

/// `session_meta` says where it ran; the person's words are `user_message` events.
fn record_line(v: &Value) -> RecordLine<'_> {
    if v["type"] == "session_meta" {
        RecordLine { cwd: v["payload"]["cwd"].as_str(), said: None }
    } else if v["type"] == "event_msg" && v["payload"]["type"] == "user_message" {
        RecordLine { cwd: None, said: Some(&v["payload"]["message"]) }
    } else {
        RecordLine::default()
    }
}

/// What may be carried over from the person's own Codex: how to reach a model, nothing else.
/// Instructions, hooks, plugins, MCP, skills, permissions and sandbox policy stay behind.
const CODEX_KEEP: &[&str] = &[
    "model",
    "model_provider",
    "model_providers",
    "model_reasoning_effort",
    "model_reasoning_summary",
    "model_verbosity",
    "model_context_window",
    "model_auto_compact_token_limit",
    "model_catalog_json",
    "openai_base_url",
    "service_tier",
];

/// The name an imported model catalog has in the agent's config directory.
const CATALOG: &str = "model-catalog.json";

/// A referenced model catalog (`~` is the `person`'s home) is copied into `home` and re-pointed there.
fn bring_catalog(text: &str, home: &Path, person: &Path) -> Result<String> {
    let mut t: toml::Table = text.parse().context("config.toml 不是有效的 TOML")?;
    if let Some(path) = t.get("model_catalog_json").and_then(|v| v.as_str()).map(|p| expand_home(p, person)) {
        if path.starts_with(home) {
        } else if path.is_file() {
            let local = home.join(CATALOG);
            janus_base::util::write_whole(&local, &std::fs::read(&path)?)?;
            t.insert("model_catalog_json".into(), toml::Value::String(local.written()));
        } else {
            t.remove("model_catalog_json");
        }
    }
    Ok(toml::to_string(&t)?)
}

/// What Codex on Windows needs in the agent's own `config.toml` before it starts; the rest there stays.
fn fit_windows(place: &Place<'_>) -> Result<()> {
    let at = place.config.join("config.toml");
    let text = if at.is_file() { std::fs::read_to_string(&at)? } else { String::new() };
    let mut t: toml::Table = text.parse().context("config.toml 不是有效的 TOML")?;
    let before = t.clone();
    turn_off_skills(&mut t, kept_skills(place));
    choose_sandbox(&mut t);
    if t != before {
        janus_base::util::write_whole(&at, toml::to_string(&t)?.as_bytes())?;
    }
    Ok(())
}

/// Keep the skills in the person's `~/.agents/skills` (`off`) from the agent. On Windows Codex asks the system
/// where the person's home folder is, whatever its HOME says, so the sandbox does not keep them from it; and
/// it has no setting that turns the folder off, only each skill by its path. `CODEX_CONFIG` does not reach that
/// setting. Janus alone turns skills off there, so what is off and no longer has to be is on again.
fn turn_off_skills(t: &mut toml::Table, off: BTreeSet<PathBuf>) {
    let mut skills = t.remove("skills").and_then(|s| s.try_into::<toml::Table>().ok()).unwrap_or_default();
    let mut rules = skills.remove("config").and_then(|c| c.try_into::<Vec<toml::Table>>().ok()).unwrap_or_default();
    rules.retain(|r| r.get("enabled").and_then(|e| e.as_bool()) != Some(false));
    rules.extend(off.iter().map(|file| {
        toml::Table::from_iter([("path".to_string(), file.written().into()), ("enabled".to_string(), false.into())])
    }));
    if !rules.is_empty() {
        skills.insert("config".into(), rules.into());
    }
    if !skills.is_empty() {
        t.insert("skills".into(), skills.into());
    }
}

/// Without a sandbox chosen, Codex on Windows takes the modes that may change the project for reading alone.
/// Chosen is the one that needs no administrator, with Windows' own (MXC) in its place where the system has it:
/// Codex tells, and named alone it would keep a session from opening elsewhere. A choice
/// already there stays.
// @project-doc docs/decisions/20261223-agent_environment.md#codex_sandbox
fn choose_sandbox(t: &mut toml::Table) {
    let chosen = t.get("windows").is_some_and(|w| w.get("sandbox").is_some());
    if chosen {
        return;
    }
    let ours: [(&str, &str, toml::Value); 2] =
        [("windows", "sandbox", "unelevated".into()), ("features", "prefer_mxc", true.into())];
    for (table, key, value) in ours {
        let table = t.entry(table).or_insert_with(|| toml::Table::new().into());
        if let Some(table) = table.as_table_mut() {
            table.entry(key).or_insert(value);
        }
    }
}

/// The `SKILL.md` of every skill in the person's `~/.agents/skills` that is kept from the agent, where it
/// really is, as Codex names it. Looks as deep and at as many folders as Codex does.
fn kept_skills(place: &Place<'_>) -> BTreeSet<PathBuf> {
    const DEPTH: usize = 6;
    const FOLDERS: usize = 2000;
    let mut found = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut next = VecDeque::from([(".agents/skills".to_string(), 0)]);
    while let Some((rel, depth)) = next.pop_front() {
        let dir = place.person.join(&rel);
        // A folder linked to more than once, or to one it is in, is looked at once.
        let new = dir.real_path().is_ok_and(|real| seen.len() < FOLDERS && seen.insert(real));
        if !new {
            continue;
        }
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let (path, rel) = (e.path(), format!("{rel}/{}", e.file_name().to_string_lossy()));
            if path.is_dir() {
                if depth < DEPTH {
                    next.push_back((rel, depth + 1));
                }
            } else if e.file_name() == "SKILL.md"
                && place.rules.hidden(&rel)
                && let Ok(real) = path.real_path()
            {
                found.insert(real);
            }
        }
    }
    found
}

/// What Codex's records add up to: `token_count` events carry the thread's running total; its
/// `input_tokens` include the cache reads and writes, which are taken out as the runtime does.
/// The model is the latest `turn_context`'s.
#[derive(Default)]
struct Usage {
    /// The thread's running total as last read.
    last: Option<Value>,
    /// The model in use.
    model: String,
    by_model: BTreeMap<String, Tokens>,
}

impl UsageRecords for Usage {
    /// `sessions/<yyyy>/<mm>/<dd>/rollout-<time>-<session>.jsonl` (the ACP session id is the
    /// Codex thread id): one file.
    fn discover(&self, config: &Path, sid: &str, known: &[PathBuf]) -> Vec<PathBuf> {
        if !known.is_empty() {
            return vec![];
        }
        find(&config.join("sessions"), 4, &|n| n.starts_with("rollout-") && of_session(n, sid)).into_iter().collect()
    }

    fn take(&mut self, v: &Value) {
        match (v["type"].as_str(), v["payload"]["type"].as_str()) {
            (Some("turn_context"), _) => {
                if let Some(m) = v["payload"]["model"].as_str().filter(|m| !m.is_empty()) {
                    self.model = m.to_owned();
                }
            }
            (Some("event_msg"), Some("token_count")) => {
                let info = &v["payload"]["info"];
                let total = &info["total_token_usage"];
                if !total.is_object() {
                    return;
                }
                let n = |u: &Value, k: &str| u[k].as_i64().unwrap_or(0);
                // The increment over the previous total; when the total went back (a rewound
                // thread), this request's own usage.
                let delta = |k: &str| match self.last.as_ref() {
                    Some(prev) if n(total, "total_tokens") >= n(prev, "total_tokens") => {
                        (n(total, k) - n(prev, k)).max(0)
                    }
                    Some(_) => n(&info["last_token_usage"], k),
                    None => n(total, k),
                };
                let (input, cached, cache_write, output) = (
                    delta("input_tokens"),
                    delta("cached_input_tokens"),
                    delta("cache_write_input_tokens"),
                    delta("output_tokens"),
                );
                let added = counts(
                    (input - cached - cache_write).max(0),
                    output,
                    cached,
                    cache_write,
                    delta("reasoning_output_tokens"),
                    match delta("total_tokens") {
                        0 => input + output,
                        t => t,
                    },
                );
                self.last = Some(total.clone());
                if added != counts(0, 0, 0, 0, 0, 0) {
                    self.by_model.entry(self.model.clone()).or_default().add(&added);
                }
            }
            _ => {}
        }
    }

    fn by_model(&self) -> BTreeMap<String, Tokens> {
        self.by_model.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each skill kept from the agent is off in its settings, by where it is; one gone, or no longer
    /// kept, is not, and the rest of the settings stays.
    #[test]
    fn the_persons_skills_are_turned_off_one_by_one() {
        let dir = janus_base::testkit::scratch::dir("the_persons_skills_are_turned_off_one_by_one");
        let (person, config) = (dir.join("person"), dir.join("config"));
        let skills = person.join(".agents/skills");
        for name in ["one", "set/two", "one/deep"] {
            std::fs::create_dir_all(skills.join(name)).unwrap();
            std::fs::write(skills.join(name).join("SKILL.md"), "x").unwrap();
        }
        // One kept elsewhere and linked, and a link that leads back up.
        std::fs::create_dir_all(dir.join("elsewhere")).unwrap();
        std::fs::write(dir.join("elsewhere/SKILL.md"), "x").unwrap();
        janus_base::sys::link(dir.join("elsewhere"), skills.join("linked")).unwrap();
        janus_base::sys::link(&skills, skills.join("set/around")).unwrap();
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("config.toml"), "model = \"m\"\n").unwrap();
        let app = crate::testkit::agents(&dir.join("janus"));
        let turned_off = || {
            let rules = app.hidden_from(Some(crate::kinds::AgentKind::Codex)).unwrap();
            let place = Place { config: &config, home: &config, mac_signed_in: false, person: &person, rules: &rules };
            fit_windows(&place).unwrap();
            let t: toml::Table = std::fs::read_to_string(config.join("config.toml")).unwrap().parse().unwrap();
            assert_eq!(t["model"].as_str(), Some("m"));
            let rules = t.get("skills").map(|s| s["config"].as_array().unwrap().clone()).unwrap_or_default();
            assert!(rules.iter().all(|r| r["enabled"].as_bool() == Some(false)));
            rules.iter().map(|r| PathBuf::from(r["path"].as_str().unwrap())).collect::<BTreeSet<_>>()
        };
        let at = |dir: PathBuf| dir.join("SKILL.md").real_path().unwrap();
        let all = BTreeSet::from([
            at(skills.join("one")),
            at(skills.join("set/two")),
            at(skills.join("one/deep")),
            at(dir.join("elsewhere")),
        ]);
        assert_eq!(turned_off(), all);
        assert_eq!(turned_off(), all, "written once");
        std::fs::remove_dir_all(skills.join("one")).unwrap();
        assert_eq!(turned_off().len(), 2);
        app.save_host_env(&json!({ "paths": [] })).unwrap();
        assert!(turned_off().is_empty(), "the person lets agents have them");
    }

    /// A sandbox is chosen where there is none; one the person chose, and what else is set there, stays.
    #[test]
    fn a_sandbox_is_chosen_where_there_is_none() {
        let with = |text: &str| {
            let mut t: toml::Table = text.parse().unwrap();
            choose_sandbox(&mut t);
            t
        };
        let ours: toml::Table = "[windows]\nsandbox = 'unelevated'\n[features]\nprefer_mxc = true".parse().unwrap();
        assert_eq!(with(""), ours);
        assert_eq!(with(&ours.to_string()), ours);
        let theirs = "[windows]\nsandbox = 'elevated'\n[features]\nother = true";
        assert_eq!(with(theirs), theirs.parse().unwrap());
        assert_eq!(with("[features]\nprefer_mxc = false")["features"]["prefer_mxc"].as_bool(), Some(false));
    }

    /// Only an error Codex tries again by itself is a retry: one it gives up on, or of another turn,
    /// comes in the same place without `willRetry`.
    #[test]
    fn a_retry_is_an_error_it_tries_again() {
        let update =
            |error: Value| json!({ "sessionUpdate": "session_info_update", "_meta": { "codex": { "error": error } } });
        let details = "unexpected status 503 Service Unavailable: overloaded";
        let error = json!({ "message": "Reconnecting... 2/5", "additionalDetails": details, "willRetry": true });
        let read = retrying(&update(error.clone())).unwrap();
        assert_eq!((read.step.as_str(), read.reason.as_str()), ("Reconnecting... 2/5", details));
        let bare = retrying(&update(
            json!({ "message": "Reconnecting... 1/5", "additionalDetails": null, "willRetry": true }),
        ));
        assert_eq!(bare.unwrap().reason, "Reconnecting... 1/5");
        for other in [json!(false), json!(null), json!("true")] {
            let mut error = error.clone();
            error["willRetry"] = other;
            assert_eq!(retrying(&update(error)), None);
        }
        assert_eq!(retrying(&json!({ "sessionUpdate": "session_info_update", "title": "x" })), None);
    }
}
