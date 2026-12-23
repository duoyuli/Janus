//! Version 146: what whoever did the work says is missing is told from what is wrong.

use super::*;
use janus_model::run::critique::Critiques;
use janus_model::run::issues::IssueKind;
use janus_model::run::unfinished::Unfinished;

/// In a round under way an assignee's own words are gaps, sent back or not, and what a critique, the lead or
/// Janus says stays wrong. What the run was delivered with before reads and holds as it did.
#[test]
fn what_an_assignee_said_of_its_own_work_is_a_gap_from_here_on() {
    let raised = |id: &str| json!({ "id": id, "what": "w", "basis": "b", "subtask": "T1" });
    let found = |id: &str| json!({ "id": id, "what": "w", "basis": "b", "subtask": "T1", "critique": "C1" });
    let sent = json!({ "critique": "C1", "lead": [], "subtasks": [{ "subtask": "T1", "issues": ["I3"] }, { "subtask": "T2", "issues": ["I4"] }] });
    let opened = json!({ "subtasks": [{ "id": "C1", "critique": { "round": 1 } }], "outcome": "f1" });
    let listed = json!({ "id": "I1", "what": "w", "basis": "b", "by": "m1" });
    let events: Vec<Event> = vec![
        ("issue.raised", "m1", None, None, raised("I1")),
        ("run.delivered", "lead", None, None, json!({ "issues": [listed], "headline": "h" })),
        ("issue.raised", "lead", None, None, raised("I2")),
        ("issue.raised", "m1", None, None, raised("I3")),
        ("critique.opened", "janus", None, None, opened),
        ("issue.raised", "m2", None, None, found("I4")),
        ("issue.raised", "janus", None, None, found("I5")),
        ("subtask.succeeded", "janus", Some("C1"), Some(1), json!({ "critique": { "round": 1 } })),
        ("issue.sent_back", "janus", None, None, sent),
    ];
    let (_conn, after) = upgraded(145, "issue-kinds", &events);
    let now = Critiques::of(&after);
    let kinds: Vec<IssueKind> = now.issues.all().iter().map(|i| i.kind).collect();
    use IssueKind::{Fault, Gap};
    assert_eq!(kinds, [Fault, Fault, Gap, Fault, Fault]);
    let delivered = after.iter().find(|e| e.kind == "run.delivered").and_then(|e| e.data.clone()).unwrap();
    assert_eq!((Unfinished::of(&delivered).issues, delivered["headline"].as_str()), (1, Some("h")), "{delivered}");
    let ids = |id: &str| vec![id.to_string()];
    assert!(now.moot("T1", &ids("I3")), "nothing left for the one sent back for a gap alone");
    assert!(!now.moot("T2", &ids("I4")), "what the critique found is still to be fixed");
}
