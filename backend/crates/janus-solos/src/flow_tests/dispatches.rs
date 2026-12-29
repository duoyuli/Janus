//! A chat whose digital employee dispatches work: what comes back of it.

use super::*;
use crate::testkit::{chat, restart};
use janus_base::lang::Lang;
use janus_model::dispatch::{HandedBack, HandedTo, HandedWhy};
use janus_ports::SoloStarts;

fn back(id: &str) -> HandedBack {
    HandedBack {
        id: id.into(),
        title: id.into(),
        who: "m1".into(),
        why: HandedWhy::Done,
        until: 1,
        said: format!("{id} 做完了"),
        key: None,
    }
}

/// `SoloStarts::hand_back` of the piece of work `id`, the agent told `<id> 交回来了`.
async fn hand_back(h: &Harness, chat: &str, id: &str) -> HandedTo {
    let ports: &dyn SoloStarts = &*h.solos;
    let words = |_: Lang| format!("{id} 交回来了");
    ports.hand_back(chat, &back(id), &words).await.unwrap()
}

/// What comes back while the chat is in a turn waits for its end and goes in together, each on record
/// as Janus's word with what the person reads of it, never the person's.
#[tokio::test(flavor = "multi_thread")]
async fn what_comes_back_in_a_turn_goes_in_together_after_it() {
    let h = harness("dispatch-back", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "[hold] 先等等").await;
    wait_until(&h.solos, &id, "the turn", |e| has(e, "session.prompt")).await;
    for work in ["甲", "乙"] {
        assert_eq!(hand_back(&h, &id, work).await, HandedTo::Told);
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!has(&events(&h.solos, &id), "message.delivered"), "nothing joins the turn");
    release(&h, "chat-go", "");
    wait_until(&h.solos, &id, "one reply to both", |e| replied(e, "甲 交回来了\n\n乙 交回来了")).await;
    let evs = events(&h.solos, &id);
    let told: Vec<&Event> = evs.iter().filter(|e| e.data.as_ref().is_some_and(|d| d["handed"].is_object())).collect();
    assert!(told.len() == 2 && told.iter().all(|e| e.actor() == janus_model::record::Actor::Janus), "{told:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A closed chat opens again for it; one out of quota keeps it for when it goes on; a stopped one and
/// one that is not there take nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_is_not_open_is_told_too() {
    let h = harness("dispatch-closed", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "你好").await;
    wait_until(&h.solos, &id, "the first reply", |e| replied(e, "你好")).await;
    restart(&h.solos, &id).await;
    assert_eq!(hand_back(&h, &id, "甲").await, HandedTo::Told);
    wait_until(&h.solos, &id, "the reply", |e| replied(e, "甲 交回来了")).await;

    quota_out(&h, "fake", true);
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "还有别的吗" }));
    wait_until(&h.solos, &id, "it asks", |e| has(e, "quota.ran_out")).await;
    assert!(settle(&h.solos, Duration::from_secs(20), || h.solos.solo(&id).is_none()).await);
    assert_eq!(hand_back(&h, &id, "乙").await, HandedTo::Left);
    assert!(h.solos.solo(&id).is_none(), "not opened to fail again");
    quota_out(&h, "fake", false);
    let out = data_of(&events(&h.solos, &id), "quota.ran_out").pop().unwrap();
    let settled = json!({ "type": "quota", "key": out["key"] });
    h.solos.act_on_solo(&h.solos.k.db.record(&id).unwrap().unwrap(), &action_of(settled)).await.unwrap();
    wait_until(&h.solos, &id, "it reads it then", |e| {
        data_of(e, "session.prompt").iter().any(|d| d["prompt"].as_str().is_some_and(|p| p.contains("乙 交回来了")))
    })
    .await;

    act(&h, &id, json!({ "type": "cancel" }));
    wait_status(&h.solos, &id, "cancelled").await;
    let before = events(&h.solos, &id).len();
    assert_eq!(hand_back(&h, &id, "丙").await, HandedTo::Stopped);
    assert_eq!(events(&h.solos, &id).len(), before);
    assert_eq!(hand_back(&h, "nobody", "丙").await, HandedTo::Gone);
    let _ = std::fs::remove_dir_all(&h.dir);
}
