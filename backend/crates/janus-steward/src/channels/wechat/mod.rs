//! WeChat: the person scans a code with their phone to bind their own ClawBot (Tencent's iLink Bot
//! API, `ilink`). WeChat takes what a ClawBot sends only within 24 hours of the person's latest
//! message, each part with the context of a message of theirs, and shows plain text only.

pub(crate) mod ilink;

use super::Words;
use super::bind::BIND_STEP;
use super::{
    Batch, BindError, Bound, Channel, Code, Creds, Desk, Giving, Later, MB, Media, Part, Polled, ReplyTo, Stage,
    Taking, Traits, Unfetched, Unsent, Way,
};
use anyhow::{Context, Result};
use ilink::{Ilink, PROTOCOL, STALE_TOKEN};
use janus_base::lang::Lang;
use janus_base::problem::{Problem, Target};
use janus_base::tr;
use std::time::Duration;

/// How many codes one binding shows at most (the first and two new ones), as openclaw-weixin.
const CODES_MAX: u32 = 3;

pub(super) static TRAITS: Traits = Traits {
    name: |l| l.pick("微信", "WeChat"),
    window: Some(24 * 3600 * 1000),
    text_max: ilink::TEXT_MAX,
    measure: |_| 1,
    markdown: false,
    buttons: false,
    typing_every: if cfg!(test) { Duration::from_millis(50) } else { Duration::from_secs(5) },
    lapse_retry: Some(3600 * 1000),
    long_poll: ilink::LONG_POLL,
    // No limit is in the plugin's documents; its own client takes up to this much.
    take_max: 100 * MB,
    // Nor is one for sending: what the servers answer is what counts.
    give_max: 100 * MB,
    permit: None,
    words,
    stage,
};

fn words(l: Lang) -> Words {
    Words {
        servers: tr!(
            l,
            "连上之后，你在微信里发给它的话和它的回答都会经过微信的服务器。它的回答可能写到它从你的通知、会话、文件里读到的内容。",
            "Once connected, what you write to it in WeChat and its answers go through WeChat's servers. Its answers may mention what it read in your notifications, sessions and files."
        ),
        only: tr!(
            l,
            "只认你扫码的这个微信号发来的消息，别人发的不处理。",
            "Only the WeChat account that scans is listened to; anyone else's messages are ignored."
        ),
        connect: tr!(
            l,
            "用手机微信扫码，连到你的微信 ClawBot。需要微信 8.0.70 以上，并且已经开通 ClawBot。",
            "Scan with WeChat on your phone to connect your WeChat ClawBot. Needs WeChat 8.0.70 or later with ClawBot turned on."
        ),
        ways: vec![Way {
            id: "scan",
            name: tr!(l, "扫码连接", "Scan a code"),
            guide: vec![],
            inputs: vec![],
            button: tr!(l, "我知道了，连接微信", "Got it, connect WeChat"),
            within: super::bind::BIND_LIMIT,
        }],
        steps: vec![
            tr!(l, "在手机上确认连接", "Confirm on your phone"),
            tr!(l, "如果手机上显示一串数字，这里会让你输入", "If the phone shows a number, you type it here"),
            tr!(l, "二维码过期会自动换新的，一共最多 3 张", "An expired code is replaced by itself, 3 codes at most"),
        ],
        qr_label: tr!(l, "连接微信的二维码", "Code to connect WeChat"),
        open_link: String::new(),
        say_label: String::new(),
        confirm: String::new(),
        code_hint: tr!(
            l,
            "数字不对会让你重输；错太多次会换一张二维码",
            "A wrong number can be typed again; too many and a new code comes"
        ),
        code_placeholder: tr!(l, "数字", "Number"),
        lapsed: tr!(
            l,
            "微信说这次连接已经失效（可能在别处连了这个微信号，或者太久没用）。微信里发的消息它收不到了，重新连接就好。",
            "WeChat says this connection is no longer valid (the account may be connected elsewhere, or unused for too long). It no longer gets your WeChat messages; connect again."
        ),
        paused: tr!(
            l,
            "一小时后会自动再试一次；也可以现在重新扫码。",
            "It tries once more in an hour; or scan again now."
        ),
        stopped: tr!(
            l,
            "一小时后又试了一次，仍然失效。重新扫码连接。",
            "It tried again after an hour and it is still lapsed. Scan again to connect."
        ),
        reconnect: tr!(l, "重新扫码连接", "scan the code again"),
        not_text: tr!(
            l,
            "暂时只能看文字、语音、图片和文件。",
            "For now I can only read text, voice messages, pictures and files."
        ),
    }
}

fn stage(stage: &Stage, _: &Code, l: Lang) -> (String, String) {
    let code = tr!(l, "输入手机微信上显示的数字", "Type the number WeChat shows on your phone");
    match stage {
        Stage::Starting => (tr!(l, "正在取二维码…", "Getting a code…"), String::new()),
        Stage::Scan => {
            (tr!(l, "打开手机微信，扫这个二维码", "Scan this code with WeChat on your phone"), String::new())
        }
        Stage::Scanned | Stage::Typed(_) | Stage::Confirm { .. } | Stage::Confirmed => {
            (tr!(l, "已扫码，在手机上确认连接", "Scanned: confirm on your phone"), String::new())
        }
        Stage::Code { wrong: true } => {
            (code, tr!(l, "数字不对，重新输入。", "That number did not match; type it again."))
        }
        Stage::Code { wrong: false } => {
            (code, tr!(l, "微信要确认是你本人在连接。", "WeChat checks that it is you connecting."))
        }
    }
}

fn again(l: Lang) -> String {
    tr!(l, "重新连接", "Connect Again")
}

/// The code expired more times than it is renewed.
fn expired(l: Lang) -> Problem {
    Problem::user(
        l.pick("二维码多次过期，连接停下了", "The code expired too many times"),
        l.pick(
            "点「重新连接」，出新码后尽快用微信扫。",
            "Choose Connect Again and scan the new code with WeChat soon.",
        ),
    )
    .action(again(l), Target::Retry)
}

/// The number was wrong too often.
fn blocked(l: Lang) -> Problem {
    Problem::wait(
        l.pick("数字输错太多次，连接停下了", "The number was wrong too many times"),
        l.pick("过一会儿再连接，输入微信里显示的数字。", "Connect again in a while, entering the number WeChat shows."),
    )
}

/// iLink says the ClawBot is bound already and gives no new token.
fn already_bound(l: Lang) -> Problem {
    Problem::user(
        l.pick("这个 ClawBot 已经连在别处了", "This ClawBot is connected elsewhere"),
        l.pick(
            "微信没有给出新的凭据。先在原来连着的地方（OpenClaw、Hermes 等）断开，再回来连接。",
            "WeChat gives no new credentials. Disconnect it where it is connected (OpenClaw, Hermes…), then connect here again.",
        ),
    )
    .action(again(l), Target::Retry)
}

impl Ilink {
    async fn bind_by_code(&self, desk: &Desk) -> Result<Bound, BindError> {
        let start = self.start().to_string();
        let (mut qrcode, content) = self.qrcode(&start).await?;
        desk.show_code(Code { qr: Some(content), ..Code::default() });
        let mut base = start.clone();
        let mut codes = 1;
        loop {
            // A number typed goes with every poll until iLink says something other than `wait`, as
            // openclaw-weixin does: one answered `wait` did not take it.
            let st = self.qrcode_status(&base, &qrcode, desk.typed().as_deref()).await;
            let status = st["status"].as_str().unwrap_or("wait");
            match status {
                "scaned" => desk.show(Stage::Scanned),
                s if s.contains("need_verifycode") => {
                    // The next poll carries the number.
                    desk.ask_code().await;
                    continue;
                }
                "expired" | "verify_code_blocked" => {
                    codes += 1;
                    if codes > CODES_MAX {
                        return Err(BindError::told(if status == "expired" { expired } else { blocked }));
                    }
                    let (next, content) = self.qrcode(&start).await?;
                    qrcode = next;
                    desk.show_code(Code { qr: Some(content), ..Code::default() });
                }
                "scaned_but_redirect" => {
                    let host = st["redirect_host"].as_str().unwrap_or_default();
                    let scheme = if start.starts_with("https://") { "https" } else { "http" };
                    let next = format!("{scheme}://{host}");
                    if !host.is_empty() && !host.contains(['/', '?', '#', '@']) && self.allows(&next) {
                        base = next;
                    }
                }
                // Bound already, and iLink gives no new token: the person disconnects it where it is.
                "binded_redirect" => return Err(BindError::told(already_bound)),
                "confirmed" => return Ok(self.confirmed(&st, &base)?),
                _ => {}
            }
            tokio::time::sleep(BIND_STEP).await;
        }
    }

    /// The binding `st` confirms, polled at `polled`.
    pub(in crate::channels) fn confirmed(&self, st: &serde_json::Value, polled: &str) -> Result<Bound> {
        let field = |k: &str| st[k].as_str().map(str::trim).filter(|s| !s.is_empty());
        let token = field("bot_token").context("微信确认了连接，但没有给出凭据")?;
        let bot_id = field("ilink_bot_id").context("微信确认了连接，但没有给出 ClawBot 的账号")?;
        let user_id = field("ilink_user_id").context("微信确认了连接，但没有说是谁扫的码")?;
        let base_url = field("baseurl").unwrap_or(polled).trim_end_matches('/').to_string();
        if !self.allows(&base_url) {
            anyhow::bail!("微信给的接口地址不是腾讯的 HTTPS 地址，不连接");
        }
        Ok(Bound {
            bot_id: bot_id.to_string(),
            bot_name: String::new(),
            user_id: user_id.to_string(),
            user_name: String::new(),
            base_url,
            protocol: PROTOCOL,
            token: token.to_string(),
            cursor: String::new(),
        })
    }
}

impl Channel for Ilink {
    fn bind<'a>(&'a self, desk: &'a Desk) -> Later<'a, Result<Bound, BindError>> {
        Box::pin(self.bind_by_code(desk))
    }

    fn poll<'a>(&'a self, c: &'a Creds, cursor: &'a str, wait: Duration) -> Later<'a, Polled> {
        Box::pin(async move {
            match self.updates(&c.link.base_url, &c.token, cursor, wait).await {
                // Nothing came before the poll ended: nothing to keep, and nothing said about
                // the token either.
                Ok(None) => Polled::Nothing,
                Ok(Some(u)) => match u.error {
                    None => Polled::Batch(Batch {
                        messages: u.messages,
                        presses: vec![],
                        cursor: u.cursor,
                        next_wait: u.next_wait,
                    }),
                    Some(STALE_TOKEN) => Polled::Stale,
                    Some(ret) => Polled::Failed(format!("ret {ret}")),
                },
                Err(e) => Polled::Failed(format!("{e:#}")),
            }
        })
    }

    fn fetch<'a>(&'a self, _: &'a Creds, m: &'a Media, into: &'a mut Taking<'_>) -> Later<'a, Result<(), Unfetched>> {
        Box::pin(self.fetch_media(m, into))
    }

    fn send<'a>(
        &'a self,
        c: &'a Creds,
        to: &'a ReplyTo,
        id: &'a str,
        part: &'a Part,
    ) -> Later<'a, Result<Option<String>, Unsent>> {
        Box::pin(async move {
            let (base, user) = (&c.link.base_url, &c.link.user_id);
            match self.send_text(base, &c.token, user, &to.context, id, &part.text).await {
                Ok(None) => Ok(None),
                Ok(Some(STALE_TOKEN)) => Err(Unsent::Stale),
                Ok(Some(ret)) => Err(Unsent::Refused(format!("ret {ret}"))),
                Err(e) => Err(Unsent::Failed(format!("{e:#}"))),
            }
        })
    }

    fn give<'a>(
        &'a self,
        c: &'a Creds,
        to: &'a ReplyTo,
        id: &'a str,
        file: &'a Giving<'_>,
    ) -> Later<'a, Result<(), Unsent>> {
        Box::pin(Ilink::give(self, &c.link.base_url, &c.token, &c.link.user_id, &to.context, id, file))
    }

    /// A ClawBot's messages have no buttons and do not change.
    fn edit<'a>(&'a self, _: &'a Creds, _: &'a str, _: &'a Part) -> Later<'a, Result<(), Unsent>> {
        Box::pin(async { Ok(()) })
    }

    fn pressed<'a>(&'a self, _: &'a Creds, _: &'a str, _: &'a str) -> Later<'a, ()> {
        Box::pin(async {})
    }

    fn typing_ticket<'a>(&'a self, c: &'a Creds, to: &'a ReplyTo) -> Later<'a, Option<String>> {
        Box::pin(self.ticket(&c.link.base_url, &c.token, &c.link.user_id, &to.context))
    }

    fn typing<'a>(&'a self, c: &'a Creds, ticket: &'a str, on: bool) -> Later<'a, ()> {
        Box::pin(self.show_typing(&c.link.base_url, &c.token, &c.link.user_id, ticket, on))
    }

    fn receiving<'a>(&'a self, c: &'a Creds, on: bool) -> Later<'a, bool> {
        Box::pin(self.notify(&c.link.base_url, &c.token, on))
    }
}
