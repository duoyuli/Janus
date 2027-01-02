//! Receiving from a channel and answering there, for one connection (`Conn`). One long poll after
//! another for the person's messages; each batch is kept at once with the cursor after it (the
//! messages not seen before, each waiting for its answer), so a restart neither loses nor keeps
//! twice what came. Each message is put in line for the conversation's agent as it comes, in
//! order, the way the app's are, and waits for its answer on its own: one written while the
//! steward answers goes into that run. Each answer goes back to the channel as a reply to the
//! message it answers (the newest of those answered together), while the connection is still the
//! one receiving. What cannot go for now (the network is down, the channel has it wait) is tried again in
//! its place, in order, for as long as the channel still takes it.

use super::buttons::{Button, Press};
use super::files::{self, Attached};
use super::{Channel, Creds, Later, Told, Traits, Trouble, WAITS_FOR};
use crate::Steward;
use crate::agent::conversation::Asked;
use crate::sidecar::PATIENCE;
use crate::store::StewardDb;
use crate::store::channels::{ChannelIn, ChannelKind, ChannelsDb, Delivery, Lapse, Lapsed, OutboxKind};
use crate::store::files::Receipt;
use crate::store::{Message, Via};
use anyhow::Result;
use janus_base::here;
use janus_base::problem::{Owner, Problem};
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::{mpsc, watch};

/// The pause after a failed poll, and after three in a row.
pub(super) const RETRY: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(2) };
const BACK_OFF: Duration = if cfg!(test) { Duration::from_millis(100) } else { Duration::from_secs(30) };
/// How long the answer waits for the model's provider before the person is told.
const TELL_WAIT: Duration = if cfg!(test) { Duration::from_millis(50) } else { Duration::from_secs(10) };
/// How many times a reply is tried when the channel cannot be reached: where it goes only for a while
/// (`Traits::window`), and where it may go any time, once receiving works all the same.
const SEND_TRIES: u32 = 3;
const SEND_TRIES_OPEN: u32 = 10;
/// The longest sleep in a wait to send, before it is asked again whether it may still go.
const LOOK: Duration = Duration::from_secs(5);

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
    /// The words the person wrote themselves, a voice message's as the channel heard them; none when it has
    /// none to read.
    pub text: Option<String>,
    /// What of it somebody else wrote, where the channel says so (`Message::forwarded`).
    pub forwarded: Option<String>,
    /// The pictures in it, to fetch when it is answered.
    pub pictures: Vec<Media>,
    /// The files in it, as well.
    pub files: Vec<Attached>,
}

/// Where a channel has a picture or a file of a message and the key it is encrypted with. Never written down,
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
    /// The channel has it ask again only after this long.
    Wait(Duration),
    /// The channel gives nothing until the person puts something right: what the page says. It is
    /// asked again every so often.
    Told(Told),
}

pub(crate) struct Batch {
    pub messages: Vec<Incoming>,
    /// The buttons pressed, by whoever did.
    pub presses: Vec<Press>,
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
    /// Under it, where the channel has them (`Traits::buttons`).
    pub buttons: Vec<Button>,
}

/// Why a part was not taken.
pub(crate) enum Unsent {
    /// The bot's token is no longer good.
    Stale,
    /// The channel does not take it, whenever it is tried: what the log says.
    Refused(String),
    /// The channel could not be reached; it may be tried again.
    Failed(String),
    /// The channel takes it only after this long.
    Wait(Duration),
    /// A file larger than the channel takes.
    TooBig,
    /// A file, which the person's bot may not send yet.
    NotAllowed,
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

/// What a connection has to see to, in the order it came.
pub(super) enum Reply {
    Answer(Ask),
    Say(Say),
    /// The files lined up for the answer to message `asked`, whose words went before a restart (`give`).
    Files {
        asked: String,
        to: ReplyTo,
    },
    /// A button the person pressed.
    Pressed(Press),
}

/// The person's words, pictures or files, kept in the conversation: fetch the pictures and the files, then answer.
pub(super) struct Ask {
    pub said: Message,
    pub pictures: Vec<Media>,
    pub files: Vec<Media>,
    pub to: ReplyTo,
}

/// What to say to the person without asking the steward.
pub(super) enum Say {
    /// A sticker, a place: what can be read for now.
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

    async fn receive_until_stopped(self: &Arc<Self>, conn: &Conn, tx: &mpsc::UnboundedSender<Reply>) -> Result<()> {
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
                Polled::Wait(long) => {
                    kind.log(format!("渠道要求等 {} 秒再收", long.as_secs()));
                    tokio::time::sleep(long).await;
                    continue;
                }
                Polled::Told(told) => {
                    failures += 1;
                    // Once may be Janus's own last wait, which the channel has not let go of yet.
                    if failures > 1 {
                        self.channel_trouble(conn, Some(Trouble::Told(told)));
                    }
                    tokio::time::sleep(if failures > 1 { BACK_OFF } else { RETRY }).await;
                    continue;
                }
                Polled::Stale => {
                    let again = link.lapse.is_none() && traits.lapse_retry.is_some();
                    self.channel_lapsed(conn, if again { Lapse::Paused } else { Lapse::Stopped })?;
                    continue;
                }
                Polled::Failed(why) => {
                    failures += 1;
                    kind.log(format!("收消息失败（第 {failures} 次）：{why}"));
                    if failures >= 3 {
                        self.channel_trouble(conn, Some(Trouble::Unreached(why)));
                        tokio::time::sleep(BACK_OFF).await;
                    } else {
                        tokio::time::sleep(RETRY).await;
                    }
                    continue;
                }
            };
            failures = 0;
            self.channel_trouble(conn, None);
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

    /// Note why `conn` receives nothing for now, or that it does; the page shows it.
    fn channel_trouble(&self, conn: &Conn, now: Option<Trouble>) {
        let one = self.state.channels.of(conn.kind());
        let changed = {
            let receiving = one.receiving.lock().unwrap();
            let mut trouble = one.trouble.lock().unwrap();
            let live = receiving.as_ref().is_some_and(|r| r.era == conn.era);
            let changed = live && trouble.is_some() != now.is_some();
            if live {
                *trouble = now;
            }
            changed
        };
        if changed {
            self.steward_changed();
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

    /// Keep what the person the bot is bound to wrote and pressed in `batch` and was not seen before, with
    /// the cursor after it; drop everyone else's. What to answer comes back, in order; none when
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
            let passed = m.forwarded.as_deref().is_some_and(|t| !t.trim().is_empty());
            let more = m.pictures.len() + m.files.len() + usize::from(passed);
            let mut said = Steward::steward_said(m.text.as_deref().unwrap_or_default(), Via::Channel(kind), more);
            if let Some(said) = &mut said {
                said.files = files::listed(&m.files);
                said.forwarded.clone_from(&m.forwarded);
            }
            // Seen per bot: nothing says message ids are unique across them.
            let key = m.key.as_ref().map(|k| format!("{}/{k}", link.bot_id));
            kept.push((key, said, m));
        }
        let of_others = batch.presses.len();
        let mut presses = batch.presses;
        presses.retain(|p| p.from.as_deref() == Some(link.user_id.as_str()));
        dropped += of_others - presses.len();
        if dropped > 0 {
            kind.log(format!("丢掉 {dropped} 条不是绑定的人发来的消息"));
        }
        let pressed = |p: &Press| p.key.as_ref().map(|k| format!("{}/press/{k}", link.bot_id));
        let new: Vec<ChannelIn> = kept
            .iter()
            .map(|(key, said, _)| ChannelIn { key: key.clone(), said: said.as_ref() })
            .chain(presses.iter().map(|p| ChannelIn { key: pressed(p), said: None }))
            .collect();
        let Some(mut fresh) = self.k.db.channel_received(link, &new, &batch.cursor, last_in, now_ms())? else {
            return Ok(None);
        };
        let fresh_presses = fresh.split_off(kept.len());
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
                Some(said) => {
                    let files = m.files.into_iter().map(|f| f.media).collect();
                    Reply::Answer(Ask { said, pictures: m.pictures, files, to })
                }
                None => Reply::Say(Say::NotText { to }),
            });
        }
        // The person wrote: their latest message is kept for the briefs and the runs' notes to go
        // by, and what still waits goes before the answers.
        if let Some(to) = latest {
            self.keep_reply_to(conn, &to);
            replies.splice(0..0, self.waiting(kind, &to));
        }
        let pressed = presses.into_iter().zip(fresh_presses).filter(|(_, fresh)| *fresh);
        replies.extend(pressed.map(|(p, _)| Reply::Pressed(p)));
        if last_in.is_some() {
            self.steward_changed();
        }
        Ok(Some(replies))
    }

    /// See to what comes in `rx` for connection `conn`, each kind in a line of its own, so that fetching or
    /// uploading a file, which takes as long as it takes, holds up no button pressed and nothing that waits to go.
    /// A message, and the files of an answer, still come only after what was to go before them went.
    pub(super) async fn answer_channel(self: Arc<Self>, conn: Arc<Conn>, mut rx: mpsc::UnboundedReceiver<Reply>) {
        let (to_go, going) = mpsc::unbounded_channel();
        let (to_answer, answering) = mpsc::unbounded_channel();
        let (to_upload, uploading) = mpsc::unbounded_channel();
        let (to_press, pressing) = mpsc::unbounded_channel();
        // How many of those to go went.
        let (went, gone) = watch::channel(0usize);
        let sorted = async move {
            let mut before = 0;
            while let Some(r) = rx.recv().await {
                // The lines end after this one does.
                let _ = match r {
                    Reply::Answer(ask) => to_answer.send((ask, before)).ok(),
                    Reply::Files { asked, to } => to_upload.send((asked, to, before)).ok(),
                    Reply::Pressed(p) => to_press.send(p).ok(),
                    Reply::Say(say) => {
                        before += 1;
                        to_go.send(say).ok()
                    }
                };
            }
        };
        tokio::join!(
            sorted,
            self.say_in_line(&conn, going, &went),
            self.answer_in_line(&conn, answering, gone.clone()),
            self.upload_in_line(&conn, uploading, gone),
            self.press_in_line(&conn, pressing),
        );
    }

    /// Send what is to go in `rx`, one after another, and count them in `went`.
    async fn say_in_line(&self, conn: &Conn, mut rx: mpsc::UnboundedReceiver<Say>, went: &watch::Sender<usize>) {
        let kind = conn.kind();
        while let Some(say) = rx.recv().await {
            let sent = match say {
                Say::NotText { to } => {
                    self.send_plain(conn, &kind.words(self.k.language()).not_text, &to).await;
                    Ok(())
                }
                Say::Waiting { id, to } => self.send_waiting(conn, &id, &to).await,
                Say::Digest { ids, to } => self.send_digest(conn, &ids, &to).await,
            };
            if let Err(e) = sent {
                kind.log(format!("等着发的消息没发：{e:#}"));
            }
            went.send_modify(|n| *n += 1);
        }
    }

    /// Do what the buttons pressed in `rx` say, one after another: a second press of the same finds the first done.
    async fn press_in_line(self: &Arc<Self>, conn: &Conn, mut rx: mpsc::UnboundedReceiver<Press>) {
        while let Some(p) = rx.recv().await {
            self.press(conn, &p).await;
        }
    }

    /// Send the files in `rx` of answers that went before a restart, each once what was before it went.
    async fn upload_in_line(
        &self,
        conn: &Conn,
        mut rx: mpsc::UnboundedReceiver<(String, ReplyTo, usize)>,
        mut gone: watch::Receiver<usize>,
    ) {
        while let Some((asked, to, before)) = rx.recv().await {
            let _ = gone.wait_for(|n| *n >= before).await;
            self.send_files(conn, &[&asked], Delivery::Sent, &to).await;
        }
    }

    /// Answer the messages in `rx` in order, each once what was before it went: put in line as it comes, with
    /// what came in it fetched, and its answer waited for on its own, ended with this task.
    async fn answer_in_line(
        self: &Arc<Self>,
        conn: &Arc<Conn>,
        mut rx: mpsc::UnboundedReceiver<(Ask, usize)>,
        mut gone: watch::Receiver<usize>,
    ) {
        let kind = conn.kind();
        let mut answering = tokio::task::JoinSet::new();
        while let Some((Ask { mut said, pictures, files, to }, before)) = rx.recv().await {
            while answering.try_join_next().is_some() {}
            // What comes after waits until they are here: it may be what is to be done with them.
            let words = said.has_words();
            self.fetch_pictures(conn, &mut said, &pictures).await;
            self.take_files(conn, &mut said, &files).await;
            self.read_files(&said).await;
            let _ = gone.wait_for(|n| *n >= before).await;
            let kept = !said.images.is_empty() || said.files.iter().any(|f| f.state == Receipt::Kept);
            if !words && !kept {
                let text = files::nothing_kept(kind, &said, !pictures.is_empty(), self.k.language());
                self.send_plain(conn, &text, &to).await;
                self.answered(kind, &said.id, Some(Delivery::Failed));
                continue;
            }
            // In line at once, in the order it came; answered on its own, so the next
            // message is taken in while the steward answers this one.
            let era = conn.era;
            let app = self.clone();
            let asked = self.steward_ask(&said, move || app.channel_live(kind, era), None, PATIENCE);
            let (app, conn) = (self.clone(), conn.clone());
            answering.spawn(async move {
                let outcome = app.answer_one(&conn, &said.id, asked, &to).await;
                app.answered(kind, &said.id, outcome);
            });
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
    /// noted under its words (which step failed, never where from).
    async fn fetch_pictures(&self, conn: &Conn, said: &mut Message, pictures: &[Media]) {
        if pictures.is_empty() {
            return;
        }
        let l = self.k.language();
        let (mut kept, mut notes) = (vec![], vec![]);
        for (i, m) in pictures.iter().enumerate() {
            match self.take_picture(conn, m, i + 1).await {
                Ok(c) => kept.push(c),
                Err(e) => notes.push(tr!(l, "（一张图片没收下来：{e}）", "(A picture did not come through: {e})")),
            }
        }
        let images = match self.keep_steward_images(&said.id, kept) {
            Ok(images) => images,
            Err(e) => {
                conn.kind().log(format!("没存下图片：{e:#}"));
                vec![]
            }
        };
        match self.k.db.set_message_pictures(&said.id, &images, &notes.join("\n")) {
            Ok(Some(m)) => *said = m,
            Ok(None) => {}
            Err(e) => conn.kind().log(format!("没记下图片：{e:#}")),
        }
    }

    /// Wait for the answer to message `said` (`asked`) and send it back, then its files: what became
    /// of it; none when that is noted already, as it is once it was sent, when the conversation was
    /// cleared meanwhile, or when it was answered together with a later message from there, which sends
    /// the answer for both (and notes it for this one). "Typing" is shown in the same task, so it stops with the answer however that ends
    /// (an abort too).
    async fn answer_one(self: &Arc<Self>, conn: &Conn, said: &str, asked: Asked, to: &ReplyTo) -> Option<Delivery> {
        let kind = conn.kind();
        let ticket = OnceLock::new();
        let answered = {
            let beside = async { tokio::join!(self.keep_typing(conn, to, &ticket), self.tell_wait(conn, to)) };
            let answer = asked.answer();
            tokio::pin!(beside, answer);
            tokio::select! {
                a = &mut answer => a,
                _ = &mut beside => answer.await,
            }
        };
        if let Some(ticket) = ticket.get()
            && self.why_not_send(conn, to.at).is_none()
        {
            conn.channel.typing(&conn.creds, ticket, false).await;
        }
        match answered {
            Ok(Some(a)) if a.deliver => {
                let sent = self.send_row(conn, said, OutboxKind::Answer, &a.reply, to).await;
                let d = sent.unwrap_or_else(|e| {
                    kind.log(format!("没写好要发的回答：{e:#}"));
                    Delivery::Failed
                });
                let asked: Vec<&str> = a.with.iter().map(String::as_str).chain([said]).collect();
                // Before the files: were Janus stopped while one goes, the words do not go again.
                for id in &asked {
                    self.answered(kind, id, Some(d));
                }
                self.send_files(conn, &asked, d, to).await;
                None
            }
            Ok(Some(_)) => None,
            // Not answered: disconnected before its turn came, or the conversation was cleared
            // (and with it what became of the message).
            Ok(None) => (!self.channel_live(kind, conn.era)).then_some(Delivery::Disconnected),
            Err(e) => {
                kind.log(format!("回答失败：{e:#}"));
                self.files_not_sent(said, Delivery::Failed);
                // Stopped with its connection (disconnected, consent withdrawn): that is why it
                // was not answered, as when it was stopped before its turn.
                if !self.channel_live(kind, conn.era) {
                    return Some(Delivery::Disconnected);
                }
                let l = self.k.language();
                // What only time helps is said here whole; what is to be set right is on the Mac.
                let text = match e.downcast_ref::<Problem>().filter(|p| p.owner == Owner::Wait) {
                    Some(p) => tr!(l, "这次没能回答：{}。{}", "I could not answer this time: {}. {}", p.title, p.fix),
                    None => here!(
                        l,
                        "这次没能回答，原因写在 Mac 上管家的页面里。",
                        "I could not answer this time; the reason is on the steward's page on the Mac."
                    ),
                };
                self.send_plain(conn, &text, to).await;
                Some(Delivery::Failed)
            }
        }
    }

    /// Tell the person, once a run, that the answer waits for the model's provider, when it does for a while:
    /// "typing" alone would look stuck.
    async fn tell_wait(&self, conn: &Conn, to: &ReplyTo) {
        let waits = &self.state.talking.waits;
        let mut seen = waits.subscribe();
        loop {
            if seen.wait_for(|w| w.fault.is_some()).await.is_err() {
                return;
            }
            if let Ok(Ok(_)) = tokio::time::timeout(TELL_WAIT, seen.wait_for(|w| w.fault.is_none())).await {
                continue;
            }
            let mut fault = None;
            waits.send_if_modified(|w| {
                if !w.told.contains(&conn.kind()) {
                    fault = w.fault;
                    w.told.extend(fault.map(|_| conn.kind()));
                }
                false
            });
            if let Some(fault) = fault
                && self.why_not_send(conn, to.at).is_none()
            {
                self.send_plain(conn, &fault.told_waiting(self.k.language()), to).await;
            }
            return;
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
    /// any more (`Traits::window`; where it always does, it is too old, `WAITS_FOR`).
    fn why_not_send(&self, conn: &Conn, at: i64) -> Option<Delivery> {
        let kind = conn.kind();
        if !self.channel_live(kind, conn.era) {
            return Some(Delivery::Disconnected);
        }
        if now_ms() - at > conn.traits().window.unwrap_or(WAITS_FOR) {
            return Some(Delivery::Expired);
        }
        let link = self.k.db.channel_link(kind).ok().flatten();
        link.is_none_or(|l| l.id != conn.creds.link.id || l.lapse.is_some()).then_some(Delivery::Lapsed)
    }

    /// Send message `m`, which row `message` of the outbox sends as `kind`, with the buttons for what it
    /// asks where the channel has them.
    pub(super) async fn send_row(
        &self,
        conn: &Conn,
        message: &str,
        kind: OutboxKind,
        m: &Message,
        to: &ReplyTo,
    ) -> Result<Delivery> {
        let mut parts = self.parts_to_send(conn, kind, m)?;
        let face = if conn.traits().buttons { self.face(conn, message, kind)? } else { Default::default() };
        if !face.buttons.is_empty()
            && let Some(last) = parts.pop()
        {
            parts.push(face.on(last, conn));
        }
        let (d, sent) = self.send_parts(conn, parts, to).await;
        if let Some(sent) = sent.filter(|_| !face.buttons.is_empty()) {
            self.offer(conn, message, &sent, &face).await;
        }
        Ok(d)
    }

    /// Send words of Janus's or a tool's, shown as they are.
    pub(super) async fn send_plain(&self, conn: &Conn, text: &str, to: &ReplyTo) -> Delivery {
        self.send_parts(conn, parts(text, conn.traits(), false), to).await.0
    }

    /// Send `parts` to the person in answer to `to`: each tried under one id again when the
    /// channel cannot be reached, and none once anything stops it (`why_not_send`, asked before every try).
    /// What became of them, and what the channel calls the last, once all went.
    async fn send_parts(&self, conn: &Conn, parts: Vec<Part>, to: &ReplyTo) -> (Delivery, Option<String>) {
        let mut sent = None;
        for (i, part) in parts.iter().enumerate() {
            let id = new_id(&format!("janus-{}-", conn.kind()));
            match self.keep_sending(conn, to.at, &|| true, || conn.channel.send(&conn.creds, to, &id, part)).await {
                Ok(as_what) => sent = as_what,
                // Once a part went, whatever stops the rest leaves the answer half sent.
                Err(d) => return (if i > 0 { Delivery::Partial } else { d }, None),
            }
        }
        (Delivery::Sent, sent)
    }

    /// `send` one thing on `conn` for a message sent at `at` until the channel took it: again when it cannot be
    /// reached or has it wait, and not once anything stops it (`why_not_send`, asked before every try), or it is not
    /// wanted any more (`still`). Why it did not go, when it did not.
    pub(super) async fn keep_sending<'a, T>(
        &self,
        conn: &Conn,
        at: i64,
        still: &(dyn Fn() -> bool + Sync),
        send: impl Fn() -> Later<'a, Result<T, Unsent>>,
    ) -> Result<T, Delivery> {
        let (kind, open) = (conn.kind(), conn.traits().window.is_none());
        let stopped = || self.why_not_send(conn, at).or_else(|| (!still()).then_some(Delivery::Settled));
        let mut tries = 0;
        loop {
            if let Some(d) = stopped() {
                return Err(d);
            }
            let pause = match send().await {
                Ok(sent) => return Ok(sent),
                Err(Unsent::Wait(long)) => {
                    kind.log(format!("渠道要求等 {} 秒再发", long.as_secs()));
                    long
                }
                Err(Unsent::Stale) => return Err(Delivery::Lapsed),
                Err(Unsent::TooBig) => return Err(Delivery::TooBig),
                Err(Unsent::NotAllowed) => return Err(Delivery::NotAllowed),
                Err(Unsent::Refused(why)) => {
                    kind.log(format!("没有收下（{why}）"));
                    return Err(Delivery::Refused);
                }
                Err(Unsent::Failed(why)) => {
                    tries += 1;
                    // Where it may go any time, it waits for the network to come back.
                    let down = open && self.state.channels.of(kind).trouble.lock().unwrap().is_some();
                    if tries >= if open { SEND_TRIES_OPEN } else { SEND_TRIES } && !down {
                        kind.log(format!("没发出去：{why}"));
                        return Err(Delivery::Network);
                    }
                    if open { BACK_OFF.min(RETRY * (1 << (tries - 1).min(8))) } else { RETRY }
                }
            };
            let until = tokio::time::Instant::now() + pause;
            while tokio::time::Instant::now() < until && stopped().is_none() {
                tokio::time::sleep_until(until.min(tokio::time::Instant::now() + LOOK)).await;
            }
        }
    }
}

/// `text` in parts no longer than the channel takes, each cut after a line where one is near the end. Cut
/// inside a code block of Markdown, a part ends the block and the next begins it again.
pub(super) fn parts(text: &str, traits: &Traits, markdown: bool) -> Vec<Part> {
    let mut out = vec![];
    let mut rest = text.to_string();
    loop {
        let (part, more) = cut(&rest, traits.text_max, traits.measure, markdown);
        out.push(Part { text: part, markdown, buttons: vec![] });
        match more {
            Some(more) => rest = more,
            None => return out,
        }
    }
}

/// The first part of `text`, no longer than `text_max` by `measure`, and what is left for the next.
pub(super) fn cut(text: &str, text_max: usize, measure: fn(char) -> usize, markdown: bool) -> (String, Option<String>) {
    let size = |s: &str| s.chars().map(measure).sum::<usize>();
    if size(text) <= text_max {
        return (text.to_string(), None);
    }
    // Room for the line that ends a code block.
    let max = text_max.saturating_sub(if markdown { 8 } else { 0 });
    let (mut used, mut end, mut after_line) = (0, 0, None);
    for (i, c) in text.char_indices() {
        used += measure(c);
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
