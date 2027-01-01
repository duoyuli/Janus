//! Messages from the person and the lead to a session: posting, routing into a live turn or
//! queueing.

use crate::Sessions;
use crate::action::{By, Said};
use crate::*;
use anyhow::{Result, bail};
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_base::zh;
use janus_library::artifacts::comments::Carried;
use janus_model::dispatch::{HandedBack, Passed, StoppedBy, Stopper};
use janus_model::employee::fixed::project_hub_called;
use janus_model::quote::{quoted, quoted_note};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Ev, Event, ev};
use janus_model::record::quota::{self, RanOut};
use janus_model::session::SessionKey;
use janus_model::session::delivery::{Delivery, PromptChannel};
use janus_model::session::message::Upstream;
use janus_model::session::status::*;
use serde_json::{Value, json};
use std::collections::HashMap;

impl Sessions {
    /// Record a message the moment it is sent, before any session has picked it up.
    // @project-doc docs/interfaces/20261031-events.md#message_flow
    pub fn post_message<H: Holder + ?Sized>(
        &self,
        h: &H,
        from: Sender,
        to: &str,
        subtask: &str,
        text: &str,
        images: &[Value],
    ) -> Msg {
        let (id, e) = message_event(from.actor(), to, subtask, text, images);
        self.emit(h, e);
        Msg { id, text: text.to_string(), from }
    }

    /// `post_message` for what whoever dispatched a record (`from`) says to its main session: not the
    /// person's word (`By::Chat`, `By::Loop`). The record keeps `words` and what they are called; the
    /// agent also reads who says them (`HandedBy::as_read`).
    pub fn post_from_dispatcher<H: Holder + ?Sized>(&self, h: &H, from: HandedBy<'_>, words: &str) -> Msg {
        let (id, e) = from_dispatcher_event(from, words);
        self.emit(h, e);
        Msg { id, text: from.as_read(words, h.hub().lang), from: Sender::Dispatcher }
    }

    /// `post_from_dispatcher` in record `id`, which is not live: its next session takes it with the others
    /// that never reached it.
    pub fn record_from_dispatcher(&self, id: &str, from: HandedBy<'_>, words: &str) -> Result<()> {
        self.record(id, from_dispatcher_event(from, words).1).map(drop)
    }

    /// `post_message` for what came of work the chat `h` dispatched: its agent reads `text`, the
    /// person `back`.
    pub fn post_handed_back<H: Holder + ?Sized>(&self, h: &H, back: &HandedBack, text: &str) -> Msg {
        let (id, e) = handed_back_event(back, text);
        self.emit(h, e);
        Msg { id, text: text.to_string(), from: Sender::Dispatched }
    }

    /// `post_handed_back` into chat `id`, which is not live: its next session takes it with the others
    /// that never reached it.
    pub fn record_handed_back(&self, id: &str, back: &HandedBack, text: &str) -> Result<()> {
        self.record(id, handed_back_event(back, text).1).map(drop)
    }

    /// `post_message` for what tells a main session to go on with a turn that broke off
    /// (out of quota, or at a restart): `data.goOn`, since it asks nothing new of its agent.
    pub fn post_go_on<H: Holder + ?Sized>(&self, h: &H, text: &str) -> Msg {
        let (id, mut e) = message_event(Actor::Janus, "lead", "", text, &[]);
        if let Some(data) = &mut e.data {
            data["goOn"] = json!(true);
        }
        self.emit(h, e);
        Msg { id, text: text.to_string(), from: Sender::Janus }
    }

    /// `post_message` for what Janus tells the collaborator `to`, at `subtask`, of the work its own builds on.
    pub fn post_upstream<H: Holder + ?Sized>(&self, h: &H, to: &str, subtask: &str, text: &str, up: &Upstream) -> Msg {
        let (id, mut e) = message_event(Actor::Janus, to, subtask, text, &[]);
        if let Some(data) = &mut e.data {
            data["upstream"] = json!(up);
        }
        self.emit(h, e);
        Msg { id, text: text.to_string(), from: Sender::Janus }
    }

    /// Record a message for `to` in record `id`, which is not live: its next session takes it with
    /// the others that never reached it (`restore_notes`).
    pub fn record_message(&self, id: &str, from: Actor, to: &str, text: &str) -> Result<()> {
        self.record(id, message_event(from, to, "", text, &[]).1).map(drop)
    }

    /// `post_message` for the person's message (`Sessions::message`), with what its agent reads beside
    /// its words (`with`, see `ReadWith`). The conversation shows the message as written;
    /// `data.replaces` and `data.questions` (the open questions' keys) keep the rest, so a restart
    /// that brings it back as a note says the same of those still open.
    pub(crate) fn post_from_person<H: Holder + ?Sized>(
        &self,
        h: &H,
        to: &str,
        subtask: &str,
        text: &str,
        images: &[Value],
        with: ReadWith<'_>,
    ) -> Msg {
        let (id, mut e) = message_event(Actor::User, to, subtask, text, images);
        if let Some(d) = e.data.as_mut() {
            if let Some((taken, _)) = with.taken {
                d["replaces"] = json!(taken);
            }
            with.by.mark(d);
            if let Some(passed) = with.passed {
                d["passed"] = json!(passed);
            }
            if let Some(comments) = with.comments {
                d["comments"] = json!(comments);
            }
            if !with.questions.is_empty() {
                d["questions"] = json!(with.questions.iter().map(|q| &q.key).collect::<Vec<_>>());
            }
        }
        self.emit(h, e);
        let text = as_read(text, with.taken.map(|(_, said)| said), with.questions, h.hub().lang);
        Msg { id, text, from: Sender::User }
    }

    /// `message` to the lead of record `id`, which never had a session and keeps its files in `dirs`: its first one takes
    /// it with the others that never reached it.
    pub fn record_from_person(&self, id: &str, dirs: &janus_base::layout::RecordDirs, m: Said<'_>) -> Result<()> {
        let said = janus_base::text::message(m.text);
        if said.is_empty() && m.images.is_empty() {
            bail!("消息不能为空");
        }
        let images = janus_model::attachments::save(dirs, m.images)?;
        let text = janus_model::attachments::with_lines(&said, &images);
        let (_, mut e) = message_event(m.by.actor(), "lead", "", &text, &images);
        if let Some(data) = &mut e.data {
            m.by.mark(data);
            if let Some(passed) = m.passed {
                data["passed"] = json!(passed);
            }
        }
        self.record(id, e).map(drop)
    }

    /// How a sent message went in.
    pub fn route_message<H: Holder + ?Sized>(
        &self,
        h: &H,
        member: &str,
        subtask: &str,
        n: i64,
        id: &str,
        delivery: Delivery,
    ) {
        self.emit(h, routed_event(member, subtask, n, id, delivery));
    }

    /// The next turn's worth of what waited for the turn to end, in the order it was sent: a
    /// slash command on its own (an agent runs a command only as a whole prompt; joined to other
    /// words it reads it as words), or the messages up to the next command, joined, after the
    /// words handing the session back when those wait (`Control::resume`). The rest stays queued
    /// for the turns after it. Records that the messages went in (`message.delivered`), saying
    /// why in the words `why` gives for their count.
    pub fn take_queued<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
        why: impl FnOnce(usize) -> String,
    ) -> Batch {
        let command = ctl.queued.first().is_some_and(|m| janus_base::text::is_command(&m.text));
        let n = first_batch(&ctl.queued);
        let msgs: Vec<Msg> = ctl.queued.drain(..n).collect();
        if !msgs.is_empty() {
            let why = why(msgs.len());
            for ids in told_apart(&msgs) {
                self.emit(
                    h,
                    ev(EventKind::MessageDelivered, Actor::Janus, why.clone())
                        .to(Actor::of(ctx.member))
                        .scope(ctx.subtask, ctx.attempt)
                        .data(json!({ "ids": ids })),
                );
            }
        }
        let text = msgs.iter().map(|m| m.text.as_str()).collect::<Vec<_>>().join("\n\n");
        if command {
            return Batch::Command(text);
        }
        match ctl.resume.take() {
            Some(resume) if text.is_empty() => Batch::Resume(resume),
            Some(resume) => Batch::Resume(format!("{resume}\n\n{text}")),
            None => Batch::Messages(text),
        }
    }

    /// The new goal that stopped the turn (`Control::goal`) goes in now: on record as delivered,
    /// and its text is the next prompt.
    pub fn take_goal<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>, goal: Msg) -> String {
        self.emit(
            h,
            ev(EventKind::MessageDelivered, Actor::Janus, zh!("把新目标发给 {}", ctx.member))
                .to(Actor::of(ctx.member))
                .scope(ctx.subtask, ctx.attempt)
                .data(json!({ "ids": [goal.id] })),
        );
        goal.text
    }

    /// The person ends the subtask with the result so far while no turn is running (it holds the
    /// session, or the agent waits on a question): on record like ending a running turn, so the
    /// audit log and the lead's board show it.
    pub fn record_finish<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>) {
        let name = h.hub().member_name(ctx.member);
        self.emit(
            h,
            ev(EventKind::SessionInterrupted, Actor::User, zh!("以当前结果完成 {name} 的子任务"))
                .scope(ctx.subtask, ctx.attempt)
                .to(Actor::of(ctx.member))
                .data(json!({ "finish": true })),
        );
    }

    /// The person hands the session back (`Steer::HandBack`, or a new goal while they hold it,
    /// `new_goal`): the agent is in charge again, and on record, so a session reopened later is
    /// not held for them (`history::held_when_stopped`). What the agent missed meanwhile waits
    /// with the rest of the queue (`Holder::missed_while_held`).
    pub fn hand_back<H: Holder + ?Sized>(&self, h: &H, ctl: &mut Control, ctx: &Ctx<'_>, new_goal: bool) {
        ctl.set_hold(h, Hold::Agent);
        // What the person wrote for a turn of theirs goes with the rest of the queue now.
        ctl.queued.append(&mut ctl.word);
        let member = ctx.member;
        let text = match (ctx.subtask.is_some_and(|t| !t.is_empty()), new_goal) {
            (true, _) => zh!("交还托管：{} 继续自主完成子任务", h.hub().member_name(member)),
            (false, true) => "交还托管：负责人推进新目标".to_string(),
            (false, false) => "交还托管：负责人继续推进目标".to_string(),
        };
        self.emit(
            h,
            ev(EventKind::SessionHandedBack, Actor::User, text).scope(ctx.subtask, ctx.attempt).to(Actor::of(member)),
        );
        if let Some(m) = h.missed_while_held(ctx) {
            let (subtask, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
            self.route_message(h, member, subtask, n, &m.id, Delivery::Queued);
            ctl.queued.push(m);
        }
    }

    /// The person takes the session over: it waits for them once its turn ends, or now when it is
    /// between turns, which the event says (`betweenTurns`): letting go of it then ends no turn.
    pub(crate) fn take_over<H: Holder + ?Sized>(&self, h: &H, ctl: &mut Control, ctx: &Ctx<'_>, in_turn: bool) {
        ctl.set_hold(h, Hold::Person);
        let name = h.hub().member_name(ctx.member);
        let text = match in_turn {
            true => zh!("接管 {name} 的会话：这一轮结束后等你的消息"),
            false => zh!("接管 {name} 的会话：现在等你的消息"),
        };
        let e = ev(EventKind::SessionTakenOver, Actor::User, text)
            .scope(ctx.subtask, ctx.attempt)
            .to(Actor::of(ctx.member));
        self.emit(h, if in_turn { e } else { e.data(json!({ "betweenTurns": true })) });
    }

    /// The person holds the session and the turn has ended: wait for them. Their message is the
    /// next prompt; handing back resumes the agent with `resume`'s words (and what queued
    /// meanwhile); finishing ends the session with the result so far (`None`). Controls switch on
    /// the way. What a session opened again has not told the agent yet goes in either way.
    pub async fn wait_for_person<H: Holder + ?Sized>(
        &self,
        h: &H,
        session: &PromptSession<'_>,
        ctl: &mut Control,
        ctx: &Ctx<'_>,
        resume: HandingBack<'_>,
    ) -> Result<Option<String>> {
        let (member, subtask, n) = (ctx.member, ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        // What they wrote while the turn that ended still ran is their word: nothing to wait for.
        // A slash command among it goes as a turn of its own.
        if !ctl.word.is_empty() {
            let msgs: Vec<Msg> = ctl.word.drain(..first_batch(&ctl.word)).collect();
            let ids: Vec<&str> = msgs.iter().map(|m| m.id.as_str()).collect();
            self.emit(
                h,
                ev(EventKind::MessageDelivered, Actor::Janus, zh!("这一轮结束，把你接管时写的消息发给 {member}"))
                    .to(Actor::of(member))
                    .scope(ctx.subtask, ctx.attempt)
                    .data(json!({ "ids": ids })),
            );
            let text = msgs.iter().map(|m| m.text.as_str()).collect::<Vec<_>>().join("\n\n");
            return Ok(Some(resume.with(text)));
        }
        // A turn of theirs started a new watch: the silence from here on is the person's again.
        ctl.set_hold(h, Hold::Person);
        self.emit(
            h,
            status_ev(member, MemberStatus::WaitingForInput, StatusNote::TurnOverTakenOver, 0)
                .scope(ctx.subtask, ctx.attempt),
        );
        loop {
            match ctl.rx.recv().await {
                None => return Err(Cancelled.into()),
                // The person's word is the next prompt. A slash command goes alone, as it would
                // from the queue.
                Some(Steer::Message(m)) if m.from == Sender::User => {
                    self.route_message(h, member, subtask, n, &m.id, Delivery::Prompt);
                    if janus_base::text::is_command(&m.text) {
                        resume.queue_left(ctl);
                        return Ok(Some(m.text));
                    }
                    return Ok(Some(resume.with(m.text)));
                }
                // A new goal is the next prompt too, and hands the session back: the agent
                // carries it on by itself. It takes the place of one still waiting, as in a turn.
                Some(Steer::Goal(m)) => {
                    self.hand_back(h, ctl, ctx, true);
                    ctl.goal = None;
                    self.route_message(h, member, subtask, n, &m.id, Delivery::Prompt);
                    resume.after_goal(h, ctl);
                    return Ok(Some(m.text));
                }
                // The lead's word, or Janus's, while the person holds the session waits for the
                // release, as it does in a turn they hold (`Control::wait_for_turn`).
                Some(Steer::Redirect(m) | Steer::Message(m)) => {
                    self.route_message(h, member, subtask, n, &m.id, Delivery::Queued);
                    ctl.queued.push(m);
                }
                Some(Steer::HandBack) => {
                    // A new goal set while the person held the session goes first, on its own.
                    let goal = ctl.goal.take();
                    self.hand_back(h, ctl, ctx, goal.is_some());
                    if let Some(g) = goal {
                        resume.after_goal(h, ctl);
                        return Ok(Some(self.take_goal(h, ctx, g)));
                    }
                    // The words handing it back go in with the messages queued meanwhile, after
                    // any slash command queued ahead of them has run as a turn of its own.
                    ctl.resume = Some(resume.words().to_string());
                    let next = self.take_queued(h, ctl, ctx, |n| zh!("交还托管，把排队的 {n} 条消息发给 {member}"));
                    return Ok(Some(next.into_text()));
                }
                Some(Steer::Finish) => {
                    ctl.set_hold(h, Hold::Finish);
                    self.record_finish(h, ctx);
                    return Ok(None);
                }
                Some(Steer::Control(c)) => self.apply_control(h, session.conn, session.sid, c, ctx).await,
                Some(Steer::Retract(id)) => self.retract_between_turns(h, ctl, ctx, &id),
                Some(Steer::StopBackground(id)) => {
                    self.stop_background(h, session.conn, session.sid, &id, ctx).await;
                }
                // Queued before they took over: sent now, it is their word.
                Some(Steer::Waiting(w)) => {
                    if let Some(m) = self.take_waiting(h, ctl, ctx, w) {
                        self.route_message(h, member, subtask, n, &m.id, Delivery::Prompt);
                        return Ok(Some(match janus_base::text::is_command(&m.text) {
                            true => m.text,
                            false => resume.with(m.text),
                        }));
                    }
                }
                // The person holds this session: it is not idle.
                Some(Steer::TakeOver | Steer::Interrupt(_) | Steer::Park(_)) => {}
            }
        }
    }

    /// Take message `id` out of the queue of messages waiting for the turn to end; false when it
    /// is not there (the agent has it).
    pub(crate) fn unqueue<H: Holder + ?Sized>(&self, h: &H, c: &mut Control, ctx: &Ctx<'_>, id: &str) -> bool {
        let Some(waiting) = [&mut c.queued, &mut c.word].into_iter().find(|q| q.iter().any(|m| m.id == id)) else {
            return false;
        };
        waiting.retain(|m| m.id != id);
        self.retracted(h, ctx.member, ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0), Taken::unread(id));
        let owed = c.owed_by.take_if(|(by, _)| by == id).map(|(_, owed)| owed);
        if let Some(owed) = owed.or_else(|| self.owed_after(h, id)) {
            c.owe(owed);
        }
        true
    }

    /// The person takes back a message while no turn runs: one still queued leaves the queue;
    /// the agent read the rest, and the person's next message says to go by that one instead.
    pub fn retract_between_turns<H: Holder + ?Sized>(&self, h: &H, c: &mut Control, ctx: &Ctx<'_>, id: &str) {
        if !self.unqueue(h, c, ctx, id) {
            let taken = Taken { id, read: true, stopped: false };
            self.retracted(h, ctx.member, ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0), taken);
            c.owed = self.owed_after(h, id);
        }
    }

    /// What the person took back of a main session that ended before it came to it: on record, as it would be.
    pub(crate) fn retract_left<H: Holder + ?Sized>(&self, h: &H, c: &mut Control) {
        let ctx = Ctx { member: "lead", subtask: None, attempt: None, goal: None };
        while let Ok(cmd) = c.rx.try_recv() {
            match cmd {
                Steer::Message(m) | Steer::Goal(m) => c.queued.push(m),
                Steer::Retract(id) => self.retract_between_turns(h, c, &ctx, &id),
                // Sent now, it is told that the session just ended.
                Steer::Waiting(w) if w.takes_out() => drop(self.take_waiting(h, c, &ctx, w)),
                _ => {}
            }
        }
    }

    /// On record: the person took back a message to `agent` in its session (`subtask`, attempt `n`).
    pub fn retracted<H: Holder + ?Sized>(&self, h: &H, member: &str, subtask: &str, n: i64, taken: Taken<'_>) {
        let name = h.hub().member_name(member);
        self.emit(h, retracted_event(member, &name, subtask, n, taken));
    }

    /// Leave message `m` for `member` to read with what it is told next, without opening a turn for
    /// it: the next message to an open session takes it along, a session opened later starts with it.
    pub fn leave_note<H: Holder + ?Sized>(&self, h: &H, member: &str, m: Msg) {
        let id = m.id.clone();
        h.hub().st.lock().unwrap().notes.entry(member.to_string()).or_default().push(Note::new(m, ""));
        self.route_message(h, member, "", 0, &id, Delivery::Next);
    }

    /// Take the notes left for `member` that `pick` chooses for the session about to be told; the
    /// rest stay for its other ones.
    pub fn take_notes<H: Holder + ?Sized>(&self, h: &H, member: &str, pick: impl Fn(&Note) -> bool) -> String {
        let notes = self.pick_notes(h, member, pick);
        self.notes_delivered(h, member, &notes);
        notes_text(&notes, h.hub().lang)
    }

    /// The notes left for the lead, without taking them: a session that has to know them before
    /// it starts (Codex's system layer is in its environment) takes them once it is open. The
    /// person's new goals among them come apart (`Peeked::goals`): the last one still there goes
    /// as a prompt of its own, never inside the notes' text, and replaces the earlier ones, as in a turn.
    pub fn peek_notes<H: Holder + ?Sized>(&self, h: &H, member: &str) -> Peeked {
        let is_goal = |m: &Msg| m.from == Sender::User && janus_model::session::goal_settle::starts_goal(&m.text);
        let (mut goals, mut words) = (vec![], vec![]);
        for n in h.hub().st.lock().unwrap().notes.get_mut(member).into_iter().flatten() {
            n.peeked = !is_goal(&n.msg);
            if n.peeked { &mut words } else { &mut goals }.push(n.msg.clone());
        }
        Peeked { text: notes_text(&words, h.hub().lang), ids: words.iter().map(|m| m.id.clone()).collect(), goals }
    }

    /// Take the notes left for `member` that `pick` chooses into the queue of a session the person
    /// holds: they go in, recorded as delivered, once the person hands it back.
    pub fn queue_notes<H: Holder + ?Sized>(
        &self,
        h: &H,
        member: &str,
        pick: impl Fn(&Note) -> bool,
        ctl: &mut Control,
    ) {
        let notes = self.pick_notes(h, member, pick);
        ctl.queued.extend(notes);
    }

    /// Take the notes `peek_notes` saw; any left since go to the session once it is open
    /// (`pass_on_late_notes`).
    pub fn take_peeked_notes<H: Holder + ?Sized>(&self, h: &H, member: &str, ids: &[String]) {
        let taken = self.pick_notes(h, member, |n| ids.contains(&n.msg.id));
        self.notes_delivered(h, member, &taken);
    }

    /// The messages left for `member` after `peek_notes` looked, while its session `key` was
    /// starting: they go to that session now open as they would had they come just after it
    /// opened, a new goal as a new goal.
    pub fn pass_on_late_notes<H: Holder + ?Sized>(&self, h: &H, member: &str, key: &SessionKey) {
        let mut st = h.hub().st.lock().unwrap();
        let Some(tx) = st.sessions.get(key).map(|s| s.steer.clone()) else { return };
        for n in st.notes.remove(member).unwrap_or_default() {
            let goal = n.msg.from == Sender::User && janus_model::session::goal_settle::starts_goal(&n.msg.text);
            let _ = tx.send(if goal { Steer::Goal(n.msg) } else { Steer::Message(n.msg) });
        }
    }

    /// Take a new goal left as a note back out, to go to the agent as a new goal does while its
    /// session is open (`Steer::Goal`), recorded as delivered there. `None` once it is gone (taken back).
    pub fn unleave_goal<H: Holder + ?Sized>(&self, h: &H, member: &str, id: &str) -> Option<Msg> {
        self.pick_notes(h, member, |n| n.msg.id == id).pop()
    }

    /// Take the notes left for `agent` that `pick` chooses out of the queue; the rest stay.
    fn pick_notes<H: Holder + ?Sized>(&self, h: &H, member: &str, pick: impl Fn(&Note) -> bool) -> Vec<Msg> {
        let mut st = h.hub().st.lock().unwrap();
        let Some(kept) = st.notes.get_mut(member) else { return vec![] };
        let (taken, left): (Vec<Note>, Vec<Note>) = std::mem::take(kept).into_iter().partition(|n| pick(n));
        *kept = left;
        if kept.is_empty() {
            st.notes.remove(member);
        }
        taken.into_iter().map(|n| n.msg).collect()
    }

    fn notes_delivered<H: Holder + ?Sized>(&self, h: &H, member: &str, notes: &[Msg]) {
        if notes.is_empty() {
            return;
        }
        for ids in told_apart(notes) {
            self.emit(
                h,
                ev(
                    EventKind::MessageDelivered,
                    Actor::Janus,
                    zh!("把你留给 {member} 的 {} 条消息带进这次会话", notes.len()),
                )
                .to(Actor::of(member))
                .data(json!({ "ids": ids })),
            );
        }
    }
}

/// The ids of `msgs`, delivered together, as their events say it: each piece of dispatched work
/// that came back, and each word of Janus's own, is one of its own, since the conversation shows each as a row.
fn told_apart(msgs: &[Msg]) -> Vec<Vec<&str>> {
    let alone = |m: &Msg| matches!(m.from, Sender::Dispatched | Sender::Janus);
    msgs.chunk_by(|a, b| !alone(a) && !alone(b))
        .map(|together| together.iter().map(|m| m.id.as_str()).collect())
        .collect()
}

/// What the agent hears when the person it waited for lets it go on (`wait_for_person`).
pub enum HandingBack<'a> {
    /// The words handing the session back: the agent knows everything else already.
    Words(&'a str),
    /// The session was opened again while the person held it (Janus restarted, or it broke off),
    /// and the agent has not been told yet what happened meanwhile, `told`, which ends with the
    /// messages left for it, `left`. Whatever the person does first, those messages reach it: the
    /// whole goes in ahead of the person's words, or is the words handing the session back; a new
    /// goal, a slash command that goes alone, is followed by the messages only (where things
    /// stood is out of date by then), the way a message reaches a running turn.
    Restored { told: &'a str, left: &'a str },
}

impl HandingBack<'_> {
    /// The words handing the session back.
    fn words(&self) -> &str {
        match self {
            HandingBack::Words(w) => w,
            HandingBack::Restored { told, .. } => told,
        }
    }

    /// The person's words, after what the agent has not been told yet.
    fn with(&self, said: String) -> String {
        match self {
            HandingBack::Words(_) => said,
            HandingBack::Restored { told, .. } => format!("{told}\n\n{said}"),
        }
    }

    /// A new goal goes in first, on its own. The messages left for a session opened again go to
    /// its turn as a message from Janus: steered into it, or queued until it ends.
    fn after_goal<H: Holder + ?Sized>(&self, h: &H, ctl: &Control) {
        let Some(msg) = self.left() else { return };
        let tx = h.hub().st.lock().unwrap().sessions.get(&ctl.owner.session).map(|s| s.steer.clone());
        if let Some(tx) = tx {
            let _ = tx.send(Steer::Message(msg));
        }
    }

    /// The person's slash command goes in first, on its own, and they still hold the session:
    /// the messages left for a session opened again wait for the hand-back with the rest.
    fn queue_left(&self, ctl: &mut Control) {
        ctl.queued.extend(self.left());
    }

    /// The messages left for a session opened again, as one message from Janus.
    fn left(&self) -> Option<Msg> {
        let HandingBack::Restored { left, .. } = self else { return None };
        (!left.is_empty()).then(|| Msg {
            id: janus_base::util::new_id("notice"),
            text: left.to_string(),
            from: Sender::Janus,
        })
    }
}

/// One turn's worth of what waited for the running turn to end (`take_queued`).
#[derive(Debug, PartialEq)]
pub enum Batch {
    /// A slash command, as a prompt of its own.
    Command(String),
    /// Messages, joined.
    Messages(String),
    /// The words handing the session back to the agent, with the messages queued after them.
    Resume(String),
}

impl Batch {
    pub fn into_text(self) -> String {
        match self {
            Batch::Command(t) | Batch::Messages(t) | Batch::Resume(t) => t,
        }
    }
}

/// `message.routed`: message `id` to `agent`'s session (`subtask`, attempt `n`) went in as `delivery`.
pub(crate) fn routed_event(member: &str, subtask: &str, n: i64, id: &str, delivery: Delivery) -> Ev {
    let mut e = ev(EventKind::MessageRouted, Actor::Janus, delivery.label())
        .to(Actor::of(member))
        .data(json!({ "id": id, "delivery": delivery.as_str() }));
    if !subtask.is_empty() {
        e = e.subtask(subtask);
        if n > 0 {
            e = e.attempt(n);
        }
    }
    e
}

/// `message.routed`: the lead's session is to begin a turn with message `id` once it opens (`turn`), unlike with a
/// note, which waits to be read with something else (`leave_note`).
pub(crate) fn opens_with_event(id: &str) -> Ev {
    let mut e = routed_event("lead", "", 0, id, Delivery::Next);
    e.data.get_or_insert_default()["turn"] = json!(true);
    e
}

/// What `from` says in a record it dispatched as an event of that record, and its id.
pub(crate) fn from_dispatcher_event(from: HandedBy<'_>, words: &str) -> (String, Ev) {
    let (id, mut e) = message_event(Actor::Janus, "lead", "", words, &[]);
    let data = e.data.get_or_insert_default();
    let (by, name) = from.parts();
    by.mark(data);
    data["byName"] = json!(name);
    (id, e)
}

/// Who dispatched a record and says something there, by what they are called.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HandedBy<'a> {
    /// The project hub of a chat.
    Chat(&'a str),
    /// A Loop.
    Loop(&'a str),
}

impl<'a> HandedBy<'a> {
    /// `by`, called `name`, when it is one that dispatches.
    pub fn new(by: By, name: &'a str) -> Option<Self> {
        match by {
            By::Chat => Some(HandedBy::Chat(name)),
            By::Loop => Some(HandedBy::Loop(name)),
            By::Person | By::Steward | By::Page | By::Lead => None,
        }
    }

    /// Who said the `user.message` with `data`, when it was one that dispatches.
    pub fn of(data: &'a Value) -> Option<Self> {
        let by = data["by"].as_str().and_then(By::parse)?;
        HandedBy::new(by, data["byName"].as_str().unwrap_or_default())
    }

    /// They as who stopped the record they dispatched, and why.
    pub fn stops(self, reason: Option<String>) -> Stopper {
        let (by, name) = match self {
            HandedBy::Chat(name) => (StoppedBy::Chat, name),
            HandedBy::Loop(name) => (StoppedBy::Loop, name),
        };
        Stopper { by, by_name: name.into(), reason }
    }

    fn parts(self) -> (By, &'a str) {
        match self {
            HandedBy::Chat(name) => (By::Chat, name),
            HandedBy::Loop(name) => (By::Loop, name),
        }
    }

    /// What an agent calls them, in the middle of a sentence.
    pub fn named(self, lang: Lang) -> String {
        match self {
            HandedBy::Chat(name) => project_hub_called(name, lang),
            HandedBy::Loop(name) => tr!(lang, "项目的值班「{name}」", "the project's Loop “{name}”"),
        }
    }

    /// `words` as the record's agent reads them: the person sees who says them beside the words, not in
    /// them.
    pub(crate) fn as_read(self, words: &str, lang: Lang) -> String {
        let (who, note, words) = (self.named(lang), quoted_note(lang), quoted(words));
        tr!(lang, "（来自{who}，不是用户本人。{note}）\n{words}", "(From {who}, not the user. {note})\n{words}")
    }
}

/// How a chat that a restart cut off goes on by itself with what came back of the work it dispatched. What it
/// had yet to read goes in as its session opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoesOn {
    /// It was going over some of it: it is told to go on with that (`Sessions::post_go_on`).
    pub halfway: bool,
    /// It was also doing something else, for the person or at Janus's word to go on: that waits for them.
    pub leaves: bool,
}

/// Whether a chat cut off by a restart after `events`, its whole log until then, goes on by itself: only when
/// what came back was the last it was told, and is not through. What it was doing for the person waits for them.
pub fn goes_on_with(events: &[Event]) -> Option<GoesOn> {
    let mut heard = Heard::default();
    events.iter().for_each(|e| heard.follow(e));
    heard.goes_on()
}

/// What a message to a chat is, to `Heard`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Told {
    /// What came back of work it dispatched.
    Back,
    /// A note of Janus's own, read with whatever comes next.
    Note,
    /// What the person or whoever dispatched it says, or Janus's word to go on in its place.
    Words,
}

/// A message to a chat, and whether it reached its agent (`history::reached_agent`).
struct Message {
    of: Told,
    joined: bool,
    delivered: bool,
}

/// What a chat was told and has yet to get through, as its log leaves it (`goes_on_with`).
#[derive(Default)]
struct Heard<'a> {
    /// Every message not taken back, by its id.
    told: HashMap<&'a str, Message>,
    /// Those of `told` that are no notes, the last one last.
    asked: Vec<&'a str>,
    /// Those of `told` that the turn under way read.
    turn: Vec<&'a str>,
    /// Its prompt went in: the next one begins another turn.
    prompted: bool,
    quota: Vec<RanOut>,
}

impl<'a> Heard<'a> {
    fn follow(&mut self, e: &'a Event) {
        quota::follow(&mut self.quota, e);
        let d = e.data.as_ref().unwrap_or(&Value::Null);
        let id = d["id"].as_str().unwrap_or_default();
        match e.kind() {
            EventKind::UserMessage => {
                let go_on = d["goOn"] == true;
                // It stands for what broke off, and is given once.
                if go_on {
                    self.turn.clear();
                }
                let of = if d["handed"].is_object() {
                    Told::Back
                } else if go_on || e.actor() == Actor::User || HandedBy::of(d).is_some() {
                    Told::Words
                } else {
                    Told::Note
                };
                self.told.insert(id, Message { of, joined: false, delivered: false });
                if of != Told::Note {
                    self.asked.push(id);
                }
            }
            EventKind::MessageRetracted => {
                self.told.remove(id);
                self.turn.retain(|m| *m != id);
                while self.asked.last().is_some_and(|m| !self.told.contains_key(m)) {
                    self.asked.pop();
                }
            }
            EventKind::MessageRouted => {
                let delivery = d["delivery"].as_str().and_then(Delivery::parse);
                if let Some(m) = self.told.get_mut(id) {
                    m.joined = delivery.is_some_and(Delivery::reached_turn);
                }
                match delivery {
                    Some(Delivery::Steer) => self.read(id),
                    Some(Delivery::Prompt) => {
                        self.next_turn();
                        self.read(id);
                    }
                    _ => {}
                }
            }
            EventKind::MessageDelivered => {
                // One steered in was routed so already.
                let begins = d["applied"] != true;
                if begins {
                    self.next_turn();
                }
                for id in d["ids"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    if let Some(m) = self.told.get_mut(id) {
                        m.delivered = true;
                    }
                    if begins {
                        self.read(id);
                    }
                }
            }
            EventKind::SessionPrompt if PromptChannel::of(d).is_some_and(PromptChannel::opens_turn) => {
                self.next_turn();
                self.prompted = true;
            }
            EventKind::MemberStatus if d["status"] == MemberStatus::WaitingForInput.as_str() => self.over(),
            EventKind::SessionInterrupted | EventKind::RunFailed | EventKind::RunCancelled => self.over(),
            // What it goes on with is still not through.
            EventKind::RunInterrupted => {
                let goes_on = self.goes_on().is_some();
                self.turn.retain(|m| goes_on && self.told[m].of == Told::Back);
                self.prompted = false;
            }
            _ => {}
        }
    }

    fn read(&mut self, id: &'a str) {
        if self.told.contains_key(id) {
            self.turn.push(id);
        }
    }

    /// Something that begins a turn: the one whose prompt went in is over.
    fn next_turn(&mut self) {
        if self.prompted {
            self.over();
        }
    }

    fn over(&mut self) {
        self.turn.clear();
        self.prompted = false;
    }

    /// How it goes on by itself, should a restart cut it off here.
    fn goes_on(&self) -> Option<GoesOn> {
        let last = self.asked.last()?;
        let m = self.told.get(last).filter(|m| m.of == Told::Back)?;
        let through = (m.joined || m.delivered) && !self.turn.contains(last);
        if through || !self.quota.is_empty() {
            return None;
        }
        let reads = |what: Told| self.turn.iter().any(|m| self.told[m].of == what);
        let halfway = reads(Told::Back);
        // A note on its own began a turn that nothing else goes on with.
        Some(GoesOn { halfway, leaves: reads(Told::Words) || (!halfway && reads(Told::Note)) })
    }
}

/// What came of dispatched work as an event of the chat that dispatched it, and its id.
fn handed_back_event(back: &HandedBack, text: &str) -> (String, Ev) {
    let (id, mut e) = message_event(Actor::Janus, "lead", "", text, &[]);
    e.data.get_or_insert_default()["handed"] = json!(back);
    // The log's own line is the person's to read (`HandedBack`), not what its agent is told.
    e.text = clip(&format!("「{}」（{}）：{}", back.title, back.who, back.said), 80);
    (id, e)
}

/// `user.message` for a message as it is sent, and its id.
fn message_event(actor: Actor, to: &str, subtask: &str, text: &str, images: &[Value]) -> (String, Ev) {
    let id = janus_base::util::new_id("m");
    let mut data = json!({ "id": id, "text": text, "delivery": Delivery::Pending });
    if !images.is_empty() {
        data["images"] = json!(images);
    }
    let label = if images.is_empty() {
        clip(text, 80)
    } else {
        format!("{}（附 {} 张图片）", clip(text.lines().next().unwrap_or(""), 60), images.len())
    };
    let mut e = ev(EventKind::UserMessage, actor, label).to(Actor::of(to)).data(data);
    if !subtask.is_empty() {
        e = e.subtask(subtask);
    }
    (id, e)
}

/// A message the person took back: whether its agent had read it, and whether that stopped the
/// agent's running turn.
pub struct Taken<'a> {
    pub id: &'a str,
    pub read: bool,
    pub stopped: bool,
}

impl<'a> Taken<'a> {
    pub(crate) fn unread(id: &'a str) -> Self {
        Taken { id, read: false, stopped: false }
    }
}

/// `message.retracted`: the person took back a message to `agent` (called `name`).
pub(crate) fn retracted_event(member: &str, name: &str, subtask: &str, n: i64, taken: Taken<'_>) -> Ev {
    let Taken { id, read, stopped } = taken;
    let text = match (read, stopped) {
        (false, _) => zh!("撤回了还没送到 {name} 的消息"),
        (true, true) => zh!("撤回了 {name} 已读到的消息，停下这一轮"),
        (true, false) => zh!("撤回了 {name} 已读到的消息"),
    };
    let mut e = ev(EventKind::MessageRetracted, Actor::User, text)
        .to(Actor::of(member))
        .data(json!({ "id": id, "read": read, "stopped": stopped }));
    if !subtask.is_empty() {
        e = e.subtask(subtask);
        if n > 0 {
            e = e.attempt(n);
        }
    }
    e
}

/// A question the agent handed the person that is still open.
pub(crate) struct OpenQuestion {
    pub key: String,
    /// Its number in the record, as the agent is told it (`#4`).
    pub named: String,
    pub asks: String,
}

/// What the agent reads beside the person's message (`as_read`).
pub(crate) struct ReadWith<'a> {
    /// The message the person took back that the agent had read: its id and text.
    pub taken: Option<(&'a str, &'a str)>,
    /// The questions the agent handed the person that are still open (`Sessions::open_questions`).
    pub questions: &'a [OpenQuestion],
    pub by: By,
    pub passed: Option<&'a Passed>,
    pub comments: Option<&'a Carried>,
}

/// The person's message `text` as its agent reads it: after the one they took back that the agent
/// had read (`taken`), it goes by this one instead (`after_retract`); the questions the agent
/// handed them that are still open (`questions`) follow it (`open_questions`).
pub(crate) fn as_read(
    text: &str,
    taken: Option<&str>,
    questions: &[OpenQuestion],
    lang: janus_base::lang::Lang,
) -> String {
    let before = taken.map(|t| after_retract(t, lang)).unwrap_or_default();
    format!("{before}{text}{}", open_questions(questions, lang))
}

/// What goes before the person's next message to an agent that read the one they took back
/// (`taken`): to go by the new one instead.
pub(crate) fn after_retract(taken: &str, lang: janus_base::lang::Lang) -> String {
    let taken = clip(&visible_text(taken), 300);
    janus_base::tr!(
        lang,
        "（我撤回了上一条消息，不要再按它做：「{taken}」。以下面这条为准。）\n\n",
        "(I took back my previous message; do not act on it any more: \"{taken}\". Go by this one instead.)\n\n"
    )
}

/// What goes after the person's message to the agent while questions it handed them are open
/// (`questions`, each number and what it asks): it withdraws those the message answers. Nothing when
/// none is open.
fn open_questions(questions: &[OpenQuestion], lang: janus_base::lang::Lang) -> String {
    if questions.is_empty() {
        return String::new();
    }
    let sep = lang.pick("：", ": ");
    let list: String = questions.iter().map(|q| format!("\n- {}{sep}{}", q.named, clip(&q.asks, 200))).collect();
    janus_base::tr!(
        lang,
        "\n\n（你交给用户、还在等回答的问题：{list}\n这条消息答到的，用 settle_questions 按编号撤回。）",
        "\n\n(Questions you handed the user that still wait for an answer:{list}\nWithdraw those this message answers with settle_questions, by number.)"
    )
}

/// How many of the messages waiting for an agent go in its next prompt: a slash command alone,
/// as typed (the agent runs it only as a prompt of its own), otherwise the words up to the next one.
pub(crate) fn first_batch(msgs: &[Msg]) -> usize {
    match msgs.first() {
        Some(m) if janus_base::text::is_command(&m.text) => 1,
        _ => msgs.iter().take_while(|m| !janus_base::text::is_command(&m.text)).count(),
    }
}

/// The notes left for the lead before its session opens (`Sessions::peek_notes`).
pub struct Peeked {
    /// The notes but new goals, under a heading for each sender.
    pub text: String,
    /// The notes taken as delivered once the session is open: all but `goals`.
    pub ids: Vec<String>,
    /// The person's new goals, oldest first.
    pub goals: Vec<Msg>,
}

/// The notes an agent finds when its session starts, under a heading for each sender: only the
/// person's are given priority (TA-22).
fn notes_text(notes: &[Msg], lang: janus_base::lang::Lang) -> String {
    let mut p = String::new();
    for &from in Sender::ALL {
        // The lead's own words, marked as another agent's.
        let line = |n: &Msg| if from == Sender::Lead { quoted(&n.text) } else { format!("- {}", n.text) };
        let lines: Vec<String> = notes.iter().filter(|n| n.from == from).map(line).collect();
        if lines.is_empty() {
            continue;
        }
        let lines = lines.join("\n");
        p.push_str(&match from {
            Sender::User => janus_base::tr!(
                lang,
                "\n\n用户补充的信息，优先考虑：\n{lines}",
                "\n\nAdditional information from the user. Give it priority:\n{lines}"
            ),
            Sender::Lead => {
                janus_base::tr!(lang, "\n\n负责人的留言：\n{lines}", "\n\nNotes from the lead:\n{lines}")
            }
            Sender::Janus | Sender::Dispatched | Sender::Dispatcher => {
                janus_base::tr!(lang, "\n\nJanus 的通知：\n{lines}", "\n\nNotices from Janus:\n{lines}")
            }
        });
    }
    p
}

/// A message's text without the lines that name its attached images.
pub fn visible_text(t: &str) -> String {
    let image_line = |l: &str| {
        l.strip_prefix("[Image ")
            .and_then(|rest| rest.split_once("] "))
            .is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    let lines: Vec<&str> = t.split('\n').collect();
    let kept: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| {
            let l = line.trim_matches(' ');
            !image_line(l) && l != "Attached images:" && l != "Review the user's attached images:"
        })
        .collect();
    if kept.len() == lines.len() {
        return t.to_string();
    }
    kept.join("\n").trim().to_string()
}
