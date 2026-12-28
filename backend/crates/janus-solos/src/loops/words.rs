//! What the clients say about a Loop, written here once: its schedule in words (and in the shape
//! the Loop form edits), its state as a pill, when it wakes next, the time it asked for itself and
//! how many runs it dispatched. Times are written here too, in Janus's time zone (`text::Clock`):
//! a client never converts one through its own zone.

use super::LoopPhase;
use janus_base::lang::Lang;
use janus_base::text::Clock;
use janus_base::tr;
use janus_model::loops::WakeReason;
use serde::Serialize;
use serde_json::{Value, json};

/// The minutes and hours the Loop form offers for "every few minutes" and "every few hours".
pub const MINUTE_CHOICES: [u32; 5] = [5, 10, 15, 20, 30];
pub const HOUR_CHOICES: [u32; 7] = [1, 2, 3, 4, 6, 8, 12];

/// A schedule as the Loop form shows it: one of the common shapes, or any other cron expression.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Shape {
    /// Every `minutes` minutes, on the clock.
    Minutes {
        minutes: u32,
    },
    /// Every `hours` hours, on the hour.
    Hours {
        hours: u32,
    },
    Daily {
        hour: u32,
        minute: u32,
    },
    Weekdays {
        hour: u32,
        minute: u32,
    },
    /// On one day of the week, 0 Sunday.
    Weekly {
        day: u32,
        hour: u32,
        minute: u32,
    },
    /// On one day of the month.
    Monthly {
        day: u32,
        hour: u32,
        minute: u32,
    },
    Cron {
        cron: String,
    },
}

/// The shape cron expression `cron` has, `Cron` when it is none of the common ones.
pub fn shape(cron: &str) -> Shape {
    let f: Vec<&str> = cron.split_whitespace().collect();
    let other = Shape::Cron { cron: f.join(" ") };
    if f.len() != 5 || f[3] != "*" {
        return other;
    }
    let (mi, h, d, w) = (f[0], f[1], f[2], f[4]);
    let every = |s: &str| s.strip_prefix("*/").and_then(|n| n.parse::<u32>().ok());
    let num = |s: &str| s.parse::<u32>().ok();
    if let Some(m) = every(mi)
        && h == "*"
        && d == "*"
        && w == "*"
        && MINUTE_CHOICES.contains(&m)
    {
        return Shape::Minutes { minutes: m };
    }
    let Some(minute) = num(mi).filter(|m| *m < 60) else { return other };
    if minute == 0 && h == "*" && d == "*" && w == "*" {
        return Shape::Hours { hours: 1 };
    }
    if minute == 0
        && let Some(x) = every(h)
        && d == "*"
        && w == "*"
        && HOUR_CHOICES.contains(&x)
    {
        return Shape::Hours { hours: x };
    }
    let Some(hour) = num(h).filter(|h| *h < 24) else { return other };
    match (d, w) {
        ("*", "*") => Shape::Daily { hour, minute },
        ("*", "1-5") => Shape::Weekdays { hour, minute },
        ("*", _) => num(w).filter(|x| *x <= 6).map_or(other, |day| Shape::Weekly { day, hour, minute }),
        (_, "*") => num(d).filter(|x| (1..=31).contains(x)).map_or(other, |day| Shape::Monthly { day, hour, minute }),
        _ => other,
    }
}

/// A day of the week, 0 Sunday.
fn weekday(d: u32, l: Lang) -> &'static str {
    const ZH: [&str; 7] = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
    const EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    l.pick(ZH[(d % 7) as usize], EN[(d % 7) as usize])
}

/// The schedule in words: every 30 minutes, weekdays at 09:00, …
pub fn words(s: &Shape, l: Lang) -> String {
    let at = |h: &u32, m: &u32| format!("{h:02}:{m:02}");
    match s {
        Shape::Minutes { minutes } => tr!(l, "每 {minutes} 分钟", "Every {minutes} minutes"),
        Shape::Hours { hours: 1 } => l.pick("每小时", "Every hour").into(),
        Shape::Hours { hours } => tr!(l, "每 {hours} 小时", "Every {hours} hours"),
        Shape::Daily { hour, minute } => tr!(l, "每天 {}", "Every day at {}", at(hour, minute)),
        Shape::Weekdays { hour, minute } => tr!(l, "工作日 {}", "Weekdays at {}", at(hour, minute)),
        Shape::Weekly { day, hour, minute } => {
            tr!(l, "每{} {}", "Every {} at {}", weekday(*day, l), at(hour, minute))
        }
        Shape::Monthly { day, hour, minute } => {
            tr!(l, "每月 {day} 日 {}", "Monthly on day {day} at {}", at(hour, minute))
        }
        Shape::Cron { cron } => tr!(l, "cron：{cron}", "cron: {cron}"),
    }
}

/// The times a schedule comes round next, in a line: 「接下来：…」; `None` when it never does.
pub fn upcoming(next: &[i64], clock: &Clock, lang: Lang) -> Option<String> {
    let times: Vec<String> = next.iter().map(|at| clock.date_time(*at, lang)).collect();
    (!times.is_empty()).then(|| {
        let times = times.join(" · ");
        tr!(lang, "接下来：{times}", "Next: {times}")
    })
}

/// Loop `view` (as `Solos::loop_view` gives it) with what the clients show of it, written in `lang`:
/// `scheduleText` (its schedule in words, or that it wakes only when called), `scheduleShape`
/// (the form's shape of its cron expression; `null` without a schedule), `pill` (its state:
/// working, paused, error or idle), `wakesAt` (when it wakes next, while it sleeps) and `wakes`
/// (that time in words, 「明天 09:00 开工」, or that it waits its turn), `whenText` (its schedule with that, or with
/// its state: 「每小时，今天 05:00 开工」, 「每小时，已暂停」), and `asked` (the time it asked for itself and why,
/// when that is what wakes it next, with `text`). Times are written by `clock`, in Janus's time zone.
pub fn shown(mut view: Value, lang: Lang, clock: &Clock) -> Value {
    let l = lang;
    let s = view["status"].clone();
    let cron = view["schedule"]["cron"].as_str().map(shape);
    let phase = s["phase"].as_str().and_then(LoopPhase::parse);
    let (text, tone) = match phase {
        Some(LoopPhase::Awake) => (l.pick("干活中", "Working"), "blue"),
        Some(LoopPhase::Paused) => (l.pick("已暂停", "Paused"), "gray"),
        Some(LoopPhase::Failed) => (l.pick("出错了", "Error"), "red"),
        Some(LoopPhase::Sleeping) | None => (l.pick("摸鱼中", "Idle"), "gray"),
    };
    let wakes_at = s["nextWakeAt"].as_i64().filter(|_| phase == Some(LoopPhase::Sleeping));
    let when = wakes_at.map(|at| clock.date_time(at, l));
    let chosen = s["nextWakeReason"].as_str().and_then(WakeReason::parse) == Some(WakeReason::Chosen);
    let asked = chosen.then_some(()).and(wakes_at).map(|at| {
        let (when, why) = (clock.date_time(at, l), s["nextWakeWhy"].as_str().unwrap_or_default());
        let text = if why.is_empty() {
            tr!(l, "它约了 {when} 再看一次", "It asked to look again at {when}")
        } else {
            tr!(l, "它约了 {when} 再看一次：{why}", "It asked to look again at {when}: {why}")
        };
        json!({ "at": at, "why": why, "text": text })
    });
    let schedule = match &cron {
        Some(c) => words(c, l),
        None => l.pick("只在你叫它时", "Only when you call it").into(),
    };
    view["scheduleShape"] = json!(cron);
    view["pill"] = json!({ "text": text, "tone": tone });
    view["wakesAt"] = json!(wakes_at);
    // Its time came, and it waits for what Janus does on its own before it.
    let in_line = phase == Some(LoopPhase::Sleeping) && s["waiting"] == true;
    let wakes = match &when {
        _ if in_line => Some(l.pick("排队中，轮到就开工", "waiting its turn").to_string()),
        w => w.as_ref().map(|w| tr!(l, "{w} 开工", "wakes {w}")),
    };
    let now = wakes.as_deref().unwrap_or(text);
    view["whenText"] = json!(tr!(l, "{schedule}，{now}", "{schedule}, {now}"));
    view["scheduleText"] = json!(schedule);
    view["wakes"] = json!(wakes);
    view["asked"] = json!(asked);
    // A wake asked for while it works only queues another: 「现在开工」 waits for it to rest.
    let working = phase == Some(LoopPhase::Awake);
    view["canWake"] = json!(!working);
    view["wakeNote"] = json!(working.then(|| l.pick("它正在看", "It's looking right now")));
    view
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_times_come_in_one_line_and_none_when_it_never_comes_round() {
        let clock = Clock { now: 0, zone: jiff::tz::TimeZone::UTC };
        let (a, b) = (clock.date_time(3_600_000, Lang::Zh), clock.date_time(7_200_000, Lang::Zh));
        assert_eq!(upcoming(&[3_600_000, 7_200_000], &clock, Lang::Zh), Some(format!("接下来：{a} · {b}")));
        assert_eq!(upcoming(&[], &clock, Lang::En), None);
    }

    #[test]
    fn a_schedule_reads_as_the_form_shows_it() {
        let cases = [
            ("*/15 * * * *", Shape::Minutes { minutes: 15 }, "每 15 分钟"),
            ("0 * * * *", Shape::Hours { hours: 1 }, "每小时"),
            ("0 */6 * * *", Shape::Hours { hours: 6 }, "每 6 小时"),
            ("5 9 * * *", Shape::Daily { hour: 9, minute: 5 }, "每天 09:05"),
            ("0 18 * * 1-5", Shape::Weekdays { hour: 18, minute: 0 }, "工作日 18:00"),
            ("30 8 * * 0", Shape::Weekly { day: 0, hour: 8, minute: 30 }, "每周日 08:30"),
            ("0 7 15 * *", Shape::Monthly { day: 15, hour: 7, minute: 0 }, "每月 15 日 07:00"),
            ("*/7 * * * *", Shape::Cron { cron: "*/7 * * * *".into() }, "cron：*/7 * * * *"),
            ("0 9 * 1 *", Shape::Cron { cron: "0 9 * 1 *".into() }, "cron：0 9 * 1 *"),
        ];
        for (cron, want, text) in cases {
            let s = shape(cron);
            assert_eq!(s, want, "{cron}");
            assert_eq!(words(&s, Lang::Zh), text);
        }
        assert_eq!(words(&shape("30 8 * * 2"), Lang::En), "Every Tuesday at 08:30");
        assert_eq!(json!(shape("5 9 * * *")), json!({ "kind": "daily", "hour": 9, "minute": 5 }));
    }

    #[test]
    fn a_loop_says_its_state_and_when_it_wakes() {
        let sleeping = json!({
            "schedule": { "cron": "0 9 * * 1-5" },
            "status": { "phase": "sleeping", "nextWakeAt": 100, "nextWakeReason": "self", "nextWakeWhy": "再看 CI",
                        "dispatched": { "running": 1, "delivered": 2 } },
        });
        // 100 ms after the epoch, read in Shanghai from the same day.
        let clock = Clock { now: 0, zone: jiff::tz::TimeZone::get("Asia/Shanghai").unwrap() };
        let v = shown(sleeping, Lang::Zh, &clock);
        assert_eq!(v["scheduleText"], "工作日 09:00");
        assert_eq!(v["pill"], json!({ "text": "摸鱼中", "tone": "gray" }));
        assert_eq!(v["wakesAt"], 100);
        assert_eq!(v["asked"], json!({ "at": 100, "why": "再看 CI", "text": "它约了 今天 08:00 再看一次：再看 CI" }));
        assert_eq!(v["wakes"], "今天 08:00 开工");
        assert_eq!(v["whenText"], "工作日 09:00，今天 08:00 开工");
        assert!(v["wakeNote"].is_null());
        let elsewhere = Clock { now: 0, zone: jiff::tz::TimeZone::get("America/Chicago").unwrap() };
        assert_eq!(
            shown(v.clone(), Lang::En, &elsewhere)["wakes"],
            "wakes Today at 18:00",
            "the zone given, not the system's"
        );
        let in_line = json!({ "schedule": null, "status": { "phase": "sleeping", "waiting": true } });
        assert_eq!(shown(in_line, Lang::Zh, &clock)["wakes"], "排队中，轮到就开工");
        let paused =
            shown(json!({ "schedule": null, "status": { "phase": "paused", "nextWakeAt": 5 } }), Lang::En, &clock);
        assert_eq!(paused["scheduleText"], "Only when you call it");
        assert!(paused["scheduleShape"].is_null() && paused["wakesAt"].is_null() && paused["asked"].is_null());
        assert_eq!(paused["pill"]["text"], "Paused");
        assert_eq!(paused["whenText"], "Only when you call it, Paused", "with no next time, what it is doing instead");
        assert!(paused["wakes"].is_null());
        assert!(paused["canWake"] == true && v["canWake"] == true, "a resting loop can be woken");
        let working = shown(json!({ "schedule": null, "status": { "phase": "awake" } }), Lang::Zh, &clock);
        assert_eq!(
            (&working["canWake"], &working["wakeNote"]),
            (&json!(false), &json!("它正在看")),
            "not while it works"
        );
        assert_eq!(working["pill"], json!({ "text": "干活中", "tone": "blue" }));
        let failed =
            shown(json!({ "schedule": null, "status": { "phase": "failed", "nextWakeAt": 5 } }), Lang::Zh, &clock);
        assert_eq!(failed["pill"], json!({ "text": "出错了", "tone": "red" }));
        assert!(failed["wakesAt"].is_null(), "only a sleeping loop says when it wakes");
    }
}
