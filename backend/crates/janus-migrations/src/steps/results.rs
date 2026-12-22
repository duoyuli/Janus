//! Data version 140, after the verifications (`steps::verifications`): what a goal run's subtasks
//! handed in beside their summary (`checks`, `evidence`, `risks`, `handoff`) is said in the summary,
//! which is all a result has today; a delivery keeps the subtasks it had no result of (`notDone`)
//! and says the rest in its report; and what failed an acceptance check is said in the error of the
//! attempt it failed.

use anyhow::Result;
use rusqlite::{Transaction, params};
use serde_json::{Map, Value, json};

/// The events that carried the old fields, with what to do to each.
type Rewrite = fn(&mut Map<String, Value>, bool) -> bool;
const REWRITES: [(&str, Rewrite); 6] = [
    ("result.submitted", result),
    ("subtask.succeeded", result),
    ("context.handoff", result),
    ("attempt.failed", failure),
    ("subtask.failed", failure),
    ("run.delivered", delivery),
];

pub fn results_say_it_in_words(tx: &Transaction) -> Result<usize> {
    let mut changed = 0;
    for (kind, rewrite) in REWRITES {
        let rows: Vec<(i64, String, bool)> = tx
            .prepare(
                "SELECT e.rowid, e.data, COALESCE(CASE WHEN json_valid(r.snapshot) THEN json_extract(r.snapshot, '$.language') END = 'en', 0)
                 FROM events e LEFT JOIN runs r ON r.id = e.record_id
                 WHERE e.type = ?1 AND e.data IS NOT NULL",
            )?
            .query_map([kind], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (rowid, data, en) in rows {
            let Ok(Value::Object(mut d)) = serde_json::from_str(&data) else { continue };
            if rewrite(&mut d, en) {
                changed += tx.execute(
                    "UPDATE events SET data = ?1 WHERE rowid = ?2",
                    params![Value::Object(d).to_string(), rowid],
                )?;
            }
        }
    }
    Ok(changed)
}

fn pick(en: bool, zh: &'static str, english: &'static str) -> &'static str {
    if en { english } else { zh }
}

/// Take `key` out of `d` as the texts in it: plain ones, or the `text` of each entry.
fn take_texts(d: &mut Map<String, Value>, key: &str) -> Option<Vec<String>> {
    let v = d.remove(key)?;
    let text = |v: &Value| v.as_str().or_else(|| v["text"].as_str()).map(str::trim).map(str::to_owned);
    let all = v.as_array().into_iter().flatten().filter_map(text).filter(|t| !t.is_empty());
    Some(all.collect())
}

/// `title` with `lines` under it, one a line.
fn listed(title: &str, lines: &[String], en: bool) -> Option<String> {
    let colon = if en { ":" } else { "：" };
    (!lines.is_empty())
        .then(|| format!("{title}{colon}\n{}", lines.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n")))
}

/// Put `parts` after what `d` says in `summary`.
fn append(d: &mut Map<String, Value>, parts: Vec<Option<String>>) {
    let said = d.get("summary").and_then(Value::as_str).unwrap_or_default().trim_end().to_owned();
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    if parts.is_empty() {
        return;
    }
    let all: Vec<String> = [said].into_iter().filter(|s| !s.is_empty()).chain(parts).collect();
    d.insert("summary".into(), json!(all.join("\n\n")));
}

/// One criterion's check in a line: 「达到（测试）：能登录。依据：…」.
fn check(c: &Value, en: bool) -> Option<String> {
    let criterion = c["criterion"].as_str().map(str::trim).filter(|s| !s.is_empty());
    let evidence = c["evidence"].as_str().map(str::trim).filter(|s| !s.is_empty());
    if criterion.is_none() && evidence.is_none() {
        return None;
    }
    let met = match c["passed"] == json!(true) {
        true => pick(en, "达到", "Met"),
        false => pick(en, "没达到", "Not met"),
    };
    let how = match c["method"].as_str() {
        Some("test") => pick(en, "（测试）", " (test)"),
        Some("command") => pick(en, "（命令）", " (command)"),
        Some("inspection") => pick(en, "（检查）", " (inspection)"),
        Some("reasoning") => pick(en, "（推理判断）", " (reasoning)"),
        Some("unverified") => pick(en, "（未核实）", " (unverified)"),
        _ => "",
    };
    let colon = pick(en, "：", ": ");
    let mut line =
        format!("{met}{how}{colon}{}", criterion.unwrap_or(pick(en, "没写是哪一条标准", "no criterion named")));
    if let Some(e) = evidence {
        line += &format!("{}{e}", pick(en, "。依据：", ". Evidence: "));
    }
    Some(line)
}

/// A result handed in, taken or handed to the next subtask.
fn result(d: &mut Map<String, Value>, en: bool) -> bool {
    let before = d.len();
    let handoff = d.remove("handoff").and_then(|h| h.as_str().map(|h| h.trim().to_owned())).filter(|h| !h.is_empty());
    let checks = d.remove("checks");
    let checks: Vec<String> = checks.iter().flat_map(|c| c.as_array()).flatten().filter_map(|c| check(c, en)).collect();
    let evidence = take_texts(d, "evidence").unwrap_or_default();
    // What a handoff carried is a count and the items beside it.
    let risks = [take_texts(d, "riskItems"), take_texts(d, "risks")].into_iter().flatten().find(|r| !r.is_empty());
    d.remove("acceptance");
    let taken = (d.remove("acceptedBy").is_some()).then(|| d.remove("reason")).flatten();
    if d.len() == before {
        return false;
    }
    let taken = taken.as_ref().and_then(Value::as_str).filter(|r| !r.is_empty());
    let said = |zh: &str, english: &str, text: &str| match en {
        true => format!("{english}: {text}"),
        false => format!("{zh}：{text}"),
    };
    append(
        d,
        vec![
            handoff.map(|h| said("交接说明", "Handoff", &h)),
            listed(pick(en, "验收标准", "Acceptance criteria"), &checks, en),
            listed(pick(en, "其他依据", "Other evidence"), &evidence, en),
            listed(pick(en, "风险", "Risks"), &risks.unwrap_or_default(), en),
            taken.map(|r| said("负责人接受了这个结果", "The lead took this result", r)),
        ],
    );
    true
}

/// An attempt or a subtask an acceptance check failed.
fn failure(d: &mut Map<String, Value>, _: bool) -> bool {
    let failures = take_texts(d, "failures");
    let checked = d.get("reason") == Some(&json!("verification"));
    if checked {
        d.remove("reason");
    }
    let mut error = d.get("error").and_then(Value::as_str).unwrap_or_default().to_owned();
    for f in failures.iter().flatten().filter(|f| !error.contains(f.as_str())).cloned().collect::<Vec<_>>() {
        if !error.is_empty() {
            error.push('\n');
        }
        error += &f;
        d.insert("error".into(), json!(error));
    }
    failures.is_some() || checked
}

/// A delivery: the subtasks without a result are a list, the rest that Janus put beside the
/// report is said in it. What each subtask handed in is with that subtask.
fn delivery(d: &mut Map<String, Value>, en: bool) -> bool {
    let before = d.len();
    let acceptance = d.remove("acceptance");
    let risks = d.remove("risks");
    let evidence = d.remove("evidence");
    let edits = take_texts(d, "leadEdits").unwrap_or_default();
    if d.len() == before {
        return false;
    }
    let mut risks: Vec<(Option<String>, String)> = risks
        .iter()
        .flat_map(|r| r.as_array())
        .flatten()
        .filter_map(|r| {
            let text = r.as_str().or_else(|| r["text"].as_str())?.trim();
            (!text.is_empty()).then(|| (r["subtask"].as_str().map(str::to_owned), text.to_owned()))
        })
        .collect();
    let not_done: Vec<Value> = acceptance
        .iter()
        .flat_map(|a| a.as_array())
        .flatten()
        .filter(|a| a["subtask"].is_string() && a["status"].as_str().is_some_and(|s| s != "succeeded"))
        .map(|a| {
            // Janus put how it ended in the risks as well.
            let same = |(of, text): &(Option<String>, String)| {
                of.as_deref() == a["subtask"].as_str() && text.ends_with("没有交付结果")
            };
            let nobody = risks.iter().any(|r| same(r) && r.1.contains("没有另派"));
            risks.retain(|r| !same(r));
            let mut n = json!({ "subtask": a["subtask"], "title": a["title"].as_str().unwrap_or_default(), "status": a["status"] });
            if nobody {
                n["nobody"] = json!(true);
            }
            n
        })
        .collect();
    // A subtask's evidence is with its own result; a piece that names none is only here.
    let evidence: Vec<String> = evidence
        .iter()
        .flat_map(|e| e.as_array())
        .flatten()
        .filter(|e| e["subtask"].as_str().is_none_or(str::is_empty))
        .filter_map(|e| e.as_str().or_else(|| e["text"].as_str()).map(str::to_owned))
        .collect();
    let risks: Vec<String> = risks.into_iter().map(|(_, text)| text).collect();
    append(
        d,
        vec![
            listed(pick(en, "依据", "Evidence"), &evidence, en),
            listed(pick(en, "风险", "Risks"), &risks, en),
            listed(pick(en, "负责人自己改的文件", "Files the lead changed itself"), &edits, en),
        ],
    );
    d.insert("notDone".into(), json!(not_done));
    true
}
