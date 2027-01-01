//! One record's entries in the inbox: what a goal run or a Solo waits on the person for, read from
//! its record view's facts (`Asks`), and what its own record asks of them (a run that stopped, a
//! consolidation to look at). The inbox gathers them through `janus_ports::RecordViews`.

use crate::dispatched::delivery_opening;
use crate::{Asks, ReviewStage, Views, Words};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_base::text::{joined_zh, opening};
use janus_base::tr;
use janus_kernel::records::{RecordOrigin, RecordRow, RecordsDb};
use janus_model::chat::ChatChanges;
use janus_model::inbox::{Alert, InboxEntry, InboxKind, RecordEntries};
use janus_model::pending::{LeadStop, PendingKind};
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::status::{AfterRestart, RecordStatus};
use janus_model::record::{RecordKind, SoloKind};
use serde::Deserialize;

/// Chat `row`'s reply waiting for the person to answer (`Asks::reply`); `None` for any other run.
pub fn reply(row: &RecordRow, asks: &Asks, lang: Lang) -> Option<Alert> {
    let reply = asks.reply.as_ref().filter(|_| row.kind == RecordKind::Solo(SoloKind::Chat))?;
    let name = janus_model::json::text(&row.snapshot["members"][0]["name"]);
    let said = opening(&reply.text);
    Some(Alert {
        key: format!("{}/reply-{}", row.id, reply.seq),
        run: row.id.clone(),
        owner: row.kind.owner(),
        title: tr!(lang, "{}", "{} replied", lang.pick(&joined_zh(&[&name, "回复了"]), &name)),
        body: [janus_session::row_title(row, lang), said]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
    })
}

impl Views {
    /// What record `row` asks of the person now, worded in `lang`, as the inbox reads it
    /// (`Fold::asks`); `live` when it is in memory.
    pub fn asks_of(&self, row: &RecordRow, live: bool, lang: Lang) -> Result<Asks> {
        let mut words = Words::of(lang, &row.snapshot, self.k.time_zone());
        self.current(&row.id, |f| {
            self.quota_choices(row, &f.state, &mut words)?;
            Ok(f.asks(live, &words))
        })?
    }

    /// Record `row`'s entries in the inbox under its project's name `project_name`, the reply of a chat
    /// waiting for the person, and whether its events were read for them.
    pub fn record_entries(
        &self,
        row: &RecordRow,
        project_name: String,
        live: bool,
        lang: Lang,
    ) -> Result<RecordEntries> {
        let stopped = match (row.kind, row.status) {
            (RecordKind::Goal, RecordStatus::Failed | RecordStatus::Interrupted) => {
                self.k.db.last_event_of(&row.id, &[EventKind::RunFailed, EventKind::RunInterrupted])?
            }
            _ => None,
        };
        let left = match (&row.origin, row.kind) {
            (RecordOrigin::Loop { .. }, RecordKind::Solo(SoloKind::Chat)) if row.snapshot["worktree"].is_object() => {
                self.k.db.latest_event(&row.id, EventKind::ChatChanges)?
            }
            _ => None,
        };
        let c = Candidate { row, project_name, stopped, left };
        let words = Words::of(lang, &row.snapshot, self.k.time_zone());
        let read = reads_events(row) || self.stopped_for_quota(row)?;
        let asks = if read { Some(self.asks_of(row, live, lang)?) } else { None };
        let reply = asks.as_ref().and_then(|a| reply(row, a, lang));
        Ok(RecordEntries { entries: inbox_entries(&c, asks.as_ref(), &words), reply, read })
    }

    /// Chat `row` broke off with its Agent out of quota, and may still wait for the person to say
    /// how it goes on: an ended chat asks nothing else, so only then are its events read.
    fn stopped_for_quota(&self, row: &RecordRow) -> Result<bool> {
        if row.kind != RecordKind::Solo(SoloKind::Chat)
            || !matches!(row.status, RecordStatus::Failed | RecordStatus::Interrupted)
        {
            return Ok(false);
        }
        let last = self.k.db.last_event_of(&row.id, &[EventKind::QuotaRanOut, EventKind::QuotaSettled])?;
        Ok(last.is_some_and(|e| e.kind() == EventKind::QuotaRanOut))
    }
}

/// The rows the inbox reads, and what it needs to know about each.
pub struct Candidate<'a> {
    pub row: &'a RecordRow,
    pub project_name: String,
    /// The last `run.failed` or `run.interrupted` of a goal run that failed or was interrupted: why
    /// it stopped; none for any other.
    pub stopped: Option<Event>,
    /// The last `chat.changes` of a chat a Loop opened in a copy.
    pub left: Option<Event>,
}

/// Whether the inbox reads record `r`'s events: a run at work or on the queue (it may have waited
/// long), a delivered one (after delivery the lead may still ask something in its conversation),
/// and a Loop (its questions outlive its session). A finished run's row says all it asks.
pub fn reads_events(r: &RecordRow) -> bool {
    r.status.is_active()
        || r.status == RecordStatus::Queued
        || (r.status == RecordStatus::Delivered && r.kind != RecordKind::Solo(SoloKind::Consolidation))
        || r.kind == RecordKind::Solo(SoloKind::Loop)
}

/// What is left to do with a result that is not committed (`direct`), or not on the branch, when its lead can
/// lead no more.
fn by_hand(direct: bool, l: Lang) -> &'static str {
    match direct {
        true => l.pick(
            "负责人不能再接手，要你自己提交；忽略的话改动一直留在文件夹里",
            "Its lead can no longer take this on: commit the changes yourself; if ignored, they stay in the folder",
        ),
        false => l.pick(
            "负责人不能再接手，要你自己用 git 合并；忽略的话这一版不会进你的分支",
            "Its lead can no longer take this on: merge it yourself with git; if ignored, this version never reaches your branch",
        ),
    }
}

/// Run `c`'s entries: its open items and its latest delivery from `asks` (when its events are
/// read), and what its record asks.
pub fn inbox_entries(c: &Candidate<'_>, asks: Option<&Asks>, words: &Words) -> Vec<InboxEntry> {
    let row = c.row;
    let entry =
        |kind: InboxKind, what: &str, label: String, title: String, text: String, sub: String, ts: i64| InboxEntry {
            key: format!("{}/{what}", row.id),
            run: row.id.clone(),
            run_kind: row.kind,
            owner: row.kind.owner(),
            at: None,
            goal: row.goal.clone(),
            run_title: janus_session::row_title(row, words.lang),
            project: janus_model::json::text(&row.snapshot["project"]["id"]),
            project_name: c.project_name.clone(),
            kind,
            label,
            title,
            text,
            sub,
            ts,
            can_wait: true,
            tone: Tone::Amber,
            actions: vec![],
            snoozed_until: None,
            decision: String::new(),
        };
    let l = words.lang;
    let why = c.stopped.as_ref().map(|e| janus_model::record::said::said(e, l)).unwrap_or_default();
    // The person's own pause is theirs to end, also once a restart interrupted the run.
    let keeps_pause = c.stopped.as_ref().and_then(|e| e.data.as_ref()).is_some_and(AfterRestart::keeps_pause);
    let mut out = vec![];
    // With a lead who can lead no more, nobody takes what the person says in the conversation.
    let no_lead = words.cannot_lead(row.kind).is_some();
    if let Some(v) = asks {
        for f in &v.pending {
            let mut e = entry(
                InboxKind::Pending(f.kind),
                &f.key,
                f.label.clone(),
                f.title.clone(),
                f.text.clone(),
                f.sub.clone(),
                f.ts.unwrap_or(row.created_at),
            );
            e.can_wait = matches!(
                f.kind,
                PendingKind::LeadStall
                    | PendingKind::QueueWait
                    | PendingKind::SeatWait
                    | PendingKind::LoopTouched
                    | PendingKind::LoopFailed
            ) || (f.kind == PendingKind::Question && f.subtasks.is_empty())
                || f.lead_stop == Some(LeadStop::Idle);
            // A plan is read whole in its conversation, and answered there.
            let plan = f.approval.as_ref().is_some_and(|a| a.plan.is_some());
            e.actions = if plan { vec![] } else { f.actions.clone() };
            e.decision = f.decision.clone();
            out.push(e);
        }
        // What a delivery asks, by its stage: each delivery is its own entry, so one ignored does
        // not hide the next. Nothing while the lead or its collaborators work on it.
        if let (Some(r), Some(review)) = (&v.result, &v.review) {
            let n = r.n;
            let first_line = delivery_opening(&r.d);
            match review.stage {
                ReviewStage::Delivered => {
                    let title = if n > 1 {
                        tr!(l, "第 {} 次交付", "Delivery {}", n)
                    } else {
                        l.pick("已交付", "Delivered").into()
                    };
                    // What it left unfinished, counted; the other reminders only as a number.
                    // Held off the branch, it says so: the result goes there when they ask.
                    let sub = if review.held {
                        let what = match review.unfinished.any() {
                            true => review.unfinished.text.clone(),
                            false => l.pick("有没完成的", "Work left unfinished").into(),
                        };
                        match review.direct {
                            direct if no_lead => tr!(l, "{what}。{}", "{what}. {}", by_hand(direct, l)),
                            true => tr!(
                                l,
                                "{what}，改动还没提交：看过后在对话里说一声就提交",
                                "{what}; the changes are not committed yet: say so in the conversation after a look to have them committed"
                            ),
                            false => tr!(
                                l,
                                "{what}，还没放进你的分支：看过后在对话里说一声就合并",
                                "{what}; not on your branch yet: say so in the conversation after a look to have it merged"
                            ),
                        }
                    } else if review.left_unfinished() {
                        review.unfinished.text.clone()
                    } else if review.to_look_at() == 0 {
                        l.pick("没有没解决的问题", "Nothing unresolved").into()
                    } else {
                        tr!(l, "需要你看的 {} 件", "To look at: {}", review.to_look_at())
                    };
                    let label = l.pick("已交付", "Delivered").into();
                    let key = janus_model::inbox::delivered_key(&row.id, n);
                    let kind = InboxKind::Delivered { unfinished: review.left_unfinished() };
                    out.push(InboxEntry { key, ..entry(kind, "", label, title, first_line, sub, r.ts) });
                }
                ReviewStage::Blocked => {
                    let sub = if no_lead {
                        by_hand(review.direct, l)
                    } else if review.direct {
                        l.pick(
                            "在对话里说一声就提交，或者你自己提交；忽略的话改动一直留在文件夹里",
                            "Say so in the conversation to have them committed, or commit them yourself; if ignored, they stay in the folder",
                        )
                    } else if review.conflict {
                        l.pick(
                            "在对话里告诉负责人怎么解决冲突；忽略的话这一版不会进你的分支",
                            "Tell the lead in the conversation how to resolve the conflict; if ignored, this version never reaches your branch",
                        )
                    } else {
                        l.pick(
                            "处理好挡路的东西，在对话里说一声再合并；忽略的话这一版不会进你的分支",
                            "Clear what is in the way, then say so in the conversation to have it merged; if ignored, this version never reaches your branch",
                        )
                    };
                    let (title, label) = match review.direct {
                        true => {
                            (l.pick("改动还没提交", "The changes are not committed"), l.pick("没提交", "Not committed"))
                        }
                        false => (
                            l.pick("结果没进你的分支", "The result is not on your branch"),
                            l.pick("结果没进分支", "Not on branch"),
                        ),
                    };
                    let (title, label) = (title.into(), label.into());
                    let mut note = janus_model::json::text(&r.d["merge"]["note"]);
                    if review.direct
                        && let Some((_, why)) = note.split_once('\n')
                    {
                        // Its first line is the title again.
                        note = why.to_string();
                    }
                    out.push(entry(
                        InboxKind::MergeBlocked,
                        &format!("merge_blocked-{n}"),
                        label,
                        title,
                        note,
                        sub.into(),
                        r.ts,
                    ));
                }
                ReviewStage::Held => out.push(entry(
                    InboxKind::Held,
                    &format!("held-{n}"),
                    l.pick("等你决定", "Your call").into(),
                    l.pick("你打断了负责人", "You interrupted the lead").into(),
                    l.pick("这一轮改的东西还没有交付", "What this turn changed is not delivered yet").into(),
                    l.pick("让它接着做，或按现在的样子交付", "Let it go on, or deliver it as it is").into(),
                    r.ts,
                )),
                _ => {}
            }
        }
    }
    // A chat or a Loop asks none of this: its session closing between messages or wakes is how it
    // rests, and the next message or wake reopens it.
    let at = row.created_at;
    // Each time what it has changes is another entry: one ignored does not hide the next.
    if let Some(e) = &c.left
        && let Some(text) = e.data.as_ref().and_then(|d| ChatChanges::deserialize(d).ok()).and_then(|c| c.words(l))
    {
        out.push(entry(
            InboxKind::LeftInCopy,
            &format!("left_in_copy-{}", e.seq),
            l.pick("还没合并", "Not merged").into(),
            l.pick("值班派出的对话有改动没合并", "Changes in a chat a Loop opened are not merged").into(),
            text,
            l.pick(
                "看过改动后在对话里说「合并」；忽略的话一直留在副本里",
                "Say “merge” in the chat after a look at the changes; if ignored, they stay in the copy",
            )
            .into(),
            e.ts,
        ));
    }
    match (row.kind, row.status) {
        (RecordKind::Solo(SoloKind::Chat) | RecordKind::Solo(SoloKind::Loop), _) => {}
        // A consolidation of the project memory asks only to be looked at, and is ignored once seen.
        (RecordKind::Solo(SoloKind::Consolidation), RecordStatus::Delivered) => out.push(entry(
            InboxKind::Consolidated,
            "consolidated",
            l.pick("整理好了", "Consolidated").into(),
            l.pick("项目记忆整理好了", "Project memory consolidated").into(),
            String::new(),
            l.pick("看看改了什么，看过就忽略", "See what changed, then ignore it").into(),
            at,
        )),
        (RecordKind::Solo(SoloKind::Consolidation), RecordStatus::Interrupted | RecordStatus::Failed) => {
            out.push(entry(
                InboxKind::ConsolidationFailed,
                "consolidation_failed",
                l.pick("没整理完", "Not finished").into(),
                l.pick("项目记忆没整理完", "Project memory not fully consolidated").into(),
                String::new(),
                l.pick(
                    "已经改的保留；可以在项目页重新整理",
                    "Changes so far stay; consolidate again from the project page",
                )
                .into(),
                at,
            ))
        }
        (RecordKind::Goal, RecordStatus::Interrupted | RecordStatus::Failed)
            if let Some(off) = words.cannot_lead(row.kind) =>
        {
            out.push(entry(
                InboxKind::Interrupted,
                "interrupted",
                l.pick("不能接着做", "Can't go on").into(),
                l.pick("负责人要换人，不能接着做", "Can't go on: its lead can no longer lead").into(),
                off.text(l),
                l.pick("换一个负责人重新发起，或者忽略", "Start a new run with another lead, or ignore it").into(),
                at,
            ))
        }
        (RecordKind::Goal, RecordStatus::Interrupted) if keeps_pause => {}
        (RecordKind::Goal, RecordStatus::Interrupted) => out.push(entry(
            InboxKind::Interrupted,
            "interrupted",
            l.pick("已中断", "Interrupted").into(),
            l.pick("已中断，可以从中断处继续", "Interrupted and ready to resume").into(),
            why,
            l.pick("继续，或者忽略", "Resume the run or ignore it").into(),
            at,
        )),
        (RecordKind::Goal, RecordStatus::Failed) => out.push(entry(
            InboxKind::Failed,
            "failed",
            l.pick("失败了", "Failed").into(),
            l.pick("失败了，可以从中断处继续", "Failed and ready to resume").into(),
            why,
            l.pick("查看原因后继续，或者忽略", "Review the cause, then resume the run or ignore it").into(),
            at,
        )),
        _ => {}
    }
    for e in &mut out {
        e.tone = e.kind.tone(e.can_wait);
    }
    out
}
