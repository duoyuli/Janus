//! Following the work chats dispatched, by the events of its own logs: the chat's page hears that
//! something of it changed, and the chat is told once each time a piece of it comes to an end. After a
//! restart, what ended while nobody followed is told then, and a chat that was cut off going over
//! what came back goes on.

use super::ends::{READ, end_of, last_told};
use super::work::SAID_SHOWN;
use crate::Solos;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_model::dispatch::{HandedBack, HandedWhy, WorkStopped};
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::quota::open;
use janus_model::record::status::RecordStatus;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::seats::Asker;
use janus_model::session::status::{MemberStatus, StatusNote};
use janus_session::history::reached_at;
use janus_session::quota::go_on_words;
use janus_session::{SendTo, Steer, row_title};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Weak;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

/// How long what changed in dispatched work gathers before the page of its chat hears of it: an agent at
/// work writes many events a second.
const GATHERS: Duration = Duration::from_millis(500);

impl Solos {
    /// Follow the work chats dispatched from now on, catching up first (`catch_up`).
    pub fn follow_dispatched(&self) {
        let mut events = self.k.events.subscribe();
        let me = self.me.clone();
        tokio::spawn(async move {
            // Which chat dispatched a record never changes.
            let mut chats: HashMap<String, Option<String>> = HashMap::new();
            let mut changed: HashSet<String> = HashSet::new();
            catch_up(&me, true);
            loop {
                let next = match changed.is_empty() {
                    true => Some(events.recv().await),
                    false => tokio::time::timeout(GATHERS, events.recv()).await.ok(),
                };
                let Some(solos) = me.upgrade() else { return };
                match next {
                    // Quiet for that long. One that never is hears at each end below.
                    None => changed.drain().for_each(|chat| solos.k.tell(Happened::Relisted(&chat))),
                    Some(Ok(e)) => {
                        let found = chats.entry(e.record_id.clone()).or_insert_with(|| {
                            let row = janus_base::config::logged(solos.k.db.record(&e.record_id), "reading a record");
                            row.flatten().and_then(|r| r.origin.chat_id().map(str::to_owned))
                        });
                        let Some(chat) = found.clone() else { continue };
                        changed.insert(chat);
                        if READ.contains(&e.kind()) {
                            tokio::spawn(async move { solos.tell_if_ended(&e.record_id).await });
                        }
                    }
                    Some(Err(RecvError::Lagged(_))) => catch_up(&me, false),
                    Some(Err(RecvError::Closed)) => return,
                }
            }
        });
    }

    /// The page of the chat that dispatched a record hears at once that it is gone.
    pub(crate) fn work_heard(&self, what: Happened<'_>) {
        if let Happened::Gone(row) = what
            && let Some(chat) = row.origin.chat_id()
        {
            self.k.tell(Happened::Relisted(chat));
        }
    }

    /// Tell the chat that dispatched record `id` how it ended, when it did and the chat has not heard.
    pub(super) async fn tell_if_ended(&self, id: &str) {
        let told = self.tell_end(id).await;
        janus_base::config::logged(told, "telling a chat what came of work it dispatched");
    }

    async fn tell_end(&self, id: &str) -> Result<()> {
        let _one = self.dispatching.telling.lock().await;
        let Some(row) = self.k.db.record(id)? else { return Ok(()) };
        if row.origin.chat_id().is_none() {
            return Ok(());
        }
        let l = self.k.language();
        let events = self.k.db.events_of_kinds(id, &READ)?;
        let Some(end) = end_of(&events, row.kind, l) else { return Ok(()) };
        // What the person took over is theirs.
        let Some(chat) = self.k.db.heard_by(&row)?.map(|chat| chat.id) else { return Ok(()) };
        let kinds = [EventKind::UserMessage, EventKind::WorkStopped];
        let heard = self.k.db.events_of_kinds(&chat, &kinds)?;
        let asked = last_told(&events).map_or(0, |i| events[i].seq);
        if heard.iter().any(|e| has_heard(e, id, end.until, asked)) {
            return Ok(());
        }
        let back = HandedBack {
            id: id.into(),
            title: row_title(&row, l),
            who: self.library.who_does(&row, l)?,
            why: end.why,
            until: end.until,
            said: clip(end.said.trim(), SAID_SHOWN),
            key: None,
        };
        let copy = match end.why {
            HandedWhy::Done | HandedWhy::Stopped | HandedWhy::Failed => {
                tokio::task::block_in_place(|| self.copy_of_work(&row))?
            }
            HandedWhy::OutOfQuota | HandedWhy::Asked => Value::Null,
        };
        self.tell_dispatcher(&chat, &back, &|l| words(&back, &copy, l)).await.map(drop)
    }

    /// Chat `row` was cut off by a restart while it went over work that came back, or before it read of it:
    /// it opens again and goes on. What it was doing for the person waits for them, as in any chat.
    async fn goes_on_with_what_came_back(&self, row: &RecordRow) -> Result<()> {
        let Some(solos) = self.me.upgrade() else { return Ok(()) };
        if row.status != RecordStatus::Interrupted {
            return Ok(());
        }
        let events = self.k.db.events(&row.id, 0)?;
        let Some(i) = events.iter().rposition(|e| e.kind() == EventKind::UserMessage) else { return Ok(()) };
        let Some(d) = events[i].data.as_ref().filter(|d| d["handed"].is_object()) else { return Ok(()) };
        if !open(&events).is_empty() {
            return Ok(());
        }
        let later = &events[i + 1..];
        let read = reached_at(d["id"].as_str().unwrap_or_default(), later);
        let over = |e: &Event| {
            e.kind() == EventKind::MemberStatus
                && e.data.as_ref().is_some_and(|d| {
                    d["status"] == MemberStatus::WaitingForInput.as_str() && d["note"] == StatusNote::TurnOver.as_str()
                })
        };
        match read {
            Some(at) if later[at..].iter().any(over) => Ok(()),
            // The next session takes it from the record.
            None => solos.resume_solo_by(&row.id, Asker::Schedule).await.map(drop),
            Some(_) => {
                let solo = solos.resume_solo_by(&row.id, Asker::Schedule).await?;
                let m = self.sessions.post_go_on(&*solo, go_on_words(solo.hub.lang));
                self.sessions.send_steer(&*solo, SendTo::LEAD, Steer::Message(m))
            }
        }
    }
}

/// Look at every piece of dispatched work once, since its events were not followed until now; `restarted`:
/// and at the chats that dispatched it.
fn catch_up(me: &Weak<Solos>, restarted: bool) {
    let Some(solos) = me.upgrade() else { return };
    tokio::spawn(async move {
        let heads = janus_base::config::logged(solos.k.db.record_heads(), "reading the dispatched work");
        let mut chats = HashSet::new();
        for head in heads.into_iter().flatten() {
            let Some(chat) = head.chat_id else { continue };
            solos.tell_if_ended(&head.id).await;
            chats.insert(chat);
        }
        for chat in chats.iter().filter(|_| restarted) {
            if let Some(row) = janus_base::config::logged(solos.k.db.record(chat), "reading a chat").flatten()
                && row.kind == RecordKind::Solo(SoloKind::Chat)
            {
                let went_on = solos.goes_on_with_what_came_back(&row).await;
                janus_base::config::logged(went_on, "going on with what came back to a chat");
            }
        }
    });
}

/// Whether `e` of a chat's log says that it heard of record `id`'s end at `until`, or that it stopped it
/// itself after what it `asked` of it last. A question the work asked is no end of it.
fn has_heard(e: &Event, id: &str, until: i64, asked: i64) -> bool {
    let Some(d) = &e.data else { return false };
    if e.kind() == EventKind::WorkStopped {
        return serde_json::from_value::<WorkStopped>(d.clone()).is_ok_and(|s| s.id == id && s.until >= asked);
    }
    let handed = &d["handed"];
    handed["id"] == id && handed["why"] != HandedWhy::Asked.as_str() && handed["until"].as_i64() >= Some(until)
}

/// What the chat's agent reads of `back`, with the `copy` it was done in (`copy_of_work`).
fn words(back: &HandedBack, copy: &Value, l: Lang) -> String {
    let (id, title, who) = (&back.id, &back.title, &back.who);
    let what = match back.why {
        HandedWhy::Done => l.pick("停下来了，下面是它的回复", "stopped and says this"),
        HandedWhy::Asked => l.pick("有问题要问", "has a question"),
        HandedWhy::Stopped => l.pick(
            "被用户停掉了。这是用户的决定，用户没让你接着做就不要再派",
            "was stopped by the user. That is their decision: do not hand it out again unless they ask",
        ),
        HandedWhy::Failed => l.pick("中断了", "broke off"),
        HandedWhy::OutOfQuota => l.pick(
            "的 Agent 额度用完了，在等用户决定怎么接着做；处理好之后它会自己接着做，不用再派",
            "is out of quota and waits for the user to say how it goes on; it goes on by itself then, so do not hand it out again",
        ),
    };
    let mut said = tr!(
        l,
        "（Janus 送来的，不是用户说的）\n「{title}」（{id}，{who}）{what}。",
        "(Sent by Janus, not said by the user)\n“{title}” ({id}, {who}) {what}."
    );
    if !back.said.is_empty() {
        said.push_str(&format!("\n\n{}", back.said));
    }
    if !copy.is_null() {
        said.push_str(&tr!(l, "\n\n副本现在：{copy}", "\n\nIts copy now: {copy}"));
    }
    said
}
