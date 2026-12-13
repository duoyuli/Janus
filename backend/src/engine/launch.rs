//! How a session of an agent is started: its ACP process, with the agent's sandbox, its
//! runtime and the variables and credentials configured on it (`App::spec_for`).

use crate::agents::catalog::override_env;
use crate::agents::environment::{private_env_value, read_secrets};
use crate::agents::kinds::ConfigDir;
use crate::agents::sandbox::is_sandbox_var;
use crate::app::App;
use crate::engine::acp::client::AgentSpec;
use anyhow::Context;
use anyhow::Result;

impl App {
    /// How to start this agent's ACP process, with its isolated home and credentials.
    // @project-doc docs/operations/20261031-security.md#agent_isolation
    // @project-doc docs/interfaces/20261031-configuration.md#agent_env
    pub fn spec_for(&self, id: &str) -> Result<AgentSpec> {
        let c = self.agent(id)?;
        let s = read_secrets(&self.cfg.layout.agent_secrets(id))?;
        let secret = |k: &str| s[k].as_str().unwrap_or("").to_string();
        let home = self.agent_config(id).to_string_lossy().to_string();
        // Sandbox first, then the runtime's defaults and the variables configured on this agent
        // (an empty value unsets one), then its isolation and credentials, so nothing the user
        // typed can point the agent back at the host's own directories.
        // @project-doc docs/domains/20261031-agents_and_employees.md#agent_env
        let kind = c.kind;
        let mut env = self.sandbox_env(id)?;
        env.extend(kind.profile().default_env.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        for (k, v) in c.env.iter().filter(|(k, _)| !is_sandbox_var(k)) {
            let value = v
                .as_deref()
                .or_else(|| private_env_value(&s, k))
                .with_context(|| format!("请在环境变量中重新填写 {k}"))?;
            override_env(&mut env, k, value);
        }
        for (k, v) in s["importedEnv"].as_object().into_iter().flatten().filter(|(k, _)| !is_sandbox_var(k)) {
            override_env(&mut env, k, v.as_str().unwrap_or(""));
        }
        kind.driver().prepare_config(
            &c,
            &self.agent_config(id),
            &self.cfg.layout.agent_sandbox(id).home,
            &self.cfg.host_home,
        )?;
        if let Some(var) = kind.profile().config_dir_var() {
            env.push((var.to_string(), home.clone()));
        }
        // The runtime bundles the agent's CLI. A path chosen on the agent overrides it.
        if let (Some(b), Some(var)) = (c.configured_command(&self.cfg.host_home), kind.profile().command_var) {
            env.push((var.to_string(), b));
        }
        env.extend(kind.profile().launch_env(&c, &secret).into_iter().map(|(k, v)| (k.to_string(), v)));
        let (entry, version) = self.runtime_entry(kind.as_str())?;
        env.extend(self.runtime_env(kind.as_str(), &entry));
        let runtime = kind.profile().runtime;
        let (program, mut args) = runtime.command(&entry, &self.cfg.node, runtime.acp_args());
        if let ConfigDir::Flag(flag) = kind.profile().config_dir {
            args.extend([flag.to_string(), home]);
        }
        Ok(AgentSpec { id: id.to_string(), kind, name: c.name.clone(), program, args, env, pin: Some(version) })
    }
}
