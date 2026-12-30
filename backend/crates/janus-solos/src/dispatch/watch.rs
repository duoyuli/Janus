//! Following the work handed out, by the events of its own logs: the page of the chat or the Loop that
//! handed it out hears that something of it changed, and whoever did is told once each time a piece of it
//! comes to an end, a chat by a message, a Loop by a wake. After a restart, what ended while nobody
//! followed is told then, and a chat that was cut off going over what came back goes on.

use super::ends::{READ, end_of, last_told};
use super::status::SAID_SHOWN;
use crate::Solos;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::text::{clip, one_line};
use janus_base::tr;
use janus_kernel::Change;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_library::loops::LoopDef;
use janus_model::dispatch::{HandedBack, HandedWhy, WorkStopped};
use janus_model::loops::WakeReason;
use janus_model::quote::{quoted, quoted_note};
use janus_model::record::events::EventKind;
use janus_model::record::log::{Event, ev};
use janus_model::record::quota::open;
use janus_model::record::status::RecordStatus;
use janus_model::record::{Actor, RecordKind, SoloKind};
use janus_model::seats::Asker;
use janus_model::session::status::{MemberStatus, StatusNote};
use janus_session::history::reached_at;
use janus_session::quota::go_on_words;
use janus_session::{SendTo, Steer, row_title};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::Weak;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

/// How long what changed in dispatched work gathers before the page it came from hears of it: an agent at
/// work writes many events a second.
const GATHERS: Duration = Duration::from_millis(500);

/// Whose page shows a piece of dispatched work: the chat or the Loop that handed it out, by id.
#[derive(Clone, PartialEq, Eq, Hash)]
enum From {
    Chat(String),
    Loop(String),
}

impl From {
    fn of(row: &RecordRow) -> Option<From> {
        let of_loop = || row.origin.loop_id().map(|id| From::Loop(id.into()));
        row.origin.chat_id().map(|id| From::Chat(id.into())).or_else(of_loop)
    }
}

impl Solos {
    /// Follow the work handed out from now on, catching up first (`catch_up`).
    pub fn follow_dispatched(&self) {
        let mut events = self.k.events.subscribe();
        let me = self.me.clone();
        tokio::spawn(async move {
            // Who dispatched a record never changes.
            let mut whose: HashMap<String, Option<From>> = HashMap::new();
            let mut changed: HashSet<From> = HashSet::new();
            catch_up(&me, true);
            loop {
                let next = match changed.is_empty() {
                    true => Some(events.recv().await),
                    false => tokio::time::timeout(GATHERS, events.recv()).await.ok(),
                };
                let Some(solos) = me.upgrade() else { return };
                match next {
                    // Quiet for that long. One that never is hears at each end below.
                    None => changed.drain().for_each(|from| solos.work_moved(&from)),
                    Some(Ok(e)) => {
                        let found = whose.entry(e.record_id.clone()).or_insert_with(|| {
                            let row = janus_base::config::logged(solos.k.db.record(&e.record_id), "reading a record");
                            row.flatten().and_then(|r| From::of(&r))
                        });
                        let Some(from) = found.clone() else { continue };
                        changed.insert(from);
                        if e.kind() == EventKind::RunMerged {
                            janus_base::config::logged(solos.run_merged(&e), "telling where a team's result went");
                        }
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

    /// Something of the work handed out in `from` changed: its page reads it again.
    fn work_moved(&self, from: &From) {
        match from {
            From::Chat(id) => self.k.tell(Happened::Relisted(id)),
            From::Loop(id) => drop(self.k.changes.send(Change::Loop(id.clone()))),
        }
    }

    /// The page a record was dispatched from hears at once that it is gone.
    pub(crate) fn work_heard(&self, what: Happened<'_>) {
        if let Happened::Gone(row) = what
            && let Some(from) = From::of(row)
        {
            self.work_moved(&from);
        }
    }

    /// Tell whoever dispatched record `id` how it ended, when it did and they have not heard.
    pub(super) async fn tell_if_ended(&self, id: &str) {
        let told = self.tell_end(id).await;
        janus_base::config::logged(told, "telling what came of dispatched work");
    }

    /// The Loop that dispatched `row` and hears what comes of it: none once the Loop is deleted or the
    /// person took `row` over.
    fn loop_hearing(&self, row: &RecordRow) -> Result<Option<LoopDef>> {
        let Some(id) = row.origin.loop_id() else { return Ok(None) };
        Ok(self.k.db.get::<LoopDef>(id)?.filter(|_| !matches!(self.k.db.taken_over(&row.id), Ok(true))))
    }

    async fn tell_end(&self, id: &str) -> Result<()> {
        let _one = self.dispatching.telling.lock().await;
        let Some(row) = self.k.db.record(id)? else { return Ok(()) };
        let l = self.k.language();
        if From::of(&row).is_none() {
            return Ok(());
        }
        let events = self.k.db.events_of_kinds(id, &READ)?;
        let Some(end) = end_of(&events, row.kind, l) else { return Ok(()) };
        // What the person took over is theirs.
        let of_loop = self.loop_hearing(&row)?;
        let place = match &of_loop {
            Some(def) => Some(def.solo.clone()),
            None => self.k.db.heard_by(&row)?.map(|chat| chat.id),
        };
        let Some(place) = place else { return Ok(()) };
        let kinds = [EventKind::UserMessage, EventKind::WorkStopped, EventKind::LoopDispatchEnded];
        let heard = self.k.db.events_of_kinds(&place, &kinds)?;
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
        let Some(def) = of_loop else {
            let checks = self.to_check(&back, l);
            return self.tell_dispatcher(&place, &back, &|l| handed_words(&back, &checks, l)).await.map(drop);
        };
        // It waits for the person, and nothing in it is for the Loop to judge.
        if back.why == HandedWhy::OutOfQuota {
            return Ok(());
        }
        let line = format!("派出的「{}」有了结果", back.title);
        let ended = ev(EventKind::LoopDispatchEnded, Actor::Janus, line).data(json!(back));
        self.sessions.note(&self.registry, &def.solo, ended)?;
        let _ = self.k.changes.send(Change::Loop(def.id.clone()));
        self.wake_loop_later(&def.id, WakeReason::Dispatch);
        Ok(())
    }

    /// What there is to check of the work that came back as `back`, as it is now.
    pub(crate) fn to_check(&self, back: &HandedBack, l: Lang) -> String {
        if matches!(back.why, HandedWhy::OutOfQuota | HandedWhy::Asked) {
            return String::new();
        }
        let row = janus_base::config::logged(self.k.db.record(&back.id), "reading dispatched work").flatten();
        let checks = row.map(|row| {
            tokio::task::block_in_place(|| match row.kind {
                RecordKind::Goal => self.left_open(&row, l).map(|lines| lines.join("\n")),
                RecordKind::Solo(_) => self.copy_of_work(&row, l),
            })
        });
        let checks = checks.map(|c| janus_base::config::logged(c, "reading what dispatched work changed"));
        checks.flatten().unwrap_or_default()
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
        for def in janus_base::config::logged(solos.k.db.list::<LoopDef>(), "reading the Loops").unwrap_or_default() {
            let handed_out = janus_base::config::logged(
                solos.k.db.dispatched_by(&def.id, 0, usize::MAX),
                "reading what a Loop dispatched",
            );
            for row in handed_out.into_iter().flatten() {
                solos.tell_if_ended(&row.id).await;
            }
        }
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

/// Whether `e` of the log of whoever dispatched record `id` says that they heard of its end at `until`, or
/// that they stopped it themselves after what they `asked` of it last. A question the work asked is no end
/// of it.
fn has_heard(e: &Event, id: &str, until: i64, asked: i64) -> bool {
    let Some(d) = &e.data else { return false };
    if e.kind() == EventKind::WorkStopped {
        return serde_json::from_value::<WorkStopped>(d.clone()).is_ok_and(|s| s.id == id && s.until >= asked);
    }
    let handed = if e.kind() == EventKind::LoopDispatchEnded { d } else { &d["handed"] };
    handed["id"] == id && handed["why"] != HandedWhy::Asked.as_str() && handed["until"].as_i64() >= Some(until)
}

/// What a chat's agent reads of `back`, with what there is to check (`Solos::to_check`).
pub(crate) fn handed_words(back: &HandedBack, checks: &str, l: Lang) -> String {
    let (what, note) = (came_back(back, checks, l), quoted_note(l));
    match back.said.is_empty() {
        true => tr!(l, "（Janus 送来的，不是用户说的）\n{what}", "(Sent by Janus, not said by the user)\n{what}"),
        false => tr!(
            l,
            "（Janus 送来的，不是用户说的。{note}）\n{what}",
            "(Sent by Janus, not said by the user. {note})\n{what}"
        ),
    }
}

/// `back` alone, its own words marked as its own (`quoted`).
pub(crate) fn came_back(back: &HandedBack, checks: &str, l: Lang) -> String {
    let (id, title, who) = (&back.id, one_line(&back.title, 80), &back.who);
    let what = match back.why {
        HandedWhy::Done => l.pick("停下来了，下面是它的回复", "stopped and says this"),
        HandedWhy::Asked => l.pick("有问题要问", "has a question"),
        HandedWhy::Stopped => l.pick(
            "被用户停掉了。这是用户的决定，用户没让你接着做就不要再派",
            "was stopped by the user. That is their decision: do not hand it out again unless they ask",
        ),
        HandedWhy::Failed => l.pick(
            "中断了，没有做完；要它接着做，用 send 发给它",
            "broke off before it was done; to have it go on, send it that",
        ),
        HandedWhy::OutOfQuota => l.pick(
            "的 Agent 额度用完了，在等用户决定怎么接着做；处理好之后它会自己接着做，不用再派",
            "is out of quota and waits for the user to say how it goes on; it goes on by itself then, so do not hand it out again",
        ),
    };
    let mut said = tr!(l, "「{title}」（{id}，{who}）{what}。", "“{title}” ({id}, {who}) {what}.");
    if !back.said.is_empty() {
        said.push_str(&format!("\n\n{}", quoted(&back.said)));
    }
    if !checks.is_empty() {
        said.push_str(&format!("\n\n{checks}"));
    }
    said
}
