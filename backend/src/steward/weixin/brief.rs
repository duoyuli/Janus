//! The daily brief in WeChat, when the person chose it (`Settings::brief_weixin`): WeChat takes
//! what a ClawBot sends only within 24 hours of the person's latest message, each part with the
//! context of a message of theirs. So the latest message's context is kept with the token (in
//! `weixin.json`); a brief written within those 24 hours goes at once, one written after waits,
//! and when the person next writes, the latest brief still waiting (written in the last 24
//! hours) goes first. Briefs go in the queue the answers go in, so each goes once. What a team's
//! run asked or delivered (`steward::teams`) goes the same way, when the person asked from
//! WeChat.
// @project-doc docs/domains/20261202-steward.md#weixin

use super::REPLY_WINDOW;
use super::receive::{Conn, Reply};
use crate::db::{Message, WeixinDelivery};
use crate::lang::tr;
use crate::orchestrator::App;
use crate::util::now_ms;
use anyhow::{Context, Result};
use serde_json::Value;

impl App {
    /// The context of the person's latest WeChat message on connection `link`, and when it was
    /// sent; none when not kept (or the file is another connection's).
    fn weixin_context(&self, link: &str) -> Option<(String, i64)> {
        let text = std::fs::read_to_string(self.cfg.layout.steward_weixin()).ok()?;
        let v: Value = serde_json::from_str(&text).ok()?;
        if v["link"] != link {
            return None;
        }
        let context = v["context"].as_str().filter(|c| !c.is_empty())?;
        Some((context.to_string(), v["contextAt"].as_i64()?))
    }

    /// Keep `context`, of the person's message sent at `at`, as the latest on `conn`: unless a
    /// later one is kept, or `conn` is no longer the connection. Under the receiving lock a
    /// disconnect takes before it removes the file, so a file removed stays removed.
    pub(super) fn keep_weixin_context(&self, conn: &Conn, context: &str, at: i64) {
        if context.is_empty() {
            return;
        }
        let receiving = self.steward.weixin.receiving.lock().unwrap();
        if receiving.as_ref().is_none_or(|r| r.era != conn.era) {
            return;
        }
        let file = self.cfg.layout.steward_weixin();
        let Some(mut v) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            return;
        };
        if v["link"] != conn.link.id.as_str() || v["contextAt"].as_i64().is_some_and(|kept| kept > at) {
            return;
        }
        v["context"] = context.into();
        v["contextAt"] = at.into();
        if let Err(e) = crate::agents::write_secrets(&file, &v) {
            crate::config::log(format!("微信：没记下最近一条消息的回复令牌：{e:#}"));
        }
    }

    /// Brief `id` was written: when the person wants briefs in WeChat, it waits to go there, and
    /// goes at once when their latest message is within 24 hours. Not connected, it is noted as
    /// not sent.
    pub(crate) fn weixin_brief_written(&self, id: &str) -> Result<()> {
        if !self.steward_settings()?.brief_weixin {
            return Ok(());
        }
        let now = now_ms();
        {
            // Under the receiving lock a disconnect takes before it notes what waited as unsent.
            let receiving = self.steward.weixin.receiving.lock().unwrap();
            let outcome = if receiving.is_some() { WeixinDelivery::Pending } else { WeixinDelivery::Disconnected };
            self.db.set_weixin_brief(id, outcome, now)?;
        }
        self.queue_weixin_waiting()
    }

    /// Send what waits to go (the brief, the teams' notes), if the person's latest WeChat message
    /// is within 24 hours.
    pub(crate) fn queue_weixin_waiting(&self) -> Result<()> {
        let receiving = self.steward.weixin.receiving.lock().unwrap();
        let Some(r) = receiving.as_ref() else { return Ok(()) };
        let Some(link) = self.db.weixin_link()? else { return Ok(()) };
        let Some((context, at)) = self.weixin_context(&link.id).filter(|(_, at)| now_ms() - at < REPLY_WINDOW) else {
            return Ok(());
        };
        for waiting in self.weixin_waiting(&context, at) {
            if r.tx.send(waiting).is_err() {
                crate::config::log("微信：等着发的消息没排上发送");
            }
        }
        Ok(())
    }

    /// After a restart: what waited to go goes, then the person's messages that waited for their
    /// answer are answered, all in the context of their latest message while it is within 24
    /// hours. Their words are answered; pictures not yet fetched when Janus stopped are not
    /// (where to fetch them was only in memory). Past the 24 hours, the messages are not
    /// answered (`interrupted`).
    pub(crate) fn resume_weixin(&self) -> Result<()> {
        self.queue_weixin_waiting()?;
        let receiving = self.steward.weixin.receiving.lock().unwrap();
        let link = self.db.weixin_link()?;
        let context = link.and_then(|l| self.weixin_context(&l.id)).filter(|(_, at)| now_ms() - at < REPLY_WINDOW);
        let (Some(r), Some((context, at))) = (receiving.as_ref(), context) else {
            return self.db.weixin_unanswered(WeixinDelivery::Interrupted, now_ms());
        };
        for said in self.db.weixin_pending()? {
            // Only pictures, and none of them fetched: nothing to answer.
            if said.text.trim().is_empty() && said.images.is_empty() {
                self.db.set_weixin_outcome(&said.id, WeixinDelivery::Interrupted, now_ms())?;
                continue;
            }
            if r.tx.send(Reply::Answer { said, pictures: vec![], context: context.clone(), at }).is_err() {
                crate::config::log("微信：等着回答的消息没排上");
            }
        }
        Ok(())
    }

    /// What to send first, now that the person wrote (in `context`, at `at`): the latest brief
    /// waiting, written in the last 24 hours (older ones waiting no longer go), then the teams'
    /// notes waiting from those 24 hours, oldest first.
    pub(super) fn weixin_waiting(&self, context: &str, at: i64) -> Vec<Reply> {
        let now = now_ms();
        let mut out = vec![];
        match self.db.unsent_weixin_brief(now - REPLY_WINDOW, now) {
            Ok(id) => out.extend(id.map(|id| Reply::Brief { id, context: context.to_string(), at })),
            Err(e) => crate::config::log(format!("微信：没找到要补发的简报：{e:#}")),
        }
        match self.db.unsent_team_notes(now - REPLY_WINDOW, now) {
            Ok(ids) => out.extend(ids.into_iter().map(|id| Reply::Team { id, context: context.to_string(), at })),
            Err(e) => crate::config::log(format!("微信：没找到要补发的团队消息：{e:#}")),
        }
        out
    }

    /// Send brief `id` to the person in `context` of their message sent at `at`, unless it no
    /// longer waits (sent already, deleted, or the person turned briefs in WeChat off). When
    /// WeChat's 24 hours ran out meanwhile, it keeps waiting for the person's next message. What
    /// the database could not say or keep is an error: the brief is not sent on a guess.
    pub(super) async fn send_weixin_brief(&self, conn: &Conn, id: &str, context: &str, at: i64) -> Result<()> {
        if self.db.weixin_brief(id)? != Some(WeixinDelivery::Pending) {
            return Ok(());
        }
        let Some(b) = self.db.message(id)? else { return Ok(()) };
        let text = self.brief_for_weixin(&b);
        let outcome = self.send_weixin(conn, &text, context, at).await;
        if self.keeps_waiting(outcome)? {
            return Ok(());
        }
        self.db.set_weixin_brief(id, outcome, now_ms()).context("没记下简报发出的结果")?;
        self.steward_changed();
        Ok(())
    }

    /// Send note `id` of a team's run to the person in `context` of their message sent at `at`,
    /// unless it no longer waits (sent already, or the conversation was cleared). When WeChat's 24
    /// hours ran out meanwhile, it keeps waiting for the person's next message. What the database
    /// could not say or keep is an error, as for a brief.
    pub(super) async fn send_weixin_team(&self, conn: &Conn, id: &str, context: &str, at: i64) -> Result<()> {
        if self.db.team_note(id)?.and_then(|n| n.weixin) != Some(WeixinDelivery::Pending) {
            return Ok(());
        }
        let Some(m) = self.db.message(id)? else { return Ok(()) };
        let outcome = self.send_weixin(conn, &m.text, context, at).await;
        if self.keeps_waiting(outcome)? {
            return Ok(());
        }
        self.db.set_team_note_weixin(id, outcome, now_ms()).context("没记下团队消息发出的结果")?;
        self.steward_changed();
        Ok(())
    }

    /// Whether a brief or a team's note that did not go for `outcome` waits for the next chance:
    /// WeChat's 24 hours ran out (the person's next message opens them again), or the token is
    /// paused for its hour (it may come back). Stopped for good, or refused, it does not.
    fn keeps_waiting(&self, outcome: WeixinDelivery) -> Result<bool> {
        Ok(match outcome {
            WeixinDelivery::Expired => true,
            WeixinDelivery::Lapsed => self.db.weixin_link()?.is_some_and(|l| l.lapse == Some(crate::db::Lapse::Paused)),
            _ => false,
        })
    }

    /// The brief as WeChat gets it: a line naming it and when it was written, then its words.
    fn brief_for_weixin(&self, b: &Message) -> String {
        let (c, l) = (self.clock(), self.language());
        let title = super::super::review::title(b.at, &c, l);
        let time = c.time(b.at);
        tr!(l, "{title} · {time}\n\n{}", "{title} · {time}\n\n{}", b.text)
    }
}
