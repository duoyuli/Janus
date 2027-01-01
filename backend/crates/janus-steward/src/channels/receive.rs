//! Receiving from a channel and answering there, for one connection (`Conn`). One long poll after
//! another for the person's messages; each batch is kept at once with the cursor after it (the
//! messages not seen before, each waiting for its answer), so a restart neither loses nor keeps
//! twice what came. Each message is put in line for the conversation's agent as it comes, in
//! order, the way the app's are, and waits for its answer on its own: one written while the
//! steward answers goes into that run. Each answer goes back to the channel as a reply to the
//! message it answers (the newest of those answered together), while the connection is still the
//! one receiving.

use super::{Channel, Creds, Traits};
use crate::Steward;
use crate::agent::conversation::Asked;
use crate::store::StewardDb;
use crate::store::channels::{ChannelIn, ChannelKind, ChannelsDb, Delivery, Lapse, Lapsed};
use crate::store::{Message, Via};
use anyhow::Result;
use janus_base::here;
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::mpsc;

/// The pause after a failed poll, and after three in a row.
const RETRY: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(2) };
const BACK_OFF: Duration = if cfg!(test) { Duration::from_millis(100) } else { Duration::from_secs(30) };
/// How many times a reply is tried when the channel cannot be reached.
const SEND_TRIES: u32 = 3;

/// A message a channel delivered.
#[derive(Clone, Debug)]
pub(crate) struct Incoming {
    /// What names it among the bot's messages; none when nothing does for sure.
    pub key: Option<String>,
    /// Who wrote it to the bot alone; none for what nobody did: in a group, by a bot, by the channel.
    pub from: Option<String>,
    /// When it was sent, else when it came.
    pub at: i64,
    /// What a reply to it carries (`ReplyTo`); empty where replies carry nothing.
    pub context: String,
    /// Its words, a voice message's as the channel heard them; none when it has none to read.
    pub text: Option<String>,
    /// The pictures in it, to fetch when it is answered.
    pub pictures: Vec<Media>,
}

/// Where a channel has a picture of a message and the key it is encrypted with. Never written down,
/// logged or shown: `Debug` names nothing of it.
#[derive(Clone)]
pub(crate) struct Media {
    pub at: String,
    pub key: Option<[u8; 16]>,
}

impl std::fmt::Debug for Media {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Media(..)")
    }
}

/// What one wait for new messages came to.
pub(crate) enum Polled {
    Nothing,
    Batch(Batch),
    /// The bot's token is no longer good.
    Stale,
    /// The channel could not be reached or answered something else: what the log says.
    Failed(String),
}

pub(crate) struct Batch {
    pub messages: Vec<Incoming>,
    /// Where receiving stands after them; empty keeps the last.
    pub cursor: String,
    /// How long the next wait may take, when the channel says.
    pub next_wait: Option<Duration>,
}

/// The person's message that something sent to them answers, or goes by.
#[derive(Clone, Debug)]
pub(crate) struct ReplyTo {
    pub context: String,
    pub at: i64,
}

/// One message of what is sent to the person.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Part {
    pub text: String,
    /// Whether `text` is Markdown, which the channel shows (`Traits::markdown`); else it is shown as it is.
    pub markdown: bool,
}

/// Why a part was not taken.
pub(crate) enum Unsent {
    /// The bot's token is no longer good.
    Stale,
    /// The channel does not take it, whenever it is tried: what the log says.
    Refused(String),
    /// The channel could not be reached; it may be tried again.
    Failed(String),
}

/// One connection, as receiving and answering use it: what it was when it started. Once
/// another took its place, or it was disconnected (`Steward::channel_live`), nothing more is sent.
pub(super) struct Conn {
    pub era: u64,
    pub channel: Arc<dyn Channel>,
    pub creds: Creds,
}

impl Conn {
    pub(super) fn kind(&self) -> ChannelKind {
        self.creds.link.channel
    }

    pub(super) fn traits(&self) -> &'static Traits {
        self.kind().traits()
    }
}

/// What to send to the person: back for one message they wrote, or what waits to go.
pub(super) enum Reply {
    /// Their words or pictures, kept in the conversation: fetch the pictures, then answer.
    Answer { said: Message, pictures: Vec<Media>, to: ReplyTo },
    /// A file or video: say what can be read for now.
    NotText { to: ReplyTo },
    /// What row `id` of the outbox has to go (a brief, a run's note, an answer kept before a
    /// restart), by the person's latest message (`send`).
    Waiting { id: String, to: ReplyTo },
    /// The runs' notes of rows `ids`, which waited together: one message saying what they are.
    Digest { ids: Vec<String>, to: ReplyTo },
}

impl Steward {
    /// Receive until disconnected, or until the connection lapses for good; after a failure
    /// here (the database), again a little later.
    // @project-doc docs/domains/20261206-steward_channels.md#channels_outbox
    pub(super) async fn receive(self: Arc<Self>, conn: Arc<Conn>, tx: mpsc::UnboundedSender<Reply>) {
        while let Err(e) = self.receive_until_stopped(&conn, &tx).await {
            conn.kind().log(format!("收消息出错，稍后再收：{e:#}"));
            tokio::time::sleep(BACK_OFF).await;
        }
    }

    async fn receive_until_stopped(&self, conn: &Conn, tx: &mpsc::UnboundedSender<Reply>) -> Result<()> {
        let (kind, traits) = (conn.kind(), conn.traits());
        let mut wait = traits.long_poll;
        let mut failures = 0;
        let mut started = false;
        loop {
            let link = self.k.db.channel_link(kind)?.filter(|l| l.id == conn.creds.link.id);
            let Some(link) = link else { return Ok(()) };
            match (link.lapse, traits.lapse_retry) {
                (Some(Lapsed { how: Lapse::Paused, at }), Some(pause)) => {
                    let left = at + pause - now_ms();
                    if left > 0 {
                        tokio::time::sleep(Duration::from_millis(left as u64)).await;
                        continue;
                    }
                }
                (Some(_), _) => return Ok(()),
                (None, _) if !started => {
                    started = true;
                    let stopping = self.state.channels.of(kind).stopping.lock().unwrap().clone();
                    super::stopped(stopping).await;
                    if !conn.channel.receiving(&conn.creds, true).await {
                        kind.log("通知开始收消息没有成功，照样收");
                    }
                }
                (None, _) => {}
            }
            let batch = match conn.channel.poll(&conn.creds, &link.cursor, wait).await {
                Polled::Nothing => continue,
                Polled::Batch(b) => b,
                Polled::Stale => {
                    let again = link.lapse.is_none() && traits.lapse_retry.is_some();
                    self.channel_lapsed(conn, if again { Lapse::Paused } else { Lapse::Stopped })?;
                    continue;
                }
                Polled::Failed(why) => {
                    failures += 1;
                    kind.log(format!("收消息失败（第 {failures} 次）：{why}"));
                    if failures >= 3 {
                        failures = 0;
                        tokio::time::sleep(BACK_OFF).await;
                    } else {
                        tokio::time::sleep(RETRY).await;
                    }
                    continue;
                }
            };
            failures = 0;
            if link.lapse.is_some() {
                kind.log("凭据又能用了");
                self.k.db.set_channel_lapse(&link.id, None)?;
                started = false;
                // What waited while it was paused goes now, if the channel still takes it.
                self.queue_waiting(kind)?;
                self.steward_changed();
            }
            if let Some(w) = batch.next_wait {
                wait = w;
            }
            // None: this connection was disconnected or replaced while it polled.
            let Some(replies) = self.keep_received(conn, batch)? else { return Ok(()) };
            for r in replies {
                let _ = tx.send(r);
            }
        }
    }

    /// The channel said the token of `conn` is no longer good. Stopped for good, what was not asked
    /// for and waits there goes to another channel connected, if any.
    fn channel_lapsed(&self, conn: &Conn, how: Lapse) -> Result<()> {
        let kind = conn.kind();
        kind.log(format!("凭据失效（{how}）"));
        self.k.db.set_channel_lapse(&conn.creds.link.id, Some(Lapsed { how, at: now_ms() }))?;
        if how == Lapse::Stopped {
            self.push_there()?;
        }
        self.steward_changed();
        Ok(())
    }

    /// Keep what the person the bot is bound to wrote in `batch` and was not seen before, with the
    /// cursor after it; drop everyone else's. What to answer comes back, in order; none when
    /// `conn` is no longer the connection, and then nothing is kept.
    pub(super) fn keep_received(&self, conn: &Conn, batch: Batch) -> Result<Option<Vec<Reply>>> {
        let (kind, link) = (conn.kind(), &conn.creds.link);
        let (mut kept, mut last_in, mut dropped) = (vec![], None, 0);
        for m in batch.messages {
            if m.from.as_deref() != Some(link.user_id.as_str()) {
                dropped += 1;
                continue;
            }
            last_in = last_in.max(Some(m.at));
            let said =
                Steward::steward_said(m.text.as_deref().unwrap_or_default(), Via::Channel(kind), m.pictures.len());
            // Seen per bot: nothing says message ids are unique across them.
            let key = m.key.as_ref().map(|k| format!("{}/{k}", link.bot_id));
            kept.push((key, said, m));
        }
        if dropped > 0 {
            kind.log(format!("丢掉 {dropped} 条不是绑定的人发来的消息"));
        }
        let new: Vec<ChannelIn> =
            kept.iter().map(|(key, said, _)| ChannelIn { key: key.clone(), said: said.as_ref() }).collect();
        let Some(fresh) = self.k.db.channel_received(link, &new, &batch.cursor, last_in, now_ms())? else {
            return Ok(None);
        };
        let mut replies = vec![];
        let mut latest: Option<ReplyTo> = None;
        for ((_, said, m), fresh) in kept.into_iter().zip(fresh) {
            if !fresh {
                continue;
            }
            let to = ReplyTo { context: m.context, at: m.at };
            if latest.as_ref().is_none_or(|l| to.at >= l.at) {
                latest = Some(to.clone());
            }
            replies.push(match said {
                Some(said) => Reply::Answer { said, pictures: m.pictures, to },
                None => Reply::NotText { to },
            });
        }
        // The person wrote: their latest message is kept for the briefs and the runs' notes to go
        // by, and what still waits goes before the answers.
        if let Some(to) = latest {
            self.keep_reply_to(conn, &to);
            replies.splice(0..0, self.waiting(kind, &to));
        }
        if last_in.is_some() {
            self.steward_changed();
        }
        Ok(Some(replies))
    }

    /// Answer what comes in `rx` for connection `conn`, in order: each message is put in line as
    /// it comes and its answer waited for on its own, ended with this task.
    pub(super) async fn answer_channel(self: Arc<Self>, conn: Arc<Conn>, mut rx: mpsc::UnboundedReceiver<Reply>) {
        let kind = conn.kind();
        let mut answering = tokio::task::JoinSet::new();
        while let Some(r) = rx.recv().await {
            while answering.try_join_next().is_some() {}
            let l = self.k.language();
            match r {
                Reply::NotText { to } => {
                    self.send_plain(&conn, &kind.words(l).not_text, &to).await;
                }
                Reply::Waiting { id, to } => {
                    if let Err(e) = self.send_waiting(&conn, &id, &to).await {
                        kind.log(format!("等着发的消息没发：{e:#}"));
                    }
                }
                Reply::Digest { ids, to } => {
                    if let Err(e) = self.send_digest(&conn, &ids, &to).await {
                        kind.log(format!("攒下的任务消息没发：{e:#}"));
                    }
                }
                Reply::Answer { mut said, pictures, to } => {
                    if !self.fetch_pictures(&conn, &mut said, &pictures).await {
                        let text = tr!(
                            l,
                            "图片没收下来，再发一次试试。",
                            "The picture did not come through; try sending it again."
                        );
                        self.send_plain(&conn, &text, &to).await;
                        self.answered(kind, &said.id, Some(Delivery::Failed));
                        continue;
                    }
                    // In line at once, in the order it came; answered on its own, so the next
                    // message is taken in while the steward answers this one.
                    let era = conn.era;
                    let app = self.clone();
                    let asked = self.steward_ask(&said, move || app.channel_live(kind, era), None);
                    let (app, conn) = (self.clone(), conn.clone());
                    answering.spawn(async move {
                        let outcome = app.answer_one(&conn, asked, &to).await;
                        app.answered(kind, &said.id, outcome);
                    });
                }
            }
        }
        while answering.join_next().await.is_some() {}
    }

    /// Note what became of the answer to message `id`, when anything did.
    fn answered(&self, kind: ChannelKind, id: &str, outcome: Option<Delivery>) {
        if let Some(d) = outcome
            && let Err(e) = self.k.db.set_outbox(id, kind, d, now_ms())
        {
            kind.log(format!("没记下回答发回的结果：{e:#}"));
        }
        self.steward_changed();
    }

    /// Fetch the pictures of `said` and keep them with it, each one that did not come through
    /// named in its words (which step failed, never where from). Whether there is anything to
    /// answer: words, or at least one picture.
    async fn fetch_pictures(&self, conn: &Conn, said: &mut Message, pictures: &[Media]) -> bool {
        if pictures.is_empty() {
            return true;
        }
        let l = self.k.language();
        let words = !said.text.trim().is_empty();
        let (mut kept, mut notes) = (vec![], vec![]);
        for (i, m) in pictures.iter().enumerate() {
            match conn.channel.picture(&conn.creds, m).await.and_then(|b| janus_model::attachments::check(b, i + 1)) {
                Ok(c) => kept.push(c),
                Err(e) => notes.push(tr!(l, "（一张图片没收下来：{e}）", "(A picture did not come through: {e})")),
            }
        }
        let note = (!notes.is_empty()).then(|| notes.join("\n"));
        let images = match self.keep_steward_images(&said.id, kept) {
            Ok(images) => images,
            Err(e) => {
                conn.kind().log(format!("没存下图片：{e:#}"));
                vec![]
            }
        };
        match self.k.db.set_message_pictures(&said.id, &images, note.as_deref()) {
            Ok(Some(m)) => *said = m,
            Ok(None) => {}
            Err(e) => conn.kind().log(format!("没记下图片：{e:#}")),
        }
        words || !said.images.is_empty()
    }

    /// Wait for the answer to the message sent at `at` (`asked`) and send it back: what became
    /// of it; none when the conversation was cleared meanwhile, or when it was answered together
    /// with a later message from there, which sends the answer for both (and notes it for this
    /// one). "Typing" is shown in the same task, so it stops with the answer however that ends
    /// (an abort too).
    async fn answer_one(self: &Arc<Self>, conn: &Conn, asked: Asked, to: &ReplyTo) -> Option<Delivery> {
        let kind = conn.kind();
        let ticket = OnceLock::new();
        let answered = {
            let typing = self.keep_typing(conn, to, &ticket);
            let answer = asked.answer();
            tokio::pin!(typing, answer);
            tokio::select! {
                a = &mut answer => a,
                () = &mut typing => answer.await,
            }
        };
        if let Some(ticket) = ticket.get()
            && self.why_not_send(conn, to.at).is_none()
        {
            conn.channel.typing(&conn.creds, ticket, false).await;
        }
        match answered {
            Ok(Some(a)) if a.deliver => {
                let d = self.send_written(conn, &a.reply.text, to).await;
                for id in &a.with {
                    if let Err(e) = self.k.db.set_outbox(id, kind, d, now_ms()) {
                        kind.log(format!("没记下回答发回的结果：{e:#}"));
                    }
                }
                Some(d)
            }
            Ok(Some(_)) => None,
            // Not answered: disconnected before its turn came, or the conversation was cleared
            // (and with it what became of the message).
            Ok(None) => (!self.channel_live(kind, conn.era)).then_some(Delivery::Disconnected),
            Err(e) => {
                kind.log(format!("回答失败：{e:#}"));
                // Stopped with its connection (disconnected, consent withdrawn): that is why it
                // was not answered, as when it was stopped before its turn.
                if !self.channel_live(kind, conn.era) {
                    return Some(Delivery::Disconnected);
                }
                let l = self.k.language();
                let text = here!(
                    l,
                    "这次没能回答，原因写在 Mac 上管家的页面里。",
                    "I could not answer this time; the reason is on the steward's page on the Mac."
                );
                self.send_plain(conn, &text, to).await;
                Some(Delivery::Failed)
            }
        }
    }

    /// Show the person "typing" while a reply to their message could still go (`why_not_send`, asked
    /// before the ticket and before each time), again every few seconds; the ticket is kept in
    /// `ticket` to stop showing it after.
    async fn keep_typing(&self, conn: &Conn, to: &ReplyTo, ticket: &OnceLock<String>) {
        if self.why_not_send(conn, to.at).is_some() {
            return;
        }
        let Some(t) = conn.channel.typing_ticket(&conn.creds, to).await else { return };
        let t = ticket.get_or_init(|| t);
        while self.why_not_send(conn, to.at).is_none() {
            conn.channel.typing(&conn.creds, t, true).await;
            tokio::time::sleep(conn.traits().typing_every).await;
        }
    }

    /// Why nothing more may be sent on `conn` for a message sent at `at`, if anything stops it:
    /// the connection was replaced or disconnected, has lapsed, or the channel takes no reply to it
    /// any more (`Traits::window`).
    fn why_not_send(&self, conn: &Conn, at: i64) -> Option<Delivery> {
        let kind = conn.kind();
        if !self.channel_live(kind, conn.era) {
            return Some(Delivery::Disconnected);
        }
        if conn.traits().window.is_some_and(|w| now_ms() - at > w) {
            return Some(Delivery::Expired);
        }
        let link = self.k.db.channel_link(kind).ok().flatten();
        link.is_none_or(|l| l.id != conn.creds.link.id || l.lapse.is_some()).then_some(Delivery::Lapsed)
    }

    /// Send what the steward wrote, in Markdown where the channel shows it.
    pub(super) async fn send_written(&self, conn: &Conn, text: &str, to: &ReplyTo) -> Delivery {
        self.send_parts(conn, parts(text, conn.traits(), conn.traits().markdown), to).await
    }

    /// Send words of Janus's or a tool's, shown as they are.
    pub(super) async fn send_plain(&self, conn: &Conn, text: &str, to: &ReplyTo) -> Delivery {
        self.send_parts(conn, parts(text, conn.traits(), false), to).await
    }

    /// Send `parts` to the person in answer to `to`: each tried a few times under one id when the
    /// channel cannot be reached, and none once anything stops it (`why_not_send`, asked before every try).
    async fn send_parts(&self, conn: &Conn, parts: Vec<Part>, to: &ReplyTo) -> Delivery {
        let kind = conn.kind();
        for (i, part) in parts.iter().enumerate() {
            // Once a part went, whatever stops the rest leaves the answer half sent.
            let stopped = |d: Delivery| if i > 0 { Delivery::Partial } else { d };
            let id = new_id(&format!("janus-{kind}-"));
            let mut tries = 0;
            loop {
                if let Some(d) = self.why_not_send(conn, to.at) {
                    return stopped(d);
                }
                match conn.channel.send(&conn.creds, to, &id, part).await {
                    Ok(()) => break,
                    Err(Unsent::Stale) => return stopped(Delivery::Lapsed),
                    Err(Unsent::Refused(why)) => {
                        kind.log(format!("没有收下回答（{why}）"));
                        return stopped(Delivery::Refused);
                    }
                    Err(Unsent::Failed(why)) => {
                        tries += 1;
                        if tries >= SEND_TRIES {
                            kind.log(format!("回答没发出去：{why}"));
                            return stopped(Delivery::Network);
                        }
                        tokio::time::sleep(RETRY).await;
                    }
                }
            }
        }
        Delivery::Sent
    }
}

/// `text` in parts no longer than the channel takes, each cut after a line where one is near the end. Cut
/// inside a code block of Markdown, a part ends the block and the next begins it again.
fn parts(text: &str, traits: &Traits, markdown: bool) -> Vec<Part> {
    let mut out = vec![];
    let mut rest = text.to_string();
    loop {
        let (part, more) = cut(&rest, traits, markdown);
        out.push(Part { text: part, markdown });
        match more {
            Some(more) => rest = more,
            None => return out,
        }
    }
}

/// The first part of `text`, and what is left for the next.
fn cut(text: &str, traits: &Traits, markdown: bool) -> (String, Option<String>) {
    let size = |s: &str| s.chars().map(traits.measure).sum::<usize>();
    if size(text) <= traits.text_max {
        return (text.to_string(), None);
    }
    // Room for the line that ends a code block.
    let max = traits.text_max - if markdown { 8 } else { 0 };
    let (mut used, mut end, mut after_line) = (0, 0, None);
    for (i, c) in text.char_indices() {
        used += (traits.measure)(c);
        if used > max {
            break;
        }
        end = i + c.len_utf8();
        if c == '\n' && used > max / 2 {
            after_line = Some(end);
        }
    }
    // A character longer than a part goes alone: a part is never empty.
    let end = after_line.unwrap_or(end).max(text.chars().next().map_or(0, char::len_utf8));
    let (part, left) = text.split_at(end);
    let (mut part, mut left) = (part.to_string(), left.to_string());
    let open = markdown.then(|| open_fence(&part)).flatten();
    // A fence too long to say again in every part is left as it is.
    if let Some((mark, line)) = open.filter(|(mark, line)| mark.len() < 8 && size(line) < max / 4) {
        if !part.ends_with('\n') {
            part.push('\n');
        }
        part.push_str(&mark);
        left = format!("{line}\n{left}");
    }
    (part, Some(left))
}

/// The code block `text` ends inside of: the mark that ends it and the line that begins it.
fn open_fence(text: &str) -> Option<(String, String)> {
    let mut open: Option<(String, String)> = None;
    for line in text.lines() {
        let words = line.trim_start();
        let Some(c) = words.chars().next().filter(|c| matches!(c, '`' | '~')) else { continue };
        let n = words.chars().take_while(|x| *x == c).count();
        match &open {
            Some((mark, _)) if mark.starts_with(c) && n >= mark.len() && words[n..].trim().is_empty() => open = None,
            Some(_) => {}
            None if n >= 3 && !(c == '`' && words[n..].contains('`')) => {
                open = Some((c.to_string().repeat(n), line.trim_end().to_string()));
            }
            None => {}
        }
    }
    open
}

#[cfg(test)]
mod tests {
    use super::super::wechat;
    use super::*;

    fn texts(text: &str, max: usize, markdown: bool) -> Vec<String> {
        let traits = Traits { text_max: max, ..wechat::TRAITS };
        parts(text, &traits, markdown).into_iter().map(|p| p.text).collect()
    }

    #[test]
    fn a_long_answer_goes_in_parts_cut_after_a_line() {
        assert_eq!(texts("短", 10, false), ["短"]);
        assert_eq!(texts("", 10, false), [""]);
        let text = format!("{}\n{}", "甲".repeat(7), "乙".repeat(7));
        let p = texts(&text, 10, false);
        assert_eq!(p, [format!("{}\n", "甲".repeat(7)), "乙".repeat(7)]);
        let p = texts(&"丙".repeat(25), 10, false);
        assert_eq!(p.iter().map(|s| s.chars().count()).collect::<Vec<_>>(), [10, 10, 5]);
    }

    /// Counted as the channel counts, and a code block goes on in the next part.
    #[test]
    fn a_part_ends_the_code_block_it_is_cut_in() {
        let code = format!("看：\n```rust\n{}```\n完", "let a = 1;\n".repeat(12));
        let p = texts(&code, 80, true);
        assert!(p.len() > 1 && p.iter().all(|s| s.chars().count() <= 80), "{p:?}");
        for part in &p {
            assert_eq!(open_fence(part), None, "{part}");
        }
        assert!(p[1].starts_with("```rust\nlet a = 1;"), "{}", p[1]);
        let whole: String = p.iter().map(|s| s.replace("```rust\n", "").replace("```", "")).collect();
        assert_eq!(whole.matches("let a = 1;").count(), 12, "nothing lost, nothing twice");
        let traits = Traits { text_max: 10, measure: char::len_utf16, ..wechat::TRAITS };
        let p: Vec<usize> =
            parts(&"😀".repeat(12), &traits, false).iter().map(|p| p.text.encode_utf16().count()).collect();
        assert_eq!(p, [10, 10, 4]);
    }
}
