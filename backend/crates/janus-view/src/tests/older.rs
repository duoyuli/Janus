//! How much of a long turn a chat's view sends (`older`).

use super::super::older::{KEPT, MORE};
use super::super::turns::Row;
use super::*;

/// A chat whose turn runs commands one after another, with a word after the first.
fn long(commands: usize) -> Log {
    let mut log = chat_opened();
    log.add(ev("message.routed").to("lead").data(json!({ "id": "m1", "delivery": "prompt" })));
    ran(&mut log, 1);
    log.add(ev("member.message").actor("lead").data(json!({ "text": "接着跑。" })));
    ran(&mut log, commands - 1);
    log
}

fn ran(log: &mut Log, commands: usize) {
    for _ in 0..commands {
        let n = log.events.len();
        let call = json!({ "tool": "execute", "callId": format!("c{n}"), "title": "ls", "status": "completed" });
        log.add(ev("tool.call").actor("lead").data(call));
    }
}

fn view(log: &Log, detail: bool, from: &[i64]) -> RecordView {
    let words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC);
    let session = Some("member:lead".into());
    fold(&log.events).view(
        true,
        false,
        &words,
        Layout { detail, session, events: true, open: vec![], from: from.to_vec() },
    )
}

fn rows(v: &RecordView) -> &[Row] {
    &v.sessions["member:lead"].rows
}

/// The ids of the turn's work, how many older ones are left out and what asks for more of them.
fn work(rows: &[Row]) -> (Vec<i64>, Option<(usize, i64)>) {
    let older =
        rows.iter().find_map(|r| if let Row::Older { count, from, .. } = r { Some((*count, *from)) } else { None });
    let work = rows.iter().filter(|r| r.folds_with().is_some() && !matches!(r, Row::Older { .. }));
    (work.map(Row::id).collect(), older)
}

fn kept(rows: &[Row]) -> i64 {
    rows.iter()
        .rev()
        .find_map(|r| if let Row::Head { kept, .. } = r { *kept } else { None })
        .expect("where its work starts")
}

/// Its newest rows come, with their events alone, and a row that says how many do not; its line still counts all.
#[test]
fn a_long_turn_sends_its_newest_rows() {
    let all = work(rows(&view(&long(KEPT - 1), false, &[])));
    assert_eq!((all.0.len(), all.1), (KEPT, None), "none is left out until there are more than that");
    let v = view(&long(500), false, &[]);
    let (sent, older) = work(rows(&v));
    assert_eq!((sent.len(), older.map(|o| o.0)), (KEPT, Some(501 - KEPT)));
    assert_eq!(kept(rows(&v)), sent[0]);
    assert!(v.events.as_ref().unwrap().len() < KEPT + 10 && v.lines.len() < KEPT + 10, "nothing is sent of the others");
    // Its own line, the last one.
    let stats =
        rows(&v).iter().rev().find_map(|r| if let Row::Head { stats, .. } = r { Some(stats.as_str()) } else { None });
    assert_eq!(stats, Some("运行 500 条命令"));
    let at = |f: fn(&Row) -> bool| rows(&v).iter().rposition(f).unwrap();
    assert_eq!(
        at(|r| matches!(r, Row::Older { .. })),
        at(|r| matches!(r, Row::Head { .. })) + 1,
        "right under its line"
    );
    assert_eq!(work(rows(&view(&long(500), true, &[]))).1, None, "the detail level groups them");
}

/// More come as they are asked for, and the first of them keeps its place while the turn goes on and once it is over.
#[test]
fn what_is_read_further_up_stays() {
    let mut log = long(500);
    let (first, older) = work(rows(&view(&log, false, &[])));
    let (count, from) = older.unwrap();
    let (more, left) = work(rows(&view(&log, false, &[first[0], from])));
    assert_eq!((more.len(), left.map(|l| l.0)), (KEPT + MORE, Some(count - MORE)));
    assert_eq!(more[MORE..], first[..]);
    ran(&mut log, 300);
    let now = rows(&view(&log, false, &[more[0]])).to_vec();
    assert_eq!((work(&now).0[0], kept(&now)), (more[0], more[0]), "300 more push none of them out");
    assert_ne!(work(rows(&view(&log, false, &[]))).0[0], more[0], "as they do for who follows the newest");
    let oldest = view(&log, false, &[]);
    let mut from = vec![];
    while let Some((_, next)) = work(rows(&view(&log, false, &from))).1 {
        from.push(next);
    }
    assert_eq!(work(rows(&view(&log, false, &from))).0.len(), 801, "down to the first");
    assert!(work(rows(&oldest)).1.is_some());
    log.add(ev("member.message").actor("lead").data(json!({ "text": "跑完了。" })));
    log.add(ev("member.status").actor("lead").data(json!({ "status": "idle" })));
    let over = rows(&view(&log, false, &[more[0]])).to_vec();
    assert_eq!((work(&over).0[0], kept(&over)), (more[0], more[0]));
}
