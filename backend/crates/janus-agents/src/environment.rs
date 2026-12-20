//! Claude's manual environment. Public settings can be edited in place. Every other value is
//! write-only and represented by its name with a null value in the agent's env map.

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

/// Keep the API key in its original private slot, including after restoring an older database
/// backup. A null entry in the current agent decides whether the variable is actually set.
pub fn private_env_value<'a>(secrets: &'a Value, name: &str) -> Option<&'a str> {
    if name == "ANTHROPIC_API_KEY" { &secrets["apiKey"] } else { &secrets["env"][name] }.as_str()
}

/// An unknown variable may contain a gateway credential. Only ordinary Claude settings are
/// returned by the settings API, including an endpoint URL only if it has no embedded credentials.
fn is_public(name: &str, value: &str) -> bool {
    match name {
        "ANTHROPIC_BASE_URL" => reqwest::Url::parse(value).is_ok_and(|url| {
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
        | "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"
        | "CLAUDE_CODE_DISABLE_NONSTREAMING_FALLBACK" => true,
        _ => false,
    }
}

// @project-doc docs/operations/20261031-security.md#secrets
pub(crate) fn protect_claude_env(env: &mut BTreeMap<String, Option<String>>, secrets: &mut Value) {
    let mut private = Map::new();
    for (name, value) in env {
        if let Some(s) = value.as_deref()
            && !s.is_empty()
            && !is_public(name, s)
        {
            let s = json!(value.take());
            if name == "ANTHROPIC_API_KEY" {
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
