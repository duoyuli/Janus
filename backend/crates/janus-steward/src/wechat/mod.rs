//! The steward over WeChat. The person scans a code to bind their own WeChat ClawBot to the
//! steward (Tencent's iLink Bot API, `ilink`); from then on what they write to the ClawBot is a
//! message of the steward's conversation, answered the one way every message is
//! (`steward_ask`), and the answer goes back to WeChat (`receive`).
//!
//! What it may do is what the conversation may do: only the person who scanned is listened to;
//! the steward's own proposals are approved, and its work undone or changed, only by the app's
//! requests; a run's approval or form goes only as the person's own reply says
//! (`answer_run`). Everything sent, the answers and what goes unasked (`brief`), goes within
//! WeChat's 24 hours. The bot token is a secret file (`Layout::steward_wechat`); it, the context
//! tokens and the confirmation number never go into the database's rows the view reads, a log or a
//! route's answer.

use crate::Settings;
use crate::Steward;
use crate::store::wechat::{Lapse, WechatDelivery, WechatLink};
use anyhow::{Context, Result, bail};
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_base::problem::{Problem, Target};
use janus_base::text::Clock;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_base::wire_enum;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinHandle;

mod brief;
pub(crate) mod ilink;
mod receive;
#[cfg(test)]
mod tests;

use crate::store::wechat::WechatDb;
use ilink::Ilink;
pub use ilink::PROTOCOL;

/// How long binding may take, from the first code to the confirmation.
const BIND_LIMIT: Duration = Duration::from_secs(8 * 60);
/// The pause between two polls of a binding's status, and while waiting for the person's number.
const BIND_STEP: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(1) };
/// How many codes one binding shows at most (the first and two new ones), as openclaw-weixin.
const CODES_MAX: u32 = 3;
/// WeChat takes replies to a message for this long after it was sent.
pub(crate) const REPLY_WINDOW: i64 = 24 * 3600 * 1000;

wire_enum! {
    /// Where a binding stands, as the WeChat tab shows it.
    pub enum Step {
        /// Asking iLink for a code.
        Starting = "starting",
        /// The code is shown, waiting for the person to scan it.
        Scan = "scan",
        /// Scanned: waiting for the person to confirm on the phone (or for their number to be
        /// checked).
        Scanned = "scanned",
        /// The phone shows a number to type here.
        Code = "code",
    }
}

/// Where a binding stands, with what only that stage has.
#[derive(Clone, Debug, PartialEq)]
enum Stage {
    Starting,
    Scan,
    Scanned,
    /// Waiting for the person to type the number the phone shows; `wrong` when the last one
    /// was not it.
    Code {
        wrong: bool,
    },
    /// The number typed; shown as scanned. It goes with every poll until iLink says something
    /// other than `wait`, as openclaw-weixin does: one answered `wait` did not take it.
    Typed(String),
}

impl Stage {
    /// As the tab shows it.
    fn step(&self) -> Step {
        match self {
            Stage::Starting => Step::Starting,
            Stage::Scan => Step::Scan,
            Stage::Scanned | Stage::Typed(_) => Step::Scanned,
            Stage::Code { .. } => Step::Code,
        }
    }
}

/// A binding under way: one at a time, only in memory.
#[derive(Clone, Debug)]
struct Binding {
    /// Which binding this is (`WechatState::era`): a step of an older one changes nothing.
    era: u64,
    stage: Stage,
    /// What the app draws as the QR code (`qrcode_img_content`).
    qr: String,
    /// When the person accepted the tab's words and clicked to connect.
    consented_at: i64,
}

/// The binding, under one lock: one under way with the task polling it, or how the last ended.
#[derive(Default)]
enum Bind {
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
    fn stop(&mut self) {
        if let Bind::Under { task: Some(t), .. } = self {
            t.abort();
        }
        *self = Bind::Idle;
    }
}

/// Why a binding ended without a connection.
#[derive(Clone, Debug, PartialEq)]
enum BindError {
    /// The code expired more times than it is renewed.
    Expired,
    /// The number was wrong too often.
    Blocked,
    /// iLink says the ClawBot is bound already and gives no new token.
    AlreadyBound,
    TimedOut,
    /// iLink could not be reached or answered something else; the words say what.
    Failed(String),
}

/// Receiving and answering for one connection.
struct Receiving {
    era: u64,
    poll: JoinHandle<()>,
    answer: JoinHandle<()>,
    /// What the answering takes, in order: the person's messages and the briefs to send.
    tx: tokio::sync::mpsc::UnboundedSender<receive::Reply>,
}

/// The WeChat connection's work under way, in `StewardState`.
#[derive(Default)]
pub struct WechatState {
    /// Numbers each binding and each connection: whatever was started for an earlier one stops
    /// changing anything.
    era: AtomicU64,
    bind: Mutex<Bind>,
    /// Receiving and answering, while connected (`receive`).
    receiving: Mutex<Option<Receiving>>,
    /// Answers a plain disconnect let finish (`wechat_disconnect`): withdrawing consent or
    /// forgetting the steward stops them too.
    finishing: Mutex<Vec<JoinHandle<()>>>,
    /// Whether telling iLink the last ended connection stopped (`notifystop`) is done: a new
    /// connection says it starts only after, so the two never arrive the other way round.
    stopping: Mutex<Option<watch::Receiver<bool>>>,
    ilink: OnceLock<Ilink>,
}

#[cfg(test)]
impl WechatState {
    /// The era of the binding under way.
    pub(crate) fn binding_era(&self) -> Option<u64> {
        match &*self.bind.lock().unwrap() {
            Bind::Under { binding, .. } => Some(binding.era),
            Bind::Idle | Bind::Failed(_) => None,
        }
    }
}

/// What a connection needs to talk to iLink: the row and the bot's token.
pub(crate) struct Creds {
    pub link: WechatLink,
    pub token: String,
}

impl Steward {
    fn ilink(&self) -> Result<Ilink> {
        if let Some(i) = self.state.wechat.ilink.get() {
            return Ok(i.clone());
        }
        let i = Ilink::new(&self.cfg.wechat_url)?;
        Ok(self.state.wechat.ilink.get_or_init(|| i).clone())
    }

    fn next_era(&self) -> u64 {
        self.state.wechat.era.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// The bound ClawBot and its token, if the steward is connected to WeChat: the row and a
    /// secret file written for the same connection. A file that cannot be read is no connection.
    pub(crate) fn wechat_creds(&self) -> Result<Option<Creds>> {
        let Some(link) = self.k.db.wechat_link()? else { return Ok(None) };
        let Ok(text) = std::fs::read_to_string(self.k.cfg.layout.steward_wechat()) else { return Ok(None) };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            janus_base::config::log("微信：凭据文件读不懂，当作没有连接");
            return Ok(None);
        };
        let token = v["botToken"].as_str().unwrap_or_default().to_string();
        Ok((!token.is_empty() && v["link"] == link.id.as_str()).then_some(Creds { link, token }))
    }

    /// The person read the tab's words and clicked to connect: a new binding starts (in place of
    /// one under way), and when they consented is kept with the connection.
    // @project-doc docs/domains/20261206-steward_wechat.md#wechat
    pub fn wechat_connect(self: &Arc<Self>) -> Result<Value> {
        // Checked, started and its task kept under the binding's lock: a second click at once
        // replaces this one whole, and a confirmation being kept (`bound`) comes before or after.
        let mut bind = self.state.wechat.bind.lock().unwrap();
        let s: Settings = self.steward_settings()?;
        if !self.steward_ready(&s) {
            bail!("先设置好管家（模型、密钥和同意读取信息），再连接微信");
        }
        if self.wechat_creds()?.is_some_and(|c| c.link.lapse.is_none()) {
            bail!("已经连着微信了，要换一个微信号先断开");
        }
        let era = self.next_era();
        bind.stop();
        let app = self.clone();
        let task = tokio::spawn(async move {
            let ended = app.bind(era).await;
            app.bind_ended(era, ended.err());
        });
        let binding = Binding { era, stage: Stage::Starting, qr: String::new(), consented_at: now_ms() };
        *bind = Bind::Under { binding, task: Some(task) };
        drop(bind);
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person typed the number their phone shows; it goes with the binding's next poll.
    pub fn wechat_pin(&self, code: &str) -> Result<Value> {
        let code = code.trim();
        if code.is_empty() || code.len() > 12 || !code.chars().all(|c| c.is_ascii_digit()) {
            bail!("输入手机微信上显示的数字");
        }
        {
            let mut bind = self.state.wechat.bind.lock().unwrap();
            let Bind::Under { binding: b, .. } = &mut *bind else { bail!("现在不需要输入数字") };
            if !matches!(b.stage, Stage::Code { .. }) {
                bail!("现在不需要输入数字");
            }
            b.stage = Stage::Typed(code.to_string());
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Stop the binding under way, if any.
    pub fn wechat_cancel(&self) -> Result<Value> {
        self.state.wechat.bind.lock().unwrap().stop();
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Binding `era` ended, without a connection when `error`: unless another took its place.
    fn bind_ended(&self, era: u64, error: Option<BindError>) {
        let mut bind = self.state.wechat.bind.lock().unwrap();
        if bind.of(era).is_some() {
            *bind = error.map_or(Bind::Idle, Bind::Failed);
        }
        drop(bind);
        self.steward_changed();
    }

    /// The person disconnects WeChat: nothing more is received or sent, and the token and the
    /// connection are removed. An answer already being written is still kept in the
    /// conversation (it is not sent); what waited is not answered. The conversation stays. WeChat
    /// itself then says 「暂无法连接 OpenClaw」 above the ClawBot's chat, whatever host it had.
    pub fn wechat_disconnect(&self) -> Result<Value> {
        self.wechat_end(false)?;
        Ok(json!({ "ok": true }))
    }

    /// The person withdraws their consent or forgets the steward: as `wechat_disconnect`, and
    /// an answer being written stops too.
    pub fn wechat_stop(&self) -> Result<()> {
        self.wechat_end(true)
    }

    fn wechat_end(&self, answers: bool) -> Result<()> {
        let w = &self.state.wechat;
        {
            // The whole of it under the binding's lock, then the receiving lock, taken in the
            // order a confirmation being kept (`bound`) takes them: one comes before the other
            // whole, and a connection started next finds everything here done.
            let mut bind = w.bind.lock().unwrap();
            bind.stop();
            let mut receiving = w.receiving.lock().unwrap();
            let creds = self.wechat_creds().unwrap_or_else(|e| {
                janus_base::config::log(format!("微信：断开时读不到连接：{e:#}"));
                None
            });
            let mut finishing = w.finishing.lock().unwrap();
            finishing.retain(|t| !t.is_finished());
            if let Some(r) = receiving.take() {
                r.poll.abort();
                finishing.push(r.answer);
            }
            if answers {
                finishing.drain(..).for_each(|t| t.abort());
            }
            drop(finishing);
            // The token first: when it cannot be removed, the connection stays to disconnect again.
            remove_secret(&self.k.cfg.layout.steward_wechat())?;
            self.k.db.drop_wechat_link()?;
            self.k.db.outbox_not_sent(crate::store::wechat::OutboxKind::ALL, WechatDelivery::Disconnected, now_ms())?;
            if let Some(c) = creds
                && let (Ok(ilink), Ok(rt)) = (self.ilink(), tokio::runtime::Handle::try_current())
            {
                // After the stop of an earlier connection still on its way: waiting for this
                // one is waiting for every stop before it.
                let earlier = w.stopping.lock().unwrap().clone();
                let (done, stopping) = watch::channel(false);
                rt.spawn(async move {
                    stopped(earlier).await;
                    if !ilink.notify(&c.link.base_url, &c.token, false).await {
                        janus_base::config::log("微信：通知停止收消息没有成功");
                    }
                    done.send_replace(true);
                });
                *w.stopping.lock().unwrap() = Some(stopping);
            }
        }
        self.steward_changed();
        Ok(())
    }

    /// When the service starts: receive again, if the steward is connected to WeChat; what
    /// waited to go when it stopped (a brief, a run's note, an answer to the person's words)
    /// goes now, in the context of their latest message, while WeChat still takes a reply
    /// (`resume_wechat`). A row without its token, or a token without its row, is removed; so
    /// are both when the consent is withdrawn (Janus stopped between withdrawing it and
    /// disconnecting).
    pub fn wechat_resume(self: &Arc<Self>) -> Result<()> {
        if self.steward_settings()?.consented_at.is_none() {
            self.k.db.outbox_not_sent(
                &[crate::store::wechat::OutboxKind::Answer],
                WechatDelivery::Interrupted,
                now_ms(),
            )?;
            return self.wechat_stop();
        }
        match self.wechat_creds()? {
            Some(c) => {
                self.start_receiving(c)?;
                self.resume_wechat()?;
            }
            None => {
                self.k.db.outbox_not_sent(
                    &[crate::store::wechat::OutboxKind::Answer],
                    WechatDelivery::Interrupted,
                    now_ms(),
                )?;
                self.k.db.drop_wechat_link()?;
                remove_secret(&self.k.cfg.layout.steward_wechat())?;
            }
        }
        Ok(())
    }

    /// Receive and answer for connection `c` from now on, in place of any receiving under way
    /// (what waited for its answer there is not answered); unless `c` is no longer the
    /// connection kept, checked under the receiving lock a disconnect also takes.
    fn start_receiving(self: &Arc<Self>, c: Creds) -> Result<()> {
        let ilink = self.ilink()?;
        let mut receiving = self.state.wechat.receiving.lock().unwrap();
        if self.k.db.wechat_link()?.is_none_or(|l| l.id != c.link.id) {
            return Ok(());
        }
        let era = self.next_era();
        let conn = Arc::new(receive::Conn { era, ilink, link: c.link, token: c.token });
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        // What waited on the connection replaced is settled before the new one receives.
        if let Some(old) = receiving.take() {
            old.poll.abort();
            old.answer.abort();
            self.k.db.outbox_not_sent(
                &[crate::store::wechat::OutboxKind::Answer],
                WechatDelivery::Disconnected,
                now_ms(),
            )?;
        }
        let answer = tokio::spawn(self.clone().answer_wechat(conn.clone(), rx));
        let poll = tokio::spawn(self.clone().receive(conn, tx.clone()));
        *receiving = Some(Receiving { era, poll, answer, tx });
        Ok(())
    }

    /// Whether connection `era` is still the one receiving.
    pub(super) fn wechat_live(&self, era: u64) -> bool {
        self.state.wechat.receiving.lock().unwrap().as_ref().is_some_and(|r| r.era == era)
    }

    /// Change binding `era`, unless another took its place.
    fn binding_set(&self, era: u64, f: impl FnOnce(&mut Binding)) {
        if let Some(b) = self.state.wechat.bind.lock().unwrap().of(era) {
            f(b);
        }
        self.steward_changed();
    }

    /// Binding `era`'s stage, if it is still the binding under way.
    fn binding_stage(&self, era: u64) -> Option<Stage> {
        self.state.wechat.bind.lock().unwrap().of(era).map(|b| b.stage.clone())
    }

    /// One binding, from the first code to the connection kept (or why there is none).
    async fn bind(self: &Arc<Self>, era: u64) -> Result<(), BindError> {
        let failed = |e: anyhow::Error| BindError::Failed(format!("{e:#}"));
        let ilink = self.ilink().map_err(failed)?;
        let start = ilink.start().to_string();
        let deadline = tokio::time::Instant::now() + BIND_LIMIT;
        let (mut qrcode, content) = ilink.qrcode(&start).await.map_err(failed)?;
        self.binding_set(era, |b| {
            b.stage = Stage::Scan;
            b.qr = content;
        });
        let mut base = start.clone();
        let mut codes = 1;
        loop {
            if tokio::time::Instant::now() >= deadline {
                return Err(BindError::TimedOut);
            }
            let Some(stage) = self.binding_stage(era) else { return Ok(()) };
            let code = match stage {
                Stage::Typed(code) => Some(code),
                _ => None,
            };
            let st = ilink.qrcode_status(&base, &qrcode, code.as_deref()).await;
            // A long poll may come back after the time is up: what it says is too late.
            if tokio::time::Instant::now() >= deadline {
                return Err(BindError::TimedOut);
            }
            let status = st["status"].as_str().unwrap_or("wait");
            match status {
                "scaned" => self.binding_set(era, |b| b.stage = Stage::Scanned),
                s if s.contains("need_verifycode") => {
                    self.binding_set(era, |b| b.stage = Stage::Code { wrong: matches!(b.stage, Stage::Typed(_)) });
                    // The next poll carries the number: wait for the person to type it.
                    while matches!(self.binding_stage(era), Some(Stage::Code { .. })) {
                        if tokio::time::Instant::now() >= deadline {
                            return Err(BindError::TimedOut);
                        }
                        tokio::time::sleep(BIND_STEP).await;
                    }
                    continue;
                }
                "expired" | "verify_code_blocked" => {
                    codes += 1;
                    if codes > CODES_MAX {
                        return Err(if status == "expired" { BindError::Expired } else { BindError::Blocked });
                    }
                    let (next, content) = ilink.qrcode(&start).await.map_err(failed)?;
                    qrcode = next;
                    self.binding_set(era, |b| {
                        b.stage = Stage::Scan;
                        b.qr = content;
                    });
                }
                "scaned_but_redirect" => {
                    let host = st["redirect_host"].as_str().unwrap_or_default();
                    let scheme = if start.starts_with("https://") { "https" } else { "http" };
                    let next = format!("{scheme}://{host}");
                    if !host.is_empty() && !host.contains(['/', '?', '#', '@']) && ilink.allows(&next) {
                        base = next;
                    }
                }
                // Bound already, and iLink gives no new token: the person disconnects it where it is.
                "binded_redirect" => return Err(BindError::AlreadyBound),
                "confirmed" => return self.bound(era, &ilink, &st, &base).map_err(failed),
                _ => {}
            }
            tokio::time::sleep(BIND_STEP).await;
        }
    }

    /// Binding `era` is confirmed (`st`): keep the token and the connection, and start receiving;
    /// unless the binding was cancelled or replaced, or the person withdrew their consent, by
    /// now. Decided and done under the binding's lock, so a cancel comes before or after whole.
    fn bound(self: &Arc<Self>, era: u64, ilink: &Ilink, st: &Value, polled: &str) -> Result<()> {
        let field = |k: &str| st[k].as_str().map(str::trim).filter(|s| !s.is_empty());
        let token = field("bot_token").context("微信确认了连接，但没有给出凭据")?;
        let bot_id = field("ilink_bot_id").context("微信确认了连接，但没有给出 ClawBot 的账号")?;
        let user_id = field("ilink_user_id").context("微信确认了连接，但没有说是谁扫的码")?;
        let base_url = field("baseurl").unwrap_or(polled).trim_end_matches('/').to_string();
        if !ilink.allows(&base_url) {
            bail!("微信给的接口地址不是腾讯的 HTTPS 地址，不连接");
        }
        let mut bind = self.state.wechat.bind.lock().unwrap();
        let consented_at = bind.of(era).context("连接已经取消")?.consented_at;
        if !self.steward_ready(&self.steward_settings()?) {
            bail!("管家的同意已经撤回，不连接");
        }
        let link = WechatLink {
            id: janus_base::util::new_id("wx"),
            bot_id: bot_id.to_string(),
            user_id: user_id.to_string(),
            base_url,
            protocol: PROTOCOL.to_string(),
            consented_at,
            connected_at: now_ms(),
            cursor: String::new(),
            last_in: None,
            lapse: None,
        };
        // The token names its connection: a row of another (a write that failed half way, or
        // an earlier connection of the same ClawBot) reads as no connection, never as this one.
        janus_agents::environment::write_secrets(
            &self.k.cfg.layout.steward_wechat(),
            &json!({ "link": link.id, "botId": link.bot_id, "botToken": token }),
        )?;
        self.k.db.put_wechat_link(&link)?;
        *bind = Bind::Idle;
        janus_base::config::log(format!("管家连上了微信（协议 {PROTOCOL}）"));
        // Still under the binding's lock, so nothing comes between keeping it and receiving.
        self.start_receiving(Creds { link, token: token.to_string() })
    }

    /// The WeChat tab: where the connection stands, in the person's language, with what the app
    /// draws (the QR code's content) and the words of each button.
    pub(super) fn wechat_view(&self, c: &Clock, l: Lang) -> Result<Value> {
        let (binding, error) = match &*self.state.wechat.bind.lock().unwrap() {
            Bind::Idle => (None, None),
            Bind::Under { binding, .. } => (Some(binding.clone()), None),
            Bind::Failed(e) => (None, Some(e.clone())),
        };
        let link = self.wechat_creds()?.map(|c| c.link);
        // Said before connecting, and while connected: these runs are not the steward's own.
        let other_runs = tr!(
            l,
            "不是它派出的任务，提问、等你审批或输入、失败、等得太久时，内容也会发到微信，经过微信的服务器。",
            "Runs it did not dispatch are sent to WeChat too, through WeChat's servers, when they ask you something, wait for your approval or input, fail, or wait too long."
        );
        let intro = vec![
            tr!(
                l,
                "连上之后，你在微信里发给它的话和它的回答都会经过微信的服务器。它的回答可能写到它从你的通知、会话、文件里读到的内容。",
                "Once connected, what you write to it in WeChat and its answers go through WeChat's servers. Its answers may mention what it read in your notifications, sessions and files."
            ),
            other_runs.clone(),
            tr!(
                l,
                "Janus 自己出了要你处理的事（Agent 登录失效、信息源连不上、Wiki 同步停了），Agent 的额度快用完、用完了，或者升级改变了管家存下、发出的内容，也会发到微信。",
                "Trouble with Janus itself that needs you (an Agent's sign-in expired, a source out of reach, wiki sync stopped), an Agent's quota almost or all used up, and an upgrade that changes what the steward keeps or sends, are sent to WeChat too."
            ),
            tr!(
                l,
                "只认你扫码的这个微信号发来的消息，别人发的不处理。",
                "Only the WeChat account that scans is listened to; anyone else's messages are ignored."
            ),
            here!(
                l,
                "在微信里只有对话，没有撤销和设置的按钮；你让它做时，它在微信里也能用命令改 Janus 的设置。",
                "In WeChat there is only the conversation, with no buttons for undoing or settings; when you ask it to there, it can change Janus's settings with commands too."
            ),
            here!(
                l,
                "微信只在你最后一条消息后的 24 小时内能发，超过时等你下次在微信里说话再发；那时已经写好超过 24 小时的不再发，只留在这台 Mac 上。",
                "WeChat takes messages only within 24 hours of your last message there; after that they wait until you next write. Any more than 24 hours old by then are not sent and stay on this Mac."
            ),
            here!(
                l,
                "这台 Mac 睡眠或关机时它不回答，醒来后补上。",
                "While this Mac sleeps or is off it does not answer; it catches up when it wakes."
            ),
        ];
        let about = json!({
            "title": tr!(l, "在微信里说的话", "What you say in WeChat"),
            "text": tr!(
                l,
                "和这里的对话是同一段，标着「微信」。它只回到你发消息的那一边：在微信里问，回答发回微信；在这里问，只在这里回答。",
                "It is the same conversation as here, marked \"WeChat\". Answers go back where you asked: asked in WeChat, the answer goes to WeChat; asked here, it stays here."
            ),
        });
        let again = l.pick("重新连接", "Connect Again");
        let error = error.map(|e| match e {
            BindError::Expired => Problem::user(
                l.pick("二维码多次过期，连接停下了", "The code expired too many times"),
                l.pick("点「重新连接」，出新码后尽快用微信扫。", "Choose Connect Again and scan the new code with WeChat soon."),
            )
            .action(again, Target::Retry),
            BindError::Blocked => Problem::wait(
                l.pick("数字输错太多次，连接停下了", "The number was wrong too many times"),
                l.pick("过一会儿再连接，输入微信里显示的数字。", "Connect again in a while, entering the number WeChat shows."),
            ),
            BindError::AlreadyBound => Problem::user(
                l.pick("这个 ClawBot 已经连在别处了", "This ClawBot is connected elsewhere"),
                l.pick(
                    "微信没有给出新的凭据。先在原来连着的地方（OpenClaw、Hermes 等）断开，再回来连接。",
                    "WeChat gives no new credentials. Disconnect it where it is connected (OpenClaw, Hermes…), then connect here again.",
                ),
            )
            .action(again, Target::Retry),
            BindError::TimedOut => Problem::wait(
                l.pick("等了太久没有连上", "It took too long to connect"),
                l.pick("检查网络后点「重新连接」。", "Check the network, then choose Connect Again."),
            )
            .action(again, Target::Retry),
            BindError::Failed(why) => janus_base::problem::account::failed(&why, l.pick("微信", "WeChat"), l)
                .unwrap_or_else(|| Problem::unknown(l.pick("微信没连上", "WeChat didn't connect"), &why, l))
                .action(again, Target::Retry),
        });
        let mut view = json!({
            "intro": intro,
            "about": about,
            "otherRuns": other_runs,
            "problem": error,
            "binding": null,
            "rows": [],
            "note": null,
            "cancel": tr!(l, "取消", "Cancel"),
            "submit": tr!(l, "提交", "Submit"),
            "confirm": {
                "title": tr!(l, "断开微信？", "Disconnect WeChat?"),
                "text": tr!(
                    l,
                    "在微信里发的消息它不再收，也不再回；对话里已经有的留着。",
                    "It no longer reads or answers what you write in WeChat; what is already in the conversation stays."
                ),
                "ok": tr!(l, "断开", "Disconnect"),
            },
        });
        if let Some(b) = binding {
            let (title, line) = match b.stage {
                Stage::Starting => (tr!(l, "正在取二维码…", "Getting a code…"), String::new()),
                Stage::Scan => {
                    (tr!(l, "打开手机微信，扫这个二维码", "Scan this code with WeChat on your phone"), String::new())
                }
                Stage::Scanned | Stage::Typed(_) => {
                    (tr!(l, "已扫码，在手机上确认连接", "Scanned: confirm on your phone"), String::new())
                }
                Stage::Code { wrong: true } => (
                    tr!(l, "输入手机微信上显示的数字", "Type the number WeChat shows on your phone"),
                    tr!(l, "数字不对，重新输入。", "That number did not match; type it again."),
                ),
                Stage::Code { wrong: false } => (
                    tr!(l, "输入手机微信上显示的数字", "Type the number WeChat shows on your phone"),
                    tr!(l, "微信要确认是你本人在连接。", "WeChat checks that it is you connecting."),
                ),
            };
            view["state"] = json!("binding");
            view["title"] = json!(title);
            view["line"] = json!(line);
            view["binding"] = json!({
                "step": b.stage.step(),
                "qr": (!b.qr.is_empty() && b.stage.step() != Step::Code).then_some(b.qr.clone()),
                "wrong": b.stage == Stage::Code { wrong: true },
                "steps": [
                    tr!(l, "在手机上确认连接", "Confirm on your phone"),
                    tr!(l, "如果手机上显示一串数字，这里会让你输入", "If the phone shows a number, you type it here"),
                    tr!(l, "二维码过期会自动换新的，一共最多 3 张", "An expired code is replaced by itself, 3 codes at most"),
                ],
                "codeHint": tr!(l, "数字不对会让你重输；错太多次会换一张二维码", "A wrong number can be typed again; too many and a new code comes"),
                "codePlaceholder": tr!(l, "数字", "Number"),
                "qrLabel": tr!(l, "连接微信的二维码", "Code to connect WeChat"),
            });
            return Ok(with_tone(view));
        }
        match link {
            None => {
                view["state"] = json!("off");
                view["title"] = json!(tr!(l, "连接微信", "Connect WeChat"));
                view["line"] = json!(tr!(
                    l,
                    "用手机微信扫码，连到你的微信 ClawBot。需要微信 8.0.70 以上，并且已经开通 ClawBot。",
                    "Scan with WeChat on your phone to connect your WeChat ClawBot. Needs WeChat 8.0.70 or later with ClawBot turned on."
                ));
                view["button"] = json!(tr!(l, "我知道了，连接微信", "Got it, connect WeChat"));
            }
            Some(link) if link.lapse.is_some() => {
                view["state"] = json!("lapsed");
                view["title"] = json!(tr!(l, "连接失效", "Connection lapsed"));
                view["line"] = json!(tr!(
                    l,
                    "微信说这次连接已经失效（可能在别处连了这个微信号，或者太久没用）。微信里发的消息它收不到了，重新连接就好。",
                    "WeChat says this connection is no longer valid (the account may be connected elsewhere, or unused for too long). It no longer gets your WeChat messages; connect again."
                ));
                view["note"] = json!(match link.lapse.map(|x| x.how) {
                    Some(Lapse::Paused) => tr!(
                        l,
                        "一小时后会自动再试一次；也可以现在重新扫码。",
                        "It tries once more in an hour; or scan again now."
                    ),
                    _ => tr!(
                        l,
                        "一小时后又试了一次，仍然失效。重新扫码连接。",
                        "It tried again after an hour and it is still lapsed. Scan again to connect."
                    ),
                });
                view["button"] = json!(tr!(l, "重新连接", "Connect again"));
                view["disconnect"] = json!(tr!(l, "断开", "Disconnect"));
            }
            Some(link) => {
                let deadline = match link.last_in {
                    Some(at) if at + REPLY_WINDOW > c.now => {
                        tr!(l, "{} 起 24 小时内能回你", "Can reply for 24 hours from {}", c.date_time_within(at, l))
                    }
                    Some(_) => {
                        tr!(l, "已过 24 小时，等你在微信里再发一句", "Past 24 hours: write to it in WeChat again")
                    }
                    None => tr!(l, "你在微信里发一句之后的 24 小时内", "For 24 hours after you write to it in WeChat"),
                };
                view["state"] = json!("connected");
                view["title"] = json!(tr!(l, "已连接", "Connected"));
                view["line"] = json!("");
                view["rows"] = json!([
                    { "label": tr!(l, "连接时间", "Connected"), "value": c.date_time(link.connected_at, l) },
                    { "label": tr!(l, "最近收到", "Last message"), "value": link.last_in.map_or_else(|| tr!(l, "还没有", "None yet"), |at| c.date_time(at, l)) },
                    { "label": tr!(l, "回复期限", "Replies"), "value": deadline },
                ]);
                view["disconnect"] = json!(tr!(l, "断开", "Disconnect"));
            }
        }
        Ok(with_tone(view))
    }
}

/// The WeChat view with the colour of its state's dot (`tone`).
fn with_tone(mut view: Value) -> Value {
    view["tone"] = json!(match view["state"].as_str() {
        Some("connected") => Tone::Green,
        Some("lapsed") => Tone::Amber,
        Some("binding") => Tone::Blue,
        _ => Tone::Gray,
    });
    view
}

/// Once telling iLink an ended connection stopped (`WechatState.stopping`) is done, or its task
/// is gone: either way nothing more comes of it.
pub(super) async fn stopped(stopping: Option<watch::Receiver<bool>>) {
    if let Some(mut s) = stopping {
        s.wait_for(|done| *done).await.ok();
    }
}

/// Remove the token's file; that it is gone is fine, that it could not be removed is said.
fn remove_secret(path: &Path) -> Result<()> {
    crate::remove_kept(path).context("微信的凭据文件没删掉，再断开一次试试")
}
