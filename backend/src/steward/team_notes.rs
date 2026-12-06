//! What a team's run the steward passed on does that the person hears of: a question passed to
//! them, an approval or a form waiting, a delivery, a failure, a stop. Janus writes each into the
//! steward's conversation from the run's events, in words of its own, without the model; a run
//! asked for from WeChat has them sent there too (`weixin::brief`). Each event is noted once, and
//! numbered, so the person can answer a question by its number.
// @project-doc docs/domains/20261206-steward_teams.md#teams

use crate::db::{Delegation, Event, Message, MessageKind, TeamNote, TeamNoteKind, Via, WeixinDelivery};
use crate::events::EventKind;
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::run_view::{goal_title, row_title, texts};
use crate::text::{clip, one_line};
use crate::util::{new_id, now_ms};
use anyhow::Result;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::broadcast::error::RecvError;

/// The events of a run that the person hears of.
const KINDS: &[EventKind] = &[
    EventKind::QuestionEscalated,
    EventKind::ApprovalRequested,
    EventKind::InputRequested,
    EventKind::RunDelivered,
    EventKind::RunFailed,
    EventKind::RunCancelled,
];

/// How far back the runs are looked over again when events went by unseen.
const CATCH_UP_DAYS: i64 = 7;

fn note_kind(kind: EventKind) -> Option<TeamNoteKind> {
    Some(match kind {
        EventKind::QuestionEscalated => TeamNoteKind::Question,
        EventKind::ApprovalRequested => TeamNoteKind::Approval,
        EventKind::InputRequested => TeamNoteKind::Input,
        EventKind::RunDelivered => TeamNoteKind::Delivered,
        EventKind::RunFailed => TeamNoteKind::Failed,
        EventKind::RunCancelled => TeamNoteKind::Stopped,
        _ => return None,
    })
}

/// What a note is, in a few words: its card's line and its message's head.
fn kind_words(kind: TeamNoteKind, n: i64, l: Lang) -> String {
    match kind {
        TeamNoteKind::Question => tr!(l, "提问 #{n}", "Question #{n}"),
        TeamNoteKind::Approval => tr!(l, "等你批准 #{n}", "Needs your approval #{n}"),
        TeamNoteKind::Input => tr!(l, "等你填写 #{n}", "Needs your input #{n}"),
        TeamNoteKind::Delivered => tr!(l, "交付", "Delivered"),
        TeamNoteKind::Failed => tr!(l, "失败", "Failed"),
        TeamNoteKind::Stopped => tr!(l, "已停止", "Stopped"),
    }
}

impl App {
    /// Note what the runs the steward passed on do, from the events as they are written, for as
    /// long as Janus runs. Events that went by unseen (the listener fell behind) are found again
    /// in the runs' logs.
    pub fn watch_team_notes(self: &Arc<Self>) {
        let mut rx = self.tx.subscribe();
        let app = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                let got = rx.recv().await;
                let Some(app) = app.upgrade() else { return };
                match got {
                    Ok(e) => {
                        if KINDS.contains(&e.kind()) {
                            crate::config::logged(app.note_team_event(&e), "team's note not written");
                        }
                    }
                    Err(RecvError::Lagged(_)) => {
                        crate::config::logged(app.catch_up_team_notes(), "team's notes not caught up");
                    }
                    Err(RecvError::Closed) => return,
                }
            }
        });
    }

    /// Look over the logs of the runs passed on this week for events not yet noted.
    fn catch_up_team_notes(&self) -> Result<()> {
        let since = now_ms() - CATCH_UP_DAYS * 24 * 3600 * 1000;
        for d in self.db.delegations(since)? {
            let Some(run) = d.run.as_deref() else { continue };
            for e in self.db.events_of_kinds(run, KINDS)? {
                self.note_team_event(&e)?;
            }
        }
        Ok(())
    }

    /// Write event `e` of a run into the steward's conversation, if the steward passed the run
    /// on, is still set up and may still see its team; an ask only while it waits on the person.
    pub(crate) fn note_team_event(&self, e: &Event) -> Result<()> {
        let Some(kind) = note_kind(e.kind()) else { return Ok(()) };
        let Some(d) = self.db.delegation_of_run(&e.run_id)? else { return Ok(()) };
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) || s.team(&d.workspace) == super::TeamAccess::Off {
            return Ok(());
        }
        let Some(row) = self.db.run(&e.run_id)? else { return Ok(()) };
        let l = self.language();
        let data = e.data.clone().unwrap_or(Value::Null);
        let key = data["key"].as_str().map(str::to_string);
        let n = self.db.next_team_note()?;
        let body = match kind {
            TeamNoteKind::Question | TeamNoteKind::Approval | TeamNoteKind::Input => {
                // Only what waits on the person: the lead's own requests and what is settled stay out.
                let asks = self.run_asks(&row, l)?;
                let Some(o) = asks.open.iter().find(|o| Some(&o.decision) == key.as_ref()) else { return Ok(()) };
                let text = clip(&o.text, 1500);
                match kind {
                    TeamNoteKind::Question => {
                        let options: Vec<String> = texts(&o.options)
                            .iter()
                            .enumerate()
                            .map(|(i, opt)| format!("{}. {opt}", char::from(b'A' + (i as u8 % 26))))
                            .collect();
                        // The lead's own question has its words apart, the card's text being why it asks.
                        let mut lines = match o.question.as_str() {
                            "" => vec![text],
                            q if text.is_empty() || text == q => vec![clip(q, 1500)],
                            q => vec![clip(q, 1500), tr!(l, "（{text}）", "({text})")],
                        };
                        lines.extend(options);
                        if !o.recommend.is_empty() {
                            lines.push(tr!(l, "建议：{}", "Suggested: {}", o.recommend));
                        }
                        lines.push(tr!(l, "直接回复就行。", "Just reply."));
                        lines.join("\n")
                    }
                    _ => tr!(
                        l,
                        "{text}\n只能在 Mac 上的 Janus 或手机网页里处理。",
                        "{text}\nThis is done in Janus on the Mac or on the phone's web page."
                    ),
                }
            }
            TeamNoteKind::Delivered => {
                let mut lines = vec![clip(&crate::orchestrator::delivery_text(&data), 1500)];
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
            TeamNoteKind::Failed => {
                tr!(l, "{}\n回到 Mac 上处理。", "{}\nIt is dealt with on the Mac.", one_line(&e.text, 400))
            }
            TeamNoteKind::Stopped => tr!(l, "这个任务停止了。", "This run was stopped."),
        };
        let team = self.workspace(&d.workspace).map(|w| w.name).unwrap_or_default();
        let head = tr!(l, "{team} 团队 · {} · {}", "{team} team · {} · {}", kind_words(kind, n, l), row_title(&row, l));
        let weixin = (d.via == Via::Weixin && self.db.weixin_link()?.is_some()).then_some(WeixinDelivery::Pending);
        let m = Message {
            id: new_id("n"),
            kind: MessageKind::Team,
            text: format!("{head}\n{body}"),
            at: now_ms(),
            via: d.via,
            images: vec![],
            looked: vec![],
        };
        let note = TeamNote { message: m.id.clone(), run: row.id.clone(), seq: e.seq, kind, n, key, weixin };
        if self.db.add_team_note(&m, &note)? {
            if weixin.is_some() {
                self.queue_weixin_waiting()?;
            }
            self.steward_changed();
        }
        Ok(())
    }

    /// What a team's note shows besides its text: the team, what it is, the run to open.
    pub(super) fn team_note_parts(&self, m: &Message, l: Lang) -> Result<Value> {
        let Some(note) = self.db.team_note(&m.id)? else { return Ok(Value::Null) };
        let d: Option<Delegation> = self.db.delegation_of_run(&note.run)?;
        let team = d.and_then(|d| self.workspace(&d.workspace).ok()).map(|w| w.name).unwrap_or_default();
        let title = self.db.run(&note.run)?.map(|r| row_title(&r, l)).unwrap_or_default();
        Ok(json!({
            "head": tr!(l, "◆ {team} 团队", "◆ {team} team"),
            "src": kind_words(note.kind, note.n, l),
            "title": goal_title(&title),
            // Its words: the text without its first line, which names the team and the run.
            "words": m.text.split_once('\n').map_or("", |(_, words)| words),
            "run": note.run,
            "open": tr!(l, "打开任务", "Open run"),
            // How it went to WeChat, when it was to go there.
            "delivery": note.weixin.map(|d| super::view::brief_delivery(d, l)),
        }))
    }
}
