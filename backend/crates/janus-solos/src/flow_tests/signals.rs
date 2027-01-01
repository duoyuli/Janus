//! What agents say of their work beside the reply, in the shapes the real ones sent
//! (`testdata/acp_updates.json`).

use super::*;
use crate::testkit::{chat, loop_input};

/// A chat with `m1` on an Agent of `kind`, its first message `text`.
async fn chat_on(name: &str, kind: &str, text: &str) -> (Harness, String) {
    let h = harness(name, &[("lead", false), ("m1", true)], json!({}));
    account(&h, kind, kind);
    on_agent(&h, "m1", kind);
    let id = chat(&h.solos, "m1", text).await;
    (h, id)
}

fn go(h: &Harness) {
    std::fs::write(h.dir.join("fake/play-go"), "").unwrap();
}

/// Antigravity's plan tool is its plan, not a tool call: each list it writes is recorded once, with the
/// steps it skipped or that failed as such, and what it said before stays a message of its own.
#[tokio::test(flavor = "multi_thread")]
async fn antigravitys_steps_are_its_plan() {
    let (h, id) = chat_on("signals-steps", "antigravity", "[play:antigravity-steps] 开始").await;
    wait_until(&h.solos, &id, "the first plan", |e| has(e, "member.plan")).await;
    go(&h);
    wait_until(&h.solos, &id, "the reply", |e| e.iter().any(|e| e.kind == "member.message" && e.text.contains("回复")))
        .await;
    let evs = events(&h.solos, &id);
    let plans: Vec<Vec<String>> = data_of(&evs, "member.plan")
        .iter()
        .map(|d| d["entries"].as_array().unwrap().iter().map(|s| s["status"].as_str().unwrap().into()).collect())
        .collect();
    assert_eq!(
        plans,
        [["in_progress", "pending", "pending", "pending"], ["completed", "completed", "skipped", "failed"]]
    );
    assert_eq!(data_of(&evs, "member.plan")[0]["entries"][0]["content"], "读代码");
    assert!(!has(&evs, "tool.started") && !has(&evs, "tool.call"), "no tool call of it");
    let said: Vec<String> =
        data_of(&evs, "member.message").iter().map(|d| d["text"].as_str().unwrap().into()).collect();
    assert_eq!(said[0], "先列步骤。");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A failed model request Codex tries again by itself is on record once per try, with why it failed, and
/// is over once the agent gets on with its reply: nothing of it is said in the chat.
#[tokio::test(flavor = "multi_thread")]
async fn codex_says_when_it_tries_a_request_again() {
    let (h, id) = chat_on("signals-retry", "codex", "[play:codex-retry] 开始").await;
    let retries = |e: &[Event]| data_of(e, "session.retrying");
    wait_until(&h.solos, &id, "the second try", |e| retries(e).len() == 2).await;
    let now = retries(&events(&h.solos, &id)).pop().unwrap();
    assert_eq!(now["step"], "Reconnecting... 2/5");
    assert!(now["reason"].as_str().unwrap().contains("503 Service Unavailable") && now["over"].is_null(), "{now}");
    go(&h);
    wait_until(&h.solos, &id, "the retry is over", |e| retries(e).len() == 3).await;
    assert_eq!(retries(&events(&h.solos, &id)).pop().unwrap()["over"], true);
    std::fs::write(h.dir.join("fake/play-end"), "").unwrap();
    wait_until(&h.solos, &id, "the reply", |e| e.iter().any(|e| e.kind == "member.message" && e.text.contains("回复")))
        .await;
    let evs = events(&h.solos, &id);
    assert_eq!(retries(&evs).len(), 3, "each once");
    assert!(!data_of(&evs, "member.message").iter().any(|d| d["text"].as_str().unwrap().contains("Reconnecting")));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An agent making room in its context is on record as it goes, how big the context was with it, and is no
/// call of a tool. The turn stopped meanwhile, or a model that fails, says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_compaction_is_on_record_as_it_goes() {
    let (h, id) = chat_on("signals-compact", "claude", "[play:claude-compact] 开始").await;
    let told = |e: &[Event]| data_of(e, "session.compaction");
    wait_until(&h.solos, &id, "the compaction", |e| told(e).len() == 1).await;
    let evs = events(&h.solos, &id);
    let at = evs.iter().position(|e| e.kind == "session.compaction").unwrap();
    assert_eq!(told(&evs), [json!({ "state": "in_progress" })]);
    assert!(evs[..at].iter().any(|e| e.kind == "member.message" && e.text.contains("先看完")), "what it said before");
    let first = evs[at].seq;
    go(&h);
    wait_until(&h.solos, &id, "the size of the context", |e| told(e).len() == 3).await;
    let done = json!({ "state": "completed", "of": first, "before": 13219, "after": 3405 });
    assert_eq!(told(&events(&h.solos, &id))[2], done);
    std::fs::write(h.dir.join("fake/play-end"), "").unwrap();
    let replies = |n: usize| {
        move |e: &[Event]| e.iter().filter(|e| e.kind == "member.message" && e.text.contains("回复")).count() == n
    };
    wait_until(&h.solos, &id, "the reply", replies(1)).await;
    assert_eq!(told(&events(&h.solos, &id)).len(), 3, "nothing more as the turn ends");

    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[play:opencode-compact-failed] 再来" }));
    wait_until(&h.solos, &id, "the second reply", replies(2)).await;
    let failed = told(&events(&h.solos, &id)).pop().unwrap();
    assert_eq!((&failed["state"], &failed["error"]), (&json!("failed"), &json!("Model request failed:\noverloaded")));

    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[play:claude-compact] 接着" }));
    wait_until(&h.solos, &id, "the third compaction", |e| told(e).len() == 6).await;
    act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.solos, &id, "its end", |e| told(e).len() == 7).await;
    assert_eq!(told(&events(&h.solos, &id))[6]["state"], "cancelled");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Antigravity's notice that the account has to be verified ends the turn as an error, not as a reply:
/// nothing of it is on record as said, and the chat says what to do. The same words inside a reply are
/// one.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_to_verify_is_no_reply() {
    let (h, id) = chat_on("signals-verify", "antigravity", "说说 ⚠ Verification Required").await;
    let said = |e: &[Event]| e.iter().any(|e| e.kind == "member.message" && e.text.contains("回复"));
    wait_until(&h.solos, &id, "the reply", said).await;
    assert!(!has(&events(&h.solos, &id), "run.failed"));
    std::fs::write(h.dir.join("fake/verify-account"), "").unwrap();
    let row = h.solos.k.db.record(&id).unwrap().unwrap();
    let message = action_of(json!({ "type": "message", "member": "lead", "text": "再说一次" }));
    h.solos.act_on_solo(&row, &message).await.unwrap_or_else(|err| panic!("{err:?}"));
    wait_until(&h.solos, &id, "the chat fails", |e| has(e, "run.failed")).await;
    let evs = events(&h.solos, &id);
    assert_eq!(count(&evs, "member.message"), 1, "the notice is not on record as said");
    let error = data_of(&evs, "run.failed").pop().unwrap()["error"].as_str().unwrap().to_string();
    assert!(error.contains("Verification Required"), "{error}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// OpenCode calls Janus's tools from a script, and its result says which: a Loop that runs the same script
/// again and again is not going in circles when it called only those, as with an agent that calls them
/// itself, and is when it also ran anything else.
#[tokio::test(flavor = "multi_thread")]
async fn an_opencode_script_of_janus_tools_is_no_loop() {
    for (play, stalls) in [("opencode-recall", 0), ("opencode-mixed", 1)] {
        let h = harness(&format!("signals-{play}"), &[("lead", false), ("m1", true)], json!({}));
        account(&h, "opencode", "opencode");
        on_agent(&h, "lead", "opencode");
        let input = json!({ "prompt": format!("[play:{play}] 看看"), "wakeNow": true });
        let made = h.solos.create_loop("ws", loop_input(&h.solos, input)).await.unwrap();
        let id = made["solo"].as_str().unwrap();
        wait_until(&h.solos, id, "the wake ends", |e| has(e, "loop.slept")).await;
        let evs = events(&h.solos, id);
        assert_eq!((count(&evs, "tool.call"), count(&evs, "lead.stalled")), (5, stalls), "{play}");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}
