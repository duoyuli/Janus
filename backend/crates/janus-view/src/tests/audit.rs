//! The audit page's system rules over the log.

use super::*;

fn kept(v: &RecordView) -> Vec<bool> {
    v.audit.iter().map(|r| r.ok).collect()
}

#[test]
fn a_clean_log_keeps_every_rule_and_says_what_it_counted() {
    let mut log = goal_run();
    log.add(ev("result.submitted").actor("researcher").subtask("T1").attempt(1).data(json!({ "summary": "好" })));
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "好" })));
    let v = log.view();
    assert_eq!(kept(&v), [true; 5]);
    assert_eq!(
        v.audit.iter().map(|r| r.note.as_str()).collect::<Vec<_>>(),
        ["1 次尝试", "1 个子任务", "Agent 只提交进度与结果", "1 次完成", "0 个问题"]
    );
    assert_eq!(log.view_in(Lang::En, true, &json!({})).audit[0].note, "Attempts: 1");
}

#[test]
fn each_broken_rule_is_reported() {
    let mut log = goal_run();
    // A second attempt while the first runs, numbered out of order, started by an agent.
    log.add(ev("attempt.started").actor("researcher").subtask("T1").attempt(3));
    // Done without a submitted result.
    log.add(ev("subtask.succeeded").subtask("T1").attempt(3).data(json!({ "summary": "" })));
    // A question with nothing to choose.
    log.add(
        ev("question.asked").actor("implementer").subtask("T2").data(json!({ "question": "怎么办？", "options": [] })),
    );
    assert_eq!(kept(&log.view()), [false; 5]);
}

/// A restart ends the attempt at work without an event of its own; the next is not beside it.
#[test]
fn an_attempt_cut_off_with_the_service_is_over() {
    let mut log = goal_run();
    log.add(ev("run.interrupted"));
    log.add(ev("run.recovered").data(json!({ "status": "running", "subtasks": [{ "id": "T1", "status": "ready" }] })));
    log.add(ev("attempt.started").subtask("T1").attempt(2));
    assert_eq!(kept(&log.view()), [true; 5]);
    // One beside it still is.
    log.add(ev("attempt.started").subtask("T1").attempt(3));
    assert!(!kept(&log.view())[0]);
}

/// The audit page's one line over the rules: whether they all hold, how many do not, and what
/// that was checked over, in the person's language.
#[test]
fn the_rules_line_says_how_many_are_broken() {
    let mut log = goal_run();
    let v = log.view();
    let seq = v.state.seq;
    assert!(v.audit_line.ok);
    assert_eq!(v.audit_line.text, "系统规则全部满足");
    assert_eq!(v.audit_line.note, format!("5 条，基于 {seq} 条事件"));
    let en = log.view_in(Lang::En, true, &json!({})).audit_line;
    assert_eq!(
        (en.text.as_str(), en.note),
        ("All system rules hold", format!("Invariants: 5 · Events checked: {seq}"))
    );
    log.add(ev("attempt.started").actor("researcher").subtask("T1").attempt(3));
    let broken = log.view().audit_line;
    assert!(!broken.ok);
    assert_eq!(broken.text, "3 条系统规则没满足");
    assert_eq!(log.view_in(Lang::En, true, &json!({})).audit_line.text, "3 system rules broken");
}
