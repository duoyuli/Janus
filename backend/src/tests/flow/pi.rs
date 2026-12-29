//! Pi takes a session's opening when its process starts:
//! `pi-acp` declares no HTTP MCP and ignores `session/new`'s servers and `_meta`, so Janus hands the
//! board, the library's skills and the system layer to its launcher instead. The scripted agent
//! behind the stand-in Pi runtime acts as `pi-acp` does (`as_pi` in testdata/fake_acp.py).

use super::*;
use janus_solos::testkit::chat;

/// A chat with an employee on Pi opens the same way, and its first reply is the agent's answer
/// alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_on_pi_answers_without_the_startup_banner() {
    let h = harness("pi-chat", &[("lead", false), ("m1", true)], json!({}));
    on_pi(&h, "m1");
    let id = chat(&h.app.solos, "m1", "你好").await;
    wait_until(&h.app, &id, "the reply", |e| replied(e, "你好")).await;
    let evs = events(&h.app, &id);
    assert!(no_banner(&evs), "the startup banner is not the agent's words");
    let reply = evs.iter().find(|e| e.kind.as_str() == "member.message").unwrap();
    assert!(reply.text.starts_with("回复："), "{}", reply.text);
    assert!(h.calls().contains("pi launch"), "the chat's session took its opening at launch");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A model request that failed ends the turn with the reason, though `pi-acp` ends it as any other; Pi's
/// retries are said as such, and none of it, nor the key a provider repeats, is on record as the reply.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_on_pi_says_why_its_model_did_not_answer() {
    let h = harness("pi-fail", &[("lead", false), ("m1", true)], json!({}));
    on_pi(&h, "m1");
    let cases = [("badkey", "401: ", 0), ("quota", "429: ", 0), ("nomodel", "404: ", 0), ("offline", "Connection", 3)];
    for (name, starts, retries) in cases {
        let id = chat(&h.app.solos, "m1", &format!("[pi-fail:{name}]")).await;
        wait_until(&h.app, &id, "the turn ends", |e| has(e, "run.failed") || has(e, "member.message")).await;
        let evs = events(&h.app, &id);
        let error = data_of(&evs, "run.failed").pop().unwrap_or_else(|| panic!("{name}: the turn failed in silence"));
        assert!(error["error"].as_str().unwrap().starts_with(starts), "{name}: {error}");
        let tried = data_of(&evs, "session.retrying").iter().filter(|d| d["over"] != true).count();
        assert_eq!(tried, retries, "{name}");
        assert!(!has(&evs, "member.message"), "{name}: nothing was answered");
        assert!(!serde_json::to_string(&evs).unwrap().contains("sk-stand-in"), "{name}: the key is on record");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A retry that got through leaves the reply alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_on_pi_goes_on_after_a_retry() {
    let h = harness("pi-retry", &[("lead", false), ("m1", true)], json!({}));
    on_pi(&h, "m1");
    let id = chat(&h.app.solos, "m1", "[pi-retry] 你好").await;
    wait_until(&h.app, &id, "the reply", |e| has(e, "member.message")).await;
    let evs = events(&h.app, &id);
    assert_eq!(data_of(&evs, "member.message")[0]["text"], "回复：[pi-retry] 你好");
    let tried = data_of(&evs, "session.retrying");
    assert_eq!(tried[0]["reason"], "503: {\"message\":\"busy, key <secret>\"}");
    assert_eq!((tried.len(), &tried[1]["over"]), (2, &json!(true)));
    assert!(!has(&evs, "run.failed"));
    let _ = std::fs::remove_dir_all(&h.dir);
}
