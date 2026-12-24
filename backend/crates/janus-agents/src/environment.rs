//! What the person writes in an agent's environment. Ordinary settings stay with the agent; any
//! other value may be a credential, so it goes to the agent's secrets file, and the agent has its
//! name alone, with a null value.

use crate::kinds::AgentKind;

use anyhow::Context;
use anyhow::Result;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;

/// An agent's secrets file (`Layout::agent_secrets`); none yet reads as empty.
pub fn read_secrets(file: &Path) -> Result<Value> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(Value::Object(serde_json::from_slice(&bytes).context("无法读取 Agent 凭据文件")?)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.into()),
    }
}

/// Save a secrets file (an agent's, the steward's key) as JSON, owner-only and whole, so a failed
/// write never truncates the previous credentials.
pub fn write_secrets(file: &Path, secrets: &Value) -> Result<()> {
    janus_base::util::write_private(file, &serde_json::to_vec_pretty(secrets)?)
}

/// Whether `name` is kept as the secrets' `apiKey` rather than among their `env`: Claude Code's own
/// API key, and the same for Pi and OpenCode. Not for a kind whose custom API's key goes in a variable
/// (`Profile::api_key_var`): there `apiKey` is that key, and this variable is one like any other.
pub(crate) fn is_api_key(kind: AgentKind, name: &str) -> bool {
    name == "ANTHROPIC_API_KEY" && kind.profile().api_key_var.is_none()
}

/// The value the secrets keep for a variable of an agent of `kind`. A null entry in the agent
/// decides whether the variable is actually set.
pub fn private_env_value<'a>(kind: AgentKind, secrets: &'a Value, name: &str) -> Option<&'a str> {
    if is_api_key(kind, name) { &secrets["apiKey"] } else { &secrets["env"][name] }.as_str()
}

/// Whether a value may be read with the agent: a switch, an ordinary setting, an endpoint without
/// credentials in it. An unknown variable may hold a gateway's credential.
fn is_public(name: &str, value: &str) -> bool {
    match name {
        // No credential, and hiding it would take every 1 out of what an agent reports (`Agents::redact`).
        _ if matches!(value, "0" | "1" | "true" | "false") => true,
        "ANTHROPIC_BASE_URL" | "OPENAI_BASE_URL" => reqwest::Url::parse(value).is_ok_and(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
        }),
        "ANTHROPIC_MODEL"
        | "ANTHROPIC_SMALL_FAST_MODEL"
        | "ANTHROPIC_DEFAULT_FABLE_MODEL"
        | "ANTHROPIC_DEFAULT_OPUS_MODEL"
        | "ANTHROPIC_DEFAULT_SONNET_MODEL"
        | "ANTHROPIC_DEFAULT_HAIKU_MODEL"
        | "CLAUDE_CODE_SUBAGENT_MODEL"
        | "CLAUDE_CODE_EFFORT_LEVEL"
        | "CLAUDE_CODE_AUTO_COMPACT_WINDOW"
        | "CLAUDE_CODE_MAX_OUTPUT_TOKENS"
        | "MAX_THINKING_TOKENS"
        | "API_TIMEOUT_MS"
        | "RUST_LOG"
        | "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"
        | "CLAUDE_CODE_DISABLE_NONSTREAMING_FALLBACK" => true,
        _ => false,
    }
}

/// Move the values of `env` that may be credentials into `secrets`, leaving their names.
pub(crate) fn protect_env(kind: AgentKind, env: &mut BTreeMap<String, Option<String>>, secrets: &mut Value) {
    let mut private = Map::new();
    for (name, value) in env {
        if let Some(s) = value.as_deref()
            && !s.is_empty()
            && !is_public(name, s)
        {
            let s = json!(value.take());
            if is_api_key(kind, name) {
                secrets["apiKey"] = s;
            } else {
                private.insert(name.clone(), s);
            }
        }
    }
    if !private.is_empty() {
        secrets["env"] = Value::Object(private);
    }
}
