//! Acceptance evidence as the person reads it: each subtask's checks paired with its criteria, the
//! method counts and reminders, who verified it independently; and for the delivery under review,
//! each subtask's one-line row (numbers, how strong the evidence is, what needs attention) and the
//! round's line of numbers. Whether a subtask passed stays with the scheduler's records; this only
//! groups what was recorded (`crate::team::run::model::evidence` holds the rules).

use super::checks::CheckTable;
use super::words::Words;
use super::{RunState, SubtaskShown, SubtaskView, list, text, texts, truthy};
use crate::team::run::model::evidence::{Check, Method, MethodCount, Summary, Verdict};
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::tr;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// A criterion with the check that answered it: every criterion gets a row (even when nothing
/// answered it) and every check is kept (even when it names no criterion), so no evidence is
/// dropped.
#[derive(Clone, Debug, Serialize)]
pub struct CheckRow {
    pub n: usize,
    /// The two as the person reads them: a line of the view's `CheckTable`.
    pub line: usize,
}

/// One subtask's evidence, as its page shows it.
#[derive(Clone, Debug, Serialize)]
pub struct SubtaskEvidence {
    pub criteria: usize,
    pub passed: usize,
    /// 「测试 2 条、命令 1 条、未说明 1 条」, or that nothing was recorded.
    pub counts: String,
    /// Weaker evidence the lead should read, which is not a failure by itself.
    pub reminders: Vec<String>,
    pub rows: Vec<CheckRow>,
    /// The subtasks that verify it independently, each with its own conclusion.
    pub verifications: Vec<VerificationView>,
}

/// One independent verification of a subtask, as the event log has it now.
#[derive(Clone, Debug, Serialize)]
pub struct VerificationView {
    pub subtask: String,
    pub status: SubtaskShown,
    /// `status` in the reader's words.
    pub label: String,
    /// Its verdict once its review is done: the one it gave, or what its checks come to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// The verdict as the person reads it, in its colour.
    #[serde(rename = "verdictPill", skip_serializing_if = "Option::is_none")]
    pub verdict_pill: Option<Pill>,
    /// It confirmed the subtask's conclusion.
    pub passed: bool,
    pub summary: String,
    /// Its checks as the person reads them: lines of the view's `CheckTable`.
    pub lines: Vec<usize>,
    pub evidence: Vec<String>,
    pub risks: Vec<String>,
}

/// How a subtask's checks were verified, in three bands: run (tests, commands), read (inspection),
/// or only said (reasoning, unverified, no method).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Strength {
    pub ran: usize,
    pub read: usize,
    pub said: usize,
}

impl Strength {
    fn of(s: &Summary) -> Strength {
        let mut out = Strength::default();
        for m in &s.methods {
            match Method::parse(m.method) {
                Some(Method::Test | Method::Command) => out.ran += m.count,
                Some(Method::Inspection) => out.read += m.count,
                _ => out.said += m.count,
            }
        }
        out.said += s.unspecified;
        out
    }

    fn add(&mut self, o: Strength) {
        self.ran += o.ran;
        self.read += o.read;
        self.said += o.said;
    }

    fn total(&self) -> usize {
        self.ran + self.read + self.said
    }

    /// 「运行 2 · 检查 1 · 只是说法 1」
    fn text(&self, w: &Words) -> String {
        let l = w.lang;
        let (ran, read, said) = (self.ran, self.read, self.said);
        [
            (ran, tr!(l, "运行 {ran}", "Ran {ran}")),
            (read, tr!(l, "检查 {read}", "Read {read}")),
            (said, tr!(l, "只是说法 {said}", "Only said {said}")),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(_, t)| t)
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

/// The strength as the delivery row shows it: the three bands and the same in words.
#[derive(Clone, Debug, Serialize)]
pub struct StrengthView {
    #[serde(flatten)]
    pub bands: Strength,
    pub text: String,
}

/// One subtask's row in the delivery's acceptance list: what the record says, with its numbers in
/// words and whether it starts open.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptanceRow {
    pub subtask: String,
    pub title: String,
    pub status: SubtaskShown,
    pub criteria: usize,
    pub passed: usize,
    pub counts: String,
    pub reminders: Vec<String>,
    pub strength: StrengthView,
    /// 「通过 4 / 5 条 · 测试 1 条、命令 2 条」
    pub metrics: String,
    /// What needs attention, as text: the status when it is not success, risks, trace gaps,
    /// reminders, no independent verification.
    pub markers: Vec<String>,
    /// Starts open: a criterion failed, a trace gap exists, or an independent verification did not
    /// confirm it. The executor's own risks and reminders only mark the row.
    pub needs_attention: bool,
    /// Its checks as the person reads them: lines of the view's `CheckTable`.
    pub lines: Vec<usize>,
    /// Each independent verification as recorded, with `passed` filled in and its checks as
    /// `lines` of the view's `CheckTable` instead of as recorded.
    pub verifications: Vec<Value>,
    pub unverified: bool,
    pub trace_gaps: Vec<String>,
    /// What its traces showed that is no mismatch (files changed outside the working directory):
    /// listed, never a marker.
    pub trace_notes: Vec<String>,
    pub risks: Vec<String>,
}

/// The delivery under review as its card shows it.
#[derive(Clone, Debug, Serialize)]
pub struct DeliveryEvidence {
    /// 「子任务 3/3 完成 · 验收标准 12/12 达到 · 运行 5 · 检查 7 · 改了 2 个文件」
    pub facts: String,
    pub subtasks: Vec<AcceptanceRow>,
}

fn checks_of(v: &[Value]) -> Vec<Check> {
    v.iter().map(Check::from_json).collect()
}

/// Every criterion with the check at its place, then the checks beyond the criteria.
fn rows(accept: &[String], checks: &[Value], l: janus_base::lang::Lang, table: &mut CheckTable) -> Vec<CheckRow> {
    let mut row = |n: usize, criterion: &str, check: Option<&Value>| CheckRow {
        line: table.line(Some(n), criterion, check, l),
        n,
    };
    let mut out: Vec<CheckRow> = accept.iter().enumerate().map(|(i, c)| row(i + 1, c, checks.get(i))).collect();
    for (i, c) in checks.iter().enumerate().skip(accept.len()) {
        out.push(row(i + 1, &text(&c["criterion"]), Some(c)));
    }
    out
}

/// An independent verifier's verdict as the person reads it: 「判定：通过」 in green, 「需要修改」
/// in red, 「证据不足」 in amber.
fn verdict_pill(v: Verdict, l: Lang) -> Pill {
    let (label, tone) = match v {
        Verdict::Approved => (l.pick("通过", "Passed"), Tone::Green),
        Verdict::Rejected => (l.pick("需要修改", "Changes Requested"), Tone::Red),
        Verdict::Inconclusive => (l.pick("证据不足", "Insufficient Evidence"), Tone::Amber),
    };
    Pill { text: tr!(l, "判定：{label}", "Verdict: {label}"), tone }
}

fn verification(v: &SubtaskView, st: &RunState, w: &Words, table: &mut CheckTable) -> VerificationView {
    // The verdict Janus recorded with the conclusion (`subtask.succeeded`); the view does not judge.
    let verdict = v.verdict.filter(|_| v.status == SubtaskShown::Succeeded);
    VerificationView {
        subtask: v.id.clone(),
        status: v.status,
        label: w.subtask_pill_on(st, v).text,
        verdict,
        verdict_pill: verdict.map(|v| verdict_pill(v, w.lang)),
        passed: verdict == Some(Verdict::Approved),
        summary: v.summary.clone(),
        lines: table.lines(&v.checks, w.lang),
        evidence: v.evidence.clone(),
        risks: v.risks.clone(),
    }
}

/// Each subtask's evidence, by its id, its lines written into `table`.
// @project-doc docs/architecture/20261206-macos_run_page.md#evidence_methods
pub(super) fn subtasks(st: &RunState, w: &Words, table: &mut CheckTable) -> BTreeMap<String, SubtaskEvidence> {
    let l = w.lang;
    st.subtasks
        .iter()
        .map(|t| {
            let s = Summary::of_in(&t.accept, &checks_of(&t.checks), l);
            let verifications =
                st.subtasks.iter().filter(|v| v.verifies == t.id).map(|v| verification(v, st, w, table)).collect();
            let e = SubtaskEvidence {
                criteria: s.criteria,
                passed: s.passed,
                counts: s.counts(l),
                reminders: s.reminders,
                rows: rows(&t.accept, &t.checks, l, table),
                verifications,
            };
            (t.id.clone(), e)
        })
        .collect()
}

/// The summary a delivery recorded for one subtask, with its reminders in the reader's language when
/// the checks behind them were recorded too.
fn recorded_summary(r: &Value, checks: &[Check], w: &Words) -> Summary {
    let recorded = texts(&r["reminders"]);
    let reminders = if !recorded.is_empty() && !r["checks"].is_null() {
        Summary::of_in(&[], checks, w.lang).reminders
    } else {
        recorded
    };
    Summary {
        criteria: r["criteria"].as_u64().unwrap_or(0) as usize,
        passed: r["passed"].as_u64().unwrap_or(0) as usize,
        methods: list(&r["methods"])
            .iter()
            .filter_map(|m| {
                let method = Method::parse(&text(&m["method"]))?;
                let count = m["count"].as_u64().unwrap_or(0) as usize;
                Some(MethodCount { method: method.as_str(), label: method.label(), count })
            })
            .collect(),
        unspecified: r["unspecified"].as_u64().unwrap_or(0) as usize,
        invalid: texts(&r["invalid"]),
        reminders,
    }
}

/// One subtask's row, from the acceptance record the delivery wrote, its lines written into `table`.
fn acceptance_row(r: &Value, w: &Words, table: &mut CheckTable) -> AcceptanceRow {
    let l = w.lang;
    let checks = checks_of(list(&r["checks"]));
    let s = recorded_summary(r, &checks, w);
    let status = SubtaskShown::read(&text(&r["status"]));
    let verifications: Vec<Value> = list(&r["verifications"])
        .iter()
        .filter(|v| !text(&v["subtask"]).is_empty())
        .map(|v| {
            let mut v = v.clone();
            let verdict = v["verdict"].as_str().and_then(Verdict::parse);
            let passed = v["passed"].as_bool().unwrap_or(verdict == Some(Verdict::Approved));
            v["passed"] = passed.into();
            if let Some(verdict) = verdict {
                v["verdictPill"] = serde_json::json!(verdict_pill(verdict, l));
            }
            v["lines"] = table.lines(list(&v["checks"]), l).into();
            if let Some(o) = v.as_object_mut() {
                o.remove("checks");
            }
            // The record keeps the label it was delivered with, in Chinese; a known status is
            // worded again in the reader's language.
            if let Some(s) = SubtaskShown::parse(&text(&v["status"])) {
                v["label"] = w.subtask_status(s).into();
            }
            v
        })
        .collect();
    let (risks, trace_gaps) = (texts(&r["risks"]), texts(&r["traceGaps"]));
    let unverified = truthy(&r["unverified"]);
    let mut markers = vec![];
    if status != SubtaskShown::Succeeded {
        markers.push(w.subtask_status(status));
    }
    if !risks.is_empty() {
        markers.push(tr!(l, "自述风险 {} 条", "Self-reported risks: {}", risks.len()));
    }
    if !trace_gaps.is_empty() {
        markers.push(tr!(l, "对不上 {} 处", "Mismatches: {}", trace_gaps.len()));
    }
    if !s.reminders.is_empty() {
        markers.push(tr!(l, "提醒 {} 条", "Notes: {}", s.reminders.len()));
    }
    if unverified {
        markers.push(l.pick("没有独立验证", "No independent verification").into());
    }
    let unconfirmed = verifications.iter().any(|v| v["passed"] != true);
    let needs_attention =
        s.criteria > s.passed || checks.iter().any(|c| !c.passed) || !trace_gaps.is_empty() || unconfirmed;
    let counts = s.counts(l);
    let strength = Strength::of(&s);
    AcceptanceRow {
        subtask: text(&r["subtask"]),
        title: text(&r["title"]),
        status,
        criteria: s.criteria,
        passed: s.passed,
        metrics: tr!(l, "通过 {} / {} 条 · {counts}", "Passed {} of {} · {counts}", s.passed, s.criteria),
        counts,
        reminders: s.reminders,
        strength: StrengthView { bands: strength, text: strength.text(w) },
        markers,
        needs_attention,
        lines: table.lines(list(&r["checks"]), l),
        verifications,
        unverified,
        trace_gaps,
        trace_notes: texts(&r["traceNotes"]),
        risks,
    }
}

/// The latest delivery's evidence, when there is one, its lines written into `table`.
pub(super) fn delivery(st: &RunState, w: &Words, table: &mut CheckTable) -> Option<DeliveryEvidence> {
    let l = w.lang;
    let d = &st.result()?.d;
    let subtasks: Vec<AcceptanceRow> = list(&d["acceptance"])
        .iter()
        .filter(|r| !text(&r["subtask"]).is_empty())
        .map(|r| acceptance_row(r, w, table))
        .collect();
    let mut parts = vec![];
    if subtasks.is_empty() {
        parts.push(l.pick("没有子任务，负责人自己完成", "No subtasks, the lead did it itself").to_string());
    } else {
        let done = subtasks.iter().filter(|t| t.status == SubtaskShown::Succeeded).count();
        parts.push(tr!(l, "子任务 {done}/{} 完成", "Subtasks done: {done}/{}", subtasks.len()));
        let criteria: usize = subtasks.iter().map(|t| t.criteria).sum();
        let passed: usize = subtasks.iter().map(|t| t.passed).sum();
        parts.push(tr!(l, "验收标准 {passed}/{criteria} 达到", "Criteria met: {passed}/{criteria}"));
        let mut all = Strength::default();
        for t in &subtasks {
            all.add(t.strength.bands);
        }
        if all.total() > 0 {
            parts.push(all.text(w));
        }
    }
    let changed = list(&d["changed"]).len();
    parts.push(if changed == 0 {
        l.pick("没有改动文件", "No files changed").into()
    } else {
        tr!(l, "改了 {changed} 个文件", "Files changed: {changed}")
    });
    Some(DeliveryEvidence { facts: parts.join(" · "), subtasks })
}
