//! Feishu, and Lark, its twin outside China: the person scans a code with their phone to make an app of
//! their own there, or fills in one they made (`register`), whose bot talks to them alone. Messages come over a connection opened from here (`socket`), so
//! nothing listens on this computer and it needs no address of its own; what goes back goes over the
//! platform's API (`api`); what can be answered with a click goes as a card. The bot may write whenever it
//! likes.
//!
//! The protocol is the official SDKs' (`api::PROTOCOL`), written out here: none of their code runs.

mod api;
pub(super) mod frame;
mod message;
mod register;
mod socket;

use super::{
    Batch, BindError, Bound, Channel, ChannelKind, Code, Creds, Desk, Giving, Later, MB, Media, Part, Permit, Polled,
    ReplyTo, Stage, Taking, Traits, Unfetched, Unsent, Words,
};
use crate::store::channels::ChannelLink;
use anyhow::Result;
use api::{Api, App, Trouble};
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use janus_base::tr;
use janus_base::util::new_id;
use message::Came;
use reqwest::Method;
use serde_json::json;
use socket::{Awake, Event, Heard, Pace, Socket};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

pub(super) static TRAITS: Traits = Traits {
    name: |l| l.pick("飞书", "Feishu"),
    window: None,
    text_max: message::TEXT_MAX,
    measure: message::measure,
    markdown: true,
    buttons: true,
    // A reaction stays until it is taken off: there is nothing to show again.
    typing_every: Duration::from_secs(600),
    // Sent by mistake, maybe: an app does not come back.
    lapse_retry: Some(3600 * 1000),
    long_poll: Duration::from_secs(60),
    // What it gives in one piece (`im-v1/message-resource/get`), and what it takes (`im-v1/file/create`).
    take_max: 100 * MB,
    give_max: 30 * MB,
    permit: Some(permit),
    words,
    stage,
};

/// An app made before Janus sent files lacks what that takes (`register::UPLOAD`).
fn permit(link: &ChannelLink, l: Lang) -> Permit {
    let upload = register::UPLOAD;
    Permit {
        how: tr!(
            l,
            "在开放平台的权限页开通 {upload}，再创建版本并发布（公司的应用可能要管理员批准），然后让它再发一次。",
            "Turn on {upload} on the open platform's permissions page, then create a version and publish it (a company's app may need an administrator's approval), and ask for the file again."
        ),
        url: format!("{}/app/{}/auth?q={upload}&op_from=openapi&token_type=tenant", link.base_url, link.bot_id),
    }
}

/// How long the connection is looked after before whoever listens is told again what goes on.
const LOOK: Duration = Duration::from_secs(15);

fn words(l: Lang) -> Words {
    Words {
        servers: tr!(
            l,
            "连上之后，你在飞书（或 Lark）里发给它的话和它的回答都会经过飞书的服务器；用公司的账号时，公司的管理员也可能看得到。它的回答可能写到它从你的通知、会话、文件里读到的内容。",
            "Once connected, what you write to it in Feishu (or Lark) and its answers go through Feishu's servers; with a company account, your company's administrators may be able to read them too. Its answers may mention what it read in your notifications, sessions and files."
        ),
        only: tr!(
            l,
            "只认连接时的这个账号和它单独聊的内容；别人发的、群里的都不处理。",
            "Only the account that connects is listened to, in a chat with it alone; anyone else's messages and groups are ignored."
        ),
        connect: tr!(
            l,
            "用手机飞书或 Lark 扫码，创建一个只属于你的机器人。公司的账号可能要管理员允许创建应用。",
            "Scan with Feishu or Lark on your phone to create a bot of your own. A company account may need an administrator to allow creating apps."
        ),
        ways: register::ways(l),
        // They differ by the way: under each stage's title (`stage`).
        steps: vec![],
        qr_label: tr!(l, "连接飞书的二维码", "Code to connect Feishu"),
        open_link: tr!(l, "在浏览器里打开", "Open in the browser"),
        say_label: tr!(l, "发给机器人的数字", "Number to send the bot"),
        confirm: String::new(),
        code_hint: String::new(),
        code_placeholder: String::new(),
        lapsed: tr!(
            l,
            "飞书不认这个应用了（应用可能删掉了，或者 App ID、App Secret 不对）。飞书里发的消息它收不到了。",
            "Feishu no longer knows this app (it may have been deleted, or its App ID or App Secret is wrong). It no longer gets your Feishu messages."
        ),
        paused: tr!(
            l,
            "一小时后会自动再试一次；也可以现在重新连接。",
            "It tries once more in an hour; or connect again now."
        ),
        stopped: tr!(
            l,
            "一小时后又试了一次，仍然不行。重新连接。",
            "It tried again after an hour, in vain. Connect again."
        ),
        reconnect: tr!(l, "重新连接", "connect again"),
        not_text: tr!(l, "暂时只能看文字、图片和文件。", "For now I can only read text, pictures and files."),
    }
}

fn stage(stage: &Stage, code: &Code, l: Lang) -> (String, String) {
    let say = tr!(l, "把这串数字单独发给你的机器人", "Send this number to your bot, in a chat with it alone");
    let (said, pressed) = (message::SAID, message::PRESSED);
    match stage {
        Stage::Scan if code.qr.is_some() => (
            tr!(l, "打开手机飞书或 Lark，扫这个二维码", "Scan this code with Feishu or Lark on your phone"),
            tr!(
                l,
                "在手机上核对权限，同意创建应用。连上后，机器人会先给你发一条消息。",
                "Check what it may do and agree on your phone. Once connected, the bot writes to you first."
            ),
        ),
        // The app was filled in by hand: what is left to do there needs Janus connected.
        Stage::Scan if code.link.is_some() => (
            say,
            tr!(
                l,
                "先在开放平台打开这个应用：「事件与回调」里，事件和回调的订阅方式都选「使用长连接」，加上事件「接收消息」（{said}）和回调「卡片回传交互」（{pressed}）；再创建版本并发布。发布后在飞书里找到机器人，把数字发给它。收到后只认发数字的这个账号。",
                "First open the app on the open platform: under Events & Callbacks, have both events and callbacks sent over a long connection, add the event for messages received ({said}) and the callback for card actions ({pressed}), then create a version and publish it. Once it is out, find the bot in Feishu and send it the number. Only the account that sends it is listened to from then on."
            ),
        ),
        Stage::Scan => (
            say,
            tr!(
                l,
                "应用建好了，但飞书没有说是谁扫的码。收到数字后，只认发数字的这个账号。",
                "The app is made, but Feishu did not say who scanned. Once the number comes, only the account that sent it is listened to."
            ),
        ),
        Stage::Starting => (tr!(l, "正在连接飞书…", "Connecting to Feishu…"), String::new()),
        Stage::Scanned | Stage::Typed(_) | Stage::Code { .. } | Stage::Confirm { .. } | Stage::Confirmed => {
            (tr!(l, "应用建好了，正在连上…", "The app is made; connecting…"), String::new())
        }
    }
}

/// The app may do nothing for now, and what the person looks at.
fn off(l: Lang) -> Problem {
    Problem::user(
        l.pick("飞书现在不让这个应用收发消息", "Feishu does not let this app send or receive for now"),
        l.pick(
            "到飞书开放平台打开这个应用，看它是不是停用了、有没有发布。弄好后这里会自己恢复。换过 App Secret 的，要断开后重新连接。",
            "Open the app on Feishu's open platform: it may be turned off or not published. Once put right, this comes back by itself. If its App Secret was changed, disconnect and connect again.",
        ),
    )
}

fn log(what: impl std::fmt::Display) {
    ChannelKind::Feishu.log(what);
}

/// The protocol, and the long connection while there is one.
#[derive(Clone)]
pub(in crate::channels) struct Feishu {
    api: Api,
    line: Arc<tokio::sync::Mutex<Option<Line>>>,
    /// Something could not be sent as the app may do nothing: whoever listens asks whether it still may.
    doubted: Arc<tokio::sync::Notify>,
}

/// What one connection of the steward's (`link`) listens over.
struct Line {
    link: String,
    socket: Option<Socket>,
    pace: Pace,
    /// Not connected again before this, as the platform asks.
    not_before: Instant,
    awake: Awake,
    /// What was handed to be kept, until it is.
    held: Option<Held>,
}

/// A message or a press handed on under `cursor`: the next wait that starts from it says it was kept, and only then
/// is the platform told it arrived. Until then it is handed on again, here and by the platform.
struct Held {
    cursor: String,
    came: Came,
    event: Event,
}

impl Held {
    fn batch(&self) -> Batch {
        let (mut messages, mut presses) = (vec![], vec![]);
        match self.came.clone() {
            Came::Said(m) => messages.push(m),
            Came::Pressed(p) => presses.push(p),
        }
        Batch { messages, presses, cursor: self.cursor.clone(), next_wait: None }
    }
}

impl Line {
    fn new(link: &str) -> Line {
        Line {
            link: link.to_string(),
            socket: None,
            pace: Pace::default(),
            not_before: Instant::now(),
            awake: Awake::now(),
            held: None,
        }
    }

    /// The connection is gone: when it is opened again, up to `spread` later, at random; at once after
    /// sleep, when none but this one comes back.
    fn gone(&mut self, why: &str, slept: bool) {
        self.socket = None;
        let random = janus_base::util::random_bytes::<4>().map_or(0, u32::from_be_bytes);
        let wait =
            if slept { Duration::ZERO } else { self.pace.spread.mul_f64(f64::from(random) / f64::from(u32::MAX)) };
        self.not_before = Instant::now() + wait;
        log(format!("长连接断了（{why}），{} 秒后重连", wait.as_secs()));
    }

    /// Say goodbye, if it is open.
    async fn close(self) {
        if let Some(s) = self.socket {
            s.close().await;
        }
    }
}

fn app(c: &Creds) -> App {
    App { base: c.link.base_url.clone(), id: c.link.bot_id.clone(), secret: c.token.clone() }
}

impl Feishu {
    fn unsent(&self, t: Trouble) -> Unsent {
        match t {
            Trouble::Refused(_) | Trouble::NotAllowed(_) => Unsent::Refused(t.to_string()),
            Trouble::Limited(wait) => Unsent::Wait(wait),
            Trouble::Away(_) => Unsent::Failed(t.to_string()),
            // Receiving finds out which, says so on the page, and pauses or stops the connection; off, it
            // may be on again.
            Trouble::Stale(_) | Trouble::Off(_) => {
                self.doubted.notify_one();
                Unsent::Failed(t.to_string())
            }
        }
    }

    /// `stand_in`: where the platforms are in tests; empty for their own.
    pub(in crate::channels) fn new(stand_in: &str) -> Result<Feishu> {
        Ok(Feishu { api: Api::new(stand_in)?, line: Default::default(), doubted: Default::default() })
    }

    /// Listen to `app` over `line`, what came being kept up to `cursor`, until something comes or `wait` is
    /// over; opens the long connection when there is none.
    async fn listen(&self, line: &mut Line, app: &App, cursor: &str, wait: Duration) -> Polled {
        if let Some(h) = line.held.take() {
            if h.cursor != cursor {
                let handed = h.batch();
                line.held = Some(h);
                return Polled::Batch(handed);
            }
            // Gone meanwhile, the platform hands the message again, and it is known then.
            if let Some(s) = &mut line.socket
                && s.answered(h.event).await.is_err()
            {
                line.gone("回不了确认", false);
            }
        }
        let until = Instant::now() + wait;
        loop {
            let Some(s) = &mut line.socket else {
                if line.awake.slept() {
                    line.not_before = Instant::now();
                }
                let now = Instant::now();
                if line.not_before > now {
                    if until <= now {
                        return Polled::Nothing;
                    }
                    tokio::time::sleep_until(line.not_before.min(until).min(now + LOOK)).await;
                    continue;
                }
                return match self.reopen(line, app).await {
                    // Nothing came yet, but it is good: what the shared code takes an empty batch for.
                    Ok(()) => Polled::Batch(Batch {
                        messages: vec![],
                        presses: vec![],
                        cursor: String::new(),
                        next_wait: None,
                    }),
                    Err(Trouble::Limited(wait)) => Polled::Wait(wait),
                    Err(t) => may_not(t),
                };
            };
            let heard = tokio::select! {
                heard = s.next(until) => heard,
                // The connection open stays open for a while after the app was turned off or got another secret.
                () = self.doubted.notified() => {
                    if let Err(t @ (Trouble::Stale(_) | Trouble::Off(_))) = self.endpoint(app).await {
                        line.socket = None;
                        return may_not(t);
                    }
                    continue;
                }
            };
            match heard {
                Heard::Nothing => return Polled::Nothing,
                Heard::Gone { why, slept } => {
                    line.pace = s.pace;
                    line.gone(&why, slept);
                }
                Heard::Event(e) => match message::came(&e.payload, &app.id) {
                    Some(came) => {
                        let held = Held { cursor: new_id("fs"), came, event: e };
                        let handed = held.batch();
                        line.held = Some(held);
                        return Polled::Batch(handed);
                    }
                    // Nothing for the steward, whatever it is: not handed again.
                    None => {
                        if s.answered(e).await.is_err() {
                            line.gone("回不了确认", false);
                        }
                    }
                },
            }
        }
    }

    /// Open the long connection of `line`. Told where it is but not let in, it asks again only as often as
    /// the platform wants.
    async fn reopen(&self, line: &mut Line, app: &App) -> Result<(), Trouble> {
        let (url, pace) = self.endpoint(app).await?;
        line.pace = pace;
        let opened = self.connect(url, pace).await;
        if let Err(Trouble::Away(_)) = opened {
            line.not_before = Instant::now() + pace.retry;
        }
        line.socket = Some(opened?);
        Ok(())
    }

    /// Send `part` to `person` as one message that `id` names: the platform takes one of the same name
    /// once within the hour. What it calls the message, when that can be changed: a card.
    async fn post(&self, app: &App, person: &str, id: &str, part: &Part) -> Result<Option<String>, Trouble> {
        let (kind, content) = message::content(part);
        let body = json!({ "receive_id": person, "msg_type": kind, "content": content, "uuid": id });
        let path = "/open-apis/im/v1/messages?receive_id_type=open_id";
        match self.api.call(app, Method::POST, path, Some(&body), "发消息").await {
            // What it cannot show as a card or as Markdown goes as it is written, under a name of its own.
            Err(Trouble::Refused(code)) if kind != "text" && NOT_SHOWN.contains(&code) => {
                log(format!("飞书显示不了这条消息（错误码 {code}），改发纯文字"));
                let (kind, content) =
                    message::content(&Part { text: part.text.clone(), markdown: false, buttons: vec![] });
                let id = format!("{id}-t");
                let body = json!({ "receive_id": person, "msg_type": kind, "content": content, "uuid": id });
                self.api.call(app, Method::POST, path, Some(&body), "发消息").await.map(|_| None)
            }
            r => {
                let sent = r?;
                let id = message::id(&sent["data"]["message_id"]).map(str::to_string);
                Ok(id.filter(|_| !part.buttons.is_empty()))
            }
        }
    }

    /// Send `person` the `file` as one message that `id` names: a picture as one while the platform takes it for
    /// that, the rest as files. It is put on the platform first, and again on every try.
    async fn post_file(&self, app: &App, person: &str, id: &str, file: &Giving<'_>) -> Result<(), Trouble> {
        let picture = match file.size <= PICTURE_MAX && file.is_picture() {
            true => {
                let put = self.api.upload(app, "/open-apis/im/v1/images", &[("image_type", "message")], "image", file);
                match put.await {
                    // Too many dots, or of a kind it does not show.
                    Err(Trouble::Refused(_)) => None,
                    put => Some(json!({ "image_key": put?["data"]["image_key"] })),
                }
            }
            false => None,
        };
        let (kind, content) = match picture {
            Some(content) => ("image", content),
            None => {
                let fields = [("file_type", file_type(file.name)), ("file_name", file.name)];
                let put = self.api.upload(app, "/open-apis/im/v1/files", &fields, "file", file).await?;
                ("file", json!({ "file_key": put["data"]["file_key"] }))
            }
        };
        let body = json!({ "receive_id": person, "msg_type": kind, "content": content.to_string(), "uuid": id });
        let path = "/open-apis/im/v1/messages?receive_id_type=open_id";
        // What is missing here is not the permission files take, which putting it there asked for.
        self.api.call(app, Method::POST, path, Some(&body), "发文件").await.map(drop).map_err(|t| match t {
            Trouble::NotAllowed(code) => Trouble::Refused(code),
            t => t,
        })
    }

    /// Put the reaction that shows the bot is at work on message `of`: what takes it off again. Dropped
    /// before the platform answers (the steward was quicker), it is taken off once it did.
    async fn at_work(&self, app: App, of: &str) -> Option<String> {
        let path = format!("/open-apis/im/v1/messages/{}/reactions", message::id(&json!(of))?);
        let (tx, rx) = tokio::sync::oneshot::channel();
        let api = self.clone();
        tokio::spawn(async move {
            let body = json!({ "reaction_type": { "emoji_type": "Typing" } });
            let put = api.api.call(&app, Method::POST, &path, Some(&body), "显示正在输入").await;
            let Some(id) = put.ok().and_then(|v| message::id(&v["data"]["reaction_id"]).map(str::to_string)) else {
                return;
            };
            if let Err(ticket) = tx.send(format!("{path}/{id}")) {
                api.take_off(&app, &ticket).await;
            }
        });
        rx.await.ok()
    }

    async fn take_off(&self, app: &App, ticket: &str) {
        let _ = self.api.call(app, Method::DELETE, ticket, None, "收起正在输入").await;
    }
}

/// The largest picture the platform takes as one.
const PICTURE_MAX: u64 = 10 * MB;
/// The codes for a file larger than it takes, and for a request larger than is looked at.
const TOO_BIG: [i64; 2] = [234006, 11246];

/// The kind the platform has for a file called `name`, which says how it is shown. Sound and video are plain
/// files: as what they are, they go as messages of another kind.
fn file_type(name: &str) -> &'static str {
    match super::files::extension(name).as_deref() {
        Some("pdf") => "pdf",
        Some("doc" | "docx") => "doc",
        Some("xls" | "xlsx") => "xls",
        Some("ppt" | "pptx") => "ppt",
        _ => "stream",
    }
}

/// The codes for a message whose content the platform cannot show or finds too long.
const NOT_SHOWN: [i64; 3] = [230001, 230025, 230099];

/// Why nothing comes over the long connection.
fn may_not(t: Trouble) -> Polled {
    match t {
        Trouble::Stale(_) | Trouble::Off(_) => {
            log(format!("长连接没有连上：{t}"));
            if let Trouble::Off(_) = t { Polled::Told(Arc::new(off)) } else { Polled::Stale }
        }
        t => Polled::Failed(t.to_string()),
    }
}

impl Channel for Feishu {
    fn bind<'a>(&'a self, desk: &'a Desk) -> Later<'a, Result<Bound, BindError>> {
        Box::pin(self.bind_app(desk))
    }

    fn poll<'a>(&'a self, c: &'a Creds, cursor: &'a str, wait: Duration) -> Later<'a, Polled> {
        Box::pin(async move {
            let mut line = self.line.lock().await;
            if line.as_ref().is_none_or(|l| l.link != c.link.id) {
                *line = None;
            }
            let line = line.get_or_insert_with(|| Line::new(&c.link.id));
            self.listen(line, &app(c), cursor, wait).await
        })
    }

    fn fetch<'a>(&'a self, c: &'a Creds, m: &'a Media, into: &'a mut Taking<'_>) -> Later<'a, Result<(), Unfetched>> {
        Box::pin(async move { self.api.fetch(&app(c), &m.at, into).await })
    }

    fn send<'a>(
        &'a self,
        c: &'a Creds,
        _: &'a ReplyTo,
        id: &'a str,
        part: &'a Part,
    ) -> Later<'a, Result<Option<String>, Unsent>> {
        Box::pin(async move { self.post(&app(c), &c.link.user_id, id, part).await.map_err(|t| self.unsent(t)) })
    }

    fn give<'a>(
        &'a self,
        c: &'a Creds,
        _: &'a ReplyTo,
        id: &'a str,
        file: &'a Giving<'_>,
    ) -> Later<'a, Result<(), Unsent>> {
        Box::pin(async move {
            self.post_file(&app(c), &c.link.user_id, id, file).await.map_err(|t| match t {
                Trouble::Refused(code) if TOO_BIG.contains(&code) => Unsent::TooBig,
                Trouble::NotAllowed(_) => Unsent::NotAllowed,
                t => self.unsent(t),
            })
        })
    }

    /// Only cards are changed, so what comes in place of one is a card too, with buttons or without.
    fn edit<'a>(&'a self, c: &'a Creds, sent: &'a str, part: &'a Part) -> Later<'a, Result<(), Unsent>> {
        Box::pin(async move {
            let Some(id) = message::id(&json!(sent)).map(str::to_string) else {
                return Err(Unsent::Refused("消息的编号不对".into()));
            };
            let path = format!("/open-apis/im/v1/messages/{id}");
            let body = json!({ "content": message::card(part) });
            let changed = self.api.call(&app(c), Method::PATCH, &path, Some(&body), "更新卡片").await;
            changed.map(drop).map_err(|t| self.unsent(t))
        })
    }

    /// The card changes at once; the platform has nothing more to show by the button.
    fn pressed<'a>(&'a self, _: &'a Creds, _: &'a str, _: &'a str) -> Later<'a, ()> {
        Box::pin(async {})
    }

    fn typing_ticket<'a>(&'a self, c: &'a Creds, to: &'a ReplyTo) -> Later<'a, Option<String>> {
        Box::pin(self.at_work(app(c), &to.context))
    }

    fn typing<'a>(&'a self, c: &'a Creds, ticket: &'a str, on: bool) -> Later<'a, ()> {
        Box::pin(async move {
            if !on {
                self.take_off(&app(c), ticket).await;
            }
        })
    }

    /// The platform is told nothing when receiving starts; when it stops, the connection closes.
    fn receiving<'a>(&'a self, c: &'a Creds, on: bool) -> Later<'a, bool> {
        Box::pin(async move {
            if !on {
                let mut line = self.line.lock().await;
                if line.as_ref().is_some_and(|l| l.link == c.link.id)
                    && let Some(gone) = line.take()
                {
                    drop(line);
                    gone.close().await;
                }
            }
            true
        })
    }
}
