//! Signing an agent in to its maker's account (`Profile::account_login`): the runtime's own program
//! does it in the person's browser, into the agent's own config directory. Janus starts it, stops it
//! and records how it ended; what it prints is read for the maker's sign-in page and kept nowhere.

use crate::Sessions;
use anyhow::{Context, Result, bail};
use janus_agents::kinds::{Account, AccountLogin};
use janus_agents::login::{Begun, LOGIN_WAIT, SignIn, sign_in_page};
use janus_agents::runtimes::VersionPin;
use janus_agents::{Agent, AgentCheck, LoginState};
use janus_base::process::StartAsync;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};

/// How much of what the program prints is looked through for its page before older text is dropped.
const LOOKED_THROUGH: usize = 64 * 1024;

/// Runs the program given after it, in its own place, and ends its process group once the other end
/// of its input closes: Janus holds that end, so a sign-in goes with Janus however that ends, when
/// nothing of Janus is left to stop it.
const ENDS_WITH_JANUS: &str =
    r#"exec 3<&0; (while read -r _; do :; done; kill -TERM 0) <&3 >/dev/null 2>&1 & exec "$@" 3<&-"#;

impl Sessions {
    /// Start the account login of agent `id` in the background, so it finishes even if the app that
    /// asked goes away. Asking again while it is under way changes nothing. One to an account this
    /// whole Mac shares (`Account::Shared`) starts only when the person `confirmed` that every agent
    /// on it changes, and one at a time. Nothing is signed out first: one that fails or is cancelled
    /// leaves the account there was.
    // @project-doc docs/domains/20261031-agents_and_employees.md#account_login
    pub fn start_login(self: &Arc<Self>, id: &str, confirmed: bool) -> Result<()> {
        self.login_within(id, confirmed, LOGIN_WAIT)
    }

    fn login_within(self: &Arc<Self>, id: &str, confirmed: bool, wait: Duration) -> Result<()> {
        let _one_at_a_time = self.agents.one_at_a_time();
        let mut c = self.agents.agent(id)?;
        let Some(login) = c.account_login() else { bail!("这个 Agent 的认证方式不需要登录") };
        let shared = matches!(login.account, Account::Shared { .. });
        if shared && !confirmed {
            bail!(
                "登录会改变这台 Mac 上 {0} 当前的账号，所有 {0} Agent 一起变（用 API Key 的除外），要用户先确认",
                c.kind.profile().name()
            );
        }
        let sign_in = match self.agents.logins.begin(id, c.kind, shared) {
            Begun::Now(sign_in) => sign_in,
            Begun::Already => return Ok(()),
            Begun::Other(other) => {
                let other = self.agents.agent(&other).map_or(other, |a| a.name);
                bail!("「{other}」正在登录同一个账号，等它完成或取消后再登录");
            }
        };
        c.login_started(sign_in.started);
        if let Err(err) = self.agents.put_agent(&c) {
            self.agents.logins.end(id, sign_in.started);
            return Err(err);
        }
        let sessions = self.clone();
        tokio::spawn(async move {
            let (state, error) = match sessions.run_login(&c.id, &sign_in, wait).await {
                Ok(state) => (state, None),
                Err(err) => (LoginState::Failed, Some(sessions.agents.redact(&c.id, &format!("{err:#}")))),
            };
            let recorded = sessions.login_ended(&c, sign_in.started, state, error);
            janus_base::config::logged(recorded, "recording an agent's login");
        });
        Ok(())
    }

    /// Run the program of agent `id`'s login until it ends, it is stopped (`Cancelled`) or `wait` is over,
    /// and return once it is gone: what it leaves behind is all there then. One that was through before it
    /// was stopped is `Done`. An error is Janus's own words: nothing the program said is in it.
    async fn run_login(self: &Arc<Self>, id: &str, sign_in: &SignIn, wait: Duration) -> Result<LoginState> {
        let login = self.agents.agent(id)?.account_login().context("认证方式改了")?;
        let mut program = tokio::select! {
            _ = sign_in.stopped() => return Ok(LoginState::Cancelled),
            program = self.start_program(id, login) => program?,
        };
        let _stdin = program.child.stdin.take();
        let (out, err) = (program.child.stdout.take(), program.child.stderr.take());
        let reading = async {
            tokio::join!(
                self.read_login(id, sign_in, login.pages, out),
                self.read_login(id, sign_in, login.pages, err)
            );
            // What it started may have closed its output early; only its own end counts.
            std::future::pending::<LoginState>().await
        };
        let cut_short = tokio::select! {
            // First: a program that is through is, whoever wants it stopped by now.
            biased;
            status = program.child.wait() => return ended(status.context("登录程序中断了")?),
            state = reading => state,
            _ = sign_in.stopped() => LoginState::Cancelled,
            _ = tokio::time::sleep(wait) => LoginState::Timeout,
        };
        program.end().await;
        Ok(cut_short)
    }

    /// Start agent `id`'s sign-in program, with the environment its sessions have: its own config
    /// directory above all, where the account goes.
    async fn start_program(self: &Arc<Self>, id: &str, login: &AccountLogin) -> Result<Program> {
        let c = self.agents.agent(id)?;
        // A new agent's runtime may not be installed: its check, which installs it, comes after.
        let sessions = self.clone();
        tokio::task::spawn_blocking(move || sessions.agents.ensure_runtime(c.kind))
            .await?
            .context("运行组件安装失败")?;
        let spec = self.spec_for(id)?;
        let (entry, pin) = self.agents.runtime_entry(c.kind)?;
        let (program, args) = c.kind.profile().runtime.command(&entry, &self.k.cfg.node, login.args);
        let mut cmd = Command::new("/bin/sh");
        cmd.env_clear();
        #[cfg(unix)]
        {
            cmd.process_group(0);
        }
        let child = cmd
            .envs(spec.env.iter().cloned())
            .args(["-c", ENDS_WITH_JANUS, "sh"])
            .arg(&program)
            .args(args)
            // Open and silent: one that also takes a code typed in would read its end as an answer,
            // and the end of it is the end of Janus.
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .start()
            .context("登录程序没能启动")?;
        Ok(Program { child, _pins: spec.pins.into_iter().chain([pin]).collect() })
    }

    /// Read what the program prints to its end, so it never waits for a reader, taking only the page
    /// to sign in on.
    async fn read_login(&self, id: &str, sign_in: &SignIn, pages: &[&str], printed: Option<impl AsyncRead + Unpin>) {
        let Some(mut printed) = printed else { return };
        let mut buf = [0u8; 4096];
        let mut seen = Some(Vec::new());
        while let Ok(n @ 1..) = printed.read(&mut buf).await {
            let Some(text) = &mut seen else { continue };
            text.extend_from_slice(&buf[..n]);
            if let Some(link) = sign_in_page(&String::from_utf8_lossy(text), pages) {
                self.agents.logins.found(id, sign_in.started, link);
                let _ = self.k.changes.send(janus_kernel::Change::Agents(id.to_string()));
                seen = None;
            } else if text.len() > LOOKED_THROUGH {
                text.clear();
            }
        }
    }

    /// Stop agent `id`'s login. None under way is no error: it may have ended just now.
    pub fn cancel_login(&self, id: &str) -> Result<()> {
        let _one_at_a_time = self.agents.one_at_a_time();
        self.agents.logins.stop(id);
        let mut c = self.agents.agent(id)?;
        if c.login_state() == Some(LoginState::Running) {
            c.login_over(LoginState::Cancelled, None);
            self.agents.put_agent(&c)?;
        }
        Ok(())
    }

    /// Record how the login of `agent` that started at `started` ended, its program gone. One stopped
    /// meanwhile is on record already (`cancel_login`) or is no longer of use to its agent, except that
    /// one that was through by then did sign in. Ending with the account's credentials in its home, the
    /// server checks the agent itself: the person was told it would be, whichever client started the
    /// login and whether or not one is still listening. So is every other agent on an account this Mac
    /// shares, which is another's from now on.
    fn login_ended(
        self: &Arc<Self>,
        agent: &Agent,
        started: i64,
        state: LoginState,
        error: Option<String>,
    ) -> Result<()> {
        let id = agent.id.as_str();
        let done = state == LoginState::Done;
        let mut to_check = vec![];
        {
            let _one_at_a_time = self.agents.one_at_a_time();
            let own = self.agents.logins.end(id, started);
            if done && matches!(agent.account_login().map(|l| &l.account), Some(Account::Shared { .. })) {
                to_check = self.agents.signed_mac_in(id, agent.kind)?;
            }
            if self.agents.still_signs_in(agent)? && (own || done && !self.agents.logins.running(id)) {
                let mut c: Agent = self.agents.agent(id)?;
                c.login_over(state, error);
                c.set_check(AgentCheck::Unchecked);
                if done {
                    self.agents.forget_quota(id)?;
                }
                self.agents.put_agent(&c)?;
                if self.agents.logged_in(&c) == Some(true) {
                    to_check.push(c.id);
                }
            }
        }
        for id in to_check {
            self.start_check(&id)?;
        }
        Ok(())
    }
}

/// A login's program, which leads a process group of its own: one that starts another to do the
/// work would leave it running if only it were ended.
struct Program {
    child: Child,
    /// Keeps the files it runs from while it runs, as a session's (`AgentSpec::pins`).
    _pins: Vec<Arc<VersionPin>>,
}

impl Program {
    /// End it, and wait until it is gone: TERM at first, KILL for one that ignores that (`stop_group`).
    async fn end(&mut self) {
        if let Some(pid) = self.child.id() {
            janus_base::process::stop_group(pid);
            let _ = self.child.wait().await;
        }
    }
}

/// How a program that ended by itself did.
fn ended(status: std::process::ExitStatus) -> Result<LoginState> {
    match status.code() {
        Some(0) => Ok(LoginState::Done),
        Some(code) => bail!("登录程序以退出码 {code} 结束"),
        None => bail!("登录程序被中止了"),
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        // None once it was waited for: it is over.
        if let Some(pid) = self.child.id() {
            janus_base::process::stop_group(pid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_agents::AgentPhase;
    use janus_agents::kinds::AgentKind;
    use janus_store::ConfigKind;
    use serde_json::{Value, json};
    use std::path::{Path, PathBuf};

    /// An agent that signs in with the stand-in program, and the folder that says what it does
    /// (`testdata/fake_login.py`).
    fn agent(sessions: &Arc<Sessions>, id: &str, kind: &str, auth: &str) -> PathBuf {
        let fake = sessions.k.cfg.layout.home().join(format!("fake-{id}"));
        std::fs::create_dir_all(&fake).unwrap();
        // The check that follows a login has the agent answer.
        std::fs::write(fake.join("script.json"), "{}").unwrap();
        let extra = json!({ "auth": auth, "status": "unchecked", "env": { "FAKE_DIR": fake.to_string_lossy() } });
        let c = janus_agents::testkit::test_agent(id, kind, extra);
        sessions.k.db.put_config(ConfigKind::Agent, id, &c, 1).unwrap();
        fake
    }

    fn does(fake: &Path, what: &str) {
        std::fs::write(fake.join("login"), what).unwrap();
    }

    /// How often the program was started.
    fn starts(fake: &Path) -> usize {
        std::fs::read_to_string(fake.join("calls.log")).unwrap_or_default().matches("login ").count()
    }

    async fn until(what: &str, mut so: impl FnMut() -> bool) {
        for _ in 0..600 {
            if so() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("never: {what}");
    }

    fn view(sessions: &Sessions, id: &str) -> Value {
        json!(sessions.agents.agents().unwrap().into_iter().find(|c| c.agent.id == id).unwrap())
    }

    fn state(sessions: &Sessions, id: &str) -> Option<LoginState> {
        sessions.agents.agent(id).unwrap().login_state()
    }

    async fn over(sessions: &Sessions, id: &str) -> Value {
        until("the login is over", || state(sessions, id) != Some(LoginState::Running)).await;
        view(sessions, id)["login"].clone()
    }

    /// The process the program kept beside itself, once it runs.
    async fn child(fake: &Path) -> rustix::process::Pid {
        let file = fake.join("login-child");
        until("the program runs", || std::fs::read_to_string(&file).is_ok_and(|t| !t.is_empty())).await;
        let pid = std::fs::read_to_string(&file).unwrap().parse().unwrap();
        std::fs::remove_file(&file).unwrap();
        rustix::process::Pid::from_raw(pid).unwrap()
    }

    /// Every file under `dir` that holds one of the things a sign-in prints and Janus must not keep;
    /// the credentials file the program itself writes is its own.
    fn leaks(dir: &Path) -> Vec<PathBuf> {
        let mut found = vec![];
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() && !path.is_symlink() {
                found.extend(leaks(&path));
            } else if path.is_file() && !path.ends_with("config/auth.json") {
                let bytes = std::fs::read(&path).unwrap_or_default();
                let text = String::from_utf8_lossy(&bytes);
                if leaked(&text) {
                    found.push(path);
                }
            }
        }
        found
    }

    fn leaked(text: &str) -> bool {
        ["ABCD-EFGH", "someone@example.com", "sk-login-secret", "elsewhere.example.com"]
            .iter()
            .any(|s| text.contains(s))
    }

    /// A login goes on while the person is in the browser, gives only the maker's page, is not started
    /// twice, and ends with a check of the agent; nothing else it printed is kept anywhere.
    #[tokio::test]
    async fn a_login_gives_the_makers_page_and_ends_with_a_check() {
        let dir = janus_base::testkit::scratch::dir("login-ok");
        let sessions = crate::testkit::sessions(&dir);
        let fake = agent(&sessions, "a", "codex", "chatgpt");
        does(&fake, "hold");
        sessions.start_login("a", false).unwrap();
        assert_eq!(sessions.agents.agents().unwrap()[0].phase, AgentPhase::LoggingIn);
        until("the page is there", || view(&sessions, "a")["loginLink"].is_string()).await;
        assert_eq!(view(&sessions, "a")["loginLink"], "https://auth.openai.com/oauth/authorize?state=s");
        sessions.start_login("a", false).unwrap();
        sessions.start_login("a", false).unwrap();
        // The program keeps the version it runs from: not replaced under it.
        let reinstalled = || {
            sessions.agents.start_runtime_reinstall(AgentKind::Codex).unwrap();
            let codex = || sessions.agents.runtimes().into_iter().find(|r| r.id == AgentKind::Codex).unwrap().job;
            while codex().is_some_and(|j| j.ended.is_none()) {
                std::thread::sleep(Duration::from_millis(5));
            }
            codex().unwrap().detail
        };
        assert!(reinstalled().contains("还有会话在用"));
        does(&fake, "ok");
        assert_eq!(over(&sessions, "a").await["state"], "done");
        assert_eq!(starts(&fake), 1, "asked for three times, started once");
        until("the check is over", || {
            !matches!(
                sessions.agents.agent("a").unwrap().check_state(),
                AgentCheck::Unchecked | AgentCheck::Checking { .. }
            )
        })
        .await;
        let v = view(&sessions, "a");
        assert_eq!((v["phase"].as_str(), v["loggedIn"].as_bool()), (Some("ok"), Some(true)), "{v}");
        assert!(v.get("loginLink").is_none() && !leaked(&v.to_string()), "{v}");
        assert_eq!(leaks(&dir), Vec::<PathBuf>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One the person stops, one that fails and one nobody finishes each say so, leave no process
    /// behind and can be started again.
    #[tokio::test]
    async fn a_login_that_comes_to_nothing_says_so_and_can_be_tried_again() {
        let dir = janus_base::testkit::scratch::dir("login-not");
        let sessions = crate::testkit::sessions(&dir);
        let fake = agent(&sessions, "a", "codex", "chatgpt");
        let gone = |pid| rustix::process::test_kill_process(pid).is_err();

        does(&fake, "hold");
        sessions.start_login("a", false).unwrap();
        let kept = child(&fake).await;
        sessions.cancel_login("a").unwrap();
        assert_eq!(state(&sessions, "a"), Some(LoginState::Cancelled), "at once");
        until("what it had started is gone", || gone(kept)).await;
        sessions.cancel_login("a").unwrap();
        assert_eq!(state(&sessions, "a"), Some(LoginState::Cancelled), "nothing to stop is no error");

        sessions.login_within("a", false, Duration::from_secs(3)).unwrap();
        let kept = child(&fake).await;
        assert_eq!(over(&sessions, "a").await["state"], "timeout");
        until("what it had started is gone", || gone(kept)).await;

        does(&fake, "fail");
        sessions.start_login("a", false).unwrap();
        let ended = over(&sessions, "a").await;
        assert_eq!(
            (ended["state"].as_str(), ended["error"].as_str()),
            (Some("failed"), Some("登录程序以退出码 1 结束"))
        );
        let c = sessions.agents.agent("a").unwrap();
        assert_eq!(c.check_state(), AgentCheck::Unchecked, "no credentials, no check");
        assert_eq!(view(&sessions, "a")["phase"], "logged_out");

        does(&fake, "ok");
        sessions.start_login("a", false).unwrap();
        assert_eq!(over(&sessions, "a").await["state"], "done");
        assert_eq!(leaks(&dir), Vec::<PathBuf>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A program that was through before it was stopped did sign in, and is recorded so though the person
    /// had cancelled it by then.
    #[tokio::test]
    async fn a_login_through_before_it_is_stopped_is_done() {
        let dir = janus_base::testkit::scratch::dir("login-through");
        let sessions = crate::testkit::sessions(&dir);
        let fake = agent(&sessions, "a", "codex", "chatgpt");
        does(&fake, "hold");
        let Begun::Now(sign_in) = sessions.agents.logins.begin("a", janus_agents::kinds::AgentKind::Codex, false)
        else {
            panic!("nothing else signs in")
        };
        let c = {
            let mut c = sessions.agents.agent("a").unwrap();
            c.login_started(sign_in.started);
            sessions.agents.put_agent(&c).unwrap();
            c
        };
        let mut run = std::pin::pin!(sessions.run_login("a", &sign_in, LOGIN_WAIT));
        let kept = tokio::select! {
            _ = &mut run => panic!("it waits"),
            kept = child(&fake) => kept,
        };
        does(&fake, "ok");
        // Gone with the program, which nobody looks at meanwhile.
        until("the program is through", || rustix::process::test_kill_process(kept).is_err()).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        sessions.cancel_login("a").unwrap();
        assert_eq!(state(&sessions, "a"), Some(LoginState::Cancelled));
        let ended = run.await.unwrap();
        assert_eq!(ended, LoginState::Done);
        sessions.login_ended(&c, sign_in.started, ended, None).unwrap();
        assert_eq!(state(&sessions, "a"), Some(LoginState::Done));
        assert_eq!(view(&sessions, "a")["loggedIn"], true);
        until("the check is over", || view(&sessions, "a")["phase"] == "ok").await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two agents of one kind sign in to accounts of their own: each in its own folder, one stopped
    /// without the other.
    #[tokio::test]
    async fn two_agents_of_a_kind_sign_in_apart() {
        let dir = janus_base::testkit::scratch::dir("login-two");
        let sessions = crate::testkit::sessions(&dir);
        let (a, b) = (agent(&sessions, "a", "codex", "chatgpt"), agent(&sessions, "b", "codex", "chatgpt"));
        does(&a, "hold");
        does(&b, "hold");
        sessions.start_login("a", false).unwrap();
        sessions.start_login("b", false).unwrap();
        child(&b).await;
        sessions.cancel_login("a").unwrap();
        assert_eq!(state(&sessions, "b"), Some(LoginState::Running));
        does(&b, "ok");
        assert_eq!(over(&sessions, "b").await["state"], "done");
        assert_eq!(
            (view(&sessions, "a")["loggedIn"].clone(), view(&sessions, "b")["loggedIn"].clone()),
            (json!(false), json!(true))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Claude and Grok sign in as Codex does, each with the arguments of its maker's own program, into
    /// the agent's own folder: another agent of the kind is not signed in by it. The page Claude's
    /// prints would end with a code to type in, so it is not given.
    #[tokio::test]
    async fn claude_and_grok_sign_in_to_accounts_of_their_own() {
        let dir = janus_base::testkit::scratch::dir("login-account");
        let sessions = crate::testkit::sessions(&dir);
        for (kind, args, page) in [
            ("claude", "login --cli auth login --claudeai", None),
            ("grok", "login login --oauth", Some("https://auth.x.ai/oauth2/authorize?state=s")),
        ] {
            let (a, b) = (format!("{kind}-a"), format!("{kind}-b"));
            let (fake, other) = (agent(&sessions, &a, kind, "account"), agent(&sessions, &b, kind, "account"));
            assert_eq!(view(&sessions, &a)["phase"], "logged_out", "{kind}");
            does(&fake, "hold");
            does(&other, "fail");
            sessions.start_login(&a, false).unwrap();
            sessions.start_login(&b, false).unwrap();
            if let Some(page) = page {
                until("the page is there", || view(&sessions, &a)["loginLink"] == page).await;
            }
            assert_eq!(over(&sessions, &b).await["state"], "failed", "{kind}");
            assert_eq!(view(&sessions, &a)["loginLink"].as_str(), page, "{kind}");
            does(&fake, "ok");
            assert_eq!(over(&sessions, &a).await["state"], "done", "{kind}");
            let signed_in = |id: &str| view(&sessions, id)["loggedIn"].clone();
            assert_eq!((signed_in(&a), signed_in(&b)), (json!(true), json!(false)), "{kind}");
            let calls = std::fs::read_to_string(fake.join("calls.log")).unwrap();
            assert!(calls.lines().any(|l| l == args), "{kind}: {calls}");
            until("the check is over", || view(&sessions, &a)["phase"] == "ok").await;
        }
        assert_eq!(leaks(&dir), Vec::<PathBuf>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Antigravity's account is this Mac's: nothing starts before the person confirmed, one agent
    /// signs in at a time, and once it has, every agent on the account is signed in and checked
    /// again. The person's own home folder is not written to, and an agent with a key stays as it is.
    #[tokio::test]
    async fn an_account_the_mac_shares_changes_for_all_once_confirmed() {
        let dir = janus_base::testkit::scratch::dir("login-shared");
        let sessions = crate::testkit::sessions(&dir);
        let fake = agent(&sessions, "a", "antigravity", "account");
        agent(&sessions, "b", "antigravity", "account");
        agent(&sessions, "local", "antigravity", "import");
        agent(&sessions, "key", "antigravity", "apikey");
        let marker = |id: &str| {
            sessions.spec_for(id).unwrap();
            sessions.k.cfg.layout.agent_home(id).join(".gemini/antigravity-unified-session").is_file()
        };
        assert!(!marker("b"));

        let refused = sessions.start_login("a", false).unwrap_err().to_string();
        assert!(refused.contains("所有 Antigravity Agent 一起变"), "{refused}");
        assert_eq!((starts(&fake), state(&sessions, "a")), (0, None), "not confirmed, not started");

        does(&fake, "hold");
        sessions.start_login("a", true).unwrap();
        until("the page is there", || view(&sessions, "a")["loginLink"].is_string()).await;
        assert_eq!(view(&sessions, "a")["loginLink"], "https://accounts.google.com/o/oauth2/v2/auth?state=s");
        let busy = sessions.start_login("b", true).unwrap_err().to_string();
        assert!(busy.contains("「a」正在登录"), "{busy}");
        sessions.cancel_login("a").unwrap();
        assert_eq!(view(&sessions, "b")["loggedIn"], false, "cancelled, nothing changed");
        until("another may", || sessions.start_login("b", false).unwrap_err().to_string().contains("要用户先确认"))
            .await;

        // Of the account of before: how b's own last try ended.
        let mut b = sessions.agents.agent("b").unwrap();
        b.login_over(LoginState::Failed, Some("x".into()));
        sessions.agents.put_agent(&b).unwrap();
        does(&fake, "ok");
        sessions.start_login("a", true).unwrap();
        assert_eq!(over(&sessions, "a").await["state"], "done");
        assert_eq!(state(&sessions, "b"), None, "it is signed in now, whatever came of its own try");
        for id in ["a", "b", "local"] {
            until("it is checked", || sessions.agents.agent(id).unwrap().check_started_at().is_some()).await;
            assert!(marker(id), "{id}");
        }
        assert_eq!(view(&sessions, "b")["loggedIn"], true);
        assert_eq!(sessions.agents.agent("key").unwrap().check_started_at(), None);
        assert!(!sessions.k.cfg.host_home.join(".gemini").exists(), "the person's own folder is left alone");
        assert_eq!(leaks(&dir), Vec::<PathBuf>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Saving the agent while it signs in keeps the login; saved to sign in another way, or deleted, it
    /// is stopped and records nothing.
    #[tokio::test]
    async fn a_login_follows_what_becomes_of_its_agent() {
        let dir = janus_base::testkit::scratch::dir("login-saved");
        let sessions = crate::testkit::sessions(&dir);
        let fake = agent(&sessions, "a", "codex", "chatgpt");
        does(&fake, "hold");
        sessions.start_login("a", false).unwrap();
        let kept = child(&fake).await;
        let save = |auth: &str| {
            let env = format!("FAKE_DIR={}", fake.display());
            let body = json!({ "id": "a", "kind": "codex", "auth": auth, "apiKey": "k", "baseUrl": "https://gw.example/v1", "envText": env });
            sessions.agents.save_agent(&janus_base::testkit::input(body)).unwrap()
        };
        assert_eq!(save("chatgpt").login_state(), Some(LoginState::Running));
        assert_eq!(save("apikey").login_state(), None);
        until("it is stopped", || rustix::process::test_kill_process(kept).is_err()).await;
        assert_eq!(state(&sessions, "a"), None);

        save("chatgpt");
        sessions.start_login("a", false).unwrap();
        let kept = child(&fake).await;
        sessions.agents.remove_agent("a").unwrap();
        until("it is stopped", || rustix::process::test_kill_process(kept).is_err()).await;
        assert!(sessions.agents.agents().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An agent that signs in with a key has no login to start.
    #[tokio::test]
    async fn an_agent_with_a_key_does_not_log_in() {
        let dir = janus_base::testkit::scratch::dir("login-key");
        let sessions = crate::testkit::sessions(&dir);
        let fake = agent(&sessions, "a", "codex", "apikey");
        assert!(sessions.start_login("a", false).unwrap_err().to_string().contains("不需要登录"));
        assert_eq!((starts(&fake), state(&sessions, "a")), (0, None));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
