//! The steward in the chat apps the person already uses. They bind a bot of their own to the
//! steward in a channel (`ChannelKind`); from then on what they write to it is a message of the
//! steward's conversation, answered the one way every message is (`steward_ask`), and the answer goes
//! back where it was asked (`receive`). What goes without being asked for (a brief, what became of
//! a run) goes to one channel, which the person picks (`Steward::push_to`, `send`).
//!
//! Everything a channel has in common is here, once: binding one at a time (`bind`), listening only
//! to the person it is bound to, keeping each message once, the connection's number, the outbox,
//! parts of a long text, trying again and a connection that lapsed. A channel brings only its
//! protocol (`Channel`), what it can do (`Traits`) and its words (`Words`), in a folder of its own;
//! the shared code asks those and never which channel it is. A new one is a `ChannelKind`, a folder,
//! and its lines in `ChannelKind::traits` and `ChannelKind::open`.
//!
//! What a channel may do is what the conversation may do: the steward's own proposals are approved,
//! and its work undone or changed, only by the app's requests; a run's approval or form goes only
//! as the person's own reply says. A bot's token is a secret file (`Layout::steward_channel`); it,
//! what a reply goes by and what binding takes never go into the database's rows the view reads, a log
//! or a route's answer.

mod bind;
mod buttons;
mod feishu;
pub(crate) mod files;
pub(crate) mod give;
pub(crate) mod reading;
mod receive;
mod send;
mod telegram;
#[cfg(test)]
mod tests;
mod view;
pub(crate) mod wechat;

pub use bind::ConnectAsk;
pub(crate) use bind::{BindError, Bound, Code, Desk, Stage};
pub(crate) use buttons::{Button, Look, Press};
pub(crate) use files::{Attached, Taking, Unfetched};
pub(crate) use give::Giving;
pub(crate) use receive::{Batch, Incoming, Media, Part, Polled, ReplyTo, Unsent};

use crate::Steward;
use crate::config::StewardConfig;
use crate::store::channels::{ChannelKind, ChannelLink, ChannelsDb, Delivery, Lapse, OutboxKind};
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use janus_base::util::now_ms;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// A megabyte, as the channels count their limits.
pub(crate) const MB: u64 = 1024 * 1024;

/// How long what was not asked for waits to go, in any channel: older, it stays in the app only.
pub(crate) const WAITS_FOR: i64 = 24 * 3600 * 1000;

/// Before the words of a message the person passed on, which somebody else wrote, where the channel says
/// so. One with these before it typed by hand only does less.
pub(crate) const FORWARDED: &str = "[转发 / Forwarded]";

/// What a channel can do, as it says itself: what the shared code goes by.
pub(crate) struct Traits {
    /// Its name, as it stands in a sentence.
    pub name: fn(Lang) -> &'static str,
    /// How long after the person's latest message the channel takes what is sent to them (a reply goes
    /// by that message, `ReplyTo`); none when the bot may write whenever it likes.
    pub window: Option<i64>,
    /// The longest text sent as one message, as `measure` counts it.
    pub text_max: usize,
    /// What a character counts for in `text_max`.
    pub measure: fn(char) -> usize,
    /// Whether it shows Markdown: an answer and a brief go as they were written, not in plain words.
    pub markdown: bool,
    /// Whether a message can have buttons under it, and be changed once one was pressed
    /// (`Channel::edit`): what the person can answer with a click gets them (`buttons`).
    pub buttons: bool,
    /// How often "typing" is shown again while the steward thinks.
    pub typing_every: Duration,
    /// How long receiving stops once the channel says the token is no longer good, before one more
    /// try; none when such a token never comes back.
    pub lapse_retry: Option<i64>,
    /// How long one wait for new messages may take, until the channel says otherwise.
    pub long_poll: Duration,
    /// The largest file the channel lets a bot fetch, or Janus takes, in bytes.
    pub take_max: u64,
    /// The largest file it lets a bot send, or Janus sends, in bytes.
    pub give_max: u64,
    /// What the person gives a bot connected before Janus asked for it, to have it send files; none where a bot may
    /// from the start.
    pub permit: Option<fn(&ChannelLink, Lang) -> Permit>,
    pub words: fn(Lang) -> Words,
    /// What the person does at a stage of binding, with what it shows them: what to do, and a line under it.
    pub stage: fn(&Stage, &Code, Lang) -> (String, String),
}

/// A permission the person gives their bot on the channel's own site.
pub(crate) struct Permit {
    pub how: String,
    /// The page that gives it.
    pub url: String,
}

/// Something a channel has the person do, in whichever language they read.
pub(crate) type Told = Arc<dyn Fn(Lang) -> Problem + Send + Sync>;

/// A way to connect a channel: what the person does first, and the button that begins it.
pub(crate) struct Way {
    /// What a request to connect names it by (`ConnectAsk::way`).
    pub id: &'static str,
    /// What choosing it over the first is called, where a channel has several.
    pub name: String,
    /// How to come by what is filled in, a step a line.
    pub guide: Vec<String>,
    pub inputs: Vec<Input>,
    /// It says they read the page's words too.
    pub button: String,
    /// How long connecting this way may take, from the click to the confirmation.
    pub within: Duration,
}

/// A line the person fills in to connect.
pub(crate) struct Input {
    /// What the binding asks for it by (`Desk::given`).
    pub key: &'static str,
    pub label: String,
    pub placeholder: String,
    /// It lets who has it act as the bot: shown as dots, and never given back by a route.
    pub secret: bool,
    /// What may be picked, each by its value, the first unless they pick another; empty for a line to type.
    pub choices: Vec<(&'static str, String)>,
}

/// What the app says of a channel, in the person's language. The rest is the same for every channel (`view`).
pub(crate) struct Words {
    /// Before they connect: whose servers what they write and its answers go through, and how far that
    /// can be read there.
    pub servers: String,
    /// Before they connect: the one person listened to.
    pub only: String,
    /// How connecting goes, and what to have at hand.
    pub connect: String,
    /// The ways to connect, the plain one first.
    pub ways: Vec<Way>,
    /// The steps of binding, in order.
    pub steps: Vec<String>,
    /// What the code to scan is.
    pub qr_label: String,
    /// What opening the code's link on this computer is called (`Code::link`), and what the words to send are (`Code::say`).
    pub open_link: String,
    pub say_label: String,
    /// How a code the person types is taken, and its field's name.
    pub code_hint: String,
    pub code_placeholder: String,
    /// The account that answered is shown: what says it is theirs.
    pub confirm: String,
    /// The connection lapsed: why that may be, and what to do while it may come back by itself
    /// (`Traits::lapse_retry`) and once it stopped for good.
    pub lapsed: String,
    pub paused: String,
    pub stopped: String,
    /// What the person does to connect again, as a sentence goes on.
    pub reconnect: String,
    /// To a message with nothing in it that can be read or kept.
    pub not_text: String,
}

/// What a method of `Channel` gives back.
pub(crate) type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A channel's protocol, over connections started from here. Nothing here says a token, an
/// address with one in it, or what the person wrote, in an error or a log.
pub(crate) trait Channel: Send + Sync {
    /// Bind the steward to a bot of the person's, who is shown each step at `desk` and types there; it
    /// is dropped when that takes too long, or the person cancels.
    fn bind<'a>(&'a self, desk: &'a Desk) -> Later<'a, Result<Bound, BindError>>;

    /// New messages after `cursor`, waited for up to `wait`.
    fn poll<'a>(&'a self, c: &'a Creds, cursor: &'a str, wait: Duration) -> Later<'a, Polled>;

    /// Fetch a picture or a file of a message. Its error says which step failed.
    fn fetch<'a>(&'a self, c: &'a Creds, m: &'a Media, into: &'a mut Taking<'_>) -> Later<'a, Result<(), Unfetched>>;

    /// Send `part` to the person, in answer to `to`; `id` names it, the same on every try of it. What
    /// the channel calls the message sent, where it can be changed after.
    fn send<'a>(
        &'a self,
        c: &'a Creds,
        to: &'a ReplyTo,
        id: &'a str,
        part: &'a Part,
    ) -> Later<'a, Result<Option<String>, Unsent>>;

    /// Send the person `file`, in answer to `to`; `id` names it, the same on every try of it.
    fn give<'a>(
        &'a self,
        c: &'a Creds,
        to: &'a ReplyTo,
        id: &'a str,
        file: &'a Giving<'_>,
    ) -> Later<'a, Result<(), Unsent>>;

    /// Put `part` in place of the message `sent` (`Traits::buttons`).
    fn edit<'a>(&'a self, c: &'a Creds, sent: &'a str, part: &'a Part) -> Later<'a, Result<(), Unsent>>;

    /// Tell the person what came of a button they pressed (`Press::ack`), by the button, where the channel
    /// can. Failures do not matter: the message changes too.
    fn pressed<'a>(&'a self, c: &'a Creds, ack: &'a str, said: &'a str) -> Later<'a, ()>;

    /// What showing "typing" takes, if the channel gives it.
    fn typing_ticket<'a>(&'a self, c: &'a Creds, to: &'a ReplyTo) -> Later<'a, Option<String>>;

    /// Show the person that the bot is typing (`on`), or stop showing it. Failures do not matter.
    fn typing<'a>(&'a self, c: &'a Creds, ticket: &'a str, on: bool) -> Later<'a, ()>;

    /// Tell the channel that receiving starts (`on`) or stops; whether it took it.
    fn receiving<'a>(&'a self, c: &'a Creds, on: bool) -> Later<'a, bool>;
}

impl ChannelKind {
    /// What the channel can do and how it is called.
    pub(crate) fn traits(self) -> &'static Traits {
        match self {
            ChannelKind::Wechat => &wechat::TRAITS,
            ChannelKind::Telegram => &telegram::TRAITS,
            ChannelKind::Feishu => &feishu::TRAITS,
        }
    }

    /// The channel's protocol, to the address `cfg` gives.
    fn open(self, cfg: &StewardConfig) -> Result<Arc<dyn Channel>> {
        Ok(match self {
            ChannelKind::Wechat => Arc::new(wechat::ilink::Ilink::new(&cfg.wechat_url)?),
            ChannelKind::Telegram => Arc::new(telegram::Telegram::new(&cfg.telegram_url)?),
            ChannelKind::Feishu => Arc::new(feishu::Feishu::new(&cfg.feishu_url)?),
        })
    }

    pub(crate) fn name(self, l: Lang) -> &'static str {
        (self.traits().name)(l)
    }

    pub(crate) fn words(self, l: Lang) -> Words {
        (self.traits().words)(l)
    }

    /// Say `what` in the log, naming the channel.
    fn log(self, what: impl std::fmt::Display) {
        janus_base::config::log(format!("{}：{what}", self.name(Lang::Zh)));
    }
}

/// Receiving and answering for one connection.
struct Receiving {
    era: u64,
    poll: JoinHandle<()>,
    answer: JoinHandle<()>,
    /// Keeps the buttons sent there as what they ask about stands, where it has buttons.
    tend: Option<JoinHandle<()>>,
    /// What the answering takes, in order: the person's messages and what waits to go.
    tx: tokio::sync::mpsc::UnboundedSender<receive::Reply>,
}

impl Receiving {
    /// Nothing more comes in; the answers being written go on.
    fn stop_receiving(&self) {
        self.poll.abort();
        if let Some(t) = &self.tend {
            t.abort();
        }
    }
}

/// One channel's work under way.
#[derive(Default)]
struct One {
    bind: Mutex<bind::Bind>,
    /// Receiving and answering, while connected (`receive`).
    receiving: Mutex<Option<Receiving>>,
    /// Answers a plain disconnect let finish (`channel_disconnect`): withdrawing consent or
    /// forgetting the steward stops them too.
    finishing: Mutex<Vec<JoinHandle<()>>>,
    /// Whether telling the channel the last ended connection stopped is done: a new connection says
    /// it starts only after, so the two never arrive the other way round.
    stopping: Mutex<Option<watch::Receiver<bool>>>,
    channel: OnceLock<Arc<dyn Channel>>,
    /// Why nothing comes in although it is connected, until something does.
    trouble: Mutex<Option<Trouble>>,
    /// Of each message sent with buttons, how much of what it asks about it was last shown settled
    /// (`tend`); held while they are put right, so an older state never comes after a newer one.
    shown: tokio::sync::Mutex<HashMap<String, usize>>,
}

/// Why a connected channel receives nothing for now; it goes on trying.
#[derive(Clone)]
pub(super) enum Trouble {
    /// It cannot be reached; the words say how it went.
    Unreached(String),
    /// What the person has to put right first.
    Told(Told),
}

/// The channels' work under way, in `StewardState`. Of the locks of one, the binding's is taken
/// first, then the receiving one.
pub struct ChannelsState {
    /// Numbers each binding and each connection: whatever was started for an earlier one stops
    /// changing anything.
    era: AtomicU64,
    each: HashMap<ChannelKind, One>,
    /// What of the outbox is on its way this moment: it stays the channel's that sends it when what
    /// waits is given to another (`hand_over`), so nothing goes twice.
    going: Mutex<HashSet<String>>,
}

impl Default for ChannelsState {
    fn default() -> ChannelsState {
        ChannelsState {
            era: AtomicU64::default(),
            each: ChannelKind::ALL.iter().map(|k| (*k, One::default())).collect(),
            going: Mutex::default(),
        }
    }
}

impl ChannelsState {
    fn of(&self, kind: ChannelKind) -> &One {
        &self.each[&kind]
    }

    fn next_era(&self) -> u64 {
        self.era.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// The era of the binding under way in `kind`.
    #[cfg(test)]
    pub(crate) fn binding_era(&self, kind: ChannelKind) -> Option<u64> {
        self.of(kind).bind.lock().unwrap().era()
    }
}

/// What a connection needs to talk to its channel: the row and the bot's token.
#[derive(Clone)]
pub(crate) struct Creds {
    pub link: ChannelLink,
    pub token: String,
}

impl Steward {
    fn channel(&self, kind: ChannelKind) -> Result<Arc<dyn Channel>> {
        let one = self.state.channels.of(kind);
        if let Some(c) = one.channel.get() {
            return Ok(c.clone());
        }
        let c = kind.open(&self.cfg)?;
        Ok(one.channel.get_or_init(|| c).clone())
    }

    fn secret_file(&self, kind: ChannelKind) -> std::path::PathBuf {
        self.k.cfg.layout.steward_channel(kind.as_str())
    }

    /// The bound bot and its token, if the steward is connected to `kind`: the row and a
    /// secret file written for the same connection. A file that cannot be read is no connection.
    pub(crate) fn channel_creds(&self, kind: ChannelKind) -> Result<Option<Creds>> {
        let Some(link) = self.k.db.channel_link(kind)? else { return Ok(None) };
        let Ok(text) = std::fs::read_to_string(self.secret_file(kind)) else { return Ok(None) };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            kind.log("凭据文件读不懂，当作没有连接");
            return Ok(None);
        };
        let token = v["botToken"].as_str().unwrap_or_default().to_string();
        Ok((!token.is_empty() && v["link"] == link.id.as_str()).then_some(Creds { link, token }))
    }

    /// The channel that gets what was not asked for: the one the person picked, while it is
    /// connected and not lapsed for good; else the one connected first of those still good, else the
    /// first there is. None when no channel is connected.
    pub(crate) fn push_to(&self) -> Result<Option<ChannelKind>> {
        let links = self.k.db.channel_links()?;
        let good = |l: &&ChannelLink| l.lapse.is_none_or(|x| x.how == Lapse::Paused);
        let picked = self.steward_settings()?.push_to;
        let picked = links.iter().filter(good).find(|l| Some(l.channel) == picked);
        Ok(picked.or_else(|| links.iter().find(good)).or(links.first()).map(|l| l.channel))
    }

    /// `push_to`, for a line Janus writes about itself now: a connection that lapsed for good takes
    /// nothing; connected anew, this is old news.
    pub(crate) fn push_news_to(&self) -> Result<Option<ChannelKind>> {
        let Some(kind) = self.push_to()? else { return Ok(None) };
        let link = self.k.db.channel_link(kind)?;
        Ok(link.filter(|l| l.lapse.is_none_or(|x| x.how == Lapse::Paused)).map(|l| l.channel))
    }

    /// What was not asked for and waits goes to the channel that gets it now, which changed.
    pub(crate) fn push_there(&self) -> Result<()> {
        let Some(kind) = self.push_to()? else { return Ok(()) };
        self.hand_over(kind)?;
        self.queue_waiting(kind)
    }

    /// The person disconnects `kind`: nothing more is received or sent there, and the token and the
    /// connection are removed. An answer already being written is still kept in the
    /// conversation (it is not sent); what waited is not answered. The conversation stays. What was
    /// not asked for and waited goes to another channel connected, if any.
    pub fn channel_disconnect(self: &Arc<Self>, kind: ChannelKind) -> Result<Value> {
        self.channel_end(kind, false)?;
        {
            // Connected again, it is picked again or not.
            let _acting = self.state.acting.lock().unwrap();
            let mut s = self.steward_settings()?;
            if s.push_to == Some(kind) {
                s.push_to = None;
                self.k.db.put_app_setting(&s, now_ms())?;
            }
        }
        self.push_there()?;
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person withdraws their consent or forgets the steward: as `channel_disconnect`, in every
    /// channel, and an answer being written stops too. All are tried; the first that could not be is said.
    pub fn channels_stop(&self) -> Result<()> {
        ChannelKind::ALL.iter().map(|k| self.channel_end(*k, true)).fold(Ok(()), Result::and)
    }

    fn channel_end(&self, kind: ChannelKind, for_good: bool) -> Result<()> {
        let one = self.state.channels.of(kind);
        {
            // The whole of it under the binding's lock, then the receiving lock, taken in the
            // order a binding being kept (`bound`) takes them: one comes before the other
            // whole, and a connection started next finds everything here done.
            let mut bind = one.bind.lock().unwrap();
            bind.stop();
            let mut receiving = one.receiving.lock().unwrap();
            let creds = self.channel_creds(kind).unwrap_or_else(|e| {
                kind.log(format!("断开时读不到连接：{e:#}"));
                None
            });
            let mut finishing = one.finishing.lock().unwrap();
            finishing.retain(|t| !t.is_finished());
            if let Some(r) = receiving.take() {
                r.stop_receiving();
                finishing.push(r.answer);
            }
            *one.trouble.lock().unwrap() = None;
            if for_good {
                finishing.drain(..).for_each(|t| t.abort());
            }
            drop(finishing);
            // The token first: when it cannot be removed, the connection stays to disconnect again.
            remove_secret(kind, &self.secret_file(kind))?;
            self.k.db.drop_channel_link(kind)?;
            if !for_good && let Some(next) = self.push_to()? {
                self.hand_over(next)?;
            }
            self.nothing_more_goes(kind, OutboxKind::ALL, Delivery::Disconnected)?;
            if let Some(c) = creds
                && let (Ok(channel), Ok(rt)) = (self.channel(kind), tokio::runtime::Handle::try_current())
            {
                // After the stop of an earlier connection still on its way: waiting for this
                // one is waiting for every stop before it.
                let earlier = one.stopping.lock().unwrap().clone();
                let (done, stopping) = watch::channel(false);
                rt.spawn(async move {
                    stopped(earlier).await;
                    if !channel.receiving(&c, false).await {
                        kind.log("通知停止收消息没有成功");
                    }
                    done.send_replace(true);
                });
                *one.stopping.lock().unwrap() = Some(stopping);
            }
        }
        self.steward_changed();
        Ok(())
    }

    /// When the service starts: receive again in each channel the steward is connected to; what
    /// waited to go when it stopped (a brief, a run's note, an answer to the person's words)
    /// goes now, while the channel still takes it (`resume_channel`). A row without its token, or a
    /// token without its row, is removed; so are both when the consent is withdrawn (Janus stopped
    /// between withdrawing it and disconnecting).
    pub fn channels_resume(self: &Arc<Self>) -> Result<()> {
        let consented = self.steward_settings()?.consented_at.is_some();
        ChannelKind::ALL.iter().map(|k| self.channel_resume(*k, consented)).fold(Ok(()), Result::and)
    }

    fn channel_resume(self: &Arc<Self>, kind: ChannelKind, consented: bool) -> Result<()> {
        let creds = if consented { self.channel_creds(kind)? } else { None };
        if let Some(c) = creds {
            self.start_receiving(c)?;
            return self.resume_channel(kind);
        }
        self.nothing_more_goes(kind, &[OutboxKind::Answer], Delivery::Interrupted)?;
        if !consented {
            return self.channel_end(kind, true);
        }
        self.k.db.drop_channel_link(kind)?;
        remove_secret(kind, &self.secret_file(kind))
    }

    /// Receive and answer for connection `c` from now on, in place of any receiving under way
    /// (what waited for its answer there is not answered); unless `c` is no longer the
    /// connection kept, checked under the receiving lock a disconnect also takes.
    fn start_receiving(self: &Arc<Self>, c: Creds) -> Result<()> {
        let kind = c.link.channel;
        let channel = self.channel(kind)?;
        let mut receiving = self.state.channels.of(kind).receiving.lock().unwrap();
        if self.k.db.channel_link(kind)?.is_none_or(|l| l.id != c.link.id) {
            return Ok(());
        }
        let era = self.state.channels.next_era();
        let conn = Arc::new(receive::Conn { era, channel, creds: c });
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        // What waited on the connection replaced is settled before the new one receives.
        if let Some(old) = receiving.take() {
            old.stop_receiving();
            old.answer.abort();
            self.nothing_more_goes(kind, &[OutboxKind::Answer], Delivery::Disconnected)?;
        }
        let answer = tokio::spawn(self.clone().answer_channel(conn.clone(), rx));
        let tend = conn.traits().buttons.then(|| tokio::spawn(self.clone().tend_buttons(conn.clone())));
        let poll = tokio::spawn(self.clone().receive(conn, tx.clone()));
        *self.state.channels.of(kind).trouble.lock().unwrap() = None;
        *receiving = Some(Receiving { era, poll, answer, tend, tx });
        Ok(())
    }

    /// Whether connection `era` of `kind` is still the one receiving.
    fn channel_live(&self, kind: ChannelKind, era: u64) -> bool {
        self.state.channels.of(kind).receiving.lock().unwrap().as_ref().is_some_and(|r| r.era == era)
    }
}

/// Once telling a channel an ended connection stopped (`One::stopping`) is done, or its task
/// is gone: either way nothing more comes of it.
async fn stopped(stopping: Option<watch::Receiver<bool>>) {
    if let Some(mut s) = stopping {
        s.wait_for(|done| *done).await.ok();
    }
}

/// Remove the token's file; that it is gone is fine, that it could not be removed is said.
fn remove_secret(kind: ChannelKind, path: &Path) -> Result<()> {
    crate::remove_kept(path).with_context(|| janus_base::zh!("{}的凭据文件没删掉，再断开一次试试", kind.name(Lang::Zh)))
}
