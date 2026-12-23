//! What a Loop hands to one person: a chat with them in its project, one a key. A chat has no
//! delivery: the turn that answers the Loop's message is what comes of it, and the Loop is told so
//! in those words. The person may be asked things in the chat, stop it or go on in it; the Loop
//! hears of that as it is.

use super::dispatch::{Handed, from_loop};
use crate::Solos;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::text::{clip, one_line};
use janus_base::tr;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::records::{RecordOrigin, RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_library::loops::LoopDef;
use janus_model::chat::NewChat;
use janus_model::loops::ChatEnd;
use janus_model::pending::PendingKind;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Event, ev};
use janus_model::record::quota::open;
use janus_model::record::status::RecordStatus;
use janus_model::record::{Actor, RecordKind, goal_title};
use janus_model::seats::Asker;
use janus_model::who::One;
use janus_session::{RecordSnapshot, SendTo, Sender, Steer};
use serde_json::json;

/// How much of a chat's reply its Loop is told.
const REPLY_SHOWN: usize = 600;

/// A chat the Loop opened that has not answered it yet, as a wake lists it.
pub(super) struct ChatAtWork {
    pub(super) chat: String,
    pub(super) key: String,
    pub(super) state: ChatState,
}

/// Where such a chat stands.
#[derive(Debug, PartialEq)]
pub(super) enum ChatState {
    Working,
    /// What it asked the person for, each in a line.
    WaitsForPerson(Vec<String>),
    /// Its Agent is out of quota, and it goes on once the person said how.
    OutOfQuota,
    /// Its session closed before it answered (a restart), and nobody opened it since.
    BrokeOff,
}

/// A chat that answered the Loop since it last woke.
pub(super) struct ChatEnded {
    pub(super) chat: String,
    pub(super) key: String,
    pub(super) end: ChatEnd,
    /// Its reply, or why its session broke off.
    pub(super) said: String,
}

/// The Loop's last message to a chat: where it is in the chat's log, and how it came out, if it did.
struct Asked {
    seq: i64,
    msg: String,
    end: Option<ChatEnd>,
}

impl Solos {
    /// `handed` as a new chat with `one` in the Loop's project, the Loop's words its first message.
    // @project-doc docs/domains/20261121-loops.md#dispatch_to_one
    pub(super) async fn open_dispatched_chat(
        &self,
        def: &LoopDef,
        one: &One,
        handed: &Handed<'_>,
        lang: Lang,
    ) -> Result<String> {
        let solos = self.me.upgrade().context("Janus is stopping")?;
        let name = self.library.person_in(one, lang)?.name;
        let id = janus_base::util::new_id("r");
        let origin = RecordOrigin::Loop {
            loop_id: def.id.clone(),
            dispatch_key: handed.key.to_string(),
            source_url: handed.source.map(str::to_owned),
        };
        let start = NewChat { id: id.clone(), who: one.clone(), project: def.project.clone(), ..NewChat::default() };
        solos.start_chat(start, origin)?;
        // Its first message is the Loop's, which names nothing: what it is about does.
        self.k.db.set_solo_title(&id, &goal_title(handed.goal))?;
        self.k.tell(Happened::Relisted(&id));
        self.pass_to_chat(def, &id, handed).await?;
        Ok(tr!(
            lang,
            "已开对话 {id}，交给 {name}。它回复时会唤醒你。",
            "Opened chat {id} with {name}. Its reply wakes you."
        ))
    }

    /// The key is dispatched already, as chat `id`: `handed` goes there as news, unless the chat is
    /// another Loop's or the person stopped it.
    pub(super) async fn chat_dispatched_again(
        &self,
        def: &LoopDef,
        id: &str,
        handed: &Handed<'_>,
        lang: Lang,
    ) -> Result<String> {
        let row = self.k.db.record(id)?.with_context(|| tr!(lang, "没有对话 {id}", "No chat {id}"))?;
        let key = handed.key;
        if row.origin.loop_id() != Some(def.id.as_str()) {
            return Ok(tr!(
                lang,
                "key {key} 已经派出过：对话 {id}。没有再开。它不是你派出的，转告不了。",
                "Key {key} was already dispatched: chat {id}. Not opened again. You did not dispatch it, so nothing was passed on."
            ));
        }
        if row.status == RecordStatus::Cancelled {
            return Ok(tr!(
                lang,
                "key {key} 已经派出过：对话 {id}，用户停止了它。没有再开，也没有转告：这是用户的决定，除非用户要求，不要再派。",
                "Key {key} was already dispatched: chat {id}, which the person stopped. Nothing was opened or passed on: their decision, so do not dispatch it again unless they ask."
            ));
        }
        if self.pass_to_chat(def, id, handed).await? == Passed::Left {
            return Ok(tr!(
                lang,
                "key {key} 已经有对话 {id}，没有另开。它的 Agent 额度用完了，在等用户决定怎么接着做：goal 已留在那里，用户处理之后它会读到。不要因此再派。",
                "There is a chat for key {key} already, {id}, so nothing was opened. Its Agent is out of quota and it waits for the person to say how it goes on: goal is left there, and it reads it then. No reason to dispatch it again."
            ));
        }
        let waits = match self.waits_for_person(&row, lang).join(lang.pick("；", "; ")) {
            w if w.is_empty() => w,
            w => tr!(
                lang,
                " 它在等用户处理（{w}），用户处理之后才会往下做。",
                " It waits for the person ({w}) and goes on once they have dealt with it."
            ),
        };
        Ok(tr!(
            lang,
            "key {key} 已经有对话 {id}，没有另开：goal 已转告到那里。{waits}",
            "There is a chat for key {key} already, {id}, so nothing was opened: goal went there as news.{waits}"
        ))
    }

    /// Send chat `id` the Loop's words, opening its session again when it is closed: a schedule
    /// waits for a seat behind the person. A closed one that waits for quota stays closed, since it
    /// would only fail again: the words are left there for when it goes on.
    async fn pass_to_chat(&self, def: &LoopDef, id: &str, handed: &Handed<'_>) -> Result<Passed> {
        let solos = self.me.upgrade().context("Janus is stopping")?;
        {
            // Nothing settles the wait or opens the chat while the words are left.
            let _turn = self.registry.revival(id).await;
            if self.solo(id).is_none() && self.waits_for_quota_of(id)? {
                let row = self.k.db.record(id)?.context("没有这个对话")?;
                let lang = RecordSnapshot::of(&row.snapshot)?.language;
                self.sessions.record_message(id, Actor::Janus, "lead", &loops_words(def, handed, lang))?;
                return Ok(Passed::Left);
            }
        }
        let chat = solos.resume_solo_by(id, Asker::Schedule).await?;
        let words = loops_words(def, handed, chat.hub.lang);
        let m = self.sessions.post_message(&*chat, Sender::Janus, "lead", "", &words, &[]);
        self.sessions.send_steer(&*chat, SendTo::LEAD, Steer::Message(m))?;
        Ok(Passed::Sent)
    }

    /// Whether chat `id` waits for the person to say how it goes on without quota.
    fn waits_for_quota_of(&self, id: &str) -> Result<bool> {
        Ok(!open(&self.k.db.events(id, 0)?).is_empty())
    }

    /// The Loop's last message to chat `id`, given the ends on the Loop's record (`ended`,
    /// `loop.dispatch_ended`). Janus also tells a chat whose turn broke off to go on, which is no
    /// message of the Loop's: the turn may be the person's.
    fn last_asked(&self, id: &str, ended: &[Event]) -> Result<Option<Asked>> {
        let said = self.k.db.events_of_kinds(id, &[EventKind::UserMessage])?;
        let Some(e) = said.into_iter().rfind(from_loop_itself) else { return Ok(None) };
        let end = ended.iter().rev().filter_map(|x| x.data.as_ref()).find_map(|d| {
            (d["chat"] == id && d["answers"].as_i64() >= Some(e.seq)).then(|| ChatEnd::parse(d["end"].as_str()?))?
        });
        let msg = e.data.as_ref().and_then(|d| d["id"].as_str()).unwrap_or_default().to_string();
        Ok(Some(Asked { seq: e.seq, msg, end }))
    }

    /// The Loop that opened chat `id` and its last message there, when it opened one and is there.
    fn asked_by_loop(&self, id: &str) -> Result<Option<(LoopDef, String, Asked)>> {
        let Some(row) = self.k.db.record(id)? else { return Ok(None) };
        let Some(loop_id) = row.origin.loop_id() else { return Ok(None) };
        let Some(def) = self.k.db.get::<LoopDef>(loop_id)? else { return Ok(None) };
        let ended = self.k.db.events_of(&def.solo, EventKind::LoopDispatchEnded, 0)?;
        let key = row.origin.dispatch_key().unwrap_or_default().to_string();
        Ok(self.last_asked(id, &ended)?.map(|asked| (def, key, asked)))
    }

    /// A chat's turn ended with `text`. When it answers the Loop that opened the chat, that is what
    /// came of the dispatch: the Loop hears it, once a message. A later turn the person has there is
    /// between them and the chat.
    // @project-doc docs/domains/20261121-loops.md#dispatch_ended
    pub(super) fn chat_answered(&self, id: &str, text: &str) -> Result<()> {
        let Some((def, key, asked)) = self.asked_by_loop(id)? else { return Ok(()) };
        // One that broke off and answers after all is heard.
        if matches!(asked.end, Some(ChatEnd::Replied | ChatEnd::Stopped)) {
            return Ok(());
        }
        let later = self.k.db.events(id, asked.seq)?;
        // Its message waits for the next turn: stopping one before it was not about the Loop.
        let Some(read) = janus_session::history::reached_at(&asked.msg, &later) else { return Ok(()) };
        let stopped = later[read..].iter().any(|e| e.kind() == EventKind::SessionInterrupted);
        self.chat_ended(&def, id, &key, &asked, if stopped { ChatEnd::Stopped } else { ChatEnd::Replied }, text);
        Ok(())
    }

    /// Chat `id`'s session broke off on `why` before it answered its Loop. One out of quota waits for
    /// the person (`Solos::waits_for_quota`) and then goes on, so nothing came of it yet.
    pub(super) fn chat_broke_off(&self, id: &str, why: &str) -> Result<()> {
        if janus_base::problem::agent::out_of_quota(why) {
            return Ok(());
        }
        self.chat_cut_off(id, ChatEnd::Failed, why)
    }

    /// A chat's session ended before it answered its Loop: it broke off on `why`, or the person
    /// stopped it.
    pub(super) fn chat_cut_off(&self, id: &str, end: ChatEnd, why: &str) -> Result<()> {
        if let Some((def, key, asked)) = self.asked_by_loop(id)?
            && asked.end.is_none()
        {
            self.chat_ended(&def, id, &key, &asked, end, why);
        }
        Ok(())
    }

    fn chat_ended(&self, def: &LoopDef, chat: &str, key: &str, asked: &Asked, end: ChatEnd, said: &str) {
        let line = match end {
            ChatEnd::Replied => format!("派出的对话 {chat}（{key}）回复了"),
            ChatEnd::Failed => format!("派出的对话 {chat}（{key}）中断了"),
            ChatEnd::Stopped => format!("用户停止了派出的对话 {chat}（{key}）"),
        };
        self.note_dispatch_ended(
            def,
            ev(EventKind::LoopDispatchEnded, Actor::Janus, line).data(json!({
                "chat": chat, "key": key, "end": end, "text": clip(said.trim(), REPLY_SHOWN), "answers": asked.seq,
            })),
        );
    }

    /// The chats among `dispatched` that have not answered their Loop, given the ends on its record.
    pub(super) fn chats_at_work(
        &self,
        dispatched: &[RecordRow],
        ended: &[Event],
        lang: Lang,
    ) -> Result<Vec<ChatAtWork>> {
        let mut out = vec![];
        for row in dispatched.iter().filter(|r| r.kind != RecordKind::Goal && r.status != RecordStatus::Cancelled) {
            if self.last_asked(&row.id, ended)?.is_none_or(|asked| asked.end.is_some()) {
                continue;
            }
            let waits = self.waits_for_person(row, lang);
            let state = match self.solo(&row.id) {
                _ if self.waits_for_quota_of(&row.id)? => ChatState::OutOfQuota,
                Some(_) if waits.is_empty() => ChatState::Working,
                Some(_) => ChatState::WaitsForPerson(waits),
                None => ChatState::BrokeOff,
            };
            let key = row.origin.dispatch_key().unwrap_or_default().to_string();
            out.push(ChatAtWork { chat: row.id.clone(), key, state });
        }
        Ok(out)
    }

    /// What chat `row` asked the person for and still waits on, each in a line.
    fn waits_for_person(&self, row: &RecordRow, lang: Lang) -> Vec<String> {
        let live = self.solo(&row.id).is_some();
        let asks = janus_base::config::logged(self.views.asks(row, live, lang), "reading what a chat asks");
        let asks = asks.map(|a| a.pending).unwrap_or_default();
        asks.into_iter()
            .filter(|p| p.you && matches!(p.kind, PendingKind::Question | PendingKind::Approval | PendingKind::Input))
            .map(
                |p| if p.text.trim().is_empty() { p.title } else { format!("{}: {}", p.title, one_line(&p.text, 120)) },
            )
            .collect()
    }
}

/// What became of the Loop's words to a chat (`pass_to_chat`).
#[derive(PartialEq)]
enum Passed {
    Sent,
    /// The chat waits for quota: they are there for when it goes on.
    Left,
}

/// What the Loop hands over, as its chat reads it.
fn loops_words(def: &LoopDef, handed: &Handed<'_>, l: Lang) -> String {
    let mut words = from_loop(&def.title(), handed.goal, l);
    if let Some(source) = handed.source {
        words.push_str(&tr!(l, "\n来源：{source}", "\nSource: {source}"));
    }
    words.push_str(l.pick(
        "\n\n你这一轮的回复会转给这个值班：写清做完了什么、还差什么。",
        "\n\nYour reply to this goes back to the Loop: say what is done and what is missing.",
    ));
    words
}

/// Whether message `e` of a chat a Loop opened is the Loop's.
fn from_loop_itself(e: &Event) -> bool {
    e.actor() == Actor::Janus && e.data.as_ref().is_none_or(|d| d["goOn"] != true)
}

/// The chats whose end `ended` (`loop.dispatch_ended`) records, each by its last one.
pub(super) fn ended_chats(ended: &[Event]) -> Vec<ChatEnded> {
    let mut out: Vec<ChatEnded> = vec![];
    for d in ended.iter().filter_map(|e| e.data.as_ref()) {
        let (Some(chat), Some(end)) = (d["chat"].as_str(), d["end"].as_str().and_then(ChatEnd::parse)) else {
            continue;
        };
        out.retain(|c| c.chat != chat);
        let text = |k: &str| d[k].as_str().unwrap_or_default().to_string();
        out.push(ChatEnded { chat: chat.to_string(), key: text("key"), end, said: text("text") });
    }
    out
}
