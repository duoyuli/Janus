//! The fresh user environment each agent, and each MCP server the router runs, gets: its own
//! HOME, XDG folders and temp dir, the person's home folder but what is hidden, and from the host
//! only a few variables.

use crate::Agents;
use crate::kinds::AgentKind;
use anyhow::Result;
use janus_base::sys::{PROGRAM_ENV, home_env, same_var};
use std::path::Path;

impl Agents {
    /// A fresh user environment for one agent: its own HOME, XDG directories and temp dir
    /// (`Layout::agent_sandbox`) as `kind` gets it, so any lookup of `~/...` lands in the sandbox instead of the host.
    pub fn sandbox_env(&self, id: &str, kind: AgentKind) -> Result<Vec<(String, String)>> {
        let sandbox = self.k.cfg.layout.agent_sandbox(id);
        let mut env = sandbox_vars(&sandbox)?;
        // The person's home folder, but what is hidden (sign-ins, tool settings).
        self.link_host(&sandbox, Some(kind))?;
        env.push(("JANUS_AGENT_ID".into(), id.to_string()));
        Ok(env)
    }
}

/// A fresh user environment in `sandbox`: HOME and the XDG directories under its home, its temp
/// dir, and from the host only the few variables in `HOST_ENV`. Each agent gets one; so does each
/// MCP server the router runs.
// @project-doc docs/operations/20261031-security.md#agent_isolation
pub fn sandbox_vars(sandbox: &janus_base::layout::Sandbox) -> Result<Vec<(String, String)>> {
    let root = sandbox.home.clone();
    let mut paths = home_env(&root, &sandbox.tmp);
    paths.extend([
        ("XDG_CONFIG_HOME", root.join(".config")),
        ("XDG_DATA_HOME", root.join(".local/share")),
        ("XDG_STATE_HOME", root.join(".local/state")),
        ("XDG_CACHE_HOME", root.join(".cache")),
    ]);
    let mut env: Vec<(String, String)> =
        HOST_ENV.iter().chain(PROGRAM_ENV).filter_map(|k| std::env::var(k).ok().map(|v| (k.to_string(), v))).collect();
    for (k, p) in paths {
        std::fs::create_dir_all(&p)?;
        env.push((k.to_string(), p.to_string_lossy().to_string()));
    }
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
    let own = home_env(Path::new(""), Path::new("")).into_iter().map(|(name, _)| name);
    let config = AgentKind::ALL.iter().filter_map(|r| r.profile().config_dir_var());
    own.chain(xdg).chain(config).chain(["PATH", "CLAUDE_SECURESTORAGE_CONFIG_DIR"]).any(|name| same_var(name, k))
        || k.get(..6).is_some_and(|start| same_var(start, "JANUS_"))
}

#[cfg(test)]
mod tests {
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
