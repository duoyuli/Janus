//! Binding an app of the person's own on Feishu or Lark. By scanning a code: the device authorization
//! (RFC 8628) of `registerApp` in `@larksuiteoapi/node-sdk` 1.77.0. The person opens the page on their
//! phone, sees what the app may do and agrees; the app's id and secret, and who they are, come back to the
//! poll started here. Or by hand, with the id and secret of an app they made: nothing then says who
//! they are, so it is whoever sends the bot the number shown here (`who_says`).

use super::api::{App, PROTOCOL, Site, Trouble};
use super::message::{PRESSED, SAID};
use super::{Feishu, Line, Part, log, message};
use crate::channels::bind::{BIND_LIMIT, BIND_STEP};
use crate::channels::{BindError, Bound, Code, Desk, Input, Polled, Stage, Way};
use anyhow::{Context, Result};
use base64::Engine;
use janus_base::lang::Lang;
use janus_base::problem::{Problem, Target};
use janus_base::text::one_line;
use janus_base::tr;
use reqwest::Method;
use serde_json::{Value, json};
use std::io::Write;
use std::time::Duration;

const PATH: &str = "/oauth/v1/app/registration";
/// The longest pause between two polls, whatever the platform asks for.
const PAUSE_MAX: Duration = Duration::from_secs(60);

/// All the app may do, and no more: read what the person writes to it alone with the pictures and files in
/// it, write to them (and change what it wrote), send them files, and show that it is working on an answer.
const SCOPES: [&str; 5] = [
    "im:message.p2p_msg:readonly",
    "im:message:readonly",
    "im:message:send_as_bot",
    UPLOAD,
    "im:message.reactions:write_only",
];
/// What putting a file on the platform takes, to send it.
pub(super) const UPLOAD: &str = "im:resource:upload";

/// What the lines of the way by hand are asked for by.
const ID: &str = "app";
const SECRET: &str = "secret";
const SITE: &str = "site";

/// How long there is to set the app up on the platform and publish it, which takes Janus connected.
const BY_HAND: Duration = Duration::from_secs(60 * 60);

/// How many wrong numbers end a binding: one in two hundred thousand that someone else's guess is it.
const WRONG_MAX: u32 = 5;
/// The longest one wait for the number lasts.
const LISTEN: Duration = Duration::from_secs(60);

pub(super) fn ways(l: Lang) -> Vec<Way> {
    let scopes = SCOPES.join(if l == Lang::Zh { "、" } else { ", " });
    vec![
        Way {
            id: "scan",
            name: tr!(l, "扫码创建", "Scan to create one"),
            guide: vec![],
            inputs: vec![],
            button: tr!(l, "我知道了，连接飞书", "Got it, connect Feishu"),
            within: BIND_LIMIT,
        },
        Way {
            id: "app",
            name: tr!(l, "用已有的应用", "Use an app you have"),
            guide: vec![
                tr!(
                    l,
                    "1. 在开放平台（飞书 open.feishu.cn，Lark open.larksuite.com）创建企业自建应用，添加「机器人」能力。",
                    "1. On the open platform (Feishu: open.feishu.cn, Lark: open.larksuite.com) create a custom app and add the Bot capability."
                ),
                tr!(
                    l,
                    "2. 在「权限管理」里开通这几项应用权限，别的不用开：{scopes}。",
                    "2. Under Permissions, turn on these tenant permissions and no others: {scopes}."
                ),
                tr!(
                    l,
                    "3. 在「凭证与基础信息」里复制 App ID 和 App Secret，填在下面。",
                    "3. Copy the App ID and App Secret from Credentials & Basic Info and fill them in below."
                ),
                tr!(
                    l,
                    "这个应用只给 Janus 用：同时连着别的程序时，飞书会把一部分消息交给那边。",
                    "Keep this app for Janus alone: with another program connected too, Feishu hands some of the messages to that one."
                ),
            ],
            inputs: vec![
                Input {
                    key: SITE,
                    label: tr!(l, "平台", "Platform"),
                    placeholder: String::new(),
                    secret: false,
                    choices: vec![("feishu", tr!(l, "飞书", "Feishu")), ("lark", "Lark".into())],
                },
                Input { key: ID, label: "App ID".into(), placeholder: "cli_".into(), secret: false, choices: vec![] },
                Input {
                    key: SECRET,
                    label: "App Secret".into(),
                    placeholder: String::new(),
                    secret: true,
                    choices: vec![],
                },
            ],
            button: tr!(l, "我知道了，连接飞书", "Got it, connect Feishu"),
            within: BY_HAND,
        },
    ]
}

/// What the page offers the person to agree to, as the SDK's `encodeAddons` writes it: not the
/// platform's usual app, which may do much more, but one that may do `SCOPES`.
fn addons() -> Result<String> {
    let wants = json!({
        "preset": false,
        "scopes": { "tenant": SCOPES },
        "events": { "items": { "tenant": [SAID] } },
        "callbacks": { "items": [PRESSED] },
    });
    let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
    gz.write_all(wants.to_string().as_bytes())?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(gz.finish()?))
}

/// What one poll says.
#[derive(Debug, PartialEq)]
enum Answer {
    /// Not yet; ask less often when told so.
    Wait {
        slower: bool,
    },
    /// The person is on Lark: the rest is asked there.
    OnLark,
    Made {
        id: String,
        secret: String,
        person: Option<String>,
    },
    Refused,
    Expired,
    Else(String),
}

fn read(v: &Value, site: Site) -> Answer {
    let who = &v["user_info"];
    if site == Site::Feishu && who["tenant_brand"] == "lark" {
        return Answer::OnLark;
    }
    let secret = v["client_secret"].as_str().filter(|s| (1..=256).contains(&s.len()));
    if let (Some(id), Some(secret)) = (message::id(&v["client_id"]), secret) {
        let person = message::id(&who["open_id"]).map(str::to_string);
        return Answer::Made { id: id.to_string(), secret: secret.to_string(), person };
    }
    match v["error"].as_str().unwrap_or_default() {
        "" | "authorization_pending" => Answer::Wait { slower: false },
        "slow_down" => Answer::Wait { slower: true },
        "access_denied" => Answer::Refused,
        "expired_token" => Answer::Expired,
        // Its name only: what it says with it is not ours to show.
        other => Answer::Else(other.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect()),
    }
}

fn again(l: Lang) -> String {
    tr!(l, "重新连接", "Connect Again")
}

fn refused(l: Lang) -> Problem {
    Problem::user(
        l.pick("你在手机上没有同意创建应用", "Creating the app was declined on your phone"),
        l.pick(
            "点「重新连接」，扫码后在手机上同意。如果公司不让自己创建应用，要请管理员放行。",
            "Choose Connect Again, scan, and agree on your phone. If your company does not let you create apps, ask an admin.",
        ),
    )
    .action(again(l), Target::Retry)
}

fn expired(l: Lang) -> Problem {
    Problem::user(
        l.pick("二维码过期了", "The code expired"),
        l.pick("点「重新连接」，出新码后尽快扫。", "Choose Connect Again and scan the new code soon."),
    )
    .action(again(l), Target::Retry)
}

/// The id and secret filled in do not open an app there.
fn not_taken(l: Lang) -> Problem {
    Problem::user(
        l.pick("飞书不认这个 App ID 和 App Secret", "Feishu does not take this App ID and App Secret"),
        l.pick(
            "核对是不是从同一个应用复制的、平台有没有选对（飞书还是 Lark）、应用有没有停用，再重新连接。",
            "Check that both are of the same app, that the platform (Feishu or Lark) is right and the app is not turned off, then connect again.",
        ),
    )
    .action(again(l), Target::Retry)
}

fn wrong_number(l: Lang) -> Problem {
    Problem::user(
        l.pick("机器人收到的数字错了太多次，连接停下了", "The bot got a wrong number too many times"),
        l.pick(
            "点「重新连接」，把新的数字单独发给机器人。",
            "Choose Connect Again and send the bot the new number, in a chat with it alone.",
        ),
    )
    .action(again(l), Target::Retry)
}

impl Feishu {
    /// Bind by the way the person chose: the app is theirs either way, and so is the one account listened to.
    pub(super) async fn bind_app(&self, desk: &Desk) -> Result<Bound, BindError> {
        let (app, person) = match desk.given(ID) {
            "" => self.scanned(desk).await?,
            id => (self.filled_in(desk, id).await?, None),
        };
        let person = match person {
            Some(p) => p,
            None => {
                // What is left to do for an app filled in is done on the platform's own page.
                let link = (!desk.given(ID).is_empty()).then(|| format!("{}/app", app.base));
                self.who_says(desk, &app, link).await?
            }
        };
        desk.show(Stage::Scanned);
        let name = self.name(&app).await;
        self.say_hello(&app, &person, desk.language()).await;
        Ok(Bound {
            bot_id: app.id,
            bot_name: name,
            user_id: person,
            // Their name there takes a permission of its own to read: it is not asked for.
            user_name: String::new(),
            base_url: app.base,
            protocol: PROTOCOL,
            token: app.secret,
            cursor: String::new(),
        })
    }

    /// The app `id` the person filled in, once the platform takes it with its secret.
    async fn filled_in(&self, desk: &Desk, id: &str) -> Result<App, BindError> {
        let site = if desk.given(SITE) == "lark" { Site::Lark } else { Site::Feishu };
        let app = App { base: self.api.places.open(site), id: id.to_string(), secret: desk.given(SECRET).to_string() };
        if message::id(&json!(id)).is_none() {
            return Err(BindError::told(not_taken));
        }
        match self.api.token(&app, None).await {
            Ok(_) => Ok(app),
            Err(Trouble::Stale(_) | Trouble::Off(_)) => Err(BindError::told(not_taken)),
            Err(t) => Err(BindError::Failed(t.to_string())),
        }
    }

    /// Who the person is: whoever sends the bot, alone, the number shown to them here. What else comes
    /// meanwhile is not looked at, and nobody else sees the number.
    async fn who_says(&self, desk: &Desk, app: &App, link: Option<String>) -> Result<String, BindError> {
        let number = format!("{:06}", u32::from_be_bytes(janus_base::util::random_bytes()?) % 1_000_000);
        desk.show_code(Code { qr: None, link, say: Some(number.clone()) });
        // Of this binding alone: dropped with it, when the person cancels too.
        let (mut line, mut cursor, mut wrong) = (Line::new(""), String::new(), 0);
        loop {
            let batch = match self.listen(&mut line, app, &cursor, LISTEN).await {
                Polled::Batch(b) => b,
                Polled::Nothing => continue,
                Polled::Stale => return Err(BindError::told(not_taken)),
                Polled::Told(told) => return Err(BindError::Told(told)),
                Polled::Wait(long) => {
                    tokio::time::sleep(long).await;
                    continue;
                }
                Polled::Failed(why) => {
                    log(format!("等数字时没连上：{why}"));
                    tokio::time::sleep(BIND_STEP * 3).await;
                    continue;
                }
            };
            if !batch.cursor.is_empty() {
                cursor = batch.cursor;
            }
            for m in batch.messages {
                let (Some(from), Some(text)) = (m.from, m.text) else { continue };
                let text = text.trim();
                if text == number {
                    // Told it arrived, the platform does not hand it to the connection that follows.
                    self.listen(&mut line, app, &cursor, Duration::ZERO).await;
                    line.close().await;
                    return Ok(from);
                }
                if text.len() == number.len() && text.bytes().all(|b| b.is_ascii_digit()) {
                    wrong += 1;
                    if wrong >= WRONG_MAX {
                        return Err(BindError::told(wrong_number));
                    }
                }
            }
        }
    }

    /// What the bot is called; empty when the platform does not say.
    async fn name(&self, app: &App) -> String {
        match self.api.call(app, Method::GET, "/open-apis/bot/v3/info", None, "查机器人的名字").await {
            Ok(v) => one_line(v["bot"]["app_name"].as_str().unwrap_or_default(), 60),
            Err(t) => {
                log(format!("没查到机器人的名字：{t}"));
                String::new()
            }
        }
    }

    /// By scanning: show the page's code, and wait for the app the person makes there.
    async fn scanned(&self, desk: &Desk) -> Result<(App, Option<String>), BindError> {
        let l = desk.language();
        let mut site = Site::Feishu;
        let ask = [
            ("action", "begin"),
            ("archetype", "PersonalAgent"),
            ("auth_method", "client_secret"),
            ("request_user_info", "open_id"),
        ];
        let url = |site| format!("{}{PATH}", self.api.places.accounts(site));
        let v = self.api.form(url(site), &ask, "取二维码").await?;
        let device = v["device_code"].as_str().filter(|s| !s.is_empty()).context("飞书没有给出二维码")?.to_string();
        let page = v["verification_uri_complete"].as_str().unwrap_or_default();
        let mut page = self.api.places.page(site, page).context("飞书给的二维码网址不是飞书的，不显示")?;
        page.query_pairs_mut()
            .append_pair("from", "sdk")
            .append_pair("source", "janus")
            .append_pair("tp", "sdk")
            .append_pair("name", l.pick("Janus 管家", "Janus Steward"))
            .append_pair("addons", &addons()?)
            .append_pair("createOnly", "true");
        let page = page.to_string();
        desk.show_code(Code { qr: Some(page.clone()), link: Some(page), say: None });
        let mut pause = Duration::from_secs(v["interval"].as_u64().unwrap_or(5)).clamp(BIND_STEP, PAUSE_MAX);
        let (id, secret, person) = loop {
            tokio::time::sleep(pause).await;
            let poll = [("action", "poll"), ("device_code", &device)];
            // One that did not get through is asked again: the code is still good.
            let Ok(v) = self.api.form(url(site), &poll, "查扫码结果").await else { continue };
            match read(&v, site) {
                Answer::Wait { slower } if slower => pause = (pause + Duration::from_secs(5)).min(PAUSE_MAX),
                Answer::Wait { .. } => {}
                Answer::OnLark => site = Site::Lark,
                Answer::Made { id, secret, person } => break (id, secret, person),
                Answer::Refused => return Err(BindError::told(refused)),
                Answer::Expired => return Err(BindError::told(expired)),
                Answer::Else(why) => return Err(BindError::Failed(format!("飞书没有创建应用：{why}"))),
            }
        };
        desk.show(Stage::Scanned);
        Ok((App { base: self.api.places.open(site), id, secret }, person))
    }

    /// The bot writes to the person first, so its chat is there to answer in. An app just made may take a
    /// moment; that it could not say hello stops nothing.
    async fn say_hello(&self, app: &App, person: &str, l: Lang) {
        let text = tr!(
            l,
            "管家连上了。有事直接在这里发给我，发图片也行。",
            "Your steward is connected. Write to me here whenever you need something; pictures work too."
        );
        let part = Part { text, markdown: false, buttons: vec![] };
        let id = janus_base::util::new_id("janus-hello-");
        for left in (0..3).rev() {
            match self.post(app, person, &id, &part).await {
                Ok(_) => return,
                Err(_) if left > 0 => tokio::time::sleep(BIND_STEP * 2).await,
                Err(t) => log(format!("第一句问候没发出去：{t}")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn the_app_asked_for_may_do_no_more_than_is_needed() {
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(addons().unwrap()).unwrap();
        let mut text = String::new();
        flate2::read::GzDecoder::new(&bytes[..]).read_to_string(&mut text).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["preset"], false, "not the usual app, which may do more");
        assert_eq!(v["scopes"]["tenant"], json!(SCOPES));
        assert!(v["scopes"]["user"].is_null());
        assert_eq!(v["callbacks"]["items"], json!(["card.action.trigger"]));
        assert!(!text.contains("group") && !text.contains("contact"), "{text}");
    }

    #[test]
    fn each_answer_of_a_poll_is_told_apart() {
        let of = |v: Value| read(&v, Site::Feishu);
        assert_eq!(of(json!({ "error": "authorization_pending" })), Answer::Wait { slower: false });
        assert_eq!(of(json!({ "error": "slow_down" })), Answer::Wait { slower: true });
        assert_eq!(of(json!({ "error": "access_denied" })), Answer::Refused);
        assert_eq!(of(json!({ "error": "expired_token" })), Answer::Expired);
        assert_eq!(of(json!({ "error": "x<y>" })), Answer::Else("xy".into()));
        let lark = json!({ "client_id": "cli_a", "client_secret": "s", "user_info": { "tenant_brand": "lark" } });
        assert_eq!(of(lark.clone()), Answer::OnLark);
        assert!(matches!(read(&lark, Site::Lark), Answer::Made { person: None, .. }));
        // An id that would be read as something else in an address is none.
        assert_eq!(of(json!({ "client_id": "../a", "client_secret": "s" })), Answer::Wait { slower: false });
    }
}
