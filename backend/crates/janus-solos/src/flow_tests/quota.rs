//! A Solo whose Agent is out of quota: a chat asks and goes on, a Loop's wake and a
//! consolidation go on on the stand-in or fail with the reason.

use super::*;
use crate::testkit::{chat, cron, new_loop, wake_prompts};

/// `lead` on Agent `fake`, with another account of its kind and one of another kind to go to.
fn scene_of(name: &str) -> Harness {
    let h = harness(name, &[("lead", false)], json!({}));
    account(&h, "other", "claude");
    account(&h, "cx", "codex");
    h
}

async fn answer(h: &Harness, chat: &str, more: Value) -> Result<(), String> {
    let out = data_of(&events(&h.solos, chat), "quota.ran_out").pop().expect("a wait");
    let mut a = json!({ "type": "quota", "key": out["key"] });
    for (k, v) in more.as_object().unwrap() {
        a[k] = v.clone();
    }
    let row = h.solos.k.db.record(chat).unwrap().unwrap();
    h.solos.act_on_solo(&row, &action_of(a)).await.map_err(|err| format!("{err:?}"))
}

fn say(text: &str) -> Value {
    json!({ "type": "message", "member": "lead", "text": text })
}

/// A chat stops and asks; on another account it goes on in the same session with what broke off,
/// on another kind in a new one that has the conversation.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_asks_and_goes_on_on_another_agent() {
    let h = scene_of("quota-chat");
    std::fs::write(h.dir.join("fake/own-sessions"), "").unwrap();
    let id = chat(&h.solos, "lead", "你好").await;
    wait_until(&h.solos, &id, "the first reply", |e| replied(e, "你好")).await;
    let sid =
        data_of(&events(&h.solos, &id), "member.status").iter().find_map(|d| d["session"].as_str().map(str::to_owned));
    quota_out(&h, "fake", true);
    act(&h, &id, say("还有别的吗"));
    wait_until(&h.solos, &id, "it asks", |e| has(e, "quota.ran_out")).await;
    assert_eq!(status(&h.solos, &id), "failed");
    // Kept with the Agent right after it asks.
    let kept = || stored_agent(&h, "fake")["outOfQuotaAt"].is_i64();
    assert!(settle(&h.solos, Duration::from_secs(20), kept).await);
    // Only an Agent there is can take it over, and only the wait it has is settled.
    assert!(answer(&h, &id, json!({ "to": "fake" })).await.is_err());
    assert!(answer(&h, &id, json!({ "to": "other", "key": "nope" })).await.is_err());
    assert!(!has(&events(&h.solos, &id), "quota.settled"));

    // Its page opened it again meanwhile: the open session closes before it moves.
    h.solos
        .act_on_solo(&h.solos.k.db.record(&id).unwrap().unwrap(), &action_of(json!({ "type": "open" })))
        .await
        .unwrap();
    settle(&h.solos, Duration::from_secs(20), || {
        h.solos.solo(&id).is_some_and(|s| s.hub.st.lock().unwrap().main.sid().is_some())
    })
    .await;
    answer(&h, &id, json!({ "to": "other" })).await.unwrap();
    wait_until(&h.solos, &id, "it goes on", |e| replied(e, "[Janus] 你上一轮没做完就停了")).await;
    let evs = events(&h.solos, &id);
    let moved = data_of(&evs, "session.moved");
    assert!(moved.len() == 1 && moved[0]["carried"] == true && moved[0]["agent"] == "other", "{moved:?}");
    let opened: Vec<Value> = data_of(&evs, "member.status").into_iter().filter(|d| d["session"].is_string()).collect();
    assert_eq!(opened.last().unwrap()["session"].as_str(), sid.as_deref(), "the same session goes on");
    assert_eq!(h.solos.solo(&id).unwrap().hub.lead().unwrap().agent, "other");

    quota_out(&h, "other", true);
    act(&h, &id, say("继续"));
    wait_until(&h.solos, &id, "it asks again", |e| count(e, "quota.ran_out") == 2).await;
    answer(&h, &id, json!({ "to": "cx" })).await.unwrap();
    wait_until(&h.solos, &id, "a new session", |e| count(e, "session.moved") == 2).await;
    let moved = data_of(&events(&h.solos, &id), "session.moved");
    assert_eq!((&moved[1]["carried"], &moved[1]["agent"]), (&json!(false), &json!("cx")));
    let history = events(&h.solos, &id)
        .iter()
        .rfind(|e| e.data.as_ref().is_some_and(|d| d["channel"] == "history"))
        .map(|e| e.data.as_ref().unwrap()["prompt"].as_str().unwrap().to_string());
    assert!(history.is_some_and(|h| h.contains("你好") && h.contains("继续")), "it knows what was said");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Skills changed and deleted in the library since the chat began: on whatever Agent it goes on, it
/// has the ones it began with, where that Agent reads them.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_takes_the_skills_it_began_with_along() {
    let h = scene_of("quota-chat-skills");
    let library = &h.solos.library;
    let skill = |name: &str, text: &str| json!({ "name": name, "description": "做事的写法", "content": text });
    let edited = library.create_skill(&skill("edited", "写短些")).await.unwrap();
    let deleted = library.create_skill(&skill("deleted", "先列提纲")).await.unwrap();
    let id = chat(&h.solos, "lead", "你好").await;
    wait_until(&h.solos, &id, "the first reply", |e| replied(e, "你好")).await;
    library.edit_skill(&edited.id, &skill("edited", "写长些")).await.unwrap();
    library.delete_item(&deleted.id).await.unwrap();

    let bundle = RecordKind::Solo(SoloKind::Chat).dirs(&h.solos.k.cfg.layout, &id).bundle("lead");
    for (n, (from, to, dir)) in
        [("fake", "other", "skills"), ("other", "cx", ".agents/skills"), ("cx", "fake", "skills")].iter().enumerate()
    {
        quota_out(&h, from, true);
        act(&h, &id, say("继续"));
        wait_until(&h.solos, &id, "it asks", |e| count(e, "quota.ran_out") == n + 1).await;
        if *to == "fake" {
            quota_out(&h, "fake", false);
            h.solos.agents.quota_back("fake").unwrap();
        }
        answer(&h, &id, json!({ "to": to })).await.unwrap();
        let has = |name: &str| {
            std::fs::read_to_string(bundle.join(dir).join("janus-skills/.skills").join(name).join("SKILL.md")).unwrap()
        };
        assert!(has("edited").contains("写短些") && has("deleted").contains("先列提纲"), "on {to}");
        wait_until(&h.solos, &id, "it goes on", |e| count(e, "session.moved") == n + 1).await;
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The quota is back before the person says so: the next message that is answered settles the
/// wait and clears the Agent's mark. Said to be back, the chat goes on without the message again.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_goes_on_on_the_same_agent() {
    let h = scene_of("quota-chat-back");
    let id = chat(&h.solos, "lead", "你好").await;
    wait_until(&h.solos, &id, "the first reply", |e| replied(e, "你好")).await;
    quota_out(&h, "fake", true);
    act(&h, &id, say("还有别的吗"));
    wait_until(&h.solos, &id, "it asks", |e| has(e, "quota.ran_out")).await;
    quota_out(&h, "fake", false);
    answer(&h, &id, json!({})).await.unwrap();
    wait_until(&h.solos, &id, "it goes on", |e| replied(e, "[Janus] 你上一轮没做完就停了")).await;
    assert!(stored_agent(&h, "fake")["outOfQuotaAt"].is_null());
    assert!(data_of(&events(&h.solos, &id), "session.moved").is_empty());

    quota_out(&h, "fake", true);
    act(&h, &id, say("再问一句"));
    wait_until(&h.solos, &id, "it asks again", |e| count(e, "quota.ran_out") == 2).await;
    quota_out(&h, "fake", false);
    let row = h.solos.k.db.record(&id).unwrap().unwrap();
    h.solos.act_on_solo(&row, &action_of(say("好了吗"))).await.unwrap();
    wait_until(&h.solos, &id, "it settles itself", |e| count(e, "quota.settled") == 2).await;
    let settled = data_of(&events(&h.solos, &id), "quota.settled");
    assert!(settled[1]["automatic"] == true && settled[1]["to"].is_null(), "{settled:?}");
    assert!(stored_agent(&h, "fake")["outOfQuotaAt"].is_null());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// In a chat a Loop opened, what the person goes on about is between them and the chat, also when
/// that turn runs out of quota and Janus tells the chat to go on with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_does_not_hear_the_persons_turn_that_went_on() {
    let h = scene_of("quota-loop-chat");
    super::loop_hands::chats_in_project(&h);
    let (id, solo) = super::loop_hands::slept_loop(&h, json!({ "prompt": "看看 CI", "to": { "agent": "cx" } })).await;
    super::loop_hands::dispatch(&h, &solo, "k", "修好 lint").await;
    wait_until(&h.solos, &solo, "the reply's wake", |e| count(e, "loop.slept") == 2).await;
    let chat = h.solos.k.db.dispatched_by(&id, 0, 10).unwrap()[0].id.clone();
    quota_out(&h, "cx", true);
    act(&h, &chat, say("顺便看看文档"));
    wait_until(&h.solos, &chat, "it asks", |e| has(e, "quota.ran_out")).await;
    quota_out(&h, "cx", false);
    answer(&h, &chat, json!({})).await.unwrap();
    wait_until(&h.solos, &chat, "it goes on", |e| replied(e, "[Janus] 你上一轮没做完就停了")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let evs = events(&h.solos, &solo);
    assert_eq!((count(&evs, "loop.dispatch_ended"), count(&evs, "loop.woke")), (1, 2), "{evs:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat a Loop opened that is out of quota waits for the person: the Loop is not woken to dispatch
/// it again, and what it dispatches there meanwhile is left for when the chat goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_loops_chat_out_of_quota_waits_for_the_person() {
    let h = scene_of("quota-loop-waits");
    super::loop_hands::chats_in_project(&h);
    let (id, solo) = super::loop_hands::slept_loop(&h, json!({ "prompt": "看看 CI", "to": { "agent": "cx" } })).await;
    quota_out(&h, "cx", true);
    super::loop_hands::dispatch(&h, &solo, "k", "修好 lint").await;
    let chat = h.solos.k.db.dispatched_by(&id, 0, 10).unwrap()[0].id.clone();
    wait_until(&h.solos, &chat, "it asks", |e| has(e, "quota.ran_out")).await;
    let text = super::loop_hands::dispatch(&h, &solo, "k", "还差一处").await;
    assert!(text.contains("额度用完了") && text.contains("不要因此再派"), "{text}");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(count(&events(&h.solos, &chat), "quota.ran_out"), 1, "not tried again");
    assert!(h.solos.solo(&chat).is_none(), "nor opened");
    assert_eq!(count(&events(&h.solos, &solo), "loop.woke"), 1, "nothing came of it yet");
    h.solos.wake_loop_now(&id).unwrap();
    wait_until(&h.solos, &solo, "a wake by hand", |e| count(e, "loop.slept") == 2).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains(&format!("- {chat}（key k）：它的 Agent 额度用完了")), "{prompt}");

    quota_out(&h, "cx", false);
    answer(&h, &chat, json!({})).await.unwrap();
    wait_until(&h.solos, &solo, "the reply's wake", |e| count(e, "loop.slept") == 3).await;
    let ended = data_of(&events(&h.solos, &solo), "loop.dispatch_ended");
    assert_eq!((ended.len(), ended[0]["end"].as_str()), (1, Some("replied")), "{ended:?}");
    assert!(ended[0]["text"].as_str().unwrap().contains("还差一处"), "what was left was read: {ended:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Loop's wake goes on on the stand-in with its prompt; without one it fails with the reason,
/// and asks nobody.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_goes_on_on_its_stand_in_or_fails() {
    let h = scene_of("quota-loop");
    quota_out(&h, "fake", true);
    let (id, solo) = new_loop(&h.solos, "看看有没有新问题", cron("0 9 * * *"), true).await;
    wait_until(&h.solos, &solo, "the wake fails", |e| has(e, "loop.failed")).await;
    let failed = data_of(&events(&h.solos, &solo), "loop.failed");
    assert!(failed[0]["error"].as_str().unwrap().contains("usage limit"), "{failed:?}");
    // Kept with the Agent last, once the session is on record as failed.
    let kept = || stored_agent(&h, "fake")["outOfQuotaAt"].is_i64();
    assert!(settle(&h.solos, Duration::from_secs(20), kept).await);
    assert_eq!(status(&h.solos, &solo), "failed");
    assert!(!has(&events(&h.solos, &solo), "quota.ran_out"), "nobody is asked");

    h.solos.agents.stand_in("fake", "other").unwrap();
    h.solos.wake_loop_now(&id).unwrap();
    wait_until(&h.solos, &solo, "the wake ends", |e| has(e, "loop.slept")).await;
    let evs = events(&h.solos, &solo);
    assert_eq!((count(&evs, "loop.failed"), count(&evs, "loop.woke")), (1, 2), "the second wake is one wake");
    let settled = data_of(&evs, "quota.settled");
    assert!(settled.len() == 1 && settled[0]["automatic"] == true && settled[0]["to"] == "other", "{settled:?}");
    let last = wake_prompts(&h.dir).pop().unwrap();
    assert!(last.starts_with("[Janus]") && last.contains("看看有没有新问题"), "{last}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A consolidation has one turn and no person: on the stand-in it still gets done.
#[tokio::test(flavor = "multi_thread")]
async fn a_consolidation_goes_on_on_its_stand_in_or_fails() {
    let h = scene_of("quota-consolidation");
    crate::testkit::write_memory(&h.solos.k.db, "ws", "m1", "先装依赖");
    quota_out(&h, "fake", true);
    let failed = h.solos.consolidate("ws").await.map_err(|err| format!("{err:?}")).unwrap();
    wait_status(&h.solos, &failed, "failed").await;
    h.solos.agents.stand_in("fake", "other").unwrap();
    let done = h.solos.consolidate("ws").await.map_err(|err| format!("{err:?}")).unwrap();
    wait_until(&h.solos, &done, "it moved", |e| has(e, "quota.settled")).await;
    release(&h, "consolidation-go", "合并了 1 条");
    wait_status(&h.solos, &done, "delivered").await;
    assert!(has(&events(&h.solos, &done), "memory.consolidated"));
    let _ = std::fs::remove_dir_all(&h.dir);
}
