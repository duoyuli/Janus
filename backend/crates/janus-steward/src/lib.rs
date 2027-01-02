//! The steward: one agent of the person's own, apart from projects and chats. Sources the
//! person turns on (a folder, their agent sessions, the notifications of chosen
//! apps, Calendar and the like on this Mac, their accounts) are collected into items in Janus's database; the steward reads
//! them through its tools, keeps what it learns about the person in their wiki (`wiki`: Markdown
//! files they can change themselves), writes a daily brief, answers in its conversation and keeps
//! the follow-ups the person can pass on (`follow_ups`), and tidies the folders the person
//! lets it (`tidy`).
//!
//! The agent is the pi SDK in a Node.js sidecar (`sidecar`), with the model, endpoint and key the
//! person configured: one that stays for the conversation, and a new one for each thing done in
//! the background. It has no tools but those given here (`tools`). What it may do is decided here, not in its prompt:
//!
//! - reading items and the wiki, and keeping the wiki, it just does (each change a commit, logged
//!   and undone by putting the page back), but what the person wrote there it only suggests
//!   changing;
//! - a follow-up it notes, changes or closes is done then reported, and can be taken back;
//! - a routine it only proposes, and the person agrees; done on its own, it reads and drafts
//!   (`routines`);
//! - a folder it may tidy it only proposes a plan for: Janus makes the plan once the person runs
//!   it from the app, and it can be undone. Nothing the steward reads can run a plan.
//!
//! Nothing here runs before the person has configured a model and accepted, in words, that what
//! the sources hold is sent to that model (`consented_at`).
//!
//! `janus-steward` is a leaf package: only the service depends on it. The steward asks the other
//! parts through their ports (`StewardPorts`), and the session layer asks its wiki for 「关于你」
//! through `wiki::about_you::WikiAboutYou`.

use anyhow::{Context, Result, bail};
use janus_base::util::{new_id, now_ms};
use janus_base::wire_enum;
use janus_kernel::Change;
use janus_kernel::told::{Happened, Listener};
use janus_model::record::LogOwner;
use janus_model::record::status::{RecordStatus, RunOrigin};
use janus_model::record::{RecordKind, SoloKind};
use janus_store::AppSetting;
use janus_store::ConfigKind;
use janus_store::Setting;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub mod agent;
pub mod api;
mod brief_news;
#[cfg(test)]
mod brief_news_tests;
mod briefs;
pub mod channels;
mod config;
pub mod connectors;
mod corrections;
#[cfg(test)]
mod follow_up_due_tests;
mod follow_ups;
mod health;
pub(crate) mod held;
#[cfg(test)]
mod made_up_tests;
mod projects;
#[cfg(test)]
mod routine_tests;
pub mod routines;
pub mod store;
pub use follow_ups::{FollowUpMark, FollowUpSend};
mod sessions;
mod settling;
pub use sessions::Said;
pub use settling::{Picked, SettleAs, SettleAsk};
pub mod sidecar;
mod sources;
pub use projects::DraftSend;
pub use sources::{NewSource, SourceEdit};
mod tidy;
pub use tidy::RunTidyPlan;
mod undo;
mod view;
pub mod wiki;
use crate::store::StewardDb;
use crate::store::channels::{ChannelKind, ChannelsDb};
pub use agent::work::MessageAsk;
use janus_kernel::records::RecordsDb;
pub use wiki::{AnswerAsk, PageRestore, PageSave, RemoteAsk};

pub use config::StewardConfig;
pub mod testkit;

#[cfg(test)]
pub(crate) mod tests;

wire_enum! {
    /// The kind of model endpoint the person configured.
    #[derive(Default)]
    pub enum ApiKind {
        /// OpenAI's Chat Completions (`/chat/completions`), which OpenRouter, DeepSeek and most
        /// local servers speak too.
        #[default]
        OpenAi = "openai",
        /// OpenAI's Responses (`/responses`).
        OpenAiResponses = "openai_responses",
        /// The Anthropic Messages API (`/v1/messages`), or an endpoint compatible with it.
        Anthropic = "anthropic",
    }
}

impl ApiKind {
    /// The format's own name, as the provider calls it.
    pub fn label(self) -> &'static str {
        match self {
            ApiKind::OpenAi => "OpenAI Chat Completions",
            ApiKind::OpenAiResponses => "OpenAI Responses",
            ApiKind::Anthropic => "Anthropic Messages",
        }
    }

    /// The path requests go to, after the base URL.
    pub fn path(self) -> &'static str {
        match self {
            ApiKind::OpenAi => "/chat/completions",
            ApiKind::OpenAiResponses => "/responses",
            // The Anthropic SDK adds the version itself: its address has no /v1.
            ApiKind::Anthropic => "/v1/messages",
        }
    }

    /// The path of the model server's list of models, after the base URL.
    pub fn models_path(self) -> &'static str {
        match self {
            ApiKind::OpenAi | ApiKind::OpenAiResponses => "/models",
            ApiKind::Anthropic => "/v1/models",
        }
    }

    /// The provider's own base URL, when the person leaves it empty (as the sidecar picks it).
    pub fn default_url(self) -> &'static str {
        match self {
            ApiKind::OpenAi | ApiKind::OpenAiResponses => "https://api.openai.com/v1",
            ApiKind::Anthropic => "https://api.anthropic.com",
        }
    }
}

wire_enum! {
    /// How hard the steward's model thinks before it answers, as the person sets it beside the
    /// model, among the levels the model takes (`sidecar::levels`); high unless they change it.
    /// pi's levels: a model nothing lists the levels of takes off, low, medium and high; one the
    /// model does not take is asked as the nearest it does (`ThinkingLevel::nearest`, and
    /// `thinkingOf` in `context.mjs`).
    #[derive(Default)]
    pub enum ThinkingLevel {
        Off = "off",
        Minimal = "minimal",
        Low = "low",
        Medium = "medium",
        #[default]
        High = "high",
        Xhigh = "xhigh",
        Max = "max",
    }
}

impl ThinkingLevel {
    /// Its name in the settings' picker.
    pub fn label(self, l: janus_base::lang::Lang) -> &'static str {
        match self {
            ThinkingLevel::Off => l.pick("关", "Off"),
            ThinkingLevel::Minimal => l.pick("最少", "Minimal"),
            ThinkingLevel::Low => l.pick("低", "Low"),
            ThinkingLevel::Medium => l.pick("中", "Medium"),
            ThinkingLevel::High => l.pick("高", "High"),
            ThinkingLevel::Xhigh => l.pick("很高", "Extra high"),
            ThinkingLevel::Max => l.pick("最高", "Max"),
        }
    }
}

wire_enum! {
    /// What a source collects from.
    pub enum SourceKind {
        /// A folder the person chose: its files.
        Folder = "folder",
        /// Janus's own chats and goal runs, and the records Claude Code, Codex and Pi keep of their
        /// sessions: what the person said, as items; all of each, to be looked up (`sessions`).
        Sessions = "sessions",
        /// The notifications macOS delivered, of the apps the person picked.
        Notifications = "notifications",
        /// A remote MCP server the person connected (`connectors`): GitHub, Gmail, Notion or one
        /// of their own.
        Connector = "connector",
    }
}

impl SourceKind {
    /// Whether there is at most one source of the kind: a second would read the same things.
    pub fn only_one(self) -> bool {
        matches!(self, SourceKind::Sessions | SourceKind::Notifications)
    }
}

wire_enum! {
    /// How often the steward looks at a folder source to propose tidying it. Every folder starts
    /// off; the person picks on its card.
    #[derive(Default)]
    pub enum TidyEvery {
        #[default]
        Off = "off",
        Daily = "daily",
        Weekly = "weekly",
    }
}

impl TidyEvery {
    /// How long after the last look the next is due; none when it is off.
    pub fn period_ms(self) -> Option<i64> {
        const DAY: i64 = 24 * 3600 * 1000;
        match self {
            TidyEvery::Off => None,
            TidyEvery::Daily => Some(DAY),
            TidyEvery::Weekly => Some(7 * DAY),
        }
    }
}

wire_enum! {
    /// Which of Janus's own conversations a sessions source reads, from Janus's records rather than the agents' (those hold what Janus told the agents).
    pub enum JanusRecords {
        /// The chats (对话).
        Chats = "chats",
        /// The goal runs (任务).
        Runs = "runs",
    }
}

impl JanusRecords {
    /// The records it reads.
    pub fn record_kind(self) -> RecordKind {
        match self {
            JanusRecords::Chats => RecordKind::Solo(SoloKind::Chat),
            JanusRecords::Runs => RecordKind::Goal,
        }
    }

    /// What its row and its items are called.
    pub fn label(self, l: janus_base::lang::Lang) -> String {
        match self {
            JanusRecords::Chats => janus_base::tr!(l, "Janus 对话", "Janus chats"),
            JanusRecords::Runs => janus_base::tr!(l, "Janus 任务", "Janus runs"),
        }
    }

    /// What of it is read, as its row says beside where it is kept.
    pub fn reads(self, l: janus_base::lang::Lang) -> String {
        match self {
            JanusRecords::Chats => {
                janus_base::tr!(l, "整个对话，包括 Agent 的回答", "Whole chats, agents' answers included")
            }
            JanusRecords::Runs => {
                janus_base::tr!(l, "整个任务，包括成员做了什么", "Whole runs, what the members did included")
            }
        }
    }
}

/// The steward's settings: the one row of `ConfigKind::Steward` (`AppSetting`). The key is not here: it is in
/// `data/secrets/steward/key.json` (`Layout::steward_key`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// What the person calls the steward; empty for the default (`Settings::name`).
    pub name: String,
    pub api: ApiKind,
    /// The endpoint's base URL; empty for the provider's own.
    pub base_url: String,
    pub model: String,
    /// How hard the model thinks before it answers.
    pub thinking: ThinkingLevel,
    /// When the person accepted that what the sources hold is sent to the model; none until then,
    /// and nothing is collected or sent before it.
    pub consented_at: Option<i64>,
    /// Whether it writes the daily brief, and at what local time: one turned off keeps its time.
    pub brief_on: bool,
    pub brief_at: DayMinute,
    /// Whether each brief is also sent to the person, in the channel `push_to` names.
    pub brief_push: bool,
    /// The chat channel the person has sent what they did not ask for; none until they pick one: then, and
    /// while it is not connected, another that is (`Steward::push_to`).
    pub push_to: Option<ChannelKind>,
    /// Every how many minutes it looks at what came in and keeps the wiki up to date (one of
    /// `Settings::ORGANIZE_CHOICES`); the nightly revisit is apart from it.
    pub organize_minutes: u32,
    /// The local time the wiki is revisited each night, on the hour (`Settings::revisit_choices`).
    pub revisit_at: DayMinute,
    /// The version of the key in `key.json`, written with it: a key read is used only with the
    /// settings that name its version, so a run never goes to one endpoint with the key saved
    /// for another. Empty for no key.
    pub key_version: String,
    /// The projects, by id, where what the person asks of it goes at once, as a goal for a team or
    /// a chat, with no draft waiting for their go. None until the person turns one on; one that is
    /// gone is taken out (`Steward::forget_project`).
    pub auto_dispatch: std::collections::BTreeSet<String>,
    /// Who else the person is (an address, a name), besides what their connected accounts say:
    /// what is theirs is told from what others said to them.
    pub me: Vec<String>,
    /// The Git repository the wiki is kept in sync with, as the person gave it; none for none
    /// (`wiki::remote`).
    pub wiki_remote: Option<String>,
    /// Whether chats and goal runs' sessions get 「关于你」 from the person's wiki page
    /// (`Steward::about_you_now`); on unless the person turns it off. Each project can turn it off too.
    pub about_you: bool,
    /// The person consented before whole sessions were kept (data version 157) and is yet to be told
    /// that they are: nothing of a session is read until then (`Steward::tell_sessions_kept`). Never
    /// so for one who consents now, who reads it before they do.
    pub sessions_untold: bool,
    /// The person consented before the steward read what their chats and goal runs hold (data version
    /// 166) and is yet to be told so: none is read until then (`Steward::tell_chats_read`). Never so
    /// for one who consents now.
    pub chats_untold: bool,
    /// The person connected a chat channel before files went through it (data version 182) and is yet to be
    /// told so: none is sent there until then (`Steward::tell_files_sent`).
    pub files_untold: bool,
}

/// Before anything is saved: a brief every morning at 08:30, changed or turned off on the briefs
/// page; the rest is filled in when the steward is set up.
impl Default for Settings {
    fn default() -> Self {
        Settings {
            name: String::new(),
            api: ApiKind::default(),
            base_url: String::new(),
            model: String::new(),
            thinking: ThinkingLevel::default(),
            consented_at: None,
            brief_on: true,
            brief_at: DayMinute(8 * 60 + 30),
            brief_push: false,
            push_to: None,
            organize_minutes: 30,
            revisit_at: DayMinute(3 * 60),
            key_version: String::new(),
            auto_dispatch: Default::default(),
            me: vec![],
            wiki_remote: None,
            about_you: true,
            sessions_untold: false,
            chats_untold: false,
            files_untold: false,
        }
    }
}

/// Where the conversation goes and how the model is asked: an agent started with another is not used
/// again. The key by its version, which every save of one renews.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ModelAsked {
    api: ApiKind,
    endpoint: String,
    model: String,
    key_version: String,
    thinking: ThinkingLevel,
}

impl Settings {
    /// The longest name the person may give the steward, in characters.
    const NAME_MAX: usize = 20;
    /// The minutes the person can choose between organizing wakes, half an hour the default. A
    /// wake with nothing new calls no model.
    pub const ORGANIZE_CHOICES: [u32; 9] = [15, 30, 60, 120, 240, 360, 480, 720, 1440];

    /// The times the nightly revisit can be at: each hour of the day.
    pub fn revisit_choices() -> impl Iterator<Item = DayMinute> {
        (0..24).map(|h| DayMinute(h * 60))
    }

    /// Where requests go: the base URL saved, else the provider's own (as the sidecar picks it).
    pub fn endpoint(&self) -> &str {
        match self.base_url.as_str() {
            "" => self.api.default_url(),
            url => url,
        }
    }

    /// Where the conversation goes and how the model is asked, as these settings say.
    pub(crate) fn model_asked(&self) -> ModelAsked {
        ModelAsked {
            api: self.api,
            endpoint: self.endpoint().to_string(),
            model: self.model.clone(),
            key_version: self.key_version.clone(),
            thinking: self.thinking,
        }
    }

    /// The steward's name, as the sidebar, its pages and its prompt say it: the person's, or
    /// Janus.
    pub fn name(&self) -> &str {
        if self.name.is_empty() { "Janus" } else { &self.name }
    }

    /// Whether what it hands off to project `id` goes without the person's go. A temporary chat
    /// (no project) always waits for it.
    pub fn auto_dispatches(&self, id: &str) -> bool {
        self.auto_dispatch.contains(id)
    }
}

impl AppSetting for Settings {
    const KIND: ConfigKind = ConfigKind::Steward;
}

/// A directory of session records (an absolute path, `~` already resolved) and the agent whose
/// they are; each agent's files are read differently.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Records {
    pub of: janus_agents::kinds::AgentKind,
    pub path: String,
}

/// A source the person turned on: one row of `ConfigKind::StewardSource`. What it reads is
/// one of four kinds, each with its own fields (`Reads`); stored flat, as it always was
/// (`SourceRow`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(try_from = "SourceRow", into = "SourceRow")]
pub struct Source {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub reads: Reads,
    pub created_at: i64,
}

/// What a source reads, by kind.
#[derive(Clone, Debug)]
pub enum Reads {
    /// A folder's files (`path`, absolute), and how often the steward proposes tidying it.
    Folder { path: String, tidy: TidyEvery },
    /// The Janus conversations it reads, listed before its record directories.
    Sessions { janus: Vec<JanusRecords>, records: Vec<Records> },
    /// Notification Center's database (`path`), and the bundle ids of the apps it collects: an
    /// app not listed is not read, and none listed reads none.
    Notifications { path: String, apps: Vec<String> },
    /// A connector's server, how it signs in and what it reads.
    Connector(connectors::Connector),
}

/// A source as stored: every kind's fields side by side, the other kinds' empty.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceRow {
    id: String,
    kind: SourceKind,
    name: String,
    enabled: bool,
    path: String,
    records: Vec<Records>,
    janus: Vec<JanusRecords>,
    apps: Vec<String>,
    connector: Option<connectors::Connector>,
    tidy: TidyEvery,
    created_at: i64,
}

impl TryFrom<SourceRow> for Source {
    type Error = String;
    fn try_from(r: SourceRow) -> std::result::Result<Source, String> {
        let reads = match r.kind {
            SourceKind::Folder => Reads::Folder { path: r.path, tidy: r.tidy },
            SourceKind::Sessions => Reads::Sessions { janus: r.janus, records: r.records },
            SourceKind::Notifications => Reads::Notifications { path: r.path, apps: r.apps },
            SourceKind::Connector => Reads::Connector(r.connector.ok_or("a connector source with no connector")?),
        };
        Ok(Source { id: r.id, name: r.name, enabled: r.enabled, reads, created_at: r.created_at })
    }
}

impl From<Source> for SourceRow {
    fn from(s: Source) -> SourceRow {
        let kind = s.kind();
        let mut r = SourceRow {
            id: s.id,
            kind,
            name: s.name,
            enabled: s.enabled,
            path: String::new(),
            records: vec![],
            janus: vec![],
            apps: vec![],
            connector: None,
            tidy: TidyEvery::Off,
            created_at: s.created_at,
        };
        match s.reads {
            Reads::Folder { path, tidy } => (r.path, r.tidy) = (path, tidy),
            Reads::Sessions { janus, records } => (r.janus, r.records) = (janus, records),
            Reads::Notifications { path, apps } => (r.path, r.apps) = (path, apps),
            Reads::Connector(c) => r.connector = Some(c),
        }
        r
    }
}

impl Setting for Source {
    const KIND: ConfigKind = ConfigKind::StewardSource;
    fn id(&self) -> &str {
        &self.id
    }
}

impl Source {
    /// Its kind, as `reads` is.
    pub fn kind(&self) -> SourceKind {
        match self.reads {
            Reads::Folder { .. } => SourceKind::Folder,
            Reads::Sessions { .. } => SourceKind::Sessions,
            Reads::Notifications { .. } => SourceKind::Notifications,
            Reads::Connector(_) => SourceKind::Connector,
        }
    }

    /// A connected account's connector; none for the other kinds.
    pub fn connector(&self) -> Option<&connectors::Connector> {
        match &self.reads {
            Reads::Connector(c) => Some(c),
            _ => None,
        }
    }

    /// Whether an item's title is of the original, as its text is: an account's is written by the
    /// agent that collected it (`connectors::collect`); every other source, an app on this Mac
    /// among them, is read by rule.
    pub(crate) fn titles_are_original(&self) -> bool {
        self.connector().is_none_or(|c| c.way == connectors::Way::Apple)
    }

    /// `connector`, to change.
    pub fn connector_mut(&mut self) -> Option<&mut connectors::Connector> {
        match &mut self.reads {
            Reads::Connector(c) => Some(c),
            _ => None,
        }
    }

    /// A folder source's directory; none for the other kinds.
    pub fn folder(&self) -> Option<&str> {
        match &self.reads {
            Reads::Folder { path, .. } => Some(path),
            _ => None,
        }
    }

    /// How often a folder source is tidied; `Off` for the other kinds.
    pub fn tidy(&self) -> TidyEvery {
        match self.reads {
            Reads::Folder { tidy, .. } => tidy,
            _ => TidyEvery::Off,
        }
    }

    /// What it is called in `l`: the name the person gave it, else its kind's (a folder's own
    /// name, the service of a connected account). The kind's name is never stored, so it follows
    /// the language.
    pub fn label(&self, l: janus_base::lang::Lang) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        match &self.reads {
            Reads::Folder { path, .. } => {
                std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            }
            Reads::Sessions { .. } => janus_base::tr!(l, "Agent 会话", "Agent sessions"),
            Reads::Notifications { .. } => janus_base::tr!(l, "系统通知", "Notifications"),
            Reads::Connector(c) => c.preset.name(l),
        }
    }

    /// The apps it collects, but those over a red line. None should be there (version 61 took
    /// them out, and a change that names one is refused); this keeps them unread even so, as
    /// defense in depth.
    pub(crate) fn collected_apps(&self) -> impl Iterator<Item = &str> {
        let apps = match &self.reads {
            Reads::Notifications { apps, .. } => apps.as_slice(),
            _ => &[],
        };
        apps.iter().map(String::as_str).filter(|a| !sources::notifications::over_red_line(a))
    }
}

/// Remove a file or a directory the steward keeps (a key, a sign-in, what the person sent): that
/// it is gone already is fine, that it could not be removed is an error, so the person is never
/// told a secret is gone while it is still there.
pub(crate) fn remove_kept(path: &std::path::Path) -> Result<()> {
    let removed =
        if path.is_dir() { janus_base::sys::remove_dir_all(path) } else { janus_base::sys::remove_file(path) };
    match removed {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("删不掉 {}，再试一次", path.display()))
        }
        _ => Ok(()),
    }
}

/// What went wrong in a wake, and when.
#[derive(Clone, Debug)]
pub(crate) struct Failure {
    pub at: i64,
    /// Worded when shown (`Steward::failed_problem`), in the language of then.
    pub error: Arc<anyhow::Error>,
}

/// What the steward is doing now and how each source's last collection went: kept in memory,
/// since a restart ends both.
#[derive(Default)]
pub struct StewardState {
    /// Held through a background wake (`work::Job`): one at a time, beside the conversation.
    pub(crate) busy: tokio::sync::Mutex<()>,
    /// The conversation's agent, which stays, and the messages waiting for it (`conversation`).
    pub(crate) talking: agent::conversation::Talking,
    /// What the conversation's agent and the background are at.
    pub(crate) doing: Mutex<agent::work::Doing>,
    /// How installing the sidecar went (`sidecar`).
    pub(crate) install: Mutex<sidecar::Install>,
    /// Held through an install of the sidecar: one at a time, the others waiting for it.
    pub(crate) installer: Mutex<()>,
    /// The thinking levels the model takes, as the sidecar says (`sidecar::levels`).
    pub(crate) levels: Mutex<sidecar::levels::ModelLevels>,
    /// What last went wrong in each kind of wake, and when, until the next of its kind goes
    /// well.
    pub(crate) failure: Mutex<HashMap<agent::work::Job, Failure>>,
    /// The background's jobs, one at a time (`agent::back`).
    pub(crate) back: agent::back::Back,
    /// Whether the copies named with their kind were folded back since the service started
    /// (`fold_kind_copies`): once, at the first minute's check.
    pub(crate) kind_copies_folded: std::sync::atomic::AtomicBool,
    /// Whether the brief was asked for and is not answered yet: a second (the person's "write
    /// now", or the minute's check) is not asked.
    /// Held by the ask in the conversation's line (`briefs`).
    pub(crate) briefing: held::Flag,
    /// Whether a collection the person asked for (「现在收一遍」) is under way: a second is
    /// refused, and the page says so until it is done.
    pub(crate) collecting_now: held::Flag,
    /// How each source's last collection went, by source id, and what went wrong: a connector's
    /// times are on record too (`Steward::collected`), its error is not.
    pub(crate) collected: Mutex<HashMap<String, sources::Collected>>,
    /// The sources being collected: the minute's collection, the person's "look now" and a
    /// connected account's collection never read the same source at once, and a change of a
    /// source waits for the collection under way.
    pub(crate) sources: held::SourceLock,
    /// The agent sessions kept whole, and the read of them under way (`sessions`).
    pub(crate) sessions: sessions::Sessions,
    /// Held while a tool the agent called does its work (`tools`), and while the settings or a
    /// source are read, changed and written back (saving, consenting, forgetting): a tool writes
    /// all it writes (the thing and its log line) before a withdrawal, or finds the consent gone
    /// and writes nothing, even when its wake was stopped too late to stop the tool; and one
    /// change never writes back what another (a withdrawn consent, an app no longer read) replaced.
    pub(crate) acting: Mutex<()>,
    /// The chat channels' binding and receiving (`channels`).
    pub(crate) channels: channels::ChannelsState,
    /// Held while the wiki's files and history are written, by the steward, the person's
    /// routes, or the minute's commit of what they wrote elsewhere: one change at a time.
    pub(crate) wiki: Mutex<()>,
    /// How keeping the wiki in sync with the person's Git repository goes (`wiki::remote`).
    pub(crate) wiki_sync: wiki::remote::WikiSync,
    /// Held while a goal is handed off or a draft is decided, from the check to the record: a
    /// draft sent and declined at once, or a follow-up sent twice, does one of them.
    pub(crate) dispatching: Mutex<()>,
    /// The last follow-ups ignored or deleted, to take back (`settling`): none after a restart.
    pub(crate) settled: Mutex<settling::Settled>,
    /// The night (its revisit time) found to have nothing to revisit: git is not asked again.
    pub(crate) revisit_needless: Mutex<Option<i64>>,
    /// Up to when what came in was found to hold nothing for each routine by items, by its number:
    /// the minute's check does not read it again. Worked out anew after a restart.
    pub(crate) routines_needless: Mutex<HashMap<i64, i64>>,
    /// Each ends the routine under way: it was paused or deleted.
    pub(crate) routine_stops: agent::stops::Stops,
    /// The connectors' sign-ins under way and what they keep between their requests.
    pub(crate) connectors: connectors::ConnectorState,
    /// Held while a plan is run or undone: one change of the person's folders at a time.
    pub(crate) tidying: Mutex<()>,
    /// The library's MCP servers the conversation's agent started (`agent::library`), stopped
    /// when idle or with the conversation.
    pub(crate) router: std::sync::Arc<janus_session::router::McpRouter>,
}

/// What the steward asks of the parts beside it, each through its port, wired by the composition
/// root.
pub struct StewardPorts {
    /// Goal runs: what it dispatches and what they deliver.
    pub runs: Arc<dyn janus_ports::GoalRuns>,
    /// Chats and Loops: the chats it opens, the Loops it looks at and wakes.
    pub solos: Arc<dyn janus_ports::SoloStarts>,
    /// What the records ask of the person, their states, the inbox and actions on them.
    pub records: Arc<dyn janus_ports::Records>,
    /// What a record's view shows.
    pub views: Arc<dyn janus_ports::RecordViews>,
    /// What a consolidation kept of the person's corrections.
    pub memory: Arc<dyn janus_ports::ProjectMemory>,
    /// The work it handed out and what records ask, as cards of its conversation.
    pub shown: Arc<dyn janus_ports::WorkShown>,
}

/// The steward: what it is doing (`StewardState`), its clock and outside services
/// (`StewardConfig`), over the agents, the library and the session layer, and the ports to the
/// parts beside it.
pub struct Steward {
    /// What every part shares: the database, where Janus lives, the broadcasts, the listeners.
    pub k: Arc<janus_kernel::Kernel>,
    /// The agents a draft or a chat is had with.
    pub agents: Arc<janus_agents::Agents>,
    /// The resources, the employees, the team presets and the projects.
    pub library: Arc<janus_library::Library>,
    /// The session layer: the library's MCP router, the runs' and chats' sessions.
    pub sessions: Arc<janus_session::Sessions>,
    /// Its clock and where its outside services are.
    pub cfg: StewardConfig,
    /// What it is doing and how its sources last went.
    pub state: StewardState,
    /// What it asks of the parts beside it.
    pub(crate) ports: StewardPorts,
    /// The `Arc` it lives in, for work it starts in the background.
    pub(crate) me: std::sync::Weak<Steward>,
}

impl Steward {
    /// The steward over the agents, the library and the session layer, nothing under way yet.
    pub fn new(
        sessions: Arc<janus_session::Sessions>,
        agents: Arc<janus_agents::Agents>,
        library: Arc<janus_library::Library>,
        cfg: StewardConfig,
        ports: StewardPorts,
    ) -> Arc<Steward> {
        Arc::new_cyclic(|me| Steward {
            k: sessions.k.clone(),
            agents,
            library,
            sessions,
            cfg,
            state: StewardState::default(),
            ports,
            me: me.clone(),
        })
    }
}

/// A minute of the day, 0 to 1439: how settings keep a time of day. Asked and shown as `HH:MM`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct DayMinute(u16);

impl DayMinute {
    /// The minute `HH:MM` names.
    pub fn parse(at: &str) -> Option<DayMinute> {
        let (h, m) = at.split_once(':')?;
        let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
        (h < 24 && m < 60).then_some(DayMinute(h * 60 + m))
    }

    pub fn get(self) -> i64 {
        i64::from(self.0)
    }

    /// As a clock shows it, `HH:MM`.
    pub fn text(self) -> String {
        janus_base::text::hh_mm(self.get())
    }
}

impl TryFrom<u16> for DayMinute {
    type Error = String;
    fn try_from(m: u16) -> Result<DayMinute, String> {
        if m < 24 * 60 { Ok(DayMinute(m)) } else { Err(format!("一天没有第 {m} 分钟")) }
    }
}

impl From<DayMinute> for u16 {
    fn from(m: DayMinute) -> u16 {
        m.0
    }
}

/// What `PUT /api/steward/settings` changes: each field given, the others stay. `auto_dispatch`
/// maps project ids to whether work handed off there goes without the person's go, the ones named
/// changed; an empty `key` removes it.
/// A field that is no setting is refused, so nobody is told a switch Janus no longer has is off.
/// No `Debug`: it may carry the key.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsAsk {
    pub name: Option<String>,
    pub api: Option<ApiKind>,
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub thinking: Option<ThinkingLevel>,
    pub brief_on: Option<bool>,
    /// `HH:MM`.
    pub brief_at: Option<String>,
    pub brief_push: Option<bool>,
    pub push_to: Option<ChannelKind>,
    pub organize_minutes: Option<u32>,
    /// `HH:00`.
    pub revisit_at: Option<String>,
    pub about_you: Option<bool>,
    #[serde(default)]
    pub auto_dispatch: std::collections::BTreeMap<String, bool>,
    pub key: Option<String>,
}

/// The person accepts (`true`) or withdraws their consent (`POST /api/steward/consent`).
#[derive(Deserialize)]
pub struct ConsentAsk {
    pub agree: bool,
}

/// Hears when a goal run the steward dispatched changes or goes, and when a project does: its view
/// lists how each run stands and every project's switch, so it changes too. A consolidation delivered may leave a follow-up
/// (`note_consolidation_follow_up`, in the background), and one undone takes it back.
impl Listener for Steward {
    fn heard(&self, what: Happened<'_>) {
        let Some(app) = self.me.upgrade() else { return };
        let shows_differently = match what {
            Happened::Status { id, owner: LogOwner::Solo, status: RecordStatus::Delivered } => {
                let consolidation = app
                    .k
                    .db
                    .record(id)
                    .ok()
                    .flatten()
                    .is_some_and(|r| r.kind == RecordKind::Solo(SoloKind::Consolidation));
                if let (true, Ok(rt)) = (consolidation, tokio::runtime::Handle::try_current()) {
                    let (me, id) = (app.clone(), id.to_string());
                    rt.spawn_blocking(move || {
                        janus_base::config::logged(
                            me.note_consolidation_follow_up(&id),
                            "noting a consolidation's follow-up",
                        )
                    });
                }
                false
            }
            Happened::ConsolidationUndone(id) => {
                janus_base::config::logged(
                    app.consolidation_undone(id),
                    "taking back an undone consolidation's follow-up",
                );
                false
            }
            Happened::Status { id, owner: LogOwner::Run, .. } => {
                app.k.db.record(id).ok().flatten().is_some_and(|row| row.origin == RunOrigin::Steward)
            }
            Happened::Gone(row) => {
                janus_base::config::logged(app.forget_janus_session(&row.id), "forgetting a deleted record's session");
                row.origin == RunOrigin::Steward
            }
            // Its view names every project: one made, renamed or removed shows there.
            Happened::ProjectSaved(_) => true,
            Happened::ProjectGone(id) => {
                app.forget_project(id);
                true
            }
            // A library item changed or went: its server stops, and runs as it is now next time.
            Happened::ItemChanged(id) => {
                app.state.router.stop_item(id);
                false
            }
            _ => false,
        };
        if shows_differently {
            app.steward_changed();
        }
    }
}

impl Steward {
    /// The steward's settings; the defaults until the person saves some. A row that cannot be
    /// read is an error, not the defaults.
    pub fn steward_settings(&self) -> Result<Settings> {
        self.k.db.app_setting::<Settings>()
    }

    /// Whether a key for the model is saved.
    fn steward_key_set(&self) -> bool {
        self.k.cfg.layout.steward_key().exists()
    }

    /// The key for the model saved with settings `s`, read when a session starts; never returned
    /// by any route. A key of another version (saved since `s` was read) is not used.
    fn steward_key(&self, s: &Settings) -> Result<String> {
        /// `key.json` as it is written with the settings.
        #[derive(Deserialize)]
        struct KeyFile {
            key: String,
            version: String,
        }
        let text = std::fs::read_to_string(self.k.cfg.layout.steward_key()).context("还没有填写模型的 API Key")?;
        let file: KeyFile = serde_json::from_str(&text).context("模型的 API Key 文件读不懂，重新填一次")?;
        if s.key_version.is_empty() || file.version != s.key_version {
            bail!("模型的 API Key 刚改过，和这次读到的设置对不上");
        }
        Ok(file.key)
    }

    /// Save the settings `ask` names; the others stay. Everything is checked before anything is
    /// written, and what a change sets off (briefs not sent, the conversation's agent started
    /// with the settings before) happens once it is saved. Read and written under `acting`, as the consent
    /// is: a save never writes back a consent withdrawn while it was under way.
    pub fn save_steward_settings(&self, ask: SettingsAsk) -> Result<Value> {
        let acting = self.state.acting.lock().unwrap();
        let before = self.steward_settings()?;
        let mut s = before.clone();
        if let Some(name) = &ask.name {
            let name = name.trim();
            if name.chars().count() > Settings::NAME_MAX {
                bail!("名字最多 {} 个字", Settings::NAME_MAX);
            }
            s.name = name.to_string();
        }
        if let Some(api) = ask.api {
            s.api = api;
        }
        if let Some(url) = &ask.base_url {
            let url = url.trim();
            if !url.is_empty() && !(url.starts_with("https://") || url.starts_with("http://")) {
                bail!("接口地址要以 https:// 或 http:// 开头");
            }
            s.base_url = url.trim_end_matches('/').to_string();
        }
        if let Some(model) = &ask.model {
            s.model = model.trim().to_string();
        }
        if let Some(level) = ask.thinking {
            if !self.model_takes(&s, level) {
                bail!("这个模型不支持「{}」这一级思考", level.label(janus_base::lang::Lang::Zh));
            }
            // From the next answer on: the conversation starts again with it.
            s.thinking = level;
        }
        if let Some(at) = &ask.brief_at {
            s.brief_at = DayMinute::parse(at.trim()).context("简报时间要写成 HH:MM，例如 08:30")?;
        }
        if let Some(on) = ask.brief_on {
            s.brief_on = on;
        }
        if let Some(on) = ask.brief_push {
            if on && !before.brief_push && self.k.db.channel_links()?.is_empty() {
                bail!("先在「聊天渠道」里连上一个，再让简报发过去");
            }
            s.brief_push = on;
        }
        if let Some(kind) = ask.push_to {
            if self.k.db.channel_link(kind)?.is_none() {
                bail!(janus_base::zh!("还没有连上{}，不能把主动提醒发到那里", kind.name(janus_base::lang::Lang::Zh)));
            }
            s.push_to = Some(kind);
        }
        if let Some(on) = ask.about_you {
            // From the next session on: the ones open keep what they started with.
            s.about_you = on;
        }
        if let Some(every) = ask.organize_minutes {
            if !Settings::ORGANIZE_CHOICES.contains(&every) {
                bail!("归纳间隔只能是 {:?} 分钟之一", Settings::ORGANIZE_CHOICES);
            }
            s.organize_minutes = every;
        }
        if let Some(at) = &ask.revisit_at {
            // From the next minute's check: a time already past today makes today's revisit due,
            // unless the wiki was revisited since then.
            s.revisit_at = DayMinute::parse(at.trim())
                .filter(|m| Settings::revisit_choices().any(|c| c == *m))
                .context("回看时间只能选整点，写成 HH:00，例如 03:00")?;
        }
        self.set_auto_dispatch(&mut s, &ask.auto_dispatch)?;
        self.save_steward_key(&mut s, ask.key.as_deref())?;
        // What the change sets off, now that it is saved.
        if s.model_asked() != before.model_asked() {
            self.renew_steward_agent();
        }
        if before.brief_push && !s.brief_push {
            // What waited to go is not sent.
            self.k.db.forget_unsent_briefs()?;
        }
        drop(acting);
        if before.push_to != s.push_to {
            self.push_there()?;
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Save settings `s`, with the key `key` when one is given (empty removes it). The key's file
    /// is written first, then the settings naming its version: in between, neither the settings
    /// read before nor those read after use it with the other's endpoint. Settings that could not
    /// be saved leave the key that was there.
    fn save_steward_key(&self, s: &mut Settings, key: Option<&str>) -> Result<()> {
        let file = self.k.cfg.layout.steward_key();
        let Some(key) = key.map(str::trim) else { return self.k.db.put_app_setting(s, now_ms()) };
        if key.is_empty() {
            remove_kept(&file)?;
            s.key_version = String::new();
            return self.k.db.put_app_setting(s, now_ms());
        }
        let was = std::fs::read(&file).ok();
        s.key_version = new_id("k");
        janus_agents::environment::write_secrets(&file, &json!({ "key": key, "version": s.key_version }))?;
        let saved = self.k.db.put_app_setting(s, now_ms());
        if saved.is_err() {
            let back = match was {
                Some(bytes) => janus_base::util::write_private(&file, &bytes),
                None => remove_kept(&file),
            };
            janus_base::config::logged(back, "steward key not put back");
        }
        saved
    }

    /// The person accepts (`agree: true`) or withdraws their consent to sending what the sources
    /// hold to the model. Withdrawing stops collecting and waking, disconnects the channels and ends the
    /// conversation's agent. What was collected stays until they remove it.
    pub fn steward_consent(&self, ask: ConsentAsk) -> Result<Value> {
        let forgotten = {
            let _acting = self.state.acting.lock().unwrap();
            let mut s = self.steward_settings()?;
            s.consented_at = ask.agree.then(now_ms);
            // What they agree to says that whole sessions are kept, and chats and runs read.
            s.sessions_untold &= !ask.agree;
            s.chats_untold &= !ask.agree;
            self.k.db.put_app_setting(&s, now_ms())?;
            if ask.agree { Ok(()) } else { self.forget_collected(None) }
        };
        if !ask.agree {
            // Each stops, whatever the ones before it came to.
            self.stop_back();
            let stopped = self.channels_stop();
            self.end_steward_conversation();
            forgotten.and(stopped)?;
        } else {
            // Not at its next turn: a source added before is read from now on.
            self.read_sessions_soon();
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Whether the steward may collect and wake: a model is configured and the person consented.
    // @project-doc docs/domains/20261202-steward.md#model
    pub(crate) fn steward_ready(&self, s: &Settings) -> bool {
        s.consented_at.is_some() && !s.model.is_empty() && self.steward_key_set()
    }

    /// The settings, once the steward is set up (`steward_ready`); else what the person is to do
    /// first.
    pub(crate) fn steward_set_up(&self) -> Result<Settings> {
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) {
            bail!("管家还没有设置好：先选模型、填密钥，并同意读取信息");
        }
        Ok(s)
    }

    /// Whether the steward is at something that Janus reopening would cut off, so an app update
    /// waits for it: an answer, a wake or the brief, a collection, a plan being run or undone, the
    /// wiki being written or synced. Being on, listening to a channel or having jobs in line is not.
    pub fn at_work(&self) -> bool {
        let st = &self.state;
        st.talking.answering()
            || st.doing.lock().unwrap().any()
            || self.k.auto.doing().iter().any(|w| w.side() == janus_kernel::auto::Side::Steward)
            || st.back.at_job()
            || st.collecting_now.is_up()
            || st.sources.any_held()
            || held::taken(&st.tidying)
            || held::taken(&st.wiki)
            || st.wiki_sync.one.try_lock().is_err()
    }

    /// Tell the app's global stream the steward changed; the app reads its view again.
    pub(crate) fn steward_changed(&self) {
        let _ = self.k.changes.send(Change::Steward);
    }

    /// Remove everything the steward keeps: settings, key, sources, items, agent sessions, the wiki
    /// (its files and history), follow-ups, routines, plans to tidy folders, messages and log, and the chat
    /// channels' connections (disconnected first). What a plan moved stays where it is. Its sidecar stays
    /// installed (it is cache). Not touched: `logs/steward.log`, and the backups made before an
    /// upgrade (`janus-migrations`), whole copies of the database that still hold all of it until
    /// newer ones push them out.
    pub fn forget_steward(&self) -> Result<Value> {
        {
            // All of it under `acting`, the consent withdrawn first: from then on no tool writes
            // and no channel's binding is kept (both check it), so nothing comes back once removed.
            let _acting = self.state.acting.lock().unwrap();
            let mut s = self.steward_settings()?;
            s.consented_at = None;
            self.k.db.put_app_setting(&s, now_ms())?;
            self.stop_back();
            let stopped = self.channels_stop();
            let forgotten = self.k.db.forget_steward();
            // Ended also when one of them failed: the consent is withdrawn already.
            self.end_steward_conversation();
            stopped.and(forgotten)?;
            // The messages waiting for its answer go unanswered, the brief's ask with them.
            self.drop_steward_line();
            self.state.connectors.clear();
            // What could not be removed is said, and removing again goes on from there.
            remove_kept(&self.k.cfg.layout.steward_key())?;
            remove_kept(&self.k.cfg.layout.steward_sources_secrets())?;
            remove_kept(&self.k.cfg.layout.steward_images())?;
            remove_kept(&self.k.cfg.layout.steward_files())?;
            remove_kept(&self.k.cfg.layout.steward_outgoing())?;
            self.forget_sessions()?;
            let _wiki = self.state.wiki.lock().unwrap();
            remove_kept(&self.k.cfg.layout.steward_wiki())?;
        }
        self.state.collected.lock().unwrap().clear();
        self.state.failure.lock().unwrap().clear();
        self.state.wiki_sync.forget();
        // Set up again, it starts afresh: the first look a month back, tonight's revisit.
        *self.state.revisit_needless.lock().unwrap() = None;
        self.state.routines_needless.lock().unwrap().clear();
        self.state.settled.lock().unwrap().clear();
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }
}
