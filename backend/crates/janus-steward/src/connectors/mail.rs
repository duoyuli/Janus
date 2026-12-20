//! Reading Gmail over IMAP, signed in with the person's address and an app password: a session
//! that only looks (`EXAMINE`, `BODY.PEEK`), on All Mail, never changing a flag. A collection
//! reads it through two tools of Janus's own, as it reads an MCP server's (`collect`):
//!
//! - `search_mail`: Gmail's own search (`X-GM-RAW`), only the headers fetched; messages of one
//!   conversation (by `References`) become one, with its newest message's sender and time.
//! - `read_mail`: the text of a conversation's newest message, one the search found.

use super::{WAIT, is_loopback};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::tr;
use serde_json::{Value, json};
use std::collections::HashMap;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_stream::StreamExt;

/// How many messages one search looks at, newest first, and how many conversations it returns.
const MESSAGES_MAX: usize = 300;
const THREADS_MAX: usize = 50;
/// How much of a message is fetched to read its text, and how much of the text is returned.
const PEEK_BYTES: usize = 200_000;
const TEXT_MAX: usize = 6000;

/// Where and as whom a mail server is signed in to.
pub(super) struct Account<'a> {
    pub url: &'a str,
    pub address: &'a str,
    pub password: &'a str,
}

/// The mail server refused the address and password.
#[derive(Debug)]
pub(crate) struct Refused;

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("邮件服务器不认这个邮箱和密码")
    }
}

impl std::error::Error for Refused {}

trait Io: AsyncRead + AsyncWrite + Unpin + Send + std::fmt::Debug {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + std::fmt::Debug> Io for T {}
type Session = async_imap::Session<Box<dyn Io>>;

/// Sign in to `a`'s server: TLS (`imaps://`), or plain IMAP on this Mac (`imap://`, the tests').
async fn open(a: &Account<'_>) -> Result<Session> {
    let u = reqwest::Url::parse(a.url).context("邮件服务器的地址不对")?;
    let host = u.host_str().context("邮件服务器的地址不对")?.trim_matches(['[', ']']).to_string();
    let tls = match u.scheme() {
        "imaps" => true,
        "imap" if is_loopback(&u) => false,
        _ => bail!("邮件服务器的地址要以 imaps:// 开头"),
    };
    let port = u.port().unwrap_or(993);
    let opened = tokio::time::timeout(WAIT, async {
        let tcp = tokio::net::TcpStream::connect((host.as_str(), port)).await.context("连不上邮件服务器")?;
        let stream: Box<dyn Io> = if tls {
            let tls = tokio_native_tls::TlsConnector::from(tokio_native_tls::native_tls::TlsConnector::new()?);
            Box::new(tls.connect(&host, tcp).await.context("和邮件服务器建立加密连接失败")?)
        } else {
            Box::new(tcp)
        };
        let mut client = async_imap::Client::new(stream);
        client.read_response().await?.context("邮件服务器没有应答")?;
        client.login(a.address, a.password).await.map_err(|(e, _)| match e {
            async_imap::error::Error::No(_) => anyhow::Error::new(Refused),
            e => anyhow::Error::new(e).context("登录邮件服务器失败"),
        })
    })
    .await;
    opened.map_err(|_| anyhow::anyhow!("邮件服务器太久没有应答"))?
}

/// Sign in to `a`'s server and out again: whether the address and password are good.
pub(super) async fn check(a: &Account<'_>) -> Result<()> {
    let mut s = open(a).await?;
    let _ = s.logout().await;
    Ok(())
}

/// Sign in to `a`'s server and look at All Mail.
async fn examined(a: &Account<'_>) -> Result<Session> {
    let mut s = open(a).await?;
    let looked = match all_mail(&mut s).await {
        Ok(all) => s.examine(&all).await.map(|_| ()).map_err(anyhow::Error::from),
        Err(e) => Err(e),
    };
    match looked {
        Ok(()) => Ok(s),
        Err(e) => {
            let _ = s.logout().await;
            Err(e)
        }
    }
}

/// The mailbox that holds every message (`\All`, Gmail's All Mail).
async fn all_mail(s: &mut Session) -> Result<String> {
    let names: Vec<_> = s.list(Some(""), Some("*")).await?.collect::<Result<_, _>>().await?;
    let all = names.iter().find(|n| n.attributes().iter().any(|a| matches!(a, async_imap::types::NameAttribute::All)));
    Ok(all.map_or_else(|| "[Gmail]/All Mail".to_string(), |n| n.name().to_string()))
}

/// One message's headers.
struct Message {
    uid: u32,
    /// The conversation it is in: the first message `References` names, else the one it
    /// replies to, else itself.
    thread: String,
    id: String,
    at: i64,
    subject: String,
    from: String,
    to: Vec<String>,
}

fn mailbox(m: mail_parser::Mailbox<'_>) -> String {
    match (m.name(), m.address()) {
        (Some(n), Some(a)) => format!("{n} <{a}>"),
        (None, Some(a)) => a.to_string(),
        (Some(n), None) => n.to_string(),
        (None, None) => String::new(),
    }
}

fn message(uid: u32, internal: Option<i64>, header: &[u8]) -> Option<Message> {
    let m = mail_parser::MessageParser::default().parse_headers(header)?;
    let id = m.message_id().map(str::to_string).unwrap_or_else(|| format!("uid-{uid}"));
    let thread = m
        .references()
        .and_then(|r| r.first().map(str::to_string))
        .or_else(|| m.in_reply_to().and_then(|r| r.first().map(str::to_string)))
        .unwrap_or_else(|| id.clone());
    Some(Message {
        uid,
        thread,
        at: internal.or_else(|| m.date().map(|d| d.to_timestamp() * 1000)).unwrap_or(0),
        subject: m.subject().unwrap_or_default().trim().to_string(),
        from: m.from().and_then(|f| f.first()).map(mailbox).unwrap_or_default(),
        to: m.to().map(|t| t.mailboxes().map(mailbox).collect()).unwrap_or_default(),
        id,
    })
}

/// Gmail's page for a message, in the account it came to.
fn gmail_link(address: &str, id: &str) -> String {
    let q = url_query(&format!("rfc822msgid:{id}"));
    format!("https://mail.google.com/mail/u/{}/#search/{q}", url_query(address))
}

fn url_query(s: &str) -> String {
    reqwest::Url::parse_with_params("x:", &[("q", s)])
        .ok()
        .and_then(|u| u.query().map(|q| q.trim_start_matches("q=").to_string()))
        .unwrap_or_default()
}

fn iso(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms).map(|t| t.to_string()).unwrap_or_default()
}

/// The two tools, as a collection lists them with a connected account's.
pub(super) fn tools(l: Lang) -> Vec<super::ToolInfo> {
    vec![
        super::ToolInfo {
            name: "search_mail".into(),
            description: tr!(
                l,
                "用 Gmail 的搜索语法找邮件（比如 in:inbox category:primary after:2026/12/01、in:sent newer_than:2d），按会话返回：key、标题、发件人、收件人、时间、几封、链接，新的在前，最多 50 个会话。",
                "Find mail with Gmail's search syntax (e.g. in:inbox category:primary after:2026/12/01, in:sent newer_than:2d), by conversation: key, subject, sender, recipients, time, how many messages, link; newest first, at most 50."
            ),
            read_only: true,
            schema: json!({
                "type": "object",
                "properties": { "query": { "type": "string" } },
                "required": ["query"],
            }),
        },
        super::ToolInfo {
            name: "read_mail".into(),
            description: tr!(
                l,
                "读一个会话最新一封的正文，key 是 search_mail 这一轮返回的。",
                "Read the text of a conversation's newest message; `key` is one search_mail returned this round."
            ),
            read_only: true,
            schema: json!({
                "type": "object",
                "properties": { "key": { "type": "string" } },
                "required": ["key"],
            }),
        },
    ]
}

/// Call `name` on `a`'s mailbox; `threads` keeps the conversations this collection's searches
/// found, to the newest message of each.
// @project-doc docs/domains/20261206-steward_sources.md#connectors
pub(super) async fn call(
    a: &Account<'_>,
    threads: &mut HashMap<String, u32>,
    name: &str,
    args: &Value,
) -> Result<Value> {
    match name {
        "search_mail" => {
            let query = args["query"].as_str().map(str::trim).filter(|q| !q.is_empty()).context("要写 query")?;
            let mut session = examined(a).await?;
            let found = search(&mut session, a, query).await;
            let _ = session.logout().await;
            let found = found?;
            for (key, uid) in &found.1 {
                threads.insert(key.clone(), *uid);
            }
            Ok(Value::Array(found.0))
        }
        "read_mail" => {
            let key = args["key"].as_str().unwrap_or_default();
            let uid = *threads.get(key).context("这一轮还没有用 search_mail 找到这个会话")?;
            let mut session = examined(a).await?;
            let read = read(&mut session, a, key, uid).await;
            let _ = session.logout().await;
            read
        }
        other => bail!("没有这个工具：{other}"),
    }
}

/// The conversations `query` finds, newest first, and the newest message of each by its key.
async fn search(s: &mut Session, a: &Account<'_>, query: &str) -> Result<(Vec<Value>, HashMap<String, u32>)> {
    let query = query.replace(['"', '\\'], " ");
    let mut uids: Vec<u32> = s.uid_search(format!("X-GM-RAW \"{query}\"")).await?.into_iter().collect();
    uids.sort_unstable_by(|x, y| y.cmp(x));
    uids.truncate(MESSAGES_MAX);
    if uids.is_empty() {
        return Ok((vec![], HashMap::new()));
    }
    let set = uids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let fetched: Vec<_> =
        s.uid_fetch(&set, "(UID INTERNALDATE BODY.PEEK[HEADER])").await?.collect::<Result<_, _>>().await?;
    let mut threads: HashMap<String, Vec<Message>> = HashMap::new();
    for f in &fetched {
        let (Some(uid), Some(header)) = (f.uid, f.header()) else { continue };
        let internal = f.internal_date().map(|d| d.timestamp_millis());
        if let Some(m) = message(uid, internal, header) {
            threads.entry(m.thread.clone()).or_default().push(m);
        }
    }
    let mut out: Vec<(i64, Value)> = vec![];
    let mut newest: HashMap<String, u32> = HashMap::new();
    for (thread, mut msgs) in threads {
        msgs.sort_by_key(|m| m.at);
        let Some(last) = msgs.last() else { continue };
        let subject = msgs.iter().map(|m| m.subject.as_str()).find(|s| !s.is_empty()).unwrap_or_default();
        newest.insert(thread.clone(), last.uid);
        out.push((
            last.at,
            json!({
                "key": thread,
                "subject": subject,
                "from": last.from,
                "to": last.to,
                "at": iso(last.at),
                "messages": msgs.len(),
                "link": gmail_link(a.address, &last.id),
            }),
        ));
    }
    out.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    out.truncate(THREADS_MAX);
    newest.retain(|k, _| out.iter().any(|(_, v)| v["key"] == k.as_str()));
    Ok((out.into_iter().map(|(_, v)| v).collect(), newest))
}

/// The newest message of conversation `key` (`uid`): its headers and text.
async fn read(s: &mut Session, a: &Account<'_>, key: &str, uid: u32) -> Result<Value> {
    let fetched: Vec<_> = s
        .uid_fetch(uid.to_string(), format!("(UID INTERNALDATE BODY.PEEK[]<0.{PEEK_BYTES}>)"))
        .await?
        .collect::<Result<_, _>>()
        .await?;
    let f = fetched.first().context("这封邮件不在了")?;
    let raw = f.body().context("这封邮件读不出来")?;
    let parsed = mail_parser::MessageParser::default().parse(raw).context("这封邮件读不懂")?;
    let m = message(uid, f.internal_date().map(|d| d.timestamp_millis()), raw).context("这封邮件读不懂")?;
    let text = parsed.body_text(0).map(|t| janus_base::text::clip(&t, TEXT_MAX)).unwrap_or_default();
    Ok(json!({
        "key": key,
        "subject": m.subject,
        "from": m.from,
        "to": m.to,
        "at": iso(m.at),
        "link": gmail_link(a.address, &m.id),
        "text": text,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_in_the_conversation_it_answers() {
        let first = b"Message-ID: <a@x>\r\nFrom: =?UTF-8?B?546L56OK?= <wang@acme.com>\r\nTo: me@gmail.com\r\nSubject: Q3\r\nDate: Sun, 6 Dec 2026 09:12:00 +0000\r\n\r\n";
        let reply = b"Message-ID: <b@x>\r\nIn-Reply-To: <a@x>\r\nReferences: <a@x>\r\nFrom: me@gmail.com\r\nSubject: Re: Q3\r\n\r\n";
        let a = message(1, None, first).unwrap();
        let b = message(2, Some(5), reply).unwrap();
        assert_eq!(a.thread, "a@x");
        assert_eq!(b.thread, "a@x");
        assert_eq!(a.from, "王磊 <wang@acme.com>");
        assert_eq!(a.to, vec!["me@gmail.com"]);
        assert_eq!(a.at, 1796548320000);
        assert_eq!(b.at, 5);
    }

    #[test]
    fn a_message_links_to_its_gmail_page() {
        assert_eq!(
            gmail_link("me@gmail.com", "a+b@x"),
            "https://mail.google.com/mail/u/me%40gmail.com/#search/rfc822msgid%3Aa%2Bb%40x"
        );
    }
}
