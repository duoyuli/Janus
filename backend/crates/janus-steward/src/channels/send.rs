//! What goes to a channel without being asked for: the daily brief, when the person chose so
//! (`Settings::brief_push`), what a run asked or delivered (`projects`), a follow-up that is due,
//! trouble with Janus. All of it goes to one channel (`Steward::push_to`), so that each goes once.
//! Where a channel takes what is sent only for a while after the person's latest message
//! (`Traits::window`), what that message's replies go by is kept with the token (in the channel's secret
//! file): what is written within that time goes at once, what is written after waits, and when the
//! person next writes, the latest brief still waiting goes first. It goes in the queue the answers
//! go in.

use super::receive::{Ask, Conn, Part, Reply, ReplyTo, Say, parts};
use super::{ChannelKind, WAITS_FOR};
use crate::Steward;
use crate::store::channels::{ChannelLink, ChannelsDb, Delivery, Lapse, OutboxKind};
use crate::store::projects::StewardProjectsDb;
use crate::store::routines::RoutineDb;
use crate::store::{Message, StewardDb, Via};
use anyhow::{Context, Result};
use janus_base::tr;
use janus_base::util::now_ms;
use serde_json::Value;

/// A row of the outbox on its way (`ChannelsState::going`), until dropped.
struct Going<'a> {
    app: &'a Steward,
    id: String,
}

impl Drop for Going<'_> {
    fn drop(&mut self) {
        self.app.state.channels.going.lock().unwrap().remove(&self.id);
    }
}

impl Steward {
    /// What something sent on connection `link` now goes by: the person's latest message, while the
    /// channel still takes what is sent after it; none when it takes nothing now, or the file is
    /// another connection's. Where the bot may write at any time, it goes by nothing.
    fn reply_to(&self, link: &ChannelLink) -> Option<ReplyTo> {
        let now = now_ms();
        let Some(window) = link.channel.traits().window else {
            return Some(ReplyTo { context: String::new(), at: now });
        };
        let text = std::fs::read_to_string(self.secret_file(link.channel)).ok()?;
        let v: Value = serde_json::from_str(&text).ok()?;
        if v["link"] != link.id.as_str() {
            return None;
        }
        let context = v["context"].as_str().filter(|c| !c.is_empty())?;
        let to = ReplyTo { context: context.to_string(), at: v["contextAt"].as_i64()? };
        Some(to).filter(|to| now - to.at < window)
    }

    /// Keep what replies to the person's message `to` go by, as the latest on `conn`: unless a
    /// later one is kept, or `conn` is no longer the connection. Under the receiving lock a
    /// disconnect takes before it removes the file, so a file removed stays removed.
    pub(super) fn keep_reply_to(&self, conn: &Conn, to: &ReplyTo) {
        if to.context.is_empty() {
            return;
        }
        let kind = conn.kind();
        let receiving = self.state.channels.of(kind).receiving.lock().unwrap();
        if receiving.as_ref().is_none_or(|r| r.era != conn.era) {
            return;
        }
        let file = self.secret_file(kind);
        let Some(mut v) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            return;
        };
        if v["link"] != conn.creds.link.id.as_str() || v["contextAt"].as_i64().is_some_and(|kept| kept > to.at) {
            return;
        }
        v["context"] = to.context.as_str().into();
        v["contextAt"] = to.at.into();
        if let Err(e) = janus_agents::environment::write_secrets(&file, &v) {
            kind.log(format!("没记下最近一条消息的回复令牌：{e:#}"));
        }
    }

    /// Brief `id` was written: when the person wants briefs sent to them, it waits to go, and
    /// goes at once when the channel takes it now. With no channel connected, it is noted as
    /// not sent, in the channel used last.
    pub(crate) fn brief_written(&self, id: &str) -> Result<()> {
        if !self.steward_settings()?.brief_push {
            return Ok(());
        }
        let now = now_ms();
        let Some(kind) = self.push_to()? else {
            if let Some(kind) = self.k.db.last_channel()? {
                self.k.db.put_outbox(id, kind, OutboxKind::Brief, Delivery::Disconnected, now)?;
            }
            return Ok(());
        };
        {
            // Under the receiving lock a disconnect takes before it notes what waited as unsent.
            let receiving = self.state.channels.of(kind).receiving.lock().unwrap();
            let outcome = if receiving.is_some() { Delivery::Pending } else { Delivery::Disconnected };
            self.k.db.put_outbox(id, kind, OutboxKind::Brief, outcome, now)?;
        }
        self.queue_waiting(kind)
    }

    /// Send what waits to go to `kind` (the brief, the runs' notes), if it takes it now. At once, not
    /// after a few minutes in case they see it in the app: a request holds an agent up, and one
    /// settled meanwhile is left out as it is sent.
    // @project-doc docs/domains/20261206-steward_channels.md#channels_outbox
    pub(crate) fn queue_waiting(&self, kind: ChannelKind) -> Result<()> {
        let receiving = self.state.channels.of(kind).receiving.lock().unwrap();
        let Some(r) = receiving.as_ref() else { return Ok(()) };
        let Some(to) = self.k.db.channel_link(kind)?.and_then(|link| self.reply_to(&link)) else { return Ok(()) };
        for waiting in self.waiting(kind, &to) {
            if r.tx.send(waiting).is_err() {
                kind.log("等着发的消息没排上发送");
            }
        }
        Ok(())
    }

    /// What was not asked for and waits, in whatever channel, goes to `to` from now on; what is on its
    /// way this moment stays where it is, so nothing goes twice.
    pub(super) fn hand_over(&self, to: ChannelKind) -> Result<()> {
        let going = self.state.channels.going.lock().unwrap();
        self.k.db.outbox_to(to, &going.iter().cloned().collect::<Vec<_>>())
    }

    /// Row `id` of the outbox, to be sent to `kind` now, if it still waits to go there; it stays this
    /// channel's until what comes back with it is dropped.
    fn take_up(&self, id: &str, kind: ChannelKind) -> Result<Option<(OutboxKind, Message, Going<'_>)>> {
        let mut going = self.state.channels.going.lock().unwrap();
        let Some((what, m)) = self.k.db.outbox_to_go(id, kind)? else { return Ok(None) };
        if !going.insert(id.to_string()) {
            return Ok(None);
        }
        Ok(Some((what, m, Going { app: self, id: id.to_string() })))
    }

    /// After a restart: what waited to go goes, then the answers kept but not yet sent back, then
    /// the person's messages that waited for their answer are answered, all by their latest
    /// message while the channel takes what is sent after it. Their words are answered; pictures not
    /// yet fetched when Janus stopped are not (where to fetch them was only in memory). Past that
    /// time, neither goes (`interrupted`). An answer cut off while it was being sent goes again
    /// whole, so parts of it may come twice: better that than an answer the person never gets.
    pub(super) fn resume_channel(&self, kind: ChannelKind) -> Result<()> {
        self.queue_waiting(kind)?;
        let receiving = self.state.channels.of(kind).receiving.lock().unwrap();
        let to = self.k.db.channel_link(kind)?.and_then(|l| self.reply_to(&l));
        let (Some(r), Some(to)) = (receiving.as_ref(), to) else {
            return self.nothing_more_goes(kind, &[OutboxKind::Answer], Delivery::Interrupted);
        };
        // Where the bot may write any time, an answer still goes only for a while after what it answers.
        let after = |said: &Message| match kind.traits().window {
            Some(_) => to.clone(),
            None => ReplyTo { context: to.context.clone(), at: said.at },
        };
        let by =
            |id: &str| Ok::<_, anyhow::Error>(self.k.db.message(id)?.map_or_else(|| to.clone(), |said| after(&said)));
        let mut unanswered = self.k.db.unanswered()?;
        unanswered.retain(|(m, _)| m.via == Via::Channel(kind));
        // The files of an answer go after it, and those of one that went already now.
        let files = self.files_to_go(kind, &unanswered.iter().map(|(m, _)| m.id.clone()).collect())?;
        for id in self.k.db.channel_answers_to_go(kind)? {
            let to = by(&id)?;
            if r.tx.send(Reply::Say(Say::Waiting { id, to })).is_err() {
                kind.log("写好的回答没排上发送");
            }
        }
        for asked in files {
            let to = by(&asked)?;
            if r.tx.send(Reply::Files { asked, to }).is_err() {
                kind.log("等着发的文件没排上发送");
            }
        }
        for (said, again) in unanswered {
            // Only pictures, and none of them fetched: nothing to answer.
            let to = after(&said);
            if !self.ask_again(&said, again, to.at)? {
                continue;
            }
            if r.tx.send(Reply::Answer(Ask { said, pictures: vec![], files: vec![], to })).is_err() {
                kind.log("等着回答的消息没排上");
            }
        }
        Ok(())
    }

    /// What waits to go to `kind` now, by the person's message `to`: the latest brief (older ones no
    /// longer go), then the runs' notes (several waiting together go as one message,
    /// `Say::Digest`, but for those the channel can put buttons under), the follow-ups said due, what Janus told of itself or of an upgrade, and the
    /// routines' drafts, oldest first. None that waited longer than `WAITS_FOR`.
    pub(super) fn waiting(&self, kind: ChannelKind, to: &ReplyTo) -> Vec<Reply> {
        let now = now_ms();
        let mut out = vec![];
        for &what in OutboxKind::PUSHED {
            match self.k.db.outbox_waiting(kind, what, now - WAITS_FOR, now, what == OutboxKind::Brief) {
                Ok(mut ids) if what == OutboxKind::Team && ids.len() > 1 => {
                    if kind.traits().buttons {
                        let asking = ids.extract_if(.., |id| self.asks_with_choices(id));
                        out.extend(asking.map(|id| Reply::Say(Say::Waiting { id, to: to.clone() })));
                    }
                    if !ids.is_empty() {
                        out.push(Reply::Say(Say::Digest { ids, to: to.clone() }));
                    }
                }
                Ok(ids) => out.extend(ids.into_iter().map(|id| Reply::Say(Say::Waiting { id, to: to.clone() }))),
                Err(e) => kind.log(format!("没找到要补发的消息（{what}）：{e:#}")),
            }
        }
        out
    }

    /// Whether the runs' note `id` tells of a question or an approval.
    fn asks_with_choices(&self, id: &str) -> bool {
        use crate::store::projects::TeamMessageKind::{Approval, Question};
        let told = janus_base::config::logged(self.k.db.team_messages_of(&[id]), "team message not read");
        told.is_some_and(|ts| ts.iter().any(|t| matches!(t.kind, Question | Approval)))
    }

    /// Send what row `id` of the outbox has to go (a brief, a run's note, an answer kept before
    /// a restart) to the person by their message `to`, unless it no longer
    /// waits (sent already, deleted, the conversation cleared, or the person turned briefs off).
    /// When the channel took nothing any more meanwhile, a brief or a run's note keeps
    /// waiting for the person's next message. What the database could not say or keep is an
    /// error: nothing is sent on a guess.
    pub(super) async fn send_waiting(&self, conn: &Conn, id: &str, to: &ReplyTo) -> Result<()> {
        let kind = conn.kind();
        let Some((what, m, _going)) = self.take_up(id, kind)? else { return Ok(()) };
        let over = match what {
            OutboxKind::Team => !self.team_message_current(id)?,
            OutboxKind::Trouble => !self.trouble_current(id)?,
            OutboxKind::Answer | OutboxKind::Brief | OutboxKind::Due | OutboxKind::Upgrade | OutboxKind::Routine => {
                false
            }
        };
        if over {
            self.k.db.set_outbox(id, kind, Delivery::Settled, now_ms())?;
            self.steward_changed();
            return Ok(());
        }
        let outcome = self.send_row(conn, id, what, &m, to).await?;
        if self.keeps_waiting(kind, what, outcome)? {
            return Ok(());
        }
        self.k.db.set_outbox(id, kind, outcome, now_ms()).context("没记下发出去的结果")?;
        self.steward_changed();
        Ok(())
    }

    /// Message `m` as `conn` gets it for a row of `kind`: what the steward wrote in Markdown, where the
    /// channel shows it; words of Janus's or a tool's as they are.
    pub(super) fn parts_to_send(&self, conn: &Conn, kind: OutboxKind, m: &Message) -> Result<Vec<Part>> {
        let traits = conn.traits();
        Ok(match kind {
            OutboxKind::Answer => parts(&m.text, traits, traits.markdown),
            OutboxKind::Brief => parts(&self.brief_to_send(m), traits, traits.markdown),
            OutboxKind::Routine => parts(&self.routine_to_send(m)?, traits, traits.markdown),
            OutboxKind::Team => parts(&self.team_message_to_send(m)?, traits, false),
            OutboxKind::Due | OutboxKind::Trouble | OutboxKind::Upgrade => parts(&m.text, traits, false),
        })
    }

    /// Send the runs' notes of rows `ids`, which waited together, as one message: a line each
    /// for those still to go, and how to answer one. A request dealt with meanwhile is left out
    /// (`Settled`); with one left, it goes as it is. Those sent are `Merged`; when the channel took
    /// nothing any more meanwhile, they wait for the person's next message.
    pub(super) async fn send_digest(&self, conn: &Conn, ids: &[String], to: &ReplyTo) -> Result<()> {
        let kind = conn.kind();
        let mut going = vec![];
        for id in ids {
            let Some((_, m, held)) = self.take_up(id, kind)? else { continue };
            if self.team_message_current(id)? {
                going.push((m, held));
            } else {
                self.k.db.set_outbox(id, kind, Delivery::Settled, now_ms())?;
                self.steward_changed();
            }
        }
        if let [(one, _)] = going.as_slice() {
            let id = one.id.clone();
            drop(going);
            return self.send_waiting(conn, &id, to).await;
        }
        let (notes, _held): (Vec<Message>, Vec<Going>) = going.into_iter().unzip();
        if notes.is_empty() {
            return Ok(());
        }
        let outcome = self.send_plain(conn, &self.digest(&notes)?, to).await;
        if self.keeps_waiting(kind, OutboxKind::Team, outcome)? {
            return Ok(());
        }
        let each = if outcome == Delivery::Sent { Delivery::Merged } else { outcome };
        for m in &notes {
            self.k.db.set_outbox(&m.id, kind, each, now_ms()).context("没记下发出去的结果")?;
        }
        self.steward_changed();
        Ok(())
    }

    /// The runs' notes `notes` as one message: how many, each by its first line (project,
    /// what it is with its number, the run), then how to answer one.
    fn digest(&self, notes: &[Message]) -> Result<String> {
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

    /// Whether what was not asked for and did not go for `outcome` waits for the next chance:
    /// the channel took nothing any more (the person's next message opens it again), or the token is
    /// paused (it may come back). Stopped for good, or refused, it does not; nor
    /// does an answer: it goes back now or not at all.
    fn keeps_waiting(&self, kind: ChannelKind, what: OutboxKind, outcome: Delivery) -> Result<bool> {
        Ok(match (what, outcome) {
            (OutboxKind::Answer, _) => false,
            (_, Delivery::Expired) => true,
            (_, Delivery::Lapsed) => {
                self.k.db.channel_link(kind)?.is_some_and(|l| l.lapse.is_some_and(|x| x.how == Lapse::Paused))
            }
            _ => false,
        })
    }

    /// A routine's draft as a channel gets it: its name and when it was written, then its words.
    fn routine_to_send(&self, m: &Message) -> Result<String> {
        let l = self.k.language();
        let c = self.k.clock();
        let when = format!("{} {}", c.weekday(m.at, l), c.time(m.at));
        Ok(match self.k.db.drafted_by(&[&m.id])?.get(&m.id) {
            Some(d) => format!("{} · {when}\n\n{}", d.name, m.text),
            None => m.text.clone(),
        })
    }

    /// The brief as a channel gets it: a line naming it and when it was written, then its words.
    fn brief_to_send(&self, b: &Message) -> String {
        let (c, l) = (self.k.clock(), self.k.language());
        let title = crate::briefs::title(b.at, &c, l);
        let time = c.time(b.at);
        tr!(l, "{title} · {time}\n\n{}", "{title} · {time}\n\n{}", b.text)
    }
}
