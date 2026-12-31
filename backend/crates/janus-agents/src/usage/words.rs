//! The ledger as the run page reads it, in the person's language: the run card's line of numbers,
//! the reminders, the rows of the expanded usage and each subtask's and member's detail. Written once
//! here for every client; a missing number is a word, never 0. The `agent` part is the same ledger as
//! an agent reads it on `status`.

use super::{Completeness, Cost, Holder, Ledger, Reminder, Scope, TimeSplit, Tokens, Waited};
use janus_base::lang::Lang;
use janus_base::text::{duration, joined_zh, money, num};
use janus_base::tr;
use serde::Serialize;

/// What `GET /api/runs/{id}/usage?lang=` adds to the ledger (`words`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWords {
    /// The run card's line after the subtasks' progress, item by item: tokens as compactly
    /// reported, cost, wall-clock time (always) and the context ratio. Joined with 「 · 」.
    pub card: Vec<String>,
    /// The same with every digit, for a screen reader and the hover tip. Joined with 「，」.
    pub voice: Vec<String>,
    /// Which item of `card` and `voice` is the wall-clock time, which a client of a live run
    /// still going counts on from the run's start.
    pub elapsed: usize,
    /// The reminders in one line, prefixed when the numbers are not complete.
    pub reminders: Option<String>,
    /// The expanded usage's rows: tokens, makeup, cost, time, context, the subtasks' time, the
    /// subtotal.
    pub rows: Vec<Row>,
    /// 「3 个会话」.
    pub sessions: String,
    /// Each subtask's detail, in the ledger's order.
    pub subtasks: Vec<Detail>,
    /// Each member's detail, in the ledger's order.
    pub members: Vec<Detail>,
}

#[derive(Debug, Serialize)]
pub struct Row {
    pub label: String,
    pub value: String,
    /// What the row counts, for the hover tip.
    pub help: String,
}

#[derive(Debug, Serialize)]
pub struct Detail {
    pub id: String,
    pub text: String,
    pub help: String,
}

pub fn words(ledger: &Ledger, lang: Lang) -> UsageWords {
    let l = lang;
    let run = &ledger.run;
    let (items, elapsed) = card(run, true, l);
    let (voice, _) = card(run, false, l);
    let reminders = (!ledger.reminders.is_empty()).then(|| {
        let head = if run.completeness == Completeness::Complete {
            l.pick("提醒", "Notice")
        } else {
            l.pick("提醒（按已上报数据）", "Notice (reported data only)")
        };
        let items: Vec<String> = ledger.reminders.iter().map(|r| reminder(r, l)).collect();
        format!("{head}{}{}", l.pick("：", ": "), items.join(l.pick("；", " · ")))
    });
    let mut rows = summary_rows(run, l);
    if let Some(time) = time_value(&ledger.time, l) {
        rows.push(row(l.pick("子任务", "Subtasks"), time, l));
    }
    let (lead, collaborators) = (tokens_text(&ledger.lead, l), tokens_text(&ledger.collaborators, l));
    rows.push(row(
        l.pick("小计", "Subtotal"),
        tr!(l, "负责人 {lead} · 协作者 {collaborators}", "Lead: {lead} · Collaborators: {collaborators}"),
        l,
    ));
    let n = run.sessions;
    UsageWords {
        card: items,
        voice,
        elapsed,
        reminders,
        rows,
        sessions: tr!(l, "{n} 个会话", "Sessions: {n}"),
        subtasks: ledger
            .subtasks
            .iter()
            .map(|s| {
                let text = subtask_detail(s, l);
                let cost = cost_detail(&s.cost, l);
                let help = tr!(l, "{text} · {cost}，点按打开子任务", "{text} · {cost}, open subtask");
                Detail { id: s.id.clone(), text, help }
            })
            .collect(),
        members: ledger
            .members
            .iter()
            .map(|s| {
                let text = member_detail(s, l);
                let help = match context_detail(s, l) {
                    Some(c) => format!("{text}{}", tr!(l, " · 上下文 {c}", " · Context: {c}")),
                    None => text.clone(),
                };
                Detail { id: s.id.clone(), text, help }
            })
            .collect(),
    }
}

/// The run card's items after the subtasks' progress, and which one is the time.
fn card(run: &Scope, compact: bool, l: Lang) -> (Vec<String>, usize) {
    let mut parts = vec![];
    if let Some(total) = run.tokens.total {
        let n = if compact { janus_base::text::compact(total) } else { num(total) };
        let how = completeness(run.completeness, l);
        parts.push(tr!(l, "用量 {n} tokens（{how}）", "Usage: {n} tokens ({how})"));
    }
    if !run.cost.lines.is_empty() {
        let c = cost_amounts(&run.cost, false, l).unwrap_or_else(|| cost_detail(&run.cost, l));
        parts.push(tr!(l, "费用 {c}", "Cost: {c}"));
    }
    let elapsed = parts.len();
    parts.push(elapsed_text(run.duration_ms, l));
    if run.context.reports > 0 {
        if compact {
            let ratio = run.context.ratio().map(percent).unwrap_or_else(|| no_ratio(l));
            parts.push(tr!(l, "上下文 {ratio}", "Context: {ratio}"));
        } else if let Some(detail) = context_detail(run, l) {
            parts.push(tr!(l, "上下文 {detail}", "Context: {detail}"));
        }
    }
    (parts, elapsed)
}

/// 「耗时 3 分 05 秒（总时长）」, or that nothing says how long.
fn elapsed_text(ms: Option<i64>, l: Lang) -> String {
    let d = duration_text(ms, l);
    match ms {
        Some(_) => tr!(l, "耗时 {d}", "Elapsed: {d}"),
        None => d,
    }
}

fn no_ratio(l: Lang) -> String {
    l.pick("没有比例", "No ratio reported").into()
}

fn reminder(r: &Reminder, l: Lang) -> String {
    match r {
        Reminder::Tokens { total, threshold } => {
            let (total, threshold) = (num(*total), num(*threshold));
            tr!(
                l,
                "Token 用量偏高：已上报 {total} tokens，达到默认提醒阈值 {threshold}",
                "High token usage: {total} tokens reported, reaching the default threshold of {threshold}"
            )
        }
        Reminder::OneSubtask { subtask, total, share } => {
            let (total, share) = (num(*total), percent(*share));
            tr!(
                l,
                "大部分用量集中在一个子任务：{subtask} 占 {total} 的 {share}",
                "Most usage is concentrated in one subtask: {subtask} accounts for {share} of {total}"
            )
        }
        Reminder::IdleTeam { collaborators, minutes } => tr!(
            l,
            "协作者多但没有有效产出：{collaborators} 个协作者，{minutes} 分钟内没有任何子任务成功",
            "No subtasks completed in {minutes} minutes with {collaborators} collaborators"
        ),
        Reminder::CostUnknown => l
            .pick(
                "费用算不出来：有 Token 用量，但没有会话上报费用",
                "Cost unknown: tokens were reported, but no session reported a cost",
            )
            .into(),
    }
}

fn completeness(c: Completeness, l: Lang) -> &'static str {
    match c {
        Completeness::Missing => l.pick("未上报", "Not reported"),
        Completeness::Complete => l.pick("完整", "Complete"),
        Completeness::Partial => l.pick("部分上报", "Partially reported"),
    }
}

fn not_reported(l: Lang) -> String {
    l.pick("未上报", "Not reported").into()
}

/// `15,400 tokens（部分上报）`, or `未上报`.
fn tokens_text(s: &Scope, l: Lang) -> String {
    match s.tokens.total {
        Some(n) => {
            let (n, how) = (num(n), completeness(s.completeness, l));
            tr!(l, "{n} tokens（{how}）", "{n} tokens ({how})")
        }
        None => not_reported(l),
    }
}

/// `输入 1,200 · 缓存读取 5,000 · 输出 300`, parts of 0 left out.
fn breakdown(s: &Scope, l: Lang) -> Option<String> {
    let labels = [
        l.pick("输入", "Input"),
        l.pick("缓存读取", "Cache Read"),
        l.pick("缓存写入", "Cache Write"),
        l.pick("输出", "Output"),
    ];
    let (parts, thought) = token_parts(&s.tokens, labels)?;
    let thought = thought.map(|n| tr!(l, "（输出中推理 {n}）", " (reasoning output: {n})")).unwrap_or_default();
    Some(parts + &thought)
}

/// The kinds of tokens a count has, those above zero, each as its label (input, cache read,
/// cache write, output, in that order) and the number: joined with ` · `, and the reasoning
/// within the output on its own. `None` when no kind is above zero.
fn token_parts(t: &Tokens, labels: [&str; 4]) -> Option<(String, Option<String>)> {
    let parts: Vec<String> = labels
        .into_iter()
        .zip([t.input, t.cached_read, t.cached_write, t.output])
        .filter_map(|(label, n)| n.filter(|n| *n > 0).map(|n| format!("{label} {}", num(n))))
        .collect();
    if parts.is_empty() {
        return None;
    }
    Some((parts.join(" · "), t.thought.filter(|n| *n > 0).map(num)))
}

fn cost_detail(c: &Cost, l: Lang) -> String {
    cost_amounts(c, true, l).unwrap_or_else(|| not_reported(l))
}

/// Each reported amount with its currency (and, with `sessions`, how many sessions it sums), never
/// added up across currencies.
fn cost_amounts(c: &Cost, sessions: bool, l: Lang) -> Option<String> {
    let parts = cost_parts(c, sessions, l);
    match parts.len() {
        0 => None,
        1 => parts.into_iter().next(),
        _ => Some(
            parts.join(" + ")
                + l.pick(
                    "（币种或口径不同，未合并）",
                    " (reported separately due to different currencies or billing methods)",
                ),
        ),
    }
}

/// Each reported amount with its currency, one per line of `c`: with `sessions`, a line that sums
/// more than one session says how many.
pub(crate) fn cost_parts(c: &Cost, sessions: bool, l: Lang) -> Vec<String> {
    c.lines
        .iter()
        .map(|x| {
            let amount = money(x.amount);
            let (cur, n) = (&x.currency, x.sessions);
            if cur.is_empty() {
                tr!(l, "{amount}（未标注币种）", "{amount} (currency unspecified)")
            } else if sessions && n > 1 {
                tr!(l, "{amount} {cur}（{n} 个会话）", "{amount} {cur} ({n} sessions)")
            } else {
                format!("{amount} {cur}")
            }
        })
        .collect()
}

/// Wall-clock time; it never stands in for agent execution time.
fn duration_text(ms: Option<i64>, l: Lang) -> String {
    match ms {
        Some(ms) => {
            let d = duration(ms, l);
            tr!(l, "{d}（总时长）", "{d} (total time)")
        }
        None => l.pick("没有时长记录", "No duration recorded").into(),
    }
}

/// `52,000 / 200,000（26%） · 峰值 61,000`.
fn context_detail(s: &Scope, l: Lang) -> Option<String> {
    let c = &s.context;
    if c.reports == 0 {
        return None;
    }
    let used = c.used.map(num).unwrap_or_else(|| not_reported(l));
    let mut line = match c.size {
        Some(size) => {
            let (size, ratio) = (num(size), c.ratio().map(percent).unwrap_or_else(|| no_ratio(l)));
            tr!(l, "{used} / {size}（{ratio}）", "{used} / {size} ({ratio})")
        }
        None => used,
    };
    if let (Some(peak), Some(u)) = (c.peak, c.used)
        && peak > u
    {
        let peak = num(peak);
        line.push_str(&tr!(l, " · 峰值 {peak}", " · Peak: {peak}"));
    }
    Some(line)
}

fn row(label: &str, value: String, l: Lang) -> Row {
    let help = match label {
        "Token" => l.pick(
            "每轮 Agent 上报的 Token 之和（含子 Agent）；没上报写「未上报」，上下文快照不计入",
            "Sum of tokens each Agent reports per turn (subagents included); missing shows Not reported; context snapshots excluded",
        ),
        "构成" | "Breakdown" => l.pick("输入、缓存读取、缓存写入和输出；为 0 的不列", "Input, cache reads, cache writes, and output; zeros are left out"),
        "费用" | "Cost" => l.pick(
            "Agent 上报的原值；没上报就写「未上报」，不按 Token 估算",
            "As reported by the Agent; shows Not reported when missing, never estimated from tokens",
        ),
        "耗时" | "Elapsed" => l.pick(
            "总时长：从任务创建到最后一条事件；等审批和回答的时间按等谁分开列出",
            "Total time from run creation to the latest event; time waiting for approvals and answers is listed by who was waited for",
        ),
        "上下文" | "Context" => l.pick(
            "上下文快照只看最近值和峰值，不算进 Token 总量",
            "Context snapshots show the latest and peak only, and aren't in total tokens",
        ),
        "小计" | "Subtotal" => {
            l.pick("总计含负责人；负责人和协作者分开列", "Totals include the lead; lead and collaborators are listed separately")
        }
        _ => l.pick(
            "每次尝试从开始到结束的时间相加；同时进行的尝试各算各的。挑错是给别人的成果挑错的尝试，返工是失败后或发回去改的再次尝试",
            "Each attempt's time from start to end, added up; attempts that ran side by side each count. Critique is finding fault with others' work; rework is any attempt after a failure, or one sent back to be fixed.",
        ),
    };
    Row { label: label.into(), value, help: help.into() }
}

/// Token, makeup, cost, wall-clock time and context.
fn summary_rows(s: &Scope, l: Lang) -> Vec<Row> {
    let mut rows = vec![row("Token", tokens_text(s, l), l)];
    if let Some(b) = breakdown(s, l) {
        rows.push(row(l.pick("构成", "Breakdown"), b, l));
    }
    rows.push(row(l.pick("费用", "Cost"), cost_detail(&s.cost, l), l));
    let mut time = vec![duration_text(s.duration_ms, l)];
    if !s.waits.is_empty() {
        time.push(waits_text(&s.waits, l.pick("你", "you"), l));
    }
    rows.push(row(l.pick("耗时", "Elapsed"), time.join(" · "), l));
    if let Some(c) = context_detail(s, l) {
        rows.push(row(l.pick("上下文", "Context"), c, l));
    }
    rows
}

/// 「其中等你 2 秒、等负责人 3 秒」; `person`: what the reader calls the person.
fn waits_text(waits: &[Waited], person: &str, l: Lang) -> String {
    let of = |w: &Waited| {
        let took = duration(w.ms, l);
        let who = match &w.by {
            Holder::Person => person,
            Holder::Lead => l.pick("负责人", "the lead"),
            Holder::Dispatcher(name) => name,
        };
        match l {
            Lang::Zh => joined_zh(&["等", who, &took]),
            Lang::En => format!("{who} {took}"),
        }
    };
    let each = waits.iter().map(of).collect::<Vec<_>>().join(l.pick("、", ", "));
    tr!(l, "其中{each}", "waiting for {each}")
}

/// 「42 分：执行 20 分 · 挑错 15 分 · 返工 7 分」; nothing before any attempt.
fn time_value(t: &TimeSplit, l: Lang) -> Option<String> {
    let total = t.work_ms + t.critique_ms + t.rework_ms;
    if total <= 0 {
        return None;
    }
    let work = duration(t.work_ms, l);
    let mut parts = vec![tr!(l, "执行 {work}", "work {work}")];
    if t.critique_ms > 0 {
        let v = duration(t.critique_ms, l);
        parts.push(tr!(l, "挑错 {v}", "critique {v}"));
    }
    if t.rework_ms > 0 {
        let r = duration(t.rework_ms, l);
        parts.push(tr!(l, "返工 {r}", "rework {r}"));
    }
    let (total, parts) = (duration(total, l), parts.join(" · "));
    Some(tr!(l, "{total}：{parts}", "{total}: {parts}"))
}

/// A subtask's tokens and wall-clock time, or 「未开始」.
fn subtask_detail(s: &Scope, l: Lang) -> String {
    if s.sessions == 0 {
        return l.pick("未开始", "Not started").into();
    }
    let mut parts = vec![tokens_text(s, l)];
    if let Some(ms) = s.duration_ms {
        parts.push(duration(ms, l));
    }
    parts.join(" · ")
}

/// A member's tokens, or 「没有会话」, and how many sessions it used.
fn member_detail(s: &Scope, l: Lang) -> String {
    let tokens = if s.sessions == 0 { l.pick("没有会话", "No sessions").into() } else { tokens_text(s, l) };
    let n = s.sessions;
    tr!(l, "{tokens} · {n} 个会话", "{tokens} · Sessions: {n}")
}

/// `26%`.
fn percent(ratio: f64) -> String {
    format!("{}%", (ratio * 100.0).round() as i64)
}

/// The ledger as an agent reads it on `status`: one subtask's usage, its makeup and context,
/// each attempt and the members that spent it, in the run's language.
pub(super) mod agent {
    use super::super::{Completeness, Context, Cost, Ledger, Names, Tokens, model_name};
    use super::percent;
    use janus_base::lang::Lang;
    use janus_base::text::{money, num};
    use janus_base::tr;
    use janus_model::record::Actor;

    impl Ledger {
        /// The usage part of `status` on one subtask: the subtask, its makeup and context, each attempt and the
        /// members that spent it.
        pub fn subtask_lines(&self, subtask: &str, names: &Names, lang: Lang) -> Vec<String> {
            let Some(scope) = self.subtask(subtask).filter(|s| s.sessions > 0) else {
                return vec![tr!(
                    lang,
                    "用量：未开始（子任务 {subtask} 还没有会话）",
                    "Usage: not started (subtask {subtask} has no session yet)"
                )];
            };
            let (tokens, cost, took) = (
                tokens_text(&scope.tokens, scope.completeness, lang),
                cost_text(&scope.cost, lang),
                duration_text(scope.duration_ms, lang),
            );
            let waited = match scope.waits.as_slice() {
                [] => String::new(),
                waits => {
                    let each = super::waits_text(waits, lang.pick("用户", "the user"), lang);
                    tr!(lang, "（{each}）", " ({each})")
                }
            };
            let mut out = vec![tr!(
                lang,
                "用量：{tokens} · {cost} · 耗时 {took}{waited}",
                "Usage: {tokens} · {cost} · time {took}{waited}"
            )];
            out.extend(breakdown_text(&scope.tokens, lang));
            out.extend(self.latest_context(subtask).and_then(|c| context_text(c, lang)));
            for a in self.attempts.iter().filter(|a| a.subtask == subtask) {
                let (n, actor, state) = (a.n, who(&a.actor, names, lang), a.state.label_in(lang));
                let tokens = tokens_text(&a.tokens, a.completeness, lang);
                let note = a.note.as_ref().map(|n| tr!(lang, "（{n}）", " ({n})")).unwrap_or_default();
                let took = duration_text(a.duration_ms, lang);
                let cost = if a.cost.reported() { format!(" · {}", cost_text(&a.cost, lang)) } else { String::new() };
                out.push(tr!(
                    lang,
                    "尝试 {n}：{actor} · {state} · {tokens}{note} · {took}{cost}",
                    "Attempt {n}: {actor} · {state} · {tokens}{note} · {took}{cost}"
                ));
            }
            let missing = lang.pick("未上报", "not reported");
            for g in self.subtask_usage(subtask, names, lang) {
                let models: Vec<String> = g
                    .models
                    .iter()
                    .map(|m| {
                        format!(
                            "{} {}",
                            model_name(&m.model, lang),
                            m.tokens.total.map(num).unwrap_or_else(|| missing.into())
                        )
                    })
                    .collect();
                let tokens = g.tokens.total.map(|n| format!("{} tokens", num(n))).unwrap_or_else(|| missing.into());
                let models = if models.is_empty() {
                    String::new()
                } else {
                    let models = models.join(lang.pick("、", ", "));
                    tr!(lang, " · 模型：{models}", " · models {models}")
                };
                let name = &g.name;
                out.push(tr!(lang, "成员 {name}：{tokens}{models}", "Member {name}: {tokens}{models}"));
            }
            out
        }
    }

    /// A range's tokens in words: the number with its completeness, or 「未上报」.
    pub(in crate::usage) fn tokens_text(tokens: &Tokens, completeness: Completeness, lang: Lang) -> String {
        match tokens.total {
            Some(n) => {
                let (n, how) = (num(n), completeness.label_in(lang));
                tr!(lang, "{n} tokens（{how}）", "{n} tokens ({how})")
            }
            None => lang.pick("未上报", "not reported").into(),
        }
    }

    /// What the tokens are made of, as far as the agents said: `构成：输入 … · 缓存读取 … · 输出 …`.
    /// A part that is 0 or was never reported is left out.
    pub(in crate::usage) fn breakdown_text(tokens: &Tokens, lang: Lang) -> Option<String> {
        let labels = [
            lang.pick("输入", "input"),
            lang.pick("缓存读取", "cache read"),
            lang.pick("缓存写入", "cache write"),
            lang.pick("输出", "output"),
        ];
        let (parts, thought) = super::token_parts(tokens, labels)?;
        let thought =
            thought.map(|t| tr!(lang, "（输出中推理 {t}）", " (reasoning within output {t})")).unwrap_or_default();
        Some(tr!(lang, "构成：{parts}{thought}", "Makeup: {parts}{thought}"))
    }

    pub(in crate::usage) fn cost_text(cost: &Cost, lang: Lang) -> String {
        let parts: Vec<String> = cost
            .lines
            .iter()
            .map(|l| {
                let amount = money(l.amount);
                match (l.currency.as_str(), l.sessions) {
                    ("", _) => tr!(lang, "{amount}（未标注币种）", "{amount} (no currency given)"),
                    (c, 1) => format!("{amount} {c}"),
                    (c, n) => tr!(lang, "{amount} {c}（{n} 个会话）", "{amount} {c} ({n} sessions)"),
                }
            })
            .collect();
        match parts.len() {
            0 => lang.pick("费用：未上报", "cost: not reported").into(),
            1 if !cost.lines[0].currency.is_empty() => {
                let part = &parts[0];
                tr!(lang, "费用：{part}", "cost: {part}")
            }
            _ => {
                let parts = parts.join(" + ");
                tr!(
                    lang,
                    "费用：{parts}（币种或口径不同，未合并）",
                    "cost: {parts} (different currencies or bases, not added up)"
                )
            }
        }
    }

    pub(in crate::usage) fn context_text(context: &Context, lang: Lang) -> Option<String> {
        if context.reports == 0 {
            return None;
        }
        let used = context.used.map(num).unwrap_or_else(|| lang.pick("未上报", "not reported").into());
        let mut line = match context.size {
            Some(size) => {
                let (size, ratio) = (
                    num(size),
                    context.ratio().map(percent).unwrap_or_else(|| lang.pick("没有比例", "no ratio").into()),
                );
                tr!(
                    lang,
                    "最近一次会话的上下文 {used} / {size}（{ratio}）",
                    "Latest session's context {used} / {size} ({ratio})"
                )
            }
            None => tr!(lang, "最近一次会话的上下文 {used}", "Latest session's context {used}"),
        };
        if let (Some(peak), Some(used)) = (context.peak, context.used)
            && peak > used
        {
            let peak = num(peak);
            line.push_str(&tr!(lang, " · 峰值 {peak}", " · peak {peak}"));
        }
        Some(line)
    }

    pub(in crate::usage) fn duration_text(ms: Option<i64>, lang: Lang) -> String {
        match ms {
            Some(ms) => {
                let d = janus_base::text::duration(ms, lang);
                tr!(lang, "{d}（总时长）", "{d} (total)")
            }
            None => lang.pick("没有时长记录", "no time recorded").into(),
        }
    }

    pub(in crate::usage) fn who(actor: &str, names: &Names, lang: Lang) -> String {
        if actor == Actor::Lead.as_str() {
            return lang.pick("负责人", "the lead").into();
        }
        names.get(actor).cloned().unwrap_or_else(|| actor.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::super::Tokens;
    use super::*;

    #[test]
    fn a_makeup_names_only_the_kinds_above_zero_and_the_reasoning_apart() {
        let t = Tokens {
            total: Some(1500),
            input: Some(1000),
            cached_read: Some(0),
            output: Some(500),
            thought: Some(200),
            ..Default::default()
        };
        let scope = |tokens| Scope { tokens, ..Default::default() };
        assert_eq!(breakdown(&scope(t), Lang::En).as_deref(), Some("Input 1,000 · Output 500 (reasoning output: 200)"));
        assert_eq!(
            agent::breakdown_text(&t, Lang::Zh).as_deref(),
            Some("构成：输入 1,000 · 输出 500（输出中推理 200）")
        );
        let no_thought = Tokens { thought: Some(0), ..t };
        assert_eq!(breakdown(&scope(no_thought), Lang::Zh).as_deref(), Some("输入 1,000 · 输出 500"));
        assert_eq!(breakdown(&scope(Tokens::default()), Lang::Zh), None, "nothing reported, no makeup");
    }

    /// Each reminder says what it noticed, with its numbers as the card writes them.
    #[test]
    fn each_reminder_says_what_it_noticed() {
        let say = |r: Reminder| (reminder(&r, Lang::En), reminder(&r, Lang::Zh));
        let (en, zh) = say(Reminder::Tokens { total: 2_500_000, threshold: 2_000_000 });
        assert_eq!(en, "High token usage: 2,500,000 tokens reported, reaching the default threshold of 2,000,000");
        assert_eq!(zh, "Token 用量偏高：已上报 2,500,000 tokens，达到默认提醒阈值 2,000,000");
        let (en, _) = say(Reminder::OneSubtask { subtask: "T2".into(), total: 1000, share: 0.8 });
        assert_eq!(en, "Most usage is concentrated in one subtask: T2 accounts for 80% of 1,000");
        let (en, zh) = say(Reminder::IdleTeam { collaborators: 4, minutes: 30 });
        assert_eq!(en, "No subtasks completed in 30 minutes with 4 collaborators");
        assert_eq!(zh, "协作者多但没有有效产出：4 个协作者，30 分钟内没有任何子任务成功");
        assert_eq!(say(Reminder::CostUnknown).0, "Cost unknown: tokens were reported, but no session reported a cost");
    }

    /// The subtasks' time splits into work, critique and rework, the parts that took none
    /// left out; a subtask not started says so, one started its tokens and how long it took.
    #[test]
    fn a_subtasks_time_and_detail_name_only_what_happened() {
        let split = |work_ms, critique_ms, rework_ms| TimeSplit { work_ms, critique_ms, rework_ms, span_ms: 0 };
        assert_eq!(time_value(&split(0, 0, 0), Lang::En), None);
        assert_eq!(time_value(&split(60_000, 0, 0), Lang::En).as_deref(), Some("1 min 00 sec: work 1 min 00 sec"));
        assert_eq!(
            time_value(&split(120_000, 60_000, 60_000), Lang::Zh).as_deref(),
            Some("4 分 00 秒：执行 2 分 00 秒 · 挑错 1 分 00 秒 · 返工 1 分 00 秒")
        );
        assert_eq!(time_value(&split(400, 0, 0), Lang::Zh).as_deref(), Some("不到 1 秒：执行不到 1 秒"));
        assert_eq!(subtask_detail(&Scope::default(), Lang::En), "Not started");
        let started = Scope { sessions: 1, duration_ms: Some(90_000), ..Default::default() };
        assert_eq!(subtask_detail(&started, Lang::En), "Not reported · 1 min 30 sec");
        let reported = Scope {
            sessions: 1,
            tokens: Tokens { total: Some(1500), ..Default::default() },
            completeness: Completeness::Complete,
            ..Default::default()
        };
        assert_eq!(subtask_detail(&reported, Lang::Zh), "1,500 tokens（完整）");
    }

    #[test]
    fn no_cost_reads_as_not_reported() {
        assert_eq!(cost_amounts(&Cost::default(), true, Lang::En), None);
        assert_eq!(cost_detail(&Cost::default(), Lang::En), "Not reported");
    }

    #[test]
    fn numbers_are_written_as_the_apps_wrote_them() {
        assert_eq!(percent(0.26), "26%");
        assert_eq!(duration(7_260_000, Lang::En), "2 hr 1 min");
    }

    fn run(
        tokens: Tokens,
        how: Completeness,
        ms: i64,
        context: super::super::Context,
        cost: Vec<super::super::CostLine>,
    ) -> Ledger {
        let mut l = super::super::ledger(&[]);
        l.run.tokens = tokens;
        l.run.completeness = how;
        l.run.duration_ms = Some(ms);
        l.run.context = context;
        l.run.cost = Cost { reported_sessions: cost.len(), lines: cost, missing_sessions: 0 };
        l
    }

    #[test]
    fn the_run_card_keeps_the_reported_numbers_in_order() {
        let context = super::super::Context { used: Some(78_000), peak: Some(90_000), size: Some(200_000), reports: 4 };
        let usd = |sessions| super::super::CostLine { currency: "USD".into(), amount: 44.2864, sessions };
        let tokens =
            Tokens { total: Some(76_800_000), input: Some(50_000_000), output: Some(1_000_000), ..Default::default() };
        let all = run(tokens, Completeness::Complete, 2_878_000, context, vec![usd(1)]);
        let w = words(&all, Lang::Zh);
        assert_eq!(
            w.card.join(" · "),
            "用量 76.8M tokens（完整） · 费用 44.2864 USD · 耗时 47 分 58 秒（总时长） · 上下文 39%"
        );
        assert_eq!(w.elapsed, 2);
        // A screen reader gets every digit, never the compact form.
        assert_eq!(
            words(&all, Lang::En).voice.join(", "),
            "Usage: 76,800,000 tokens (Complete), Cost: 44.2864 USD, Elapsed: 47 min 58 sec (total time), Context: 78,000 / 200,000 (39%) · Peak: 90,000"
        );
        // The card leaves 「N 个会话」 to the expanded rows.
        let many = run(tokens, Completeness::Complete, 2_878_000, context, vec![usd(9)]);
        let w = words(&many, Lang::Zh);
        assert!(w.card.contains(&"费用 44.2864 USD".to_string()));
        assert!(w.rows.iter().any(|r| r.value == "44.2864 USD（9 个会话）"));
    }

    #[test]
    fn the_run_card_leaves_out_what_was_not_reported() {
        let partial = run(
            Tokens { total: Some(15_400), ..Default::default() },
            Completeness::Partial,
            65_000,
            Default::default(),
            vec![],
        );
        assert_eq!(
            words(&partial, Lang::En).card.join(" · "),
            "Usage: 15.4K tokens (Partially reported) · Elapsed: 1 min 05 sec (total time)"
        );
        let context = super::super::Context { used: Some(52_000), peak: None, size: Some(200_000), reports: 2 };
        let context_only = run(Tokens::default(), Completeness::Missing, 2_000, context, vec![]);
        assert_eq!(words(&context_only, Lang::Zh).card.join(" · "), "耗时 2 秒（总时长） · 上下文 26%");
    }

    #[test]
    fn an_empty_ledger_says_what_is_missing_and_still_has_its_time() {
        let w = words(&super::super::ledger(&[]), Lang::Zh);
        assert_eq!(w.card, vec!["没有时长记录".to_string()]);
        assert_eq!(w.elapsed, 0);
        assert_eq!(w.rows.last().map(|r| r.value.as_str()), Some("负责人未上报 · 协作者未上报"));
        assert_eq!(w.sessions, "0 个会话");
        assert!(w.reminders.is_none());
    }
}
