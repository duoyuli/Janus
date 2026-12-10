//! Setup objects: agents → employees → teams.
//!
//! An agent is one coding agent: Codex or Claude Code, through its ACP runtime. Each
//! agent owns an isolated home under
//! `data/agents/<id>/config` in Janus home that is handed to the agent as CODEX_HOME / CLAUDE_CONFIG_DIR, so
//! neither the user's own `~/.codex`, `~/.claude` nor their shell credentials leak in.
//! Secrets live in `data/secrets/agents/<id>.json` (0600) and never in SQLite or the API.
//!
//! The child modules each add one part: `catalog` (agent kinds), `agent`
//! (saving agents, their homes and the sandboxed launch), `checks` (agent checks and
//! sign-in), `employees`, `teams`, `session_options` (a session's controls and the no-plan
//! rule) and `local_config` (copying this machine's agent setup). The skills and MCP servers a
//! employee uses are the library's (`crate::library`).

use crate::acp::{AcpConn, AgentSpec, Incoming};
use crate::db::ConfigKind;
use crate::lang::Lang;
use crate::util::{expand_home, new_id, now_ms};
use crate::{app::App, orchestrator::Member};
use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

mod agent;
mod agent_kind;
mod catalog;
mod checks;
mod employee_files;
mod employees;
mod environment;
mod local_config;
pub mod readiness;
mod session_options;
mod teams;

pub(crate) use agent::{
    Agent, AgentCheck, AgentInput, AuthMethod, CheckStep, LoginState, ModelApi, is_sandbox_var, sandbox_vars,
};
pub use agent_kind::{AgentKind, Fit, InstructionChannel};
pub use catalog::kinds;
use catalog::*;
pub(crate) use catalog::{FieldKey, FieldType, kind_of};
pub use checks::CheckState;
pub(crate) use employee_files::EmployeeFile;
pub use employees::Employee;
pub(crate) use employees::{EmployeeSeed, SEEDS};
pub(crate) use environment::write_secrets;
pub use local_config::local_preview;
use local_config::*;
use session_options::*;
pub use session_options::{is_plan_value, member_session, plan_off_value, session_label, session_options};
pub use teams::{MAX_CLONES, SHARED_CONTEXT_LIMIT, Team};

/// Split a launch command like a shell would for the simple cases: whitespace, single and double quotes.
pub(crate) fn split_command(cmd: &str) -> Result<Vec<String>> {
    let (mut out, mut cur, mut quote, mut any) = (vec![], String::new(), None, false);
    for c in cmd.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if quote.is_some() {
        bail!("启动命令里有未闭合的引号");
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

pub fn which(bin: &str) -> Option<String> {
    let out = std::process::Command::new("which").arg(bin).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

crate::wire::wire_enum! {
    /// Where an agent stands for the person, in the order they clear it: signing in, then the
    /// check of its configuration (`AgentCheck`). The agent's card shows it as one pill.
    pub(crate) enum AgentPhase {
        LoggingIn = "logging_in",
        LoggedOut = "logged_out",
        Unchecked = "unchecked",
        Checking = "checking",
        Ok = "ok",
        Error = "error",
    }
}

impl AgentPhase {
    /// The agent card's status pill.
    pub(crate) fn pill(self, l: Lang) -> crate::status::Pill {
        use crate::status::Tone;
        let (zh, en, tone) = match self {
            AgentPhase::LoggingIn => ("等待登录", "Waiting for sign-in", Tone::Amber),
            AgentPhase::LoggedOut => ("未登录", "Signed out", Tone::Amber),
            AgentPhase::Unchecked => ("未检查", "Not checked", Tone::Gray),
            AgentPhase::Checking => ("检查中…", "Checking…", Tone::Blue),
            AgentPhase::Ok => ("可用", "Ready", Tone::Green),
            AgentPhase::Error => ("失败", "Failed", Tone::Red),
        };
        crate::status::Pill { text: l.pick(zh, en).into(), tone }
    }
}

/// The ids of agents, employees and teams: they name folders and files under Janus home, so only
/// lowercase letters, digits and `-`, starting with a letter or digit.
pub fn check_id(id: &str) -> Result<()> {
    let ok = !id.is_empty()
        && id.len() <= 40
        && id.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !ok {
        bail!("ID「{id}」不合法：只能用小写字母、数字和 -，并以字母或数字开头");
    }
    Ok(())
}

pub(crate) fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().map(str::trim).unwrap_or("")
}

/// An agent with every field a saved one has, plus `extra`, for tests that write one directly.
#[cfg(test)]
pub(crate) fn test_agent(id: &str, kind: &str, extra: Value) -> Value {
    let mut c = json!({
        "id": id, "kind": kind, "name": id, "auth": "apikey", "commandPath": "", "prompt": "", "env": {},
        "status": "ok", "createdAt": 1,
    });
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        c[k] = v;
    }
    c
}

/// An employee with every field a saved one has, plus `extra`, for tests that write one directly.
#[cfg(test)]
pub(crate) fn test_employee(id: &str, extra: Value) -> Value {
    let mut r = json!({
        "id": id, "name": id, "duty": "", "group": "", "prompt": "", "agent": "", "model": "", "effort": "",
        "session": {}, "lead": false, "proposeEmployees": false, "color": "#64748b", "initials": "", "avatar": "",
    });
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        r[k] = v;
    }
    r
}

/// A setting as the editor would send it, for tests.
#[cfg(test)]
pub(crate) fn input<T: serde::de::DeserializeOwned>(body: Value) -> T {
    serde_json::from_value(body).expect("a valid setting")
}
