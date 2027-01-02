//! Buttons under a message in a channel that has them (`Traits::buttons`): what the person can answer
//! with a click. A question with choices and an approval get their choices, an answer that wrote a draft
//! gets sending it or not. What a message with buttons asks about is put in place of them once it is
//! settled, wherever that was (here, on the Mac, by words), so nothing in the channel looks
//! open that is not.
//!
//! A press does something only when the person the bot is bound to pressed it (`keep_received`), on the
//! very message whose buttons still do something (`Offered::sent_as`), for this connection and what that
//! message asks about. It is then done the way the app does it, with its checks.

use super::receive::{Conn, Part, RETRY, ReplyTo, Unsent, cut};
use crate::Steward;
use crate::store::channels::{ChannelsDb, Offered, OutboxKind};
use crate::store::projects::{StewardProjectsDb, TeamMessage, TeamMessageKind};
use crate::store::{StewardDb, Via};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use janus_base::text::one_line;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_kernel::Change;
use janus_kernel::records::RecordsDb;
use janus_model::pending::{PendingFact, QuickAction};
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::ops::Why;
use janus_ports::AskNumber;
use janus_session::action::{ActionReply, ActionRequest, RecordAction, Refused};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;

/// The longest words on a button: a phone shows little more on one line.
const LABEL_MAX: usize = 60;
/// The longest words that tell them what came of it, by the button.
const ACK_MAX: usize = 180;
/// How long what comes together (a request settled, and what that changes) is waited for.
const SETTLE: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 300 });
/// How long until messages that could not be changed are tried again.
const AGAIN: Duration = if cfg!(test) { Duration::from_millis(100) } else { Duration::from_secs(60) };

/// A button under a message.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Button {
    pub label: String,
    /// What the channel gives back when it is pressed (`Press::data`), as it is: 64 bytes at most.
    pub press: String,
    pub look: Look,
}

/// How a button stands out, where the channel can show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    Plain,
    /// The answer suggested.
    Main,
    /// It refuses.
    Deny,
}

/// A button pressed.
#[derive(Clone, Debug)]
pub(crate) struct Press {
    /// What names it among the bot's presses, as `Incoming::key`.
    pub key: Option<String>,
    /// Who pressed it, in their chat with the bot alone; none for anyone elsewhere.
    pub from: Option<String>,
    /// The message it is under, as `Channel::send` named it.
    pub message: String,
    /// `Button::press`.
    pub data: String,
    /// What telling them by the button takes (`Channel::pressed`); empty where nothing does.
    pub ack: String,
}

/// What a button does.
#[derive(Clone, Debug, PartialEq)]
enum Does {
    /// Answers the request #`n` with its choice `i`.
    Answer { n: i64, i: usize },
    /// Sends draft `id`, or says not to.
    Draft { id: String, go: bool },
}

impl Does {
    /// As `Button::press` has it, for connection `link`.
    fn press(&self, link: &str) -> String {
        match self {
            Does::Answer { n, i } => format!("{link}:a:{n}:{i}"),
            Does::Draft { id, go } => format!("{link}:d:{id}:{}", if *go { 1 } else { 0 }),
        }
    }

    /// What `data`, pressed on connection `link`, does; none for another connection's or what is no button's.
    fn of(data: &str, link: &str) -> Option<Does> {
        let parts: Vec<&str> = data.split(':').collect();
        match parts[..] {
            [l, "a", n, i] if l == link => Some(Does::Answer { n: n.parse().ok()?, i: i.parse().ok()? }),
            [l, "d", id, go @ ("0" | "1")] if l == link => Some(Does::Draft { id: id.into(), go: go == "1" }),
            _ => None,
        }
    }
}

/// What a message asks about as it stands: the buttons for what still waits, and what became of the rest.
#[derive(Default)]
pub(super) struct Face {
    pub buttons: Vec<Button>,
    settled: Vec<String>,
}

impl Face {
    /// `part`, the last of a message, with the buttons and what became of the rest under its words, which are
    /// cut short where the channel takes no more.
    pub(super) fn on(&self, part: Part, conn: &Conn) -> Part {
        let traits = conn.traits();
        let mut text = part.text;
        if !self.settled.is_empty() {
            let settled = self.settled.join("\n");
            let size = |s: &str| s.chars().map(traits.measure).sum::<usize>();
            let room = traits.text_max.saturating_sub(size(&settled) + 2);
            text = cut(&text, room, traits.measure, part.markdown).0;
            text = format!("{}\n\n{settled}", text.trim_end());
        }
        Part { text, markdown: part.markdown, buttons: self.buttons.clone() }
    }
}

fn label(text: &str) -> String {
    one_line(text, LABEL_MAX)
}

/// The choices of `o` that can be picked, each with its place among all of them: an approval's or a
/// question's.
fn choices(o: &PendingFact) -> impl Iterator<Item = (usize, &QuickAction)> {
    o.actions.iter().enumerate().filter(|(_, a)| !a.disabled)
}

impl Steward {
    /// What the message row `message` of the outbox, of `kind`, sends to connection `conn` asks about.
    pub(super) fn face(&self, conn: &Conn, message: &str, kind: OutboxKind) -> Result<Face> {
        let link = &conn.creds.link.id;
        match kind {
            OutboxKind::Team => self.face_of_asks(link, message),
            OutboxKind::Answer => self.face_of_drafts(link, message),
            _ => Ok(Face::default()),
        }
    }

    fn face_of_asks(&self, link: &str, message: &str) -> Result<Face> {
        let l = self.k.language();
        let told = self.k.db.team_messages_of(&[message])?;
        let several = told.len() > 1;
        let (mut face, mut over) = (Face::default(), vec![]);
        for t in told.iter().filter(|t| matches!(t.kind, TeamMessageKind::Question | TeamMessageKind::Approval)) {
            let Some(o) = self.asked_now(t)? else {
                let key = t.key.clone().unwrap_or_default();
                over.push(AskNumber { record: t.run.clone(), key, n: t.n });
                continue;
            };
            // In a project removed since, it is dealt with on the Mac.
            if !self.may_answer(t) {
                continue;
            }
            face.buttons.extend(choices(&o).map(|(i, a)| {
                let said = format!("{}. {}", crate::projects::messages::letter(i), a.label);
                Button {
                    label: label(&if several { format!("#{} {said}", t.n) } else { said }),
                    press: Does::Answer { n: t.n, i }.press(link),
                    look: match a {
                        a if a.deny => Look::Deny,
                        a if a.prominent => Look::Main,
                        _ => Look::Plain,
                    },
                }
            }));
        }
        let mut shown = self.ports.shown.asked(&over, l)?.asked;
        face.settled = over
            .iter()
            .map(|a| {
                let became = shown.remove(&a.n).map(|s| if s.answer.is_empty() { s.state.text } else { s.answer });
                format!("#{} {}", a.n, became.unwrap_or_else(|| l.pick("已经不在了", "is gone").into()))
            })
            .collect();
        Ok(face)
    }

    fn face_of_drafts(&self, link: &str, message: &str) -> Result<Face> {
        let (l, now) = (self.k.language(), now_ms());
        let mut face = Face::default();
        for d in self.drafts_for(&self.k.db.answered_with(message)?)? {
            if !self.draft_open(&d, now) {
                face.settled.push(self.draft_gone(&d, l)?);
                continue;
            }
            let code = d.code.unwrap_or_default();
            let of = |go| Does::Draft { id: d.id.clone(), go }.press(link);
            face.buttons.push(Button {
                label: tr!(l, "派出草稿 {code}", "Dispatch draft {code}"),
                press: of(true),
                look: Look::Main,
            });
            face.buttons.push(Button {
                label: tr!(l, "不派草稿 {code}", "Drop draft {code}"),
                press: of(false),
                look: Look::Deny,
            });
        }
        Ok(face)
    }

    /// The request team message `t` tells of, while it waits for the person.
    fn asked_now(&self, t: &TeamMessage) -> Result<Option<PendingFact>> {
        let Some(row) = self.k.db.record(&t.run)? else { return Ok(None) };
        let pending = self.ports.records.asks(&row, self.k.language())?.pending;
        Ok(pending.into_iter().find(|o| Some(&o.decision) == t.key.as_ref()))
    }

    /// Keep the buttons sent on connection `conn` as what they ask about stands: looked over when it
    /// starts, and whenever something is settled or the steward's page changes.
    // @project-doc docs/domains/20261206-steward_channels.md#buttons
    pub(super) async fn tend_buttons(self: Arc<Self>, conn: Arc<Conn>) {
        let (mut events, mut changes) = (self.k.events.subscribe(), self.k.changes.subscribe());
        loop {
            let all = self.tend(&conn).await;
            tokio::select! {
                () = touched(&mut events, &mut changes) => tokio::time::sleep(SETTLE).await,
                () = tokio::time::sleep(AGAIN), if !all => {}
            }
            // All that came by now is looked over at once.
            (events, changes) = (events.resubscribe(), changes.resubscribe());
        }
    }

    /// Put the messages right whose buttons ask about something settled since; whether all are.
    pub(super) async fn tend(&self, conn: &Conn) -> bool {
        let kind = conn.kind();
        let mut shown = self.state.channels.of(kind).shown.lock().await;
        let offered = match self.k.db.offered(kind) {
            Ok(offered) => offered,
            Err(e) => {
                kind.log(format!("没查到带按钮的消息：{e:#}"));
                return false;
            }
        };
        shown.retain(|m, _| offered.iter().any(|o| o.message == *m));
        let mut all = true;
        for o in &offered {
            if !self.channel_live(kind, conn.era) {
                return true;
            }
            match self.put_right(conn, o, &mut shown).await {
                Ok(done) => all &= done,
                Err(e) => {
                    kind.log(format!("没更新带按钮的消息：{e:#}"));
                    all = false;
                }
            }
        }
        all
    }

    async fn put_right(&self, conn: &Conn, o: &Offered, shown: &mut HashMap<String, usize>) -> Result<bool> {
        let kind = conn.kind();
        let face = self.face(conn, &o.message, o.kind)?;
        if !face.buttons.is_empty() && face.settled.len() == shown.get(&o.message).copied().unwrap_or(0) {
            return Ok(true);
        }
        // Gone with the conversation: nothing says what it was.
        let Some(m) = self.k.db.message(o.reply.as_ref().unwrap_or(&o.message))? else {
            self.k.db.set_sent_as(&o.message, kind, None)?;
            return Ok(true);
        };
        let Some(last) = self.parts_to_send(conn, o.kind, &m)?.pop() else { return Ok(true) };
        let part = face.on(last, conn);
        let mut tries = 0;
        loop {
            match conn.channel.edit(&conn.creds, &o.sent_as, &part).await {
                Ok(()) => break,
                // It cannot be changed, by then or ever: what it asks about is settled all the same.
                Err(Unsent::Refused(why)) => {
                    kind.log(format!("带按钮的消息改不了：{why}"));
                    break;
                }
                // Said of files alone.
                Err(Unsent::TooBig | Unsent::NotAllowed) => break,
                Err(Unsent::Stale) => return Ok(true),
                Err(Unsent::Wait(long)) => tokio::time::sleep(long).await,
                Err(Unsent::Failed(why)) => {
                    tries += 1;
                    if tries >= 3 {
                        kind.log(format!("带按钮的消息没改成：{why}"));
                        return Ok(false);
                    }
                    tokio::time::sleep(RETRY).await;
                }
            }
            if !self.channel_live(kind, conn.era) {
                return Ok(true);
            }
        }
        if face.buttons.is_empty() {
            self.k.db.set_sent_as(&o.message, kind, None)?;
        } else {
            shown.insert(o.message.clone(), face.settled.len());
        }
        Ok(true)
    }

    /// Row `message` of the outbox went with the buttons of `face`, as the message `sent_as` there.
    pub(super) async fn offer(&self, conn: &Conn, message: &str, sent_as: &str, face: &Face) {
        let kind = conn.kind();
        // First: it may be pressed at once, while `shown` is held for as long as others are put right.
        if let Err(e) = self.k.db.set_sent_as(message, kind, Some(sent_as)) {
            kind.log(format!("没记下带按钮的消息：{e:#}"));
        }
        self.state.channels.of(kind).shown.lock().await.insert(message.to_string(), face.settled.len());
        // Settled as it went, maybe.
        self.tend(conn).await;
    }

    /// The person pressed button `p` on connection `conn`: do what it says, and tell them what came of it.
    pub(super) async fn press(self: &Arc<Self>, conn: &Conn, p: &Press) {
        let (kind, l) = (conn.kind(), self.k.language());
        // Disconnected, or connected anew, as it came: nothing is done for an earlier connection.
        let does = Does::of(&p.data, &conn.creds.link.id).filter(|_| self.channel_live(kind, conn.era));
        let (said, in_words) = match does {
            // Nothing changes under it, so it says so, in words where it cannot by the button.
            None => {
                let dead = tr!(
                    l,
                    "这个按钮已经失效，没有做任何事。在这里回复，或者到电脑上的 Janus 里处理。",
                    "This button no longer does anything, and nothing was done. Reply here, or see to it in Janus on your computer."
                );
                (dead, p.ack.is_empty())
            }
            Some(does) => match self.do_press(conn, p, does).await {
                Ok(said) => (said, false),
                Err(e) => {
                    kind.log(format!("按钮没起作用：{e:#}"));
                    (why_not(&e, l), true)
                }
            },
        };
        conn.channel.pressed(&conn.creds, &p.ack, &one_line(&said, ACK_MAX)).await;
        if in_words {
            self.send_plain(conn, &said, &ReplyTo { context: String::new(), at: now_ms() }).await;
        }
        self.tend(conn).await;
    }

    async fn do_press(self: &Arc<Self>, conn: &Conn, p: &Press, does: Does) -> Result<String> {
        let (kind, l) = (conn.kind(), self.k.language());
        let over = || tr!(l, "这件事已经处理过了", "This has been dealt with");
        if !self.steward_ready(&self.steward_settings()?) {
            bail!(tr!(l, "管家的同意已经撤回", "The steward's consent was withdrawn"));
        }
        let Some(o) = self.k.db.offered(kind)?.into_iter().find(|o| o.sent_as == p.message) else {
            return Ok(over());
        };
        match does {
            Does::Answer { n, i } => {
                let told = self.k.db.team_messages_of(&[&o.message])?;
                let t = told.iter().find(|t| t.n == n).with_context(|| not_here(l))?;
                let Some(asked) = self.asked_now(t)? else { return Ok(over()) };
                if !self.may_answer(t) {
                    bail!(tr!(
                        l,
                        "这个项目已经不在了，只能在电脑上的 Janus 里处理",
                        "This project is gone: see to it in Janus on your computer"
                    ));
                }
                let (_, a) = choices(&asked)
                    .find(|(at, _)| *at == i)
                    .with_context(|| tr!(l, "这一项现在不能选", "This cannot be chosen now"))?;
                let action: RecordAction = serde_json::from_value(a.body.clone())?;
                let ask = ActionRequest { command_id: None, expected_sequence: None, action };
                Ok(match self.ports.records.request_action(&t.run, &ask).await {
                    Ok(ActionReply::Done | ActionReply::Duplicate) => tr!(l, "已选：{}", "Chosen: {}", a.label),
                    Ok(ActionReply::Settled(how)) => how.text(l).to_string(),
                    Err(Refused::NotFound) => over(),
                    Err(Refused::Conflict(e) | Refused::Invalid(e)) => return Err(e),
                })
            }
            Does::Draft { id, go } => {
                let drafts = self.drafts_for(&self.k.db.answered_with(&o.message)?)?;
                let d = drafts.iter().find(|d| d.id == id).with_context(|| not_here(l))?;
                if !self.draft_open(d, now_ms()) {
                    return self.draft_gone(d, l);
                }
                if go {
                    self.send_steward_draft(&id, Default::default(), Via::Channel(kind))?;
                    return Ok(tr!(l, "已派出", "Dispatched"));
                }
                self.decline_steward_draft(&id)?;
                Ok(tr!(l, "不派了", "Dropped"))
            }
        }
    }
}

fn not_here(l: Lang) -> String {
    tr!(l, "这条消息里没有这件事", "This message asks nothing of the kind")
}

/// Why a press did nothing, in the person's language, and what to do.
fn why_not(e: &anyhow::Error, l: Lang) -> String {
    if let Some(why) = e.chain().find_map(|e| e.downcast_ref::<Why>()) {
        return [why.text(l), why.fix(l).to_string()].join(" ").trim().to_string();
    }
    let p = Problem::of_error(e, l);
    [p.title, p.fix].join(" ").trim().to_string()
}

/// Once something buttons may ask about was settled.
async fn touched(events: &mut Receiver<Event>, changes: &mut Receiver<Change>) {
    loop {
        tokio::select! {
            e = events.recv() => match e {
                Ok(e) if !EventKind::SETTLES_REQUEST.contains(&e.kind()) => {}
                Err(RecvError::Closed) => std::future::pending().await,
                _ => return,
            },
            c = changes.recv() => match c {
                Ok(Change::Steward) | Err(RecvError::Lagged(_)) => return,
                Ok(_) => {}
                Err(RecvError::Closed) => std::future::pending().await,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_a_press_did_nothing_is_said_in_the_persons_language() {
        let refused = anyhow::Error::from(Why::from(janus_model::record::ops::Common::Stopped));
        let (zh, en) = (why_not(&refused, Lang::Zh), why_not(&refused, Lang::En));
        assert!(!en.is_empty() && en.is_ascii() && !zh.is_ascii(), "{zh} {en}");
        assert_eq!(why_not(&anyhow::anyhow!("目标不能为空"), Lang::Zh), "目标不能为空");
    }

    #[test]
    fn a_button_says_what_it_does_for_its_connection_alone() {
        for does in [Does::Answer { n: 12, i: 3 }, Does::Draft { id: "d1abc".into(), go: false }] {
            let data = does.press("ch1");
            assert!(data.len() <= 64, "{data}");
            assert_eq!(Does::of(&data, "ch1"), Some(does));
            assert_eq!(Does::of(&data, "ch2"), None);
        }
        for forged in ["", "ch1", "ch1:a:x:1", "ch1:a:1", "ch1:d:d1:2", "ch1:a:1:1:1", "ch1:z:1:1"] {
            assert_eq!(Does::of(forged, "ch1"), None, "{forged}");
        }
    }
}
