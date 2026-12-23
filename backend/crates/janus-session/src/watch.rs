//! What the watchdog knows of each open session: when it last showed signs of work, what it is
//! doing, whether it waits on a person or the person holds it, and its recent tool calls, which
//! give away a session going in circles. The session layer keeps it; a goal run's watchdog reads it.

use crate::Holder;
use crate::Sessions;
use janus_base::text::clip;
use janus_base::text::span;
use janus_base::util::now_ms;
use janus_base::wire_enum;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::session::SessionKey;
use janus_model::session::status::MemberStatus;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// How long a goal run may wait on the queue, or one of its sessions for an agent seat, before the
/// person is told (`Config::wait_notice_after`): long enough that a busy afternoon says nothing.
pub const WAIT_NOTICE_AFTER: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// The watchdog tells the lead about an attempt that made the same tool call this many times in a row.
pub const LOOP_REPEAT: u32 = 5;

/// What the tool calls a session has out come to (`Turn::calls_out`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CallsOut {
    /// None is out.
    #[default]
    Nothing,
    /// It is at work in one, and its silence counts.
    Work,
    /// The lead sleeps in one until its board wakes it (`Holder::sleeps_in`), whatever else is
    /// out beside it: its model does nothing before that call returns.
    Sleep,
}

/// What the watchdog knows about a running attempt: when its session last showed any sign of
/// work, what phase/tool it is currently in, and recent tool calls for loop detection.
#[derive(Default)]
pub struct Watch {
    pub attempt: i64,
    pub started_ms: i64,
    pub last_ms: i64,
    /// This quiet spell was already reported; any sign of work starts a new one.
    pub(crate) idle_noticed: bool,
    /// Why its model request failed, while the agent tries it again by itself (`session.retrying`).
    pub(crate) retrying: Option<String>,
    /// The person holds the session (takeover or interrupt), so its silence is theirs.
    pub human: bool,
    /// Questions, approvals and forms of this attempt waiting on a person (`Held` guards).
    pub waits: u32,
    /// Current phase and latest tool title, shown in `janus.wait` live pulse on timeout.
    pub phase: MemberStatus,
    pub last_tool: String,
    /// Recent finished tool calls, for loop detection.
    pub calls: CallLoop,
    /// A goal's lead was told by `janus.wait` to wait in its own way (`NativeWait`) and has done
    /// nothing since: its silence is the wait's, and the board wakes it. A Codex runtime that
    /// does not report `sleep` shows nothing else of it.
    pub told_to_wait: bool,
    /// A goal's lead watches its events file with Claude Code's Monitor until then (0: it does
    /// not): it has no turn of its own until a line there wakes it.
    pub monitor_until_ms: i64,
    /// What its running tool calls come to: a lead whose Monitor watches is at work while it has
    /// one, not waiting, and its silence counts.
    pub calls_out: CallsOut,
}

impl Watch {
    /// Whether nothing goes on in it: it waits on a person, a person holds it, or it was found
    /// silent for too long.
    pub fn stands_still(&self) -> bool {
        self.human || self.waits > 0 || self.idle_noticed
    }

    /// Whether its silence at `now` is not the agent's: it waits on a person, or is a lead waiting
    /// for its board. One asleep waits only while something comes that wakes it (`wakes`,
    /// `Holder::wakes_sleeper`); otherwise nobody would hear of it for hours.
    fn quiet_on_purpose(&self, now: i64, wakes: bool) -> bool {
        self.human
            || self.waits > 0
            || match self.calls_out {
                CallsOut::Sleep => wakes,
                CallsOut::Work => self.told_to_wait,
                CallsOut::Nothing => self.told_to_wait || self.monitor_until_ms > now,
            }
    }
}

/// While alive, the session waits on a person and the watchdog leaves it alone; dropping it
/// starts the quiet clock again.
pub struct Held<'a> {
    pub watch: &'a Mutex<HashMap<SessionKey, Watch>>,
    pub session: SessionKey,
    pub attempt: i64,
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        with_watch(self.watch, &self.session, self.attempt, |w| {
            w.waits = w.waits.saturating_sub(1);
            w.last_ms = now_ms();
        });
    }
}

/// Change what the watchdog knows about attempt `n` of a session, if that attempt is open.
pub fn with_watch<T>(
    watch: &Mutex<HashMap<SessionKey, Watch>>,
    session: &SessionKey,
    n: i64,
    f: impl FnOnce(&mut Watch) -> T,
) -> Option<T> {
    watch.lock().unwrap().get_mut(session).filter(|w| w.attempt == n).map(f)
}

/// What makes two finished tool calls the same call for loop detection: the tool, its whole
/// input and what came back (output, content such as an edit's diff, status). Editing one file
/// again with different text, or a test run whose output changed, is progress, not a repeat.
/// Durations and times of day in what came back do not count (`steady`): the same failing test
/// run again reports a new duration every time and is still the same call. Only the hash is kept.
pub(crate) fn call_fingerprint(entry: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    for key in ["kind", "title", "rawInput", "status"] {
        entry[key].to_string().hash(&mut h);
    }
    for out in [&entry["rawOutput"], &entry["content"], &entry["_meta"]["terminal_output"]] {
        steady(out).to_string().hash(&mut h);
    }
    h.finish()
}

/// A tool result with every string's durations and times of day taken out (`steady_text`).
fn steady(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(steady_text(s)),
        Value::Array(items) => Value::Array(items.iter().map(steady).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), steady(v))).collect()),
        other => other.clone(),
    }
}

/// Text with what changes on every run of the same command replaced: a number followed by a
/// time unit (`0.23s`, `120 ms`) becomes `#s` / `# ms`, a time of day (`12:34:56.789`) becomes
/// `#:#`. Other numbers, such as how many tests failed, stay.
fn steady_text(text: &str) -> String {
    const UNITS: [&str; 15] =
        ["ns", "us", "µs", "ms", "s", "sec", "secs", "second", "seconds", "m", "min", "mins", "minute", "minutes", "h"];
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let starts_number =
            chars[i].is_ascii_digit() && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_'));
        if !starts_number {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len()
            && (chars[i].is_ascii_digit()
                || (matches!(chars[i], '.' | ':') && chars.get(i + 1).is_some_and(char::is_ascii_digit)))
        {
            i += 1;
        }
        if chars[start..i].contains(&':') {
            // After a colon it is a position, `parser.rs:42:15`, not a time of day (AT-13).
            if start > 0 && chars[start - 1] == ':' {
                out.extend(&chars[start..i]);
            } else {
                out.push_str("#:#");
            }
            continue;
        }
        let gap = usize::from(chars.get(i) == Some(&' '));
        let unit_end = (i + gap..chars.len()).find(|&k| !chars[k].is_alphabetic()).unwrap_or(chars.len());
        let unit: String = chars[i + gap..unit_end].iter().collect();
        if UNITS.contains(&unit.as_str()) {
            out.push('#');
            out.extend(&chars[i..unit_end]);
            i = unit_end;
        } else {
            out.extend(&chars[start..i]);
        }
    }
    out
}

/// Recent finished tool calls of one session, for loop detection: a ring buffer of the last
/// `WINDOW` calls `(fingerprint, short_title)` for multi-step cycles, and the length of the
/// current run of identical calls, which keeps counting past the window.
#[derive(Default)]
pub struct CallLoop {
    recent: VecDeque<(u64, String)>,
    /// Calls remaining before another multi-step loop report may fire.
    cooldown: u32,
    /// How many times in a row the latest call was made.
    streak: u32,
}

impl CallLoop {
    const WINDOW: usize = 12;

    /// Record a call and detect period-1 (`AAAAA`, reported at every 5th repeat), period-2
    /// (`ABABABAB`, 4 cycles = 8 calls) or period-3 (`ABCABCABC`, 3 cycles = 9 calls) loops.
    pub fn record(&mut self, call: u64, title: &str) -> Option<(u32, u32, String)> {
        let recent = &mut self.recent;
        self.streak = if recent.back().is_some_and(|(h, _)| *h == call) { self.streak + 1 } else { 1 };
        recent.push_back((call, clip(title, 36)));
        if recent.len() > Self::WINDOW {
            recent.pop_front();
        }
        let same = self.streak;
        if same >= LOOP_REPEAT && same.is_multiple_of(LOOP_REPEAT) {
            self.cooldown = 0;
            return Some((1, same, clip(title, 60)));
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return None;
        }
        if recent.len() >= 8 {
            let s = recent.len() - 8;
            let (h0, t0) = &recent[s];
            let (h1, t1) = &recent[s + 1];
            if h0 != h1 && (0..8).all(|i| recent[s + i].0 == if i % 2 == 0 { *h0 } else { *h1 }) {
                self.cooldown = 7;
                return Some((2, 4, format!("{t0} → {t1}")));
            }
        }
        if recent.len() >= 9 {
            let s = recent.len() - 9;
            let (h0, t0) = &recent[s];
            let (h1, t1) = &recent[s + 1];
            let (h2, t2) = &recent[s + 2];
            if !(h0 == h1 && h1 == h2) && (0..9).all(|i| recent[s + i].0 == recent[s + (i % 3)].0) {
                self.cooldown = 8;
                return Some((3, 3, format!("{t0} → {t1} → {t2}")));
            }
        }
        None
    }
}

wire_enum! {
    /// Why the watchdog found a session stalled (`subtask.stalled` and `lead.stalled` `data.reason`).
    pub enum StallReason {
        /// Nothing happened in it for a while.
        Idle = "idle",
        /// It made the same call, or the same sequence of calls, again and again.
        Loop = "loop",
    }
}

impl Sessions {
    /// Tell the lead about running attempts that show no sign of work: nothing from the session
    /// for `stall_after`, while the agent is not waiting on a person (a question, an approval, a
    /// form, a takeover). Each quiet spell is reported once. The watchdog only reports; the lead
    /// decides whether to wait, redirect, retry or cancel. The lead's own session is watched the
    /// same way and reported to the person (`lead.stalled`): nobody above the lead would notice.
    // @project-doc docs/domains/20261031-run_lifecycle.md#watchdog
    pub fn watchdog<H: Holder + ?Sized>(&self, h: &H) {
        let now = now_ms();
        let limit = self.cfg.stall_after.as_millis() as i64;
        let wakes = h.wakes_sleeper();
        let due: Vec<(SessionKey, i64, i64, Option<String>)> = h
            .hub()
            .watch
            .lock()
            .unwrap()
            .iter_mut()
            .filter_map(|(session, w)| {
                if w.quiet_on_purpose(now, wakes) {
                    // The clock starts once the wait is over.
                    w.last_ms = now;
                    return None;
                }
                if w.idle_noticed || now - w.last_ms < limit {
                    return None;
                }
                w.idle_noticed = true;
                Some((session.clone(), w.attempt, now - w.last_ms, w.retrying.clone()))
            })
            .collect();
        for (session, n, idle, retrying) in due {
            let SessionKey::Subtask(subtask) = session else {
                self.emit(
                    h,
                    ev(
                        EventKind::LeadStalled,
                        Actor::Janus,
                        format!("负责人已有 {} 没有任何动静", span(idle, janus_base::lang::Lang::Zh)),
                    )
                    .to(Actor::User)
                    .data(json!({ "reason": StallReason::Idle, "idleMs": idle })),
                );
                continue;
            };
            self.emit(
                h,
                ev(
                    EventKind::SubtaskStalled,
                    Actor::Janus,
                    format!("{subtask} 已有 {} 没有任何动静", span(idle, janus_base::lang::Lang::Zh)),
                )
                .subtask(&subtask)
                .attempt(n)
                .to(Actor::Lead)
                .data(json!({ "reason": StallReason::Idle, "idleMs": idle, "retrying": retrying })),
            );
        }
    }

    /// Record a finished tool call (its ACP record, see `call_fingerprint`) and detect period-1
    /// (`AAAAA`), period-2 (`ABABABAB`) and period-3 (`ABCABCABC`) loops, alerting the lead (or
    /// the person, for the lead itself).
    pub fn watch_call<H: Holder + ?Sized>(&self, h: &H, session: &SessionKey, entry: &Value) {
        let call = call_fingerprint(entry);
        let title = entry["title"].as_str().unwrap_or("工具调用");
        let hit = {
            let mut watch = h.hub().watch.lock().unwrap();
            let Some(w) = watch.get_mut(session) else { return };
            w.calls.record(call, title).map(|(p, r, pat)| (w.attempt, p, r, pat))
        };
        let Some((n, period, repeats, pattern)) = hit else { return };
        let text_body = if period == 1 {
            format!("连续 {repeats} 次做同样的调用：{pattern}")
        } else {
            format!("连续 {repeats} 轮重复调用序列：{pattern}")
        };
        let SessionKey::Subtask(subtask) = session else {
            self.emit(
                h,
                ev(EventKind::LeadStalled, Actor::Janus, format!("负责人{text_body}")).to(Actor::User).data(
                    json!({ "reason": StallReason::Loop, "tool": pattern, "repeats": repeats, "period": period }),
                ),
            );
            return;
        };
        self.emit(
            h,
            ev(EventKind::SubtaskStalled, Actor::Janus, format!("{subtask} {text_body}"))
                .subtask(subtask)
                .attempt(n)
                .to(Actor::Lead)
                .data(json!({ "reason": StallReason::Loop, "tool": pattern, "repeats": repeats, "period": period })),
        );
    }
}

#[cfg(test)]
mod loop_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn loop_detector_catches_single_and_alternating_cycles() {
        let mut calls = CallLoop::default();
        for i in 1..=4 {
            assert!(calls.record(10, "cat x").is_none(), "step {i}");
        }
        assert_eq!(calls.record(10, "cat x"), Some((1, 5, "cat x".into())));

        let mut calls = CallLoop::default();
        for i in 0..7 {
            let (h, t) = if i % 2 == 0 { (1, "Edit foo.rs") } else { (2, "cargo test") };
            assert!(calls.record(h, t).is_none());
        }
        assert_eq!(calls.record(2, "cargo test"), Some((2, 4, "Edit foo.rs → cargo test".into())));
        // Cooldown prevents firing again on the very next step.
        assert!(calls.record(1, "Edit foo.rs").is_none());

        let mut calls = CallLoop::default();
        let steps = [(1, "read"), (2, "edit"), (3, "test")];
        for i in 0..8 {
            let (h, t) = steps[i % 3];
            assert!(calls.record(h, t).is_none());
        }
        assert_eq!(calls.record(3, "test"), Some((3, 3, "read → edit → test".into())));
    }

    fn edit(text: &str) -> Value {
        json!({
            "kind": "edit", "title": "Edit api.rs", "status": "completed",
            "rawInput": { "file_path": "api.rs", "old_string": "x", "new_string": text },
            "content": [{ "type": "diff", "path": "api.rs", "oldText": "x", "newText": text }]
        })
    }

    fn test_run(output: &str) -> Value {
        json!({
            "kind": "execute", "title": "cargo test", "status": "completed",
            "rawInput": { "command": ["cargo", "test"] }, "rawOutput": output
        })
    }

    fn reports(calls: &[Value]) -> Vec<(u32, u32, String)> {
        let mut seen = CallLoop::default();
        calls.iter().filter_map(|c| seen.record(call_fingerprint(c), c["title"].as_str().unwrap())).collect()
    }

    /// Editing one file over and over with different text is progress, not a loop.
    #[test]
    fn edits_of_one_file_with_different_text_are_not_a_loop() {
        let edits: Vec<Value> = (0..10).map(|i| edit(&format!("fn v{i}() {{}}"))).collect();
        assert!(reports(&edits).is_empty());
    }

    /// Edit and test in turn while the test output changes is progress, not an `ABAB` loop.
    #[test]
    fn edit_and_test_in_turn_with_changing_output_is_not_a_loop() {
        let calls: Vec<Value> = (0..12)
            .map(|i| if i % 2 == 0 { edit(&format!("v{i}")) } else { test_run(&format!("{i} failed")) })
            .collect();
        assert!(reports(&calls).is_empty());
    }

    /// The very same call with the very same result is still a loop, alone or in alternation.
    #[test]
    fn identical_calls_and_results_are_still_a_loop() {
        let same: Vec<Value> = (0..5).map(|_| edit("fn a() {}")).collect();
        assert_eq!(reports(&same), vec![(1, 5, "Edit api.rs".into())]);
        let calls: Vec<Value> = (0..8).map(|i| if i % 2 == 0 { edit("v") } else { test_run("1 failed") }).collect();
        assert_eq!(reports(&calls), vec![(2, 4, "Edit api.rs → cargo test".into())]);
    }

    /// The same failing test run again, with a new duration and timestamp each time, is a loop;
    /// a different number of failures is not.
    #[test]
    fn durations_and_times_in_the_output_do_not_make_a_new_call() {
        let runs: Vec<Value> = (0..5)
            .map(|i| {
                test_run(&format!("[10:0{i}:1{i}.5{i}] test a ... FAILED\n1 failed; finished in 0.{i}3s ({i}00 ms)"))
            })
            .collect();
        assert_eq!(reports(&runs), vec![(1, 5, "cargo test".into())]);
        assert_eq!(
            steady_text("2 failed in 1.25s, 300 ms, at 09:15:02, 3 runs, v12 at 5m"),
            "2 failed in #s, # ms, at #:#, 3 runs, v12 at #m"
        );
        let progress: Vec<Value> = (0..5).map(|i| test_run(&format!("{} failed; finished in 0.2s", 5 - i))).collect();
        assert!(reports(&progress).is_empty());
        // A compiler error moving through the file is progress, not a loop (AT-13).
        assert_eq!(steady_text("error at src/parser.rs:42:15"), "error at src/parser.rs:42:15");
        let fixing: Vec<Value> = (0..5)
            .map(|i| test_run(&format!("error[E0308]: mismatched types\n --> src/parser.rs:{}:15", 40 + i)))
            .collect();
        assert!(reports(&fixing).is_empty());
    }

    #[test]
    fn a_repeated_call_is_reported_every_fifth_time_past_the_window() {
        let mut calls = CallLoop::default();
        let reports: Vec<u32> = (0..50).filter_map(|_| calls.record(10, "cat x")).map(|(_, n, _)| n).collect();
        assert_eq!(reports, vec![5, 10, 15, 20, 25, 30, 35, 40, 45, 50]);
        // A different call ends the streak; the count starts over.
        assert!(calls.record(11, "ls").is_none());
        let again: Vec<u32> = (0..5).filter_map(|_| calls.record(10, "cat x")).map(|(_, n, _)| n).collect();
        assert_eq!(again, vec![5]);
    }
}
