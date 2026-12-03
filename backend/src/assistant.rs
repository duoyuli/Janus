//! The personal assistant: one agent of the person's own, apart from teams and chats. Sources the
//! person turns on (a folder, the records of their Claude Code and Codex sessions, the
//! notifications of chosen apps) are collected into items in Janus's database; the assistant reads
//! them through its tools, keeps what it learns about the person (`memory`), writes a daily brief,
//! answers in its conversation, notes todos and proposes changes to a folder.
//!
//! The agent is the pi SDK in a Node.js sidecar (`sidecar`), with the model, endpoint and key the
//! person configured; it runs one short session per wake (a brief, a message) and has no tools but
//! the assistant's own (`tools`). What it may do is decided here, not in its prompt:
//!
//! - reading items and its memory, and keeping its memory, it just does (memory changes are
//!   logged and can be restored);
//! - a todo it notes is done then reported, and can be taken back;
//! - a change to a folder the person configured is only ever a proposal: each move and new folder
//!   listed, nothing done until the person approves the ones they keep (`changes`), and undone
//!   from the log afterwards. Nothing the assistant reads (an item's text) can approve anything:
//!   only the app's request does.
//!
//! Nothing here runs before the person has configured a model and accepted, in words, that what
//! the sources hold is sent to that model (`consented_at`).
// @project-doc docs/domains/20261202-assistant.md#model

use crate::db::{ConfigKind, Setting};
use crate::orchestrator::{App, Change};
use crate::util::now_ms;
use crate::wire::wire_enum;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Mutex;

mod bplist;
mod changes;
mod notices;
mod notifications;
mod prompts;
mod review;
pub mod sidecar;
mod sources;
mod tools;
mod view;
pub mod weixin;
pub mod work;

#[cfg(test)]
mod notice_tests;
#[cfg(test)]
mod tests;

wire_enum! {
    /// The kind of model endpoint the person configured.
    #[derive(Default)]
    pub enum ApiKind {
        /// An OpenAI-compatible chat completions endpoint (OpenAI, OpenRouter, DeepSeek, a local
        /// server…).
        #[default]
        OpenAi = "openai",
        /// The Anthropic Messages API, or an endpoint compatible with it.
        Anthropic = "anthropic",
    }
}

wire_enum! {
    /// What a source collects from.
    pub enum SourceKind {
        /// A folder the person chose: its files.
        Folder = "folder",
        /// What the person said in Janus's own chats and team runs, and in the records Claude
        /// Code, Codex and Pi keep of their sessions.
        Sessions = "sessions",
        /// The notifications macOS delivered, of the apps the person picked.
        Notifications = "notifications",
    }
}

wire_enum! {
    /// What the assistant does with one app's notifications. Every app starts off; the person
    /// picks each one's tier.
    // @project-doc docs/domains/20261202-assistant.md#notifications
    pub enum Tier {
        /// Not read: an app not listed in a source's `apps` is off.
        Off = "off",
        /// Kept as items for the brief and for answers; never judged on its own.
        Collect = "collect",
    }
}

/// One app of a notifications source, and what is done with its notifications since when.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppTier {
    /// Its bundle id.
    pub app: String,
    /// Never `Off`: an app that is off is not listed.
    pub tier: Tier,
    /// When the person put it in this tier.
    pub since: i64,
}

wire_enum! {
    /// Which of Janus's own conversations a sessions source reads: what the person said there,
    /// from Janus's records rather than the agents' (those hold what Janus told the agents).
    pub enum JanusRecords {
        /// The chats (对话): the person's messages.
        Chats = "chats",
        /// The team runs (团队): each goal, and the person's messages to the team after it.
        Teams = "teams",
    }
}

impl JanusRecords {
    /// The runs it reads.
    pub fn run_kind(self) -> crate::status::RunKind {
        match self {
            JanusRecords::Chats => crate::status::RunKind::Chat,
            JanusRecords::Teams => crate::status::RunKind::Goal,
        }
    }

    /// What its row and its items are called.
    pub fn label(self, l: crate::lang::Lang) -> String {
        match self {
            JanusRecords::Chats => crate::lang::tr!(l, "Janus 对话", "Janus chats"),
            JanusRecords::Teams => crate::lang::tr!(l, "Janus 团队", "Janus teams"),
        }
    }
}

/// The assistant's settings: one row of `ConfigKind::Assistant`. The key is not here: it is in
/// `data/secrets/assistant/key.json` (`Layout::assistant_key`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// What the person calls the assistant; empty for the default (`Settings::name`).
    pub name: String,
    pub api: ApiKind,
    /// The endpoint's base URL; empty for the provider's own.
    pub base_url: String,
    pub model: String,
    /// When the person accepted that what the sources hold is sent to the model; none until then,
    /// and nothing is collected or sent before it.
    pub consented_at: Option<i64>,
    /// The local time of the daily brief, `HH:MM`; empty for none.
    pub brief_at: String,
    /// Every how many minutes it looks at what came in and keeps its memory and todos up to date,
    /// besides the brief (one of `Settings::ORGANIZE_CHOICES`).
    pub organize_minutes: u32,
}

/// Before anything is saved: a brief every morning at 08:30, changed or turned off on the briefs
/// page; the rest is filled in when the assistant is set up.
impl Default for Settings {
    fn default() -> Self {
        Settings {
            name: String::new(),
            api: ApiKind::default(),
            base_url: String::new(),
            model: String::new(),
            consented_at: None,
            brief_at: "08:30".into(),
            organize_minutes: 1440,
        }
    }
}

impl Settings {
    /// The longest name the person may give the assistant, in characters.
    const NAME_MAX: usize = 20;
    /// The minutes the person can choose between organizing wakes, a day the longest (and the
    /// default). A wake with nothing new calls no model.
    pub const ORGANIZE_CHOICES: [u32; 8] = [5, 10, 30, 60, 120, 240, 480, 1440];

    /// The assistant's name, as the sidebar, its pages and its prompt say it: the person's, or
    /// Janus.
    pub fn name(&self) -> &str {
        if self.name.is_empty() { "Janus" } else { &self.name }
    }
}

impl Setting for Settings {
    const KIND: ConfigKind = ConfigKind::Assistant;
    fn id(&self) -> &str {
        "assistant"
    }
}

/// A directory of session records (an absolute path, `~` already resolved) and the agent whose
/// they are; each agent's files are read differently.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Records {
    pub of: crate::agents::Runtime,
    pub path: String,
}

/// A source the person turned on: one row of `ConfigKind::AssistantSource`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub kind: SourceKind,
    pub name: String,
    pub enabled: bool,
    /// A folder source's directory; empty for the other kinds.
    pub path: String,
    /// A sessions source's record directories; empty for the other kinds.
    pub records: Vec<Records>,
    /// The Janus conversations a sessions source reads, listed before its directories; empty for
    /// the other kinds.
    pub janus: Vec<JanusRecords>,
    /// A notifications source's apps that are read, each with its tier; an app not listed is off,
    /// and none listed reads none.
    pub apps: Vec<AppTier>,
    /// Whether the assistant may propose changes to a folder source; every one is approved first.
    pub organize: bool,
    pub created_at: i64,
}

impl Setting for Source {
    const KIND: ConfigKind = ConfigKind::AssistantSource;
    fn id(&self) -> &str {
        &self.id
    }
}

/// What the assistant is doing now and how each source's last collection went: kept in memory,
/// since a restart ends both.
#[derive(Default)]
pub struct AssistantState {
    /// The work the assistant's agent is at (`work::Job`), one at a time.
    pub(crate) busy: tokio::sync::Mutex<()>,
    pub(crate) doing: Mutex<Option<work::Job>>,
    /// The message the wake under way will write (its brief, or its reply): what it logs carries
    /// it as `by`, so the page can say what each brief and reply did.
    pub(crate) wake: Mutex<Option<String>>,
    /// How installing the sidecar went (`sidecar`).
    pub(crate) install: Mutex<sidecar::Install>,
    /// The last thing that went wrong with the agent and in which job, until the next job goes
    /// well.
    pub(crate) failure: Mutex<Option<(work::Job, String)>>,
    /// When it last looked over what came in (a brief or an organizing wake); none since the
    /// service started, when the first wake waits a whole interval.
    pub(crate) organized: Mutex<Option<i64>>,
    /// How each source's last collection went, by source id.
    pub(crate) collected: Mutex<HashMap<String, sources::Collected>>,
    /// One lock a source, held while it is collected: the minute's collection and the person's
    /// "look now" never read the same source at once.
    pub(crate) collecting: Mutex<HashMap<String, std::sync::Arc<Mutex<()>>>>,
    /// Held while a tool the agent called does its work (`tools`), and while the person
    /// withdraws consent or forgets the assistant: a tool writes all it writes (the thing and
    /// its log line) before they do, or finds the consent gone and writes nothing, even when its
    /// wake was stopped too late to stop the tool.
    pub(crate) acting: Mutex<()>,
    /// The WeChat connection's binding and receiving (`weixin`).
    pub(crate) weixin: weixin::WeixinState,
}

impl App {
    /// The assistant's settings; the defaults until the person saves some.
    pub fn assistant_settings(&self) -> Result<Settings> {
        Ok(self.db.get::<Settings>("assistant")?.unwrap_or_default())
    }

    /// Whether a key for the model is saved.
    fn assistant_key_set(&self) -> bool {
        self.cfg.layout.assistant_key().exists()
    }

    /// The key for the model, read when a session starts; never returned by any route.
    fn assistant_key(&self) -> Result<String> {
        let text = std::fs::read_to_string(self.cfg.layout.assistant_key()).context("还没有填写模型的 API Key")?;
        let v: Value = serde_json::from_str(&text)?;
        Ok(v["key"].as_str().unwrap_or_default().to_string())
    }

    /// Save the settings: `name`, `api`, `baseUrl`, `model`, `briefAt`, `organizeMinutes`, and `key`
    /// when given (an empty one removes it). Read and written under `acting`, as the consent is: a
    /// save never writes back a consent withdrawn while it was under way.
    pub fn save_assistant_settings(&self, body: &Value) -> Result<Value> {
        let acting = self.assistant.acting.lock().unwrap();
        let mut s = self.assistant_settings()?;
        if let Some(name) = body.get("name").and_then(Value::as_str) {
            let name = name.trim();
            if name.chars().count() > Settings::NAME_MAX {
                bail!("名字最多 {} 个字", Settings::NAME_MAX);
            }
            s.name = name.to_string();
        }
        if let Some(api) = body.get("api").and_then(Value::as_str) {
            s.api = ApiKind::parse(api).with_context(|| format!("未知的接口类型：{api}"))?;
        }
        if let Some(url) = body.get("baseUrl").and_then(Value::as_str) {
            let url = url.trim();
            if !url.is_empty() && !(url.starts_with("https://") || url.starts_with("http://")) {
                bail!("接口地址要以 https:// 或 http:// 开头");
            }
            s.base_url = url.trim_end_matches('/').to_string();
        }
        if let Some(model) = body.get("model").and_then(Value::as_str) {
            s.model = model.trim().to_string();
        }
        if let Some(at) = body.get("briefAt").and_then(Value::as_str) {
            let at = at.trim();
            if !at.is_empty() && work::brief_minute(at).is_none() {
                bail!("简报时间要写成 HH:MM，例如 08:30");
            }
            s.brief_at = at.to_string();
        }
        if let Some(every) = body.get("organizeMinutes") {
            let every = every.as_u64().and_then(|n| u32::try_from(n).ok());
            match every.filter(|n| Settings::ORGANIZE_CHOICES.contains(n)) {
                Some(n) => s.organize_minutes = n,
                None => bail!("整理间隔只能是 {:?} 分钟之一", Settings::ORGANIZE_CHOICES),
            }
            // The first wake is a whole interval from now.
            *self.assistant.organized.lock().unwrap() = Some(now_ms());
        }
        if let Some(key) = body.get("key").and_then(Value::as_str) {
            let file = self.cfg.layout.assistant_key();
            if key.trim().is_empty() {
                crate::layout::remove(&file);
            } else {
                crate::agents::write_secrets(&file, &json!({ "key": key.trim() }))?;
            }
        }
        self.db.put(&s, now_ms())?;
        drop(acting);
        self.assistant_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person accepts (`agree: true`) or withdraws their consent to sending what the sources
    /// hold to the model. Withdrawing stops collecting and waking, and disconnects WeChat; what
    /// was collected stays until they remove it.
    pub fn assistant_consent(&self, body: &Value) -> Result<Value> {
        let s = {
            let _acting = self.assistant.acting.lock().unwrap();
            let mut s = self.assistant_settings()?;
            s.consented_at = body["agree"].as_bool().unwrap_or(false).then(now_ms);
            self.db.put(&s, now_ms())?;
            s
        };
        if s.consented_at.is_none() {
            self.weixin_stop()?;
        }
        self.assistant_changed();
        Ok(json!({ "ok": true }))
    }

    /// Whether the assistant may collect and wake: a model is configured and the person consented.
    pub(crate) fn assistant_ready(&self, s: &Settings) -> bool {
        s.consented_at.is_some() && !s.model.is_empty() && self.assistant_key_set()
    }

    /// Tell the app's global stream the assistant changed; the app reads its view again.
    pub(crate) fn assistant_changed(&self) {
        let _ = self.changes.send(Change::Assistant);
    }

    /// Remove everything the assistant keeps: settings, key, sources, items, memory, proposals,
    /// todos, messages and log, and the WeChat connection (disconnected first). Its sidecar stays
    /// installed (it is cache).
    pub fn forget_assistant(&self) -> Result<Value> {
        {
            // All of it under `acting`, the consent withdrawn first: from then on no tool writes
            // and no WeChat binding is kept (both check it), so nothing comes back once removed.
            let _acting = self.assistant.acting.lock().unwrap();
            let mut s = self.assistant_settings()?;
            s.consented_at = None;
            self.db.put(&s, now_ms())?;
            self.weixin_stop()?;
            self.db.forget_assistant()?;
            crate::layout::remove(&self.cfg.layout.assistant_key());
        }
        self.assistant.collected.lock().unwrap().clear();
        *self.assistant.failure.lock().unwrap() = None;
        self.assistant_changed();
        Ok(json!({ "ok": true }))
    }
}
