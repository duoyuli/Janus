//! The steward: one agent of the person's own, apart from teams and chats. Sources the
//! person turns on (a folder, the records of their Claude Code and Codex sessions, the
//! notifications of chosen apps) are collected into items in Janus's database; the steward reads
//! them through its tools, keeps what it learns about the person in their wiki (`wiki`: Markdown
//! files they can change themselves), writes a daily brief, answers in its conversation and keeps
//! the follow-ups the person can pass to a team (`follow_ups`).
//!
//! The agent is the pi SDK in a Node.js sidecar (`sidecar`), with the model, endpoint and key the
//! person configured; it runs one short session per wake (a brief, a message) and has no tools but
//! the steward's own (`tools`). What it may do is decided here, not in its prompt:
//!
//! - reading items and the wiki, and keeping the wiki, it just does (each change a commit, logged
//!   and undone by putting the page back), but what the person wrote there it only suggests
//!   changing;
//! - a follow-up it notes, changes or closes is done then reported, and can be taken back.
//!
//! It never changes the person's folders: it only reads them.
//!
//! Nothing here runs before the person has configured a model and accepted, in words, that what
//! the sources hold is sent to that model (`consented_at`).
// @project-doc docs/domains/20261202-steward.md#model

use crate::db::{ConfigKind, Setting};
use crate::orchestrator::{App, Change};
use crate::util::{new_id, now_ms};
use crate::wire::wire_enum;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Mutex;

mod bplist;
pub mod connectors;
mod follow_ups;
mod judge;
pub use judge::QUIET_TALK;
mod notices;
mod notifications;
mod privacy;
pub use privacy::{Builtin, NeverRule, RuleKind};
mod prompts;
mod review;
mod seen;
pub mod sidecar;
mod sources;
mod team_notes;
mod teams;
mod tools;
mod view;
pub mod weixin;
pub mod wiki;
pub mod work;

#[cfg(test)]
mod connector_tests;
#[cfg(test)]
mod judge_tests;
#[cfg(test)]
mod notice_tests;
#[cfg(test)]
mod tests;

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
        /// The Anthropic Messages API (`/messages`), or an endpoint compatible with it.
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
            ApiKind::Anthropic => "/messages",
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
    /// What a source collects from.
    pub enum SourceKind {
        /// A folder the person chose: its files.
        Folder = "folder",
        /// What the person said in Janus's own chats and team runs, and in the records Claude
        /// Code, Codex and Pi keep of their sessions.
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
    /// What the steward does with one app's notifications. Every app starts off; the person
    /// picks each one's tier.
    // @project-doc docs/domains/20261202-steward.md#notifications
    pub enum Tier {
        /// Not read: an app not listed in a source's `apps` is off.
        Off = "off",
        /// Kept as items for the brief and for answers; never judged on its own.
        Collect = "collect",
        /// Kept as items, and each new notification is judged: told to the person or let be. In
        /// the quiet hours it is held for the digest instead.
        Judge = "judge",
    }
}

wire_enum! {
    /// What the steward may do with one of the person's teams (a workspace). Every team starts
    /// off; the person turns each one on.
    // @project-doc docs/domains/20261202-steward.md#teams
    pub enum TeamAccess {
        /// Not seen: the steward does not know the team is there.
        Off = "off",
        /// It writes goals for the team; each goes once the person says so.
        Ask = "ask",
        /// A goal it writes from the person's message goes at once, unless that wake read words
        /// from outside (a notification, a file): then it waits like `Ask`.
        Auto = "auto",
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

impl Tier {
    /// Whether the app's new notifications are judged.
    pub fn judged(self) -> bool {
        self == Tier::Judge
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

    /// What of it is read, as its row says beside where it is kept.
    pub fn reads(self, l: crate::lang::Lang) -> String {
        match self {
            JanusRecords::Chats => crate::lang::tr!(l, "你在对话里发的消息", "What you sent in chats"),
            JanusRecords::Teams => {
                crate::lang::tr!(l, "团队的目标和你之后发的消息", "Team goals and what you sent after")
            }
        }
    }
}

/// The steward's settings: one row of `ConfigKind::Steward`. The key is not here: it is in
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
    /// When the person accepted that what the sources hold is sent to the model; none until then,
    /// and nothing is collected or sent before it.
    pub consented_at: Option<i64>,
    /// The local time of the daily brief, `HH:MM`; empty for none.
    pub brief_at: String,
    /// Whether each brief also goes to the person's WeChat, within WeChat's 24 hours.
    pub brief_weixin: bool,
    /// Every how many minutes it looks at what came in and keeps the wiki up to date (one of
    /// `Settings::ORGANIZE_CHOICES`); the nightly inspection is apart from it.
    pub organize_minutes: u32,
    /// Whether the notifications of apps in a judging tier are judged at all (主动提醒).
    pub proactive: bool,
    /// The quiet hours, `HH:MM` each in Janus's time zone: what comes in between is held for the
    /// digest instead of judged. The same time twice is none.
    pub quiet_from: String,
    pub quiet_to: String,
    /// The version of the key in `key.json`, written with it: a key read is used only with the
    /// settings that name its version, so a judgment never goes to one endpoint with the key
    /// saved for another. Empty for a key saved before versions.
    pub key_version: String,
    /// What it may do with each team, by workspace id; a workspace not listed is `Off`.
    pub teams: std::collections::BTreeMap<String, TeamAccess>,
    /// The built-in rules of what is never read that the person turned off (`privacy`); none
    /// listed, all are on.
    pub never_off: Vec<Builtin>,
    /// The person's own rules of what is never read.
    pub never: Vec<NeverRule>,
    /// Who else the person is (an address, a name), besides what their connected accounts say:
    /// what is theirs is told from what others said to them.
    pub me: Vec<String>,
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
            consented_at: None,
            brief_at: "08:30".into(),
            brief_weixin: false,
            organize_minutes: 30,
            proactive: true,
            quiet_from: "22:00".into(),
            quiet_to: "08:00".into(),
            key_version: String::new(),
            teams: Default::default(),
            never_off: vec![],
            never: vec![],
            me: vec![],
        }
    }
}

impl Settings {
    /// The longest name the person may give the steward, in characters.
    const NAME_MAX: usize = 20;
    /// The minutes the person can choose between organizing wakes, half an hour the default. A
    /// wake with nothing new calls no model.
    pub const ORGANIZE_CHOICES: [u32; 5] = [15, 30, 60, 120, 240];

    /// Where requests go: the base URL saved, else the provider's own (as the sidecar picks it).
    pub fn endpoint(&self) -> &str {
        match self.base_url.as_str() {
            "" => self.api.default_url(),
            url => url,
        }
    }

    /// The steward's name, as the sidebar, its pages and its prompt say it: the person's, or
    /// Janus.
    pub fn name(&self) -> &str {
        if self.name.is_empty() { "Janus" } else { &self.name }
    }

    /// What it may do with the team of workspace `id`.
    pub fn team(&self, id: &str) -> TeamAccess {
        self.teams.get(id).copied().unwrap_or(TeamAccess::Off)
    }

    /// Whether `minute` of the day falls in the quiet hours. Worked out each time from the local
    /// minute, so midnight, daylight saving and a new time zone need nothing kept.
    pub fn quiet_at(&self, minute: i64) -> bool {
        let (Some(from), Some(to)) = (work::brief_minute(&self.quiet_from), work::brief_minute(&self.quiet_to)) else {
            return false;
        };
        match from.cmp(&to) {
            std::cmp::Ordering::Equal => false,
            std::cmp::Ordering::Less => (from..to).contains(&minute),
            std::cmp::Ordering::Greater => minute >= from || minute < to,
        }
    }
}

impl Setting for Settings {
    const KIND: ConfigKind = ConfigKind::Steward;
    fn id(&self) -> &str {
        "steward"
    }
}

/// A directory of session records (an absolute path, `~` already resolved) and the agent whose
/// they are; each agent's files are read differently.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Records {
    pub of: crate::agents::Runtime,
    pub path: String,
}

/// A source the person turned on: one row of `ConfigKind::StewardSource`.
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
    /// A connector's server, how it signs in and what it reads; none for the other kinds.
    pub connector: Option<connectors::Connector>,
    pub created_at: i64,
}

impl Setting for Source {
    const KIND: ConfigKind = ConfigKind::StewardSource;
    fn id(&self) -> &str {
        &self.id
    }
}

impl Source {
    /// Its apps and their tiers, but those over a red line: never read, whatever tier they were
    /// given before the line was drawn.
    pub(crate) fn tiers(&self) -> impl Iterator<Item = &AppTier> {
        self.apps.iter().filter(|a| !notifications::over_red_line(&a.app))
    }

    /// Judge its apps' notifications only from `now` on: it was paused, or proactive judging was
    /// off, and what came meanwhile is old news.
    pub(crate) fn judge_from(&mut self, now: i64) {
        for a in &mut self.apps {
            a.since = now;
        }
    }
}

/// Remove a file or a directory the steward keeps (a key, a sign-in, what the person sent): that
/// it is gone already is fine, that it could not be removed is an error, so the person is never
/// told a secret is gone while it is still there.
pub(crate) fn remove_kept(path: &std::path::Path) -> Result<()> {
    let removed = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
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
    pub why: String,
}

/// What the steward is doing now and how each source's last collection went: kept in memory,
/// since a restart ends both.
#[derive(Default)]
pub struct StewardState {
    /// The work the steward's agent is at (`work::Job`), one at a time.
    pub(crate) busy: tokio::sync::Mutex<()>,
    pub(crate) doing: Mutex<Option<work::Job>>,
    /// The message the wake under way will write (its brief, or its reply): what it logs carries
    /// it as `by`, so the page can say what each brief and reply did.
    pub(crate) wake: Mutex<Option<String>>,
    /// How installing the sidecar went (`sidecar`).
    pub(crate) install: Mutex<sidecar::Install>,
    /// What last went wrong in each kind of wake, and when, until the next of its kind goes
    /// well: a failed judgment does not hold the brief back, and a brief that failed one day is
    /// written the next.
    pub(crate) failure: Mutex<HashMap<work::Job, Failure>>,
    /// The judgment under way, to stop when the person writes or the grant changes.
    pub(crate) judging: Mutex<Option<judge::Judging>>,
    /// How many of the person's messages are being answered: no judgment runs meanwhile.
    pub(crate) foreground: std::sync::atomic::AtomicUsize,
    /// When the app last said the person is writing to the steward.
    pub(crate) typing_at: Mutex<Option<i64>>,
    /// When it last began to look over what came in, for the interval: none since the service
    /// started or the interval changed, when the next look waits a whole interval. Where a look
    /// starts reading is the last look's log row (`Organized`), not this.
    pub(crate) organized: Mutex<Option<i64>>,
    /// Whether a brief is being written: a second (the person's "write now", or the minute's
    /// check) does not write another.
    pub(crate) briefing: std::sync::atomic::AtomicBool,
    /// How each source's last collection went, by source id.
    pub(crate) collected: Mutex<HashMap<String, sources::Collected>>,
    /// One lock a source, held while it is collected: the minute's collection and the person's
    /// "look now" never read the same source at once.
    pub(crate) collecting: Mutex<HashMap<String, std::sync::Arc<Mutex<()>>>>,
    /// Held while a tool the agent called does its work (`tools`), and while the settings or a
    /// source are read, changed and written back (saving, consenting, forgetting): a tool writes
    /// all it writes (the thing and its log line) before a withdrawal, or finds the consent gone
    /// and writes nothing, even when its wake was stopped too late to stop the tool; and one
    /// change never writes back what another (a withdrawn consent, a lower tier) replaced.
    pub(crate) acting: Mutex<()>,
    /// The WeChat connection's binding and receiving (`weixin`).
    pub(crate) weixin: weixin::WeixinState,
    /// The person's message the wake under way answers: only an answer to the person may pass a
    /// goal on to a team, and the goal carries their words (`teams`).
    pub(crate) answering: Mutex<Option<crate::db::Message>>,
    /// Whether the wake under way read words from outside (a notification, a file in a folder):
    /// a goal it writes after that only goes once the person says so (`teams`).
    pub(crate) outside: std::sync::atomic::AtomicBool,
    /// The items the wake under way read: the only ones it may cite in the wiki.
    pub(crate) read_items: Mutex<std::collections::HashSet<String>>,
    /// Held while the wiki's files and history are written, by the steward, the person's
    /// routes, or the minute's commit of what they wrote elsewhere: one change at a time.
    pub(crate) wiki: Mutex<()>,
    /// Held while a goal goes to a team or a draft is decided, from the check to the record: a
    /// draft sent and declined at once, or a follow-up sent twice, does one of them.
    pub(crate) delegating: Mutex<()>,
    /// Whether the look under way is the first, a month back: the pages it writes are not
    /// marked new to the person, or every page would be.
    pub(crate) first_look: std::sync::atomic::AtomicBool,
    /// When the last look over what came in ended; none since the service started.
    pub(crate) looked: Mutex<Option<i64>>,
    /// What the wake under way did to the wiki, a line each (pages changed, pages let be and
    /// why): what a look appends to `log.md`.
    pub(crate) wiki_lines: Mutex<Vec<String>>,
    /// The night (its 03:00) whose inspection was last looked into: done, not needed, or
    /// failed, it is not looked into again before the next night.
    pub(crate) inspect_checked: Mutex<Option<i64>>,
    /// The connectors' sign-ins under way and what they keep between their requests.
    pub(crate) connectors: connectors::ConnectorState,
}

impl App {
    /// The steward's settings; the defaults until the person saves some.
    pub fn steward_settings(&self) -> Result<Settings> {
        Ok(self.db.get::<Settings>("steward")?.unwrap_or_default())
    }

    /// Whether a key for the model is saved.
    fn steward_key_set(&self) -> bool {
        self.cfg.layout.steward_key().exists()
    }

    /// The key for the model saved with settings `s`, read when a session starts; never returned
    /// by any route. A key of another version (saved since `s` was read) is not used.
    fn steward_key(&self, s: &Settings) -> Result<String> {
        let text = std::fs::read_to_string(self.cfg.layout.steward_key()).context("还没有填写模型的 API Key")?;
        let v: Value = serde_json::from_str(&text)?;
        if v["version"].as_str().unwrap_or_default() != s.key_version {
            bail!("模型的 API Key 刚改过，和这次读到的设置对不上");
        }
        Ok(v["key"].as_str().unwrap_or_default().to_string())
    }

    /// Save the settings: `name`, `api`, `baseUrl`, `model`, `briefAt`, `briefWeixin`, `organizeMinutes`,
    /// `proactive`, `quietFrom`, `quietTo`, `teams` (workspace ids to what it may do there, the
    /// ones named changed) and `key` when given (an empty one removes it). Read and written under
    /// `acting`, as the consent is: a save never writes back a consent withdrawn while it was
    /// under way. A change to what may be sent where (the endpoint, model, key, proactive judging,
    /// a team's access) raises the grant: judgments claimed before it are refused.
    pub fn save_steward_settings(&self, body: &Value) -> Result<Value> {
        let acting = self.steward.acting.lock().unwrap();
        let before = self.steward_settings()?;
        let mut s = before.clone();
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
        if let Some(on) = body.get("briefWeixin").and_then(Value::as_bool) {
            if on && !before.brief_weixin && self.db.weixin_link()?.is_none() {
                bail!("先在「微信」页签连上微信，再让简报发到微信");
            }
            if !on {
                // What waited to go is not sent.
                self.db.forget_unsent_weixin_briefs()?;
            }
            s.brief_weixin = on;
        }
        if let Some(every) = body.get("organizeMinutes") {
            let every = every.as_u64().and_then(|n| u32::try_from(n).ok());
            match every.filter(|n| Settings::ORGANIZE_CHOICES.contains(n)) {
                Some(n) => s.organize_minutes = n,
                None => bail!("整理间隔只能是 {:?} 分钟之一", Settings::ORGANIZE_CHOICES),
            }
            // The next look is a whole interval from now; it reads from where the last one
            // stopped all the same.
            *self.steward.organized.lock().unwrap() = Some(now_ms());
        }
        if let Some(on) = body.get("proactive").and_then(Value::as_bool) {
            // Turned back on: what came while it was off is not judged. Before the settings
            // turn it on, so no collection in between makes events of it.
            if on && !before.proactive {
                let now = now_ms();
                for mut source in self.db.list::<Source>()?.into_iter().filter(|s| s.kind == SourceKind::Notifications)
                {
                    source.judge_from(now);
                    self.db.replace(&source, now)?;
                }
            }
            s.proactive = on;
        }
        for (field, value) in [("quietFrom", &mut s.quiet_from), ("quietTo", &mut s.quiet_to)] {
            if let Some(at) = body.get(field).and_then(Value::as_str) {
                if work::brief_minute(at.trim()).is_none() {
                    bail!("安静时段要写成 HH:MM，例如 22:00");
                }
                *value = at.trim().to_string();
            }
        }
        let teams_changed = match body.get("teams").and_then(Value::as_object) {
            Some(teams) => self.set_steward_teams(&mut s, teams)?,
            None => false,
        };
        let key = body.get("key").and_then(Value::as_str);
        if let Some(key) = key {
            let file = self.cfg.layout.steward_key();
            // The file first, then the settings naming its version: in between, neither the
            // settings read before nor those read after use it with the other's endpoint.
            if key.trim().is_empty() {
                remove_kept(&file)?;
                s.key_version = String::new();
            } else {
                s.key_version = new_id("k");
                crate::agents::write_secrets(&file, &json!({ "key": key.trim(), "version": s.key_version }))?;
            }
        }
        let granted = key.is_some()
            || teams_changed
            || (s.api, &s.base_url, &s.model, s.proactive)
                != (before.api, &before.base_url, &before.model, before.proactive);
        if granted {
            self.db.put_granted(&s, now_ms())?;
            self.stop_judging();
        } else {
            self.db.put(&s, now_ms())?;
        }
        drop(acting);
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person accepts (`agree: true`) or withdraws their consent to sending what the sources
    /// hold to the model. Withdrawing stops collecting and waking, disconnects WeChat and raises
    /// the grant: a judgment under way is refused its next request. What was collected stays
    /// until they remove it.
    pub fn steward_consent(&self, body: &Value) -> Result<Value> {
        let s = {
            let _acting = self.steward.acting.lock().unwrap();
            let mut s = self.steward_settings()?;
            s.consented_at = body["agree"].as_bool().unwrap_or(false).then(now_ms);
            self.db.put_granted(&s, now_ms())?;
            s
        };
        self.stop_judging();
        if s.consented_at.is_none() {
            self.weixin_stop()?;
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Whether the steward may collect and wake: a model is configured and the person consented.
    pub(crate) fn steward_ready(&self, s: &Settings) -> bool {
        s.consented_at.is_some() && !s.model.is_empty() && self.steward_key_set()
    }

    /// Tell the app's global stream the steward changed; the app reads its view again.
    pub(crate) fn steward_changed(&self) {
        let _ = self.changes.send(Change::Steward);
    }

    /// Remove everything the steward keeps: settings, key, sources, items, the wiki (its files
    /// and history), follow-ups, messages and log, and the WeChat connection
    /// (disconnected first). Its sidecar stays
    /// installed (it is cache).
    pub fn forget_steward(&self) -> Result<Value> {
        {
            // All of it under `acting`, the consent withdrawn first: from then on no tool writes
            // and no WeChat binding is kept (both check it), so nothing comes back once removed.
            let _acting = self.steward.acting.lock().unwrap();
            let mut s = self.steward_settings()?;
            s.consented_at = None;
            self.db.put_granted(&s, now_ms())?;
            self.weixin_stop()?;
            self.db.forget_steward()?;
            self.steward.connectors.clear();
            // What could not be removed is said, and removing again goes on from there.
            remove_kept(&self.cfg.layout.steward_key())?;
            remove_kept(&self.cfg.layout.steward_sources_secrets())?;
            remove_kept(&self.cfg.layout.steward_images())?;
            let _wiki = self.steward.wiki.lock().unwrap();
            remove_kept(&self.cfg.layout.steward_wiki())?;
        }
        self.steward.collected.lock().unwrap().clear();
        self.steward.failure.lock().unwrap().clear();
        // Set up again, it starts afresh: the first look a month back, tonight's inspection.
        *self.steward.organized.lock().unwrap() = None;
        *self.steward.looked.lock().unwrap() = None;
        *self.steward.inspect_checked.lock().unwrap() = None;
        self.stop_judging();
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }
}
