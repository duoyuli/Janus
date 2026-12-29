//! A schedule as the clients show it, for a Loop and for a routine of the steward's: in words, in
//! the shape the form edits, and when it comes round next. Times are written by `text::Clock`, in
//! Janus's time zone.

use janus_base::lang::Lang;
use janus_base::text::Clock;
use janus_base::tr;
use serde::Serialize;

/// The minutes and hours the schedule form offers for "every few minutes" and "every few hours".
pub const MINUTE_CHOICES: [u32; 5] = [5, 10, 15, 20, 30];
pub const HOUR_CHOICES: [u32; 7] = [1, 2, 3, 4, 6, 8, 12];

/// A schedule as the schedule form shows it: one of the common shapes, or any other cron expression.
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

/// The times a schedule comes round next, as the pieces of a line: 「接下来：… ·」「…」; none when it never does.
/// The clients break the line between the pieces only: a date in Chinese could be broken after any figure.
pub fn upcoming(next: &[i64], clock: &Clock, lang: Lang) -> Vec<String> {
    let times = next.iter().enumerate().map(|(i, at)| {
        let time = clock.date_time(*at, lang);
        let time = if i == 0 { tr!(lang, "接下来：{time}", "Next: {time}") } else { time };
        if i + 1 < next.len() { format!("{time} ·") } else { time }
    });
    times.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_next_times_come_whole_and_none_when_it_never_comes_round() {
        let clock = Clock { now: 0, zone: jiff::tz::TimeZone::UTC };
        let (a, b) = (clock.date_time(3_600_000, Lang::Zh), clock.date_time(7_200_000, Lang::Zh));
        assert_eq!(upcoming(&[3_600_000, 7_200_000], &clock, Lang::Zh), [format!("接下来：{a} ·"), b]);
        assert_eq!(upcoming(&[3_600_000], &clock, Lang::Zh), [format!("接下来：{a}")]);
        assert!(upcoming(&[], &clock, Lang::En).is_empty());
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
}
