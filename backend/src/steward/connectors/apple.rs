//! Calendar, Reminders and Notes on this Mac, read through `janus-apple`: the program beside the
//! server in Janus.app (`JANUS_APPLE_HELPER` in tests), so macOS asks the person on Janus's behalf
//! and with Janus's words. It reads only what macOS allowed, through EventKit and Apple Events,
//! never the apps' files, and changes nothing; the steward keeps no sign-in for them.
//!
//! - Calendar: events from a day ago to two weeks on, each occurrence once; invitations declined
//!   and calendars subscribed to (holidays, birthdays) left aside by default.
//! - Reminders: those open, and those done in the last week.
//! - Notes: those changed since the last collection (a week back the first time), the newest
//!   `TEXTS_MAX`; locked ones and those in Recently Deleted never.
// @project-doc docs/domains/20261206-steward_sources.md#apple_apps

use super::recipes::{Found, Span, TEXT, TEXTS_MAX, Why};
use super::{Connector, Preset, Read};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::text::Clock;
use crate::util::now_ms;
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

const DAY_MS: i64 = 24 * 3600 * 1000;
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
fn helper(app: &App) -> Result<PathBuf> {
    if !app.cfg.apple_helper.is_empty() {
        return Ok(PathBuf::from(&app.cfg.apple_helper));
    }
    let beside = std::env::current_exe()?.with_file_name("janus-apple");
    if beside.is_file() {
        return Ok(beside);
    }
    if option_env!("JANUS_VERSION").is_some() {
        bail!("Janus.app 里缺了 janus-apple，重新安装 Janus 后再试");
    }
    bail!(
        "源码运行的服务旁边没有 janus-apple：在 frontend/macos 里 swift build，再把 JANUS_APPLE_HELPER 设成构建出的 janus-apple"
    )
}

/// Run `janus-apple <preset> <args>` and take its answer; macOS's refusal comes back as `Denied`.
async fn run(app: &App, preset: Preset, args: &[String], wait: Duration) -> Result<Value> {
    let mut cmd = tokio::process::Command::new(helper(app)?);
    cmd.arg(preset.as_str())
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let out = tokio::time::timeout(wait, cmd.output())
        .await
        .map_err(|_| anyhow::anyhow!("读{}超时了", preset.name(Lang::Zh)))?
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
                .unwrap_or_else(|| crate::text::one_line(&String::from_utf8_lossy(&out.stderr), 300));
            bail!("读{}没成：{why}", preset.name(Lang::Zh))
        }
    }
}

/// Ask macOS whether Janus may read `preset`'s app: it asks the person the first time, and
/// answers at once after that. `Denied` when it may not.
pub(super) async fn allow(app: &App, preset: Preset) -> Result<()> {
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

/// Run `c`'s recipe: Calendar's, Reminders' or Notes'; `since` is where a collection of Notes
/// goes back to.
pub(super) async fn gather(app: &App, c: &Connector, since: i64, span: Span) -> Result<Vec<Found>> {
    let clock = app.clock();
    let l = app.language();
    match c.preset {
        Preset::Calendar => {
            let (from, to) = (clock.now - DAY_MS, clock.now + 14 * DAY_MS);
            let said = run(app, c.preset, &reading(&[from, to]), READ_WAIT).await?;
            Ok(events(&said, c, &clock, l))
        }
        Preset::Reminders => {
            let said = run(app, c.preset, &reading(&[clock.now - 7 * DAY_MS]), READ_WAIT).await?;
            Ok(reminders(&said, c, &clock, l))
        }
        Preset::Notes => {
            let most = match span {
                Span::Collect => TEXTS_MAX,
                Span::Preview => 20,
            };
            let said = run(app, c.preset, &reading(&[since, most as i64]), READ_WAIT).await?;
            Ok(notes(&said, c, &clock, l))
        }
        _ => bail!("{} 不是这台 Mac 上的应用", c.preset.name(l)),
    }
}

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

fn events(said: &Value, c: &Connector, clock: &Clock, l: Lang) -> Vec<Found> {
    listed::<Event>(said, "events")
        .into_iter()
        .map(|e| {
            let why = if !c.reads.contains(&Read::Events) {
                Some(Why::Off { read: Read::Events })
            } else if e.subscribed && c.reads.contains(&Read::SkipSubscribed) {
                Some(Why::Rule { read: Read::SkipSubscribed })
            } else if e.declined && c.reads.contains(&Read::SkipDeclined) {
                Some(Why::Rule { read: Read::SkipDeclined })
            } else {
                None
            };
            let time = when(&e, clock, l);
            let people = match (e.attendees, e.organizer.is_empty()) {
                (0, _) => String::new(),
                (n, true) => tr!(l, "{n} 人参加", "{n} attending"),
                (n, false) => tr!(l, "{n} 人参加 · 组织者 {}", "{n} attending · organized by {}", e.organizer),
            };
            let declined = if e.declined { tr!(l, "我拒绝了", "I declined") } else { String::new() };
            Found {
                key: format!("{}@{}", e.id, e.start.unwrap_or_default()),
                body: lines(&[
                    format!("{time} · {}", e.calendar),
                    if e.location.is_empty() { String::new() } else { tr!(l, "地点：{}", "Where: {}", e.location) },
                    people,
                    declined,
                    crate::text::clip(&e.notes, TEXT),
                ]),
                at: e.modified.unwrap_or_else(now_ms),
                link: String::new(),
                from: if e.organizer.is_empty() { e.calendar.clone() } else { e.organizer.clone() },
                meta: format!("{} · {time}", e.calendar),
                title: e.title,
                why,
            }
        })
        .collect()
}

fn reminders(said: &Value, c: &Connector, clock: &Clock, l: Lang) -> Vec<Found> {
    listed::<Reminder>(said, "reminders")
        .into_iter()
        .map(|r| {
            let read = if r.completed { Read::Done } else { Read::Todo };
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
            Found {
                key: r.id,
                body: lines(&[
                    [r.list.clone(), state.clone(), priority]
                        .iter()
                        .filter(|s| !s.is_empty())
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" · "),
                    crate::text::clip(&r.notes, TEXT),
                ]),
                at: r.modified.unwrap_or_else(now_ms),
                link: String::new(),
                from: r.list.clone(),
                meta: format!("{} · {state}", r.list),
                title: r.title,
                why: (!c.reads.contains(&read)).then_some(Why::Off { read }),
            }
        })
        .collect()
}

fn notes(said: &Value, c: &Connector, clock: &Clock, l: Lang) -> Vec<Found> {
    listed::<Note>(said, "notes")
        .into_iter()
        .map(|n| {
            // A note's first line is its title in Notes: the text goes on after it.
            let text = n.text.trim_start().strip_prefix(n.title.trim()).unwrap_or(&n.text).trim().to_string();
            let at = n.modified.unwrap_or_else(now_ms);
            let why = if !c.reads.contains(&Read::Edited) {
                Some(Why::Off { read: Read::Edited })
            } else if text.is_empty() && c.reads.contains(&Read::SkipBlank) {
                Some(Why::Rule { read: Read::SkipBlank })
            } else {
                None
            };
            Found {
                key: n.id,
                body: crate::text::clip(&text, TEXT),
                at,
                link: String::new(),
                from: String::new(),
                meta: format!("{} · {}", n.folder, clock.date_time(at, l)),
                title: n.title,
                why,
            }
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

    fn connector(preset: Preset) -> Connector {
        let mut c = Connector::sample(preset);
        c.reads = preset.default_reads();
        c
    }

    #[test]
    fn events_are_each_occurrence_and_skip_what_the_person_said() {
        let said = json!({ "events": [
            { "id": "E1", "title": "产品周会", "start": 1_796_608_800_000i64, "end": 1_796_612_400_000i64,
              "allDay": false, "location": "3F 会议室", "notes": "带上周报", "calendar": "工作",
              "subscribed": false, "declined": false, "attendees": 8, "organizer": "王磊", "modified": 1_796_500_000_000i64 },
            { "id": "E1", "title": "产品周会", "start": 1_797_213_600_000i64, "end": 1_797_217_200_000i64,
              "allDay": false, "location": "", "notes": "", "calendar": "工作",
              "subscribed": false, "declined": true, "attendees": 8, "organizer": "王磊", "modified": 1_796_500_000_000i64 },
            { "id": "H1", "title": "元旦", "start": 1_798_732_800_000i64, "end": 1_798_819_200_000i64,
              "allDay": true, "location": "", "notes": "", "calendar": "中国节假日",
              "subscribed": true, "declined": false, "attendees": 0, "organizer": "", "modified": null },
        ]});
        let found = events(&said, &connector(Preset::Calendar), &clock(), Lang::Zh);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].key, "E1@1796608800000");
        assert_ne!(found[0].key, found[1].key, "each occurrence is its own item");
        assert_eq!(
            found[0].body,
            "2026-12-07 周一 10:00–11:00 · 工作\n地点：3F 会议室\n8 人参加 · 组织者 王磊\n带上周报"
        );
        assert_eq!(found[0].why, None);
        assert_eq!(found[1].why, Some(Why::Rule { read: Read::SkipDeclined }));
        assert_eq!(found[2].why, Some(Why::Rule { read: Read::SkipSubscribed }));
        assert!(found[2].body.starts_with("2027-01-01 周五 全天"));
    }

    #[test]
    fn reminders_say_when_they_are_due_or_were_done() {
        let said = json!({ "reminders": [
            { "id": "R1", "title": "给小王回合同意见", "notes": "", "list": "工作", "due": 1_796_551_200_000i64,
              "dueHasTime": true, "completed": false, "completedAt": null, "priority": 1, "modified": 1_796_500_000_000i64 },
            { "id": "R2", "title": "买猫粮", "notes": "", "list": "购物", "due": null,
              "dueHasTime": false, "completed": true, "completedAt": 1_796_520_000_000i64, "priority": 0, "modified": 1_796_520_000_000i64 },
        ]});
        let mut c = connector(Preset::Reminders);
        let found = reminders(&said, &c, &clock(), Lang::Zh);
        assert_eq!(found[0].body, "工作 · 截止 2026-12-06 周日 18:00 · 优先级高");
        assert_eq!(found[1].meta, "购物 · 已完成 · 今天 09:20");
        assert!(found.iter().all(|f| f.why.is_none()));
        c.reads = vec![Read::Todo];
        let found = reminders(&said, &c, &clock(), Lang::Zh);
        assert_eq!(found[1].why, Some(Why::Off { read: Read::Done }));
    }

    #[test]
    fn a_notes_title_is_not_its_text_twice() {
        let said = json!({ "notes": [
            { "id": "N1", "title": "2027 年计划", "folder": "个人", "text": "2027 年计划\n1. 跑一次半马", "modified": 1_796_520_000_000i64 },
            { "id": "N2", "title": "空的", "folder": "个人", "text": "空的", "modified": 1_796_520_000_000i64 },
        ]});
        let found = notes(&said, &connector(Preset::Notes), &clock(), Lang::Zh);
        assert_eq!(found[0].body, "1. 跑一次半马");
        assert_eq!(found[0].meta, "个人 · 今天 09:20");
        assert_eq!(found[1].why, Some(Why::Rule { read: Read::SkipBlank }));
    }
}
