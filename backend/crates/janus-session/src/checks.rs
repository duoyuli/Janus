//! Checking an agent step by step (runtime, launch command, credentials, a session and a trial prompt).

use crate::Sessions;
use crate::acp::client::AcpConn;
use crate::acp::client::Incoming;
use anyhow::Context;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use janus_agents::Agent;
use janus_agents::AgentCheck;
use janus_agents::AuthMethod;
use janus_agents::CheckStep;
use janus_agents::LoginState;
use janus_agents::session_options::{offer_opening_modes, session_options};
use janus_base::util::now_ms;
use janus_base::util::str_of;
use serde_json::Value;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::time::Duration;

/// How long a check waits for the agent to finish the ACP handshake, and then to open a session.
const CHECK_WAIT: Duration = Duration::from_secs(60);

impl Sessions {
    /// Start a configuration check in the background, so it finishes even if the app that asked
    /// goes away. Asking again while it runs returns the running check.
    pub fn start_check(self: &Arc<Self>, id: &str) -> Result<Agent> {
        self.start_check_by(id, false)
    }

    /// `start_check`, begun by Janus itself or not (`Agent::checked_by_janus`).
    fn start_check_by(self: &Arc<Self>, id: &str, janus: bool) -> Result<Agent> {
        let mut running = self.checks.0.lock().unwrap();
        let _one_at_a_time = self.agents.one_at_a_time();
        let mut c = self.agents.agent(id)?;
        if let AgentCheck::Checking { started } = c.check_state()
            && running.get(id) == Some(&started)
        {
            return Ok(c);
        }
        let started = now_ms();
        c.set_check(AgentCheck::Checking { started });
        c.check = Some(vec![]);
        c.checked_by_janus = janus;
        self.agents.put_agent(&c)?;
        running.insert(id.to_string(), started);
        drop(running);
        let sessions = self.clone();
        let id = id.to_string();
        tokio::spawn(async move {
            let _ended = CheckEnded { sessions: sessions.clone(), id: id.clone(), started };
            if let Err(err) = sessions.run_check(&id, started).await {
                janus_base::config::log(format!("check {id} failed to record: {err:#}"));
            }
        });
        Ok(c)
    }

    /// A check or a login left half-done by a restart: the task that would have recorded its end
    /// went with the old process, and so did the login's program (`process::ending_with_janus`). The check
    /// reads as "not checked" again and the login as failed, so the next login starts a new one.
    pub fn reset_stale_checks(&self) -> Result<()> {
        for c in self.k.db.list::<Agent>()? {
            self.agents.change(&c.id, |c| {
                let testing = matches!(c.check_state(), AgentCheck::Checking { .. });
                let logging_in = c.login_state() == Some(LoginState::Running);
                if testing {
                    c.set_check(AgentCheck::Unchecked);
                }
                if logging_in {
                    c.login_over(LoginState::Failed, Some("登录时 Janus 退出了".into()));
                }
                testing || logging_in
            })?;
        }
        Ok(())
    }

    /// Agents whose passing check an older Janus made (`Agent::outdated`), such as one before
    /// checks read each model's effort: the start page would offer no effort on a model that
    /// has one. Each is checked again, once, in the background.
    pub fn check_outdated_agents(self: &Arc<Self>) -> Result<()> {
        for c in self.k.db.list::<Agent>()?.into_iter().filter(Agent::outdated) {
            self.start_check_by(&c.id, true)?;
        }
        Ok(())
    }

    /// Record one step of the check so the app can show progress while it runs.
    fn check_step(&self, id: &str, check: &mut Check, name: &str, ok: Option<bool>, detail: String) {
        check.steps.retain(|s| s.step != name);
        check.steps.push(CheckStep { step: name.into(), ok, detail: self.agents.redact(id, &detail) });
        let recorded = self.agents.change(id, |c| {
            let own = check.owns(c);
            if own {
                c.check = Some(check.steps.clone());
            }
            own
        });
        janus_base::config::logged(recorded, "recording a step of an agent's check");
    }

    /// What the chosen auth method needs before the agent can start, checked without launching it.
    pub(crate) fn credential_check(&self, c: &Agent) -> (bool, String) {
        let home = self.agents.agent_config(&c.id);
        let secrets = match janus_agents::environment::read_secrets(&self.k.cfg.layout.agent_secrets(&c.id)) {
            Ok(s) => s,
            Err(_) => return (false, "无法读取 Agent 凭据文件".into()),
        };
        let has = |k: &str| secrets[k].as_str().is_some_and(|v| !v.is_empty());
        match c.auth {
            AuthMethod::Import => {
                // What the kind copies, as it is now in the agent's home.
                let files: Vec<String> =
                    c.kind.driver().import_plan(&home, &self.k.cfg.host_home).into_iter().map(|(f, _)| f).collect();
                let env: Vec<String> =
                    secrets["importedEnv"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
                if files.is_empty() && env.is_empty() {
                    (false, "没有复制到任何配置，请检查来源目录后重新保存".into())
                } else {
                    (
                        true,
                        [files.join("、"), env.iter().map(|e| format!("${e}")).collect::<Vec<_>>().join("、")]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join("，"),
                    )
                }
            }
            AuthMethod::Chatgpt | AuthMethod::Account => {
                if self.agents.logged_in(c) == Some(true) {
                    (true, "已登录".into())
                } else {
                    (false, "还没有登录".into())
                }
            }
            AuthMethod::Apikey => c.kind.profile().api_check(c, &has),
            AuthMethod::Oauth => {
                if has("token") {
                    (true, "已保存 OAuth Token".into())
                } else {
                    (false, "没有填写 OAuth Token".into())
                }
            }
        }
    }

    /// The full configuration check: runtime → launch command → credentials → ACP handshake → session and models →
    /// one real reply. A check that a newer one or a save of the agent replaced records nothing.
    async fn run_check(self: &Arc<Self>, id: &str, started: i64) -> Result<()> {
        // The session the check opens works in an empty folder of its own.
        let probe = self.k.cfg.layout.agent_check(id);
        std::fs::create_dir_all(&probe)?;
        let logs = self.k.cfg.layout.agent_logs(id);
        std::fs::create_dir_all(&logs)?;
        let log = logs.join("check.log");
        let _ = janus_base::sys::remove_file(&log);
        let mut check = Check { started, steps: vec![] };
        let c0 = self.agents.agent(id)?;

        let outcome: Result<Found> = async {
            // An agent's runtime is installed the first time it is needed: here, before the check uses it.
            let kind = c0.kind;
            self.check_step(id, &mut check, "运行组件", None, "检查运行组件…".into());
            let sessions = self.clone();
            let installed = tokio::task::spawn_blocking(move || sessions.agents.ensure_runtime(kind)).await?;
            match installed {
                Ok(Some(v)) => self.check_step(id, &mut check, "运行组件", Some(true), format!("已安装 {v}")),
                Ok(None) => {
                    let v = self.agents.runtime_version(kind).unwrap_or_default();
                    self.check_step(id, &mut check, "运行组件", Some(true), format!("已安装 {v}"));
                }
                Err(err) => {
                    self.check_step(id, &mut check, "运行组件", Some(false), format!("安装失败：{err:#}"));
                    return Err(err);
                }
            }
            let spec = match self.spec_for(id) {
                Ok(spec) => spec,
                Err(err) => {
                    self.check_step(id, &mut check, "启动命令", Some(false), format!("{err:#}"));
                    return Err(err);
                }
            };
            let program = if spec.kind.profile().runtime.acp_args().is_empty() {
                spec.args.first().cloned().unwrap_or_else(|| spec.program.clone())
            } else {
                spec.program.clone()
            };
            self.check_step(id, &mut check, "启动命令", Some(true), program);

            let (cred_ok, cred) = self.credential_check(&c0);
            self.check_step(id, &mut check, "凭据", Some(cred_ok), cred.clone());
            if !cred_ok {
                bail!("{cred}");
            }

            self.check_step(id, &mut check, "启动 Agent", None, "通过 ACP 握手…".into());
            let (conn, mut rx) = match tokio::time::timeout(CHECK_WAIT, AcpConn::spawn(&spec, &probe, || janus_base::util::open_log(&log))).await {
                Ok(Ok(x)) => x,
                Ok(Err(err)) => {
                    self.check_step(id, &mut check, "启动 Agent", Some(false), format!("{err:#}"));
                    return Err(err);
                }
                Err(_) => {
                    let why = format!("{} 秒内没有完成 ACP 握手", CHECK_WAIT.as_secs());
                    self.check_step(id, &mut check, "启动 Agent", Some(false), why.clone());
                    bail!("{why}");
                }
            };
            self.check_step(id, &mut check, "启动 Agent", Some(true), format!("{} {}", conn.agent_info["name"].as_str().unwrap_or("agent"), conn.agent_info["version"].as_str().unwrap_or("")));

            let mut opened = HashSet::new();
            let result: Result<Found> = async {
                self.check_step(id, &mut check, "打开会话", None, "读取模型列表…".into());
                let session = conn.send_request("session/new", json!({ "cwd": probe, "mcpServers": [] }), Some(CHECK_WAIT)).await;
                let session = match session {
                    Ok(s) => s,
                    Err(err) => {
                        self.check_step(id, &mut check, "打开会话", Some(false), format!("{err:#}"));
                        return Err(err);
                    }
                };
                let sid = session["sessionId"].as_str().context("session/new 没有返回 sessionId")?.to_string();
                opened.insert(sid.clone());
                conn.skip_startup_banner(&mut rx, &session).await;
                conn.read_quota();
                let mut options = session_options(&session);
                offer_opening_modes(&mut options, conn.kind);
                let models = options["model"]["options"].as_array().map(|a| a.len()).unwrap_or(0);
                let perms: Vec<String> = options["controls"].as_array().cloned().unwrap_or_default().iter().filter(|c| c["permission"] == true).map(|c| match c["options"].as_array() {
                    Some(o) if !o.is_empty() => format!("{}：{}", str_of(c, "name"), o.iter().map(|x| str_of(x, "name").to_string()).collect::<Vec<_>>().join(" / ")),
                    _ => format!("{}（开关）", str_of(c, "name")),
                }).collect();
                let models = if models > 0 { format!("{models} 个模型，默认 {}", options["model"]["current"].as_str().unwrap_or("")) } else { "Agent 没有提供模型列表".into() };
                self.check_step(id, &mut check, "打开会话", Some(true), if perms.is_empty() { format!("{models}；没有声明权限模式") } else { format!("{models}；{}", perms.join("；")) });

                self.check_step(id, &mut check, "试运行", None, "发送一句测试消息…".into());
                let prompt = conn.request("session/prompt", json!({ "sessionId": sid, "prompt": [{ "type": "text", "text": "Reply with exactly the word PONG and nothing else." }] }));
                tokio::pin!(prompt);
                let mut reply = String::new();
                let mut failed = None;
                let deadline = tokio::time::sleep(Duration::from_secs(120));
                tokio::pin!(deadline);
                let run: Result<()> = loop {
                    // Messages first: the agent's reply arrives before its prompt response, and a
                    // fast agent has both ready at once; picking the response first lost the reply.
                    tokio::select! {
                        biased;
                        Some(msg) = rx.recv() => match msg {
                            Incoming::Notification { params, .. } => {
                                let u = &params["update"];
                                let profile = conn.kind.profile();
                                if let Some(why) = profile.turn_failed.and_then(|read| read(u)) {
                                    failed = Some(why);
                                } else if profile.retrying.is_some_and(|read| read(u).is_some()) {
                                    // Not yet a reply, nor the end of the turn.
                                } else if u["sessionUpdate"] == "agent_message_chunk" {
                                    reply.push_str(u["content"]["text"].as_str().unwrap_or(""));
                                }
                            }
                            Incoming::Request { id, method, .. } => { let _ = conn.respond(id, crate::requests::cancelled_reply(&method)).await; }
                            Incoming::Closed => break Err(anyhow!("Agent 进程已退出")),
                        },
                        r = &mut prompt => break r.and_then(|_| failed.take().map_or(Ok(()), |why| Err(anyhow!(why)))),
                        _ = &mut deadline => break Err(anyhow!("120 秒内没有回复")),
                    }
                };
                if let Err(err) = run {
                    self.check_step(id, &mut check, "试运行", Some(false), format!("{err:#}"));
                    return Err(err);
                }
                if reply.trim().is_empty() {
                    self.check_step(id, &mut check, "试运行", Some(false), "Agent 没有返回任何内容，可能是模型或凭据有误".into());
                    bail!("Agent 没有返回任何内容");
                }
                if let Err(err) = conn.kind.profile().answered(&reply) {
                    self.check_step(id, &mut check, "试运行", Some(false), format!("{err:#}"));
                    return Err(err);
                }
                self.check_step(id, &mut check, "试运行", Some(true), format!("回复：{}", janus_base::text::clip(reply.trim(), 40)));
                options["effortByModel"] = efforts_by_model(&conn, &sid, &options).await;
                Ok(Found { agent_info: conn.agent_info.clone(), options, reply: reply.trim().to_string() })
            }
            .await;
            conn.kill().await;
            // Nobody goes back to the check's session: what the agent kept of it goes with it.
            let config = self.agents.agent_config(id);
            janus_agents::agent_records::forget(&config, &opened);
            janus_agents::agent_records::forget_dir(&config, self.k.cfg.layout.home(), &probe);
            result
        }
        .await;

        let mut passed = false;
        self.agents.change(id, |c| {
            if !check.owns(c) {
                return false;
            }
            c.checked_at = Some(now_ms());
            c.elapsed_ms = Some(now_ms() - started);
            c.check = Some(check.steps.clone());
            match outcome {
                Ok(found) => {
                    c.set_check(AgentCheck::Ok);
                    c.agent_info = Some(found.agent_info);
                    c.options = Some(found.options);
                    c.reply = Some(janus_base::text::clip(&self.agents.redact(id, &found.reply), 80));
                    passed = true;
                }
                Err(err) => {
                    let failed = check
                        .steps
                        .iter()
                        .find(|s| s.ok == Some(false))
                        .map(|s| format!("{}：{}", s.step, s.detail))
                        .unwrap_or_else(|| format!("{err:#}"));
                    c.set_check(AgentCheck::Error {
                        error: self.agents.redact(id, &failed),
                        log: self.agents.redact(id, &janus_base::util::file_tail(&log, 15)),
                    });
                }
            }
            true
        })?;
        if passed {
            self.agents.answered(id, started)?;
        }
        Ok(())
    }
}

/// The configuration checks running in this process: when each agent's started. A record
/// that reads `testing` with another start time was cut off (a panic in the check), so asking
/// again starts a new one instead of returning it.
#[derive(Default)]
pub struct CheckState(StdMutex<HashMap<String, i64>>);

/// One running check: its steps so far, and when it started, which tells whether the stored
/// record is still its own. Saving the agent writes a record without that start time, and
/// a newer check writes its own: either way this one stops recording.
struct Check {
    started: i64,
    steps: Vec<CheckStep>,
}

impl Check {
    fn owns(&self, c: &Agent) -> bool {
        c.check_started_at() == Some(self.started)
    }
}

/// What a passing check found: the agent's handshake, its session options and its reply.
struct Found {
    agent_info: Value,
    options: Value,
    reply: String,
}

/// Takes a check off the running list when it ends, also when it panics.
struct CheckEnded {
    sessions: Arc<Sessions>,
    id: String,
    started: i64,
}

impl Drop for CheckEnded {
    fn drop(&mut self) {
        if let Ok(mut running) = self.sessions.checks.0.lock()
            && running.get(&self.id) == Some(&self.started)
        {
            running.remove(&self.id);
        }
    }
}

/// The reasoning effort each model offers, read by switching the check's session to every model
/// in turn (after its trial run, which used the default model): OpenCode, for one, offers other
/// levels on each model and none on some. A model whose switch fails or says nothing is left out,
/// and takes the default model's (`effort_on`).
async fn efforts_by_model(conn: &AcpConn, sid: &str, options: &Value) -> Value {
    let mut out = serde_json::Map::new();
    let Some(model) = options["model"]["id"].as_str() else { return json!(out) };
    let current = options["model"]["current"].as_str().unwrap_or_default();
    for choice in options["model"]["options"].as_array().into_iter().flatten() {
        let Some(value) = choice["value"].as_str() else { continue };
        if value == current {
            out.insert(value.into(), options["effort"].clone());
            continue;
        }
        let params = json!({ "sessionId": sid, "configId": model, "value": value });
        match conn.send_request("session/set_config_option", params, Some(MODEL_SWITCH_WAIT)).await {
            Ok(r) if r["configOptions"].is_array() => {
                out.insert(value.into(), session_options(&r)["effort"].clone());
            }
            _ => {}
        }
    }
    json!(out)
}

/// How long the check waits for one model switch while it reads each model's effort.
const MODEL_SWITCH_WAIT: Duration = Duration::from_secs(10);

#[cfg(test)]
mod tests {
    use super::*;
    use janus_agents::AgentPhase;
    use janus_base::paths::Written;
    use janus_base::testkit::input;
    use janus_store::ConfigKind;

    /// Before a trial run, each sign-in method says whether what it needs is there: a key or a
    /// token saved, a ChatGPT login, a Pi endpoint, files or variables copied. A secrets file Janus
    /// cannot read fails every method.
    #[test]
    fn each_sign_in_says_whether_it_has_what_it_needs() {
        let dir = janus_base::testkit::scratch::dir("credential-check");
        let sessions = crate::testkit::sessions(&dir);
        let agent = |id: &str, base: &str, extra: Value| -> Agent {
            serde_json::from_value(janus_agents::testkit::test_agent(id, base, extra)).unwrap()
        };
        let check = |c: &Agent, secrets: Value| {
            janus_agents::environment::write_secrets(&sessions.k.cfg.layout.agent_secrets(&c.id), &secrets).unwrap();
            sessions.credential_check(c)
        };
        let no = |why: &str| (false, why.to_string());
        let yes = |what: &str| (true, what.to_string());

        let codex = agent("cx", "codex", json!({}));
        assert_eq!(check(&codex, json!({})), no("没有填写 API Key"));
        assert_eq!(check(&codex, json!({ "apiKey": "" })), no("没有填写 API Key"));
        assert_eq!(check(&codex, json!({ "apiKey": "k" })), yes("已保存 API Key"));
        let claude = agent("cc", "claude", json!({}));
        assert_eq!(check(&claude, json!({})), yes("由 Claude Code 在试运行时验证环境变量"));
        let oauth = agent("oa", "claude", json!({ "auth": "oauth" }));
        assert_eq!(check(&oauth, json!({})), no("没有填写 OAuth Token"));
        assert_eq!(check(&oauth, json!({ "token": "t" })), yes("已保存 OAuth Token"));
        let pi = agent("pi", "pi", json!({}));
        assert_eq!(check(&pi, json!({ "apiKey": "k" })), no("没有填写 Base URL"));
        let pi = agent("pi", "pi", json!({ "baseUrl": "https://gw.example/v1" }));
        assert_eq!(check(&pi, json!({})), no("没有填写 API Key"));

        let chatgpt = agent("gpt", "codex", json!({ "auth": "chatgpt" }));
        assert_eq!(check(&chatgpt, json!({})), no("还没有登录"));
        std::fs::create_dir_all(sessions.agents.agent_config("gpt")).unwrap();
        std::fs::write(sessions.agents.agent_config("gpt").join("auth.json"), "{}").unwrap();
        assert_eq!(check(&chatgpt, json!({})), yes("已登录"));

        let import = agent("imp", "codex", json!({ "auth": "import" }));
        assert_eq!(check(&import, json!({})), no("没有复制到任何配置，请检查来源目录后重新保存"));
        let home = sessions.agents.agent_config("imp");
        std::fs::create_dir_all(&home).unwrap();
        for f in ["config.toml", "auth.json", "notes.txt"] {
            std::fs::write(home.join(f), "").unwrap();
        }
        let (ok, said) = check(&import, json!({ "importedEnv": { "OPENAI_API_KEY": "sk" } }));
        let mut files: Vec<&str> = said.split('，').next().unwrap().split('、').collect();
        files.sort();
        assert!(ok);
        assert_eq!(files, ["auth.json", "config.toml"], "{said}");
        assert!(said.ends_with("，$OPENAI_API_KEY") && !said.contains("sk"), "{said}");

        std::fs::write(sessions.k.cfg.layout.agent_secrets("cx"), "not json").unwrap();
        assert_eq!(sessions.credential_check(&codex), no("无法读取 Agent 凭据文件"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A restart in the middle of a check or a login leaves neither stuck: the agent no
    /// longer reads as testing or logging in, and the next login is not taken for one running.
    #[test]
    fn a_restart_ends_a_check_or_login_left_running() {
        let dir = janus_base::testkit::scratch::dir("stale-checks");
        let sessions = crate::testkit::sessions(&dir);
        let login = json!({ "auth": "chatgpt", "login": { "state": "running", "at": 1 } });
        let check = json!({ "status": "checking", "checkStartedAt": 1 });
        let settled = json!({ "status": "ok", "login": { "state": "done", "at": 1 } });
        for (id, extra) in [("logging-in", login), ("checking", check), ("settled", settled)] {
            let c = janus_agents::testkit::test_agent(id, "codex", extra);
            sessions.k.db.put_config(ConfigKind::Agent, id, &c, 1).unwrap();
        }

        let mut heard = sessions.k.changes.subscribe();
        sessions.reset_stale_checks().unwrap();
        let mut changed = vec![];
        while let Ok(janus_kernel::Change::Agents(id)) = heard.try_recv() {
            changed.push(id);
        }
        changed.sort();
        assert_eq!(changed, ["checking", "logging-in"], "the app hears of each agent that changed");

        let all: Vec<Value> = sessions.agents.agents().unwrap().iter().map(|c| json!(c)).collect();
        let get = |id: &str| all.iter().find(|c| c["id"] == id).unwrap().clone();
        let logging_in = get("logging-in");
        assert_eq!(logging_in["login"]["state"], "failed");
        assert_eq!(logging_in["phase"], "logged_out", "the card offers to log in again");
        assert_eq!(get("checking")["status"], "unchecked");
        let settled = get("settled");
        assert_eq!((settled["status"].as_str(), settled["login"]["at"].as_i64()), (Some("ok"), Some(1)), "left alone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An agent whose passing check an older Janus made is checked again; one passed by this
    /// Janus, and one never checked, are left alone.
    #[tokio::test]
    async fn an_outdated_agent_is_checked_again() {
        let dir = janus_base::testkit::scratch::dir("check-for-efforts");
        let sessions = crate::testkit::sessions(&dir);
        let agents = [
            ("before", json!({ "status": "outdated", "options": { "effort": null, "effortByModel": {} } })),
            ("after", json!({ "status": "ok", "options": { "effort": null, "effortByModel": {} } })),
            ("never", json!({ "status": "unchecked" })),
        ];
        for (id, extra) in agents {
            sessions
                .k
                .db
                .put_config(ConfigKind::Agent, id, &janus_agents::testkit::test_agent(id, "opencode", extra), 1)
                .unwrap();
        }
        // The checks it starts run once this test yields; their states are read before.
        sessions.check_outdated_agents().unwrap();
        let state = |id: &str| sessions.agents.agent(id).unwrap().check_state();
        assert!(matches!(state("before"), AgentCheck::Checking { .. }));
        assert_eq!((state("after"), state("never")), (AgentCheck::Ok, AgentCheck::Unchecked));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Asking for a check while one runs returns it; once it is no longer running (it panicked),
    /// asking starts a new one. A check that a save or a newer check replaced records nothing.
    #[tokio::test]
    async fn only_the_latest_check_of_an_agent_records_its_result() {
        let dir = janus_base::testkit::scratch::dir("check-owner");
        let sessions = crate::testkit::sessions(&dir);
        // An agent that never answers the handshake keeps its check running: the scripted agent,
        // told to stay mute.
        let fake = dir.join("fake");
        std::fs::create_dir_all(&fake).unwrap();
        std::fs::write(fake.join("mute"), "").unwrap();
        let slow =
            janus_agents::testkit::test_agent("slow", "claude", json!({ "env": { "FAKE_DIR": fake.written() } }));
        sessions.k.db.put_config(ConfigKind::Agent, "slow", &slow, 1).unwrap();
        let first = sessions.start_check("slow").unwrap();
        let again = sessions.start_check("slow").unwrap();
        assert_eq!(again.check_started_at(), first.check_started_at(), "the running check is returned");
        sessions.checks.0.lock().unwrap().clear();
        std::thread::sleep(Duration::from_millis(2));
        let fresh = sessions.start_check("slow").unwrap();
        assert_ne!(fresh.check_started_at(), first.check_started_at(), "a check no longer running is started anew");

        // An agent that exits at once (the scripted agent without its FAKE_DIR) ends its check
        // quickly; the record now belongs to another.
        let gone = janus_agents::testkit::test_agent(
            "gone",
            "claude",
            json!({ "status": "checking", "checkStartedAt": 2, "check": [] }),
        );
        sessions.k.db.put_config(ConfigKind::Agent, "gone", &gone, 1).unwrap();
        sessions.run_check("gone", 1).await.unwrap();
        let after = sessions.agents.agent("gone").unwrap();
        assert_eq!(
            (after.check_state(), after.check),
            (AgentCheck::Checking { started: 2 }, Some(vec![])),
            "untouched"
        );
        sessions.run_check("gone", 2).await.unwrap();
        assert!(
            matches!(sessions.agents.agent("gone").unwrap().check_state(), AgentCheck::Error { .. }),
            "its own check records the result"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What else changes the agent during its check (its stand-in, the quota found out, a deletion) reads the
    /// record, changes it and writes it back: the check writes nothing in between, or one would undo the other.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_check_waits_for_whoever_is_changing_the_agent() {
        let dir = janus_base::testkit::scratch::dir("check-beside");
        let sessions = crate::testkit::sessions(&dir);
        let fake = dir.join("fake");
        std::fs::create_dir_all(&fake).unwrap();
        std::fs::write(fake.join("script.json"), "{}").unwrap();
        let extra = json!({ "env": { "FAKE_DIR": fake.written() }, "status": "checking", "checkStartedAt": 1 });
        let agent = janus_agents::testkit::test_agent("a", "claude", extra);
        sessions.k.db.put_config(ConfigKind::Agent, "a", &agent, 1).unwrap();

        let mut check = None;
        sessions
            .agents
            .change("a", |a| {
                let of = sessions.clone();
                check = Some(tokio::spawn(async move { of.run_check("a", 1).await }));
                let until = std::time::Instant::now() + Duration::from_millis(500);
                while std::time::Instant::now() < until {
                    let now = sessions.agents.agent("a").unwrap();
                    assert!(now.check.is_none(), "written over meanwhile: {:?}", now.check);
                    std::thread::sleep(Duration::from_millis(5));
                }
                a.out_of_quota_at = Some(i64::MAX);
                true
            })
            .unwrap();
        check.unwrap().await.unwrap().unwrap();
        let after = sessions.agents.agent("a").unwrap();
        assert_eq!((after.check_state(), after.out_of_quota_at), (AgentCheck::Ok, Some(i64::MAX)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a check's own session left in the agent's configuration directory goes when it ends,
    /// passed or failed; the sessions beside it stay.
    #[tokio::test]
    async fn a_check_leaves_no_session_behind() {
        let dir = janus_base::testkit::scratch::dir("check-leftovers");
        let sessions = crate::testkit::sessions(&dir);
        for (id, fails) in [("passes", false), ("fails", true)] {
            let fake = dir.join(format!("fake-{id}"));
            std::fs::create_dir_all(&fake).unwrap();
            // The scripted agent keeps a transcript of each session it opens.
            std::fs::write(fake.join("own-sessions"), "").unwrap();
            std::fs::write(fake.join("script.json"), "{}").unwrap();
            if fails {
                std::fs::write(fake.join(format!("quota-{id}")), "").unwrap();
            }
            let env = json!({ "FAKE_DIR": fake.written(), "FAKE_ACCOUNT": id });
            let extra = json!({ "status": "checking", "checkStartedAt": 1, "env": env });
            let agent = janus_agents::testkit::test_agent(id, "claude", extra);
            sessions.k.db.put_config(ConfigKind::Agent, id, &agent, 1).unwrap();
            let projects = sessions.agents.agent_config(id).join("projects");
            let theirs = projects.join("-Users-me-app/s1.jsonl");
            std::fs::create_dir_all(theirs.parent().unwrap()).unwrap();
            std::fs::write(&theirs, "{}").unwrap();
            sessions.run_check(id, 1).await.unwrap();
            let state = sessions.agents.agent(id).unwrap().check_state();
            assert_eq!(matches!(state, AgentCheck::Error { .. }), fails, "{id}: {state:?}");
            assert!(theirs.exists());
            assert_eq!(std::fs::read_dir(&projects).unwrap().count(), 1, "{id}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The trial run of an account that has to be verified first fails, though the turn ended as any does.
    #[tokio::test]
    async fn an_account_to_verify_does_not_pass() {
        let dir = janus_base::testkit::scratch::dir("check-verify");
        let sessions = crate::testkit::sessions(&dir);
        let fake = dir.join("fake");
        std::fs::create_dir_all(&fake).unwrap();
        std::fs::write(fake.join("verify-account"), "").unwrap();
        let extra = json!({ "auth": "import", "status": "checking", "checkStartedAt": 1, "env": { "FAKE_DIR": fake.written() } });
        let agent = janus_agents::testkit::test_agent("agy", "antigravity", extra);
        let config = sessions.agents.agent_config("agy").join("antigravity-cli");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("settings.json"), "{}").unwrap();
        sessions.k.db.put_config(ConfigKind::Agent, "agy", &agent, 1).unwrap();
        sessions.run_check("agy", 1).await.unwrap();
        let AgentCheck::Error { error, .. } = sessions.agents.agent("agy").unwrap().check_state() else {
            panic!("the check passed");
        };
        assert!(error.starts_with("试运行") && error.contains("Verification Required"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The trial run on Pi fails with what the endpoint said, though `pi-acp` ends the turn as any other; the
    /// key is taken out of it, and what to do is read past the step's name.
    #[tokio::test]
    async fn a_pi_whose_model_did_not_answer_does_not_pass() {
        let dir = janus_base::testkit::scratch::dir("check-pi");
        let sessions = crate::testkit::sessions(&dir);
        for (id, title) in [("badkey", "凭据失效"), ("nomodel", "模型不存在"), ("offline", "拒绝了连接")]
        {
            let fake = dir.join(format!("fake-{id}"));
            std::fs::create_dir_all(&fake).unwrap();
            std::fs::write(fake.join("pi-fails"), id).unwrap();
            let extra = json!({ "auth": "import", "status": "checking", "checkStartedAt": 1, "env": { "FAKE_DIR": fake.written() } });
            let agent = janus_agents::testkit::test_agent(id, "pi", extra);
            let config = sessions.agents.agent_config(id);
            std::fs::create_dir_all(&config).unwrap();
            for f in ["auth.json", "settings.json"] {
                std::fs::write(config.join(f), "{}").unwrap();
            }
            sessions.k.db.put_config(ConfigKind::Agent, id, &agent, 1).unwrap();
            sessions.run_check(id, 1).await.unwrap();
            let AgentCheck::Error { error, log } = sessions.agents.agent(id).unwrap().check_state() else {
                panic!("{id}: the check passed");
            };
            assert!(error.starts_with("试运行：") && !error.contains("sk-stand-in"), "{id}: {error}");
            let who = janus_base::problem::agent::Who { name: "Pi", agent: Some(id) };
            let problem = janus_agents::sign_in::check_failed(&error, &log, who, janus_base::lang::Lang::Zh);
            assert!(problem.title.contains(title), "{id}: {}", problem.title);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A check's state is written whole: running has its start, failing has its reason, and a
    /// pass clears the reason of an earlier failure.
    #[test]
    fn a_check_state_is_written_whole() {
        let mut c: Agent = input(janus_agents::testkit::test_agent("x", "claude", json!({})));
        c.set_check(AgentCheck::Checking { started: 5 });
        assert_eq!(c.check_state(), AgentCheck::Checking { started: 5 });
        c.set_check(AgentCheck::Error { error: "凭据：401".into(), log: "tail".into() });
        assert_eq!(c.phase(false), AgentPhase::Error);
        c.set_check(AgentCheck::Ok);
        let stored = json!(c);
        assert!(stored["error"].is_null() && stored["errorLog"].is_null(), "no old reason after a pass: {stored}");
        assert_eq!(stored["checkStartedAt"], 5, "the latest check's start stays, telling late writes apart");
        c.login_started(7);
        assert_eq!((c.login_state(), c.phase(false)), (Some(LoginState::Running), AgentPhase::LoggingIn));
        c.login_over(LoginState::Timeout, None);
        assert_eq!(c.login_state(), Some(LoginState::Timeout));
    }
}
