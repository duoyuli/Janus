//! Receiving from WeChat and answering there, for one connection (`Conn`). One long poll after
//! another for the person's messages; each batch is kept at once with the cursor after it (the
//! messages not seen before, each waiting for its answer), so a restart neither loses nor keeps
//! twice what came. Each message is put in line for the conversation's agent as it comes, in
//! order, the way the app's are, and waits for its answer on its own: one written while the
//! steward answers goes into that run. Each answer goes back to WeChat with the context of the
//! message it answers (the newest of those answered together), while the connection is still the
//! one receiving.

use super::REPLY_WINDOW;
use super::ilink::{Ilink, LONG_POLL, Media, STALE_TOKEN, TEXT_MAX, Updates};
use crate::app::App;
use crate::steward::agent::conversation::Asked;
use crate::steward::store::StewardDb;
use crate::steward::store::wechat::WechatDb;
use crate::steward::store::wechat::{Lapse, Lapsed, WechatDelivery, WechatIn, WechatLink};
use crate::steward::store::{Message, Via};
use anyhow::Result;
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::mpsc;

/// How long receiving stops after iLink says the token is no longer good, before one more try.
pub(super) const LAPSE_PAUSE: i64 = 3600 * 1000;
/// The pause after a failed poll, and after three in a row.
const RETRY: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(2) };
const BACK_OFF: Duration = if cfg!(test) { Duration::from_millis(100) } else { Duration::from_secs(30) };
/// How many times a reply is tried when WeChat cannot be reached.
const SEND_TRIES: u32 = 3;
/// How often "typing" is shown again while the steward thinks.
const TYPING_EVERY: Duration = if cfg!(test) { Duration::from_millis(50) } else { Duration::from_secs(5) };

/// One connection, as receiving and answering use it: what it was when it started. Once
/// another took its place, or it was disconnected (`App::wechat_live`), nothing more is sent.
pub(crate) struct Conn {
    pub era: u64,
    pub ilink: Ilink,
    pub link: WechatLink,
    pub token: String,
}

/// What to send to the person: back for one message they wrote, or a brief.
pub(super) enum Reply {
    /// Their words or pictures, kept in the conversation: fetch the pictures, then answer.
    Answer { said: Message, pictures: Vec<Media>, context: String, at: i64 },
    /// A file or video: say only words and pictures are read for now.
    NotText { context: String, at: i64 },
    /// What row `id` of the outbox has to go (a brief, a team's note, an answer kept before a
    /// restart), in `context` of the person's message sent at `at` (`brief`).
    Waiting { id: String, context: String, at: i64 },
    /// The teams' notes of rows `ids`, which waited together: one message saying what they are.
    Digest { ids: Vec<String>, context: String, at: i64 },
}

impl App {
    /// Receive until disconnected, or until the connection lapses for good; after a failure
    /// here (the database), again a little later.
    // @project-doc docs/domains/20261206-steward_wechat.md#wechat_receive
    pub(super) async fn receive(self: Arc<Self>, conn: Arc<Conn>, tx: mpsc::UnboundedSender<Reply>) {
        while let Err(e) = self.receive_until_stopped(&conn, &tx).await {
            janus_base::config::log(format!("微信：收消息出错，稍后再收：{e:#}"));
            tokio::time::sleep(BACK_OFF).await;
        }
    }

    async fn receive_until_stopped(&self, conn: &Conn, tx: &mpsc::UnboundedSender<Reply>) -> Result<()> {
        let (base, token) = (&conn.link.base_url, &conn.token);
        let mut wait = LONG_POLL;
        let mut failures = 0;
        let mut started = false;
        loop {
            let Some(link) = self.k.db.wechat_link()?.filter(|l| l.id == conn.link.id) else { return Ok(()) };
            match link.lapse {
                Some(Lapsed { how: Lapse::Stopped, .. }) => return Ok(()),
                Some(Lapsed { how: Lapse::Paused, at }) => {
                    let left = at + LAPSE_PAUSE - now_ms();
                    if left > 0 {
                        tokio::time::sleep(Duration::from_millis(left as u64)).await;
                        continue;
                    }
                }
                None if !started => {
                    started = true;
                    let stopping = self.steward.wechat.stopping.lock().unwrap().clone();
                    super::stopped(stopping).await;
                    if !conn.ilink.notify(base, token, true).await {
                        janus_base::config::log("微信：通知开始收消息没有成功，照样收");
                    }
                }
                None => {}
            }
            let u = match conn.ilink.updates(base, token, &link.cursor, wait).await {
                // Nothing came before the poll ended: nothing to keep, and nothing said about
                // the token either.
                Ok(None) => continue,
                Ok(Some(u)) if u.error.is_none() => u,
                Ok(Some(u)) if u.error == Some(STALE_TOKEN) => {
                    let next = if link.lapse.is_none() { Lapse::Paused } else { Lapse::Stopped };
                    janus_base::config::log(format!("微信：凭据失效（{}）", next.as_str()));
                    self.k.db.set_wechat_lapse(&link.id, Some(Lapsed { how: next, at: now_ms() }))?;
                    self.steward_changed();
                    continue;
                }
                other => {
                    failures += 1;
                    let why = match other {
                        Ok(u) => format!("ret {}", u.map_or(0, |u| u.error.unwrap_or_default())),
                        Err(e) => format!("{e:#}"),
                    };
                    janus_base::config::log(format!("微信：收消息失败（第 {failures} 次）：{why}"));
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
                janus_base::config::log("微信：凭据又能用了");
                self.k.db.set_wechat_lapse(&link.id, None)?;
                started = false;
                // What waited while it was paused goes now, if WeChat still takes it.
                self.queue_wechat_waiting()?;
                self.steward_changed();
            }
            if let Some(w) = u.next_wait {
                wait = w;
            }
            // None: this connection was disconnected or replaced while it polled.
            let Some(replies) = self.keep_wechat(conn, &u)? else { return Ok(()) };
            for r in replies {
                let _ = tx.send(r);
            }
        }
    }

    /// Keep what the person who scanned wrote in batch `u` and was not seen before, with the
    /// cursor after it; drop everyone else's. What to answer comes back, in order; none when
    /// `conn` is no longer the connection, and then nothing is kept.
    pub(super) fn keep_wechat(&self, conn: &Conn, u: &Updates) -> Result<Option<Vec<Reply>>> {
        let person = conn.link.user_id.as_str();
        let (mut kept, mut last_in, mut dropped) = (vec![], None, 0);
        for m in &u.messages {
            if m.kind != 1 || m.from != person {
                dropped += 1;
                continue;
            }
            last_in = last_in.max(Some(m.at));
            let said = App::steward_said(m.text.as_deref().unwrap_or_default(), Via::Wechat, m.pictures.len());
            // Seen per ClawBot: nothing says message ids are unique across them.
            let key = m.key.as_ref().map(|k| format!("{}/{k}", conn.link.bot_id));
            kept.push((key, said, m));
        }
        if dropped > 0 {
            janus_base::config::log(format!("微信：丢掉 {dropped} 条不是绑定的人发来的消息"));
        }
        let batch: Vec<WechatIn> =
            kept.iter().map(|(key, said, _)| WechatIn { key: key.clone(), said: said.as_ref() }).collect();
        let Some(fresh) = self.k.db.wechat_received(&conn.link.id, &batch, &u.cursor, last_in, now_ms())? else {
            return Ok(None);
        };
        let mut replies = vec![];
        let mut latest: Option<(String, i64)> = None;
        for ((_, said, m), fresh) in kept.into_iter().zip(fresh) {
            if !fresh {
                continue;
            }
            let (context, at) = (m.context.clone(), m.at);
            if latest.as_ref().is_none_or(|(_, t)| at >= *t) {
                latest = Some((context.clone(), at));
            }
            replies.push(match said {
                Some(said) => Reply::Answer { said, pictures: m.pictures.clone(), context, at },
                None => Reply::NotText { context, at },
            });
        }
        // The person wrote: their latest context is kept for the briefs and the teams' notes,
        // and what still waits goes before the answers.
        if let Some((context, at)) = latest {
            self.keep_wechat_context(conn, &context, at);
            replies.splice(0..0, self.wechat_waiting(&context, at));
        }
        if last_in.is_some() {
            self.steward_changed();
        }
        Ok(Some(replies))
    }

    /// Answer what comes in `rx` for connection `conn`, in order: each message is put in line as
    /// it comes and its answer waited for on its own, ended with this task.
    pub(super) async fn answer_wechat(self: Arc<Self>, conn: Arc<Conn>, mut rx: mpsc::UnboundedReceiver<Reply>) {
        let mut answering = tokio::task::JoinSet::new();
        while let Some(r) = rx.recv().await {
            while answering.try_join_next().is_some() {}
            let l = self.k.language();
            match r {
                Reply::NotText { context, at } => {
                    let text = tr!(
                        l,
                        "暂时只能看文字、语音和图片。",
                        "For now I can only read text, voice messages and pictures."
                    );
                    self.send_wechat(&conn, &text, &context, at).await;
                }
                Reply::Waiting { id, context, at } => {
                    if let Err(e) = self.send_wechat_waiting(&conn, &id, &context, at).await {
                        janus_base::config::log(format!("微信：等着发的消息没发：{e:#}"));
                    }
                }
                Reply::Digest { ids, context, at } => {
                    if let Err(e) = self.send_wechat_digest(&conn, &ids, &context, at).await {
                        janus_base::config::log(format!("微信：攒下的团队消息没发：{e:#}"));
                    }
                }
                Reply::Answer { mut said, pictures, context, at } => {
                    if !self.wechat_pictures(&conn, &mut said, &pictures).await {
                        let text = tr!(
                            l,
                            "图片没收下来，再发一次试试。",
                            "The picture did not come through; try sending it again."
                        );
                        self.send_wechat(&conn, &text, &context, at).await;
                        self.wechat_answered(&said.id, Some(WechatDelivery::Failed));
                        continue;
                    }
                    // In line at once, in the order it came; answered on its own, so the next
                    // message is taken in while the steward answers this one.
                    let era = conn.era;
                    let app = self.clone();
                    let asked = self.steward_ask(&said, move || app.wechat_live(era), None);
                    let (app, conn) = (self.clone(), conn.clone());
                    answering.spawn(async move {
                        let outcome = app.answer_one(&conn, asked, &context, at).await;
                        app.wechat_answered(&said.id, outcome);
                    });
                }
            }
        }
        while answering.join_next().await.is_some() {}
    }

    /// Note what became of the answer to message `id`, when anything did.
    fn wechat_answered(&self, id: &str, outcome: Option<WechatDelivery>) {
        if let Some(d) = outcome
            && let Err(e) = self.k.db.set_outbox(id, d, now_ms())
        {
            janus_base::config::log(format!("微信：没记下回答发回的结果：{e:#}"));
        }
        self.steward_changed();
    }

    /// Fetch the pictures of `said` and keep them with it, each one that did not come through
    /// named in its words (which step failed, never where from). Whether there is anything to
    /// answer: words, or at least one picture.
    async fn wechat_pictures(&self, conn: &Conn, said: &mut Message, pictures: &[Media]) -> bool {
        if pictures.is_empty() {
            return true;
        }
        let l = self.k.language();
        let words = !said.text.trim().is_empty();
        let (mut kept, mut notes) = (vec![], vec![]);
        for (i, m) in pictures.iter().enumerate() {
            match conn.ilink.picture(m).await.and_then(|b| janus_model::attachments::check(b, i + 1)) {
                Ok(c) => kept.push(c),
                Err(e) => notes.push(tr!(l, "（一张图片没收下来：{e}）", "(A picture did not come through: {e})")),
            }
        }
        let note = (!notes.is_empty()).then(|| notes.join("\n"));
        let images = match self.keep_steward_images(&said.id, kept) {
            Ok(images) => images,
            Err(e) => {
                janus_base::config::log(format!("微信：没存下图片：{e:#}"));
                vec![]
            }
        };
        match self.k.db.set_message_pictures(&said.id, &images, note.as_deref()) {
            Ok(Some(m)) => *said = m,
            Ok(None) => {}
            Err(e) => janus_base::config::log(format!("微信：没记下图片：{e:#}")),
        }
        words || !said.images.is_empty()
    }

    /// Wait for the answer to the message sent at `at` (`asked`) and send it back: what became
    /// of it; none when the conversation was cleared meanwhile, or when it was answered together
    /// with a later message from WeChat, which sends the answer for both (and notes it for this
    /// one). "Typing" is shown in the same task, so it stops with the answer however that ends
    /// (an abort too).
    async fn answer_one(self: &Arc<Self>, conn: &Conn, asked: Asked, context: &str, at: i64) -> Option<WechatDelivery> {
        let ticket = OnceLock::new();
        let answered = {
            let typing = self.keep_typing(conn, context, at, &ticket);
            let answer = asked.answer();
            tokio::pin!(typing, answer);
            tokio::select! {
                a = &mut answer => a,
                () = &mut typing => answer.await,
            }
        };
        if let Some(ticket) = ticket.get()
            && self.why_not_send(conn, at).is_none()
        {
            let (base, token, user) = (&conn.link.base_url, &conn.token, &conn.link.user_id);
            conn.ilink.typing(base, token, user, ticket, false).await;
        }
        match answered {
            Ok(Some(a)) if a.deliver => {
                let d = self.send_wechat(conn, &a.reply.text, context, at).await;
                for id in &a.with {
                    if let Err(e) = self.k.db.set_outbox(id, d, now_ms()) {
                        janus_base::config::log(format!("微信：没记下回答发回的结果：{e:#}"));
                    }
                }
                Some(d)
            }
            Ok(Some(_)) => None,
            // Not answered: disconnected before its turn came, or the conversation was cleared
            // (and with it what became of the message).
            Ok(None) => (!self.wechat_live(conn.era)).then_some(WechatDelivery::Disconnected),
            Err(e) => {
                janus_base::config::log(format!("微信：回答失败：{e:#}"));
                // Stopped with its connection (disconnected, consent withdrawn): that is why it
                // was not answered, as when it was stopped before its turn.
                if !self.wechat_live(conn.era) {
                    return Some(WechatDelivery::Disconnected);
                }
                let l = self.k.language();
                let text = tr!(
                    l,
                    "这次没能回答，原因写在 Mac 上管家的页面里。",
                    "I could not answer this time; the reason is on the steward's page on the Mac."
                );
                self.send_wechat(conn, &text, context, at).await;
                Some(WechatDelivery::Failed)
            }
        }
    }

    /// Show the person "typing" while a reply to their message sent at `at` could still go
    /// (`why_not_send`, asked before the ticket and before each time), again every few
    /// seconds; the ticket is kept in `ticket` to stop showing it after.
    async fn keep_typing(&self, conn: &Conn, context: &str, at: i64, ticket: &OnceLock<String>) {
        let (base, token, user) = (&conn.link.base_url, &conn.token, &conn.link.user_id);
        if self.why_not_send(conn, at).is_some() {
            return;
        }
        let Some(t) = conn.ilink.typing_ticket(base, token, user, context).await else { return };
        let t = ticket.get_or_init(|| t);
        while self.why_not_send(conn, at).is_none() {
            conn.ilink.typing(base, token, user, t, true).await;
            tokio::time::sleep(TYPING_EVERY).await;
        }
    }

    /// Why nothing more may be sent on `conn` for a message sent at `at`, if anything stops it:
    /// the connection was replaced or disconnected, has lapsed, or WeChat's 24 hours are over.
    fn why_not_send(&self, conn: &Conn, at: i64) -> Option<WechatDelivery> {
        if !self.wechat_live(conn.era) {
            Some(WechatDelivery::Disconnected)
        } else if now_ms() - at > REPLY_WINDOW {
            Some(WechatDelivery::Expired)
        } else if self.k.db.wechat_link().ok().flatten().is_none_or(|l| l.id != conn.link.id || l.lapse.is_some()) {
            Some(WechatDelivery::Lapsed)
        } else {
            None
        }
    }

    /// Send `text` to the person in WeChat, replying in `context` to their message sent at `at`:
    /// in parts when it is long, each part tried a few times under one id when WeChat cannot be
    /// reached, and none once anything stops it (`why_not_send`, asked before every try).
    pub(super) async fn send_wechat(&self, conn: &Conn, text: &str, context: &str, at: i64) -> WechatDelivery {
        let (base, token, user) = (&conn.link.base_url, &conn.token, &conn.link.user_id);
        for (i, part) in parts(text, TEXT_MAX).iter().enumerate() {
            // Once a part went, whatever stops the rest leaves the answer half sent.
            let stopped = |d: WechatDelivery| if i > 0 { WechatDelivery::Partial } else { d };
            let client_id = new_id("janus-wechat-");
            let mut tries = 0;
            loop {
                if let Some(d) = self.why_not_send(conn, at) {
                    return stopped(d);
                }
                match conn.ilink.send_text(base, token, user, context, &client_id, part).await {
                    Ok(None) => break,
                    Ok(Some(STALE_TOKEN)) => return stopped(WechatDelivery::Lapsed),
                    Ok(Some(ret)) => {
                        janus_base::config::log(format!("微信：没有收下回答（ret {ret}）"));
                        return stopped(WechatDelivery::Refused);
                    }
                    Err(e) => {
                        tries += 1;
                        if tries >= SEND_TRIES {
                            janus_base::config::log(format!("微信：回答没发出去：{e:#}"));
                            return stopped(WechatDelivery::Network);
                        }
                        tokio::time::sleep(RETRY).await;
                    }
                }
            }
        }
        WechatDelivery::Sent
    }
}

/// `text` in parts of at most `max` characters, each cut after a line where one is near the end.
fn parts(text: &str, max: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut start = 0;
    while start < chars.len() {
        let mut end = (start + max).min(chars.len());
        if end < chars.len()
            && let Some(nl) = chars[start + max / 2..end].iter().rposition(|c| *c == '\n')
        {
            end = start + max / 2 + nl + 1;
        }
        out.push(chars[start..end].iter().collect::<String>());
        start = end;
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_long_answer_goes_in_parts_cut_after_a_line() {
        assert_eq!(super::parts("短", 10), ["短"]);
        let text = format!("{}\n{}", "甲".repeat(7), "乙".repeat(7));
        let p = super::parts(&text, 10);
        assert_eq!(p, [format!("{}\n", "甲".repeat(7)), "乙".repeat(7)]);
        let p = super::parts(&"丙".repeat(25), 10);
        assert_eq!(p.iter().map(|s| s.chars().count()).collect::<Vec<_>>(), [10, 10, 5]);
    }
}
