//! Telegram: the person makes a bot of their own with @BotFather, gives its token here, and answers a
//! code of ours on their phone to bind it to themselves (`api`, Telegram's Bot API). A bot may write to them
//! whenever it likes, shows some formatting (`format`), and has buttons.

mod api;
mod format;

use super::bind::{BIND_LIMIT, BIND_STEP};
use super::{
    Attached, Batch, BindError, Bound, Button, Channel, Code, Creds, Desk, Giving, Incoming, Input, Later, Look, MB,
    Media, Part, Polled, Press, ReplyTo, Stage, Taking, Told, Traits, Unfetched, Unsent, Way, Words,
};
use anyhow::{Result, anyhow};
use api::{Api, Fault};
use janus_base::lang::Lang;
use janus_base::problem::{Problem, Target};
use janus_base::util::{hex, now_ms, random_bytes};
use janus_base::{here, tr};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long a code can be answered; then another takes its place.
const CODE_LIFE: Duration = if cfg!(test) { Duration::from_millis(400) } else { Duration::from_secs(3 * 60) };
/// How long one wait for the code to be answered is.
const CODE_POLL: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 5 });
/// How many times in a row somebody else may receive for the bot while it is being bound: Janus's own last
/// wait may not be over.
const TAKEN_MAX: u32 = 3;
/// How many waits for the code to be answered may fail in a row: a proxy may drop one, and the code still holds.
const FAILED_MAX: u32 = 10;
/// How many people who write without the code are told how to connect while the bot is being bound, so that
/// nobody has it write on and on.
const SHOWN_MAX: usize = 5;
/// How long telling them may hold up the wait for the code.
const SHOWN_WITHIN: Duration = if cfg!(test) { Duration::from_millis(200) } else { Duration::from_secs(5) };
/// How long the rest of an album is waited for: each picture of it is a message of its own.
const ALBUM: Duration = Duration::from_millis(if cfg!(test) { 30 } else { 600 });

pub(super) static TRAITS: Traits = Traits {
    name: |_| "Telegram",
    window: None,
    // Telegram takes 4096, counted without the marks; what the marks become may be a little longer.
    text_max: 4000,
    measure: char::len_utf16,
    markdown: true,
    buttons: true,
    // Telegram shows it for 5 seconds at most.
    typing_every: if cfg!(test) { Duration::from_millis(50) } else { Duration::from_secs(4) },
    lapse_retry: None,
    long_poll: Duration::from_secs(if cfg!(test) { 0 } else { 30 }),
    // https://core.telegram.org/bots/api#getfile and #senddocument.
    take_max: 20 * MB,
    give_max: 50 * MB,
    permit: None,
    words,
    stage,
};

fn words(l: Lang) -> Words {
    Words {
        servers: here!(
            l,
            "连上之后，你在 Telegram 里发给它的话和它的回答都会经过 Telegram 的服务器。和机器人的对话不是端到端加密的，Telegram 能看到内容。它的回答可能写到它从你的通知、会话、文件里读到的内容。",
            "Once connected, what you write to it in Telegram and its answers go through Telegram's servers. Chats with a bot are not end-to-end encrypted: Telegram can read them. Its answers may mention what it read in your notifications, sessions and files."
        ),
        only: tr!(
            l,
            "只认你确认过的那个 Telegram 账号私聊发来的消息，别人发的、群里发的都不处理。",
            "Only private messages from the Telegram account you confirm are listened to; anyone else's, and any in groups, are ignored."
        ),
        connect: here!(
            l,
            "用你自己建的 Telegram 机器人。这台 Mac 要能连上 Telegram，直连不上时走系统代理。",
            "Uses a Telegram bot of your own. This Mac has to be able to reach Telegram; it goes through the system's proxy if there is one."
        ),
        ways: vec![Way {
            id: "bot",
            name: tr!(l, "用机器人的令牌", "With a bot's token"),
            guide: vec![
                tr!(
                    l,
                    "1. 在 Telegram 里找到 @BotFather，发 /newbot，照它说的给机器人起名字。",
                    "1. In Telegram, find @BotFather, send /newbot and name the bot as it asks."
                ),
                tr!(
                    l,
                    "2. 它会回一串令牌，像 123456789:AAE…，整串复制到下面。谁拿到令牌谁就能用这个机器人，不要发给别人。",
                    "2. It replies with a token like 123456789:AAE…; copy all of it below. Whoever has the token can use the bot, so give it to nobody."
                ),
                tr!(
                    l,
                    "3. 给 Janus 单独建一个，不要用已经连着别的程序的机器人。",
                    "3. Make one for Janus alone, not one that another program already uses."
                ),
            ],
            inputs: vec![Input {
                key: "token",
                label: tr!(l, "机器人的令牌", "The bot's token"),
                placeholder: "123456789:AAE…".into(),
                secret: true,
                choices: vec![],
            }],
            button: tr!(l, "我知道了，连接 Telegram", "Got it, connect Telegram"),
            within: BIND_LIMIT,
        }],
        steps: vec![
            tr!(
                l,
                "用手机扫码，或者在这台电脑上打开链接",
                "Scan it with your phone, or open the link on this computer"
            ),
            tr!(l, "在和机器人的对话里点「开始」（Start）", "Press Start in the chat with the bot"),
            tr!(l, "回到这里，确认是你的账号", "Come back here and confirm the account is yours"),
        ],
        qr_label: tr!(l, "连接 Telegram 的二维码", "Code to connect Telegram"),
        open_link: tr!(l, "在这台电脑上打开", "Open on this computer"),
        say_label: String::new(),
        code_hint: String::new(),
        code_placeholder: String::new(),
        confirm: tr!(l, "是我，连接", "That's me, connect"),
        lapsed: tr!(
            l,
            "Telegram 说这个机器人的令牌已经失效，可能是在 @BotFather 那里换过令牌或者删了机器人。Telegram 里发的消息它收不到了。",
            "Telegram says this bot's token is no longer valid: it may have been revoked, or the bot deleted, at @BotFather. It no longer gets your Telegram messages."
        ),
        paused: String::new(),
        stopped: tr!(
            l,
            "在 @BotFather 那里拿到新的令牌，再重新连接。",
            "Get a new token from @BotFather, then connect again."
        ),
        reconnect: tr!(l, "用新的令牌重新连接", "connect again with a new token"),
        not_text: tr!(l, "暂时只能看文字、图片和文件。", "For now I can only read text, pictures and files."),
    }
}

fn stage(stage: &Stage, _: &Code, l: Lang) -> (String, String) {
    match stage {
        Stage::Starting => (tr!(l, "正在检查令牌…", "Checking the token…"), String::new()),
        Stage::Scan => (
            tr!(l, "打开和机器人的对话，点「开始」", "Open the chat with the bot and press Start"),
            tr!(
                l,
                "二维码只能用一次，过期会自动换新的。",
                "The code works once; an expired one is replaced by itself."
            ),
        ),
        Stage::Confirm { who } => (
            tr!(l, "连到 {who}？", "Connect to {who}?"),
            tr!(
                l,
                "这个账号点了「开始」。确认是你自己的再连接：连上之后它能替你做决定。",
                "This account pressed Start. Connect only if it is yours: from then on it decides for you."
            ),
        ),
        Stage::Scanned | Stage::Confirmed | Stage::Code { .. } | Stage::Typed(_) => {
            (tr!(l, "正在连接…", "Connecting…"), String::new())
        }
    }
}

fn again(l: Lang) -> String {
    tr!(l, "重新连接", "Connect Again")
}

/// What was given is no token, or one no bot has.
fn bad_token(l: Lang) -> Problem {
    Problem::user(
        l.pick("这个令牌不对", "This token is not right"),
        l.pick(
            "到 @BotFather 那里发 /mybots，选中机器人，点「API Token」，把整串重新复制过来。",
            "Send /mybots to @BotFather, pick the bot, choose API Token, and copy all of it again.",
        ),
    )
    .action(again(l), Target::Retry)
}

/// Another program receives what is sent to the bot. Janus changes nothing there.
fn taken(webhook: bool) -> Told {
    Arc::new(move |l| {
        match webhook {
        true => Problem::user(
            l.pick("这个机器人设了 webhook，消息发到了别处", "This bot has a webhook: its messages go elsewhere"),
            l.pick(
                "它可能正给别的程序用，Janus 不会动它。给 Janus 另建一个机器人；确定不用了，就自己删掉 webhook。",
                "Another program may be using it, so Janus leaves it alone. Make another bot for Janus, or delete the webhook yourself if nothing needs it.",
            ),
        ),
        false => Problem::user(
            l.pick("别的程序也在收这个机器人的消息", "Another program also receives this bot's messages"),
            l.pick(
                "一个机器人同时只能给一个程序用。停掉另一个（OpenClaw、另一台电脑上的 Janus 等），这里会自动接着收；或者给 Janus 另建一个机器人。",
                "A bot serves one program at a time. Stop the other (OpenClaw, Janus on another computer…) and this goes on by itself, or make another bot for Janus.",
            ),
        ),
    }
    })
}

/// Who sent `m`, when it is a person in their chat with the bot alone.
fn sender(m: &Value) -> Option<String> {
    let (from, chat) = (&m["from"], &m["chat"]);
    let id = from["id"].as_i64()?;
    (chat["type"] == "private" && chat["id"].as_i64() == Some(id) && from["is_bot"] != true).then(|| id.to_string())
}

/// What an account is called: 「小明（@ming）」.
fn called(user: &Value, l: Lang) -> String {
    let words = |k: &str| user[k].as_str().map(str::trim).filter(|s| !s.is_empty());
    let name = [words("first_name"), words("last_name")].into_iter().flatten().collect::<Vec<_>>().join(" ");
    match (name.as_str(), words("username")) {
        ("", Some(u)) => format!("@{u}"),
        ("", None) => user["id"].to_string(),
        (name, Some(u)) => tr!(l, "{name}（@{u}）", "{name} (@{u})"),
        (name, None) => name.to_string(),
    }
}

/// Whether the file `d` of a message is a picture the model can be shown.
fn is_picture(d: &Value) -> bool {
    matches!(d["mime_type"].as_str(), Some("image/png" | "image/jpeg" | "image/gif" | "image/webp"))
        && d["file_size"].as_u64().is_none_or(|n| n <= janus_model::attachments::MAX_IMAGE_BYTES as u64)
}

/// The file of `m`, a video or a piece of music too; none for a picture, and for what was said into the phone.
fn file_of(m: &Value) -> Option<Attached> {
    let (f, name) = [("document", "file"), ("video", "video.mp4"), ("audio", "audio.mp3")]
        .into_iter()
        .map(|(kind, name)| (&m[kind], name))
        .find(|(f, _)| f.is_object())
        .filter(|(f, _)| !is_picture(f))?;
    Some(Attached {
        name: f["file_name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(name).to_string(),
        size: f["file_size"].as_u64(),
        media: Media { at: f["file_id"].as_str()?.to_string(), key: None },
    })
}

/// The pictures of `m`: the largest size taken of a photo, or a file that is one.
fn picture_of(m: &Value) -> Option<Media> {
    let fits =
        |p: &&Value| p["file_size"].as_u64().is_none_or(|n| n <= janus_model::attachments::MAX_IMAGE_BYTES as u64);
    let photo = m["photo"].as_array().and_then(|sizes| sizes.iter().rfind(fits).or(sizes.first()));
    let file = Some(&m["document"]).filter(|d| is_picture(d));
    let at = photo.or(file)?["file_id"].as_str()?.to_string();
    Some(Media { at, key: None })
}

/// The words of two messages of an album, where each has some: a line after the other's.
fn both(before: Option<String>, more: Option<String>) -> Option<String> {
    match (before, more) {
        (Some(a), Some(b)) if !a.is_empty() && !b.is_empty() => Some(format!("{a}\n{b}")),
        (Some(a), Some(b)) => Some(a + &b),
        (a, b) => a.or(b),
    }
}

/// The messages of `updates`, an album one message. Their times keep the order they came in: Telegram gives
/// only the second.
fn incoming(updates: &[Value]) -> Vec<Incoming> {
    let mut out: Vec<(Option<&str>, Incoming)> = vec![];
    for m in updates.iter().map(|u| &u["message"]).filter(|m| m.is_object()) {
        let from = sender(m);
        let words = m["text"].as_str().or(m["caption"].as_str()).filter(|t| !t.trim().is_empty()).map(str::to_string);
        let file = file_of(m);
        // Somebody else wrote it, a picture or a file without a word too: passed on, or made by a bot they called
        // on in the chat (`@bot …`).
        let (text, passed_on) = match m["forward_origin"].is_object() || m["via_bot"].is_object() {
            true => (None, Some(words.unwrap_or_default())),
            false => (words, None),
        };
        let album = m["media_group_id"].as_str();
        if let (Some(_), Some((last, one))) = (album, out.last_mut())
            && *last == album
            && one.from == from
        {
            one.pictures.extend(picture_of(m));
            one.pictures.truncate(janus_model::attachments::MAX_IMAGES);
            one.files.extend(file);
            one.text = both(one.text.take(), text);
            one.passed_on = both(one.passed_on.take(), passed_on);
            continue;
        }
        let sent = m["date"].as_i64().map_or_else(now_ms, |s| (s * 1000 + 999).min(now_ms()));
        let at = out.last().map_or(sent, |(_, before)| sent.max(before.at + 1));
        let key = Some(format!("{}/{}", m["chat"]["id"], m["message_id"]));
        let pictures = picture_of(m).into_iter().collect();
        let (context, files) = (String::new(), file.into_iter().collect());
        out.push((album, Incoming { key, from, at, context, text, passed_on, pictures, files }));
    }
    out.into_iter().map(|(_, m)| m).collect()
}

/// The buttons pressed in `updates`.
fn presses(updates: &[Value]) -> Vec<Press> {
    let pressed = updates.iter().map(|u| &u["callback_query"]).filter(|q| q.is_object());
    pressed
        .filter_map(|q| {
            let m = &q["message"];
            let of = json!({ "from": q["from"], "chat": m["chat"] });
            Some(Press {
                key: q["id"].as_str().map(str::to_string),
                from: sender(&of),
                message: m["message_id"].as_i64()?.to_string(),
                data: q["data"].as_str()?.to_string(),
                ack: q["id"].as_str()?.to_string(),
            })
        })
        .collect()
}

/// The code a message that starts the bot carries (`/start <code>`); empty when it carries none.
fn started(m: &Value) -> Option<&str> {
    let said = m["text"].as_str()?.trim();
    let rest = said.strip_prefix("/start")?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

fn keyboard(buttons: &[Button]) -> Value {
    let row = |b: &Button| {
        let mut key = json!({ "text": b.label, "callback_data": b.press });
        match b.look {
            Look::Plain => {}
            Look::Main => key["style"] = json!("primary"),
            Look::Deny => key["style"] = json!("danger"),
        }
        json!([key])
    };
    json!({ "inline_keyboard": buttons.iter().map(row).collect::<Vec<_>>() })
}

fn unsent(f: Fault) -> Unsent {
    match f {
        Fault::Token => Unsent::Stale,
        Fault::Wait(long) => Unsent::Wait(long),
        Fault::Refused(why) => Unsent::Refused(why),
        Fault::TooBig => Unsent::TooBig,
        f @ (Fault::Taken { .. } | Fault::Failed(_)) => Unsent::Failed(f.why()),
    }
}

/// Telegram, with the bot each connection is of.
// @project-doc docs/domains/20261206-steward_channels.md#telegram
pub(super) struct Telegram {
    api: Api,
}

impl Telegram {
    pub(super) fn new(start: &str) -> Result<Telegram> {
        Ok(Telegram { api: Api::new(start)? })
    }

    /// Ask `method` what `part` says with `to` naming where it goes; plain when its formatting is not taken.
    async fn put(&self, token: &str, method: &str, to: Value, part: &Part) -> Result<Value, Fault> {
        let mut ask = to;
        ask["text"] = json!(part.text);
        ask["link_preview_options"] = json!({ "is_disabled": true });
        if !part.buttons.is_empty() {
            ask["reply_markup"] = keyboard(&part.buttons);
        }
        if part.markdown {
            let mut shown = ask.clone();
            shown["text"] = json!(format::html(&part.text));
            shown["parse_mode"] = json!("HTML");
            match self.api.call(token, method, &shown, Duration::ZERO).await {
                // Changed to what it is already: as asked.
                Err(Fault::Refused(why)) if !why.contains("not modified") && why.starts_with("400") => {
                    super::ChannelKind::Telegram.log(format!("带格式的没收下，改发纯文本：{why}"));
                }
                done => return done,
            }
        }
        self.api.call(token, method, &ask, Duration::ZERO).await
    }

    async fn tell(&self, token: &str, user: &str, text: String) {
        let part = Part { text, markdown: false, buttons: vec![] };
        if let Err(f) = self.put(token, "sendMessage", json!({ "chat_id": user }), &part).await {
            super::ChannelKind::Telegram.log(format!("没发出去：{}", f.why()));
        }
    }

    /// Tell whoever wrote one of `got` in their own chat with the bot, without the code, where the code is: each
    /// once in a binding and `SHOWN_MAX` of them (`shown`, who was). It says nothing of whose Janus this is, and
    /// makes nobody the one being bound. Not told in time, they are not told again.
    async fn show_the_way(&self, token: &str, got: &[Value], shown: &mut Vec<String>) {
        let way = "还没连上。到电脑上的 Janus 里，用那里显示的二维码或链接打开这个对话，再点「开始」。 / \
                   Not connected yet. Open this chat with the code or link shown in Janus on the computer, then press Start.";
        let telling = async {
            for who in got.iter().filter_map(|u| sender(&u["message"])) {
                if shown.len() < SHOWN_MAX && !shown.contains(&who) {
                    shown.push(who.clone());
                    self.tell(token, &who, way.into()).await;
                }
            }
        };
        if tokio::time::timeout(SHOWN_WITHIN, telling).await.is_err() {
            super::ChannelKind::Telegram.log("告诉对方怎样连接时等太久，没等到结果");
        }
    }

    async fn bind_by_token(&self, desk: &Desk) -> Result<Bound, BindError> {
        let token = desk.given("token").to_string();
        if !api::is_token(&token) {
            return Err(BindError::told(bad_token));
        }
        let ask = |method: &'static str| {
            let token = &token;
            async move {
                self.api.call(token, method, &json!({}), Duration::ZERO).await.map_err(|f| match f {
                    Fault::Token => BindError::told(bad_token),
                    f => BindError::Failed(f.why()),
                })
            }
        };
        let me = ask("getMe").await?;
        let name = me["username"].as_str().ok_or_else(|| anyhow!("Telegram 没有说这个机器人叫什么"))?.to_string();
        // Receiving would fail, and deleting it would cut off whoever set it.
        if ask("getWebhookInfo").await?["url"].as_str().is_some_and(|u| !u.is_empty()) {
            return Err(BindError::Told(taken(true)));
        }
        let l = desk.language();
        let (user, cursor) = self.answered(desk, &token, &name).await?;
        let (id, who) = (user["id"].to_string(), called(&user, l));
        self.tell(
            &token,
            &id,
            tr!(l, "回到电脑上的 Janus，确认是你。", "Go back to Janus on your computer and confirm it is you."),
        )
        .await;
        desk.confirm(who.clone()).await;
        self.tell(
            &token,
            &id,
            tr!(l, "连上了。有什么事，直接在这里说。", "Connected. Write here whenever you need something."),
        )
        .await;
        Ok(Bound {
            bot_id: me["id"].to_string(),
            bot_name: format!("@{name}"),
            user_id: id,
            user_name: who,
            base_url: self.api.start().to_string(),
            protocol: "bot-api",
            token,
            cursor,
        })
    }

    /// Show a code until somebody starts the bot with it: who, and where receiving goes on after. A code is
    /// answered once, while it is the one shown. Who writes anything else is told where the code is.
    async fn answered(&self, desk: &Desk, token: &str, bot: &str) -> Result<(Value, String), BindError> {
        let (mut cursor, mut taken_by, mut failed, mut shown) = (String::new(), 0, 0, vec![]);
        loop {
            let code = hex(&random_bytes::<16>()?);
            let link = format!("https://t.me/{bot}?start={code}");
            desk.show_code(Code { qr: Some(link.clone()), link: Some(link), ..Code::default() });
            let made = Instant::now();
            while made.elapsed() < CODE_LIFE {
                let got = match self.api.updates(token, &cursor, CODE_POLL).await {
                    Ok(got) => got,
                    Err(Fault::Token) => return Err(BindError::told(bad_token)),
                    Err(Fault::Taken { webhook }) => {
                        taken_by += 1;
                        if webhook || taken_by >= TAKEN_MAX {
                            return Err(BindError::Told(taken(webhook)));
                        }
                        tokio::time::sleep(BIND_STEP * 2).await;
                        continue;
                    }
                    Err(Fault::Wait(long)) => {
                        tokio::time::sleep(long).await;
                        continue;
                    }
                    Err(f) => {
                        failed += 1;
                        if failed >= FAILED_MAX {
                            return Err(BindError::Failed(f.why()));
                        }
                        super::ChannelKind::Telegram.log(format!("等人点「开始」时没连上：{}", f.why()));
                        tokio::time::sleep(BIND_STEP * 3).await;
                        continue;
                    }
                };
                (taken_by, failed) = (0, 0);
                let by = |u: &Value| {
                    let m = &u["message"];
                    sender(m).is_some() && started(m) == Some(code.as_str())
                };
                let found = got.iter().position(by);
                // What came after it is the person's first words, left to receiving.
                if let Some(next) = api::after(&got[..found.map_or(got.len(), |i| i + 1)]) {
                    cursor = next;
                }
                if let Some(i) = found {
                    return Ok((got[i]["message"]["from"].clone(), cursor));
                }
                self.show_the_way(token, &got, &mut shown).await;
                if CODE_POLL.is_zero() {
                    tokio::time::sleep(BIND_STEP).await;
                }
            }
        }
    }
}

impl Channel for Telegram {
    fn bind<'a>(&'a self, desk: &'a Desk) -> Later<'a, Result<Bound, BindError>> {
        Box::pin(self.bind_by_token(desk))
    }

    fn poll<'a>(&'a self, c: &'a Creds, cursor: &'a str, wait: Duration) -> Later<'a, Polled> {
        Box::pin(async move {
            let mut got = match self.api.updates(&c.token, cursor, wait).await {
                Ok(got) => got,
                Err(Fault::Token) => return Polled::Stale,
                Err(Fault::Taken { webhook }) => return Polled::Told(taken(webhook)),
                Err(Fault::Wait(long)) => return Polled::Wait(long),
                Err(f) => return Polled::Failed(f.why()),
            };
            let in_album = |got: &[Value]| got.last().is_some_and(|u| u["message"]["media_group_id"].is_string());
            while in_album(&got) {
                tokio::time::sleep(ALBUM).await;
                // From where these were asked for, so they come again with the rest: asked for what is after
                // them, Telegram drops them, and they are not kept yet.
                match self.api.updates(&c.token, cursor, Duration::ZERO).await {
                    Ok(more) if more.len() > got.len() => got = more,
                    // Those here are kept all the same.
                    _ => break,
                }
            }
            let cursor = api::after(&got).unwrap_or_default();
            // Starting the bot again says nothing to answer.
            let start = |u: &Value| started(&u["message"]).is_some();
            if got.iter().any(|u| start(u) && sender(&u["message"]).as_ref() == Some(&c.link.user_id)) {
                let hello = "已经连着，直接说就行。 / Already connected: just write here.";
                self.tell(&c.token, &c.link.user_id, hello.into()).await;
            }
            got.retain(|u| !start(u));
            if got.is_empty() && cfg!(test) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Polled::Batch(Batch { messages: incoming(&got), presses: presses(&got), cursor, next_wait: None })
        })
    }

    fn fetch<'a>(&'a self, c: &'a Creds, m: &'a Media, into: &'a mut Taking<'_>) -> Later<'a, Result<(), Unfetched>> {
        Box::pin(self.api.fetch(&c.token, &m.at, into))
    }

    fn send<'a>(
        &'a self,
        c: &'a Creds,
        _: &'a ReplyTo,
        _: &'a str,
        part: &'a Part,
    ) -> Later<'a, Result<Option<String>, Unsent>> {
        Box::pin(async move {
            // Telegram takes no message without words.
            if part.text.trim().is_empty() {
                return Ok(None);
            }
            let sent = self.put(&c.token, "sendMessage", json!({ "chat_id": c.link.user_id }), part).await;
            sent.map(|m| m["message_id"].as_i64().map(|n| n.to_string())).map_err(unsent)
        })
    }

    /// Nothing names a message to Telegram: one whose answer was lost on the way comes twice.
    fn give<'a>(
        &'a self,
        c: &'a Creds,
        _: &'a ReplyTo,
        _: &'a str,
        file: &'a Giving<'_>,
    ) -> Later<'a, Result<(), Unsent>> {
        Box::pin(async move { self.api.give(&c.token, &c.link.user_id, file).await.map_err(unsent) })
    }

    fn edit<'a>(&'a self, c: &'a Creds, sent: &'a str, part: &'a Part) -> Later<'a, Result<(), Unsent>> {
        Box::pin(async move {
            let Ok(message) = sent.parse::<i64>() else { return Err(Unsent::Refused("没有这条消息".into())) };
            let to = json!({ "chat_id": c.link.user_id, "message_id": message });
            match self.put(&c.token, "editMessageText", to, part).await {
                Err(Fault::Refused(why)) if why.contains("not modified") => Ok(()),
                done => done.map(|_| ()).map_err(unsent),
            }
        })
    }

    fn pressed<'a>(&'a self, c: &'a Creds, ack: &'a str, said: &'a str) -> Later<'a, ()> {
        Box::pin(async move {
            let ask = json!({ "callback_query_id": ack, "text": said });
            if let Err(f) = self.api.call(&c.token, "answerCallbackQuery", &ask, Duration::ZERO).await {
                super::ChannelKind::Telegram.log(format!("没回应按钮：{}", f.why()));
            }
        })
    }

    /// Showing it takes nothing.
    fn typing_ticket<'a>(&'a self, _: &'a Creds, _: &'a ReplyTo) -> Later<'a, Option<String>> {
        Box::pin(async { Some(String::new()) })
    }

    /// It stops by itself, with the answer or after a few seconds.
    fn typing<'a>(&'a self, c: &'a Creds, _: &'a str, on: bool) -> Later<'a, ()> {
        Box::pin(async move {
            if on {
                let ask = json!({ "chat_id": c.link.user_id, "action": "typing" });
                self.api.call(&c.token, "sendChatAction", &ask, Duration::ZERO).await.ok();
            }
        })
    }

    /// Telegram is told nothing of it: each poll says so.
    fn receiving<'a>(&'a self, _: &'a Creds, _: bool) -> Later<'a, bool> {
        Box::pin(async { true })
    }
}
