//! Who watches a Loop and who gets what it finds (`LoopDef.by`, `LoopDef.to`):
//! anyone can watch, also someone who cannot lead; what it finds
//! goes to nobody but the person, or to one person as a chat, one a key, whose reply wakes it; and
//! what the Loop's page reads of its wakes.

use super::*;
use crate::loops::LoopInput;
use crate::testkit::{cron, loop_input, new_loop, wake_prompts};
use janus_base::lang::Lang;
use janus_base::sys::RealPath;
use janus_kernel::Change;
use janus_kernel::records::{RecordOrigin, RecordRow};
use janus_library::loops::LoopDef;
use janus_model::loops::WakeReason;
use janus_model::who::One;

/// The project's folder where the scripted agent answers as in a chat (one under `chats`).
pub(super) fn chats_in_project(h: &Harness) {
    let at = h.dir.join("chats").join("repo");
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::rename(&h.repo, &at).unwrap();
    let mut project = h.solos.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    project["path"] = json!(at.real_path().unwrap());
    h.solos.k.db.put_config(ConfigKind::Project, "ws", &project, now_ms()).unwrap();
}

/// A Loop of project `ws` with `fields`, awake once and asleep again: its id and its session's.
pub(super) async fn slept_loop(h: &Harness, fields: Value) -> (String, String) {
    let mut fields = fields;
    fields["wakeNow"] = json!(true);
    let view = h.solos.create_loop("ws", loop_input(&h.solos, fields)).await.unwrap();
    let (id, solo) = (view["id"].as_str().unwrap().to_string(), view["solo"].as_str().unwrap().to_string());
    wait_until(&h.solos, &solo, "the first wake", |e| has(e, "loop.slept")).await;
    turn_over(h, &solo).await;
    (id, solo)
}

/// Wait until the turn of Loop session `solo` is over: it ends just after its `loop.slept`, and until
/// then the Loop is not handed over (the person's messages may be in line in it).
async fn turn_over(h: &Harness, solo: &str) {
    let over = || h.solos.solo(solo).is_none_or(|s| !s.hub.st.lock().unwrap().main.in_turn());
    assert!(settle(&h.solos, Duration::from_secs(10), over).await, "the turn ends");
}

/// What the Loop whose session is `solo` is told when it dispatches `goal` under `key`.
pub(super) async fn dispatch(h: &Harness, solo: &str, key: &str, goal: &str) -> String {
    let (text, err) = tool(&h.solos, solo, "lead", "dispatch", json!({ "goal": goal, "key": key })).await;
    assert!(!err, "{text}");
    text
}

fn dispatched(h: &Harness, id: &str) -> Vec<RecordRow> {
    h.solos.k.db.dispatched_by(id, 0, 10).unwrap()
}

fn ends(h: &Harness, solo: &str) -> Vec<Value> {
    let ended = events(&h.solos, solo).into_iter().filter(|e| e.kind.as_str() == "loop.dispatch_ended");
    ended.map(|e| e.data.unwrap()).collect()
}

fn shown(h: &Harness, id: &str) -> Value {
    h.solos.loop_shown(h.solos.loop_view(&h.solos.loop_def(id).unwrap()).unwrap(), Lang::Zh)
}

/// A digital employee who cannot lead watches, and so does an Agent itself. One that only tells the
/// person has no `dispatch` and is told to write down what should change.
#[tokio::test(flavor = "multi_thread")]
async fn anyone_watches_and_one_that_only_tells_the_person_hands_nothing_out() {
    let h = harness("loops-by", &[("lead", false), ("m1", false)], json!({}));
    for (by, name) in [(json!({ "employee": "m1" }), "m1"), (json!({ "agent": "fake" }), "Fake")] {
        let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI", "by": by, "to": null })).await;
        let view = shown(&h, &id);
        assert_eq!((view["by"].clone(), view["to"].clone()), (by, Value::Null));
        assert_eq!((view["byName"].as_str(), view["toName"].as_str()), (Some(name), Some("只告诉我")));
        assert_eq!(view["byPerson"]["name"], name);
        let row = h.solos.k.db.record(&solo).unwrap().unwrap();
        assert_eq!(row.snapshot["members"].as_array().unwrap().len(), 1, "one session, its own");
        assert_eq!(row.snapshot["members"][0]["name"], name);

        let live = h.solos.solo(&solo).unwrap();
        let layer = h.solos.loop_collaboration(&live);
        assert!(layer.contains("你只告诉用户，不派人去做") && !layer.contains("派出之后"), "{layer}");
        let (text, err) = tool(&h.solos, &solo, "lead", "dispatch", json!({ "goal": "修", "key": "k" })).await;
        assert!(err && text.contains("没有这个工具"), "{text}");
        assert!(dispatched(&h, &id).is_empty());
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What a Loop hands to one person is a chat with them in its project, its first message Janus's in
/// the Loop's name; the reply wakes the Loop, told it is a reply and no delivery. The same key goes
/// to that chat as news, from its own Loop only; what the person says there later is theirs.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_opens_one_chat_a_key_and_hears_its_reply() {
    let h = harness("loops-chat", &[("lead", false), ("m1", true)], json!({}));
    chats_in_project(&h);
    let mine = json!({ "prompt": "看看 CI", "by": { "employee": "m1" }, "to": { "employee": "m1" } });
    let (id, solo) = slept_loop(&h, mine.clone()).await;
    assert_eq!(shown(&h, &id)["toName"], "值班的人自己开一个");
    assert_eq!(shown(&h, &id)["toText"], "值班的人自己开一个", "whoever watches is not named again");
    let layer = h.solos.loop_collaboration(&h.solos.solo(&solo).unwrap());
    assert!(layer.contains("开一个对话") && !layer.contains("团队"), "{layer}");
    let args = json!({ "goal": "修好 lint\n细节", "key": "ci:1", "source_url": "https://example.com/1" });
    let (text, err) = tool(&h.solos, &solo, "lead", "dispatch", args).await;
    assert!(!err && text.contains("已开对话"), "{text}");

    let made = dispatched(&h, &id);
    assert_eq!(made.len(), 1);
    let chat = made[0].id.clone();
    assert!(text.contains(&chat), "{text}");
    assert_eq!((made[0].kind, made[0].goal.as_str()), (RecordKind::Solo(SoloKind::Chat), "修好 lint"));
    assert_eq!(made[0].snapshot["project"]["id"], "ws");
    assert_eq!(made[0].snapshot["members"][0]["employee"], "m1");
    let origin = RecordOrigin::Loop {
        loop_id: id.clone(),
        dispatch_key: "ci:1".into(),
        source_url: Some("https://example.com/1".into()),
    };
    assert_eq!(made[0].origin, origin);

    wait_until(&h.solos, &solo, "the reply's wake", |e| count(e, "loop.slept") == 2).await;
    let first = events(&h.solos, &chat).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    assert_eq!(first.actor, "janus", "not the person's words");
    let said = first.data.unwrap();
    assert_eq!(said["text"], "修好 lint\n细节\n来源：https://example.com/1", "as the person reads it");
    assert_eq!((&said["by"], &said["byName"]), (&json!("loop"), &json!("看看 CI")));
    let read = data_of(&events(&h.solos, &chat), "session.prompt");
    let read = read.iter().find(|d| d["channel"] == "followup").unwrap()["prompt"].as_str().unwrap().to_string();
    let head = "（来自项目的值班「看看 CI」，不是用户本人）\n修好 lint\n细节\n来源：https://example.com/1";
    assert!(read.starts_with(head) && read.contains("回复会转给这个值班"), "{read}");
    let woke = events(&h.solos, &solo).into_iter().rfind(|e| e.kind.as_str() == "loop.woke").unwrap();
    assert_eq!(woke.data.unwrap()["reason"], "dispatch");
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains("这是对话的回复，没有人核对过") && !prompt.contains("已交付"), "{prompt}");
    assert!(prompt.contains(&format!("- {chat}（key ci:1）：回复了\n  回复：")), "{prompt}");
    let end = ends(&h, &solo).pop().unwrap();
    assert_eq!((end["chat"].as_str(), end["end"].as_str()), (Some(chat.as_str()), Some("replied")));

    // The person goes on in the chat: between them and it, the Loop sleeps on.
    act(&h, &chat, json!({ "type": "message", "member": "lead", "text": "顺便看看文档" }));
    wait_until(&h.solos, &chat, "its reply to the person", |e| replied(e, "顺便看看文档")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(count(&events(&h.solos, &solo), "loop.woke"), 2);

    // Something new about the same thing goes to the same chat, and its reply is heard again.
    let text = dispatch(&h, &solo, "ci:1", "还差一处").await;
    assert!(text.contains("没有另开") && text.contains(&chat), "{text}");
    wait_until(&h.solos, &solo, "the second reply's wake", |e| count(e, "loop.slept") == 3).await;
    assert_eq!(dispatched(&h, &id).len(), 1, "one chat a key");
    let said = |e: &Event| e.kind.as_str() == "member.message" && e.text.contains("还差一处");
    assert!(events(&h.solos, &chat).iter().any(said));

    // Another Loop of the project with the same key neither opens one nor speaks there.
    let (other, others) = slept_loop(&h, mine).await;
    let text = dispatch(&h, &others, "ci:1", "冒充").await;
    assert!(text.contains("不是你派出的") && dispatched(&h, &other).is_empty(), "{text}");
    assert!(!events(&h.solos, &chat).iter().any(|e| e.text.contains("冒充")));

    // Deleting the Loop leaves the chat, which is the person's work now.
    h.solos.delete_loop(&id).await.unwrap();
    assert!(h.solos.k.db.record(&chat).unwrap().is_some());
    act(&h, &chat, json!({ "type": "message", "member": "lead", "text": "继续" }));
    wait_until(&h.solos, &chat, "it goes on", |e| replied(e, "继续")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Two dispatches of a key at once open one chat; the other's words go there as news.
#[tokio::test(flavor = "multi_thread")]
async fn a_key_dispatched_twice_at_once_opens_one_chat() {
    let h = harness("loops-chat-race", &[("lead", false), ("m1", true)], json!({}));
    chats_in_project(&h);
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI", "to": { "agent": "fake" } })).await;
    let (a, b) = tokio::join!(dispatch(&h, &solo, "k", "修好 lint"), dispatch(&h, &solo, "k", "修好文档"));
    let made = dispatched(&h, &id);
    assert_eq!(made.len(), 1);
    assert_eq!([&a, &b].iter().filter(|t| t.contains("已开对话")).count(), 1, "{a} / {b}");
    let sent = || {
        let all = events(&h.solos, &made[0].id).into_iter().filter(|e| e.kind.as_str() == "session.prompt");
        all.filter_map(|e| e.data?["prompt"].as_str().map(str::to_owned)).collect::<String>()
    };
    eventually("both reach the chat", || sent().contains("修好 lint") && sent().contains("修好文档")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat that does not get to a reply says why: its Agent failed, or the person stopped it. A
/// failed one goes on under the same key; one the person stopped as a whole is let be.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_hears_that_its_chat_failed_or_was_stopped() {
    let h = harness("loops-chat-ends", &[("lead", false), ("m1", true)], json!({}));
    chats_in_project(&h);
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI", "to": { "employee": "m1" } })).await;
    let chat_of = |key: &str| {
        let made = dispatched(&h, &id).into_iter().find(|r| r.origin.dispatch_key() == Some(key));
        made.unwrap().id
    };
    dispatch(&h, &solo, "bad", "[fail] 修好 lint").await;
    wait_until(&h.solos, &solo, "the failure's wake", |e| count(e, "loop.slept") == 2).await;
    let failed = ends(&h, &solo).pop().unwrap();
    assert_eq!(failed["end"], "failed", "{failed}");
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    let bad = chat_of("bad");
    assert!(prompt.contains(&format!("- {bad}（key bad）：会话中断了，这件事没有做完")), "{prompt}");
    dispatch(&h, &solo, "bad", "再试一次").await;
    wait_until(&h.solos, &solo, "it goes on and replies", |e| count(e, "loop.slept") == 3).await;
    assert_eq!(ends(&h, &solo).pop().unwrap()["end"], "replied");

    dispatch(&h, &solo, "long", "[slow] 想一想").await;
    let long = chat_of("long");
    wait_until(&h.solos, &long, "its turn", |e| has(e, "session.prompt")).await;
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &solo, "a wake by hand", |e| count(e, "loop.slept") == 4).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains(&format!("- {long}（key long）：进行中")) && !prompt.contains(&bad), "{prompt}");
    request(&h, &long, &req(json!({ "type": "cancel" }))).await.unwrap();
    wait_until(&h.solos, &solo, "the stop's wake", |e| count(e, "loop.slept") == 5).await;
    assert_eq!(ends(&h, &solo).pop().unwrap()["end"], "stopped");
    assert_eq!(ends(&h, &solo).len(), 3, "each end once");
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains(&format!("- {long}（key long）：用户停止了它")), "{prompt}");
    let text = dispatch(&h, &solo, "long", "接着想").await;
    assert!(text.contains("用户停止了它") && text.contains("没有转告"), "{text}");
    assert!(!events(&h.solos, &long).iter().any(|e| e.text.contains("接着想")));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person stops a chat of a Loop's before it read what for: the Loop hears that, and no turn begins.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_hears_of_a_chat_stopped_before_it_began() {
    let h = harness("loops-chat-early", &[("lead", false), ("m1", true)], json!({}));
    chats_in_project(&h);
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI", "to": { "employee": "m1" } })).await;
    release(&h, "open-hold", "");
    dispatch(&h, &solo, "k", "修好 lint").await;
    wait_logged(&h, "open held").await;
    let chat = dispatched(&h, &id)[0].id.clone();
    act(&h, &chat, json!({ "type": "interrupt", "member": "lead" }));
    std::fs::remove_file(h.dir.join("fake/open-hold")).unwrap();
    wait_until(&h.solos, &solo, "the stop's wake", |e| count(e, "loop.slept") == 2).await;
    let ended = ends(&h, &solo);
    assert_eq!((ended.len(), ended[0]["end"].as_str()), (1, Some("stopped")), "{ended:?}");
    let begun = data_of(&events(&h.solos, &chat), "session.prompt");
    assert!(begun.iter().all(|d| d["via"] == "system"), "{begun:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The Loop's news waits behind a turn of the person's, who stops that turn: what they stopped is
/// theirs, and the reply to the Loop is a reply.
#[tokio::test(flavor = "multi_thread")]
async fn stopping_a_turn_before_the_loops_message_does_not_stop_it() {
    let h = harness("loops-chat-queued", &[("lead", false), ("m1", true)], json!({}));
    chats_in_project(&h);
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI", "to": { "employee": "m1" } })).await;
    dispatch(&h, &solo, "k", "修好 lint").await;
    wait_until(&h.solos, &solo, "the first reply's wake", |e| count(e, "loop.slept") == 2).await;
    let chat = dispatched(&h, &id)[0].id.clone();
    act(&h, &chat, json!({ "type": "message", "member": "lead", "text": "[slow] 先看这个" }));
    let slow =
        |e: &Event| e.kind.as_str() == "session.prompt" && e.data.as_ref().unwrap()["prompt"] == "[slow] 先看这个";
    wait_until(&h.solos, &chat, "the person's turn", |e| e.iter().any(slow)).await;
    dispatch(&h, &solo, "k", "还差一处").await;
    let queued = |e: &Event| e.kind.as_str() == "message.routed" && e.data.as_ref().unwrap()["delivery"] == "queued";
    wait_until(&h.solos, &chat, "the news waits", |e| e.iter().any(queued)).await;
    act(&h, &chat, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.solos, &solo, "the second reply's wake", |e| count(e, "loop.slept") == 3).await;
    let ended = ends(&h, &solo);
    assert_eq!((ended.len(), ended[1]["end"].as_str()), (2, Some("replied")), "{ended:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Someone else takes a Loop over: the next wake opens a session of theirs, told what was said
/// before and with the tools that go with whom it now hands to. Not in the middle of a wake.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_handed_over_wakes_in_a_new_session() {
    let h = harness("loops-hand-over", &[("lead", false), ("m1", false)], json!({}));
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI", "to": null })).await;
    let change = |fields: Value| {
        let mut all = json!({ "prompt": "看看 CI", "to": null });
        all.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        loop_input(&h.solos, all)
    };
    let sessions = |how: &str| h.calls().lines().filter(|l| l.starts_with(&format!("layer {how} "))).count();
    assert_eq!((sessions("new"), sessions("load")), (1, 0));
    // Its prompt alone, or its name, changes nothing about its session.
    h.solos.update_loop(&id, change(json!({ "name": "CI" }))).await.unwrap();
    assert!(h.solos.solo(&solo).is_some() && !has(&events(&h.solos, &solo), "loop.handed_over"));

    let changed =
        h.solos.update_loop(&id, change(json!({ "by": { "agent": "fake" }, "to": { "employee": "m1" } }))).await;
    assert_eq!(changed.unwrap()["byName"], "Fake");
    assert!(h.solos.solo(&solo).is_none(), "the old session is finished");
    let row = h.solos.k.db.record(&solo).unwrap().unwrap();
    assert_eq!(row.snapshot["members"][0]["name"], "Fake");
    let handed = events(&h.solos, &solo).into_iter().find(|e| e.kind.as_str() == "loop.handed_over").unwrap();
    assert_eq!(handed.data.unwrap()["to"], json!({ "employee": "m1" }));
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &solo, "the new one's wake", |e| count(e, "loop.slept") == 2).await;
    assert_eq!((sessions("new"), sessions("load")), (2, 0), "a new session, not the old one's");
    let told = events(&h.solos, &solo).into_iter().filter(|e| e.kind.as_str() == "session.prompt");
    let told: Vec<String> = told.map(|e| e.data.unwrap()["prompt"].as_str().unwrap_or_default().to_string()).collect();
    assert!(told.iter().any(|t| t.contains("看过了：看看 CI")), "what was said before: {told:?}");
    let text = dispatch(&h, &solo, "k", "修好 lint").await;
    assert!(text.contains("已开对话"), "its tools go with whom it hands to: {text}");

    // A merge of digital employees changes the Loop alone: the next wake is in a session of theirs.
    let merged = LoopDef { by: One::Employee("lead".into()), ..h.solos.loop_def(&id).unwrap() };
    h.solos.k.db.put(&merged, now_ms()).unwrap();
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &solo, "the wake after a merge", |e| count(e, "loop.slept") == 3).await;
    let row = h.solos.k.db.record(&solo).unwrap().unwrap();
    assert_eq!(row.snapshot["members"][0]["employee"], "lead");
    // The third new session is the chat it opened.
    assert_eq!((sessions("new"), count(&events(&h.solos, &solo), "loop.handed_over")), (4, 2));

    // In the middle of a wake it stays with who is at it.
    let (busy, busy_solo) = new_loop(&h.solos, "[hold] 慢慢看", Value::Null, true).await;
    wait_until(&h.solos, &busy_solo, "the wake holds", |e| has(e, "loop.woke")).await;
    let fields = json!({ "prompt": "[hold] 慢慢看", "by": { "employee": "m1" } });
    let err = h.solos.update_loop(&busy, loop_input(&h.solos, fields)).await.unwrap_err();
    assert!(format!("{err:#}").contains("值班正在干活"), "{err:#}");
    assert_eq!(h.solos.loop_def(&busy).unwrap().by.id(), "lead", "nothing changed");
    std::fs::write(h.dir.join("fake/loop-go"), "").unwrap();
    wait_until(&h.solos, &busy_solo, "the wake ends", |e| has(e, "loop.slept")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A wake that comes while a Loop is handed over waits, and is the new watcher's: it does not find
/// the Loop as it was and hand the session back.
#[tokio::test(flavor = "multi_thread")]
async fn a_wake_that_waited_for_a_hand_over_is_the_new_watchers() {
    let h = harness("loops-hand-over-wake", &[("lead", false), ("m1", false)], json!({}));
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI", "to": null })).await;
    for (n, to) in ["m1", "lead", "m1", "lead"].into_iter().enumerate() {
        let input = loop_input(&h.solos, json!({ "prompt": "看看 CI", "to": null, "by": { "employee": to } }));
        let (solos, of) = (h.solos.clone(), id.clone());
        let handing = tokio::spawn(async move { solos.update_loop(&of, input).await });
        // Its wakes are held, or it is done already.
        while !handing.is_finished() && !h.solos.loops.timers.lock().unwrap()[&id].wake.is_some() {
            tokio::task::yield_now().await;
        }
        h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
        handing.await.unwrap().unwrap();
        wait_until(&h.solos, &solo, "the wake", |e| count(e, "loop.slept") == n + 2).await;
        turn_over(&h, &solo).await;
        let row = h.solos.k.db.record(&solo).unwrap().unwrap();
        assert_eq!(row.snapshot["members"][0]["employee"], to);
        assert_eq!(count(&events(&h.solos, &solo), "loop.handed_over"), n + 1, "handed over once");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The request that hands a Loop over is gone half way, as when the app quits: the Loop stays as it
/// was and wakes again, also for what came meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_hand_over_given_up_half_way_lets_the_loop_wake() {
    let h = harness("loops-hand-over-gone", &[("lead", false), ("m1", false)], json!({}));
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI", "to": null })).await;
    // It stops where it waits for its turn to change the closed session.
    let turn = h.solos.registry.revival(&solo).await;
    let input = loop_input(&h.solos, json!({ "prompt": "看看 CI", "to": null, "by": { "employee": "m1" } }));
    let gone = tokio::time::timeout(Duration::from_secs(2), h.solos.update_loop(&id, input)).await;
    assert!(gone.is_err(), "it was still at it");
    drop(turn);
    assert_eq!(h.solos.loop_def(&id).unwrap().by.id(), "lead", "nothing changed");
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &solo, "it wakes", |e| count(e, "loop.slept") == 2).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the app sends is refused when it leaves out or misnames something, or names someone who is
/// not there; nothing is kept of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_is_refused_what_does_not_hold() {
    let h = harness("loops-refused", &[("lead", false), ("m1", false)], json!({}));
    let full = json!({ "by": { "employee": "m1" }, "prompt": "看看 CI", "schedule": null, "to": null });
    let with = |field: &str, value: Value| {
        let mut all = full.clone();
        all[field] = value;
        all
    };
    let without = |field: &str| {
        let mut all = full.clone();
        all.as_object_mut().unwrap().remove(field);
        all
    };
    let parse = |body: Value| serde_json::from_value::<LoopInput>(body).map_err(|e| e.to_string());
    assert!(parse(full.clone()).is_ok());
    for (body, why) in [
        (without("to"), "missing field `to`"),
        (without("by"), "missing field `by`"),
        (with("employee", json!("m1")), "unknown field `employee`"),
        (with("schedule", json!({ "cron": "0 * * * *", "tz": "UTC" })), "unknown field `tz`"),
        (with("by", json!({ "preset": "p" })), "unknown"),
    ] {
        let err = parse(body).err().unwrap();
        assert!(err.contains(why), "{err}");
    }
    let refused = [
        (with("by", json!({ "employee": "nobody" })), "nobody"),
        (with("by", json!({ "employee": "" })), "选一名"),
        (with("to", json!({ "agent": "nobody" })), ""),
        (with("to", json!({ "team": { "lead": { "employee": "m1" }, "seats": [{ "employee": "m1" }] } })), ""),
        (with("prompt", json!(" \n")), "不能为空"),
        (with("schedule", json!({ "cron": "every day" })), ""),
    ];
    for (body, why) in refused.clone() {
        let err = h.solos.create_loop("ws", parse(body).unwrap()).await.unwrap_err();
        assert!(format!("{err:#}").contains(why), "{err:#}");
    }
    assert!(h.solos.loops(None).unwrap().is_empty());
    let made = h.solos.create_loop("ws", parse(full.clone()).unwrap()).await.unwrap();
    let id = made["id"].as_str().unwrap();
    for (body, why) in refused.into_iter().chain([(with("wakeNow", json!(true)), "wakeNow")]) {
        let err = h.solos.update_loop(id, parse(body).unwrap()).await.unwrap_err();
        assert!(format!("{err:#}").contains(why), "{err:#}");
    }
    let kept = h.solos.loop_def(id).unwrap();
    assert_eq!((kept.by.id(), kept.to, kept.prompt.as_str()), ("m1", None, "看看 CI"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Who follows a Loop reads it again when told it changed: once it woke, one telling comes after the
/// wake is on record, so what they read says it is looking.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_follows_a_loop_is_told_once_its_wake_is_on_record() {
    let h = harness("loops-told", &[("lead", false), ("m1", false)], json!({}));
    let mut heard = h.solos.k.changes.subscribe();
    let (id, solo) = new_loop(&h.solos, "[hold] 看看 CI", Value::Null, true).await;
    let looking = async {
        loop {
            if matches!(heard.recv().await.unwrap(), Change::Loop(of) if of == id) {
                let log = serde_json::to_value(h.solos.loop_log(&id, 1, Lang::Zh).unwrap()).unwrap();
                if log[0]["state"] == "awake" {
                    return;
                }
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(20), looking).await.expect("read on being told, it says it is looking");
    std::fs::write(h.dir.join("fake/loop-go"), "").unwrap();
    wait_until(&h.solos, &solo, "the wake ends", |e| has(e, "loop.slept")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The Loop's log has a line a wake, the latest first: when, why, what it came to and what it
/// dispatched. Its day has the wakes behind and those its schedule brings.
#[tokio::test(flavor = "multi_thread")]
async fn a_loops_log_says_what_each_wake_came_to() {
    let h = harness("loops-log", &[("lead", false), ("m1", true)], json!({}));
    chats_in_project(&h);
    let fields = json!({ "prompt": "看看 CI", "schedule": cron("*/30 * * * *"), "to": { "employee": "m1" } });
    let (id, solo) = slept_loop(&h, fields).await;
    std::fs::write(h.dir.join("fake/loop-exit"), "").unwrap();
    let _ = h.solos.wake_loop(&id, WakeReason::Manual).await;
    wait_until(&h.solos, &solo, "the wake fails", |e| has(e, "loop.failed")).await;
    // Dispatched from inside a wake, which is held for it.
    let held = json!({ "prompt": "[hold] 看看 CI", "schedule": cron("*/30 * * * *"), "to": { "employee": "m1" } });
    h.solos.update_loop(&id, loop_input(&h.solos, held)).await.unwrap();
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &solo, "the wake holds", |e| count(e, "loop.woke") == 3).await;
    dispatch(&h, &solo, "ci:1", "[slow] 修好 lint").await;
    let state = |n: usize| {
        let log = serde_json::to_value(h.solos.loop_log(&id, 20, Lang::Zh).unwrap()).unwrap();
        log[n].clone()
    };
    assert_eq!((state(0)["state"].as_str(), state(0)["summary"].as_str()), (Some("awake"), Some("正在看…")));
    std::fs::write(h.dir.join("fake/loop-go"), "").unwrap();
    wait_until(&h.solos, &solo, "the held wake ends", |e| count(e, "loop.slept") == 2).await;

    let states: Vec<Value> = (0..3).map(|n| state(n)["state"].clone()).collect();
    assert_eq!(states, ["dispatched", "failed", "quiet"]);
    let last = state(0);
    let chat = &dispatched(&h, &id)[0].id;
    assert_eq!(last["dispatched"], json!([{ "id": chat, "owner": "solo", "title": "[slow] 修好 lint" }]));
    assert_eq!(last["reason"], "manual");
    assert!(last["summary"].as_str().unwrap().contains("看过了"), "{last}");
    assert!(!state(1)["summary"].as_str().unwrap().is_empty(), "why it failed");
    assert!(
        state(1)["time"].as_str().unwrap().ends_with("，没看成") && !last["time"].as_str().unwrap().contains("没看成")
    );
    assert_eq!(h.solos.loop_log(&id, 1, Lang::Zh).unwrap().len(), 1, "as many as asked for");
    assert!(h.solos.loop_log("nobody", 20, Lang::Zh).is_err());

    let day = shown(&h, &id)["day"].clone();
    let past = day["past"].as_array().unwrap();
    assert_eq!(past.iter().map(|w| w["dispatched"].as_i64().unwrap()).collect::<Vec<_>>(), [0, 0, 1]);
    let ahead: Vec<i64> = day["ahead"].as_array().unwrap().iter().map(|t| t.as_i64().unwrap()).collect();
    let now = day["now"].as_i64().unwrap();
    assert_eq!(ahead.len(), 24, "every half hour for twelve hours");
    assert!(ahead.iter().all(|at| *at > now && *at <= now + 12 * 60 * 60 * 1000));
    assert_eq!(day["marks"].as_array().unwrap().len(), 4, "every sixth hour of a day: {}", day["marks"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}
