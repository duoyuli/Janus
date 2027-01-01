//! What a conversation offers on a message that waits to go in, and the times beside its replies.

use super::super::sessions::SessionView;
use super::super::turns::Row;
use super::super::waiting::WaitingAct;
use super::*;
use janus_model::session::SessionKey;
use janus_model::session::now::Now;

/// The chat's conversation at `log`'s end, as read in `l`.
fn lead(log: &Log, live: bool, l: Lang) -> SessionView {
    fold(&log.events).view(live, false, &Words::of(l, &json!({}), jiff::tz::TimeZone::UTC), Layout::default()).sessions
        ["member:lead"]
        .clone()
}

fn says(log: &mut Log, id: &str, d: Value, delivery: &str) {
    let mut data = json!({ "id": id, "text": id, "delivery": "pending" });
    data.as_object_mut().unwrap().extend(d.as_object().unwrap().clone());
    log.add(ev("user.message").actor("user").to("lead").text(id).data(data));
    log.add(ev("message.routed").to("lead").data(json!({ "id": id, "delivery": delivery })));
}

/// A chat whose first message went in.
fn chatting() -> Log {
    let mut log = chat_opened();
    log.add(ev("message.routed").to("lead").data(json!({ "id": "m1", "delivery": "prompt" })));
    log
}

/// A message that waits has its buttons by what it waits for and whose it is: one on its way in, and what someone
/// else says, has none; what a page sent is changed on the page; with no session there is no turn to send it into.
#[test]
fn what_waits_offers_what_can_still_be_done() {
    use WaitingAct::{Delete, Edit, SendNow};
    let mut log = chatting();
    says(&mut log, "排着", json!({}), "queued");
    says(&mut log, "打断", json!({}), "interrupt");
    says(&mut log, "管家说的", json!({ "by": "steward" }), "queued");
    says(&mut log, "页面上的", json!({ "by": "page" }), "queued");
    let acts = |s: &SessionView| {
        s.pending.iter().map(|p| (p.id.clone(), p.acts.iter().map(|a| a.act).collect())).collect::<Vec<_>>()
    };
    let row = |id: &str, acts: &[WaitingAct]| (id.to_string(), acts.to_vec());
    assert_eq!(
        acts(&lead(&log, true, Lang::Zh)),
        [
            row("排着", &[SendNow, Edit, Delete]),
            row("打断", &[]),
            row("管家说的", &[]),
            row("页面上的", &[SendNow, Delete])
        ]
    );
    let gone = acts(&lead(&log, false, Lang::Zh));
    assert_eq!(gone.iter().find(|(id, _)| id == "排着").unwrap().1, [Edit, Delete]);
    let words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC);
    let earlier = fold(&log.events).view(true, true, &words, Layout::default()).sessions["member:lead"].clone();
    assert!(acts(&earlier).iter().all(|(_, a)| a.is_empty()), "nothing can be done at an earlier moment");
    let en = lead(&log, true, Lang::En);
    assert_eq!(en.pending[0].acts.iter().map(|a| a.label).collect::<Vec<_>>(), ["Send now", "Edit", "Delete"]);
}

/// A waiting message's words are as the person wrote them, its images apart from them.
#[test]
fn what_waits_keeps_its_images_apart() {
    let mut log = chatting();
    let text = "看这张\n\nAttached images:\n[Image 1] /h/uploads/a.png";
    let images = json!({ "text": text, "images": [{ "path": "/h/uploads/a.png" }] });
    says(&mut log, "带图", images, "queued");
    let p = &lead(&log, true, Lang::Zh).pending[0];
    assert_eq!(p.images, ["/h/uploads/a.png"]);
    assert_eq!(p.text, "看这张");
}

/// Each finished turn's reply says when it was said, by its row; one still being written does not yet.
#[test]
fn replies_say_when_they_were_said() {
    let mut log = chat_opened();
    let s = lead(&log, true, Lang::Zh);
    assert_eq!(s.said_at.len(), 1, "{:?}", s.said_at);
    let (row, at) = s.said_at.iter().next().unwrap();
    assert!(s.rows.iter().any(|r| matches!(r, Row::Text { id, reply: true, .. } if id == row)), "{:?}", s.rows);
    assert!(at.contains(':'), "a time of day: {at}");

    log.add(ev("user.message").actor("user").to("lead").text("再改").data(json!({ "id": "x", "text": "再改" })));
    log.add(ev("message.routed").to("lead").data(json!({ "id": "x", "delivery": "prompt" })));
    log.add(ev("session.prompt").to("lead").data(json!({ "channel": "followup", "prompt": "再改" })));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "正在写" })));
    assert_eq!(lead(&log, true, Lang::Zh).said_at.keys().collect::<Vec<_>>(), [row], "none for the turn at work");
}

/// What the person dropped before the agent read it is as if never sent: the one before it is theirs to take back.
/// What the agent had is not: nothing before it can be taken back after it.
#[test]
fn what_was_dropped_unread_leaves_the_one_before_to_take_back() {
    let mut log = chatting();
    says(&mut log, "甲", json!({}), "queued");
    says(&mut log, "乙", json!({}), "queued");
    let offered = |log: &Log| lead(log, true, Lang::Zh).retract.map(|r| r.id);
    let drop = |log: &mut Log, id: &str, read: bool| {
        log.add(ev("message.retracted").actor("user").to("lead").data(json!({ "id": id, "read": read })));
    };
    assert_eq!(offered(&log).as_deref(), Some("乙"));
    drop(&mut log, "乙", false);
    assert_eq!(offered(&log).as_deref(), Some("甲"));
    drop(&mut log, "甲", false);
    assert_eq!(offered(&log).as_deref(), Some("m1"));
    says(&mut log, "丙", json!({}), "prompt");
    drop(&mut log, "丙", true);
    assert_eq!(offered(&log), None);
}

/// While a chat works, its composer says when what is written goes in, and the button with it: into the turn where the agent takes
/// that, after the turn where it does not.
#[test]
fn a_chat_at_work_says_when_a_message_goes_in() {
    let mut log = chatting();
    log.add(ev("session.prompt").to("lead").data(json!({ "channel": "followup", "prompt": "再改" })));
    let says = |steers: bool, l: Lang| {
        let mut words = Words::of(l, &json!({}), jiff::tz::TimeZone::UTC);
        words.now =
            vec![Now { session: SessionKey::Lead, member: "lead".into(), heard: 0, context: None, call: None, steers }];
        let mode = fold(&log.events).view(true, false, &words, Layout::default()).sessions["member:lead"].mode.clone();
        (mode.placeholder, mode.buttons.last().unwrap().label.clone())
    };
    let said = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(says(true, Lang::Zh), said("补充或更正，会插入正在进行的这一轮", "插话"));
    assert_eq!(says(false, Lang::Zh), said("补充或更正，这一轮结束后发送", "排队"));
    assert_eq!(says(true, Lang::En), said("Add or correct something; it joins the turn in progress", "Steer"));
    assert_eq!(says(false, Lang::En), said("Add or correct something; it is sent after this turn", "Queue"));
}
