//! Binding a channel's bot to the steward: one at a time in each channel, only in memory, until the
//! connection is kept (`Steward::bound`). The channel does its own steps (`Channel::bind`); what the
//! person sees and types on the way goes through its `Desk`.

use super::{ChannelKind, Creds, Told};
use crate::Steward;
use crate::store::channels::{ChannelLink, ChannelsDb};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use janus_base::util::{new_id, now_ms};
use janus_base::wire_enum;
use janus_base::zh;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;

/// How long binding may take where all there is to do is on the phone (`Way::within`).
pub(super) const BIND_LIMIT: Duration = Duration::from_secs(8 * 60);
/// The longest line the person fills in to connect.
const GIVEN_MAX: usize = 500;
/// The pause between two looks at what the person typed.
pub(crate) const BIND_STEP: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(1) };

wire_enum! {
    /// Where a binding stands, as the channel's page shows it.
    pub enum Step {
        /// Asking the channel for a code.
        Starting = "starting",
        /// The code is shown, waiting for the person to scan it.
        Scan = "scan",
        /// Scanned: waiting for the person to confirm on the phone (or for their number to be
        /// checked).
        Scanned = "scanned",
        /// The phone shows a number to type here.
        Code = "code",
        /// Someone answered: waiting for the person to say here that it is them.
        Confirm = "confirm",
    }
}

/// Where a binding stands, with what only that stage has.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stage {
    Starting,
    Scan,
    Scanned,
    /// Waiting for the person to type the number the phone shows; `wrong` when the last one
    /// was not it.
    Code {
        wrong: bool,
    },
    /// The number typed; shown as scanned.
    Typed(String),
    /// Waiting for the person to say here that the account `who` is theirs.
    Confirm {
        who: String,
    },
    /// They said so; shown as scanned.
    Confirmed,
}

impl Stage {
    /// As the page shows it.
    pub(super) fn step(&self) -> Step {
        match self {
            Stage::Starting => Step::Starting,
            Stage::Scan => Step::Scan,
            Stage::Scanned | Stage::Typed(_) | Stage::Confirmed => Step::Scanned,
            Stage::Code { .. } => Step::Code,
            Stage::Confirm { .. } => Step::Confirm,
        }
    }
}

/// What the person scans, opens or sends to answer a binding: whichever of them the channel has.
#[derive(Clone, Debug, Default)]
pub(crate) struct Code {
    /// What the app draws as a QR code.
    pub qr: Option<String>,
    /// An address that does the same when opened on this computer.
    pub link: Option<String>,
    /// Words to send the bot, for the person to copy.
    pub say: Option<String>,
}

/// What a request to connect carries: the way (`Way::id`, the channel's first when none), and what the
/// person filled in for it, by each line's key (`Input::key`).
#[derive(Default, Deserialize)]
pub struct ConnectAsk {
    #[serde(default)]
    way: Option<String>,
    #[serde(default)]
    given: HashMap<String, String>,
}

/// A binding under way.
#[derive(Clone, Debug)]
pub(super) struct Binding {
    /// Which binding this is (`ChannelsState::era`): a step of an older one changes nothing.
    era: u64,
    pub stage: Stage,
    pub code: Code,
    /// When the person accepted the page's words and clicked to connect.
    consented_at: i64,
}

#[cfg(test)]
impl Binding {
    /// One at `stage`, with nobody connecting behind it.
    pub fn at(stage: Stage) -> Binding {
        Binding { era: 0, stage, code: Code::default(), consented_at: 0 }
    }
}

/// A channel's binding, under one lock: one under way with its task, or how the last ended.
#[derive(Default)]
pub(super) enum Bind {
    #[default]
    Idle,
    Under {
        binding: Binding,
        task: Option<JoinHandle<()>>,
    },
    /// The last one ended without a connection, and why; until another starts or the person
    /// cancels.
    Failed(BindError),
}

impl Bind {
    /// The binding under way, when it is binding `era`.
    fn of(&mut self, era: u64) -> Option<&mut Binding> {
        match self {
            Bind::Under { binding, .. } if binding.era == era => Some(binding),
            _ => None,
        }
    }

    /// Stop the binding under way, if any, and forget how the last ended.
    pub(super) fn stop(&mut self) {
        if let Bind::Under { task: Some(t), .. } = self {
            t.abort();
        }
        *self = Bind::Idle;
    }

    #[cfg(test)]
    pub(super) fn era(&self) -> Option<u64> {
        match self {
            Bind::Under { binding, .. } => Some(binding.era),
            Bind::Idle | Bind::Failed(_) => None,
        }
    }
}

/// Why a binding ended without a connection.
#[derive(Clone)]
pub(crate) enum BindError {
    TimedOut,
    /// Something the channel knows what to say of.
    Told(Told),
    /// The channel could not be reached or answered something else; the words say what.
    Failed(String),
}

impl BindError {
    pub(crate) fn told(words: impl Fn(Lang) -> Problem + Send + Sync + 'static) -> BindError {
        BindError::Told(Arc::new(words))
    }
}

impl From<anyhow::Error> for BindError {
    fn from(e: anyhow::Error) -> BindError {
        BindError::Failed(format!("{e:#}"))
    }
}

/// What a channel's binding ends with: the bot and the person, to be kept as a connection.
pub(crate) struct Bound {
    pub bot_id: String,
    /// What the bot and the person are called there, for the page; empty when the channel does not say.
    pub bot_name: String,
    /// The one person listened to from now on.
    pub user_id: String,
    pub user_name: String,
    pub base_url: String,
    pub protocol: &'static str,
    pub token: String,
    /// Where receiving starts; empty for what comes from now on.
    pub cursor: String,
}

/// Where a channel's binding shows the person each step and takes what they type. Once another
/// binding took this one's place, what it shows goes nowhere.
pub(crate) struct Desk {
    app: Arc<Steward>,
    kind: ChannelKind,
    era: u64,
    /// What the person filled in for the way they chose (`Way::inputs`), by its key. Kept with the
    /// binding's task alone.
    given: HashMap<String, String>,
}

impl Desk {
    /// What the person filled in for `key`, trimmed; empty when the way they chose does not ask for it.
    pub(crate) fn given(&self, key: &str) -> &str {
        self.given.get(key).map_or("", String::as_str)
    }

    /// The language the person reads, for what is said to them on the way.
    pub(crate) fn language(&self) -> Lang {
        self.app.k.language()
    }

    /// The binding stands at `stage` now.
    pub(crate) fn show(&self, stage: Stage) {
        self.app.binding_set(self.kind, self.era, |b| b.stage = stage);
    }

    /// Show what the person answers with.
    pub(crate) fn show_code(&self, code: Code) {
        self.app.binding_set(self.kind, self.era, |b| {
            b.stage = Stage::Scan;
            b.code = code;
        });
    }

    /// The number the person typed, if the binding stands there.
    pub(crate) fn typed(&self) -> Option<String> {
        match self.app.binding_stage(self.kind, self.era) {
            Some(Stage::Typed(code)) => Some(code),
            _ => None,
        }
    }

    /// Have the person type the number their phone shows, and wait until they do; asked again, the last
    /// one was wrong.
    pub(crate) async fn ask_code(&self) {
        let wrong = self.typed().is_some();
        self.show(Stage::Code { wrong });
        while matches!(self.app.binding_stage(self.kind, self.era), Some(Stage::Code { .. })) {
            tokio::time::sleep(BIND_STEP).await;
        }
    }

    /// Show the person the account `who` that answered, and wait until they say it is theirs.
    pub(crate) async fn confirm(&self, who: String) {
        self.show(Stage::Confirm { who });
        while matches!(self.app.binding_stage(self.kind, self.era), Some(Stage::Confirm { .. })) {
            tokio::time::sleep(BIND_STEP).await;
        }
    }
}

impl Steward {
    /// The person read the page's words, filled in what the way they chose asks for and clicked to connect
    /// (`ask`): a new binding starts (in place of one under way), and when they consented is kept with the connection.
    // @project-doc docs/domains/20261206-steward_channels.md#channels
    pub fn channel_connect(self: &Arc<Self>, kind: ChannelKind, ask: ConnectAsk) -> Result<Value> {
        // Checked, started and its task kept under the binding's lock: a second click at once
        // replaces this one whole, and a confirmation being kept (`bound`) comes before or after.
        let mut bind = self.state.channels.of(kind).bind.lock().unwrap();
        let name = kind.name(Lang::Zh);
        if !self.steward_ready(&self.steward_settings()?) {
            bail!(zh!("先设置好管家（模型、密钥和同意读取信息），再连接{name}"));
        }
        if self.channel_creds(kind)?.is_some_and(|c| c.link.lapse.is_none()) {
            bail!(zh!("已经连着{name}了，要换一个账号先断开"));
        }
        let (within, given) = filled_in(kind, &ask)?;
        let era = self.state.channels.next_era();
        bind.stop();
        let app = self.clone();
        let task = tokio::spawn(async move {
            let ended = app.bind(kind, era, within, given).await;
            app.bind_ended(kind, era, ended.err());
        });
        let binding = Binding { era, stage: Stage::Starting, code: Code::default(), consented_at: now_ms() };
        *bind = Bind::Under { binding, task: Some(task) };
        drop(bind);
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person typed the number their phone shows; the binding takes it from there.
    pub fn channel_pin(&self, kind: ChannelKind, code: &str) -> Result<Value> {
        let code = code.trim();
        if code.is_empty() || code.len() > 12 || !code.chars().all(|c| c.is_ascii_digit()) {
            bail!(zh!("输入手机{}上显示的数字", kind.name(Lang::Zh)));
        }
        {
            let mut bind = self.state.channels.of(kind).bind.lock().unwrap();
            let Bind::Under { binding: b, .. } = &mut *bind else { bail!("现在不需要输入数字") };
            if !matches!(b.stage, Stage::Code { .. }) {
                bail!("现在不需要输入数字");
            }
            b.stage = Stage::Typed(code.to_string());
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person says the account that answered is theirs; the binding goes on.
    pub fn channel_confirm(&self, kind: ChannelKind) -> Result<Value> {
        {
            let mut bind = self.state.channels.of(kind).bind.lock().unwrap();
            match &mut *bind {
                Bind::Under { binding: b, .. } if matches!(b.stage, Stage::Confirm { .. }) => {
                    b.stage = Stage::Confirmed
                }
                _ => bail!("现在没有要确认的账号"),
            }
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Stop the binding under way in `kind`, if any.
    pub fn channel_cancel(&self, kind: ChannelKind) -> Result<Value> {
        self.state.channels.of(kind).bind.lock().unwrap().stop();
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Binding `era` ended, without a connection when `error`: unless another took its place.
    fn bind_ended(&self, kind: ChannelKind, era: u64, error: Option<BindError>) {
        let mut bind = self.state.channels.of(kind).bind.lock().unwrap();
        if bind.of(era).is_some() {
            *bind = error.map_or(Bind::Idle, Bind::Failed);
        }
        drop(bind);
        self.steward_changed();
    }

    /// Change binding `era`, unless another took its place.
    fn binding_set(&self, kind: ChannelKind, era: u64, f: impl FnOnce(&mut Binding)) {
        if let Some(b) = self.state.channels.of(kind).bind.lock().unwrap().of(era) {
            f(b);
        }
        self.steward_changed();
    }

    /// Binding `era`'s stage, if it is still the binding under way.
    fn binding_stage(&self, kind: ChannelKind, era: u64) -> Option<Stage> {
        self.state.channels.of(kind).bind.lock().unwrap().of(era).map(|b| b.stage.clone())
    }

    /// One binding, from the first step to the connection kept (or why there is none).
    async fn bind(
        self: &Arc<Self>,
        kind: ChannelKind,
        era: u64,
        within: Duration,
        given: HashMap<String, String>,
    ) -> Result<(), BindError> {
        let channel = self.channel(kind)?;
        let desk = Desk { app: self.clone(), kind, era, given };
        // Dropped once the time is up: what a wait still under way would say is too late.
        let bound = tokio::time::timeout(within, channel.bind(&desk)).await.map_err(|_| BindError::TimedOut)??;
        Ok(self.bound(kind, era, bound)?)
    }

    /// Binding `era` is confirmed: keep the token and the connection, and start receiving;
    /// unless the binding was cancelled or replaced, or the person withdrew their consent, by
    /// now. Decided and done under the binding's lock, so a cancel comes before or after whole.
    pub(super) fn bound(self: &Arc<Self>, kind: ChannelKind, era: u64, b: Bound) -> Result<()> {
        let mut bind = self.state.channels.of(kind).bind.lock().unwrap();
        let consented_at = bind.of(era).context("连接已经取消")?.consented_at;
        if !self.steward_ready(&self.steward_settings()?) {
            bail!("管家的同意已经撤回，不连接");
        }
        let link = ChannelLink {
            channel: kind,
            id: new_id("ch"),
            bot_id: b.bot_id,
            bot_name: b.bot_name,
            user_id: b.user_id,
            user_name: b.user_name,
            base_url: b.base_url,
            protocol: b.protocol.to_string(),
            consented_at,
            connected_at: now_ms(),
            cursor: b.cursor,
            last_in: None,
            lapse: None,
        };
        // The token names its connection: a row of another (a write that failed half way, or
        // an earlier connection of the same bot) reads as no connection, never as this one.
        janus_agents::environment::write_secrets(
            &self.secret_file(kind),
            &json!({ "link": link.id, "botId": link.bot_id, "botToken": b.token }),
        )?;
        self.k.db.put_channel_link(&link)?;
        *bind = Bind::Idle;
        kind.log(format!("管家连上了（协议 {}）", b.protocol));
        // Still under the binding's lock, so nothing comes between keeping it and receiving.
        self.start_receiving(Creds { link, token: b.token })?;
        drop(bind);
        // Apart: it waits for a tool at work, as nothing on the runtime may.
        let app = self.clone();
        tokio::task::spawn_blocking(move || {
            janus_base::config::logged(app.files_told(kind), "that files go through a chat app not noted as told");
        });
        // What waited for a connection that lapsed goes now: here, or where the person picked. Connected it is,
        // whatever comes of that.
        janus_base::config::logged(self.push_there(), "what waited not sent");
        Ok(())
    }
}

/// How long the way `ask` chose may take, and what it fills in for it, a line each of it asked for; what it says
/// beyond those is dropped.
fn filled_in(kind: ChannelKind, ask: &ConnectAsk) -> Result<(Duration, HashMap<String, String>)> {
    let mut ways = kind.words(Lang::Zh).ways.into_iter();
    let way = match &ask.way {
        Some(id) => ways.find(|w| w.id == id),
        None => ways.next(),
    };
    let way = way.with_context(|| zh!("{}没有这种连接方式", kind.name(Lang::Zh)))?;
    let mut given = HashMap::new();
    for input in way.inputs {
        let value = ask.given.get(input.key).map_or("", |v| v.trim());
        let value = if value.is_empty() { input.choices.first().map_or("", |(v, _)| v) } else { value };
        if value.is_empty() {
            bail!(zh!("先填上{}", input.label));
        }
        if value.len() > GIVEN_MAX {
            bail!(zh!("{}太长了，检查有没有贴错", input.label));
        }
        if !input.choices.is_empty() && input.choices.iter().all(|(v, _)| *v != value) {
            bail!(zh!("{}没有这一项", input.label));
        }
        given.insert(input.key.to_string(), value.to_string());
    }
    Ok((way.within, given))
}
