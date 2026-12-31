//! An Agent's quota as the person reads it: each window with how much of it is used and when it
//! resets, and as of when. Clients only lay it out.

use super::account::{AgentQuota, DAY, QuotaWindow, Standing, WEEK, WindowState};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_base::text::{Clock, joined_zh};
use janus_base::tr;
use janus_kernel::Kernel;
use serde::Serialize;

/// What an Agent's 「额度」 says (`quota` of an Agent in `GET /api/setup`).
#[derive(Clone, Debug, Serialize)]
pub struct Shown {
    /// The windows that are not over; may be empty.
    pub windows: Vec<Line>,
    /// As of when that is, or that every window reported is over.
    pub note: String,
}

/// One window in words.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub name: String,
    pub used: String,
    /// Empty when the runtime did not say.
    pub resets: String,
    /// Amber when little or nothing is left.
    pub tone: Tone,
}

/// Agent's report in `l`; none before it reported any window.
pub fn shown(s: &Standing, l: Lang) -> Option<Shown> {
    let (all, clock) = (&s.quota.windows, &s.clock);
    if all.is_empty() {
        return None;
    }
    let windows: Vec<Line> =
        all.iter().filter(|w| !w.over(s.quota.read_at, clock.now)).map(|w| line(w, all, clock, l)).collect();
    let when = clock.date_time(s.quota.read_at, l);
    let note = if windows.is_empty() {
        l.pick(
            "上次读到的额度都已经重置，下次用到时更新",
            "Everything last reported has reset since; it updates the next time this Agent is used",
        )
        .into()
    } else {
        tr!(l, "{when} 的数", "As reported: {when}")
    };
    Some(Shown { windows, note })
}

fn line(w: &QuotaWindow, all: &[QuotaWindow], clock: &Clock, l: Lang) -> Line {
    let standing = w.standing();
    let gone = standing == WindowState::Exceeded;
    let used = match (w.used, w.state) {
        _ if gone => l.pick("用完了", "Used up").into(),
        (Some(p), _) => tr!(l, "用了 {p}%", "{p}% used"),
        (None, Some(WindowState::Warning)) => l.pick("快用完了", "Almost used up").into(),
        (None, _) => l.pick("还有", "Some left").into(),
    };
    let low = standing != WindowState::Ok;
    Line { name: name(w, all, l), used, resets: resets(w, clock, l), tone: if low { Tone::Amber } else { Tone::Gray } }
}

/// When window `w` resets; empty when the runtime did not say.
fn resets(w: &QuotaWindow, clock: &Clock, l: Lang) -> String {
    w.resets_at.map_or_else(String::new, |at| {
        let when = clock.date_time(at, l);
        tr!(l, "{when} 重置", "Resets: {when}")
    })
}

/// A window with little or nothing left, for telling the person of it once.
#[derive(Clone, Debug)]
pub struct Short {
    pub window: QuotaWindow,
    /// Nothing is left of it.
    pub gone: bool,
    /// Its name, what is left, and when it resets: 「每周还剩 8%，12月25日 14:02 重置」.
    pub words: String,
}

/// The windows of report `s` not over yet with little or nothing left.
pub fn short(s: &Standing, l: Lang) -> Vec<Short> {
    let (all, clock) = (&s.quota.windows, &s.clock);
    all.iter()
        .filter(|w| !w.over(s.quota.read_at, clock.now) && w.standing() != WindowState::Ok)
        .map(|w| {
            let gone = w.standing() == WindowState::Exceeded;
            let name = name(w, all, l);
            let left = match w.used {
                _ if gone => l.pick("用完了", "used up").into(),
                Some(p) => tr!(l, "还剩 {}%", "{}% left", 100 - p),
                None => l.pick("快用完了", "almost used up").to_string(),
            };
            let left = match l {
                Lang::Zh => joined_zh(&[&name, &left]),
                Lang::En => format!("{name}: {left}"),
            };
            let resets = resets(w, clock, l);
            let words = match resets.is_empty() {
                true => left,
                false => tr!(l, "{left}，{resets}", "{left} ({resets})"),
            };
            Short { window: w.clone(), gone, words }
        })
        .collect()
}

/// What window `w` is called: its length, after the model it is of. By the runtime's own name when
/// another in `all` is as long.
fn name(w: &QuotaWindow, all: &[QuotaWindow], l: Lang) -> String {
    let twin = all.iter().filter(|x| x.of == w.of && x.minutes == w.minutes).count() > 1;
    let length = match w.minutes {
        _ if twin && !w.label.is_empty() => w.label.clone(),
        WEEK => l.pick("每周", "Weekly").into(),
        DAY => l.pick("每天", "Daily").into(),
        m if m % DAY == 0 => tr!(l, "{} 天", "{} days", m / DAY),
        60 => l.pick("1 小时", "1 hour").into(),
        m if m % 60 == 0 => tr!(l, "{} 小时", "{} hours", m / 60),
        m => tr!(l, "{m} 分钟", "{m} minutes"),
    };
    match &w.of {
        None => length,
        Some(of) => {
            let lower = length.to_lowercase();
            tr!(l, "{of}，{length}", "{of}, {lower}")
        }
    }
}

/// Until when Agent `id`, called `name`, said that it has no quota as it last refused a turn, for the
/// card that asks how to go on; empty when it did not say.
pub fn resets_line(k: &Kernel, id: &str, name: &str, clock: &Clock, l: Lang) -> Result<String> {
    let refused = k.db.get::<AgentQuota>(id)?.and_then(|q| q.refused);
    Ok(refused.map_or_else(String::new, |r| {
        let when = clock.date_time_within(r.resets_at, l);
        if r.resets_at > clock.now {
            tr!(l, "{name} 给的重置时间：{when}。", "{name} says its quota resets {when}.")
        } else {
            tr!(l, "{name} 给的重置时间（{when}）已经过了。", "The reset time {name} gave, {when}, has passed.")
        }
    }))
}
