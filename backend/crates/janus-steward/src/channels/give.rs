//! Files the steward sends the person, in the channel they asked for them in (`agent::send_file` lines them
//! up). Each goes from a copy Janus made of it (`Layout::steward_outgoing`), after the answer it goes with, one
//! after another, on the connection their message came by. What became of each is kept (`SentFile`), shown
//! under the answer, and said in the chat when it did not go; its copy is gone by then.

use super::files::{Gone, MAX_FILES, PART, QUIET};
use super::receive::{Conn, ReplyTo};
use super::{ChannelKind, Permit};
use crate::Steward;
use crate::store::Untold;
use crate::store::activity::{ActivityData, GaveFileLog};
use crate::store::channels::{ChannelLink, ChannelsDb, Delivery, OutboxKind};
use crate::store::files::{FilesDb, SentFile};
use anyhow::{Result, anyhow, bail};
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::{hex, now_ms, random_bytes};
use reqwest::header::{CONTENT_LENGTH, CONTENT_TYPE, HeaderMap};
use reqwest::{RequestBuilder, StatusCode};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

/// How much of a file is read at a time.
const PIECE: usize = 64 * 1024;
/// The largest answer to an upload read.
const ANSWER_MAX: usize = 1 << 20;
/// How often an upload under way is looked at: whether it still moves, and is still wanted.
const LOOK: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 1000 });

/// A file on its way to a channel, as the channel sends it.
pub(crate) struct Giving<'a> {
    pub name: &'a str,
    pub size: u64,
    /// The copy that goes.
    at: PathBuf,
    /// Whether it is still wanted: not once its connection ended or the conversation was cleared.
    still: &'a (dyn Fn() -> bool + Sync),
    /// When its content last moved on.
    moved: Arc<Mutex<Instant>>,
}

/// What an upload was answered.
pub(crate) struct Answered {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

/// The content of a file, a piece at a time.
struct Pieces<F> {
    file: std::fs::File,
    each: F,
    moved: Arc<Mutex<Instant>>,
    done: bool,
}

impl<F: FnMut(&[u8], bool) -> Vec<u8>> Iterator for Pieces<F> {
    type Item = std::io::Result<Vec<u8>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        *self.moved.lock().unwrap() = Instant::now();
        let mut piece = vec![0; PIECE];
        let mut n = 0;
        // As much as there is: less is the end of it.
        while n < PIECE {
            match self.file.read(&mut piece[n..]) {
                Ok(0) => break,
                Ok(more) => n += more,
                Err(e) => {
                    self.done = true;
                    return Some(Err(e));
                }
            }
        }
        self.done = n < PIECE;
        Some(Ok((self.each)(&piece[..n], self.done)))
    }
}

impl<'a> Giving<'a> {
    pub(super) fn new(f: &'a SentFile, at: PathBuf, still: &'a (dyn Fn() -> bool + Sync)) -> Giving<'a> {
        Giving { name: &f.name, size: f.size, at, still, moved: Arc::new(Mutex::new(Instant::now())) }
    }

    pub fn open(&self) -> Result<std::fs::File> {
        std::fs::File::open(&self.at).map_err(|e| anyhow!("读不到要发的文件：{e}"))
    }

    /// Whether it is a picture a phone shows, by its first bytes.
    pub fn is_picture(&self) -> bool {
        let mut first = [0u8; 12];
        let n = self.open().and_then(|mut f| Ok(f.read(&mut first)?)).unwrap_or(0);
        let first = &first[..n];
        first.starts_with(b"\x89PNG\r\n\x1a\n")
            || first.starts_with(b"\xff\xd8\xff")
            || first.starts_with(b"GIF8")
            || (first.starts_with(b"RIFF") && first.get(8..12) == Some(b"WEBP"))
    }

    /// `req` with the content as its body, `length` bytes once `each` made what goes of every piece (and is told
    /// which is the last).
    pub fn put(
        &self,
        req: RequestBuilder,
        length: u64,
        each: impl FnMut(&[u8], bool) -> Vec<u8> + Send + Sync + 'static,
    ) -> Result<RequestBuilder> {
        let pieces = Pieces { file: self.open()?, each, moved: self.moved.clone(), done: false };
        let body = reqwest::Body::wrap_stream(tokio_stream::iter(pieces));
        Ok(req.header(CONTENT_LENGTH, length).body(body))
    }

    /// `req` with a form as its body: `fields`, and the content as the file `field`. The file's name is written
    /// as browsers write it, in UTF-8: what is encoded, Telegram shows as it is encoded.
    pub fn put_in_form(&self, req: RequestBuilder, fields: &[(&str, &str)], field: &str) -> Result<RequestBuilder> {
        let edge = format!("janus-{}", hex(&random_bytes::<16>()?));
        let mut before = String::new();
        for (name, value) in fields {
            before += &format!("--{edge}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n");
        }
        let name: String = self.name.chars().filter(|c| !c.is_control()).collect();
        let name = name.replace('"', "'");
        before += &format!("--{edge}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\n");
        before += "Content-Type: application/octet-stream\r\n\r\n";
        let after = format!("\r\n--{edge}--\r\n");
        let length = before.len() as u64 + self.size + after.len() as u64;
        let mut before = Some(before.into_bytes());
        let each = move |piece: &[u8], last: bool| {
            let mut out = before.take().unwrap_or_default();
            out.extend_from_slice(piece);
            if last {
                out.extend_from_slice(after.as_bytes());
            }
            out
        };
        let req = req.header(CONTENT_TYPE, format!("multipart/form-data; boundary={edge}"));
        self.put(req, length, each)
    }

    /// Send `req`, which carries the content, and its answer; an error when the channel is out of reach, when it
    /// stops moving, and as soon as it is not wanted any more. The error never says where it was going.
    pub async fn sent(&self, req: RequestBuilder) -> Result<Answered> {
        *self.moved.lock().unwrap() = Instant::now();
        let sending = async {
            let mut res = req.send().await.map_err(reqwest::Error::without_url)?;
            let (status, headers) = (res.status(), res.headers().clone());
            let mut body = vec![];
            while let Some(more) = res.chunk().await.map_err(reqwest::Error::without_url)? {
                body.extend_from_slice(&more);
                if body.len() > ANSWER_MAX {
                    bail!("返回的内容太大");
                }
            }
            Ok(Answered { status, headers, body })
        };
        tokio::pin!(sending);
        loop {
            tokio::select! {
                done = &mut sending => return done,
                () = tokio::time::sleep(LOOK) => {
                    if !(self.still)() {
                        bail!("不用再发了");
                    }
                    if self.moved.lock().unwrap().elapsed() > QUIET {
                        bail!("上传超时");
                    }
                }
            }
        }
    }
}

/// A copy being made of a file that is to go: gone again unless it is lined up.
pub(crate) struct Copying {
    dir: PathBuf,
    id: String,
    half: Gone,
}

impl Copying {
    /// Where the copy of file `id` is made.
    pub fn at(&self) -> &Path {
        &self.half.0
    }
}

impl Steward {
    /// Begin the copy of a file that is to go as `id`.
    pub(crate) fn copying(&self, id: &str) -> Result<Copying> {
        let dir = self.k.cfg.layout.steward_outgoing();
        std::fs::create_dir_all(&dir)?;
        let half = Gone(dir.join(format!("{id}.{PART}")));
        Ok(Copying { dir, id: id.to_string(), half })
    }

    /// Line `f` up, copied as `copy`, to go after the answer to the message that asked for it: only while that
    /// message waits for its answer on the connection it came by, which ends its waiting when it ends.
    pub(crate) fn line_up_file(&self, f: &SentFile, copy: Copying, l: Lang) -> Result<()> {
        // As a tool writes, then as a disconnect settles what waits.
        let _acting = self.state.acting.lock().unwrap();
        if !self.steward_settings().is_ok_and(|s| self.steward_ready(&s)) {
            bail!(tr!(l, "管家的同意已经撤回，不发了。", "The steward's consent was withdrawn; it is not sent."));
        }
        let receiving = self.state.channels.of(f.channel).receiving.lock().unwrap();
        let waits = self.k.db.outbox(&f.asked)?;
        let waits =
            waits.is_some_and(|o| o.channel == f.channel && matches!(o.outcome, Delivery::Pending | Delivery::Again));
        if receiving.is_none() || !waits {
            bail!(tr!(
                l,
                "{}断开了，或者这条消息不用再回答了：没有发。",
                "{} was disconnected, or this message needs no answer any more: it is not sent.",
                f.channel.name(l)
            ));
        }
        if self.k.db.sent_files(&[&f.asked])?.len() >= MAX_FILES {
            bail!(tr!(l, "一条回答最多带 {MAX_FILES} 个文件。", "An answer can have up to {MAX_FILES} files."));
        }
        if !self.k.db.add_sent_file(f)? {
            bail!(tr!(l, "对话已经清空了：没有发。", "The conversation was cleared: it is not sent."));
        }
        // On record first: a copy that is on none is cleared away.
        if let Err(e) = janus_base::sys::rename(&copy.half.0, copy.dir.join(&copy.id)) {
            self.k.db.set_sent_file(&f.id, Delivery::Failed, now_ms())?;
            return Err(e.into());
        }
        Ok(())
    }

    /// Send the files lined up for the answer to the messages `asked`, by the person's message `to`; `text` is what
    /// became of the answer's words.
    // @project-doc docs/domains/20261206-steward_channels.md#files
    pub(super) async fn send_files(&self, conn: &Conn, asked: &[&str], text: Delivery, to: &ReplyTo) {
        let kind = conn.kind();
        let waiting = match self.k.db.sent_files(asked) {
            Ok(files) => files.into_iter().filter(|f| f.outcome == Delivery::Pending),
            Err(e) => return kind.log(format!("没找到要发的文件：{e:#}")),
        };
        let mut unsent = vec![];
        for mut f in waiting {
            let at = self.k.cfg.layout.steward_outgoing().join(&f.id);
            let still = || self.channel_live(kind, conn.era) && self.k.db.file_waits(&f.id).unwrap_or(false);
            let giving = Giving::new(&f, at.clone(), &still);
            // Tried for long already, only to be told again that nobody is there.
            let sent = match text {
                Delivery::Network => Err(text),
                _ => {
                    let id = format!("janus-{kind}-{}", f.id);
                    self.keep_sending(conn, to.at, &still, || conn.channel.give(&conn.creds, to, &id, &giving)).await
                }
            };
            let there = still();
            f.outcome = sent.map_or_else(|d| d, |()| Delivery::Sent);
            // Else settled already by what ended the connection, gone with the conversation, or left for when Janus
            // starts again.
            if (there || f.outcome == Delivery::Sent)
                && let Err(e) = self.file_settled(&f)
            {
                kind.log(format!("没记下文件发到哪一步：{e:#}"));
            }
            // The copy stays only for a file that is still to go: Janus is stopping.
            if f.outcome == Delivery::Sent || !self.k.db.file_waits(&f.id).unwrap_or(false) {
                let _ = janus_base::sys::remove_file(&at);
            }
            self.steward_changed();
            let told = match f.outcome {
                Delivery::TooBig | Delivery::NotAllowed | Delivery::Refused | Delivery::Failed => there,
                // The words before it went: only the file did not get through.
                Delivery::Network => there && text != Delivery::Network,
                _ => false,
            };
            if told {
                unsent.push(f);
            }
        }
        if !unsent.is_empty() {
            let l = self.k.language();
            let barred = unsent.iter().any(|f| f.outcome == Delivery::NotAllowed);
            let permit = kind.traits().permit.filter(|_| barred).map(|of| of(&conn.creds.link, l));
            let permit = permit.map(|p| format!("\n\n{}\n{}", p.how, p.url)).unwrap_or_default();
            self.send_plain(conn, &format!("{}{permit}", not_sent(&unsent, l)), to).await;
        }
    }

    /// Keep what became of `f`, and that it went in the activity, under the answer it went with.
    fn file_settled(&self, f: &SentFile) -> Result<()> {
        self.k.db.set_sent_file(&f.id, f.outcome, now_ms())?;
        if f.outcome == Delivery::Sent {
            let (name, path) = (f.name.clone(), f.path.clone());
            let log = ActivityData::GaveFile(GaveFileLog { name, path, channel: f.channel });
            crate::agent::tools::log_by(self, log, self.k.db.answer_of(&f.asked)?)?;
        }
        Ok(())
    }

    /// The files lined up for the answer to `asked` do not go, for `outcome`: it was never written.
    pub(super) fn files_not_sent(&self, asked: &str, outcome: Delivery) {
        let settled = self.k.db.sent_files(&[asked]).and_then(|files| {
            files.iter().filter(|f| f.outcome == Delivery::Pending).try_for_each(|f| {
                let _ = janus_base::sys::remove_file(self.k.cfg.layout.steward_outgoing().join(&f.id));
                self.k.db.set_sent_file(&f.id, outcome, now_ms())
            })
        });
        janus_base::config::logged(settled, "files that are not to go not noted");
    }

    /// What of `kinds` waits to go to `kind` will not, for `outcome`; nor do the files of the answers among it.
    pub(super) fn nothing_more_goes(&self, kind: ChannelKind, kinds: &[OutboxKind], outcome: Delivery) -> Result<()> {
        self.k.db.outbox_not_sent(kind, kinds, outcome, now_ms())?;
        for asked in self.k.db.files_waiting(kind)? {
            self.files_not_sent(&asked, outcome);
        }
        Ok(())
    }

    /// As Janus starts: a message asked again has its files lined up anew, if it still wants them. What is left goes
    /// with the answers kept, or after those that went (`resume_channel`).
    pub(super) fn files_to_go(&self, kind: ChannelKind, asked_again: &HashSet<String>) -> Result<Vec<String>> {
        let mut left = self.k.db.files_waiting(kind)?;
        for asked in left.extract_if(.., |id| asked_again.contains(id)) {
            for f in self.k.db.sent_files(&[&asked])? {
                let _ = janus_base::sys::remove_file(self.k.cfg.layout.steward_outgoing().join(&f.id));
            }
            self.k.db.drop_sent_files(&asked)?;
        }
        Ok(left)
    }

    /// As Janus starts, before anything is sent: a copy no file still to go needs is removed.
    pub(crate) fn drop_copies_left(&self) -> Result<()> {
        let needed: HashSet<String> = self.k.db.copies_needed()?.into_iter().collect();
        for copy in std::fs::read_dir(self.k.cfg.layout.steward_outgoing()).into_iter().flatten().flatten() {
            if copy.file_name().to_str().is_none_or(|name| !needed.contains(name)) {
                let _ = janus_base::sys::remove_file(copy.path());
            }
        }
        Ok(())
    }

    /// The files of the last day that did not go, for the conversation's agent: it lined them up, and answered
    /// before they went.
    pub(crate) fn files_not_gone(&self, l: Lang) -> Result<String> {
        let files = self.k.db.files_unsent(now_ms() - super::WAITS_FOR)?;
        if files.is_empty() {
            return Ok(String::new());
        }
        let lines: Vec<String> = files.iter().map(|f| unsent_line(f, l)).collect();
        Ok(tr!(
            l,
            "\n\n最近一天里你排好、却没有发到用户那里的文件：\n{}",
            "\n\nFiles of the last day that you lined up and that did not reach the person:\n{}",
            lines.join("\n")
        ))
    }
}

impl Steward {
    /// What the bot of `link` still has to be given to send files: as the last one it was to send says.
    pub(super) fn files_permit(&self, link: &ChannelLink, l: Lang) -> Result<Option<Permit>> {
        let Some(of) = link.channel.traits().permit else { return Ok(None) };
        let last = self.k.db.last_file_outcome(link.channel, link.connected_at)?;
        Ok((last == Some(Delivery::NotAllowed)).then(|| of(link, l)))
    }

    /// Tell the person once, when they connected a chat app before files went through it, that they do: soon after an
    /// upgrade (`steward_tick`), and before the first goes. Failing that, none does (`agent::send_file`).
    pub(crate) fn tell_files_sent(&self) -> Result<()> {
        let _acting = self.state.acting.lock().unwrap();
        if !self.steward_settings()?.files_untold {
            return Ok(());
        }
        let links = self.k.db.channel_links()?;
        if links.is_empty() {
            return Ok(());
        }
        let l = self.k.language();
        let mut lines = vec![tr!(
            l,
            "这次升级后，你可以在聊天应用里把文件发给管家，也可以让它把文件发给你：",
            "Since this upgrade you can send the steward files in your chat app, and have it send you files:"
        )];
        for link in super::view::in_order(&links) {
            lines.push(format!("- {}", super::view::files_line(link.channel.name(l), l)));
            // It was connected before Janus asked for this.
            if let Some(of) = link.channel.traits().permit {
                let permit = of(link, l);
                lines.push(here!(
                    l,
                    "  {}里的机器人还不能发文件给你。{}{}",
                    "  Your bot in {} may not send you files yet. {} {}",
                    link.channel.name(l),
                    permit.how,
                    permit.url
                ));
            }
        }
        self.tell_upgrade(Untold::Files, lines.join("\n"))
    }

    /// Whoever connects the first chat app reads before they do that files go through it.
    pub(super) fn files_told(&self, connected: ChannelKind) -> Result<()> {
        let _acting = self.state.acting.lock().unwrap();
        let mut s = self.steward_settings()?;
        let others = self.k.db.channel_links()?.iter().any(|k| k.channel != connected);
        if s.files_untold && !others {
            s.files_untold = false;
            self.k.db.put_app_setting(&s, now_ms())?;
        }
        Ok(())
    }
}

/// `f`, why it did not go and where it is on the computer, as a line.
fn unsent_line(f: &SentFile, l: Lang) -> String {
    let why = crate::view::why_unsent(f.channel, f.outcome, l).unwrap_or_default();
    match &f.path {
        Some(path) => tr!(l, "- 「{}」：{why}。它在 {path}", "- \"{}\": {why}. It is at {path}", f.name),
        None => tr!(l, "- 「{}」：{why}", "- \"{}\": {why}", f.name),
    }
}

/// What the person is told in the chat of the files that did not go.
fn not_sent(files: &[SentFile], l: Lang) -> String {
    let lines: Vec<String> = files.iter().map(|f| unsent_line(f, l)).collect();
    tr!(l, "没发出去的文件：\n{}", "Files that did not go:\n{}", lines.join("\n"))
}
