//! The daily brief in WeChat, when the person chose it (`Settings::brief_wechat`): WeChat takes
//! what a ClawBot sends only within 24 hours of the person's latest message, each part with the
//! context of a message of theirs. So the latest message's context is kept with the token (in
//! `wechat.json`); a brief written within those 24 hours goes at once, one written after waits,
//! and when the person next writes, the latest brief still waiting (written in the last 24
//! hours) goes first. Briefs go in the queue the answers go in, so each goes once. What a
//! run asked or delivered (`projects`) goes the same way, when the person asked from
//! WeChat.

use super::REPLY_WINDOW;
use super::receive::{Conn, Reply};
use crate::Steward;
use crate::store::Message;
use crate::store::projects::StewardProjectsDb;
use crate::store::routines::RoutineDb;
use crate::store::wechat::WechatDb;
use crate::store::wechat::{Lapse, OutboxKind, WechatDelivery};
use anyhow::{Context, Result};
use janus_base::tr;
use janus_base::util::now_ms;
use serde_json::Value;

impl Steward {
    /// The context of the person's latest WeChat message on connection `link`, and when it was
    /// sent; none when not kept (or the file is another connection's).
    fn wechat_context(&self, link: &str) -> Option<(String, i64)> {
        let text = std::fs::read_to_string(self.k.cfg.layout.steward_wechat()).ok()?;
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
    pub(super) fn keep_wechat_context(&self, conn: &Conn, context: &str, at: i64) {
        if context.is_empty() {
            return;
        }
        let receiving = self.state.wechat.receiving.lock().unwrap();
        if receiving.as_ref().is_none_or(|r| r.era != conn.era) {
            return;
        }
        let file = self.k.cfg.layout.steward_wechat();
        let Some(mut v) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            return;
        };
        if v["link"] != conn.link.id.as_str() || v["contextAt"].as_i64().is_some_and(|kept| kept > at) {
            return;
        }
        v["context"] = context.into();
        v["contextAt"] = at.into();
        if let Err(e) = janus_agents::environment::write_secrets(&file, &v) {
            janus_base::config::log(format!("微信：没记下最近一条消息的回复令牌：{e:#}"));
        }
    }

    /// Brief `id` was written: when the person wants briefs in WeChat, it waits to go there, and
    /// goes at once when their latest message is within 24 hours. Not connected, it is noted as
    /// not sent.
    pub(crate) fn wechat_brief_written(&self, id: &str) -> Result<()> {
        if !self.steward_settings()?.brief_wechat {
            return Ok(());
        }
        let now = now_ms();
        {
            // Under the receiving lock a disconnect takes before it notes what waited as unsent.
            let receiving = self.state.wechat.receiving.lock().unwrap();
            let outcome = if receiving.is_some() { WechatDelivery::Pending } else { WechatDelivery::Disconnected };
            self.k.db.put_outbox(id, OutboxKind::Brief, outcome, now)?;
        }
        self.queue_wechat_waiting()
    }

    /// What becomes in WeChat of a line Janus writes about itself now: it waits to go while WeChat is
    /// connected. A connection that lapsed for good takes nothing; connected anew, this is old news.
    pub(crate) fn wechat_takes(&self) -> Result<Option<WechatDelivery>> {
        let link = self.k.db.wechat_link()?;
        Ok(link.is_some_and(|x| x.lapse.is_none_or(|x| x.how == Lapse::Paused)).then_some(WechatDelivery::Pending))
    }

    /// Send what waits to go (the brief, the runs' notes), if the person's latest WeChat message
    /// is within 24 hours. At once, not after a few minutes in case they see it in the app: a
    /// request holds an agent up, and one settled meanwhile is left out as it is sent.
    // @project-doc docs/domains/20261206-steward_wechat.md#wechat_outbox
    pub(crate) fn queue_wechat_waiting(&self) -> Result<()> {
        let receiving = self.state.wechat.receiving.lock().unwrap();
        let Some(r) = receiving.as_ref() else { return Ok(()) };
        let Some(link) = self.k.db.wechat_link()? else { return Ok(()) };
        let Some((context, at)) = self.wechat_context(&link.id).filter(|(_, at)| now_ms() - at < REPLY_WINDOW) else {
            return Ok(());
        };
        for waiting in self.wechat_waiting(&context, at) {
            if r.tx.send(waiting).is_err() {
                janus_base::config::log("微信：等着发的消息没排上发送");
            }
        }
        Ok(())
    }

    /// After a restart: what waited to go goes, then the answers kept but not yet sent back, then
    /// the person's messages that waited for their answer are answered, all in the context of
    /// their latest message while it is within 24 hours. Their words are answered; pictures not
    /// yet fetched when Janus stopped are not (where to fetch them was only in memory). Past the
    /// 24 hours, neither goes (`interrupted`). An answer cut off while it was being sent goes again
    /// whole, so parts of it may come twice: better that than an answer the person never gets.
    pub(crate) fn resume_wechat(&self) -> Result<()> {
        self.queue_wechat_waiting()?;
        let receiving = self.state.wechat.receiving.lock().unwrap();
        let link = self.k.db.wechat_link()?;
        let context = link.and_then(|l| self.wechat_context(&l.id)).filter(|(_, at)| now_ms() - at < REPLY_WINDOW);
        let (Some(r), Some((context, at))) = (receiving.as_ref(), context) else {
            return self.k.db.outbox_not_sent(&[OutboxKind::Answer], WechatDelivery::Interrupted, now_ms());
        };
        for id in self.k.db.wechat_answers_to_go()? {
            if r.tx.send(Reply::Waiting { id, context: context.clone(), at }).is_err() {
                janus_base::config::log("微信：写好的回答没排上发送");
            }
        }
        for said in self.k.db.wechat_pending()? {
            // Only pictures, and none of them fetched: nothing to answer.
            if said.text.trim().is_empty() && said.images.is_empty() {
                self.k.db.set_outbox(&said.id, WechatDelivery::Interrupted, now_ms())?;
                continue;
            }
            if r.tx.send(Reply::Answer { said, pictures: vec![], context: context.clone(), at }).is_err() {
                janus_base::config::log("微信：等着回答的消息没排上");
            }
        }
        Ok(())
    }

    /// What to send first, now that the person wrote (in `context`, at `at`): the latest brief
    /// waiting, written in the last 24 hours (older ones waiting no longer go), then the runs'
    /// notes (several waiting together go as one message, `Reply::Digest`), the follow-ups said
    /// due, what Janus told of itself or of an upgrade, and the routines' drafts, waiting from those 24
    /// hours, oldest first.
    pub(super) fn wechat_waiting(&self, context: &str, at: i64) -> Vec<Reply> {
        let now = now_ms();
        let mut out = vec![];
        let kinds = [
            (OutboxKind::Brief, true),
            (OutboxKind::Team, false),
            (OutboxKind::Due, false),
            (OutboxKind::Trouble, false),
            (OutboxKind::Upgrade, false),
            (OutboxKind::Routine, false),
        ];
        for (kind, latest_only) in kinds {
            match self.k.db.outbox_waiting(kind, now - REPLY_WINDOW, now, latest_only) {
                Ok(ids) if kind == OutboxKind::Team && ids.len() > 1 => {
                    out.push(Reply::Digest { ids, context: context.to_string(), at })
                }
                Ok(ids) => {
                    out.extend(ids.into_iter().map(|id| Reply::Waiting { id, context: context.to_string(), at }))
                }
                Err(e) => janus_base::config::log(format!("微信：没找到要补发的消息（{kind}）：{e:#}")),
            }
        }
        out
    }

    /// Send what row `id` of the outbox has to go (a brief, a run's note, an answer kept before
    /// a restart) to the person in `context` of their message sent at `at`, unless it no longer
    /// waits (sent already, deleted, the conversation cleared, or the person turned briefs in
    /// WeChat off). When WeChat's 24 hours ran out meanwhile, a brief or a run's note keeps
    /// waiting for the person's next message. What the database could not say or keep is an
    /// error: nothing is sent on a guess.
    pub(super) async fn send_wechat_waiting(&self, conn: &Conn, id: &str, context: &str, at: i64) -> Result<()> {
        let Some((kind, m)) = self.k.db.outbox_to_go(id)? else { return Ok(()) };
        let over = match kind {
            OutboxKind::Team => !self.team_message_current(id)?,
            OutboxKind::Trouble => !self.trouble_current(id)?,
            OutboxKind::Answer | OutboxKind::Brief | OutboxKind::Due | OutboxKind::Upgrade | OutboxKind::Routine => {
                false
            }
        };
        if over {
            self.k.db.set_outbox(id, WechatDelivery::Settled, now_ms())?;
            self.steward_changed();
            return Ok(());
        }
        let text = match m.kind {
            crate::store::MessageKind::Brief => self.brief_for_wechat(&m),
            crate::store::MessageKind::Routine => self.routine_for_wechat(&m)?,
            crate::store::MessageKind::Team => self.team_message_for_wechat(&m)?,
            _ => m.text,
        };
        let outcome = self.send_wechat(conn, &text, context, at).await;
        if self.keeps_waiting(kind, outcome)? {
            return Ok(());
        }
        self.k.db.set_outbox(id, outcome, now_ms()).context("没记下发到微信的结果")?;
        self.steward_changed();
        Ok(())
    }

    /// Send the runs' notes of rows `ids`, which waited together, as one message: a line each
    /// for those still to go, and how to answer one. A request dealt with meanwhile is left out
    /// (`Settled`); with one left, it goes as it is. Those sent are `Merged`; when WeChat's 24
    /// hours ran out meanwhile, they wait for the person's next message.
    pub(super) async fn send_wechat_digest(&self, conn: &Conn, ids: &[String], context: &str, at: i64) -> Result<()> {
        let mut going = vec![];
        for id in ids {
            let Some((_, m)) = self.k.db.outbox_to_go(id)? else { continue };
            if self.team_message_current(id)? {
                going.push(m);
            } else {
                self.k.db.set_outbox(id, WechatDelivery::Settled, now_ms())?;
                self.steward_changed();
            }
        }
        match going.as_slice() {
            [] => return Ok(()),
            [one] => return self.send_wechat_waiting(conn, &one.id, context, at).await,
            _ => {}
        }
        let text = self.wechat_digest(&going)?;
        let outcome = self.send_wechat(conn, &text, context, at).await;
        if self.keeps_waiting(OutboxKind::Team, outcome)? {
            return Ok(());
        }
        let each = if outcome == WechatDelivery::Sent { WechatDelivery::Merged } else { outcome };
        for m in &going {
            self.k.db.set_outbox(&m.id, each, now_ms()).context("没记下发到微信的结果")?;
        }
        self.steward_changed();
        Ok(())
    }

    /// The runs' notes `notes` as one WeChat message: how many, each by its first line (project,
    /// what it is with its number, the run), then how to answer one.
    fn wechat_digest(&self, notes: &[Message]) -> Result<String> {
        use crate::store::projects::TeamMessageKind::*;
        let l = self.k.language();
        let ids: Vec<&str> = notes.iter().map(|m| m.id.as_str()).collect();
        let asked =
            self.k.db.team_messages_of(&ids)?.into_iter().filter(|t| matches!(t.kind, Question | Approval | Input));
        let first = asked.map(|t| t.n).min();
        // A line for each thing, a message caught up with several telling of each of them.
        let lines: Vec<String> = self.team_message_heads(notes, l)?.into_iter().map(|h| format!("- {h}")).collect();
        let how = match first {
            Some(n) => tr!(
                l,
                "要处理哪件，回复时带上编号，如「#{n} 选 A」；要看哪件的详情，就说它的编号。",
                "To answer one, reply with its number, as in \"#{n} A\"; to see one in full, say its number."
            ),
            None => tr!(l, "要看哪件的详情，就说它是哪件。", "To see one in full, say which."),
        };
        Ok(tr!(
            l,
            "期间有 {} 件事：\n{}\n{how}",
            "{} things came up meanwhile:\n{}\n{how}",
            lines.len(),
            lines.join("\n")
        ))
    }

    /// Whether a brief or a run's note that did not go for `outcome` waits for the next chance:
    /// WeChat's 24 hours ran out (the person's next message opens them again), or the token is
    /// paused for its hour (it may come back). Stopped for good, or refused, it does not; nor
    /// does an answer: it goes back now or not at all.
    fn keeps_waiting(&self, kind: OutboxKind, outcome: WechatDelivery) -> Result<bool> {
        Ok(match (kind, outcome) {
            (OutboxKind::Answer, _) => false,
            (_, WechatDelivery::Expired) => true,
            (_, WechatDelivery::Lapsed) => {
                self.k.db.wechat_link()?.is_some_and(|l| l.lapse.is_some_and(|x| x.how == Lapse::Paused))
            }
            _ => false,
        })
    }

    /// A routine's draft as WeChat gets it: its name and when it was written, then its words.
    fn routine_for_wechat(&self, m: &Message) -> Result<String> {
        let l = self.k.language();
        let c = self.k.clock();
        let when = format!("{} {}", c.weekday(m.at, l), c.time(m.at));
        Ok(match self.k.db.drafted_by(&[&m.id])?.get(&m.id) {
            Some(d) => format!("{} · {when}\n\n{}", d.name, m.text),
            None => m.text.clone(),
        })
    }

    /// The brief as WeChat gets it: a line naming it and when it was written, then its words.
    fn brief_for_wechat(&self, b: &Message) -> String {
        let (c, l) = (self.k.clock(), self.k.language());
        let title = crate::briefs::title(b.at, &c, l);
        let time = c.time(b.at);
        tr!(l, "{title} · {time}\n\n{}", "{title} · {time}\n\n{}", b.text)
    }
}
