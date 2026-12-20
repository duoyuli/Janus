//! Chats with an Agent itself and chats in a project of the person's (`NewChat::agent`,
//! `NewChat::project`, docs/domains/20261120-chats.md): what a chat needs to start.

use super::*;
use crate::chat::NewChat;

/// A chat names an employee or an Agent, not both and not neither, and a project that is
/// there; otherwise nothing is created.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_needs_one_to_talk_with_and_a_project_that_is_there() {
    let h = harness("chat-refused", &[("lead", false), ("m1", true)], json!({}));
    let both = NewChat { employee: "m1".into(), agent: "fake".into(), ..NewChat::default() };
    let none = NewChat::default();
    let gone =
        NewChat { agent: "fake".into(), project: h.dir.join("gone").to_string_lossy().into(), ..NewChat::default() };
    let unknown = NewChat { agent: "nobody".into(), ..NewChat::default() };
    for (req, why) in [(both, "只选一个"), (none, "只选一个"), (gone, "目录不存在"), (unknown, "")] {
        let err = h.solos.create_chat(req).await.unwrap_err();
        assert!(format!("{err:#}").contains(why), "{err:#}");
    }
    assert!(
        h.solos.k.db.records(RecordKind::Solo(SoloKind::Chat)).unwrap().is_empty(),
        "nothing was created for a refused chat"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The effort the new-chat page offers is the picked model's (`effortByModel`, read by the check):
/// a level only another model has is not taken, and a model with none offers none.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_offers_the_effort_of_the_model_it_takes() {
    let h = harness("chat-effort", &[("lead", false), ("m1", false)], json!({}));
    let mut agent = h.solos.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    let models: Vec<Value> = ["plain", "deep"].iter().map(|v| json!({ "value": v, "name": v })).collect();
    let deep = json!({ "id": "effort", "current": "default", "options": [{ "value": "low" }, { "value": "max" }] });
    agent["options"]["model"] = json!({ "id": "model", "current": "plain", "options": models });
    agent["options"]["effortByModel"] = json!({ "plain": null, "deep": deep });
    h.solos.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    let chat = |picks: Value| NewChat {
        agent: "fake".into(),
        controls: serde_json::from_value(picks).unwrap(),
        ..NewChat::default()
    };
    let effort = |picks: Value| h.solos.chat_options(&chat(picks)).unwrap()["effort"].clone();
    assert_eq!(effort(json!({})), Value::Null, "the default model has no levels");
    assert_eq!(effort(json!({ "model": "deep" }))["options"], deep["options"], "the picked model's levels");
    assert_eq!(effort(json!({ "model": "deep", "effort": "max" }))["current"], "max");
    assert_eq!(
        effort(json!({ "model": "deep", "effort": "high" }))["current"],
        "default",
        "a level it lacks is not taken"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}
