//! Who worked on what, when: the lead's segments and each collaborator's, what cuts them, and the
//! axis and the sentence beside the title.

use super::*;
use crate::timeline::{SegmentState, Timeline};
use janus_model::employee::hue::Hue;
use janus_model::record::log::Event;

fn cast() -> Value {
    json!({ "members": [
        { "id": "lead", "name": "阿负", "kind": "codex", "employee": "boss" },
        { "id": "researcher", "name": "小研", "kind": "claude", "employee": "res" },
        { "id": "researcher-2", "name": "小研 2", "kind": "claude", "employee": "res" },
        { "id": "implementer", "name": "Imp Le", "kind": "pi" },
    ] })
}

/// The words of the cast, everyone looking as they do now.
fn words(lang: Lang) -> Words {
    let mut words = Words::of(lang, &cast(), jiff::tz::TimeZone::UTC);
    let looks = ["boss", "res"].map(|id| (id.to_string(), format!("{id}.png"), Hue::Orange));
    words.look(&cast(), looks.into_iter().collect());
    words
}

/// The view's timeline of `events`: `live`, or as a replay that stands at the last of them.
fn drawn(events: &[Event], live: bool, replaying: bool, lang: Lang) -> Timeline {
    fold(events).view(live, replaying, &words(lang), Layout::default()).timeline.expect("a goal run has a timeline")
}

fn replayed(log: &Log) -> Timeline {
    drawn(&log.events, true, true, Lang::Zh)
}

/// `member`'s segments, a line each: subtask and attempt, title, seconds from the start, state, words.
fn rows(t: &Timeline, member: &str) -> Vec<String> {
    let at = |ms: i64| (ms - t.from) / 1000;
    let track = t.tracks.iter().find(|x| x.member == member).unwrap();
    let row = |s: &crate::timeline::Segment| {
        let of = s.subtask.as_ref().map(|id| format!("{id}#{} ", s.attempt.unwrap_or(0))).unwrap_or_default();
        let end = s.ended_at.map(|ms| at(ms).to_string()).unwrap_or_default();
        format!("{of}{} {}-{end} {} {}", s.title, at(s.started_at), s.state.as_str(), s.pill.text)
    };
    track.segments.iter().map(row).collect()
}

fn created(log: &mut Log) {
    log.add(ev("run.created").actor("user").data(json!({ "mode": "goal", "goal": "g", "workdir": "/tmp/x" })));
    log.add(ev("member.status").actor("lead").data(json!({ "status": "coordinating", "session": "s0" })));
}

fn board(log: &mut Log, subtasks: &[(&str, &str, &str)]) {
    let all: Vec<Value> = subtasks
        .iter()
        .map(|(id, member, title)| json!({ "id": id, "title": title, "member": member, "deps": [], "accept": ["好"] }))
        .collect();
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": all })));
}

fn starts(log: &mut Log, subtask: &str, member: &str, n: i64) {
    log.add(
        ev("attempt.started")
            .to(member)
            .subtask(subtask)
            .attempt(n)
            .data(json!({ "session": "s", "workdir": "/tmp/x" })),
    );
}

fn succeeds(log: &mut Log, subtask: &str, n: i64) {
    log.add(ev("subtask.succeeded").subtask(subtask).attempt(n).data(json!({ "summary": "好了" })));
}

fn waits(log: &mut Log) {
    log.add(ev("tool.started").actor("lead").text("等待").data(json!({ "tool": "janus.wait", "callId": "w" })));
}

fn wait_returns(log: &mut Log) {
    log.add(ev("tool.completed").actor("lead").data(json!({ "tool": "janus.wait", "callId": "w" })));
}

fn lead_acts(log: &mut Log) {
    log.add(ev("tool.call").actor("lead").data(json!({ "tool": "read", "status": "completed" })));
}

/// The lead plans, two collaborators work at once, one fails and does it again.
fn two_at_work() -> Log {
    let mut log = Log::default();
    created(&mut log); // 0, 1
    board(&mut log, &[("T1", "researcher", "调研"), ("T2", "implementer", "实现")]); // 2
    starts(&mut log, "T1", "researcher", 1); // 3
    starts(&mut log, "T2", "implementer", 1); // 4
    waits(&mut log); // 5
    log
}

#[test]
fn each_member_has_a_track_and_the_lead_is_first() {
    let t = replayed(&two_at_work());
    let tracks: Vec<_> = t.tracks.iter().map(|x| (x.member.as_str(), x.name.as_str(), x.kind.as_str())).collect();
    assert_eq!(
        tracks,
        [
            ("lead", "阿负", "codex"),
            ("researcher", "小研", "claude"),
            ("researcher-2", "小研 2", "claude"),
            ("implementer", "Imp Le", "pi"),
        ]
    );
    let tile = |i: usize| (t.tracks[i].person.hue, t.tracks[i].person.avatar.as_str());
    assert_eq!(
        [tile(0), tile(1), tile(2)],
        [(Hue::Orange, "boss.png"), (Hue::Violet, "res.png"), (Hue::Violet, "res.png")]
    );
    assert_eq!(tile(3), (Hue::Grey, ""), "an Agent itself");
    assert_eq!(rows(&t, "lead"), ["规划 1-5 done 做完"]);
    assert_eq!(rows(&t, "researcher"), ["T1#1 调研 3- working 干活中"]);
    assert!(rows(&t, "researcher-2").is_empty(), "a clone with nothing to do keeps its line");
    assert_eq!(rows(&t, "implementer"), ["T2#1 实现 4- working 干活中"]);
    assert_eq!(t.line, "2 个人同时在做");
}

/// Inside `wait` the lead does nothing; what it does once it is back counts from then.
#[test]
fn the_lead_works_between_its_waits() {
    let mut log = two_at_work();
    succeeds(&mut log, "T1", 1); // 6
    wait_returns(&mut log); // 7
    // Its agent reports the same call too, and that is no work.
    log.add(ev("tool.call").actor("lead").data(json!({ "tool": "wait", "mcp": { "server": "janus" } }))); // 8
    assert_eq!(rows(&replayed(&log), "lead"), ["规划 1-5 done 做完"], "nothing says yet that it works");
    // Work, whatever its command names.
    log.add(ev("tool.started").actor("lead").text("ls ~/.janus/work").data(json!({ "callId": "c", "live": true }))); // 9
    waits(&mut log); // 10
    succeeds(&mut log, "T2", 1); // 11
    wait_returns(&mut log); // 12
    lead_acts(&mut log); // 13
    assert_eq!(
        rows(&replayed(&log), "lead"),
        ["规划 1-5 done 做完", "看结果 7-10 done 做完", "看结果 12- working 干活中"]
    );
    delivered(&mut log, json!({ "headline": "好了", "summary": "s" })); // 14
    let t = replayed(&log);
    assert_eq!(
        rows(&t, "lead"),
        ["规划 1-5 done 做完", "看结果 7-10 done 做完", "收尾 12-14 done 做完"],
        "the last of a round is what wrapped it up"
    );
    assert_eq!((t.now, t.to), (None, t.from + 14_000), "the axis ends with the work");
    // 1-6, 4-11 and 12-14 overlap: somebody worked for 10 + 2 seconds.
    assert_eq!(t.line, "3 个人一共做了 12 秒");

    // The person writes: a segment of its own, of a new round.
    ask(&mut log, "再加个测试"); // 15, 16
    assert_eq!(rows(&replayed(&log), "lead").last().unwrap(), "处理你的消息 16- working 干活中");
    board(&mut log, &[("T3", "researcher", "测试")]); // 17
    assert_eq!(rows(&replayed(&log), "lead").last().unwrap(), "规划 16- working 干活中", "it hands out work for it");
}

#[test]
fn a_lead_that_hands_out_nothing_did_it_alone() {
    let mut log = Log::default();
    created(&mut log);
    lead_acts(&mut log);
    delivered(&mut log, json!({ "headline": "好了", "summary": "s" }));
    let t = replayed(&log);
    assert_eq!(rows(&t, "lead"), ["自己做 1-3 done 做完"]);
    assert_eq!(t.line, "1 个人做了 2 秒");
}

/// A wait cuts an attempt in pieces of the same attempt; how it ended is on the last.
#[test]
fn a_collaborator_waits_for_the_person_and_for_the_lead() {
    let mut log = two_at_work();
    let t1 = |kind: &str, actor: &str, d: Value| ev(kind).actor(actor).subtask("T1").attempt(1).data(d);
    log.add(t1("approval.requested", "researcher", json!({ "key": "a1", "title": "写 a.rs" }))); // 6
    let t = replayed(&log);
    assert_eq!(rows(&t, "researcher"), ["T1#1 调研 3-6 done 做完", "T1#1 调研 6- waiting 等你审批"]);
    assert_eq!(t.line, "Imp Le 在做，1 个人在等你");
    log.add(t1("approval.granted", "user", json!({ "key": "a1" }))); // 7
    log.add(t1("question.asked", "researcher", json!({ "key": "q1", "question": "上限？", "blocking": true }))); // 8
    assert_eq!(rows(&replayed(&log), "researcher").last().unwrap(), "T1#1 调研 8- waiting 等负责人回答");
    log.add(t1("question.escalated", "lead", json!({ "key": "q1", "question": "上限？" }))); // 9
    assert_eq!(rows(&replayed(&log), "researcher").last().unwrap(), "T1#1 调研 9- waiting 等你回答");
    log.add(t1("question.answered", "user", json!({ "key": "q1", "answer": "1 万" }))); // 10
    log.add(ev("attempt.failed").subtask("T1").attempt(1).text("超时").data(json!({ "code": "timeout" }))); // 11
    starts(&mut log, "T1", "researcher", 2); // 12
    assert_eq!(
        rows(&replayed(&log), "researcher"),
        [
            "T1#1 调研 3-6 done 做完",
            "T1#1 调研 6-7 waiting 等你审批",
            "T1#1 调研 7-8 done 做完",
            "T1#1 调研 8-9 waiting 等负责人回答",
            "T1#1 调研 9-10 waiting 等你回答",
            "T1#1 调研 10-11 failed 失败",
            "T1#2 调研 12- working 干活中",
        ]
    );
}

/// An attempt has not started while its agent waits for a seat: the wait names no attempt.
#[test]
fn waiting_for_a_seat_is_no_work() {
    let mut log = Log::default();
    created(&mut log);
    board(&mut log, &[("T1", "researcher", "调研")]);
    log.add(ev("subtask.ready").subtask("T1")); // 3
    log.add(ev("member.status").actor("researcher").subtask("T1").data(json!({ "status": "waiting_for_seat" }))); // 4
    waits(&mut log); // 5
    let t = replayed(&log);
    assert_eq!(rows(&t, "researcher"), ["T1#0 调研 4- waiting 等空位"]);
    assert_eq!(t.line, "现在没有人在做");
    starts(&mut log, "T1", "researcher", 1); // 6
    assert_eq!(rows(&replayed(&log), "researcher"), ["T1#0 调研 4-6 waiting 等空位", "T1#1 调研 6- working 干活中"]);
}

/// Paused, nothing new starts: what was at hand is finished, and then nobody is drawn at work.
#[test]
fn a_pause_is_not_drawn_as_work() {
    let mut log = two_at_work();
    log.add(ev("run.paused").actor("user")); // 6
    assert_eq!(replayed(&log).line, "已暂停，2 个人在做完手上的");
    succeeds(&mut log, "T1", 1); // 7
    succeeds(&mut log, "T2", 1); // 8
    for _ in 0..20 {
        log.add(ev("goal.status").actor("janus").text("还在暂停"));
    }
    let t = replayed(&log);
    assert_eq!(t.line, "已暂停");
    assert_eq!(rows(&t, "researcher"), ["T1#1 调研 3-7 done 做完"]);
    assert_eq!(rows(&t, "implementer"), ["T2#1 实现 4-8 done 做完"]);
    assert_eq!(rows(&t, "lead"), ["规划 1-5 done 做完"]);
    log.add(ev("run.resumed").actor("user"));
    starts(&mut log, "T1", "researcher", 2); // 30
    assert_eq!(rows(&replayed(&log), "researcher")[1], "T1#2 调研 30- working 干活中");
}

#[test]
fn what_stops_a_run_says_how_its_work_ended() {
    let ended = |kind: &str| {
        let mut log = two_at_work();
        log.add(ev("subtask.ready").subtask("T1"));
        log.events.push(Event { ts: log.last_ts() + 3_600_000, seq: 8, ..ev(kind).0 });
        rows(&replayed(&log), "implementer")
    };
    assert_eq!(ended("run.cancelled"), ["T2#1 实现 4-3606 cancelled 已取消"]);
    assert_eq!(ended("run.failed"), ["T2#1 实现 4-3606 interrupted 中断"]);
    // Found an hour later, when the service is back: nothing went on in between.
    assert_eq!(ended("run.interrupted"), ["T2#1 实现 4-6 interrupted 中断"]);
}

/// Without the service nothing goes on, whatever the log leaves open.
#[test]
fn a_run_out_of_the_services_memory_has_nobody_at_work() {
    let log = two_at_work();
    let t = drawn(&log.events, false, false, Lang::Zh);
    assert_eq!(rows(&t, "implementer"), ["T2#1 实现 4-5 interrupted 中断"]);
    assert_eq!((t.now, t.to), (None, t.from + 5000));
    assert_eq!(t.line, "3 个人一共做了 4 秒", "nothing left open counts past the log's end");
    let live = drawn(&log.events, true, false, Lang::En);
    assert!(live.now.is_some() && live.to > live.now.unwrap(), "a live run's axis runs past now");
    assert_eq!(live.line, "2 people working at once");
}

/// Handed out again, a subtask keeps what was done for it, on the track of who did it.
#[test]
fn work_done_before_a_new_orchestration_stays() {
    let mut log = two_at_work();
    log.add(ev("attempt.failed").subtask("T1").attempt(1).text("不行").data(json!({ "code": "timeout" }))); // 6
    board(&mut log, &[("T1", "researcher-2", "换人调研")]); // 7
    starts(&mut log, "T1", "researcher-2", 1); // 8
    let t = replayed(&log);
    assert_eq!(rows(&t, "researcher"), ["T1#1 调研 3-6 failed 失败"]);
    assert_eq!(rows(&t, "researcher-2"), ["T1#1 换人调研 8- working 干活中"]);
}

/// The view kept up event by event is the one a replay of the same events gives, at every position.
#[test]
fn every_position_replays_the_same() {
    let mut log = two_at_work();
    succeeds(&mut log, "T1", 1);
    wait_returns(&mut log);
    lead_acts(&mut log);
    succeeds(&mut log, "T2", 1);
    delivered(&mut log, json!({ "headline": "好了", "summary": "s" }));
    ask(&mut log, "再来");
    let words = words(Lang::Zh);
    let mut kept = Fold::default();
    for n in 1..=log.events.len() {
        kept.apply(&log.events[n - 1]);
        let kept = kept.view(true, true, &words, Layout::default()).timeline;
        assert_eq!(json!(kept), json!(drawn(&log.events[..n], true, true, Lang::Zh)), "at {n}");
    }
}

/// The marks count from the start, few enough to read, whatever the run's length.
#[test]
fn the_axis_is_marked_in_even_steps() {
    let mut log = two_at_work();
    let labels = |t: &Timeline| t.ticks.iter().map(|k| k.label.clone()).collect::<Vec<_>>();
    assert_eq!(labels(&replayed(&log)), ["00:00", "00:30", "01:00", "01:30", "02:00", "02:30"]);
    for (after, step) in [(3_600_000, "0:10:00"), (40 * 3_600_000, "6:00:00"), (240 * 3_600_000, "48:00:00")] {
        let seq = log.events.len() as i64 + 1;
        log.events.push(Event { ts: 1_000_000 + after, seq, ..ev("goal.status").0 });
        let t = replayed(&log);
        assert_eq!(labels(&t)[1], step);
        assert!(t.ticks.len() <= 9 && t.ticks.iter().all(|k| k.at >= t.from && k.at <= t.to), "{:?}", labels(&t));
    }
}

/// Everything from the event at `i` on happened `ms` later.
fn put_off(log: &mut Log, i: usize, ms: i64) {
    for e in &mut log.events[i..] {
        e.ts += ms;
    }
}

const HOUR: i64 = 3_600_000;

/// Long idle time is drawn short, so the work round it stays readable, and has no marks inside.
#[test]
fn long_idle_time_is_drawn_short() {
    let mut log = Log::default();
    created(&mut log); // 0, 1
    lead_acts(&mut log); // 2
    delivered(&mut log, json!({ "headline": "好了", "summary": "s" })); // 3
    ask(&mut log, "再加个测试");
    lead_acts(&mut log);
    // An hour's work, sixty hours until the person writes, and another hour's.
    put_off(&mut log, 3, HOUR);
    assert!(replayed(&log).gaps.is_empty(), "somebody worked all along");
    put_off(&mut log, 4, 60 * HOUR);
    let last = log.events.len() - 1;
    put_off(&mut log, last, HOUR);
    let t = replayed(&log);
    let [gap] = t.gaps.as_slice() else { panic!("one gap: {:?}", t.gaps) };
    assert_eq!((gap.from, gap.label.as_str()), (log.events[3].ts, "空闲 60 小时"));
    let long = t.to - t.from - (gap.to - gap.from) + gap.shown;
    assert!(gap.shown * 8 < long && long < 3 * HOUR, "{} of {long}", gap.shown);
    assert!(t.ticks.iter().all(|k| k.at <= gap.from || k.at >= gap.to), "{:?}", t.ticks);
    assert!(t.ticks.iter().any(|k| k.at > gap.to && k.label.starts_with("61:")), "{:?}", t.ticks);
    assert_eq!(drawn(&log.events, true, true, Lang::En).gaps[0].label, "60 hr idle");
}

/// Waiting is no work: the axis is short there too, up to now, and so is the room after now.
#[test]
fn waiting_for_long_is_drawn_short() {
    let mut log = Log::default();
    created(&mut log); // 0, 1
    log.add(ev("approval.requested").actor("lead").data(json!({ "key": "a1", "title": "跑命令" }))); // 2
    log.add(ev("goal.status")); // 3
    put_off(&mut log, 3, 20 * HOUR);
    let t = replayed(&log);
    assert_eq!(rows(&t, "lead").last().unwrap(), "规划 2- waiting 等你审批");
    let [gap] = t.gaps.as_slice() else { panic!("one gap: {:?}", t.gaps) };
    assert_eq!((gap.from, Some(gap.to), gap.label.as_str()), (log.events[2].ts, t.now, "空闲 20 小时"));
    assert!(t.to - gap.to <= 150_000, "not a tenth of twenty hours");
}

/// A long log adds nothing to the tracks but the segments it says.
#[test]
fn chatter_makes_no_segments() {
    let mut log = two_at_work();
    for n in 0..5000 {
        let d = json!({ "tool": "read", "callId": format!("c{n}"), "status": "completed" });
        log.add(ev("tool.call").actor("researcher").subtask("T1").attempt(1).data(d));
    }
    let t = replayed(&log);
    assert_eq!(t.tracks.iter().map(|x| x.segments.len()).collect::<Vec<_>>(), [1, 1, 0, 1]);
    assert_eq!(t.tracks[1].segments[0].state, SegmentState::Working);
}

#[test]
fn a_chat_has_no_timeline() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "workdir": "/tmp/x" })));
    assert!(log.view().timeline.is_none());
}

/// One who left keeps what they did, their work cut where they left, and has no track when they did
/// nothing; the subtask is whoever's it was given to next.
#[test]
fn who_left_keeps_what_they_did() {
    let mut log = Log::default();
    created(&mut log);
    board(&mut log, &[("T1", "researcher", "查资料")]);
    starts(&mut log, "T1", "researcher", 1);
    log.add(ev("run.crew_changed").actor("user").to("lead").data(json!({
        "joined": [], "left": [{ "id": "researcher", "name": "小研" }, { "id": "researcher-2", "name": "小研 2" }],
    })));
    let back = json!({ "reason": "member.left", "member": "researcher" });
    log.add(ev("subtask.reopened").actor("janus").subtask("T1").data(back));
    assert_eq!(log.state().subtasks[0].status, crate::state::SubtaskShown::Pending);
    let given = json!({ "reason": "lead.reassign", "session": "new", "member": "implementer" });
    log.add(ev("subtask.reopened").actor("lead").subtask("T1").data(given));
    starts(&mut log, "T1", "implementer", 2);
    let t = replayed(&log);
    let ids: Vec<&str> = t.tracks.iter().map(|x| x.member.as_str()).collect();
    assert_eq!(ids, ["lead", "researcher", "implementer"]);
    let left = rows(&t, "researcher");
    assert!(left.len() == 1 && left[0].starts_with("T1#1 查资料") && left[0].contains(" cancelled "), "{left:?}");
    assert!(rows(&t, "implementer")[0].starts_with("T1#2 查资料"));
    assert_eq!(log.state().subtasks[0].member, "implementer");
    let words = Words::of(Lang::Zh, &cast(), jiff::tz::TimeZone::UTC);
    let members = fold(&log.events).view(true, false, &words, Layout::default()).members;
    let said: Vec<(&str, bool)> = members.iter().map(|m| (m.pill.text.as_str(), m.left)).collect();
    assert_eq!((said[1], said[2]), (("已离开", true), ("已离开", true)));
    assert!(!said[0].1 && !said[3].1);
}
