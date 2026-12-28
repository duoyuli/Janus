//! The fresh user environment each agent, and each MCP server the router runs, gets: its own
//! HOME, folders for settings and temp dir, the person's home folder but what is hidden, and from the host
//! only a few variables.

use crate::Agents;
use crate::kinds::AgentKind;
use anyhow::Result;
use janus_base::paths::Written;
use janus_base::sys::{PROGRAM_ENV, PROGRAM_SETTINGS, home_env, same_var, settings_env};
use std::path::Path;

impl Agents {
    /// A fresh user environment for one agent: its own HOME, folders for settings and temp dir
    /// (`Layout::agent_sandbox`) as `kind` gets it, so any lookup of `~/...` lands in the sandbox instead of the host.
    pub fn sandbox_env(&self, id: &str, kind: AgentKind) -> Result<Vec<(String, String)>> {
        let mut sandbox = self.k.cfg.layout.agent_sandbox(id);
        // The person's home folder, but what is hidden (sign-ins, tool settings).
        self.link_host(&mut sandbox, Some(kind))?;
        let mut env = sandbox_vars(&sandbox)?;
        env.push(("JANUS_AGENT_ID".into(), id.to_string()));
        Ok(env)
    }
}

/// A fresh user environment in `sandbox`: HOME and the folders for settings under it (`settings_env`), its temp
/// dir, and from the host only the few variables in `HOST_ENV`. Each agent gets one; so does each
/// MCP server the router runs.
// @project-doc docs/operations/20261031-security.md#agent_isolation
pub fn sandbox_vars(sandbox: &janus_base::layout::Sandbox) -> Result<Vec<(String, String)>> {
    let root = sandbox.home.clone();
    let settings = settings_env(&root);
    for dir in [&root, &sandbox.tmp].into_iter().chain(settings.iter().map(|(_, dir)| dir)) {
        std::fs::create_dir_all(dir)?;
    }
    let mut env: Vec<(String, String)> =
        HOST_ENV.iter().chain(PROGRAM_ENV).filter_map(|k| std::env::var(k).ok().map(|v| (k.to_string(), v))).collect();
    env.extend(PROGRAM_SETTINGS.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    env.extend(janus_base::sys::shell_env());
    let paths = home_env(&root, &sandbox.tmp).into_iter().chain(settings);
    env.extend(paths.map(|(k, p)| (k.to_string(), p.written())));
    env.extend(sandbox.named.iter().cloned());
    Ok(env)
}

/// The only variables an agent inherits from the host: enough to find executables, render text and
/// reach the person's ssh-agent, with what a program needs on this system (`PROGRAM_ENV`). Everything else (HOME, XDG_*, credentials, proxies, Git and agent
/// settings) is set by Janus or absent; the person's sign-ins reach it through its HOME (`host_env`).
pub(crate) const HOST_ENV: &[&str] =
    &["PATH", "LANG", "LC_ALL", "LC_CTYPE", "LC_MESSAGES", "TERM", "USER", "LOGNAME", "SHELL", "TZ", "SSH_AUTH_SOCK"];

/// Variables that only Janus may set; an agent's own environment settings cannot override them:
/// the sandbox's folders, and every agent's config folder (`Profile::config_dir`), so none can
/// be pointed back at the person's own; and Claude Code's variable that puts its sign-in in another
/// keychain item than its config folder's.
pub fn is_sandbox_var(k: &str) -> bool {
    let xdg = ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"];
    let here = Path::new("");
    let own = home_env(here, here).into_iter().chain(settings_env(here)).map(|(name, _)| name);
    let config = AgentKind::ALL.iter().filter_map(|r| r.profile().config_dir_var());
    own.chain(xdg).chain(config).chain(["PATH", "CLAUDE_SECURESTORAGE_CONFIG_DIR"]).any(|name| same_var(name, k))
        || k.get(..6).is_some_and(|start| same_var(start, "JANUS_"))
}

#[cfg(test)]
mod tests {
    /// `~` is the sandbox's to every shell an agent may run its commands in.
    #[test]
    fn a_shell_finds_the_sandbox_at_home() {
        use janus_base::process::Start;
        use janus_base::sys::{Os, RealPath};
        let dir = janus_base::testkit::scratch::dir("a_shell_finds_the_sandbox_at_home");
        let sandbox = janus_base::layout::Sandbox::new(dir.join("home 用户"), dir.join("tmp"));
        let env = super::sandbox_vars(&sandbox).unwrap();
        let shells: &[(&str, &[&str])] = match Os::HERE {
            Os::Macos => &[("sh", &["-c", "cd ~ && : > here"]), ("zsh", &["-c", "cd ~ && : > here"])],
            Os::Windows => &[
                ("powershell", &["-NoProfile", "-Command", "cd ~; New-Item here"]),
                ("cmd", &["/d", "/c", "%HOMEDRIVE% & cd %HOMEPATH% & type nul > here"]),
            ],
        };
        for (shell, args) in shells {
            let mut cmd = std::process::Command::new(shell);
            let out = cmd.args(*args).current_dir(&dir).env_clear().envs(env.iter().cloned()).start_output().unwrap();
            let here = sandbox.home.join("here");
            assert!(here.is_file(), "{shell}: {}", String::from_utf8_lossy(&out.stderr));
            assert!(here.real_path().unwrap().starts_with(dir.real_path().unwrap()));
            std::fs::remove_file(here).unwrap();
        }
    }

    /// What an agent's own environment may not say: where its folders are, and, for Claude Code, in
    /// whose keychain item its sign-in goes.
    #[test]
    fn an_agent_cannot_be_pointed_at_the_persons_sign_in() {
        for var in ["HOME", "CLAUDE_CONFIG_DIR", "CLAUDE_SECURESTORAGE_CONFIG_DIR", "GROK_HOME", "CODEX_HOME"] {
            assert!(super::is_sandbox_var(var), "{var}");
        }
        assert!(!super::is_sandbox_var("CLAUDE_CODE_EFFORT_LEVEL"));
    }
}
