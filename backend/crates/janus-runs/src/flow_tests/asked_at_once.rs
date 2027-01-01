//! Two approvals one agent asks at once, as Codex and Antigravity do with two calls of one reply.

use super::*;

/// A run whose T1 has both its requests out: the run and their keys, in the order they were asked.
async fn two_asked(name: &str) -> (Harness, String, Vec<String>) {
    let h = harness(name, &[("lead", false), ("m1", true)], json!({ "T1": ["permission-two"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "both requests", |e| count(e, "approval.requested") == 2).await;
    let asked = data_of(&events(&h.runs, &run), "approval.requested");
    let keys: Vec<String> = asked.iter().map(|d| d["key"].as_str().unwrap().to_string()).collect();
    assert_ne!(keys[0], keys[1]);
    (h, run, keys)
}

fn said(evs: &[Event], words: &str) -> Option<usize> {
    evs.iter()
        .position(|e| e.kind == "member.message" && e.data.as_ref().unwrap()["text"].as_str().unwrap().contains(words))
}

/// Both are out at once, what the agent does and says beside them goes on record while they wait, and the second
/// answered first goes to the agent at once.
#[tokio::test(flavor = "multi_thread")]
async fn two_approvals_are_answered_each_on_its_own() {
    let (h, run, keys) = two_asked("asked-at-once").await;
    wait_until(&h.runs, &run, "what it says meanwhile", |e| said(e, "文档看完了").is_some()).await;
    let evs = events(&h.runs, &run);
    assert!(!has(&evs, "approval.granted") && !has(&evs, "approval.denied"));
    let ran = evs.iter().find(|e| e.kind == "tool.call").expect("the call beside them is done");
    assert_eq!(ran.data.as_ref().unwrap()["callId"], "two-3");

    let answer = |key: &str, allow: bool| json!({ "type": "approve", "key": key, "subtask": "T1", "allow": allow });
    act(&h, &run, answer(&keys[1], false));
    wait_until(&h.runs, &run, "the second goes on", |e| said(e, "npm 不做了").is_some()).await;
    assert!(!has(&events(&h.runs, &run), "approval.granted"), "the first still waits");
    act(&h, &run, answer(&keys[0], true));
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.runs, &run);
    let done = evs.iter().find(|e| subtask_event(std::slice::from_ref(e), "subtask.succeeded", "T1")).unwrap();
    assert!(serde_json::to_string(done).unwrap().contains("picked a1 r1"), "{done:?}");
    assert!(!has(&evs, "decision.withdrawn"));
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The agent exits with both out: nobody waits for an answer any more, so neither is left for the person.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_that_exits_leaves_no_request_open() {
    let (h, run, keys) = two_asked("asked-at-once-dies").await;
    wait_until(&h.runs, &run, "what it says meanwhile", |e| said(e, "文档看完了").is_some()).await;
    std::fs::write(h.dir.join("fake/ask-dies"), "").unwrap();
    wait_until(&h.runs, &run, "both withdrawn", |e| count(e, "decision.withdrawn") == 2).await;
    let gone: Vec<Event> = events(&h.runs, &run).into_iter().filter(|e| e.kind == "decision.withdrawn").collect();
    assert!(gone.iter().all(|e| e.text.contains("Agent 已退出")), "{gone:?}");
    assert!(keys.iter().all(|k| gone.iter().any(|e| e.data.as_ref().unwrap()["key"] == k.as_str())), "{gone:?}");
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}
