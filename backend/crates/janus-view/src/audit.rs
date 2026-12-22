//! The audit page's system rules, checked over the whole log: at most one attempt of a subtask at a
//! time, retries numbered in order, subtask states changed only by Janus, results and evidence before
//! completion, a question with something to answer. Counted event by event.

use super::words::Words;
use super::{list, truthy};
use janus_base::tr;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

/// One rule and whether the log keeps it.
#[derive(Clone, Debug, Serialize)]
pub struct Rule {
    pub text: String,
    pub ok: bool,
    /// What it was checked over: 「3 次尝试」.
    pub note: String,
}

/// What the rules count while the events go by.
// @project-doc docs/architecture/20261206-macos_screens.md#run_page
#[derive(Clone, Debug, Default)]
pub(super) struct AuditFold {
    /// Each subtask's running attempt.
    active: BTreeMap<String, i64>,
    /// Each subtask's attempt numbers, in the order they started.
    numbers: BTreeMap<String, Vec<i64>>,
    /// `subtask#attempt` of every submitted result.
    submitted: HashSet<String>,
    overlap: usize,
    no_evidence: usize,
    unsubmitted: usize,
    bad_question: usize,
    bad_actor: usize,
    succeeded: usize,
    questions: usize,
}

impl AuditFold {
    pub(super) fn apply(&mut self, e: &Event, d: &Value) {
        let subtask = e.subtask.clone().unwrap_or_default();
        let n = e.attempt.unwrap_or(0);
        let kind = e.kind();
        match kind {
            EventKind::AttemptStarted => {
                if self.active.contains_key(&subtask) {
                    self.overlap += 1;
                }
                self.active.insert(subtask.clone(), n);
                self.numbers.entry(subtask.clone()).or_default().push(n);
            }
            EventKind::AttemptFailed => {
                self.active.remove(&subtask);
            }
            EventKind::ResultSubmitted => {
                self.submitted.insert(format!("{subtask}#{n}"));
            }
            // A critique hands in issues, not a result.
            EventKind::SubtaskSucceeded if d["critique"].is_object() => {
                self.active.remove(&subtask);
            }
            EventKind::SubtaskSucceeded => {
                self.active.remove(&subtask);
                self.succeeded += 1;
                // Evidence is given per criterion (`checks[].evidence`); the list beside them is
                // only what belongs to no single criterion.
                let evidence =
                    !list(&d["evidence"]).is_empty() || list(&d["checks"]).iter().any(|c| truthy(&c["evidence"]));
                if !truthy(&d["summary"]) || !evidence {
                    self.no_evidence += 1;
                }
                if !self.submitted.contains(&format!("{subtask}#{n}")) {
                    self.unsubmitted += 1;
                }
            }
            EventKind::QuestionAsked => {
                self.questions += 1;
                if !(truthy(&d["question"]) && !list(&d["options"]).is_empty()) {
                    self.bad_question += 1;
                }
            }
            _ => {}
        }
        // Event types only the orchestrator writes: a subtask's state changes and its attempts.
        let orchestrator_only = matches!(
            kind,
            EventKind::SubtaskReady
                | EventKind::SubtaskAssigned
                | EventKind::SubtaskSucceeded
                | EventKind::SubtaskReopened
                | EventKind::SubtaskRetryScheduled
        ) || e.kind.starts_with("attempt.");
        if orchestrator_only && e.actor() != Actor::Janus {
            self.bad_actor += 1;
        }
    }

    /// The five rules, worded.
    pub(super) fn rules(&self, w: &Words) -> Vec<Rule> {
        let l = w.lang;
        let gaps: usize =
            self.numbers.values().map(|ns| ns.iter().enumerate().filter(|(i, n)| **n != *i as i64 + 1).count()).sum();
        let attempts: usize = self.numbers.values().map(Vec::len).sum();
        let (subtasks, succeeded, questions) = (self.numbers.len(), self.succeeded, self.questions);
        let rule = |text: &str, ok, note| Rule { text: text.into(), ok, note };
        vec![
            rule(
                l.pick("每个子任务同一时间最多一个进行中的尝试", "At most one active attempt per subtask"),
                self.overlap == 0,
                tr!(l, "{attempts} 次尝试", "Attempts: {attempts}"),
            ),
            rule(
                l.pick("重试会新建尝试，旧记录保留", "A retry starts a new attempt and retains previous records"),
                gaps == 0,
                tr!(l, "{subtasks} 个子任务", "Subtasks: {subtasks}"),
            ),
            rule(
                l.pick("子任务状态只由 Janus 改变", "Only Janus changes subtask state"),
                self.bad_actor == 0,
                l.pick("Agent 只提交进度与结果", "Agents submit progress and results").into(),
            ),
            rule(
                l.pick("标记完成前已提交结构化结果和证据", "Structured results and evidence precede completion"),
                self.no_evidence == 0 && self.unsubmitted == 0,
                tr!(l, "{succeeded} 次完成", "Completions: {succeeded}"),
            ),
            rule(
                l.pick("等待输入时附带可回答的问题", "Waiting for input requires an answerable question"),
                self.bad_question == 0,
                tr!(l, "{questions} 个问题", "Questions: {questions}"),
            ),
        ]
    }
}

/// The audit page's one line over its rules: whether they all hold (`ok`), how many do not
/// (`text`), and what they were checked over (`note`).
#[derive(Clone, Debug, Default, Serialize)]
pub struct RulesLine {
    pub ok: bool,
    pub text: String,
    pub note: String,
}

/// `rules`, checked over the first `seq` events, in one line.
pub(super) fn line(rules: &[Rule], seq: i64, w: &Words) -> RulesLine {
    let l = w.lang;
    let (broken, n) = (rules.iter().filter(|r| !r.ok).count(), rules.len());
    RulesLine {
        ok: broken == 0,
        text: match broken {
            0 => l.pick("系统规则全部满足", "All system rules hold").into(),
            _ => tr!(l, "{broken} 条系统规则没满足", "{broken} system rules broken"),
        },
        note: tr!(l, "{n} 条，基于 {seq} 条事件", "Invariants: {n} · Events checked: {seq}"),
    }
}
