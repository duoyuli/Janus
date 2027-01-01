//! `janus guide|status|agent|employee|steward`: setting Janus up from a terminal, for the person's
//! own agent (Claude Code, Codex) to run on their word. The command is one more client of the
//! running service: it asks the API as the app does, with the local token read from Janus home,
//! and prints what the service answers as JSON. It changes nothing on disk itself, and it never
//! prints a credential: those come in from stdin or from an environment variable it reads.

use anyhow::{Context, Result, anyhow, bail};
use janus_agents::AgentInput;
use janus_agents::AgentPhase;
use janus_agents::catalog::FieldKey;
use janus_agents::kinds::{Account, AgentKind, Profile, names};
use janus_base::lang::Lang;
use janus_base::text::Joined;
use janus_base::tr;
use janus_base::zh;
use janus_kernel::stream::{AgentNotice, StreamEvent};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Read;
use std::time::Duration;

#[cfg(test)]
mod tests;

/// The subcommands, as `main` tells them from starting the service.
pub const COMMANDS: [&str; 5] = ["guide", "status", "agent", "employee", "steward"];

/// How long a check or a sign-in's page is waited for.
const WAIT: Duration = Duration::from_secs(300);

/// The guide in `lang`. What differs between the kinds is filled in from their profiles: their names,
/// how to find each on this Mac, how each signs in, and those that can lead.
fn guide(lang: Lang) -> String {
    let some = |which: &dyn Fn(&Profile) -> bool, joined| {
        names(AgentKind::ALL.iter().copied().filter(|k| which(k.profile())), lang, joined)
    };
    let own = |p: &Profile| p.account_login.as_ref().filter(|l| matches!(l.account, Account::Own(_))).is_some();
    let no_link = |p: &Profile| p.account_login.as_ref().is_some_and(|l| l.pages.is_empty());
    let shared = |p: &Profile| p.account_login.is_some() && !own(p);
    let env = |p: &Profile| p.catalog.auths.iter().any(|a| a.env);
    let commands: Vec<&str> = AgentKind::ALL.iter().map(|k| k.profile().command).collect();
    let homes: Vec<String> = AgentKind::ALL.iter().map(|k| format!("`{}`", k.profile().home)).collect();
    let ways: Vec<String> = AgentKind::ALL.iter().map(|k| ways(*k, lang)).collect();
    let text = match lang {
        Lang::Zh => janus_assets::cli::GUIDE_ZH,
        Lang::En => janus_assets::cli::GUIDE_EN,
    };
    let words = janus_base::sys::words(lang);
    janus_base::lang::says(janus_base::sys::Os::HERE, text)
        .replace("{find}", words.find_programs)
        .replace("{clipboard}", words.print_clipboard)
        .replace("{kinds}", &some(&|_| true, Joined::Or))
        .replace("{leads}", &names(AgentKind::leads(), lang, Joined::And))
        .replace("{others}", &some(&|p| !p.can_lead(), Joined::And))
        .replace("{commands}", &commands.join(" "))
        .replace("{homes}", &homes.join(lang.pick("、", ", ")))
        .replace("{ways}", &ways.join("\n"))
        .replace("{no_link}", &some(&no_link, Joined::And))
        .replace("{shared}", &some(&shared, Joined::And))
        .replace("{env}", &some(&env, Joined::And))
        .replace("{add}", &kind_ids("|"))
        .trim_end()
        .to_string()
}

/// The ways an agent of `kind` signs in, a line of the guide: each `--auth`, with the options it takes.
fn ways(kind: AgentKind, lang: Lang) -> String {
    let p = kind.profile();
    let ways: Vec<String> = p
        .catalog
        .auths
        .iter()
        .map(|auth| {
            let mut takes: Vec<String> = auth.fields.iter().map(|f| format!("`{}`", option_of(f.key))).collect();
            takes.extend(auth.env.then(|| "`--env-stdin`".to_string()));
            takes.extend(auth.login.then(|| lang.pick("再 `janus agent login`", "then `janus agent login`").into()));
            let takes = takes.join(lang.pick("、", ", "));
            match takes.is_empty() {
                true => format!("`{}`", auth.id.as_str()),
                false => tr!(lang, "`{}`（{takes}）", "`{}` ({takes})", auth.id.as_str()),
            }
        })
        .collect();
    tr!(lang, "- {}，`{kind}`：{}", "- {}, `{kind}`: {}", p.name(), ways.join(lang.pick("、", ", ")))
}

/// The option that gives a sign-in field.
fn option_of(field: FieldKey) -> &'static str {
    match field {
        FieldKey::ApiKey => "--api-key-*",
        FieldKey::Token => "--token-*",
        FieldKey::Source => "--source",
        FieldKey::BaseUrl => "--base-url",
        FieldKey::Api => "--api",
        FieldKey::Model => "--model",
    }
}

/// Every kind as `janus agent add` takes it.
fn kind_ids(between: &str) -> String {
    AgentKind::ALL.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(between)
}

/// The command lines, with the kinds an agent can be added as.
fn usage_lines() -> String {
    USAGE.replace("{kinds}", &kind_ids("|"))
}

const USAGE: &str = "用法（说明见 janus guide）：
  janus guide
  janus status
  janus agent add <{kinds}> --auth <方式> [--id ID] [--name 名字] [字段…] [凭据…] [--no-check]
  janus agent set <agent> [--name 名字] [--auth 方式] [字段…] [凭据…] [--no-check]
  janus agent check <agent>
  janus agent login <agent> [--confirmed]
  janus employee bind <数字员工> [--agent ID] [--model 模型] [--effort 强度] [--permission 值] [--control ID=值]… [--lead | --no-lead]
  janus steward set [--api openai|openai_responses|anthropic] [--base-url 地址] [--model 模型] [--api-key-env 变量 | --api-key-stdin]
  janus steward test
字段：--source 目录、--base-url 地址、--api 接口格式、--model 默认模型
凭据：--api-key-env 变量 | --api-key-stdin、--token-env 变量 | --token-stdin、--env-stdin（KEY=value 一行一个）";

/// A wrong command line: the usage goes with it, and the exit status is 2.
#[derive(Debug)]
struct Usage(String);

impl std::fmt::Display for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Usage {}

fn usage(why: impl Into<String>) -> anyhow::Error {
    anyhow!(Usage(why.into()))
}

/// Run `args` (what follows `janus`) and give the exit status: 0 done, 1 refused or failed (the
/// reason on stderr), 2 a wrong command line.
// @project-doc docs/interfaces/20261031-configuration.md#cli
pub async fn main(args: Vec<String>) -> i32 {
    let found = Janus::find().await;
    match run(found, &args, &mut std::io::stdin(), &|k| std::env::var(k).ok()).await {
        Ok((out, code)) => {
            println!("{out}");
            code
        }
        Err(err) if err.is::<Usage>() => {
            eprintln!("{err}\n\n{}", usage_lines());
            2
        }
        Err(err) => {
            eprintln!("{err:#}");
            1
        }
    }
}

/// The running Janus this command talks to: its address and the local token of its home.
pub(crate) struct Janus {
    base: String,
    token: String,
    http: reqwest::Client,
}

/// What a command line says: the words before the first option, then each option's values.
#[derive(Debug, Default)]
struct Line {
    words: Vec<String>,
    options: BTreeMap<String, Vec<String>>,
}

/// The options that take no value.
const SWITCHES: [&str; 7] =
    ["--no-check", "--confirmed", "--lead", "--no-lead", "--api-key-stdin", "--token-stdin", "--env-stdin"];

impl Line {
    fn parse(args: &[String], allowed: &[&str]) -> Result<Line> {
        let mut line = Line::default();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if !a.starts_with("--") {
                if !line.options.is_empty() {
                    return Err(usage(format!("多余的参数：{a}")));
                }
                line.words.push(a.clone());
                continue;
            }
            let (name, inline) = match a.split_once('=') {
                Some((n, v)) => (n.to_string(), Some(v.to_string())),
                None => (a.clone(), None),
            };
            if !allowed.contains(&name.as_str()) {
                return Err(usage(zh!("这条命令没有 {name} 选项")));
            }
            let value = if SWITCHES.contains(&name.as_str()) {
                if inline.is_some() {
                    return Err(usage(zh!("{name} 不带值")));
                }
                String::new()
            } else {
                match inline.or_else(|| it.next().cloned()) {
                    Some(v) => v,
                    None => return Err(usage(zh!("{name} 后面要有值"))),
                }
            };
            line.options.entry(name).or_default().push(value);
        }
        Ok(line)
    }

    fn one(&self, name: &str) -> Option<&str> {
        self.options.get(name).and_then(|v| v.last()).map(String::as_str)
    }

    fn has(&self, name: &str) -> bool {
        self.options.contains_key(name)
    }
}

/// Where a credential comes from: stdin or a variable of this process's environment. Never an
/// argument, which other programs on the Mac can see and which the shell keeps in its history.
fn secret(
    line: &Line,
    from_env: &str,
    from_stdin: &str,
    stdin: &mut dyn Read,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<String>> {
    match (line.one(from_env), line.has(from_stdin)) {
        (Some(_), true) => Err(usage(format!("{from_env} 和 {from_stdin} 只能用一个"))),
        (Some(var), false) => {
            let value = env(var).filter(|v| !v.trim().is_empty());
            value.map(|v| Some(v.trim().to_string())).with_context(|| format!("环境变量 {var} 没有设置或是空的"))
        }
        (None, true) => {
            let mut text = String::new();
            stdin.read_to_string(&mut text).context("读不到标准输入")?;
            if text.trim().is_empty() {
                bail!("{from_stdin}：标准输入是空的");
            }
            Ok(Some(text.trim().to_string()))
        }
        (None, false) => Ok(None),
    }
}

/// `--*-stdin` reads all of stdin: one of them per command.
fn one_stdin(line: &Line) -> Result<()> {
    let readers = ["--api-key-stdin", "--token-stdin", "--env-stdin"];
    if readers.iter().filter(|r| line.has(r)).count() > 1 {
        return Err(usage("一条命令只能从标准输入读一样东西"));
    }
    Ok(())
}

/// Whether the agent signs in by the variables it is given (`Auth::env`), as with Claude's custom API.
fn env_is_the_way_in(input: &AgentInput) -> bool {
    AgentKind::parse(&input.kind).is_some_and(|k| k.profile().catalog.auth(&input.auth).env)
}

/// The environment lines `given` laid over `current` (the agent editor's text, private values
/// named and not given): a variable given replaces its line, the others stay as they are.
fn merge_env(current: &str, given: &str) -> String {
    let name = |l: &str| {
        let l = l.trim();
        let l = l.strip_prefix("export ").unwrap_or(l).trim();
        l.split('=').next().unwrap_or("").trim().to_string()
    };
    let new: Vec<&str> = given.lines().filter(|l| !l.trim().is_empty() && !l.trim().starts_with('#')).collect();
    let replaced: Vec<String> = new.iter().map(|l| name(l)).collect();
    let mut out: Vec<String> =
        current.lines().filter(|l| !l.trim().is_empty() && !replaced.contains(&name(l))).map(str::to_string).collect();
    out.extend(new.iter().map(|l| l.trim().to_string()));
    out.join("\n")
}

/// The fields an agent's sign-in takes from options: `--source`, `--base-url`, `--api`, `--model`.
const AGENT_FIELDS: [FieldKey; 4] = [FieldKey::Source, FieldKey::BaseUrl, FieldKey::Api, FieldKey::Model];
const AGENT_OPTIONS: [&str; 13] = [
    "--id",
    "--name",
    "--auth",
    "--source",
    "--base-url",
    "--api",
    "--model",
    "--api-key-env",
    "--api-key-stdin",
    "--token-env",
    "--token-stdin",
    "--env-stdin",
    "--no-check",
];

async fn run(
    found: Result<Janus>,
    args: &[String],
    stdin: &mut dyn Read,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<(String, i32)> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["guide"] => {
            // In the language the person set Janus to, when it runs; else Chinese.
            let en = match &found {
                Ok(j) => j.get("/api/language").await.is_ok_and(|v| v["language"] == "en"),
                Err(_) => false,
            };
            Ok((guide(if en { Lang::En } else { Lang::Zh }), 0))
        }
        ["status"] => Ok((pretty(&found?.get("/api/setup-status").await?), 0)),
        ["agent", "add", rest @ ..] => found?.add_agent(&Line::parse(&own(rest), &AGENT_OPTIONS)?, stdin, env).await,
        ["agent", "set", rest @ ..] => {
            // An agent keeps its id.
            let line = Line::parse(&own(rest), &AGENT_OPTIONS[1..])?;
            found?.set_agent(&line, stdin, env).await
        }
        ["agent", "check", id] => found?.check(id).await,
        ["agent", "login", id, rest @ ..] => {
            let line = Line::parse(&own(rest), &["--confirmed"])?;
            if let Some(more) = line.words.first() {
                return Err(usage(format!("多余的参数：{more}")));
            }
            found?.login(id, line.has("--confirmed")).await
        }
        ["employee", "bind", rest @ ..] => {
            let allowed = ["--agent", "--model", "--effort", "--permission", "--control", "--lead", "--no-lead"];
            found?.bind_employee(&Line::parse(&own(rest), &allowed)?).await
        }
        ["steward", "set", rest @ ..] => {
            let allowed = ["--api", "--base-url", "--model", "--api-key-env", "--api-key-stdin"];
            found?.set_steward(&Line::parse(&own(rest), &allowed)?, stdin, env).await
        }
        ["steward", "test"] => Ok((pretty(&found?.send("POST", "/api/steward/test", &json!({})).await?), 0)),
        _ => Err(usage(format!("不认识的命令：janus {}", words.join(" ")))),
    }
}

fn own(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

impl Janus {
    /// The Janus serving this Janus home.
    async fn find() -> Result<Janus> {
        let settings = janus_base::config::read();
        Janus::find_in(&janus_base::layout::Layout::new(settings.home.clone()), &settings.addr).await
    }

    /// The Janus serving the home `layout` lays out: at the configured address `configured`, else
    /// at the one it wrote down when it started (`Layout::addr_file`; the app moves it to another
    /// port when the configured one is taken).
    async fn find_in(layout: &janus_base::layout::Layout, configured: &str) -> Result<Janus> {
        let token = std::fs::read_to_string(layout.local_token()).map(|t| t.trim().to_string()).map_err(|_| {
            anyhow!(
                "{} 里没有 Janus 的本机令牌：Janus 还没在这个 Janus home 上启动过，或者这条命令不在用户自己的终端里运行。先打开 Janus 应用",
                layout.home().display()
            )
        })?;
        let http = reqwest::Client::builder().no_proxy().build()?;
        let mut tried = vec![configured.to_string()];
        if let Ok(written) = std::fs::read_to_string(layout.addr_file())
            && !written.trim().is_empty()
            && written.trim() != configured
        {
            tried.push(written.trim().to_string());
        }
        for addr in tried.iter() {
            let j = Janus { base: format!("http://{addr}"), token: token.clone(), http: http.clone() };
            if j.http.get(format!("{}/api/meta", j.base)).timeout(Duration::from_secs(3)).send().await.is_ok() {
                return Ok(j);
            }
        }
        bail!("连不上 Janus（{}）：先打开 Janus 应用", tried.join("、"))
    }

    #[cfg(test)]
    pub(crate) fn at(base: String, token: String) -> Janus {
        Janus { base, token, http: reqwest::Client::builder().no_proxy().build().unwrap() }
    }

    async fn call(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
        let method = reqwest::Method::from_bytes(method.as_bytes())?;
        let mut req = self.http.request(method, format!("{}{path}", self.base)).bearer_auth(&self.token);
        if let Some(b) = body {
            req = req.header("content-type", "application/json").body(b.to_string());
        }
        let resp = req.send().await.with_context(|| format!("连不上 Janus（{}）：先打开 Janus 应用", self.base))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            bail!("Janus 没有认出这条命令：本机令牌和正在运行的 Janus 对不上，它们不属于同一个 Janus home");
        }
        if !status.is_success() {
            // A refusal is `{"error": Problem, "message": its one line}` (`http::word`).
            let said =
                serde_json::from_str::<Value>(&text).ok().and_then(|v| v["message"].as_str().map(str::to_string));
            bail!("{}", said.unwrap_or(if text.is_empty() { format!("HTTP {status}") } else { text }));
        }
        Ok(if text.is_empty() { Value::Null } else { serde_json::from_str(&text)? })
    }

    async fn get(&self, path: &str) -> Result<Value> {
        self.call("GET", path, None).await
    }

    async fn send(&self, method: &str, path: &str, body: &Value) -> Result<Value> {
        self.call(method, path, Some(body)).await
    }

    async fn status(&self) -> Result<Value> {
        self.get("/api/setup-status").await
    }

    /// The agent `id` as `janus status` shows it.
    async fn agent(&self, id: &str) -> Result<Value> {
        let status = self.status().await?;
        let found = status["agents"].as_array().into_iter().flatten().find(|a| a["id"] == id).cloned();
        found.with_context(|| format!("没有 Agent「{id}」，janus status 列出已有的"))
    }

    /// The global event stream, opened before a change so its news is not missed.
    async fn changes(&self) -> Result<reqwest::Response> {
        let resp = self
            .http
            .get(format!("{}/api/stream", self.base))
            .bearer_auth(&self.token)
            .send()
            .await
            .context("打不开 Janus 的事件流")?;
        if !resp.status().is_success() {
            bail!("打不开 Janus 的事件流（HTTP {}）", resp.status());
        }
        Ok(resp)
    }

    /// Read agent `id` again at each change the stream names for it, until `done` says so.
    async fn watch(
        &self,
        stream: &mut reqwest::Response,
        id: &str,
        done: impl Fn(&Value, Option<AgentPhase>) -> bool,
    ) -> Result<Value> {
        let finished = |a: &Value| done(a, phase(a));
        let a = self.agent(id).await?;
        if finished(&a) {
            return Ok(a);
        }
        let waited = tokio::time::timeout(WAIT, async {
            let mut seen = String::new();
            loop {
                let Some(chunk) = stream.chunk().await? else { bail!("Janus 的事件流断开了") };
                seen.push_str(&String::from_utf8_lossy(&chunk));
                // Whole messages only; a change of this agent, or a `lagged` asking to read again.
                while let Some(end) = seen.find("\n\n") {
                    let message: String = seen.drain(..end + 2).collect();
                    if names_agent(&message, id) {
                        let a = self.agent(id).await?;
                        if finished(&a) {
                            return Ok(a);
                        }
                    }
                }
            }
        })
        .await;
        waited
            .unwrap_or_else(|_| bail!("等了 {} 秒，Agent「{id}」还没有结果，稍后用 janus status 再看", WAIT.as_secs()))
    }

    /// Check agent `id` and wait for the check to end. A failed check exits 1.
    async fn check(&self, id: &str) -> Result<(String, i32)> {
        let mut stream = self.changes().await?;
        self.send("POST", &format!("/api/agents/{id}/check"), &json!({})).await?;
        let a = self.watch(&mut stream, id, |_, phase| phase != Some(AgentPhase::Checking)).await?;
        let code = if phase(&a) == Some(AgentPhase::Ok) { 0 } else { 1 };
        Ok((pretty(&a), code))
    }

    /// Start the account sign-in of agent `id`, which opens the person's browser, and give back its
    /// page as soon as there is one, for a browser that did not open; the sign-in goes on in Janus
    /// after the command ends. `confirmed`: the person was told what it changes and agreed, for an
    /// account the whole Mac shares.
    async fn login(&self, id: &str, confirmed: bool) -> Result<(String, i32)> {
        let mut stream = self.changes().await?;
        self.send("POST", &format!("/api/agents/{id}/login"), &json!({ "confirmed": confirmed })).await?;
        let a = self
            .watch(&mut stream, id, |a, phase| {
                let login = &a["login"];
                login["link"].is_string() || login["givesLink"] != true || phase != Some(AgentPhase::LoggingIn)
            })
            .await?;
        Ok((pretty(&a), 0))
    }

    /// Save the agent `input` and check it unless asked not to.
    async fn save_agent(&self, input: &AgentInput, line: &Line) -> Result<(String, i32)> {
        let saved = self.send("POST", "/api/setup/agents", &json!(input)).await?;
        let id = saved["id"].as_str().context("Janus 没有说保存的是哪个 Agent")?.to_string();
        if line.has("--no-check") {
            return Ok((pretty(&self.agent(&id).await?), 0));
        }
        self.check(&id).await
    }

    /// The sign-in fields and credentials the options give, laid on `input`.
    fn fill_agent(
        input: &mut AgentInput,
        line: &Line,
        stdin: &mut dyn Read,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Option<String>> {
        one_stdin(line)?;
        for field in AGENT_FIELDS {
            if let Some(v) = line.one(option_of(field)) {
                input.set(field, v.to_string());
            }
        }
        if let Some(v) = line.one("--name") {
            input.name = v.to_string();
        }
        if let Some(v) = line.one("--auth") {
            input.auth = v.to_string();
        }
        if let Some(key) = secret(line, "--api-key-env", "--api-key-stdin", stdin, env)? {
            input.set(FieldKey::ApiKey, key);
        }
        if let Some(token) = secret(line, "--token-env", "--token-stdin", stdin, env)? {
            input.set(FieldKey::Token, token);
        }
        if line.has("--env-stdin") {
            let mut text = String::new();
            stdin.read_to_string(&mut text).context("读不到标准输入")?;
            return Ok(Some(text));
        }
        Ok(None)
    }

    async fn add_agent(
        &self,
        line: &Line,
        stdin: &mut dyn Read,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<(String, i32)> {
        let [kind] = line.words.as_slice() else {
            return Err(usage(format!("janus agent add 后面写一种 Agent：{}", kind_ids("、"))));
        };
        if !line.has("--auth") {
            return Err(usage("要写 --auth：这种 Agent 怎样登录，janus status 的 kinds 列出每种的方式"));
        }
        let mut input = AgentInput {
            kind: kind.clone(),
            new_id: line.one("--id").unwrap_or_default().to_string(),
            ..AgentInput::default()
        };
        if let Some(text) = Self::fill_agent(&mut input, line, stdin, env)? {
            input.env_text = merge_env("", &text);
        }
        self.save_agent(&input, line).await
    }

    async fn set_agent(
        &self,
        line: &Line,
        stdin: &mut dyn Read,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<(String, i32)> {
        let [id] = line.words.as_slice() else { return Err(usage("janus agent set 后面写 Agent 的 id")) };
        // The whole agent, as the editor sends it back: what is not given stays, a credential
        // left out is kept.
        let setup = self.get("/api/setup").await?;
        let found = setup["agents"].as_array().into_iter().flatten().find(|c| c["id"] == id.as_str());
        let current = found.with_context(|| format!("没有 Agent「{id}」，janus status 列出已有的"))?;
        let mut input: AgentInput = serde_json::from_value(current.clone()).context("Janus 给的 Agent 读不出来")?;
        let before = env_is_the_way_in(&input);
        let text = Self::fill_agent(&mut input, line, stdin, env)?;
        // Variables that are how the agent signs in are of that way only, as in the app's editor.
        if env_is_the_way_in(&input) != before {
            input.env_text.clear();
        }
        if let Some(text) = text {
            input.env_text = merge_env(&input.env_text, &text);
        }
        self.save_agent(&input, line).await
    }

    /// Bind a digital employee, given by its id or its name: the service finds it, changes what is
    /// given and keeps the rest, in one step (`POST /api/employees/{id}/bind`).
    async fn bind_employee(&self, line: &Line) -> Result<(String, i32)> {
        let [named] = line.words.as_slice() else {
            return Err(usage("janus employee bind 后面写数字员工的 id 或名字"));
        };
        if line.has("--lead") && line.has("--no-lead") {
            return Err(usage("--lead 和 --no-lead 只能用一个"));
        }
        let mut controls = serde_json::Map::new();
        for pair in line.options.get("--control").into_iter().flatten() {
            let Some((k, v)) = pair.split_once('=') else {
                return Err(usage(format!("--control 要写成 ID=值：{pair}")));
            };
            controls.insert(k.trim().to_string(), json!(v.trim()));
        }
        let lead = if line.has("--lead") { Some(true) } else { line.has("--no-lead").then_some(false) };
        let body = json!({
            "agent": line.one("--agent"), "model": line.one("--model"), "effort": line.one("--effort"),
            "permission": line.one("--permission"), "controls": controls, "lead": lead,
        });
        // A name may hold anything a path may not.
        let mut path = reqwest::Url::parse(&self.base).context("Janus 的地址不对")?;
        path.path_segments_mut().map_err(|()| anyhow::anyhow!("Janus 的地址不对"))?.extend([
            "api",
            "employees",
            named,
            "bind",
        ]);
        let bound = self.send("POST", path.path(), &body).await?;
        let status = self.status().await?;
        let shown = status["employees"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|employee| employee["id"] == bound["id"])
            .cloned();
        Ok((pretty(&shown.unwrap_or(Value::Null)), 0))
    }

    /// The steward's model. Not `autoDispatch`, which the same request takes: what it risks is
    /// said only where the app asks the person to confirm it.
    async fn set_steward(
        &self,
        line: &Line,
        stdin: &mut dyn Read,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<(String, i32)> {
        one_stdin(line)?;
        let mut body = json!({});
        for (option, field) in [("--api", "api"), ("--base-url", "baseUrl"), ("--model", "model")] {
            if let Some(v) = line.one(option) {
                body[field] = json!(v);
            }
        }
        if let Some(key) = secret(line, "--api-key-env", "--api-key-stdin", stdin, env)? {
            body["key"] = json!(key);
        }
        if body.as_object().is_none_or(|o| o.is_empty()) {
            return Err(usage("janus steward set 至少要改一项"));
        }
        self.send("PUT", "/api/steward/settings", &body).await?;
        let status = self.status().await?;
        Ok((pretty(&json!({ "steward": status["steward"], "left": status["left"] })), 0))
    }
}

/// Where an agent stands, as `janus status` shows it (`phase`).
fn phase(agent: &Value) -> Option<AgentPhase> {
    serde::Deserialize::deserialize(&agent["phase"]).ok()
}

/// Whether one message of the global stream is about agent `id`, or a `lagged` asking to read
/// everything again.
fn names_agent(message: &str, id: &str) -> bool {
    let (mut event, mut data) = (None, String::new());
    for line in message.lines() {
        if let Some(name) = line.strip_prefix("event:") {
            event = StreamEvent::parse(name.trim());
        } else if let Some(d) = line.strip_prefix("data:") {
            data.push_str(d.strip_prefix(' ').unwrap_or(d));
        }
    }
    match event {
        Some(StreamEvent::Lagged) => true,
        Some(StreamEvent::Agents) => serde_json::from_str::<AgentNotice>(&data).is_ok_and(|n| n.agent == id),
        _ => false,
    }
}
