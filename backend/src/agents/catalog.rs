//! The kinds of agent Janus can run and their ways to sign in. A kind is its base runtime: one
//! entry per `Runtime`, so an agent's kind is never stored apart from its `base`.

use super::*;
use serde::Serialize;

/// One kind of agent in the "New provider" dialog: its runtime and its sign-in methods.
pub(crate) struct Kind {
    pub base: Runtime,
    pub name: &'static str,
    pub desc: &'static str,
    pub color: &'static str,
    pub init: &'static str,
    /// The command whose path the person may choose; none for a runtime that only runs the
    /// version installed with its adapter (Pi).
    pub cmd: Option<&'static str>,
    pub note: Option<&'static str>,
    pub auths: Vec<Auth>,
}

/// A way to sign in, by its method (`AuthMethod`).
#[derive(Serialize)]
pub(crate) struct Auth {
    pub id: AuthMethod,
    pub label: &'static str,
    pub desc: &'static str,
    /// Janus drives the login itself, in the browser, after the agent is created.
    #[serde(skip_serializing_if = "is_false")]
    pub login: bool,
    /// Filled in as environment lines (`env`): `template` is what the app's "Insert template"
    /// button brings in, `placeholder` what the empty box shows.
    #[serde(skip_serializing_if = "is_false")]
    pub env: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<&'static str>,
    pub fields: Vec<Field>,
}

crate::wire::wire_enum! {
    /// What a sign-in field holds, which is where it is kept: a plain field on the connection
    /// (`Connection::set_field`), or a secret in its secrets file.
    pub(crate) enum FieldKey {
        Source = "source",
        BaseUrl = "baseUrl",
        Api = "api",
        Model = "model",
        ApiKey = "apiKey",
        Token = "token",
    }
}

crate::wire::wire_enum! {
    /// How the editor shows a field: a line of text, a secret, or a choice of `options`.
    pub(crate) enum FieldType {
        Text = "text",
        Secret = "secret",
        Select = "select",
    }
}

/// One field of a sign-in method.
#[derive(Serialize)]
pub(crate) struct Field {
    pub key: FieldKey,
    pub label: &'static str,
    #[serde(rename = "type")]
    pub ty: FieldType,
    #[serde(skip_serializing_if = "is_false")]
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<&'static str>,
    /// A choice's values and labels.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub options: &'static [(&'static str, &'static str)],
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Field {
    fn new(key: FieldKey, label: &'static str, ty: FieldType) -> Field {
        Field { key, label, ty, required: false, placeholder: None, help: None, options: &[] }
    }

    fn required(self) -> Field {
        Field { required: true, ..self }
    }

    fn placeholder(self, placeholder: &'static str) -> Field {
        Field { placeholder: Some(placeholder), ..self }
    }
}

impl Auth {
    fn new(id: AuthMethod, label: &'static str, desc: &'static str, fields: Vec<Field>) -> Auth {
        Auth { id, label, desc, login: false, env: false, template: None, placeholder: None, fields }
    }

    /// "复制本机配置" from the agent's own folder at `from`.
    fn import(desc: &'static str, from: &'static str) -> Auth {
        let source = Field::new(FieldKey::Source, "来源目录", FieldType::Text).placeholder(from);
        Auth::new(AuthMethod::Import, "复制本机配置", desc, vec![source])
    }
}

impl Kind {
    /// The kind as the dialog reads it (`kinds`): `id` and `base` are both its runtime, and a
    /// runtime path to choose says whether the command is on the person's `PATH` (`detected`).
    fn to_json(&self) -> Value {
        let mut out = json!({
            "id": self.base, "base": self.base, "name": self.name, "desc": self.desc, "color": self.color,
            "init": self.init, "isolation": self.base.config_dir_var(), "auths": self.auths,
        });
        if let Some(cmd) = self.cmd {
            out["runtime"] = json!({ "cmd": cmd, "placeholder": format!("/path/to/{cmd}"), "detected": which(cmd) });
        }
        if let Some(note) = self.note {
            out["note"] = json!(note);
        }
        out
    }

    /// The sign-in method `id`, else the kind's first.
    pub fn auth(&self, id: &str) -> &Auth {
        self.auths.iter().find(|a| a.id.as_str() == id).unwrap_or(&self.auths[0])
    }
}

/// The kind of agent that runs on `base`.
// @project-doc docs/domains/20261031-agents_and_roles.md#providers
pub(crate) fn kind_of(base: Runtime) -> Kind {
    let api_key = || Field::new(FieldKey::ApiKey, "API Key", FieldType::Secret).required().placeholder("sk-...");
    match base {
        Runtime::Codex => Kind {
            base,
            name: "Codex",
            desc: "OpenAI Codex",
            color: "#1f2937",
            init: "CX",
            cmd: Some("codex"),
            note: None,
            auths: vec![
                Auth::import("", "~/.codex"),
                Auth {
                    login: true, ..Auth::new(AuthMethod::Chatgpt, "ChatGPT", "创建后在浏览器里登录。", vec![])
                },
                Auth::new(
                    AuthMethod::Apikey,
                    "自定义 API",
                    "OpenAI API，或兼容 Responses API 的网关。",
                    vec![
                        Field::new(FieldKey::BaseUrl, "Base URL", FieldType::Text)
                            .placeholder("https://api.openai.com/v1"),
                        api_key(),
                    ],
                ),
            ],
        },
        Runtime::Claude => Kind {
            base,
            name: "Claude",
            desc: "Anthropic Claude Code",
            color: "#b4532a",
            init: "CC",
            cmd: Some("claude"),
            note: None,
            auths: vec![
                Auth::import("", "~/.claude"),
                Auth::new(
                    AuthMethod::Oauth,
                    "Claude 订阅",
                    "在终端运行 claude setup-token，把生成的 token 粘贴到这里。",
                    vec![
                        Field::new(FieldKey::Token, "OAuth Token", FieldType::Secret)
                            .required()
                            .placeholder("sk-ant-oat01-..."),
                    ],
                ),
                Auth {
                    env: true,
                    template: Some(CLAUDE_API_TEMPLATE),
                    placeholder: Some(
                        "export ANTHROPIC_BASE_URL=https://api.example.com\nexport ANTHROPIC_AUTH_TOKEN=…\nexport ANTHROPIC_MODEL=…",
                    ),
                    ..Auth::new(
                        AuthMethod::Apikey,
                        "自定义 API",
                        "Anthropic API，或兼容 Anthropic API 的网关：用环境变量设置地址、令牌和模型。",
                        vec![],
                    )
                },
            ],
        },
        // Pi runs the version installed with its adapter: no runtime path to choose. It cannot
        // lead a goal (`Runtime::can_lead`), and has no permission modes.
        Runtime::Pi => Kind {
            base,
            name: "Pi",
            desc: "Pi coding agent",
            color: "#4c4f9e",
            init: "PI",
            cmd: None,
            note: Some("Pi 不能担任负责人，只做协作者和对话。它没有权限模式：命令和改文件都不经批准。"),
            auths: vec![
                Auth::import("复制 Pi 的登录凭据、自定义模型和默认模型，不带扩展和 Skill。", "~/.pi/agent"),
                // Like Codex's: an endpoint and a key. Janus's extension asks the endpoint for its
                // models when Pi starts (`janus-pi-gateway.mjs`).
                // @project-doc docs/interfaces/20261031-acp_integration.md#pi_gateway
                Auth::new(
                    AuthMethod::Apikey,
                    "自定义 API",
                    "模型厂商的 API，或兼容的网关。Pi 启动时从这个地址拉取模型列表。",
                    vec![
                        Field {
                            help: Some(
                                "DeepSeek、Kimi、智谱、OpenRouter 和多数网关用 OpenAI Chat Completions；Anthropic 官方或 Claude 网关选 Anthropic Messages。",
                            ),
                            options: &[
                                ("openai-completions", "OpenAI Chat Completions"),
                                ("anthropic-messages", "Anthropic Messages"),
                                ("openai-responses", "OpenAI Responses"),
                            ],
                            ..Field::new(FieldKey::Api, "接口格式", FieldType::Select).required()
                        },
                        Field::new(FieldKey::BaseUrl, "Base URL", FieldType::Text)
                            .required()
                            .placeholder("https://api.deepseek.com/v1"),
                        api_key(),
                        Field::new(FieldKey::Model, "默认模型", FieldType::Text)
                            .placeholder("留空用列表里的第一个对话模型"),
                    ],
                ),
            ],
        },
    }
}

/// Provider types for the "New provider" dialog: Codex, Claude Code and Pi.
// @project-doc docs/domains/20261031-agents_and_roles.md#providers
pub fn kinds() -> Value {
    Value::Array(Runtime::ALL.iter().map(|base| kind_of(*base).to_json()).collect())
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
