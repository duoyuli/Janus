//! What a Loop did, wake by wake (`GET /api/loops/{id}/log`), and its day: the wakes of the last
//! twelve hours and those its schedule brings in the next twelve. Both are read off its session's
//! record: a wake is its `loop.woke` with the `loop.slept` or `loop.failed` that ended it, and what
//! it dispatched is what was made in between.

use super::Clocked;
use crate::Solos;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::text::Clock;
use janus_base::tr;
use janus_base::wire_enum;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_library::loops::LoopDef;
use janus_model::loops::WakeReason;
use janus_model::record::LogOwner;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_session::row_title;
use serde::Serialize;

/// How far back and ahead a Loop's day reaches.
const HALF_DAY: i64 = 12 * 60 * 60 * 1000;

/// The most times of a day either way: one that comes round every few minutes has more ticks than
/// a page tells apart.
const DAY_TICKS: usize = 300;

/// The events that begin and end a wake.
const WAKES: &[EventKind] = &[EventKind::LoopWoke, EventKind::LoopSlept, EventKind::LoopFailed];

wire_enum! {
    /// What a wake came to (`state` of a logged wake).
    pub enum WakeState {
        /// It looked, and handed nothing out.
        Quiet = "quiet",
        /// It dispatched something.
        Dispatched = "dispatched",
        /// It could not start, or broke off.
        Failed = "failed",
        /// It is at work now.
        Awake = "awake",
    }
}

/// One wake in a Loop's log.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoggedWake {
    pub at: i64,
    /// `at` in words, in Janus's time zone, and that it failed then when it did.
    pub time: String,
    /// Why it woke; `null` for one that failed before Janus recorded why.
    pub reason: Option<WakeReason>,
    pub state: WakeState,
    /// The first line of what it said, or why it failed; that it is looking while it is at work, and why it
    /// woke when it said nothing.
    pub summary: String,
    pub dispatched: Vec<LoggedDispatch>,
}

/// A run or a chat a wake dispatched.
#[derive(Debug, Serialize)]
pub struct LoggedDispatch {
    pub id: String,
    pub owner: LogOwner,
    pub title: String,
}

/// A Loop's day around `now`.
#[derive(Debug, Serialize)]
pub struct LoopDay {
    pub now: i64,
    pub past: Vec<PastWake>,
    /// When it wakes next, by its schedule or as it asked; a paused Loop's schedule says when it
    /// would.
    pub ahead: Vec<i64>,
    /// The hours to mark along it.
    pub marks: Vec<DayMark>,
}

#[derive(Debug, Serialize)]
pub struct PastWake {
    pub at: i64,
    pub state: WakeState,
    /// How many runs and chats it dispatched.
    pub dispatched: usize,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct DayMark {
    pub at: i64,
    pub text: String,
}

/// One wake as its events record it.
#[derive(Debug)]
struct WakeSpan {
    at: i64,
    /// `None` for one that failed before it woke.
    woke: Option<i64>,
    reason: Option<WakeReason>,
    end: Option<WakeEnd>,
}

#[derive(Debug)]
struct WakeEnd {
    ts: i64,
    failed: bool,
    said: String,
}

impl WakeSpan {
    /// Whether record `row` was made during it.
    fn made(&self, row: &RecordRow) -> bool {
        self.woke.is_some() && row.created_at >= self.at && self.end.as_ref().is_none_or(|end| row.created_at <= end.ts)
    }

    /// What it came to, having dispatched `dispatched`. One with no end on record is at work when it
    /// is the Loop's last (`awake`); otherwise it broke off with the service.
    fn state(&self, dispatched: usize, awake: bool) -> WakeState {
        match &self.end {
            None if awake => WakeState::Awake,
            None => WakeState::Failed,
            Some(end) if end.failed => WakeState::Failed,
            Some(_) if dispatched > 0 => WakeState::Dispatched,
            Some(_) => WakeState::Quiet,
        }
    }
}

/// The wakes `events` (of `WAKES`, oldest first) record, oldest first. An end whose beginning is not
/// among them is left out, unless it is a failure to start, which has none.
fn spans(events: &[Event]) -> Vec<WakeSpan> {
    let mut out: Vec<WakeSpan> = vec![];
    for e in events {
        let d = e.data.clone().unwrap_or_default();
        let text = |k: &str| d[k].as_str().unwrap_or_default().to_string();
        let reason = d["reason"].as_str().and_then(WakeReason::parse);
        let open = out.last_mut().filter(|w| w.end.is_none());
        match (e.kind(), open) {
            (EventKind::LoopWoke, _) => out.push(WakeSpan { at: e.ts, woke: Some(e.seq), reason, end: None }),
            (EventKind::LoopSlept, Some(w)) => {
                w.end = Some(WakeEnd { ts: e.ts, failed: false, said: text("summary") });
            }
            (EventKind::LoopFailed, Some(w)) => {
                w.end = Some(WakeEnd { ts: e.ts, failed: true, said: text("error") });
            }
            (EventKind::LoopFailed, None) => {
                let end = Some(WakeEnd { ts: e.ts, failed: true, said: text("error") });
                out.push(WakeSpan { at: e.ts, woke: None, reason, end });
            }
            _ => {}
        }
    }
    out
}

impl Solos {
    /// The last `limit` wakes of Loop `id`, newest first.
    pub fn loop_log(&self, id: &str, limit: usize, lang: Lang) -> Result<Vec<LoggedWake>> {
        let def = self.loop_def(id)?;
        // A wake has at most two events; one more leaves the oldest its beginning.
        let mut events = self.k.db.last_events_of(&def.solo, WAKES, limit * 2 + 1)?;
        events.reverse();
        let mut wakes = spans(&events);
        wakes.drain(..wakes.len().saturating_sub(limit));
        let Some(since) = wakes.first().map(|w| w.at) else { return Ok(vec![]) };
        let made = self.k.db.dispatched_by(&def.id, since, limit * 20)?;
        let clock = self.k.clock();
        let awake = self.loop_at_work(&def);
        let last = wakes.len() - 1;
        let entries = wakes.into_iter().enumerate().map(|(i, w)| {
            let mut dispatched: Vec<LoggedDispatch> = made
                .iter()
                .filter(|row| w.made(row))
                .map(|row| LoggedDispatch { id: row.id.clone(), owner: row.kind.owner(), title: row_title(row, lang) })
                .collect();
            dispatched.reverse();
            let state = w.state(dispatched.len(), awake && i == last);
            let broke_off = || lang.pick("中途断了", "It broke off").to_string();
            let summary = match w.end {
                Some(end) if end.failed && end.said.is_empty() => broke_off(),
                Some(end) => end.said,
                None if state == WakeState::Awake => lang.pick("正在看…", "Looking…").to_string(),
                None => broke_off(),
            };
            let summary = match w.reason {
                Some(reason) if summary.is_empty() => reason.words(lang).to_string(),
                _ => summary,
            };
            let mut time = clock.date_time(w.at, lang);
            if state == WakeState::Failed {
                time = tr!(lang, "{time}，没看成", "{time}, failed");
            }
            LoggedWake { at: w.at, time, reason: w.reason, state, summary, dispatched }
        });
        let mut entries: Vec<LoggedWake> = entries.collect();
        entries.reverse();
        Ok(entries)
    }

    /// Loop `def`'s day: twelve hours back and twelve ahead; `next` is when its clock wakes it next.
    pub(super) fn loop_day(&self, def: &LoopDef, next: Option<Clocked>) -> Result<LoopDay> {
        let clock = self.k.clock();
        let now = clock.now;
        let events = self.k.db.events_of_kinds_since(&def.solo, WAKES, now - HALF_DAY)?;
        let mut wakes = spans(&events);
        wakes.retain(|w| w.woke.is_some());
        wakes.drain(..wakes.len().saturating_sub(DAY_TICKS));
        let made = match wakes.first() {
            Some(first) => self.k.db.dispatched_by(&def.id, first.at, 1000)?,
            None => vec![],
        };
        let awake = self.loop_at_work(def);
        let last = wakes.len().saturating_sub(1);
        let past = wakes.iter().enumerate().map(|(i, w)| {
            let dispatched = made.iter().filter(|row| w.made(row)).count();
            PastWake { at: w.at, state: w.state(dispatched, awake && i == last), dispatched }
        });
        let past = past.collect();
        let until = now + HALF_DAY;
        let mut ahead: Vec<i64> = def
            .schedule
            .as_ref()
            .map(|s| s.upcoming(now, DAY_TICKS, &clock.zone))
            .unwrap_or_default()
            .into_iter()
            .take_while(|at| *at <= until)
            .collect();
        ahead.extend(next.map(|(at, _)| at).filter(|at| (now..=until).contains(at)));
        ahead.sort_unstable();
        ahead.dedup();
        Ok(LoopDay { now, past, ahead, marks: marks(&clock) })
    }
}

/// Every sixth hour of the day in `clock`'s zone, within twelve hours of its now. Hours begin on a
/// quarter of an hour of the world's clock in every zone.
fn marks(clock: &Clock) -> Vec<DayMark> {
    const QUARTER: i64 = 15 * 60 * 1000;
    let first = (clock.now - HALF_DAY).div_euclid(QUARTER) + 1;
    let times = (first..).map(|n| n * QUARTER).take_while(|at| *at <= clock.now + HALF_DAY);
    times
        .map(|at| DayMark { at, text: clock.time(at) })
        .filter(|m| matches!(m.text.as_str(), "00:00" | "06:00" | "12:00" | "18:00"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::text::Clock;
    use serde_json::{Value, json};

    fn event(seq: i64, kind: EventKind, data: Value) -> Event {
        Event {
            owner: LogOwner::Solo,
            record_id: "r".into(),
            seq,
            ts: seq * 10,
            kind: kind.as_str().into(),
            actor: "janus".into(),
            to: None,
            subtask: None,
            attempt: None,
            text: String::new(),
            data: Some(data),
        }
    }

    /// A wake runs from `loop.woke` to what ended it; one that could not start is its failure alone,
    /// one the service left with is broken off, and only the last can be at work.
    #[test]
    fn wakes_are_read_off_the_record() {
        let wakes = spans(&[
            event(1, EventKind::LoopSlept, json!({ "summary": "它的开头不在这里" })),
            event(2, EventKind::LoopWoke, json!({ "reason": "timer" })),
            event(3, EventKind::LoopSlept, json!({ "summary": "没有变化" })),
            event(4, EventKind::LoopFailed, json!({ "error": "找不到 Agent", "reason": "timer" })),
            event(5, EventKind::LoopWoke, json!({ "reason": "manual" })),
            event(6, EventKind::LoopWoke, json!({ "reason": "answer" })),
        ]);
        let read: Vec<_> = wakes.iter().map(|w| (w.at, w.woke.is_some(), w.reason, w.state(0, false))).collect();
        assert_eq!(
            read,
            [
                (20, true, Some(WakeReason::Timer), WakeState::Quiet),
                (40, false, Some(WakeReason::Timer), WakeState::Failed),
                (50, true, Some(WakeReason::Manual), WakeState::Failed),
                (60, true, Some(WakeReason::Answer), WakeState::Failed),
            ]
        );
        assert_eq!(wakes[3].state(1, true), WakeState::Awake);
        assert_eq!(wakes[0].state(1, false), WakeState::Dispatched);
        assert_eq!(wakes[1].end.as_ref().unwrap().said, "找不到 Agent");
    }

    /// The marks along a day are the hours of the person's zone, also one half an hour off.
    #[test]
    fn a_day_is_marked_every_sixth_hour_of_the_zone() {
        const HOUR: i64 = 60 * 60 * 1000;
        let at = |zone: &str| {
            let marked = marks(&Clock { now: 0, zone: jiff::tz::TimeZone::get(zone).unwrap() });
            marked.into_iter().map(|m| (m.at, m.text)).collect::<Vec<_>>()
        };
        let named = |times: [(i64, &str); 4]| times.map(|(at, text)| (at, text.to_string())).to_vec();
        assert_eq!(at("UTC"), named([(-6 * HOUR, "18:00"), (0, "00:00"), (6 * HOUR, "06:00"), (12 * HOUR, "12:00")]));
        let half = HOUR / 2;
        assert_eq!(
            at("Asia/Kolkata"),
            named([
                (-12 * HOUR + half, "18:00"),
                (-6 * HOUR + half, "00:00"),
                (half, "06:00"),
                (6 * HOUR + half, "12:00")
            ])
        );
    }
}
