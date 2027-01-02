//! Janus stopped in the middle of a turn (`killed`): the person's message from the app is asked again at the
//! next start by the rules of the chat channels, told what was done by then; and what is not to be
//! asked again is not, and says so.

use crate::ConsentAsk;
use crate::Steward;
use crate::agent::work::{Job, Task, Wake};
use crate::store::activity::{ActivityData, UsedLog, UsedTool};
use crate::store::channels::{ChannelsDb, Delivery};
use crate::store::{Message, MessageKind, StewardDb, Via};
use crate::testkit::{link_wechat, typed};
use crate::tests::{ready, say};
use janus_base::lang::Lang;
use janus_base::testkit::until;
use janus_base::util::now_ms;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn copied(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let (path, to) = (e.path(), to.join(e.file_name()));
        if path.is_dir() {
            copied(&path, &to);
        } else if !e.file_name().to_string_lossy().starts_with("janus.db") {
            std::fs::copy(&path, &to).unwrap();
        }
    }
}

/// Janus as its next start finds it, had it been killed this moment: `app`'s home as it stands, in
/// folder `next`, with nothing of what was only in memory. `app` itself goes on, over a home of its own.
fn killed(app: &Steward, next: &Path) -> Arc<Steward> {
    let home = app.k.cfg.layout.home();
    copied(home, next);
    let db = app.k.cfg.layout.db();
    let to = next.join(db.strip_prefix(home).unwrap());
    app.k.db.conn().execute("VACUUM INTO ?1", [to.to_str().unwrap()]).unwrap();
    let app = with_shell(&crate::testkit::steward(next));
    // What the stand-in was given before is not taken for what it is given after.
    let _ = std::fs::remove_file(app.k.cfg.layout.steward_tmp().join("start.json"));
    app
}

/// `app`, with a home folder of the person's for commands to run in.
fn with_shell(app: &Arc<Steward>) -> Arc<Steward> {
    std::fs::create_dir_all(&app.k.cfg.host_home).unwrap();
    app.clone()
}

/// Write `text` in the app, without waiting for the answer: the message's id.
fn write(app: &Arc<Steward>, text: &str) -> String {
    let v = app.steward_message(typed(json!({ "text": text }))).unwrap();
    v["id"].as_str().unwrap().to_string()
}

fn outcome(app: &Steward, id: &str) -> Option<Delivery> {
    app.k.db.answer_outcomes(0).unwrap().into_iter().find(|o| o.message == id).map(|o| o.outcome)
}

fn shown(app: &Steward, id: &str) -> Value {
    let v = app.steward_view(Lang::Zh, None).unwrap();
    v["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).cloned().unwrap_or_default()
}

/// What the agent was last told that no one said; none before it was given anything.
fn notices(app: &Steward) -> Vec<String> {
    let given = std::fs::read_to_string(app.k.cfg.layout.steward_tmp().join("start.json")).unwrap_or_default();
    let given: Value = serde_json::from_str(&given).unwrap_or_default();
    let notes = given["history"].as_array().into_iter().flatten().filter(|m| m["role"] == "notice");
    notes.map(|m| m["text"].as_str().unwrap().to_string()).collect()
}

fn cut_offs(app: &Steward) -> Vec<Message> {
    app.k.db.messages(0).unwrap().into_iter().filter(|m| m.kind == MessageKind::CutOff).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_from_the_app_is_answered_after_a_restart_and_told_what_was_done() {
    let (app, d) = ready("cut-off");
    with_shell(&app);
    let go = d.join("go");
    let follow = json!({ "text": "回复老王" });
    let text =
        format!("call add_follow_up {follow}\ncall shell {{\"command\":\"echo 发出去了\"}}\nwait {}", go.display());
    let id = write(&app, &text);
    let ran = |a: &crate::store::activity::Activity| matches!(&a.data, ActivityData::Ran(r) if r.end.is_some());
    until("both are done", || app.k.db.activity(10).unwrap().iter().any(ran)).await;
    let later = write(&app, "还有一件事");

    let next = killed(&app, &d.join("next"));
    assert_eq!(outcome(&next, &id), Some(Delivery::Pending));
    next.conversation_resume().unwrap();
    until("it answers", || next.steward_view(Lang::Zh, None).unwrap()["working"] == "正在想…").await;
    assert!(shown(&next, &id)["delivery"].is_null(), "on its way: nothing says it is not answered");
    until("told of what was done", || !notices(&next).is_empty()).await;
    let told = notices(&next).concat();
    assert!(told.contains("记了一条跟进：回复老王") && told.contains("运行了 echo 发出去了：退出码 0"), "{told}");
    assert!(told.contains("不要再做一遍"), "{told}");
    // The person sees it too, above the answer to come, with what it did under it.
    let [cut] = cut_offs(&next).try_into().unwrap();
    let row = shown(&next, &cut.id);
    assert_eq!((&row["kind"], row["kept"].as_array().unwrap().len()), (&json!("reply"), 2), "{row}");
    assert!(row["text"].as_str().unwrap().starts_with("Janus 中途停了"), "{row}");

    std::fs::write(&go, "").unwrap();
    until("both are answered", || [&id, &later].iter().all(|m| outcome(&next, m) == Some(Delivery::Sent))).await;
    assert!(shown(&next, &id)["delivery"].is_null() && shown(&next, &later)["delivery"].is_null());

    // Answered, it is not asked again at the next start, nor is what was done told of again.
    crate::testkit::idle(&next).await;
    let third = killed(&next, &d.join("third"));
    let before = third.k.db.messages(0).unwrap().len();
    third.conversation_resume().unwrap();
    assert!(third.k.db.unanswered().unwrap().is_empty() && !third.state.talking.answering());
    assert_eq!(third.k.db.messages(0).unwrap().len(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_ran_as_janus_stopped_is_on_record_with_no_result() {
    let (app, d) = ready("cut-off-running");
    with_shell(&app);
    let waits = if cfg!(windows) { "ping -n 600 127.0.0.1" } else { "sleep 600" };
    let id = write(&app, &format!("call shell {}", json!({ "command": waits })));
    until("the command runs", || app.k.db.activity(10).unwrap().len() == 1).await;
    let next = killed(&app, &d.join("next"));
    next.conversation_resume().unwrap();
    let [cut] = cut_offs(&next).try_into().unwrap();
    let chip = shown(&next, &cut.id)["kept"][0]["text"].clone();
    assert_eq!(chip, json!(format!("运行 {waits}：没有记下结果")));
    until("told of it", || notices(&next).concat().contains(&format!("运行 {waits}：没有记下结果"))).await;
    assert_eq!(outcome(&next, &id), Some(Delivery::Again));
    // Both stop here with what they run, before their homes go.
    app.end_steward_conversation();
    next.end_steward_conversation();

    // A library tool the same: on record as it begins.
    let open = UsedTool { server: "信箱".into(), tool: "send".into(), count: 1, failed: 0, open: 1 };
    let log = ActivityData::Used(UsedLog { tools: vec![open], code: false });
    let e = crate::store::activity::Activity::new(log, None, 0);
    assert_eq!(crate::view::activity_line(&e, Lang::Zh), "用了信箱 · send（1 次没有记下结果）");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_brings_janus_down_is_asked_again_once() {
    let (app, d) = ready("cut-off-twice");
    with_shell(&app);
    let text = format!("call shell {{\"command\":\"echo 1\"}}\nwait {}", d.join("never").display());
    let id = write(&app, &text);
    until("it is at it", || !app.k.db.activity(10).unwrap().is_empty()).await;
    let second = killed(&app, &d.join("second"));
    second.conversation_resume().unwrap();
    assert_eq!(outcome(&second, &id), Some(Delivery::Again));
    until("it is at it again", || second.k.db.activity(10).unwrap().len() == 2).await;

    let third = killed(&second, &d.join("third"));
    third.conversation_resume().unwrap();
    assert!(!third.state.talking.answering() && third.k.db.unanswered().unwrap().is_empty());
    let why = &shown(&third, &id)["delivery"];
    assert_eq!(*why, json!({ "ok": false, "text": "没回答：Janus 中途停了，这条不再回答" }));
    assert_eq!(cut_offs(&third).len(), 2, "what each of the two did is said");
    // The person says something more: it goes on from what was done.
    say(&third, "接着来").await;
    assert_eq!(notices(&third).len(), 2);
}

/// Not asked again, and why it got no answer said where there is a message left to say it under.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_to_be_answered_is_not_asked_again() {
    let (app, d) = ready("cut-off-not");
    let waits = format!("wait {}", d.join("never").display());
    let id = write(&app, &waits);
    until("it is at it", || app.state.doing.lock().unwrap().front_job() == Some(Job::Reply)).await;
    let not_asked = |next: &Arc<Steward>, why: &str| {
        next.conversation_resume().unwrap();
        assert!(!next.state.talking.answering() && next.k.db.unanswered().unwrap().is_empty(), "{why}");
    };
    let gone = json!("没回答：Janus 中途停了，这条不再回答");

    let old = killed(&app, &d.join("old"));
    old.k.db.conn().execute("UPDATE steward_messages SET at = at - 25 * 3600 * 1000", []).unwrap();
    not_asked(&old, "a day ago");
    assert_eq!(shown(&old, &id)["delivery"]["text"], gone);

    let cleared = killed(&app, &d.join("cleared"));
    cleared.clear_steward_messages().unwrap();
    not_asked(&cleared, "the conversation was cleared");
    assert!(cleared.k.db.messages(0).unwrap().is_empty());

    let withdrawn = killed(&app, &d.join("withdrawn"));
    withdrawn.steward_consent(typed::<ConsentAsk>(json!({ "agree": false }))).unwrap();
    not_asked(&withdrawn, "the consent is withdrawn");
    assert_eq!(shown(&withdrawn, &id)["delivery"]["text"], gone);

    let unset = killed(&app, &d.join("unset"));
    unset.save_steward_settings(typed(json!({ "key": "" }))).unwrap();
    not_asked(&unset, "no model is set up");

    // One from before Janus noted which are answered: nobody knows, so it is left alone.
    let before = killed(&app, &d.join("before"));
    before.k.db.conn().execute("DELETE FROM steward_outbox", []).unwrap();
    not_asked(&before, "nothing says it waits");
    assert!(shown(&before, &id)["delivery"].is_null());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_answer_says_so_and_the_next_one_knows_what_it_did() {
    let (app, d) = ready("cut-off-failed");
    let id = write(&app, &format!("call add_follow_up {}\nfail 断了", json!({ "text": "回复老王" })));
    until("noted", || outcome(&app, &id) == Some(Delivery::Failed)).await;
    assert_eq!(shown(&app, &id)["delivery"]["text"], "没回答：管家出错了");
    assert_eq!(cut_offs(&app)[0].text, "这一轮出了错，没有答完。出错前已经做了：");
    say(&app, "接着来").await;
    assert!(notices(&app).concat().contains("记了一条跟进：回复老王"), "{:?}", notices(&app));
    // Failed is an end: the next start does not ask it again.
    let next = killed(&app, &d.join("next"));
    next.conversation_resume().unwrap();
    assert_eq!(outcome(&next, &id), Some(Delivery::Failed));
    // Nothing set up: refused before it is kept, so the app can put the words back.
    next.save_steward_settings(typed(json!({ "key": "" }))).unwrap();
    let kept = next.k.db.messages(0).unwrap().len();
    assert!(next.steward_message(typed(json!({ "text": "在吗" }))).is_err());
    assert_eq!(next.k.db.messages(0).unwrap().len(), kept);
}

/// A message from a chat channel waiting the same way is told the same, and a message that asked nothing of a
/// turn (a routine's draft) is no turn cut off.
#[tokio::test(flavor = "multi_thread")]
async fn a_channel_s_message_is_told_what_was_done_too() {
    let (app, _d) = ready("cut-off-channel");
    link_wechat(&app);
    let said = Steward::steward_said("记一下", Via::Channel(crate::store::channels::ChannelKind::Wechat), 0).unwrap();
    app.k.db.add_message(&said).unwrap();
    let kind = crate::store::channels::ChannelKind::Wechat;
    let answer = crate::store::channels::OutboxKind::Answer;
    app.k.db.put_outbox(&said.id, kind, answer, Delivery::Pending, now_ms()).unwrap();
    let mut wake = Wake::new(Task::Reply, Some("a-cut".into()), Some(said.clone()));
    let (text, error) = app.steward_tool(&mut wake, "add_follow_up", &json!({ "text": "回复老王" }), Lang::Zh).await;
    assert!(!error, "{text}");
    app.conversation_resume().unwrap();
    let cut = cut_offs(&app);
    assert_eq!(cut.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["a-cut"]);
    assert!(app.cut_off_notice(&cut[0], Lang::Zh).unwrap().contains("记了一条跟进：回复老王"));
}
