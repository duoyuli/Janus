//! Reading Gmail over IMAP, signed in with the person's address and an app password: a session
//! that only looks (`EXAMINE`, `BODY.PEEK`), on All Mail, never changing a flag.
//!
//! - Gmail's own search (`X-GM-RAW`) finds the mail since then, one search a category of the
//!   inbox and one for what was sent, so each message is known by where it lies.
//! - Only the headers are fetched; messages of one conversation (by `References`) become one item,
//!   the newest message's sender and time. GitHub's and Notion's own mail is left aside when they
//!   are connected.
//! - The text is read only for what is new or changed and will be kept: what the rules of what is
//!   never read stop by its sender and subject is never fetched.
// @project-doc docs/domains/20261206-steward_sources.md#connectors

use super::recipes::{Found, Span, TEXT, TEXTS_MAX, Why};
use super::{Connector, Preset, Read, WAIT, is_loopback};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::steward::privacy::{self, Seen, Verdict};
use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_stream::StreamExt;

/// How many messages one collection looks at, newest first.
const MESSAGES_MAX: usize = 300;
/// How much of a message is fetched to read its text.
const PEEK_BYTES: usize = 200_000;
/// What is searched for each kind, in this order: a message is the first kind it is found as.
const SEARCHES: &[(Read, &str)] = &[
    (Read::Primary, "in:inbox category:primary"),
    (Read::Social, "in:inbox category:social"),
    (Read::Promotions, "in:inbox category:promotions"),
    (Read::Updates, "in:inbox category:updates"),
    (Read::Forums, "in:inbox category:forums"),
    (Read::Sent, "in:sent"),
];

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

/// The mailbox that holds every message (`\All`, Gmail's All Mail).
async fn all_mail(s: &mut Session) -> Result<String> {
    let names: Vec<_> = s.list(Some(""), Some("*")).await?.collect::<Result<_, _>>().await?;
    let all = names.iter().find(|n| n.attributes().iter().any(|a| matches!(a, async_imap::types::NameAttribute::All)));
    Ok(all.map_or_else(|| "[Gmail]/All Mail".to_string(), |n| n.name().to_string()))
}

/// One message's headers, as the recipe uses them.
struct Message {
    uid: u32,
    kind: Read,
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

fn message(uid: u32, kind: Read, internal: Option<i64>, header: &[u8]) -> Option<Message> {
    let m = mail_parser::MessageParser::default().parse_headers(header)?;
    let id = m.message_id().map(str::to_string).unwrap_or_else(|| format!("uid-{uid}"));
    let thread = m
        .references()
        .and_then(|r| r.first().map(str::to_string))
        .or_else(|| m.in_reply_to().and_then(|r| r.first().map(str::to_string)))
        .unwrap_or_else(|| id.clone());
    Some(Message {
        uid,
        kind,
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

/// Gmail's recipe: the conversations since `since`, each where its messages lie, with the newest
/// message's text of what is new or changed (`known`) when collecting.
pub(super) async fn gmail(
    app: &App,
    a: &Account<'_>,
    c: &Connector,
    since: i64,
    others: &[Preset],
    known: &HashMap<String, i64>,
    span: Span,
) -> Result<Vec<Found>> {
    let mut s = open(a).await?;
    let found = read(app, &mut s, a, c, since, others).await;
    let found = match found {
        Ok((mut found, newest)) if span == Span::Collect && !c.titles_only => {
            texts(app, &mut s, &mut found, &newest, known).await.map(|()| found)
        }
        r => r.map(|(found, _)| found),
    };
    let _ = s.logout().await;
    found
}

/// The conversations since `since` as found, and the newest message of each by its key.
async fn read(
    app: &App,
    s: &mut Session,
    a: &Account<'_>,
    c: &Connector,
    since: i64,
    others: &[Preset],
) -> Result<(Vec<Found>, HashMap<String, u32>)> {
    let l = app.language();
    let all = all_mail(s).await?;
    s.examine(&all).await?;
    let after = since / 1000;
    let mut kinds: HashMap<u32, Read> = HashMap::new();
    for &(read, query) in SEARCHES {
        if read == Read::Sent && !c.reads.contains(&Read::Sent) {
            continue;
        }
        for uid in s.uid_search(format!("X-GM-RAW \"{query} after:{after}\"")).await? {
            kinds.entry(uid).or_insert(read);
        }
    }
    let mut uids: Vec<u32> = kinds.keys().copied().collect();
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
        let kind = kinds.get(&uid).copied().unwrap_or(Read::Primary);
        let internal = f.internal_date().map(|d| d.timestamp_millis());
        if let Some(m) = message(uid, kind, internal, header) {
            threads.entry(m.thread.clone()).or_default().push(m);
        }
    }
    let mut out = vec![];
    let mut newest: HashMap<String, u32> = HashMap::new();
    for (thread, mut msgs) in threads {
        msgs.sort_by_key(|m| m.at);
        let Some(last) = msgs.last() else { continue };
        let subject = msgs.iter().map(|m| m.subject.as_str()).find(|s| !s.is_empty()).unwrap_or_default();
        // Where the conversation lies: the inbox's category it came in, else what was sent.
        let kind = msgs.iter().rev().map(|m| m.kind).find(|k| *k != Read::Sent).unwrap_or(Read::Sent);
        // Another connector's mail first: GitHub's lands in Updates, and that it comes from
        // GitHub already is what the person wants to know.
        let why = mail_of(&last.from)
            .filter(|p| others.contains(p) && !c.both.contains(p))
            .map(|of| Why::Duplicate { of })
            .or_else(|| (!c.reads.contains(&kind)).then_some(Why::Off { read: kind }));
        newest.insert(thread.clone(), last.uid);
        out.push(Found {
            body: format!("{}\n→ {}", last.from, last.to.join(", ")),
            meta: format!("{} · {}", name_in(&last.from), category_word(kind, l)),
            link: gmail_link(a.address, &last.id),
            title: subject.to_string(),
            from: last.from.clone(),
            key: thread,
            at: last.at,
            why,
        });
    }
    Ok((out, newest))
}

/// The newest message's text of each conversation that is new or changed and will be kept, at
/// most `TEXTS_MAX`, newest first.
async fn texts(
    app: &App,
    s: &mut Session,
    out: &mut [Found],
    newest: &HashMap<String, u32>,
    known: &HashMap<String, i64>,
) -> Result<()> {
    let settings = app.steward_settings()?;
    out.sort_by_key(|f| std::cmp::Reverse(f.at));
    let fresh: Vec<u32> = out
        .iter()
        .filter(|f| f.why.is_none() && known.get(&f.key) != Some(&f.at))
        .filter(|f| {
            let seen = Seen { title: &f.title, body: &f.body, from: &f.from };
            !matches!(privacy::judge(&settings.never_off, &settings.never, &seen), Verdict::Never(_))
        })
        .filter_map(|f| newest.get(&f.key).copied())
        .take(TEXTS_MAX)
        .collect();
    if fresh.is_empty() {
        return Ok(());
    }
    let set = fresh.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let fetched: Vec<_> =
        s.uid_fetch(&set, format!("(UID BODY.PEEK[]<0.{PEEK_BYTES}>)")).await?.collect::<Result<_, _>>().await?;
    let mut text: HashMap<u32, String> = HashMap::new();
    for f in &fetched {
        let (Some(uid), Some(raw)) = (f.uid, f.body()) else { continue };
        let parsed = mail_parser::MessageParser::default().parse(raw);
        if let Some(t) = parsed.as_ref().and_then(|m| m.body_text(0)).filter(|t| !t.trim().is_empty()) {
            text.insert(uid, crate::text::clip(&t, TEXT));
        }
    }
    for f in out.iter_mut() {
        if let Some(t) = newest.get(&f.key).and_then(|uid| text.get(uid)) {
            f.body = format!("{}\n\n{t}", f.body);
        }
    }
    Ok(())
}

/// Whether a mail is a connector's own notification: GitHub's or Notion's.
fn mail_of(from: &str) -> Option<Preset> {
    let f = from.to_lowercase();
    if f.contains("@github.com") && (f.contains("notifications@") || f.contains("noreply@")) {
        return Some(Preset::Github);
    }
    if f.contains("@mail.notion.so") || f.contains("@makenotion.com") || f.contains("notify@notion.so") {
        return Some(Preset::Notion);
    }
    None
}

/// The name in `Name <a@b.c>`, or the address.
fn name_in(from: &str) -> String {
    let name = from.split('<').next().unwrap_or_default().trim().trim_matches('"');
    if name.is_empty() { from.trim_matches(['<', '>', ' ']).to_string() } else { name.to_string() }
}

fn category_word(r: Read, l: Lang) -> String {
    match r {
        Read::Sent => tr!(l, "你发出的", "sent"),
        Read::Primary => tr!(l, "主要", "Primary"),
        r => r.label(l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_connectors_mail_is_told_apart() {
        assert_eq!(mail_of("Wang Lei <notifications@github.com>"), Some(Preset::Github));
        assert_eq!(mail_of("Notion <notify@mail.notion.so>"), Some(Preset::Notion));
        assert_eq!(mail_of("王磊 <wang@acme.com>"), None);
        assert_eq!(name_in("\"王磊\" <wang@acme.com>"), "王磊");
        assert_eq!(name_in("<wang@acme.com>"), "wang@acme.com");
    }

    #[test]
    fn a_reply_is_in_the_conversation_it_answers() {
        let first = b"Message-ID: <a@x>\r\nFrom: =?UTF-8?B?546L56OK?= <wang@acme.com>\r\nTo: me@gmail.com\r\nSubject: Q3\r\nDate: Sun, 6 Dec 2026 09:12:00 +0000\r\n\r\n";
        let reply = b"Message-ID: <b@x>\r\nIn-Reply-To: <a@x>\r\nReferences: <a@x>\r\nFrom: me@gmail.com\r\nSubject: Re: Q3\r\n\r\n";
        let a = message(1, Read::Primary, None, first).unwrap();
        let b = message(2, Read::Sent, Some(5), reply).unwrap();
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
