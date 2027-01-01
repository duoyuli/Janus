//! Reviewing a delivery: where the run stands after its latest one (`ReviewStage`), what in it
//! is still to settle (what is not resolved, the decisions left to the person).

use super::{DeliveryView, RequestKind, RunState, SessionTurn, list, text, texts};
use janus_base::pill::Tone;
use janus_model::record::status::RecordStatus;
use janus_model::run::critique;
use janus_model::run::issues::Issue;
use janus_model::run::status::MergeState;
use janus_model::run::unfinished::{NotDone, Unfinished, left_unfinished};
use serde::{Deserialize, Serialize};

janus_base::wire_enum! {
    /// Where a run stands after a delivery: the delivery is shown in full while nothing goes on
    /// after it (`delivered`, `blocked`); otherwise the page says who it waits on now.
    pub enum ReviewStage {
        /// The run rests at its latest delivery.
        Delivered = "delivered",
        /// The merge conflicted; the lead resolves it, then delivers again.
        Resolving = "resolving",
        /// The result is not on the branch and the person decides (`Review::conflict` says whether
        /// it is a conflict the lead left as it was, or something on their side in the way).
        Blocked = "blocked",
        /// The lead works on what the person asked after the delivery.
        LeadWorking = "lead_working",
        /// Subtasks the lead handed out after the delivery are at work, or the round's result is being
        /// critiqued.
        ProjectWorking = "project_working",
        /// Something waits for the person's answer (an approval, a form, a question).
        Asking = "asking",
        /// The person interrupted the lead and holds it.
        Held = "held",
        /// The run stopped after its delivery (interrupted, failed).
        Stopped = "stopped",
    }
}

/// The latest delivery's review.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub stage: ReviewStage,
    /// At `blocked`: still conflicting after the lead tried (it goes back to the lead), rather
    /// than something on the person's side in the way.
    pub conflict: bool,
    /// Shown in full: while nothing goes on after it (`delivered`, `blocked`). The other stages fold it to one line that says who it waits on.
    pub full: bool,
    /// Its colour: green once delivered with nothing left unfinished, amber where the person decides how it goes
    /// on (`blocked`, `held`), gray at the other stages.
    pub tone: Tone,
    /// The merge did not bring the result to the person's branch and the person decides what
    /// happens next (`conflict`, `blocked`, `held`), or it waits for another run (`waiting`): the merge note's first line is drawn as a warning.
    pub merge_waits: bool,
    /// Where the result is, as the delivery says it, a line each: for one on no branch, that it is
    /// not and why, then what happens next.
    pub merge_note: Vec<String>,
    /// The result waits in the run's worktree, or in the person's folder uncommitted, because the work since the last merge-back left
    /// something unfinished (`MergeState::Held`), until the person asks for it.
    pub held: bool,
    /// The run changed the person's folder itself, where the result is committed rather than merged.
    #[serde(skip)]
    pub direct: bool,
    /// The person's words the result was merged by (`words`: 「依据你说的：…」); empty for one a
    /// delivery merged by itself.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub asked: String,
    /// The person took what is unresolved as it is, by asking for the merge.
    #[serde(skip)]
    pub settled: bool,
    /// What the lead leaves for the person to decide, in its words. The app draws the cards they are
    /// answered with (`RecordView::cards`).
    #[serde(skip)]
    pub decisions: Vec<String>,
    /// How much is not resolved, and how many known gaps there are, in one line (`words`): which, and the person's say on each, is on the page
    /// Janus publishes with the delivery (`Page::issues_page`). Empty when there is nothing.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unresolved: String,
    /// How the result was critiqued, when there is something to know of it: nobody did, or not
    /// after its last change, or those who did run on the same kind of Agent as those who did the
    /// work. Empty otherwise.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub critique_note: String,
    /// What the delivery left unfinished: the run card says so in amber and the inbox counts it.
    pub unfinished: Unfinished,
    /// The issues still open, the known gaps among them, and the subtasks of its round without a result.
    #[serde(skip)]
    pub issues: Vec<Issue>,
    #[serde(skip)]
    pub not_done: Vec<NotDone>,
    #[serde(skip)]
    pub critique: Option<critique::Summary>,
}

impl Review {
    /// It left work unfinished that the person has not taken as it is, or its result waits off the
    /// branch for that (`held`): the run card, the inbox entry and the run's row in the lists say
    /// so in amber.
    pub fn left_unfinished(&self) -> bool {
        self.unfinished.any() && !self.settled || self.held
    }

    /// How many things it puts before the person besides the result: what to decide, and what is
    /// not resolved. A known gap is told on the card and asks nothing.
    pub fn to_look_at(&self) -> usize {
        self.decisions.len() + self.issues.len() - self.known_gaps() + self.not_done.len()
    }

    /// How many known gaps the delivery tells of.
    pub fn known_gaps(&self) -> usize {
        self.issues.iter().filter(|i| i.known_gap()).count()
    }
}

/// The review of the run's latest delivery; `None` before the first one, and for a chat, a Loop
/// or a consolidation. `live`: the run is in the service's memory. `no_lead`: its lead can lead no more
/// (`Words::cannot_lead`).
pub fn review(s: &RunState, live: bool, no_lead: bool) -> Option<Review> {
    let r = s.result().filter(|_| !s.run.kind.solo().is_some())?;
    let merge = merge_state(r, no_lead);
    let (stage, conflict) = stage(s, live, merge);
    let unfinished = Unfinished::of(&r.d);
    let held = held_off_branch(r);
    let settled = r.d["merge"]["settled"] == true;
    let tone = match stage {
        ReviewStage::Delivered if left_unfinished(&r.d) => Tone::Amber,
        ReviewStage::Delivered => Tone::Green,
        ReviewStage::Blocked | ReviewStage::Held => Tone::Amber,
        _ => Tone::Gray,
    };
    let full = matches!(stage, ReviewStage::Delivered | ReviewStage::Blocked);
    let merge_waits = merge.is_some_and(MergeState::waits_for_person);
    Some(Review {
        stage,
        conflict,
        full,
        tone,
        merge_waits,
        merge_note: text(&r.d["merge"]["note"]).lines().map(str::to_owned).collect(),
        held,
        direct: !s.run.direct.is_empty(),
        asked: text(&r.d["merge"]["asked"]),
        settled,
        decisions: texts(&r.d["decisions"]),
        unresolved: String::new(),
        critique_note: String::new(),
        issues: list(&r.d["issues"]).iter().filter_map(|i| Issue::deserialize(i).ok()).collect(),
        not_done: NotDone::of(&r.d),
        critique: critique::Summary::of(&r.d),
        unfinished,
    })
}

/// Delivery `r`'s result is kept off the branch for what was left unfinished (`MergeState::Held`).
fn held_off_branch(r: &DeliveryView) -> bool {
    MergeState::of_delivery(&r.d) == Some(MergeState::Held)
}

/// How delivery `r`'s result stands with the branch. A conflict nobody resolves any more (`no_lead`) is
/// the person's to deal with.
fn merge_state(r: &DeliveryView, no_lead: bool) -> Option<MergeState> {
    match MergeState::of_delivery(&r.d) {
        Some(MergeState::Resolving) if no_lead => Some(MergeState::Conflict),
        merge => merge,
    }
}

fn stage(s: &RunState, live: bool, merge: Option<MergeState>) -> (ReviewStage, bool) {
    let asking = |left: bool| {
        s.inbox.iter().any(|i| match i.kind {
            // The lead's own question (no subtask) left with a delivery is one of its decisions:
            // the review lists it.
            RequestKind::Question => left || i.subtask.is_some(),
            RequestKind::Approval | RequestKind::Input => true,
            RequestKind::Session => i.subtask.is_some(),
        })
    };
    match s.run.status {
        Some(RecordStatus::Running | RecordStatus::Starting) => {
            return (if asking(true) { ReviewStage::Asking } else { ReviewStage::ProjectWorking }, false);
        }
        Some(RecordStatus::Delivered) => {}
        _ => return (ReviewStage::Stopped, false),
    }
    if asking(false) {
        return (ReviewStage::Asking, false);
    }
    if merge == Some(MergeState::Resolving) {
        return (ReviewStage::Resolving, false);
    }
    // Without the run in memory no lead session is there: a restart cut its turn off.
    let turn = if live { s.lead_turn() } else { SessionTurn { idle: true, ..SessionTurn::OPENED } };
    if turn.person {
        return (if turn.idle { ReviewStage::Held } else { ReviewStage::LeadWorking }, false);
    }
    if !turn.idle {
        return (ReviewStage::LeadWorking, false);
    }
    if let Some(m @ (MergeState::Conflict | MergeState::Blocked)) = merge {
        return (ReviewStage::Blocked, m == MergeState::Conflict);
    }
    (ReviewStage::Delivered, false)
}
