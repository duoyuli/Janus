//! What the person does to one of a record's sessions, the same way for a goal run and a Solo:
//! a message, an answer, a decision on what the agent asks, a control, or stopping, taking over or
//! handing back its turn. Each goes to the open session as a `Steer`, or waits for its next one.

use super::{By, Decided, SessionAction, SessionTarget};
use crate::Sessions;
use crate::messages::{HandedBy, OpenQuestion, ReadWith};
use crate::{
    Ask, ControlVia, Decision, Holder, InputAction, Msg, Note, SendTo, Sender, SessionControl, Steer, status_ev,
};
use anyhow::{Result, anyhow, bail};
use janus_base::text::joined_zh;
use janus_base::tr;
use janus_base::zh;
use janus_kernel::records::RecordsDb;
use janus_library::artifacts::comments::Carried;
use janus_model::dispatch::{Passed, Stopper};
use janus_model::quote::{quoted, quoted_note};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Ev, ev};
use janus_model::session::delivery::Delivery;
use janus_model::session::status::{MemberStatus, StatusNote};
use serde_json::{Value, json};
use std::collections::HashSet;

impl Sessions {
    /// Hand `cmd` to the open session it is sent `to`; a message for an agent without an open
    /// session waits for its next one.
    pub fn send_steer<H: Holder + ?Sized>(&self, run: &H, to: SendTo<'_>, cmd: Steer) -> Result<()> {
        // Choosing the open session and leaving the message for the next one happen under one
        // lock, the one a session registers under: a session that opens meanwhile either is
        // chosen, or finds the message among the notes it takes when it starts.
        let left = {
            let mut st = run.hub().st.lock().unwrap();
            let main = to == SendTo::LEAD && !run.takes_over();
            if main && matches!(cmd, Steer::Message(_) | Steer::Goal(_)) {
                st.stopped_unread = false;
            }
            // Its agent is there seconds before the session: what is said meanwhile waits with the rest.
            let open = st.session_for(to).filter(|_| !(main && st.main.unopened()));
            match (open, to.member(), cmd) {
                (Some(tx), _, cmd) => {
                    tx.send(cmd).map_err(|_| anyhow!("这个会话已经结束"))?;
                    None
                }
                // No open session: keep the message for this agent's next one.
                (None, Some(member), Steer::Message(m) | Steer::Goal(m)) => {
                    let id = m.id.clone();
                    st.notes.entry(member.to_string()).or_default().push(Note::new(m, to.subtask().unwrap_or("")));
                    Some((member, id))
                }
                (None, _, Steer::Interrupt(by)) if main && st.main.unopened() && st.about_to_begin() => {
                    st.stopped_unread = true;
                    drop(st);
                    self.stop_unread(run, by.as_ref());
                    return Ok(());
                }
                (None, _, _) => bail!(zh!("{} 现在没有打开的会话", to.member().or(to.subtask()).unwrap_or_default())),
            }
        };
        match left {
            Some((_, id)) if to == SendTo::LEAD => {
                self.emit(run, crate::messages::opens_with_event(&id));
            }
            Some((member, id)) => self.route_message(run, member, "", 0, &id, Delivery::Next),
            None => {}
        }
        Ok(())
    }

    /// The main session is stopped before it opened: on record as a turn that was, though nothing it was told
    /// is read (`unread`).
    fn stop_unread<H: Holder + ?Sized>(&self, h: &H, by: Option<&Stopper>) {
        self.emit(h, crate::steering::interrupted(by, false, true).to(Actor::Lead));
        self.emit(h, status_ev("lead", MemberStatus::WaitingForInput, StatusNote::TurnOver, 0));
    }

    /// What the person does to one of a holder's sessions the same way for a goal run and a Solo:
    /// decide an approval or a form, switch a control, take a message back, stop or hold the turn.
    /// `assignee` is the agent the named subtask's session is of (none outside a subtask).
    pub fn session_action<H: Holder + ?Sized>(&self, h: &H, action: &SessionAction, assignee: &str) -> Result<()> {
        match action {
            SessionAction::Approve { key, .. } if let Some(options) = self.plan_options(h, key) => {
                self.decide_plan(h, &options, action, assignee)
            }
            SessionAction::Approve { key, subtask, member, allow, option, label, decided, .. } => {
                let label = label.as_deref().filter(|l| !l.is_empty());
                let text = match (label, allow) {
                    (Some(l), _) => format!("选择：{l}"),
                    (None, true) => "批准执行这一次".into(),
                    (None, false) => "拒绝执行".into(),
                };
                let text = if decided.by.agent() { joined_zh(&[&decided.name, &text]) } else { text };
                let kind = if *allow { EventKind::ApprovalGranted } else { EventKind::ApprovalDenied };
                let mut data = json!({ "key": key, "option": option, "label": label });
                decided.by.mark(&mut data);
                if !decided.more.is_empty() {
                    data["note"] = json!(decided.more);
                }
                let to = decided_by(assignee, member);
                self.decide(
                    h,
                    key,
                    subtask,
                    to,
                    ev(kind, decided.by.actor(), text).data(data),
                    Decision::Approval { allow: *allow, option: option.clone(), said: None },
                )?;
                if decided.more.is_empty() {
                    return Ok(());
                }
                self.add_to_decision(h, decided, subtask, to)
            }
            SessionAction::Input { key, subtask, member, action, content } => {
                let text = match action {
                    InputAction::Accept => "提交了填写的内容",
                    InputAction::Decline => "拒绝填写",
                    InputAction::Cancel => "取消了这个请求",
                };
                let content = if content.is_object() { content.clone() } else { json!({}) };
                let data = json!({ "key": key, "action": action, "content": content });
                self.decide(
                    h,
                    key,
                    subtask,
                    decided_by(assignee, member),
                    ev(EventKind::InputAnswered, Actor::User, text).data(data),
                    Decision::Input { action: *action, content },
                )
            }
            SessionAction::Control { id, value, via, to } => {
                let id = id.trim();
                if id.is_empty() || value.is_null() || value.as_str().is_some_and(|v| v.trim().is_empty()) {
                    bail!("切换会话选项要给出 id 和 value");
                }
                let control =
                    SessionControl { id: id.to_string(), value: value.clone(), via: via.unwrap_or(ControlVia::Config) };
                self.send_steer(h, to.send_to(), Steer::Control(control))
            }
            SessionAction::Retract { id, to } => self.retract(h, id, to),
            SessionAction::Interrupt { to, by } => self.send_steer(h, to.send_to(), Steer::Interrupt(by.clone())),
            SessionAction::StopBackground { id, to } => {
                self.send_steer(h, to.send_to(), Steer::StopBackground(id.clone()))
            }
            SessionAction::TakeOver(to) => self.send_steer(h, to.send_to(), Steer::TakeOver),
            SessionAction::HandBack(to) => self.send_steer(h, to.send_to(), Steer::HandBack),
            SessionAction::Finish(to) => self.send_steer(h, to.send_to(), Steer::Finish),
        }
    }

    /// A message (`m`) for `recipient`'s session (`to`), shown the moment it is sent; its session routes it once it can. `goal` reads its text for
    /// the holder just before it is posted (whether it is a new goal for the session) and may
    /// refuse it. The person's own words to the main session, a slash command aside, carry the
    /// questions it handed them that are still open (`open_questions`): it reads which ones the
    /// message answers and withdraws those itself (`settle_questions`).
    pub fn message<H: Holder + ?Sized>(
        &self,
        h: &H,
        m: Said<'_>,
        to: &SessionTarget,
        recipient: &str,
        goal: impl FnOnce(&str) -> Result<bool>,
    ) -> Result<()> {
        let Said { text, images, by, passed, comments } = m;
        let said = janus_base::text::message(text);
        let said = said.as_str();
        if said.is_empty() && images.is_empty() {
            bail!("消息不能为空");
        }
        // Pasted images are stored with the holder; the text names each one. A message refused
        // here (an image that is not one) does not title a chat.
        let images = janus_model::attachments::save(&self.dirs(h), images)?;
        let text = janus_model::attachments::with_lines(said, &images);
        // After taking back a message the agent read, this one says to go by it instead; a
        // slash command runs on its own, as typed.
        let command = janus_base::text::is_command(&text);
        let taken = if command { None } else { self.read_and_taken_back(&h.hub().id, to)? };
        let goal = goal(said)?;
        let main = to.subtask.is_empty() && Actor::of(recipient) == Actor::Lead;
        let questions = if by != By::Page && main && !command { self.open_questions(h) } else { vec![] };
        let taken = taken.as_ref().map(|(id, said)| (id.as_str(), said.as_str()));
        let with = ReadWith { taken, questions: &questions, by, passed, comments };
        let m = self.post_from_person(h, recipient, &to.subtask, &text, &images, with);
        self.send_steer(h, to.send_to(), if goal { Steer::Goal(m) } else { Steer::Message(m) })
    }

    /// The questions the main session handed the person that are still open
    /// (`Pending::outlives_session`), oldest first.
    fn open_questions<H: Holder + ?Sized>(&self, h: &H) -> Vec<OpenQuestion> {
        let open: HashSet<String> = {
            let st = h.hub().st.lock().unwrap();
            st.pending.iter().filter(|(_, p)| p.outlives_session()).map(|(k, _)| k.clone()).collect()
        };
        if open.is_empty() {
            return vec![];
        }
        let asked = janus_base::config::logged(
            self.k.db.events_of(&h.hub().id, EventKind::QuestionEscalated, 0),
            "reading the questions handed to the person",
        )
        .unwrap_or_default();
        asked
            .iter()
            .filter_map(|e| e.data.as_ref())
            .filter_map(|d| {
                let key = d["key"].as_str().filter(|k| open.contains(*k))?;
                Some(OpenQuestion {
                    named: self.named(&h.hub().id, key),
                    key: key.to_string(),
                    asks: d["question"].as_str().unwrap_or_default().to_string(),
                })
            })
            .collect()
    }

    /// An agent's approval or form is decided: recorded as `e`, then handed to the
    /// session waiting on `key`, the session of `to`.
    pub(crate) fn decide<H: Holder + ?Sized>(
        &self,
        h: &H,
        key: &str,
        subtask: &str,
        to: &str,
        e: Ev,
        decision: Decision,
    ) -> Result<()> {
        self.pending_owner(h, key)?;
        self.resolve(h, key, e.to(Actor::of(to)).subtask(subtask), decision)
    }

    /// What whoever decided an approval said beyond it, for `member`'s session (`subtask`) that asked.
    fn add_to_decision<H: Holder + ?Sized>(&self, h: &H, decided: &Decided, subtask: &str, member: &str) -> Result<()> {
        let m = self.said_deciding(h, decided, subtask, member);
        let to = SessionTarget { member: member.into(), subtask: subtask.into() };
        self.send_steer(h, to.send_to(), Steer::Message(m))
    }

    /// What `add_to_decision` passes on, on record as a message on its way.
    pub(crate) fn said_deciding<H: Holder + ?Sized>(
        &self,
        h: &H,
        Decided { by, name, more }: &Decided,
        subtask: &str,
        member: &str,
    ) -> Msg {
        match HandedBy::new(*by, name).filter(|_| subtask.is_empty()) {
            Some(from) => self.post_from_dispatcher(h, from, more),
            None => {
                let (l, more) = (h.hub().lang, quoted(more));
                let note = quoted_note(l);
                let words = tr!(
                    l,
                    "（{name} 决定你的审批时说的，不是用户本人。{note}）\n{more}",
                    "(From {name}, who decided your approval, not the user. {note})\n{more}"
                );
                self.post_message(h, Sender::Janus, member, subtask, &words, &[])
            }
        }
    }

    /// The answer to question `key` of the session `of` names (its subtask and member), the person's or `by` another:
    /// on record, and handed to the session waiting on it. Returns what the record says of it.
    pub fn answered<H: Holder + ?Sized>(
        &self,
        h: &H,
        key: &str,
        (subtask, member): (&str, &str),
        Reply { answer, note, by }: Reply<'_>,
        as_message: bool,
    ) -> Result<Value> {
        let mut data = json!({ "key": key, "answer": answer, "note": note, "asMessage": as_message });
        by.mark(&mut data);
        // An approval or a form is decided (`decide`), never answered in words.
        if h.hub().st.lock().unwrap().pending.get(key).is_some_and(|p| p.ask != Ask::Question) {
            bail!("{key} 不是问题，不能用文字回答");
        }
        let said = ev(EventKind::QuestionAnswered, by.actor(), format!("回答：{answer}"))
            .subtask(subtask)
            .to(Actor::of(member))
            .data(data.clone());
        self.resolve(h, key, said, Decision::Answer { answer: answer.to_string(), note: note.to_string() })?;
        Ok(data)
    }
}

/// A message as its holder hands it to `Sessions::message`: its words, its pictures, and who it is from.
pub struct Said<'a> {
    pub text: &'a str,
    pub images: &'a [Value],
    pub by: By,
    pub passed: Option<&'a Passed>,
    /// The comments on an artifact's page it carries.
    pub comments: Option<&'a Carried>,
}

/// An answer to a question as its holder hands it to `Sessions::answered`.
#[derive(Clone, Copy)]
pub struct Reply<'a> {
    pub answer: &'a str,
    pub note: &'a str,
    pub by: By,
}

/// Whose session an approval or a form is decided for: the agent the subtask's session is of,
/// else the member it names, else the lead.
pub(crate) fn decided_by<'a>(assignee: &'a str, member: &'a str) -> &'a str {
    if !assignee.is_empty() {
        assignee
    } else if member.is_empty() {
        "lead"
    } else {
        member
    }
}
