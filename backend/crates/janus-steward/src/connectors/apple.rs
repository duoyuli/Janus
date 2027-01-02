//! Calendar, Reminders and Notes on this Mac, read through `janus-apple`: the program beside the
//! server in Janus.app (`JANUS_APPLE_HELPER` in tests), so macOS asks the person on Janus's behalf
//! and with Janus's words. It reads only what macOS allowed, through EventKit and Apple Events,
//! never the apps' files, and changes nothing; the steward keeps no sign-in for them.
//!
//! Each is read by fixed rules, in code, with no model:
//!
//! - Calendar: events from a day ago to two weeks on, each occurrence once; invitations declined
//!   and calendars subscribed to (holidays, birthdays) left aside.
//! - Reminders: those open, and those done in the last week.
//! - Notes: those changed since the last collection (a week back the first time), the newest
//!   `NOTES_MAX`; empty ones, locked ones and those in Recently Deleted never.

use super::Preset;
use crate::Steward;
use crate::store::Item;
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::process::StartAsync;
use janus_base::text::Clock;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_base::zh;
use serde::Deserialize;
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

const DAY_MS: i64 = 24 * 3600 * 1000;
/// How much of a text is kept, and how many notes one collection reads.
const TEXT: usize = 1500;
const NOTES_MAX: i64 = 50;
/// How long the person may take to answer macOS's question, and a read.
const ALLOW_WAIT: Duration = Duration::from_secs(10 * 60);
const READ_WAIT: Duration = Duration::from_secs(2 * 60);
/// What `janus-apple` exits with when macOS has not allowed it.
const DENIED: i32 = 3;

/// macOS has not allowed Janus to read the app: the person allows it in System Settings.
#[derive(Debug)]
pub(crate) struct Denied(pub Preset);

impl std::fmt::Display for Denied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "macOS 没有允许 Janus 读{}", self.0.name(Lang::Zh))
    }
}

impl std::error::Error for Denied {}

/// The program that reads the apps: the one the settings name, else `janus-apple` beside the server.
fn helper(app: &Steward) -> Result<PathBuf> {
    if !app.cfg.apple_helper.is_empty() {
        return Ok(PathBuf::from(&app.cfg.apple_helper));
    }
    let beside = std::env::current_exe()?.with_file_name("janus-apple");
    if beside.is_file() {
        return Ok(beside);
    }
    if janus_base::config::packaged() {
        bail!("Janus.app 里缺了 janus-apple，重新安装 Janus 后再试");
    }
    bail!(
        "源码运行的服务旁边没有 janus-apple：在 frontend/macos 里 swift build，再把 JANUS_APPLE_HELPER 设成构建出的 janus-apple"
    )
}

/// Run `janus-apple <preset> <args>` and take its answer; macOS's refusal comes back as `Denied`.
async fn run(app: &Steward, preset: Preset, args: &[String], wait: Duration) -> Result<Value> {
    let mut cmd = tokio::process::Command::new(helper(app)?);
    cmd.arg(preset.as_str()).args(args).kill_on_drop(true);
    let out = tokio::time::timeout(wait, cmd.start_output())
        .await
        .map_err(|_| anyhow::anyhow!(zh!("读{}超时了", preset.name(Lang::Zh))))?
        .context("janus-apple 没能启动")?;
    let said: Value = String::from_utf8_lossy(&out.stdout)
        .lines()
        .rev()
        .find_map(|l| serde_json::from_str(l).ok())
        .unwrap_or(Value::Null);
    match out.status.code() {
        Some(0) => Ok(said),
        Some(DENIED) => Err(Denied(preset).into()),
        _ => {
            let why = said["error"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| janus_base::text::one_line(&String::from_utf8_lossy(&out.stderr), 300));
            bail!(zh!("读{}没成：{why}", preset.name(Lang::Zh)))
        }
    }
}

/// Ask macOS whether Janus may read `preset`'s app: it asks the person the first time, and
/// answers at once after that. `Denied` when it may not.
pub(super) async fn allow(app: &Steward, preset: Preset) -> Result<()> {
    run(app, preset, &["allow".into()], ALLOW_WAIT).await.map(|_| ())
}

/// Where the person changes what macOS allows of `preset`'s app: System Settings' pane for it.
pub(super) fn settings_url(preset: Preset) -> &'static str {
    match preset {
        Preset::Calendar => "x-apple.systempreferences:com.apple.preference.security?Privacy_Calendars",
        Preset::Reminders => "x-apple.systempreferences:com.apple.preference.security?Privacy_Reminders",
        _ => "x-apple.systempreferences:com.apple.preference.security?Privacy_Automation",
    }
}

/// Read `preset`'s app for source `source`: Calendar's, Reminders' or Notes'; `since` is where a
/// collection of Notes goes back to.
// @project-doc docs/domains/20261206-steward_sources.md#apple_apps
pub(super) async fn gather(app: &Steward, source: &str, preset: Preset, since: i64) -> Result<Vec<Item>> {
    let clock = app.k.clock();
    let l = app.k.language();
    let item = |key: String, title: String, body: String, at: i64| Item {
        id: janus_base::util::new_id("i"),
        source: source.to_string(),
        key,
        title,
        body,
        summary: String::new(),
        at,
        link: String::new(),
        place: crate::store::Place::Whole,
    };
    match preset {
        Preset::Calendar => {
            let (from, to) = (clock.now - DAY_MS, clock.now + 14 * DAY_MS);
            let said = run(app, preset, &reading(&[from, to]), READ_WAIT).await?;
            Ok(events(&said, &clock, l).into_iter().map(|(k, t, b, at)| item(k, t, b, at)).collect())
        }
        Preset::Reminders => {
            let said = run(app, preset, &reading(&[clock.now - 7 * DAY_MS]), READ_WAIT).await?;
            Ok(reminders(&said, &clock, l).into_iter().map(|(k, t, b, at)| item(k, t, b, at)).collect())
        }
        Preset::Notes => {
            let said = run(app, preset, &reading(&[since, NOTES_MAX]), READ_WAIT).await?;
            Ok(notes(&said).into_iter().map(|(k, t, b, at)| item(k, t, b, at)).collect())
        }
        _ => bail!(zh!("{} 不是这台 Mac 上的应用", preset.name(l))),
    }
}

/// What one thing read becomes: its key, title, text and time.
type Read = (String, String, String, i64);

/// The arguments of a read: `read`, then its numbers.
fn reading(numbers: &[i64]) -> Vec<String> {
    std::iter::once("read".to_string()).chain(numbers.iter().map(i64::to_string)).collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    id: String,
    title: String,
    start: Option<i64>,
    end: Option<i64>,
    all_day: bool,
    location: String,
    notes: String,
    calendar: String,
    subscribed: bool,
    declined: bool,
    attendees: usize,
    organizer: String,
    modified: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reminder {
    id: String,
    title: String,
    notes: String,
    list: String,
    due: Option<i64>,
    due_has_time: bool,
    completed: bool,
    completed_at: Option<i64>,
    priority: i64,
    modified: Option<i64>,
}

#[derive(Deserialize)]
struct Note {
    id: String,
    title: String,
    folder: String,
    text: String,
    modified: Option<i64>,
}

/// The list `key` of what `janus-apple` answered, each that reads as `T`.
fn listed<T: serde::de::DeserializeOwned>(said: &Value, key: &str) -> Vec<T> {
    said[key].as_array().into_iter().flatten().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect()
}

/// The lines that are not empty, one under another.
fn lines(parts: &[String]) -> String {
    parts.iter().filter(|p| !p.trim().is_empty()).cloned().collect::<Vec<_>>().join("\n")
}

/// When an event is, as the model and the person read it: 「2026-12-08 周二 10:00–11:00」.
fn when(e: &Event, clock: &Clock, l: Lang) -> String {
    let Some(start) = e.start else { return String::new() };
    let day = format!("{} {}", clock.format(start, "%Y-%m-%d"), clock.weekday(start, l));
    if e.all_day {
        // Over several days it names the last too; an end at midnight is the day before's.
        let end = e.end.map(|end| clock.format((end - 1).max(start), "%Y-%m-%d"));
        let day = match end.filter(|end| !day.starts_with(end.as_str())) {
            Some(end) => format!("{day} – {end}"),
            None => day,
        };
        return tr!(l, "{day} 全天", "{day}, all day");
    }
    match e.end {
        Some(end) if clock.format(end, "%Y-%m-%d") == clock.format(start, "%Y-%m-%d") => {
            format!("{day} {}–{}", clock.time(start), clock.time(end))
        }
        Some(end) => format!("{day} {} – {} {}", clock.time(start), clock.format(end, "%Y-%m-%d"), clock.time(end)),
        None => format!("{day} {}", clock.time(start)),
    }
}

/// The events but invitations declined and calendars subscribed to.
fn events(said: &Value, clock: &Clock, l: Lang) -> Vec<Read> {
    listed::<Event>(said, "events")
        .into_iter()
        .filter(|e| !e.subscribed && !e.declined)
        .map(|e| {
            let time = when(&e, clock, l);
            let people = match (e.attendees, e.organizer.is_empty()) {
                (0, _) => String::new(),
                (n, true) => tr!(l, "{n} 人参加", "{n} attending"),
                (n, false) => tr!(l, "{n} 人参加 · 组织者 {}", "{n} attending · organized by {}", e.organizer),
            };
            let body = lines(&[
                format!("{time} · {}", e.calendar),
                if e.location.is_empty() { String::new() } else { tr!(l, "地点：{}", "Where: {}", e.location) },
                people,
                janus_base::text::clip(&e.notes, TEXT),
            ]);
            (format!("{}@{}", e.id, e.start.unwrap_or_default()), e.title, body, e.modified.unwrap_or_else(now_ms))
        })
        .collect()
}

fn reminders(said: &Value, clock: &Clock, l: Lang) -> Vec<Read> {
    listed::<Reminder>(said, "reminders")
        .into_iter()
        .map(|r| {
            let due = r.due.map(|d| {
                let day = format!("{} {}", clock.format(d, "%Y-%m-%d"), clock.weekday(d, l));
                if r.due_has_time { format!("{day} {}", clock.time(d)) } else { day }
            });
            let state = match (r.completed, r.completed_at, &due) {
                (true, Some(at), _) => tr!(l, "已完成 · {}", "Done · {}", clock.date_time(at, l)),
                (true, None, _) => tr!(l, "已完成", "Done"),
                (false, _, Some(d)) => tr!(l, "截止 {d}", "Due {d}"),
                (false, _, None) => tr!(l, "没有截止时间", "No due date"),
            };
            let priority = match r.priority {
                1..=4 => tr!(l, "优先级高", "High priority"),
                5 => tr!(l, "优先级中", "Medium priority"),
                6..=9 => tr!(l, "优先级低", "Low priority"),
                _ => String::new(),
            };
            let head = [r.list.clone(), state, priority].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>();
            let body = lines(&[head.join(" · "), janus_base::text::clip(&r.notes, TEXT)]);
            (r.id, r.title, body, r.modified.unwrap_or_else(now_ms))
        })
        .collect()
}

/// The notes but empty ones; a note's first line is its title in Notes, and the text goes on
/// after it.
fn notes(said: &Value) -> Vec<Read> {
    listed::<Note>(said, "notes")
        .into_iter()
        .filter_map(|n| {
            let text = n.text.trim_start().strip_prefix(n.title.trim()).unwrap_or(&n.text).trim().to_string();
            let at = n.modified.unwrap_or_else(now_ms);
            (!text.is_empty())
                .then(|| (n.id, n.title, format!("{}\n\n{}", n.folder, janus_base::text::clip(&text, TEXT)), at))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn clock() -> Clock {
        // 2026-12-06 12:00 in Shanghai.
        Clock { now: 1_796_529_600_000, zone: jiff::tz::TimeZone::get("Asia/Shanghai").unwrap() }
    }

    #[test]
    fn events_are_each_occurrence_but_declined_and_subscribed() {
        let said = json!({ "events": [
            { "id": "E1", "title": "产品周会", "start": 1_796_608_800_000i64, "end": 1_796_612_400_000i64,
              "allDay": false, "location": "3F 会议室", "notes": "带上周报", "calendar": "工作",
              "subscribed": false, "declined": false, "attendees": 8, "organizer": "王磊", "modified": 1_796_500_000_000i64 },
            { "id": "E1", "title": "产品周会", "start": 1_797_213_600_000i64, "end": 1_797_217_200_000i64,
              "allDay": false, "location": "", "notes": "", "calendar": "工作",
              "subscribed": false, "declined": false, "attendees": 8, "organizer": "王磊", "modified": 1_796_500_000_000i64 },
            { "id": "E2", "title": "外部分享", "start": 1_797_213_600_000i64, "end": 1_797_217_200_000i64,
              "allDay": false, "location": "", "notes": "", "calendar": "工作",
              "subscribed": false, "declined": true, "attendees": 30, "organizer": "", "modified": null },
            { "id": "H1", "title": "元旦", "start": 1_798_732_800_000i64, "end": 1_798_819_200_000i64,
              "allDay": true, "location": "", "notes": "", "calendar": "中国节假日",
              "subscribed": true, "declined": false, "attendees": 0, "organizer": "", "modified": null },
        ]});
        let found = events(&said, &clock(), Lang::Zh);
        assert_eq!(found.len(), 2, "declined and subscribed are left aside");
        assert_eq!(found[0].0, "E1@1796608800000");
        assert_ne!(found[0].0, found[1].0, "each occurrence is its own item");
        assert_eq!(found[0].2, "2026-12-07 周一 10:00–11:00 · 工作\n地点：3F 会议室\n8 人参加 · 组织者王磊\n带上周报");
    }

    #[test]
    fn reminders_say_when_they_are_due_or_were_done() {
        let said = json!({ "reminders": [
            { "id": "R1", "title": "给小王回合同意见", "notes": "", "list": "工作", "due": 1_796_551_200_000i64,
              "dueHasTime": true, "completed": false, "completedAt": null, "priority": 1, "modified": 1_796_500_000_000i64 },
            { "id": "R2", "title": "买猫粮", "notes": "", "list": "购物", "due": null,
              "dueHasTime": false, "completed": true, "completedAt": 1_796_520_000_000i64, "priority": 0, "modified": 1_796_520_000_000i64 },
        ]});
        let found = reminders(&said, &clock(), Lang::Zh);
        assert_eq!(found[0].2, "工作 · 截止 2026-12-06 周日 18:00 · 优先级高");
        assert_eq!(found[1].2, "购物 · 已完成 · 今天 09:20");
    }

    #[test]
    fn a_notes_title_is_not_its_text_twice_and_empty_notes_are_left() {
        let said = json!({ "notes": [
            { "id": "N1", "title": "2027 年计划", "folder": "个人", "text": "2027 年计划\n1. 跑一次半马", "modified": 1_796_520_000_000i64 },
            { "id": "N2", "title": "空的", "folder": "个人", "text": "空的", "modified": 1_796_520_000_000i64 },
        ]});
        let found = notes(&said);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].2, "个人\n\n1. 跑一次半马");
    }
}
