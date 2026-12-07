//! The usage bill of Settings › 用量账单 as a receipt: the period in Janus's time zone, the
//! headline (an estimate at list prices, or the token total), the stats, each Agent with its models,
//! the token parts, the notes and the whole bill as text to copy. Built from `bill::period`; the
//! clients draw the lines (`GET /api/usage/receipt`).
// @project-doc docs/architecture/20261206-macos_run_page.md#usage_bill

use crate::lang::{Lang, tr};
use crate::text::{compact, money, num};
use crate::wire::wire_enum;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use serde_json::{Value, json};

/// `$6,389.62`, `$0.35`, `<$0.01`: an estimate in US dollars.
pub fn usd(v: f64) -> String {
    if v > 0.0 && v < 0.005 {
        return "<$0.01".into();
    }
    let cents = (v * 100.0).round() as i64;
    format!("${}.{:02}", num(cents / 100), cents % 100)
}

/// Each reported amount with its currency and how many sessions it sums; never added across
/// currencies.
fn cost_detail(cost: &Value, lang: Lang) -> Option<String> {
    let lines = cost["lines"].as_array()?;
    if lines.is_empty() {
        return None;
    }
    let parts: Vec<String> = lines
        .iter()
        .map(|l| {
            let (amount, currency, sessions) = (
                money(l["amount"].as_f64().unwrap_or(0.0)),
                l["currency"].as_str().unwrap_or(""),
                l["sessions"].as_i64().unwrap_or(1),
            );
            if currency.is_empty() {
                tr!(lang, "{amount}（未标注币种）", "{amount} (currency unspecified)")
            } else if sessions > 1 {
                tr!(lang, "{amount} {currency}（{sessions} 个会话）", "{amount} {currency} ({sessions} sessions)")
            } else {
                format!("{amount} {currency}")
            }
        })
        .collect();
    Some(parts.join(lang.pick("；", "; ")))
}

wire_enum! {
    /// A period the usage bill covers, in Janus's time zone.
    pub enum Period {
        /// The last seven days, today included.
        Week = "week",
        /// The last thirty days, today included.
        Days30 = "days30",
        ThisMonth = "thisMonth",
        LastMonth = "lastMonth",
    }
}

/// The days a period covers in Janus's time zone: `[from, to)`, whole days from midnight to
/// midnight (a day across a clock change is 23 or 25 hours), the last of them today (or the last
/// day of last month).
pub fn range(period: Period, now: i64, zone: &TimeZone) -> Option<(i64, i64)> {
    let today = Timestamp::from_millisecond(now).ok()?.to_zoned_datetime(zone.clone()).date();
    let tomorrow = today.tomorrow().ok()?;
    let month = today.first_of_month();
    let days = |n: i64| tomorrow.checked_sub(Span::new().days(n)).ok();
    let (from, to) = match period {
        Period::Week => (days(7)?, tomorrow),
        Period::Days30 => (days(30)?, tomorrow),
        Period::ThisMonth => (month, tomorrow),
        Period::LastMonth => (month.checked_sub(Span::new().months(1)).ok()?, month),
    };
    let midnight = |d: Date| d.to_zoned_datetime(zone.clone()).ok().map(|z| z.timestamp().as_millisecond());
    Some((midnight(from)?, midnight(to)?))
}

/// A date in `lang`'s pattern, in Janus's time zone: 2026年11月26日, Nov 26, 2026.
fn date(ms: i64, zone: &TimeZone, lang: Lang, time: bool) -> String {
    let dt = Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(zone.clone()).datetime();
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (y, m, d) = (dt.year(), dt.month(), dt.day());
    let clock = format!("{:02}:{:02}", dt.hour(), dt.minute());
    match (lang, time) {
        (Lang::Zh, false) => format!("{y}年{m}月{d}日"),
        (Lang::Zh, true) => format!("{y}年{m}月{d}日 {clock}"),
        (Lang::En, false) => format!("{} {d}, {y}", MONTHS[(m - 1) as usize]),
        (Lang::En, true) => format!("{} {d}, {y}, {clock}", MONTHS[(m - 1) as usize]),
    }
}

fn row(label: &str, value: String) -> Value {
    json!({ "label": label, "value": value })
}

/// A payer's or a model's amount: the estimate with the tokens beside it when priced, else the
/// tokens; and what hovering it says.
fn amount(estimate: Option<f64>, tokens: &Value, turns: i64, lang: Lang) -> Value {
    let total = tokens["total"].as_i64();
    let tokens_text = total.map_or_else(|| lang.pick("未上报", "Not reported").to_string(), compact);
    let help = total.map_or_else(
        || lang.pick("没有上报 Token", "No tokens reported").to_string(),
        |t| {
            let t = num(t);
            tr!(lang, "{t} tokens · {turns} 轮", "{t} tokens · Turns: {turns}")
        },
    );
    json!({ "tokens": tokens_text, "estimate": estimate.map(usd), "help": help })
}

/// The receipt of `bill` (as `bill::period` returns it), issued at `issued`.
pub fn receipt(bill: &Value, issued: i64, zone: &TimeZone, lang: Lang) -> Value {
    let tokens = &bill["tokens"];
    let total = tokens["total"].as_i64();
    let estimate = &bill["estimate"];
    let amount_est = estimate["amount"].as_f64().unwrap_or(0.0);
    let priced = !estimate.is_null() && amount_est > 0.0;
    let not_reported = lang.pick("未上报", "Not reported");
    let headline = if priced { usd(amount_est) } else { total.map_or(not_reported.to_string(), compact) };
    let headline_caption = if priced {
        lang.pick("按 models.dev API 价格折算 · 非账单", "Estimated at models.dev API rates · Not an invoice")
    } else {
        lang.pick("Token 总量", "Total Tokens")
    };
    let cost = cost_detail(&bill["cost"], lang);
    let cost_part = match &cost {
        None => lang.pick("Agent 未上报费用", "No cost reported by agents").to_string(),
        Some(c) => tr!(lang, "Agent 上报费用 {c}", "Agent-reported cost: {c}"),
    };
    let detail: Vec<String> =
        total.map(|t| format!("{} tokens", num(t))).into_iter().chain(std::iter::once(cost_part)).collect();
    let headline_detail = detail.join(" · ");
    let (from, to) = (bill["from"].as_i64().unwrap_or(0), bill["to"].as_i64().unwrap_or(0));
    let meta = vec![
        row(
            lang.pick("区间", "Period"),
            format!("{} – {}", date(from, zone, lang, false), date(to - 1, zone, lang, false)),
        ),
        row(lang.pick("生成于", "Generated"), date(issued, zone, lang, true)),
    ];
    let n = |k: &str| bill[k].as_i64().unwrap_or(0);
    let (runs, sessions, active, days) = (n("runs"), n("sessions"), n("activeDays"), n("days"));
    let turns = num(n("turns"));
    let mut stats = vec![
        row(lang.pick("任务", "Runs"), tr!(lang, "{runs} 个", "{runs}")),
        row(lang.pick("轮次", "Turns"), tr!(lang, "{turns} 轮", "{turns}")),
        row(lang.pick("会话", "Sessions"), tr!(lang, "{sessions} 个", "{sessions}")),
        row(lang.pick("活跃天数", "Active Days"), format!("{active} / {days}")),
    ];
    if let (Some(t), true) = (total, active > 0) {
        stats
            .push(row(lang.pick("活跃日均", "Daily Average (Active Days)"), format!("{} tokens", compact(t / active))));
    }
    let mut notes = vec![];
    if !estimate.is_null() {
        let mut first = lang
            .pick(
                "估算按 models.dev 的 API 价格（不含长上下文加价），不是账单。",
                "Estimated at models.dev API rates, excluding long-context surcharges. This is not an invoice.",
            )
            .to_string();
        if let Some(at) = estimate["fetchedAt"].as_i64() {
            let when = date(at, zone, lang, true);
            first += &tr!(lang, "价格更新于 {when}。", " Prices updated {when}.");
        }
        notes.push(first);
        let unpriced = estimate["unpricedTurns"].as_i64().unwrap_or(0);
        if unpriced > 0 {
            let models: Vec<&str> =
                estimate["unpricedModels"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let models = models.join(lang.pick("、", ", "));
            notes.push(tr!(
                lang,
                "{unpriced} 轮没有价格（{models}），没有计入估算。",
                "Turns without pricing were excluded from the estimate: {unpriced} ({models})."
            ));
        }
    }
    let unreported = n("unreportedSessions");
    if unreported > 0 {
        notes.push(tr!(
            lang,
            "{unreported} 个会话没上报 Token，没算进来。",
            "{unreported} sessions reported no tokens and aren't counted."
        ));
    }
    notes.push(lang.pick("Token 总量含缓存读取。", "Total tokens include cache reads.").into());
    let groups: Vec<Value> = bill["agents"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|g| {
            let cost = (g["cost"]["reportedSessions"].as_i64().unwrap_or(0) > 0)
                .then(|| cost_detail(&g["cost"], lang).unwrap_or_else(|| not_reported.into()));
            json!({
                "name": g["name"], "cost": cost,
                "amount": amount(g["estimate"].as_f64(), &g["tokens"], g["turns"].as_i64().unwrap_or(0), lang),
                "totalText": g["tokens"]["total"].as_i64().map_or(not_reported.to_string(), num),
                "models": g["models"].as_array().into_iter().flatten().map(|m| json!({
                    "model": m["model"],
                    "amount": amount(m["estimate"].as_f64(), &m["tokens"], m["turns"].as_i64().unwrap_or(0), lang),
                    "totalText": m["tokens"]["total"].as_i64().map_or(not_reported.to_string(), num),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let mut totals = vec![row(lang.pick("Token 总量", "Total Tokens"), total.map_or(not_reported.to_string(), num))];
    for (zh, en, key) in [
        ("输入", "Input", "input"),
        ("缓存读取", "Cache Read", "cachedRead"),
        ("缓存写入", "Cache Write", "cachedWrite"),
        ("输出", "Output", "output"),
    ] {
        if let Some(v) = tokens[key].as_i64().filter(|v| *v > 0) {
            totals.push(row(lang.pick(zh, en), num(v)));
        }
    }
    if let (Some(input), Some(read)) = (tokens["input"].as_i64(), tokens["cachedRead"].as_i64()) {
        let prompt = input + read + tokens["cachedWrite"].as_i64().unwrap_or(0);
        if prompt > 0 {
            totals.push(row(
                lang.pick("缓存命中率", "Cache Hit Rate"),
                format!("{}%", (read as f64 / prompt as f64 * 100.0).round() as i64),
            ));
        }
    }
    let title = lang.pick("用量账单", "Usage");
    let groups_title = lang.pick("Agent / 模型", "Agent / Model");
    // The bill as plain text, for copying.
    let line =
        |r: &Value| tr!(lang, "{}：{}", "{}: {}", r["label"].as_str().unwrap_or(""), r["value"].as_str().unwrap_or(""));
    let mut text: Vec<String> = vec![title.to_string()];
    text.extend(meta.iter().map(line));
    text.push(String::new());
    text.push(tr!(lang, "Token 总量：{headline}（{headline_detail}）", "Total tokens: {headline} ({headline_detail})"));
    text.push(String::new());
    text.extend(stats.iter().map(line));
    if !groups.is_empty() {
        text.push(String::new());
        text.push(groups_title.into());
        for g in &groups {
            let (name, t) = (g["name"].as_str().unwrap_or(""), g["totalText"].as_str().unwrap_or(""));
            let mut l = tr!(lang, "{name}：{t}", "{name}: {t}");
            if let Some(c) = g["cost"].as_str() {
                l += &tr!(lang, "（{c}）", " ({c})");
            }
            text.push(l);
            for m in g["models"].as_array().into_iter().flatten() {
                text.push(
                    format!("  · {}：{}", m["model"].as_str().unwrap_or(""), m["totalText"].as_str().unwrap_or(""))
                        .replace('：', lang.pick("：", ": ")),
                );
            }
        }
    }
    text.push(String::new());
    text.extend(totals.iter().map(line));
    text.push(String::new());
    text.extend(notes.iter().cloned());
    json!({
        "title": title, "meta": meta, "priced": priced, "headline": headline, "headlineCaption": headline_caption,
        "headlineDetail": headline_detail,
        "headlineHelp": total.map_or_else(|| lang.pick("没有会话上报 Token", "No session reported tokens").to_string(), |t| format!("{} tokens", num(t))),
        "stats": stats, "groupsTitle": groups_title,
        "amountTitle": if priced { lang.pick("估算 · Token", "Estimate · Tokens") } else { "TOKEN" },
        "groups": groups, "totals": totals, "notes": notes, "text": text.join("\n"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * 60 * 60 * 1000;
    use crate::lang::Lang::{En, Zh};

    #[test]
    fn dollars_read_as_the_receipt_writes_them() {
        assert_eq!(
            (usd(6389.62), usd(0.35), usd(0.001), usd(0.0)),
            ("$6,389.62".into(), "$0.35".into(), "<$0.01".into(), "$0.00".into())
        );
    }

    #[test]
    fn a_period_is_whole_days_in_janus_time_zone() {
        // 2026-11-26 10:00 in Shanghai is 02:00 UTC.
        let now = jiff::Timestamp::from_second(1_795_658_400).unwrap().as_millisecond();
        let sh = TimeZone::get("Asia/Shanghai").unwrap();
        let (from, to) = range(Period::Week, now, &sh).unwrap();
        assert_eq!(to - from, 7 * DAY);
        assert_eq!(date(to - 1, &sh, Zh, false), date(now, &sh, Zh, false), "the last day is today");
        let (from, to) = range(Period::LastMonth, now, &sh).unwrap();
        assert_eq!(date(from, &sh, En, false), "Oct 1, 2026");
        assert_eq!(date(to - 1, &sh, Zh, false), "2026年10月31日");
        let (from, _) = range(Period::ThisMonth, now, &sh).unwrap();
        assert_eq!(date(from, &sh, Zh, true), "2026年11月1日 00:00");
        assert_eq!(Period::parse("year"), None);
        // New York's clocks go back on 2026-11-01: last month ends at its midnight, an hour later
        // in UTC than a fixed offset from the start of the month would put it.
        let ny = TimeZone::get("America/New_York").unwrap();
        let (from, to) = range(Period::LastMonth, now, &ny).unwrap();
        assert_eq!(
            (date(from, &ny, Zh, true), date(to, &ny, Zh, true)),
            ("2026年10月1日 00:00".into(), "2026年11月1日 00:00".into())
        );
        let (from, to) = range(Period::Week, now, &ny).unwrap();
        assert_eq!(to - from, 7 * DAY, "the week after the change has no short day");
        let (from, to) = range(Period::Days30, now, &ny).unwrap();
        assert_eq!(to - from, 30 * DAY + 60 * 60 * 1000, "thirty days across the change are an hour longer");
    }

    #[test]
    fn a_receipt_leads_with_the_estimate_and_lists_who_paid() {
        let bill = json!({
            "from": 0, "to": DAY, "runs": 2, "turns": 1200, "sessions": 3, "activeDays": 1, "days": 1, "unreportedSessions": 1,
            "tokens": { "total": 3_111_893, "input": 1000, "cachedRead": 3000, "output": 50 },
            "cost": { "lines": [{ "currency": "USD", "amount": 0.25, "sessions": 2 }], "reportedSessions": 2 },
            "estimate": { "amount": 77.04, "unpricedTurns": 2, "unpricedModels": ["m-x"] },
            "agents": [{ "name": "Claude", "tokens": { "total": 15_400 }, "turns": 3, "estimate": 1.5, "cost": {},
                "models": [{ "model": "opus", "tokens": { "total": 15_400 }, "turns": 3, "estimate": 1.5 }] }],
        });
        let r = receipt(&bill, 0, &TimeZone::UTC, Zh);
        assert_eq!((r["headline"].as_str(), r["priced"].as_bool()), (Some("$77.04"), Some(true)));
        assert_eq!(r["headlineDetail"], "3,111,893 tokens · Agent 上报费用 0.25 USD（2 个会话）");
        assert_eq!(r["meta"][0]["value"], "1970年1月1日 – 1970年1月1日");
        assert_eq!(r["stats"][1]["value"], "1,200 轮");
        assert_eq!(r["stats"][4]["value"], "3.11M tokens");
        assert_eq!(r["groups"][0]["amount"]["estimate"], "$1.50");
        assert_eq!(r["groups"][0]["amount"]["tokens"], "15.4K");
        assert!(r["groups"][0]["cost"].is_null(), "no cost reported for this agent");
        let notes: Vec<&str> = r["notes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
        assert_eq!(notes[1], "2 轮没有价格（m-x），没有计入估算。");
        assert_eq!(notes[2], "1 个会话没上报 Token，没算进来。");
        let totals: Vec<&str> = r["totals"].as_array().unwrap().iter().map(|t| t["label"].as_str().unwrap()).collect();
        assert_eq!(totals, ["Token 总量", "输入", "缓存读取", "输出", "缓存命中率"]);
        assert_eq!(r["totals"][4]["value"], "75%");
        assert!(r["text"].as_str().unwrap().contains("Claude：15,400\n  · opus：15,400"));
        let plain = receipt(&json!({ "tokens": {}, "estimate": null, "cost": {} }), 0, &TimeZone::UTC, En);
        assert_eq!(
            (plain["headline"].as_str(), plain["headlineCaption"].as_str()),
            (Some("Not reported"), Some("Total Tokens"))
        );
        assert_eq!(plain["headlineDetail"], "No cost reported by agents");
    }
}
