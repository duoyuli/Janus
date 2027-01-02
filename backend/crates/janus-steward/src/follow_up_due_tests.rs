//! Telling the person a follow-up is due: once for each due time, one that came while Janus was
//! off included, and many of those in one message.

use crate::Steward;
use crate::store::wiki::{FollowUp, FollowUpState, NotedBy, Standing, WikiDb};
use crate::store::{MessageKind, StewardDb};
use crate::testkit::link_wechat;
use crate::tests::ready;
use janus_base::util::now_ms;
use std::sync::Arc;

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

/// A follow-up, `text`, noted `noted` ago and due `late` ago.
fn due(app: &Steward, text: &str, noted: i64, late: i64) {
    let now = now_ms();
    let f = FollowUp {
        id: format!("f-{text}"),
        text: text.into(),
        due: Some(now - late),
        standing: Standing::Open,
        created_at: now - noted,
        by: NotedBy::Steward,
        project: None,
        page: None,
        sent: None,
    };
    assert!(app.k.db.add_follow_up(&f).unwrap());
}

/// What the person was told is due, oldest first.
fn told(app: &Steward) -> Vec<String> {
    let all = app.k.db.messages(0).unwrap().into_iter();
    all.filter(|m| m.kind == MessageKind::Due).map(|m| m.text).collect()
}

/// Janus started again over the same data, and its first minute's check.
async fn opened_again(app: &Arc<Steward>) -> Arc<Steward> {
    janus_store::testkit::detach(&app.k.db);
    let app = crate::testkit::steward(app.k.cfg.layout.home());
    crate::testkit::stand_in_sidecar(&app);
    app.remind_due_follow_ups().unwrap();
    app
}

/// Janus off over a long weekend: what came due then is told once it is open, once. What is a week
/// past, was past when noted, or was settled is not.
#[tokio::test]
async fn one_due_while_janus_was_off_is_told_once() {
    let (app, _d) = ready("due-while-off");
    due(&app, "交季度报告", 9 * DAY, 4 * DAY);
    due(&app, "去年的旧事", 30 * DAY, 8 * DAY);
    due(&app, "记下时就过了", 2 * HOUR, 3 * HOUR);
    due(&app, "已经做完", 9 * DAY, 3 * DAY);
    app.mark_follow_up("f-已经做完", FollowUpState::Done).unwrap();
    let app = opened_again(&app).await;
    let first = told(&app);
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].starts_with("跟进到时间了：交季度报告（截止 "), "{first:?}");
    app.remind_due_follow_ups().unwrap();
    assert_eq!(told(opened_again(&app).await.as_ref()), first, "once, however often Janus is opened");
}

/// Up to three are told apart; more are one message, to WeChat too, which lists the first few.
#[tokio::test]
async fn many_due_at_once_are_one_message() {
    let (app, _d) = ready("due-many");
    link_wechat(&app);
    for (i, text) in ["甲", "乙", "丙"].iter().enumerate() {
        due(&app, text, 9 * DAY, 3 * DAY - i as i64 * HOUR);
    }
    app.remind_due_follow_ups().unwrap();
    assert_eq!(told(&app).len(), 3);

    for i in 0..7i64 {
        due(&app, &format!("第{i}件"), 9 * DAY, 2 * DAY - i * HOUR);
    }
    app.remind_due_follow_ups().unwrap();
    let all = told(&app);
    assert_eq!(all.len(), 4, "{all:?}");
    let lines: Vec<&str> = all[3].lines().collect();
    assert_eq!((lines.len(), lines[0]), (7, "7 条跟进到时间了："), "{lines:?}");
    assert!(lines[1].starts_with("- 第0件（截止 ") && lines[5].starts_with("- 第4件（截止 "), "{lines:?}");
    assert_eq!(lines[6], "还有 2 条，在 Janus 的「跟进」里看。");
    let sent: i64 = {
        let count = "SELECT count(*) FROM steward_outbox WHERE kind = 'due'";
        app.k.db.conn().query_row(count, [], |r| r.get(0)).unwrap()
    };
    assert_eq!(sent, 4, "a message each, no more to WeChat");
    app.remind_due_follow_ups().unwrap();
    assert_eq!(told(opened_again(&app).await.as_ref()), all, "each of the seven is told of");
}

/// One settled while the message was written: nothing is said, and the next check tells the rest.
#[tokio::test]
async fn a_message_names_none_settled_meanwhile() {
    let (app, _d) = ready("due-settled");
    due(&app, "甲", 9 * DAY, HOUR);
    due(&app, "乙", 9 * DAY, HOUR);
    let at = |id: &str| app.k.db.follow_up(id).unwrap().unwrap().due.unwrap();
    let both = [("f-甲", at("f-甲")), ("f-乙", at("f-乙"))];
    app.mark_follow_up("f-乙", FollowUpState::Done).unwrap();
    let m = crate::store::Message {
        id: "d-1".into(),
        kind: MessageKind::Due,
        text: "2 条跟进到时间了：".into(),
        at: now_ms(),
        via: crate::store::Via::App,
        images: vec![],
        files: vec![],
        passed_on: None,
        note: String::new(),
        looked: vec![],
        calls: vec![],
        pages: vec![],
    };
    assert!(!app.k.db.add_due_note(&m, &both, None).unwrap());
    assert!(told(&app).is_empty());
    app.remind_due_follow_ups().unwrap();
    assert!(told(&app).len() == 1 && told(&app)[0].contains("甲"), "{:?}", told(&app));
}
