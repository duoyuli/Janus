//! An Agent out of quota as the person meets it: in the inbox, on the record's page and by its
//! action. What stopping and going on do to the work is in the `janus-runs` and `janus-solos` flows.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_session::testkit::flow::{account, quota_out};
use janus_solos::testkit::chat;

fn asked(h: &Harness, run: &str) -> Vec<Value> {
    let inbox = serde_json::to_value(h.app.holding.inbox(Lang::Zh, now_ms()).unwrap()).unwrap();
    let mine = |e: &&Value| e["run"] == run && e["kind"] == "quota";
    inbox["pending"].as_array().unwrap().iter().filter(mine).cloned().collect()
}

/// A chat that broke off for quota has ended, and still asks: its entry's answer is the action, its
/// page offers the Agents that can take it over now, and settled it asks no more.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_out_of_quota_asks_in_the_inbox() {
    let h = harness("quota-inbox", &[("lead", false)], json!({}));
    account(&h, "other", "claude");
    let id = chat(&h.app.solos, "lead", "你好").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    assert!(asked(&h, &id).is_empty());
    quota_out(&h, "fake", true);
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "还有别的吗" }));
    wait_until(&h.app, &id, "it asks", |e| has(e, "quota.ran_out")).await;
    settle(&h.app, Duration::from_secs(20), || h.app.k.db.record(&id).unwrap().unwrap().status == RecordStatus::Failed)
        .await;

    let entry = asked(&h, &id).pop().expect("an entry in the inbox");
    let actions = entry["actions"].as_array().unwrap();
    assert_eq!(
        (actions.len(), &actions[0]["body"]["to"], &actions[1]["body"]["to"]),
        (2, &json!("other"), &Value::Null)
    );
    let view = h.app.pages.record_view(&id, None, Lang::Zh, Default::default()).unwrap().unwrap();
    let open = serde_json::to_value(&view.board).unwrap()["pending"][0].clone();
    assert_eq!(
        (&open["quota"]["choices"][0]["agent"], &open["quota"]["choices"][0]["sameKind"]),
        (&json!("other"), &json!(true))
    );
    assert_eq!(view.capsule.text, "额度用完");

    // The chat is not live any more: its action goes where the HTTP API takes it.
    let req = |body: Value| serde_json::from_value(body).unwrap();
    let mut wrong = actions[0]["body"].clone();
    wrong["to"] = json!("fake");
    assert!(matches!(h.app.holding.request_action(&id, &req(wrong)).await, Err(Refused::Invalid(_))));
    assert_eq!(asked(&h, &id).len(), 1, "a refused answer settles nothing");
    let team = json!({ "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "agent": "other" }] });
    let err = match h.app.holding.request_action(&id, &req(json!({ "type": "crew", "team": team }))).await {
        Err(Refused::Conflict(err)) => format!("{err}"),
        other => format!("{:?}", other.is_ok()),
    };
    assert!(err.contains("先选好怎么接着做"), "how it goes on comes first: {err}");
    h.app.holding.request_action(&id, &req(actions[0]["body"].clone())).await.unwrap();
    wait_until(&h.app, &id, "it goes on", |e| replied(e, "[Janus] 你上一轮没做完就停了")).await;
    assert!(asked(&h, &id).is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}
