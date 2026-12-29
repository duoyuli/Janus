//! One thing waiting on the person in the inbox (`InboxEntry`), and what it is about
//! (`InboxKind`): an open item, a delivery's stage, or what a record's own row asks. The inbox
//! gathers them (`inbox`); the steward reads them.

use crate::pending::{PendingKind, QuickAction};
use crate::record::{LogOwner, RecordKind};
use janus_base::pill::Tone;
use serde::Serialize;

/// What an inbox entry is about: one of the run's open items, a delivery's stage, or what the
/// run's own record asks. It goes out as one string (the open item's kind, or its own).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxKind {
    Pending(PendingKind),
    /// A delivery the person has not looked at; `unfinished` when it left work unfinished or its result
    /// held off the branch (`Review::left_unfinished`).
    Delivered {
        unfinished: bool,
    },
    /// A delivery whose result did not reach the person's branch.
    MergeBlocked,
    /// A chat a Loop opened has changes in its copy that are not on the person's branch: nobody was there
    /// when it made them.
    LeftInCopy,
    /// The person interrupted the lead; what the turn changed is not delivered yet.
    Held,
    Interrupted,
    Failed,
    /// A consolidation of the project memory to look at.
    Consolidated,
    ConsolidationFailed,
}

impl InboxKind {
    /// Whether it is a request of a session that the page of the chat which dispatched the record shows
    /// too, to be answered on either.
    pub fn shown_by_dispatcher(self) -> bool {
        matches!(self, InboxKind::Pending(PendingKind::Question | PendingKind::Approval | PendingKind::Input))
    }

    /// Whether it says how the work went, which the chat that dispatched it is told and takes on. One that
    /// broke off with Janus goes on by itself, or waits for the person to say so.
    pub fn told_to_dispatcher(self) -> bool {
        matches!(
            self,
            InboxKind::Delivered { .. }
                | InboxKind::MergeBlocked
                | InboxKind::LeftInCopy
                | InboxKind::Held
                | InboxKind::Failed
        )
    }

    pub fn as_str(self) -> &'static str {
        match self {
            InboxKind::Pending(k) => k.as_str(),
            InboxKind::Delivered { .. } => "delivered",
            InboxKind::MergeBlocked => "merge_blocked",
            InboxKind::LeftInCopy => "left_in_copy",
            InboxKind::Held => "held",
            InboxKind::Interrupted => "interrupted",
            InboxKind::Failed => "failed",
            InboxKind::Consolidated => "consolidated",
            InboxKind::ConsolidationFailed => "consolidation_failed",
        }
    }

    /// Its colour in the inbox and on its project's row: red holds an agent up or is a run that
    /// failed, amber can wait (a delivery that left work unfinished too), green is a delivery to look
    /// at, gray a run that stopped.
    pub fn tone(self, can_wait: bool) -> Tone {
        match self {
            InboxKind::Delivered { unfinished: false } | InboxKind::Consolidated => Tone::Green,
            InboxKind::Delivered { unfinished: true }
            | InboxKind::MergeBlocked
            | InboxKind::LeftInCopy
            | InboxKind::Held => Tone::Amber,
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

/// The key of the entry of run `run`'s `n`th delivery: the next delivery is another entry, to be seen
/// anew.
pub fn delivered_key(run: &str, n: usize) -> String {
    format!("{run}/delivered-{n}")
}

/// A record an entry opens.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct At {
    pub id: String,
    pub owner: LogOwner,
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
    /// Where it opens when that is not `run`: the chat that dispatched it shows what it waits for too,
    /// with what led to it. The answer still goes to `run`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<At>,
    pub goal: String,
    /// What the run is called in the lists (`card::row_title`).
    pub run_title: String,
    /// The run's project, by id, and its name now (a chat's entries say they are a chat).
    pub project: String,
    pub project_name: String,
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
    /// The decision an open request answers (`PendingFact::decision`): what a project message in the
    /// steward's conversation is about. Empty for anything else.
    #[serde(skip)]
    pub decision: String,
}

/// The inbox's open entries, as the steward reads them: what waits now, newest first, and what
/// the person put off, the soonest back first.
#[derive(Clone, Debug, Default)]
pub struct InboxLists {
    pub pending: Vec<InboxEntry>,
    pub later: Vec<InboxEntry>,
}

/// What a system notification says of something new that waits on the person
/// (`GET /api/inbox`, `alerts`): an open entry, or a chat's reply waiting for an answer. The app
/// posts one for each key it has not seen and takes it back once the key is gone.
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
        let (run, owner) = e.at.as_ref().map_or((&e.run, e.owner), |at| (&at.id, at.owner));
        Alert { key: e.key.clone(), run: run.clone(), owner, title: e.title.clone(), body: body.join(" · ") }
    }
}

/// One record's part of the inbox, as the record's view works it out: its entries, the reply of a
/// chat waiting for the person, and whether its events were read for them (the view keeps the
/// folds of those).
#[derive(Clone, Debug, Default)]
pub struct RecordEntries {
    pub entries: Vec<InboxEntry>,
    pub reply: Option<Alert>,
    pub read: bool,
}
