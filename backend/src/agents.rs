//! Setup objects: agent connections → roles → workspaces.
//!
//! A connection is one coding agent: Codex or Claude Code, through its ACP adapter. Each
//! connection owns an isolated home under
//! `data/agents/<id>/config` in Janus home that is handed to the agent as CODEX_HOME / CLAUDE_CONFIG_DIR, so
//! neither the user's own `~/.codex`, `~/.claude` nor their shell credentials leak in.
//! Secrets live in `data/secrets/agents/<id>.json` (0600) and never in SQLite or the API.
//!
//! The child modules each add one part: `catalog` (agent kinds), `connections`
//! (saving agents, their homes and the sandboxed launch), `checks` (connection checks and
//! sign-in), `roles`, `workspaces`, `session_options` (a session's controls and the no-plan
//! rule) and `local_config` (copying this machine's agent setup). The skills and MCP servers a
//! role uses are the library's (`crate::library`).

use crate::acp::{AcpConn, Incoming, RuntimeSpec};
use crate::db::ConfigKind;
use crate::lang::Lang;
use crate::orchestrator::{App, Member};
use crate::util::{expand_home, new_id, now_ms};
use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

mod catalog;
mod checks;
mod connections;
mod environment;
mod local_config;
pub mod readiness;
mod role_files;
mod roles;
mod runtime;
mod session_options;
mod workspaces;

pub use catalog::kinds;
use catalog::*;
pub(crate) use catalog::{FieldKey, FieldType, kind_of};
pub use checks::CheckState;
pub(crate) use connections::{
    AuthMethod, CheckStep, ConnCheck, Connection, ConnectionInput, LoginState, ModelApi, is_sandbox_var, sandbox_vars,
};
pub(crate) use environment::{private_env_value, protect_claude_env, read_secrets, write_secrets};
pub use local_config::local_preview;
use local_config::*;
pub(crate) use role_files::RoleFile;
pub use roles::Role;
pub(crate) use roles::{RoleSeed, SEEDS, text_hash};
pub use runtime::{Fit, InstructionChannel, Runtime};
use session_options::*;
pub use session_options::{is_plan_value, member_session, plan_off_value, session_label, session_options};
pub use workspaces::{BRIEF_LIMIT, MAX_SLOTS, Workspace};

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
    /// check of its configuration (`ConnCheck`). The agent's card shows it as one pill.
    pub(crate) enum ConnPhase {
        LoggingIn = "logging_in",
        LoggedOut = "logged_out",
        Untested = "untested",
        Testing = "testing",
        Ok = "ok",
        Error = "error",
    }
}

impl ConnPhase {
    /// The agent card's status pill.
    pub(crate) fn pill(self, l: Lang) -> crate::run_view::Pill {
        use crate::run_view::Tone;
        let (zh, en, tone) = match self {
            ConnPhase::LoggingIn => ("等待登录", "Waiting for sign-in", Tone::Amber),
            ConnPhase::LoggedOut => ("未登录", "Signed out", Tone::Amber),
            ConnPhase::Untested => ("未检查", "Not checked", Tone::Gray),
            ConnPhase::Testing => ("检查中…", "Checking…", Tone::Blue),
            ConnPhase::Ok => ("可用", "Ready", Tone::Green),
            ConnPhase::Error => ("失败", "Failed", Tone::Red),
        };
        crate::run_view::Pill { text: l.pick(zh, en).into(), tone }
    }
}

/// The ids of agents, roles and workspaces: they name folders and files under Janus home, so only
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

/// A connection with every field a saved one has, plus `extra`, for tests that write one directly.
#[cfg(test)]
pub(crate) fn test_connection(id: &str, base: &str, extra: Value) -> Value {
    let mut c = json!({
        "id": id, "base": base, "name": id, "auth": "apikey", "bin": "", "prompt": "", "env": {},
        "status": "ok", "createdAt": 1,
    });
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        c[k] = v;
    }
    c
}

/// A role with every field a saved one has, plus `extra`, for tests that write one directly.
#[cfg(test)]
pub(crate) fn test_role(id: &str, extra: Value) -> Value {
    let mut r = json!({
        "id": id, "name": id, "desc": "", "group": "", "prompt": "", "connection": "", "model": "", "effort": "",
        "session": {}, "lead": false, "hires": false, "color": "#64748b", "init": "", "avatar": "",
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
