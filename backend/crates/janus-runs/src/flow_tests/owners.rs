//! Sessions and the decisions they wait on belong to someone named outright: a subtask's attempt or
//! the lead. Nothing is matched by the shape of a key or an id.

use super::*;

fn asked(subtask: &'static str) -> impl Fn(&[Event]) -> bool {
    move |e| e.iter().any(|e| e.kind.as_str() == "question.asked" && e.subtask.as_deref() == Some(subtask))
}

fn succeeded(subtask: &'static str) -> impl Fn(&[Event]) -> bool {
    move |e| e.iter().any(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some(subtask))
}

/// `api` and `api-1` both ask. The lead's reply to `api` answers `api`, and `api` ending leaves
/// the question of `api-1` waiting for its own answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_never_touches_the_decisions_of_a_subtask_whose_id_extends_its_own() {
    let h = harness(
        "owners-prefix",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "api": ["ask", "ok"], "api-1": ["ask", "ok"] }),
    );
    let run = start(&h, json!([subtask("api", "m1", json!({})), subtask("api-1", "m2", json!({}))])).await;
    wait_until(&h.runs, &run, "api asks", asked("api")).await;
    wait_until(&h.runs, &run, "api-1 asks", asked("api-1")).await;
    let key_of = |t: &str| {
        events(&h.runs, &run)
            .into_iter()
            .find(|e| e.kind.as_str() == "question.asked" && e.subtask.as_deref() == Some(t))
            .unwrap()
            .data
            .unwrap()["key"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (mine, theirs) = (key_of("api"), key_of("api-1"));

    let (text, err) = tool(&h.runs, &run, "lead", "reply", json!({ "subtask": "api", "text": "用 A 方案" })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "api succeeds", succeeded("api")).await;
    let evs = events(&h.runs, &run);
    let answered: Vec<String> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "question.answered")
        .map(|e| e.data.as_ref().unwrap()["key"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(answered, vec![mine], "the reply to api answers api's question");
    assert!(
        !evs.iter()
            .any(|e| e.kind.as_str() == "decision.withdrawn" && e.data.as_ref().unwrap()["key"] == theirs.as_str()),
        "api ending leaves api-1's question"
    );
    assert!(h.runs.run(&run).unwrap().hub.st.lock().unwrap().pending.contains_key(&theirs));

    let (text, err) = tool(&h.runs, &run, "lead", "reply", json!({ "subtask": "api-1", "text": "用 B 方案" })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "api-1 succeeds", succeeded("api-1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask may be called `lead`: its session and the lead's are different sessions, so the subtask
/// ending leaves the lead's session open, and a message to the lead still reaches the lead.
#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_called_lead_is_not_the_lead() {
    let h = harness("owners-lead", &[("lead", false), ("m1", true)], json!({ "lead": ["ok"] }));
    let run = start(&h, json!([subtask("lead", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "the subtask called lead succeeds", succeeded("lead")).await;
    let r = h.runs.run(&run).unwrap();
    {
        let st = r.hub.st.lock().unwrap();
        assert!(
            st.sessions.get(&SessionKey::Lead).is_some_and(|s| s.member == "lead"),
            "the lead's session is still open"
        );
    }
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "负责人请看一下" }));
    wait_until(&h.runs, &run, "the message reaches the lead's session", |e| {
        e.iter().any(|e| e.kind.as_str() == "message.routed" && e.to.as_deref() == Some("lead") && e.subtask.is_none())
    })
    .await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
