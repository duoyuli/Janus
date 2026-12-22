//! What was said in a delivered run that its memories may have missed, as a consolidation is told
//! it and the follow-up it leaves names it: the person's messages and answers, the requests they
//! turned down, the lead's rework, the checks that did not pass and the issues found, each with who said it and to
//! whom (the run's digital employee, and the subtask it was about).

use super::*;
use janus_kernel::records::RecordsDb;
use janus_model::record::log::Event;
use janus_model::run::event_data::failures_in;
use janus_session::RecordSnapshot;

/// How much of what was said in one run is told, and of one thing said, in characters.
const SAID_MAX: usize = 1500;
const SAID_ITEM_MAX: usize = 300;

/// The events `said_in` reads: what was said, and who each subtask went to.
const SAID_EVENTS: &[EventKind] = &[
    EventKind::UserMessage,
    EventKind::QuestionAnswered,
    EventKind::InputAnswered,
    EventKind::ApprovalRequested,
    EventKind::ApprovalDenied,
    EventKind::SubtaskReopened,
    EventKind::AttemptFailed,
    EventKind::IssueRaised,
    EventKind::SubtaskAssigned,
    EventKind::AttemptStarted,
];

impl Memories {
    /// What was said in a delivered run that its memories may have missed, oldest first: the
    /// person's messages and answers (not the one that repeats the goal), the requests they turned
    /// down (what was asked), the lead's instructions for rework, the checks that did not
    /// pass and the issues found.
    /// Each says whom it was for: the subtask it was about and the member that subtask went to
    /// then, else the member it was sent to, by their names in the run's members. Only what
    /// `keep` keeps of who said it, up to `SAID_MAX` characters of that.
    pub fn said_in(&self, run_id: &str, keep: fn(Speaker) -> bool) -> Vec<Said> {
        let events = janus_base::config::logged(
            self.k.db.events_of_kinds(run_id, SAID_EVENTS),
            "reading what was said in a run",
        )
        .unwrap_or_default();
        let row = self.k.db.record(run_id).ok().flatten();
        let goal = row.as_ref().map(|r| r.goal.trim().to_string()).unwrap_or_default();
        let members =
            row.and_then(|r| RecordSnapshot::of(&r.snapshot).ok()).map(|s| s.members().to_vec()).unwrap_or_default();
        let text = |d: &Value, k: &str| d[k].as_str().unwrap_or_default().trim().to_string();
        // Who each subtask went to, as it was when something was said about it.
        let mut assignee: HashMap<String, String> = HashMap::new();
        // What each request for approval asked, by its key.
        let mut asked: HashMap<String, String> = HashMap::new();
        let to = |e: &Event, assignee: &HashMap<String, String>| -> Option<SaidTo> {
            let subtask = e.subtask.clone().filter(|t| !t.is_empty());
            let member = subtask.as_ref().and_then(|t| assignee.get(t).cloned()).or_else(|| e.to.clone());
            let member = match member.as_deref().map(Actor::of) {
                Some(Actor::Lead) => members.iter().find(|m| m.lead),
                Some(Actor::Member(id)) => members.iter().find(|m| m.id == id),
                _ => None,
            };
            let (name, lead) = member.map_or((String::new(), false), |m| (m.name.clone(), m.lead));
            (!name.is_empty() || subtask.is_some()).then_some(SaidTo { name, lead, subtask })
        };
        let mut said: Vec<Said> = vec![];
        for e in &events {
            let d = e.data.clone().unwrap_or_default();
            let by_user = e.actor() == Actor::User;
            let (who, t) = match e.kind() {
                EventKind::SubtaskAssigned | EventKind::AttemptStarted => {
                    if let (Some(t), Some(m)) = (&e.subtask, &e.to) {
                        let first = e.kind() == EventKind::AttemptStarted;
                        if !first || !assignee.contains_key(t) {
                            assignee.insert(t.clone(), m.clone());
                        }
                    }
                    continue;
                }
                EventKind::ApprovalRequested => {
                    let what = Some(text(&d, "title")).filter(|t| !t.is_empty()).unwrap_or_else(|| e.text.clone());
                    asked.insert(text(&d, "key"), what);
                    continue;
                }
                EventKind::UserMessage if by_user => {
                    let t = text(&d, "text");
                    if t == goal {
                        continue;
                    }
                    (Speaker::Person, t)
                }
                EventKind::QuestionAnswered | EventKind::InputAnswered if by_user => {
                    (Speaker::Person, Some(text(&d, "answer")).filter(|t| !t.is_empty()).unwrap_or(e.text.clone()))
                }
                EventKind::ApprovalDenied if by_user => {
                    (Speaker::Denied, asked.get(&text(&d, "key")).cloned().unwrap_or(e.text.clone()))
                }
                EventKind::SubtaskReopened if e.actor() == Actor::Lead => {
                    (Speaker::Rework, Some(text(&d, "description")).filter(|t| !t.is_empty()).unwrap_or(e.text.clone()))
                }
                EventKind::AttemptFailed => {
                    let failures = failures_in(&d);
                    if failures.is_empty() {
                        continue;
                    }
                    (Speaker::Check, failures.join("; "))
                }
                EventKind::IssueRaised => (Speaker::Check, text(&d, "what")),
                _ => continue,
            };
            said.push(Said { who, to: to(e, &assignee), text: t });
        }
        let mut left = SAID_MAX;
        let mut out = vec![];
        for mut s in said.into_iter().filter(|s| keep(s.who) && !s.text.is_empty()) {
            s.text = clip(&s.text.split_whitespace().collect::<Vec<_>>().join(" "), SAID_ITEM_MAX.min(left));
            left = left.saturating_sub(s.text.chars().count());
            out.push(s);
            if left == 0 {
                break;
            }
        }
        out
    }
}
