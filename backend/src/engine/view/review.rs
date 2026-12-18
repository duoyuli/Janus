//! Reviewing a delivery: where the run stands after its latest one (`ReviewStage`), what in it
//! the person should look at before accepting (`Signal`), and what they asked for in its round.

use super::{DeliveryView, RequestKind, RunState, SessionTurn, list, text, texts, truthy};
use crate::base::pill::Tone;
use crate::engine::record::status::RecordStatus;
use crate::team::run::model::status::{MergeState, SubtaskStatus};
use serde::Serialize;
use std::collections::BTreeSet;

crate::base::wire::wire_enum! {
    /// Where a run stands after a delivery: the delivery is reviewed in full only while it waits
    /// for the person (`awaiting`, `blocked`); otherwise the page says who it waits on now.
    pub enum ReviewStage {
        /// The latest delivery waits for acceptance.
        Awaiting = "awaiting",
        /// The merge conflicted; the lead resolves it, then delivers again.
        Resolving = "resolving",
        /// The result is not on the branch and the person decides (`Review::conflict` says whether
        /// it is a conflict to hand back to the lead, or something on their side in the way).
        Blocked = "blocked",
        /// The lead works on what the person asked after the delivery.
        LeadWorking = "lead_working",
        /// Subtasks the lead handed out after the delivery are at work.
        TeamWorking = "team_working",
        Accepted = "accepted",
        /// Something waits for the person's answer (an approval, a form, a question).
        Asking = "asking",
        /// The person interrupted the lead and holds it.
        Held = "held",
        /// The run stopped after its delivery (interrupted, failed).
        Stopped = "stopped",
    }
}

crate::base::wire::wire_enum! {
    /// One thing in a delivery the person should look at.
    pub enum SignalKind {
        /// A question the lead leaves for the person (`text`).
        Decision = "decision",
        /// A risk Janus found (`text`, about `subtask` if any).
        Risk = "risk",
        /// `count` acceptance criteria of `subtask` did not pass.
        FailedChecks = "failed_checks",
        /// `subtask`'s result disagrees with the working directory in `count` places (`lines`).
        TraceGaps = "trace_gaps",
        /// `subtasks` changed files and no independent verification checks them.
        Unverified = "unverified",
        /// The lead changed `count` files itself (`lines`): no subtask's acceptance covers them.
        LeadEdits = "lead_edits",
        /// What `subtask`'s traces showed that is no mismatch (`lines`): files it changed outside
        /// the working directory.
        TraceNotes = "trace_notes",
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Signal {
    /// `lead` for the lead's own questions, `janus` for what Janus found.
    pub source: &'static str,
    pub kind: SignalKind,
    /// What to look at, in the person's language (`words`).
    pub text: String,
    /// Where to look, or what the lead says about it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// The subtask it is about, to open.
    pub subtask: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subtasks: Vec<String>,
    pub count: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// About work the delivery left unfinished (`Unfinished`): a subtask that failed or never ran,
    /// a verification that did not pass. The rest are listed the same, but colour nothing.
    pub serious: bool,
}

impl Signal {
    fn janus(kind: SignalKind) -> Signal {
        Signal {
            source: "janus",
            kind,
            serious: false,
            text: String::new(),
            detail: String::new(),
            subtask: None,
            subtasks: vec![],
            count: 0,
            lines: vec![],
        }
    }
}

/// What a delivery left unfinished, from its acceptance records: the reminders that colour its
/// status and are counted in the inbox. The others (no independent verification, the lead's own
/// edits, files outside the working directory, …) are listed and colour nothing.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unfinished {
    /// Subtasks that failed (a verification's own subtask counts among `verifications`).
    pub failed: usize,
    /// Subtasks that never ran: still waiting, or blocked by a dependency.
    pub not_run: usize,
    /// Independent verifications that did not pass: rejected, inconclusive, or not done. One the
    /// lead cancelled (with the subtask it checks, or on its own) is the lead's call, not work left.
    pub verifications: usize,
    /// The three in the person's words (`words`); empty when there is nothing.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The subtasks they are about: a risk or a failed check about one of them is serious.
    #[serde(skip)]
    subtasks: BTreeSet<String>,
}

impl Unfinished {
    pub fn any(&self) -> bool {
        self.failed + self.not_run + self.verifications > 0
    }

    fn of(d: &serde_json::Value) -> Unfinished {
        Unfinished::of_records(list(&d["acceptance"]))
    }

    /// From acceptance records as a delivery writes them (`subtask`, `status`, and each of its
    /// `verifications` with its `subtask`, `status` and whether it `passed`). A delivery counts its round's;
    /// bringing the result back counts every subtask since the last merge-back.
    pub(crate) fn of_records(records: &[serde_json::Value]) -> Unfinished {
        let verifiers: BTreeSet<String> =
            records.iter().flat_map(|a| list(&a["verifications"]).iter().map(|v| text(&v["subtask"]))).collect();
        let mut u = Unfinished::default();
        let mut unpassed = BTreeSet::new();
        for a in records {
            let id = text(&a["subtask"]);
            if !verifiers.contains(&id) {
                let counted = match SubtaskStatus::parse(&text(&a["status"])) {
                    Some(SubtaskStatus::Failed) => Some(&mut u.failed),
                    Some(SubtaskStatus::Pending | SubtaskStatus::Running | SubtaskStatus::Blocked) => {
                        Some(&mut u.not_run)
                    }
                    _ => None,
                };
                if let Some(n) = counted {
                    *n += 1;
                    u.subtasks.insert(id.clone());
                }
            }
            let cancelled = |v: &serde_json::Value| {
                SubtaskStatus::parse(&text(&v["status"])) == Some(SubtaskStatus::SkippedByDecision)
            };
            for v in list(&a["verifications"]).iter().filter(|v| v["passed"] != true && !cancelled(v)) {
                unpassed.insert(text(&v["subtask"]));
                u.subtasks.insert(id.clone());
            }
        }
        u.verifications = unpassed.len();
        u
    }
}

/// Whether delivery `d`, not accepted yet, left work unfinished or its result held off the
/// branch: what turns a delivery waiting for acceptance amber (`Review::left_unfinished`), for a
/// list that reads the delivery alone.
pub fn left_unfinished(d: &serde_json::Value) -> bool {
    Unfinished::of(d).any() || MergeState::parse(&text(&d["merge"]["state"])) == Some(MergeState::Held)
}

/// The accept button of a delivery under review, in the person's words (`words`).
#[derive(Clone, Debug, Default, Serialize)]
pub struct AcceptButton {
    pub label: String,
    /// What it does, when the label alone does not say.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub help: String,
}

/// A request the person made in a delivery's round.
#[derive(Clone, Debug, Serialize)]
pub struct Asked {
    pub seq: i64,
    pub text: String,
}

/// The latest delivery's review.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub stage: ReviewStage,
    /// At `blocked`: still conflicting after the lead tried (it goes back to the lead), rather
    /// than something on the person's side in the way.
    pub conflict: bool,
    /// Reviewed in full, with its actions: while it waits for the person (`awaiting`, `blocked`).
    /// The other stages fold it to one line that says who it waits on.
    pub full: bool,
    /// Its colour: green while it waits for acceptance, amber where the person decides how it goes
    /// on (`blocked`, `held`), gray at the other stages.
    pub tone: Tone,
    /// The merge did not bring the result to the person's branch and the person decides what
    /// happens next (`conflict`, `blocked`, `held`), and has not accepted it since: the merge note
    /// is drawn as a warning.
    pub merge_waits: bool,
    /// The result waits in the run's worktree because the work since the last merge-back left
    /// something unfinished (`MergeState::Held`), and the person has not accepted it yet
    /// (`held_off_branch`): accepting brings it to the branch.
    pub held: bool,
    /// The accept button in the person's words (`words`): what accepting does at this stage.
    pub accept: AcceptButton,
    /// What the person should look at, in order: the lead's questions first, then what Janus
    /// found, what the delivery left unfinished before the rest. The executors' own risks stay
    /// with their subtasks.
    pub signals: Vec<Signal>,
    /// What the delivery left unfinished: while it waits for acceptance, the run card says so in
    /// amber and the inbox counts it.
    pub unfinished: Unfinished,
    /// What the person asked the lead for in this round; nothing for the first delivery.
    pub requests: Vec<Asked>,
}

impl Review {
    /// It left work unfinished, or its result waits off the branch for that (`held`): while it
    /// waits for acceptance the run card, the inbox entry and the run's row in the lists say so
    /// in amber.
    pub fn left_unfinished(&self) -> bool {
        self.unfinished.any() || self.held
    }
}

/// The review of the run's latest delivery; `None` before the first one, and for a chat, a Loop
/// or a consolidation. `live`: the run is in the service's memory.
// @project-doc docs/architecture/20261206-macos_run_page.md#review
pub fn review(s: &RunState, live: bool) -> Option<Review> {
    let r = s.result().filter(|_| !s.run.kind.solo().is_some())?;
    let (stage, conflict) = stage(s, r, live);
    let requests = s.round_requests(r).into_iter().map(|(seq, text)| Asked { seq, text }).collect();
    let unfinished = Unfinished::of(&r.d);
    let held = held_off_branch(r);
    let tone = match stage {
        ReviewStage::Awaiting if unfinished.any() || held => Tone::Amber,
        ReviewStage::Awaiting => Tone::Green,
        ReviewStage::Blocked | ReviewStage::Held => Tone::Amber,
        _ => Tone::Gray,
    };
    let merge_waits = r.accepted.is_none()
        && matches!(
            MergeState::parse(&text(&r.d["merge"]["state"])),
            Some(MergeState::Conflict | MergeState::Blocked | MergeState::Held)
        );
    Some(Review {
        stage,
        conflict,
        full: matches!(stage, ReviewStage::Awaiting | ReviewStage::Blocked),
        tone,
        merge_waits,
        held,
        accept: AcceptButton::default(),
        signals: signals(r, &unfinished),
        unfinished,
        requests,
    })
}

/// Delivery `r`'s result waits in the worktree for what was left unfinished
/// (`MergeState::Held`), and the person has not accepted it since: accepting brought it back,
/// whatever the run does after. The one rule for the review, the run page and its Git line.
pub(super) fn held_off_branch(r: &DeliveryView) -> bool {
    r.accepted.is_none() && MergeState::parse(&text(&r.d["merge"]["state"])) == Some(MergeState::Held)
}

fn stage(s: &RunState, r: &DeliveryView, live: bool) -> (ReviewStage, bool) {
    let asking = |left: bool| {
        s.inbox.iter().any(|i| match i.kind {
            // The lead's own question (no subtask) left with a delivery is one of its decisions:
            // the review lists it, and accepting settles it.
            RequestKind::Question => left || i.subtask.is_some(),
            RequestKind::Approval | RequestKind::Input => true,
            RequestKind::Session => i.subtask.is_some(),
        })
    };
    match s.run.status {
        Some(RecordStatus::Running | RecordStatus::Starting) => {
            return (if asking(true) { ReviewStage::Asking } else { ReviewStage::TeamWorking }, false);
        }
        Some(RecordStatus::Delivered | RecordStatus::Accepted) => {}
        _ => return (ReviewStage::Stopped, false),
    }
    if asking(false) {
        return (ReviewStage::Asking, false);
    }
    let merge = MergeState::parse(&text(&r.d["merge"]["state"]));
    if merge == Some(MergeState::Resolving) {
        return (ReviewStage::Resolving, false);
    }
    // Without the run in memory no lead session is there: a restart cut its turn off.
    let turn = if live { s.lead_turn() } else { SessionTurn { person: false, idle: true } };
    if turn.person {
        return (if turn.idle { ReviewStage::Held } else { ReviewStage::LeadWorking }, false);
    }
    if !turn.idle {
        return (ReviewStage::LeadWorking, false);
    }
    if s.run.status == Some(RecordStatus::Accepted) {
        return (ReviewStage::Accepted, false);
    }
    if let Some(m @ (MergeState::Conflict | MergeState::Blocked)) = merge {
        return (ReviewStage::Blocked, m == MergeState::Conflict);
    }
    (ReviewStage::Awaiting, false)
}

/// What the person should look at in delivery `r`, which left `unfinished`.
fn signals(r: &DeliveryView, unfinished: &Unfinished) -> Vec<Signal> {
    let d = &r.d;
    let mut out: Vec<Signal> = texts(&d["decisions"])
        .into_iter()
        .map(|q| Signal { source: "lead", text: q, ..Signal::janus(SignalKind::Decision) })
        .collect();
    for risk in list(&d["risks"]) {
        let says = text(&risk["text"]);
        if !says.is_empty() {
            let subtask = risk["subtask"].as_str().map(str::to_owned);
            let serious = subtask.as_ref().is_some_and(|t| unfinished.subtasks.contains(t));
            out.push(Signal { text: says, subtask, serious, ..Signal::janus(SignalKind::Risk) });
        }
    }
    let records: Vec<_> = list(&d["acceptance"]).iter().filter(|a| !text(&a["subtask"]).is_empty()).collect();
    for a in &records {
        let subtask = text(&a["subtask"]);
        let failed = a["criteria"].as_i64().unwrap_or(0) - a["passed"].as_i64().unwrap_or(0);
        if failed > 0 || list(&a["checks"]).iter().any(|c| c["passed"] != true) {
            out.push(Signal {
                serious: unfinished.subtasks.contains(&subtask),
                subtask: Some(subtask.clone()),
                count: failed.max(1) as usize,
                ..Signal::janus(SignalKind::FailedChecks)
            });
        }
        let gaps = texts(&a["traceGaps"]);
        if !gaps.is_empty() {
            out.push(Signal {
                subtask: Some(subtask.clone()),
                count: gaps.len(),
                lines: gaps,
                ..Signal::janus(SignalKind::TraceGaps)
            });
        }
        let notes = texts(&a["traceNotes"]);
        if !notes.is_empty() {
            out.push(Signal {
                subtask: Some(subtask),
                count: notes.len(),
                lines: notes,
                ..Signal::janus(SignalKind::TraceNotes)
            });
        }
    }
    let unverified: Vec<String> =
        records.iter().filter(|a| truthy(&a["unverified"])).map(|a| text(&a["subtask"])).collect();
    if !unverified.is_empty() {
        let subtask = (unverified.len() == 1).then(|| unverified[0].clone());
        out.push(Signal {
            subtask,
            count: unverified.len(),
            subtasks: unverified,
            ..Signal::janus(SignalKind::Unverified)
        });
    }
    let edits = texts(&d["leadEdits"]);
    if !edits.is_empty() {
        out.push(Signal { count: edits.len(), lines: edits, ..Signal::janus(SignalKind::LeadEdits) });
    }
    // The lead's questions stay first; what was left unfinished comes before the rest.
    out.sort_by_key(|s| (s.kind != SignalKind::Decision, !s.serious));
    out
}
