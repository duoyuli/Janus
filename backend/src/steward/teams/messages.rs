//! What a team's run the steward dispatched does that the person hears of: a question passed to
//! them, an approval or a form waiting, a delivery, a failure, a stop, a lead with no sign of work,
//! a long wait on the queue or for an agent seat, Janus pausing the run; what a chat it started said when a turn ended,
//! until the person takes the chat over; and, while the person wants to hear of them
//! (`Settings::other_runs`), the same of the other goal runs of every team but their deliveries
//! and stops. Janus writes each into the steward's conversation from the events, in words of
//! its own, without the model; a run asked for from WeChat, and the other runs while WeChat is
//! connected, have them sent there too (`wechat::brief`). Each event is noted once, and numbered,
//! so the person can answer a question, an approval or a form by its number, in their own words
//! (`answer_run`).

use crate::app::App;
use crate::base::lang::{Lang, tr};
use crate::base::text::{clip, one_line};
use crate::base::util::{new_id, now_ms};
use crate::engine::record::Actor;
use crate::engine::record::events::EventKind;
use crate::engine::session::status::StatusNote;
use crate::engine::view::{PendingFact, PendingKind, goal_title, row_title, text, texts};
use crate::steward::store::activity::PassedTo;
use crate::steward::store::teams::{Dispatch, DispatchTo, TeamMessage, TeamMessageKind};
use crate::steward::store::wechat::WechatDelivery;
use crate::steward::store::{Message, MessageKind, Via};
use crate::store::db::Event;
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::broadcast::error::RecvError;

/// The events of a run the person hears of.
const RUN_KINDS: &[EventKind] = &[
    EventKind::QuestionEscalated,
    EventKind::ApprovalRequested,
    EventKind::InputRequested,
    EventKind::RunDelivered,
    EventKind::RunFailed,
    EventKind::RunCancelled,
    EventKind::LeadStalled,
    EventKind::RunQueueWaited,
    EventKind::MemberSeatWaited,
    EventKind::RunPaused,
];
/// Of a chat the steward started, only a turn ending (`member.status`).
const CHAT_KINDS: &[EventKind] = &[EventKind::MemberStatus];
/// Of any other goal run, what it asks, its failure, and what holds it up.
const OTHER_KINDS: &[EventKind] = &[
    EventKind::QuestionEscalated,
    EventKind::ApprovalRequested,
    EventKind::InputRequested,
    EventKind::RunFailed,
    EventKind::LeadStalled,
    EventKind::RunQueueWaited,
    EventKind::MemberSeatWaited,
    EventKind::RunPaused,
];

/// How far back the runs are looked over again when events went by unseen.
const CATCH_UP_DAYS: i64 = 7;

/// Whose run an event noted in the conversation is of.
enum Noted {
    /// A run the steward dispatched to a team it may still draft for, or a chat it started: all
    /// it does that the person hears of.
    Dispatched(Box<Dispatch>),
    /// Any other goal run, while the person wants to hear of them: what it asks, its failure and
    /// what holds it up. Its team's name, and whether the steward may answer for it there.
    Other { team: String, open: bool },
}

impl Noted {
    /// The kinds of message written for it.
    fn writes(&self, kind: TeamMessageKind) -> bool {
        match self {
            Noted::Dispatched(_) => true,
            Noted::Other { .. } => other_writes(kind),
        }
    }
}

/// Whether a message of `kind` is written for a goal run the steward did not dispatch: what it
/// asks, its failure and what holds it up.
fn other_writes(kind: TeamMessageKind) -> bool {
    use TeamMessageKind::*;
    matches!(kind, Question | Approval | Input | Failed | Quiet | Queued | SeatWait | Paused)
}

/// What holds a run up that the person is told of, and the open item it is while it lasts.
fn holdup(kind: TeamMessageKind) -> Option<PendingKind> {
    match kind {
        TeamMessageKind::Quiet => Some(PendingKind::LeadStall),
        TeamMessageKind::Queued => Some(PendingKind::QueueWait),
        TeamMessageKind::SeatWait => Some(PendingKind::SeatWait),
        TeamMessageKind::Paused => Some(PendingKind::RunPaused),
        _ => None,
    }
}

fn message_kind(e: &Event) -> Option<TeamMessageKind> {
    Some(match e.kind() {
        EventKind::QuestionEscalated => TeamMessageKind::Question,
        EventKind::ApprovalRequested => TeamMessageKind::Approval,
        EventKind::InputRequested => TeamMessageKind::Input,
        EventKind::RunDelivered => TeamMessageKind::Delivered,
        EventKind::RunFailed => TeamMessageKind::Failed,
        EventKind::RunCancelled => TeamMessageKind::Stopped,
        EventKind::MemberStatus if turn_ended(e) => TeamMessageKind::Replied,
        // A wait over, or a lead moving again, is not told: its entry just goes.
        EventKind::LeadStalled if !resolved(e) => TeamMessageKind::Quiet,
        EventKind::RunQueueWaited => TeamMessageKind::Queued,
        EventKind::MemberSeatWaited if !resolved(e) => TeamMessageKind::SeatWait,
        // Only Janus's own pause: the person's they know of.
        EventKind::RunPaused if e.actor() == Actor::Janus => TeamMessageKind::Paused,
        _ => return None,
    })
}

/// Whether event `e` says what it reported is over (`resolved`).
fn resolved(e: &Event) -> bool {
    e.data.as_ref().is_some_and(|d| d["resolved"] == true)
}

/// Whether `member.status` event `e` is a lead's turn ending (a chat's agent being one).
fn turn_ended(e: &Event) -> bool {
    e.subtask.is_none()
        && e.data.as_ref().and_then(|d| d["note"].as_str()).and_then(StatusNote::parse) == Some(StatusNote::TurnOver)
}

/// The letter a choice goes by, as the person answers with it: A, B, …
pub(in crate::steward) fn letter(i: usize) -> char {
    char::from(b'A' + (i % 26) as u8)
}

/// Choices as lines, each with its letter.
pub(in crate::steward) fn lettered(choices: &[String]) -> Vec<String> {
    choices.iter().enumerate().map(|(i, c)| format!("{}. {c}", letter(i))).collect()
}

/// What the person may pick for an open ask, in their words: a question's options, an approval's
/// (with what "always" does, or why it cannot be picked); none for a form.
pub(in crate::steward) fn choices(o: &PendingFact, l: Lang) -> Vec<String> {
    match o.kind {
        PendingKind::Approval => o
            .actions
            .iter()
            .map(|a| match a.kind.and_then(|k| k.always_note(l)) {
                _ if a.disabled => tr!(l, "{}（不能选：{}）", "{} (not available: {})", a.label, a.help),
                None => a.label.clone(),
                Some(note) => tr!(l, "{}（{note}）", "{} ({note})", a.label),
            })
            .collect(),
        PendingKind::Question => texts(&o.options),
        _ => vec![],
    }
}

/// A form's fields, a line each: the name its answer is filled in under, its title, whether it
/// must be filled, what it says and the values it takes.
pub(in crate::steward) fn form_fields(schema: &Value, l: Lang) -> Vec<String> {
    let required = texts(&schema["required"]);
    let Some(fields) = schema["properties"].as_object() else { return vec![] };
    fields
        .iter()
        .map(|(key, f)| {
            let title = text(&f["title"]);
            let mut line = match title.as_str() {
                "" => format!("- {key}"),
                t if t == key => format!("- {key}"),
                t => tr!(l, "- {t}（{key}）", "- {t} ({key})"),
            };
            if required.contains(key) {
                line.push_str(l.pick("，必填", ", required"));
            }
            let says = text(&f["description"]);
            if !says.is_empty() {
                line.push_str(&tr!(l, "：{says}", ": {says}"));
            }
            let values = texts(&f["enum"]);
            if !values.is_empty() {
                line.push_str(&tr!(l, "（可选：{}）", " (one of: {})", values.join(" / ")));
            }
            line
        })
        .collect()
}

/// What a team message is, in a few words: its card's line and its message's head.
fn kind_words(kind: TeamMessageKind, n: i64, l: Lang) -> String {
    match kind {
        TeamMessageKind::Question => tr!(l, "提问 #{n}", "Question #{n}"),
        TeamMessageKind::Approval => tr!(l, "等你审批 #{n}", "Waiting for your approval #{n}"),
        TeamMessageKind::Input => tr!(l, "等你输入 #{n}", "Waiting for your input #{n}"),
        TeamMessageKind::Delivered => tr!(l, "交付", "Delivered"),
        TeamMessageKind::Failed => tr!(l, "失败", "Failed"),
        TeamMessageKind::Stopped => tr!(l, "已停止", "Stopped"),
        TeamMessageKind::Replied => tr!(l, "回复", "Replied"),
        TeamMessageKind::Quiet => tr!(l, "没有动静", "Quiet"),
        TeamMessageKind::Queued => tr!(l, "还在排队", "Still queued"),
        TeamMessageKind::SeatWait => tr!(l, "等空位", "Waiting for a seat"),
        TeamMessageKind::Paused => tr!(l, "Janus 暂停了", "Paused by Janus"),
    }
}

impl App {
    /// Note what the runs the steward dispatched, and the others the person wants to hear of, do,
    /// from the events as they are written, for as long as Janus runs. Events that went by unseen
    /// (the listener fell behind) are found again in the runs' logs: of the other runs, only
    /// those since it began listening.
    // @project-doc docs/domains/20261206-steward_teams.md#teams
    pub fn watch_team_messages(self: &Arc<Self>) {
        let mut rx = self.tx.subscribe();
        let app = Arc::downgrade(self);
        let since = now_ms();
        tokio::spawn(async move {
            loop {
                let got = rx.recv().await;
                let Some(app) = app.upgrade() else { return };
                match got {
                    Ok(e) => {
                        if message_kind(&e).is_some() {
                            crate::base::config::logged(app.note_team_event(&e), "team message not written");
                        }
                    }
                    Err(RecvError::Lagged(_)) => {
                        crate::base::config::logged(app.catch_up_team_messages(since), "team messages not caught up");
                    }
                    Err(RecvError::Closed) => return,
                }
            }
        });
    }

    /// Look over the logs of the runs and chats dispatched this week for events not yet noted,
    /// and those of the goal runs that may ask the person something for events since `listening`:
    /// only the kinds each is told of, read from the database by time.
    pub(crate) fn catch_up_team_messages(&self, listening: i64) -> Result<()> {
        let since = now_ms() - CATCH_UP_DAYS * 24 * 3600 * 1000;
        for d in self.db.dispatches(since)? {
            let Some(run) = d.run.as_deref() else { continue };
            let kinds = if d.to.team().is_some() { RUN_KINDS } else { CHAT_KINDS };
            for e in self.db.events_of_kinds_since(run, kinds, d.created_at)? {
                self.note_team_event(&e)?;
            }
        }
        if !self.steward_settings()?.other_runs {
            return Ok(());
        }
        let page = crate::store::db::RecordsPage {
            kind: crate::engine::record::RecordKind::Goal,
            team: None,
            statuses: Some(crate::engine::record::status::RecordStatus::ASKING.to_vec()),
            loop_id: None,
            before: None,
            limit: 500,
        };
        for row in self.db.records_page(&page)?.0 {
            for e in self.db.events_of_kinds_since(&row.id, OTHER_KINDS, listening)? {
                self.note_team_event(&e)?;
            }
        }
        Ok(())
    }

    /// Whose run event `e` is of, when the person hears of it in the conversation: a run the
    /// steward dispatched to a team it may still draft for, or a chat it started; any other goal
    /// run, while they want to hear of those; none for the rest.
    fn noted(
        &self,
        s: &crate::steward::Settings,
        e: &Event,
        kind: TeamMessageKind,
        row: &crate::store::db::RecordRow,
    ) -> Result<Option<Noted>> {
        let d = self.db.dispatch_of_run(&e.record_id)?;
        if let Some(d) = d {
            let open = match &d.to {
                // A run's team, while the steward may draft for it, even once it is deleted.
                DispatchTo::Team(team) => s.team(team).open(),
                DispatchTo::Chat { .. } => true,
            };
            if open {
                return Ok(Some(Noted::Dispatched(Box::new(d))));
            }
        }
        // What another run writes is known before its team is looked up.
        if !s.other_runs || row.kind != crate::engine::record::RecordKind::Goal || !other_writes(kind) {
            return Ok(None);
        }
        let (team, access) = self.team_of_run(s, row)?;
        Ok(Some(Noted::Other { team, open: access.open() }))
    }

    /// Write event `e` of a run into the steward's conversation, while the steward is set up: of
    /// a run it dispatched to a team it may still draft for, what the person hears of; of any
    /// other goal run, while they want to hear of those, what it asks and its failure; an ask
    /// only while it waits on the person. Of a chat it started, only a turn ending, until the
    /// person takes the chat over.
    // @project-doc docs/domains/20261206-steward_teams.md#chats
    pub(crate) fn note_team_event(&self, e: &Event) -> Result<()> {
        let Some(kind) = message_kind(e) else { return Ok(()) };
        // Written once: an event seen again (caught up, or twice on the stream) costs one read.
        if self.db.team_message_noted(&e.record_id, e.seq)? {
            return Ok(());
        }
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) {
            return Ok(());
        }
        let Some(row) = self.db.record(&e.record_id)? else { return Ok(()) };
        let Some(noted) = self.noted(&s, e, kind, &row)? else { return Ok(()) };
        if !noted.writes(kind) {
            return Ok(());
        }
        let chat = matches!(&noted, Noted::Dispatched(d) if d.to.team().is_none());
        // A run's lead ends turns too: of a run, only what it asks of the person and how it ends;
        // of a chat, only what it said, while the steward still holds it.
        if chat != (kind == TeamMessageKind::Replied) {
            return Ok(());
        }
        if let Noted::Dispatched(d) = &noted
            && chat
            && self.chat_taken_over(d, &e.record_id)?
        {
            return Ok(());
        }
        let l = self.language();
        let data = e.data.clone().unwrap_or(Value::Null);
        let key = data["key"].as_str().map(str::to_string);
        let n = self.db.next_team_message()?;
        let body = match kind {
            TeamMessageKind::Question | TeamMessageKind::Approval | TeamMessageKind::Input => {
                // Only what waits on the person: the lead's own requests and what is settled stay out.
                let asks = self.run_asks(&row, l)?;
                let Some(o) = asks.pending.iter().find(|o| Some(&o.decision) == key.as_ref()) else { return Ok(()) };
                let text = clip(&o.text, 1500);
                let mut lines = match kind {
                    // The lead's own question has its words apart, the card's text being why it asks.
                    TeamMessageKind::Question => match o.question.as_str() {
                        "" => vec![text],
                        q if text.is_empty() || text == q => vec![clip(q, 1500)],
                        q => vec![clip(q, 1500), tr!(l, "（{text}）", "({text})")],
                    },
                    _ => vec![text],
                };
                lines.extend(lettered(&choices(o, l)));
                if kind == TeamMessageKind::Input {
                    lines.extend(form_fields(&data["schema"], l));
                }
                if !o.recommend.is_empty() {
                    lines.push(tr!(l, "建议：{}", "Suggested: {}", o.recommend));
                }
                lines.push(match o.mode {
                    // The steward may not answer for a team the person set to Off.
                    _ if matches!(noted, Noted::Other { open: false, .. }) => tr!(
                        l,
                        "在 Mac 上的 Janus 或手机网页里处理。",
                        "This is done in Janus on the Mac or on the phone's web page."
                    ),
                    // A form that opens a link is filled in there, not in words.
                    Some(crate::engine::view::InputMode::Url) => tr!(
                        l,
                        "要打开链接填写，只能在 Mac 上的 Janus 或手机网页里处理。",
                        "It opens a link to fill in: this is done in Janus on the Mac or on the phone's web page."
                    ),
                    // The reply names the number: a team's words in the conversation cannot
                    // answer for the person (`answer_run`).
                    _ if kind == TeamMessageKind::Input => tr!(
                        l,
                        "回复时带上 #{n} 和要填的内容；不想填就回「#{n} 不填」。",
                        "Reply with #{n} and what to fill in, or \"#{n} skip\" if you won't."
                    ),
                    _ if choices(o, l).is_empty() => {
                        tr!(l, "回复时带上 #{n}，如「#{n} 你的回答」。", "Reply with #{n}, as in \"#{n} your answer\".")
                    }
                    _ => tr!(l, "回复时带上 #{n}，如「#{n} 选 A」。", "Reply with #{n}, as in \"#{n} A\"."),
                });
                lines.join("\n")
            }
            TeamMessageKind::Delivered => {
                let mut lines = vec![clip(&crate::team::run::lead::report::delivery_text(&data), 1500)];
                let changed = data["changed"].as_array().map(Vec::len).unwrap_or(0);
                if changed > 0 {
                    lines.push(tr!(l, "改了 {changed} 个文件。", "{changed} files changed."));
                }
                let decisions = texts(&data["decisions"]);
                if !decisions.is_empty() {
                    lines.push(tr!(l, "需要你决定：", "Needs your decision:"));
                    lines.extend(decisions.iter().map(|q| format!("- {q}")));
                }
                lines.push(tr!(l, "详情在 Mac 上的任务页。", "Details are on the run's page on the Mac."));
                lines.join("\n")
            }
            TeamMessageKind::Failed => {
                tr!(
                    l,
                    "{}\n回到 Mac 上处理。",
                    "{}\nIt is dealt with on the Mac.",
                    one_line(&crate::engine::view::said(e, l), 400)
                )
            }
            TeamMessageKind::Stopped => tr!(l, "这个任务停止了。", "This run was stopped."),
            TeamMessageKind::Quiet | TeamMessageKind::Queued | TeamMessageKind::SeatWait | TeamMessageKind::Paused => {
                // Only while it still holds the run up: a lead that moved again, a run that
                // started, a seat that came, a run continued meanwhile is not told.
                let asks = self.run_asks(&row, l)?;
                let current = asks.pending.iter().find(|o| o.seq == Some(e.seq) && Some(o.kind) == holdup(kind));
                let Some(o) = current else { return Ok(()) };
                let mut lines = vec![o.title.clone()];
                if !o.text.is_empty() {
                    lines.push(o.text.clone());
                }
                lines.push(tr!(l, "详情在 Mac 上的任务页。", "Details are on the run's page on the Mac."));
                lines.join("\n")
            }
            TeamMessageKind::Replied => {
                let Some(said) = self.chat_last_words(&row.id, e.seq)? else { return Ok(()) };
                format!(
                    "{}\n{}",
                    clip(&said, 1500),
                    tr!(l, "全文在 Mac 上的对话里。", "The whole reply is in the chat on the Mac.")
                )
            }
        };
        let connected = self.db.wechat_link()?.is_some();
        // Where it is told: where the person asked for the run; another run goes to WeChat
        // whenever WeChat is connected.
        let (to, via) = match &noted {
            Noted::Dispatched(d) => (self.passed(d), d.asked.via()),
            Noted::Other { team, .. } => {
                (PassedTo::Team { team: team.clone() }, if connected { Via::Wechat } else { Via::App })
            }
        };
        let head = format!("{} · {} · {}", to.words(l), kind_words(kind, n, l), row_title(&row, l));
        let wechat = (via == Via::Wechat && connected).then_some(WechatDelivery::Pending);
        let m = Message {
            id: new_id("n"),
            kind: MessageKind::Team,
            text: format!("{head}\n{body}"),
            at: now_ms(),
            via,
            images: vec![],
            looked: vec![],
            pages: vec![],
        };
        let t = TeamMessage { message: m.id.clone(), run: row.id.clone(), seq: e.seq, kind, n, key, wechat };
        if self.db.add_team_message(&m, &t)? {
            if wechat.is_some() {
                self.queue_wechat_waiting()?;
            }
            self.steward_changed();
        }
        Ok(())
    }

    /// Whether team message `message` still has something to tell: a question, an approval or a
    /// form only while it waits on the person, what holds a run up only while it lasts; anything
    /// else always.
    pub(in crate::steward) fn team_message_current(&self, message: &str) -> Result<bool> {
        let Some(t) = self.db.team_messages_of(&[message])?.pop() else { return Ok(false) };
        let asks = matches!(t.kind, TeamMessageKind::Question | TeamMessageKind::Approval | TeamMessageKind::Input);
        if !asks && holdup(t.kind).is_none() {
            return Ok(true);
        }
        let Some(row) = self.db.record(&t.run)? else { return Ok(false) };
        let pending = self.run_asks(&row, self.language())?.pending;
        Ok(match holdup(t.kind) {
            Some(kind) => pending.iter().any(|o| o.seq == Some(t.seq) && o.kind == kind),
            None => {
                let key = t.key.unwrap_or_default();
                pending.iter().any(|o| o.decision == key)
            }
        })
    }

    /// What the team messages among `messages` show besides their text, read for them all at
    /// once: the team message of each, and the run or chat each is about with whom it went to.
    pub(in crate::steward) fn team_message_parts_of(&self, messages: &[Message], l: Lang) -> Result<TeamMessageParts> {
        let ids: Vec<&str> = messages.iter().filter(|m| m.kind == MessageKind::Team).map(|m| m.id.as_str()).collect();
        let notes: HashMap<String, TeamMessage> =
            self.db.team_messages_of(&ids)?.into_iter().map(|t| (t.message.clone(), t)).collect();
        let mut runs: Vec<&str> = notes.values().map(|t| t.run.as_str()).collect();
        runs.sort_unstable();
        runs.dedup();
        let teams = if runs.is_empty() { vec![] } else { self.teams()? };
        let dispatches: HashMap<String, Dispatch> =
            self.db.dispatches_of_runs(&runs)?.into_iter().filter_map(|d| Some((d.run.clone()?, d))).collect();
        let mut about = HashMap::new();
        for row in self.db.records_of(&runs)? {
            let (to, chat) = match dispatches.get(&row.id) {
                Some(d) => (self.passed_among(d, &teams).words(l), d.to.team().is_none()),
                // Another run: its team, as it is named now, or as the run has it once it is gone.
                None => {
                    let team = crate::engine::holding::views::team_of(&row, &teams)
                        .and_then(|id| teams.iter().find(|t| t.id == id).map(|t| t.name.clone()))
                        .unwrap_or_else(|| text(&row.snapshot["team"]["name"]));
                    (PassedTo::Team { team }.words(l), false)
                }
            };
            about.insert(row.id.clone(), (to, row_title(&row, l), chat));
        }
        Ok(TeamMessageParts { messages: notes, about })
    }

    /// What team message `m` shows besides its text: the team or the chat, what it is, the run or
    /// the chat to open.
    pub(in crate::steward) fn team_message_parts(&self, m: &Message, parts: &TeamMessageParts, l: Lang) -> Value {
        let Some(t) = parts.messages.get(&m.id) else { return Value::Null };
        let (to, title, chat) = parts.about.get(&t.run).cloned().unwrap_or_default();
        json!({
            "head": format!("◆ {to}"),
            "src": kind_words(t.kind, t.n, l),
            "title": goal_title(&title),
            // Its words: the text without its first line, which names the team and the run.
            "words": m.text.split_once('\n').map_or("", |(_, words)| words),
            // The page it opens: a run's, or a chat's.
            "run": (!chat).then_some(&t.run),
            "solo": chat.then_some(&t.run),
            "open": match chat {
                false => tr!(l, "打开任务", "Open run"),
                true => tr!(l, "打开对话", "Open chat"),
            },
            // How it went to WeChat, when it was to go there.
            "delivery": t.wechat.map(|d| crate::steward::view::brief_delivery(d, l)),
        })
    }
}

/// The conversation's team messages, by message, and what each run or chat they are about shows:
/// whom it went to, its title, and whether it is a chat (`App::team_message_parts_of`).
pub(in crate::steward) struct TeamMessageParts {
    messages: HashMap<String, TeamMessage>,
    about: HashMap<String, (String, String, bool)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: EventKind, data: Value) -> Event {
        let mut e = crate::engine::record::log::ev(kind, crate::engine::record::Actor::Janus, "")
            .data(data)
            .into_event("r1", crate::engine::record::LogOwner::Run);
        e.seq = 3;
        e
    }

    /// A lead quiet, a long wait on the queue or for a seat is told; the end of one (`resolved`)
    /// is not: its entry just goes.
    #[test]
    fn what_holds_a_run_up_is_told_and_its_end_is_not() {
        let kind = |k: EventKind, d: Value| message_kind(&event(k, d));
        assert_eq!(kind(EventKind::LeadStalled, json!({ "reason": "idle" })), Some(TeamMessageKind::Quiet));
        assert_eq!(kind(EventKind::LeadStalled, json!({ "reason": "idle", "resolved": true })), None);
        assert_eq!(kind(EventKind::RunQueueWaited, json!({ "waitedMs": 1 })), Some(TeamMessageKind::Queued));
        assert_eq!(kind(EventKind::MemberSeatWaited, json!({ "member": "m1" })), Some(TeamMessageKind::SeatWait));
        assert_eq!(kind(EventKind::MemberSeatWaited, json!({ "member": "m1", "resolved": true })), None);
        // Janus pausing the run is told; the person's own pause is not.
        assert_eq!(kind(EventKind::RunPaused, json!({ "reason": "no_progress" })), Some(TeamMessageKind::Paused));
        let mine = crate::engine::record::log::ev(EventKind::RunPaused, Actor::User, "")
            .into_event("r1", crate::engine::record::LogOwner::Run);
        assert_eq!(message_kind(&mine), None);
        // Told of any goal run while the person wants to hear of the others.
        for k in [TeamMessageKind::Quiet, TeamMessageKind::Queued, TeamMessageKind::SeatWait, TeamMessageKind::Paused] {
            assert!(other_writes(k) && holdup(k).is_some(), "{k:?}");
        }
        for k in [EventKind::LeadStalled, EventKind::RunQueueWaited, EventKind::MemberSeatWaited, EventKind::RunPaused]
        {
            assert!(RUN_KINDS.contains(&k) && OTHER_KINDS.contains(&k), "{k:?}");
        }
    }
}
