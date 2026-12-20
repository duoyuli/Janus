//! One record's entries in the inbox: what a goal run or a Solo waits on the person for, read from
//! its record view's facts (`Asks`), and what its own record asks of them (a run that stopped, a
//! consolidation to look at).

use crate::engine::view::{Asks, PendingKind, QuickAction, ReviewStage, Words};
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_base::tr;
use janus_kernel::records::RecordRow;
use janus_model::record::status::RecordStatus;
use janus_model::record::{LogOwner, RecordKind, SoloKind};
use serde::Serialize;

/// What an inbox entry is about: one of the run's open items, a delivery's stage, or what the
/// run's own record asks. It goes out as one string (the open item's kind, or its own).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxKind {
    Pending(PendingKind),
    /// A delivery waiting for acceptance; `unfinished` when it left work unfinished or its result
    /// held off the branch (`Review::left_unfinished`).
    Delivered {
        unfinished: bool,
    },
    /// A delivery whose result did not reach the person's branch.
    MergeBlocked,
    /// The person interrupted the lead; what the turn changed is not delivered yet.
    Held,
    Interrupted,
    Failed,
    /// A consolidation of the team memory to look at.
    Consolidated,
    ConsolidationFailed,
}

impl InboxKind {
    pub fn as_str(self) -> &'static str {
        match self {
            InboxKind::Pending(k) => k.as_str(),
            InboxKind::Delivered { .. } => "delivered",
            InboxKind::MergeBlocked => "merge_blocked",
            InboxKind::Held => "held",
            InboxKind::Interrupted => "interrupted",
            InboxKind::Failed => "failed",
            InboxKind::Consolidated => "consolidated",
            InboxKind::ConsolidationFailed => "consolidation_failed",
        }
    }

    /// Its colour in the inbox and on its team's row: red holds an agent up or is a run that
    /// failed, amber can wait (a delivery that left work unfinished too), green is a delivery to
    /// accept, gray a run that stopped.
    pub fn tone(self, can_wait: bool) -> Tone {
        match self {
            InboxKind::Delivered { unfinished: false } | InboxKind::Consolidated => Tone::Green,
            InboxKind::Delivered { unfinished: true } | InboxKind::MergeBlocked | InboxKind::Held => Tone::Amber,
            InboxKind::Interrupted => Tone::Gray,
            InboxKind::Failed | InboxKind::ConsolidationFailed => Tone::Red,
            InboxKind::Pending(_) if can_wait => Tone::Amber,
            InboxKind::Pending(_) => Tone::Red,
        }
    }
}

impl Serialize for InboxKind {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

/// One thing waiting on the person.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxEntry {
    /// `<run id>/<what>`: stable while the request is open, so a snooze or an ignore sticks to it.
    pub key: String,
    pub run: String,
    pub run_kind: RecordKind,
    /// Whose it is, so a client opens it where it lives (`/api/runs/…` or `/api/solos/…`).
    pub owner: LogOwner,
    pub goal: String,
    /// What the run is called in the lists (`card::row_title`).
    pub run_title: String,
    /// The run's team, by id, and its name now (a chat's entries say they are a chat).
    pub team: String,
    pub team_name: String,
    pub kind: InboxKind,
    /// The kind in a word or two, for a badge.
    pub label: String,
    pub title: String,
    pub text: String,
    pub sub: String,
    /// When it arrived (ms).
    pub ts: i64,
    /// Nothing is held up while it waits (the lead's own decision, a delivery, a lead that may be
    /// stuck, a run that stopped), so it may be put off. An approval, a form or a collaborator's
    /// question keeps an agent waiting, and cannot. Any entry can still be ignored.
    pub can_wait: bool,
    /// Its colour (`InboxKind::tone`).
    pub tone: Tone,
    /// Answers in one click, right in the inbox.
    pub actions: Vec<QuickAction>,
    /// Put off until then (ms), by the person.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snoozed_until: Option<i64>,
    /// The decision an open request answers (`PendingFact::decision`): what a team message in the
    /// steward's conversation is about. Empty for anything else.
    #[serde(skip)]
    pub decision: String,
}

/// What a system notification says of something new that waits on the person
/// (`GET /api/inbox`, `alerts`): an open entry, or a chat's reply waiting for an answer. The app
/// posts one for each key it has not seen and takes it back once the key is gone.
// @project-doc docs/architecture/20261031-frontend.md#notifications
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Alert {
    pub key: String,
    pub run: String,
    /// Whose it is: where the app opens it.
    pub owner: LogOwner,
    pub title: String,
    pub body: String,
}

impl Alert {
    /// Inbox entry `e`, which the person has not put off or ignored.
    pub fn of(e: &InboxEntry) -> Alert {
        let body = [e.run_title.as_str(), e.text.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>();
        Alert {
            key: e.key.clone(), run: e.run.clone(), owner: e.owner, title: e.title.clone(), body: body.join(" · ")
        }
    }

    /// Chat `row`'s reply waiting for the person to answer (`Asks::reply`); `None` for any other run.
    pub fn reply(row: &RecordRow, asks: &Asks, lang: Lang) -> Option<Alert> {
        let reply = asks.reply.as_ref().filter(|_| row.kind == RecordKind::Solo(SoloKind::Chat))?;
        let name = crate::engine::view::text(&row.snapshot["members"][0]["name"]);
        let said = janus_base::text::first_line(&crate::engine::view::plain(&reply.text));
        Some(Alert {
            key: format!("{}/reply-{}", row.id, reply.seq),
            run: row.id.clone(),
            owner: row.kind.owner(),
            title: tr!(lang, "{name} 回复了", "{name} replied"),
            body: format!("{} · {said}", crate::engine::view::row_title(row, lang)),
        })
    }
}

/// The rows the inbox reads, and what it needs to know about each.
pub struct Candidate<'a> {
    pub row: &'a RecordRow,
    pub team_name: String,
    /// Why a goal run that failed or was interrupted stopped, from its last `run.failed` or
    /// `run.interrupted`; empty for any other.
    pub why: String,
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

/// Run `c`'s entries: its open items and its latest delivery from `asks` (when its events are
/// read), and what its record asks.
// @project-doc docs/architecture/20261206-macos_screens.md#inbox
pub fn inbox_entries(c: &Candidate<'_>, asks: Option<&Asks>, words: &Words) -> Vec<InboxEntry> {
    let row = c.row;
    let entry =
        |kind: InboxKind, what: &str, label: String, title: String, text: String, sub: String, ts: i64| InboxEntry {
            key: format!("{}/{what}", row.id),
            run: row.id.clone(),
            run_kind: row.kind,
            owner: row.kind.owner(),
            goal: row.goal.clone(),
            run_title: crate::engine::view::row_title(row, words.lang),
            team: crate::engine::view::text(&row.snapshot["team"]["id"]),
            team_name: c.team_name.clone(),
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
    let mut out = vec![];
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
            ) || (f.kind == PendingKind::Question && f.subtasks.is_empty());
            e.actions = f.actions.clone();
            e.decision = f.decision.clone();
            out.push(e);
        }
        // What a delivery asks, by its stage: each delivery is its own entry, so one ignored does
        // not hide the next. Nothing while the lead or its collaborators work on it.
        if let (Some(r), Some(review)) = (&v.result, &v.review) {
            let n = r.n;
            let first_line = {
                let headline = crate::engine::view::text(&r.d["headline"]);
                let t = if headline.is_empty() { crate::engine::view::text(&r.d["summary"]) } else { headline };
                t.lines().next().unwrap_or("").to_string()
            };
            match review.stage {
                ReviewStage::Awaiting => {
                    let title = if n > 1 {
                        tr!(l, "第 {} 次交付，等你验收", "Delivery {}, waiting for your acceptance", n)
                    } else {
                        l.pick("已交付，等你验收", "Delivery awaits your review").into()
                    };
                    // What it left unfinished, counted; the other reminders only as a number.
                    // Held off the branch, it says so: accepting is what brings the result.
                    let sub = if review.held {
                        let what = match review.unfinished.any() {
                            true => review.unfinished.text.clone(),
                            false => l.pick("有没完成的", "Work left unfinished").into(),
                        };
                        tr!(
                            l,
                            "{what}，还没放进你的分支：看过后验收就放进去",
                            "{what}; not on your branch yet: accepting after a look puts it there"
                        )
                    } else if review.unfinished.any() {
                        review.unfinished.text.clone()
                    } else if review.signals.is_empty() {
                        l.pick("没有需要你看的，核对后验收", "Nothing to look at; check and accept").into()
                    } else {
                        tr!(l, "需要你看的 {} 件", "To look at: {}", review.signals.len())
                    };
                    let label = l.pick("等你验收", "Ready to Accept").into();
                    out.push(entry(
                        InboxKind::Delivered { unfinished: review.left_unfinished() },
                        &format!("delivered-{n}"),
                        label,
                        title,
                        first_line,
                        sub,
                        r.ts,
                    ));
                }
                ReviewStage::Blocked => {
                    let sub = if review.conflict {
                        l.pick(
                            "让负责人再解决冲突；忽略的话这一版不会进你的分支",
                            "Let the lead resolve the conflict again; if ignored, this version never reaches your branch",
                        )
                    } else {
                        l.pick(
                            "处理好挡路的东西再合并；忽略的话这一版不会进你的分支",
                            "Clear what is in the way, then merge; if ignored, this version never reaches your branch",
                        )
                    };
                    let title = l.pick("结果没进你的分支", "The result is not on your branch").into();
                    let label = l.pick("结果没进分支", "Not on branch").into();
                    let note = crate::engine::view::text(&r.d["merge"]["note"]);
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
    match (row.kind, row.status) {
        (RecordKind::Solo(SoloKind::Chat) | RecordKind::Solo(SoloKind::Loop), _) => {}
        // A consolidation of the team memory asks only to be looked at, and is ignored once seen.
        // @project-doc docs/domains/20261123-team_memory.md#memory_review
        (RecordKind::Solo(SoloKind::Consolidation), RecordStatus::Delivered) => out.push(entry(
            InboxKind::Consolidated,
            "consolidated",
            l.pick("整理好了", "Consolidated").into(),
            l.pick("团队记忆整理好了", "Team memory consolidated").into(),
            String::new(),
            l.pick("看看改了什么，看过就忽略", "See what changed, then ignore it").into(),
            at,
        )),
        (RecordKind::Solo(SoloKind::Consolidation), RecordStatus::Interrupted | RecordStatus::Failed) => {
            out.push(entry(
                InboxKind::ConsolidationFailed,
                "consolidation_failed",
                l.pick("没整理完", "Not finished").into(),
                l.pick("团队记忆没整理完", "Team memory not fully consolidated").into(),
                String::new(),
                l.pick(
                    "已经改的保留；可以在团队页重新整理",
                    "Changes so far stay; consolidate again from the team page",
                )
                .into(),
                at,
            ))
        }
        (RecordKind::Goal, RecordStatus::Interrupted) => out.push(entry(
            InboxKind::Interrupted,
            "interrupted",
            l.pick("已中断", "Interrupted").into(),
            l.pick("已中断，可以从中断处继续", "Interrupted and ready to resume").into(),
            c.why.clone(),
            l.pick("继续，或者忽略", "Resume the run or ignore it").into(),
            at,
        )),
        (RecordKind::Goal, RecordStatus::Failed) => out.push(entry(
            InboxKind::Failed,
            "failed",
            l.pick("失败了", "Failed").into(),
            l.pick("失败了，可以从中断处继续", "Failed and ready to resume").into(),
            c.why.clone(),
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
