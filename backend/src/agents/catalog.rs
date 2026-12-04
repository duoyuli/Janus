//! The kinds of agent Janus can run and their ways to sign in.

use super::*;

/// Provider types for the "New provider" dialog: Codex, Claude Code and Pi.
// @project-doc docs/domains/20261031-agents_and_roles.md#providers
pub fn kinds() -> Value {
    let runtime = |cmd: &str| json!({ "cmd": cmd, "placeholder": format!("/path/to/{cmd}"), "detected": which(cmd) });
    json!([
        {
            "id": "codex", "base": "codex", "name": "Codex", "desc": "OpenAI Codex", "color": "#1f2937", "init": "CX",
            "isolation": Runtime::Codex.config_dir_var(), "runtime": runtime("codex"),
            "auths": [
                { "id": "import", "label": "复制本机配置", "desc": "", "fields": [{ "key": "source", "label": "来源目录", "type": "text", "placeholder": "~/.codex" }] },
                { "id": "chatgpt", "label": "ChatGPT", "login": true, "desc": "创建后在浏览器里登录。", "fields": [] },
                { "id": "apikey", "label": "自定义 API", "desc": "OpenAI API，或兼容 Responses API 的网关。",
                  "fields": [
                      { "key": "baseUrl", "label": "Base URL", "type": "text", "placeholder": "https://api.openai.com/v1" },
                      { "key": "apiKey", "label": "API Key", "type": "secret", "required": true, "placeholder": "sk-..." }
                  ] }
            ]
        },
        {
            "id": "claude", "base": "claude", "name": "Claude", "desc": "Anthropic Claude Code", "color": "#b4532a", "init": "CC",
            "isolation": Runtime::Claude.config_dir_var(), "runtime": runtime("claude"),
            "auths": [
                { "id": "import", "label": "复制本机配置", "desc": "", "fields": [{ "key": "source", "label": "来源目录", "type": "text", "placeholder": "~/.claude" }] },
                { "id": "oauth", "label": "Claude 订阅", "desc": "在终端运行 claude setup-token，把生成的 token 粘贴到这里。",
                  "fields": [{ "key": "token", "label": "OAuth Token", "type": "secret", "required": true, "placeholder": "sk-ant-oat01-..." }] },
                // Filled in as environment lines (`env`); the template is what the app's
                // "Insert template" button brings in, the placeholder what the empty box shows.
                { "id": "apikey", "label": "自定义 API", "desc": "Anthropic API，或兼容 Anthropic API 的网关：用环境变量设置地址、令牌和模型。",
                  "env": true, "template": CLAUDE_API_TEMPLATE,
                  "placeholder": "export ANTHROPIC_BASE_URL=https://api.example.com\nexport ANTHROPIC_AUTH_TOKEN=…\nexport ANTHROPIC_MODEL=…",
                  "fields": [] }
            ]
        },
        // Pi runs the version installed with its adapter: no runtime path to choose. It cannot
        // lead a goal (`Runtime::can_lead`), and has no permission modes.
        // @project-doc docs/domains/20261031-agents_and_roles.md#providers
        {
            "id": "pi", "base": "pi", "name": "Pi", "desc": "Pi coding agent", "color": "#4c4f9e", "init": "PI",
            "isolation": Runtime::Pi.config_dir_var(),
            "note": "Pi 不能担任负责人，只做协作者和对话。它没有权限模式：命令和改文件都不经批准。",
            "auths": [
                { "id": "import", "label": "复制本机配置", "desc": "复制 Pi 的登录凭据、自定义模型和默认模型，不带扩展和 Skill。",
                  "fields": [{ "key": "source", "label": "来源目录", "type": "text", "placeholder": "~/.pi/agent" }] },
                // Like Codex's: an endpoint and a key. Janus's extension asks the endpoint for its
                // models when Pi starts (`janus-pi-gateway.mjs`).
                // @project-doc docs/interfaces/20261031-acp_integration.md#pi_gateway
                { "id": "apikey", "label": "自定义 API", "desc": "模型厂商的 API，或兼容的网关。Pi 启动时从这个地址拉取模型列表。",
                  "fields": [
                      { "key": "api", "label": "接口格式", "type": "select", "required": true,
                        "help": "DeepSeek、Kimi、智谱、OpenRouter 和多数网关用 OpenAI Chat Completions；Anthropic 官方或 Claude 网关选 Anthropic Messages。",
                        "options": [["openai-completions", "OpenAI Chat Completions"], ["anthropic-messages", "Anthropic Messages"], ["openai-responses", "OpenAI Responses"]] },
                      { "key": "baseUrl", "label": "Base URL", "type": "text", "required": true, "placeholder": "https://api.deepseek.com/v1" },
                      { "key": "apiKey", "label": "API Key", "type": "secret", "required": true, "placeholder": "sk-..." },
                      { "key": "model", "label": "默认模型", "type": "text", "placeholder": "留空用列表里的第一个对话模型" }
                  ] }
            ]
        }
    ])
}

/// The environment of Claude's custom API, as a gateway in front of another model expects it.
const CLAUDE_API_TEMPLATE: &str = "export ANTHROPIC_BASE_URL=https://xxx.xxx.com
export ANTHROPIC_AUTH_TOKEN=sk-xxx
export ANTHROPIC_MODEL=deepseek-v4.1-flash
export ANTHROPIC_DEFAULT_FABLE_MODEL=deepseek-v4.1-flash
export ANTHROPIC_DEFAULT_OPUS_MODEL=deepseek-v4.1-flash
export ANTHROPIC_DEFAULT_SONNET_MODEL=deepseek-v4.1-flash
export ANTHROPIC_DEFAULT_HAIKU_MODEL=deepseek-v4.1-flash
export CLAUDE_CODE_SUBAGENT_MODEL=deepseek-v4.1-flash
export CLAUDE_CODE_EFFORT_LEVEL=max
export CLAUDE_CODE_AUTO_COMPACT_WINDOW=786432";

/// A configured variable replaces any default of the same name; an empty value removes it.
pub(super) fn override_env(env: &mut Vec<(String, String)>, k: &str, v: &str) {
    env.retain(|(name, _)| name != k);
    if !v.is_empty() {
        env.push((k.to_string(), v.to_string()));
    }
}

/// A bare name keeps its previously saved private value. Assignment lines are parsed as data.
pub(super) fn parse_env<'a>(
    text: &str,
    saved: impl Fn(&str) -> Option<&'a str>,
) -> Result<std::collections::BTreeMap<String, Option<String>>> {
    let mut out = std::collections::BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map(str::trim).unwrap_or(line);
        let Some((k, v)) = line.split_once('=') else {
            let stored = saved(line).with_context(|| format!("环境变量第 {} 行缺少 =", i + 1))?;
            out.insert(line.to_string(), Some(stored.to_string()));
            continue;
        };
        let k = k.trim();
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            bail!("环境变量第 {} 行的名字无效", i + 1);
        }
        let v = v.trim();
        let v = match (v.chars().next(), v.chars().last()) {
            (Some(q @ ('"' | '\'')), Some(e)) if q == e && v.len() >= 2 => &v[1..v.len() - 1],
            _ => v,
        };
        out.insert(k.to_string(), Some(v.to_string()));
    }
    Ok(out)
}

pub(super) fn auth_hint(msg: &str) -> String {
    let lower = msg.to_lowercase();
    if msg.contains("Authentication required")
        || msg.contains("401")
        || lower.contains("invalid api key")
        || lower.contains("unauthorized")
    {
        format!("{msg}。凭据无效或还没有登录")
    } else {
        msg.to_string()
    }
}
