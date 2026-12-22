//! Reviewing a delivery: where the run stands after its latest one (`ReviewStage`), what in it
//! the person should look at before accepting (`Signal`), and what they asked for in its round.

use super::{DeliveryView, RequestKind, RunInfo, RunState, SessionTurn, list, text, texts};
use janus_base::pill::Tone;
use janus_model::record::status::RecordStatus;
use janus_model::run::critique::{self, Missing};
use janus_model::run::issues::Issue;
use janus_model::run::status::MergeState;
use janus_model::run::unfinished::Unfinished;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

janus_base::wire_enum! {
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
        ProjectWorking = "project_working",
        Accepted = "accepted",
        /// Something waits for the person's answer (an approval, a form, a question).
        Asking = "asking",
        /// The person interrupted the lead and holds it.
        Held = "held",
        /// The run stopped after its delivery (interrupted, failed).
        Stopped = "stopped",
    }
}

janus_base::wire_enum! {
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
        /// Something found wrong that is still so (`text`, about `subtask` if any), with why the lead
        /// leaves it when it does.
        Issue = "issue",
        /// Nobody critiqued the result, or not after its last change (`text`).
        NotCritiqued = "not_critiqued",
        /// Those who critiqued it run on the same kind of Agent as those who did the work.
        SameKind = "same_kind",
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
    pub count: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// About work the delivery left unfinished (`Unfinished`): a subtask that failed or never ran,
    /// an issue still open. The rest are listed the same, but colour nothing.
    pub serious: bool,
    /// The issue it is, for `words` to say where it comes from.
    #[serde(skip)]
    pub issue: Option<Issue>,
    /// Why nobody critiqued it, for `words`.
    #[serde(skip)]
    pub missing: Option<Missing>,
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
            count: 0,
            lines: vec![],
            issue: None,
            missing: None,
        }
    }
}

/// The accept button of a delivery under review, in the person's words (`words`).
#[derive(Clone, Debug, Default, Serialize)]
pub struct AcceptButton {
    pub label: String,
    /// What it does, when the label alone does not say.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub help: String,
}

/// Putting a result that is on no branch on a new one now, in the person's words (`words`): what
/// the person can do besides accepting it or leaving it with the lead.
#[derive(Clone, Debug, Serialize)]
pub struct NewBranch {
    /// The branch offered: the run's own new one, or the one its result went to before.
    pub branch: String,
    pub label: String,
    pub help: String,
    /// The request body of `POST /api/runs/{id}/actions` that does it; another name may take the
    /// place of `branch` in it.
    pub body: Value,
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
    /// Offered while the delivery waits for the person with its result on no branch.
    pub new_branch: Option<NewBranch>,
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
    let full = matches!(stage, ReviewStage::Awaiting | ReviewStage::Blocked);
    let merge_waits = r.accepted.is_none()
        && matches!(MergeState::of_delivery(&r.d), Some(MergeState::Conflict | MergeState::Blocked | MergeState::Held));
    Some(Review {
        stage,
        conflict,
        full,
        tone,
        merge_waits,
        held,
        accept: AcceptButton::default(),
        new_branch: (full && merge_waits).then(|| new_branch(&s.run)),
        signals: signals(r, &unfinished),
        unfinished,
        requests,
    })
}

fn new_branch(r: &RunInfo) -> NewBranch {
    let used = r.last_merge.as_ref().map(|m| m.branch.as_str()).filter(|b| *b == r.target && *b != r.branch);
    let branch = used.unwrap_or(&r.own_branch).to_string();
    let body = json!({ "type": "mergeTarget", "branch": branch, "now": true });
    NewBranch { branch, label: String::new(), help: String::new(), body }
}

/// Delivery `r`'s result waits in the worktree for what was left unfinished
/// (`MergeState::Held`), and the person has not accepted it since: accepting brought it back,
/// whatever the run does after. The one rule for the review, the run page and its Git line.
pub(super) fn held_off_branch(r: &DeliveryView) -> bool {
    r.accepted.is_none() && MergeState::of_delivery(&r.d) == Some(MergeState::Held)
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
            return (if asking(true) { ReviewStage::Asking } else { ReviewStage::ProjectWorking }, false);
        }
        Some(RecordStatus::Delivered | RecordStatus::Accepted) => {}
        _ => return (ReviewStage::Stopped, false),
    }
    if asking(false) {
        return (ReviewStage::Asking, false);
    }
    let merge = MergeState::of_delivery(&r.d);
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
    for i in list(&d["issues"]).iter().filter_map(|i| Issue::deserialize(i).ok()) {
        out.push(Signal {
            text: i.what.clone(),
            subtask: i.subtask.clone(),
            serious: true,
            issue: Some(i),
            ..Signal::janus(SignalKind::Issue)
        });
    }
    let critique = critique::Summary::of(d);
    if let Some(missing) = critique.and_then(|c| c.missing) {
        out.push(Signal { missing: Some(missing), ..Signal::janus(SignalKind::NotCritiqued) });
    }
    if critique.is_some_and(|c| c.same_kind) {
        out.push(Signal::janus(SignalKind::SameKind));
    }
    for risk in list(&d["risks"]) {
        let says = text(&risk["text"]);
        if !says.is_empty() {
            let subtask = risk["subtask"].as_str().map(str::to_owned);
            let serious = subtask.as_ref().is_some_and(|t| unfinished.is_about(t));
            out.push(Signal { text: says, subtask, serious, ..Signal::janus(SignalKind::Risk) });
        }
    }
    let records: Vec<_> = list(&d["acceptance"]).iter().filter(|a| !text(&a["subtask"]).is_empty()).collect();
    for a in &records {
        let subtask = text(&a["subtask"]);
        let failed = a["criteria"].as_i64().unwrap_or(0) - a["passed"].as_i64().unwrap_or(0);
        if failed > 0 || list(&a["checks"]).iter().any(|c| c["passed"] != true) {
            out.push(Signal {
                serious: unfinished.is_about(&subtask),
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
    let edits = texts(&d["leadEdits"]);
    if !edits.is_empty() {
        out.push(Signal { count: edits.len(), lines: edits, ..Signal::janus(SignalKind::LeadEdits) });
    }
    // The lead's questions stay first; what was left unfinished comes before the rest.
    out.sort_by_key(|s| (s.kind != SignalKind::Decision, !s.serious));
    out
}
