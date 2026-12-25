//! Flow tests of `board` showing how a subtask is being done: to the lead and to the other
//! collaborators while it is at work, never to whoever critiques it.

use super::*;

/// The number of the first entry in `list` whose line has `text`.
fn number(list: &str, text: &str) -> i64 {
    let line =
        list.lines().find(|l| l.starts_with('#') && l.contains(text)).unwrap_or_else(|| panic!("no {text} in {list}"));
    line[1..].split(' ').next().unwrap().parse().unwrap()
}

/// Until the scripted `midway` step of `id` runs its last command, for the `n`th time.
async fn midway(h: &Harness, run: &str, id: &str, n: usize) {
    wait_until(&h.runs, run, "the build", |e| {
        e.iter()
            .filter(|e| e.kind == "tool.started" && e.subtask.as_deref() == Some(id) && e.text == "cargo build")
            .count()
            == n
    })
    .await;
}

/// The lead and another collaborator, each with the credential its session was given, see what T1
/// says and calls while it is at work, one entry in full, then only what is new, across attempts.
#[tokio::test(flavor = "multi_thread")]
async fn the_team_sees_a_subtask_at_work() {
    let h = harness(
        "activity-team",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["midway-fail:one", "midway:two"], "T2": ["hold:t2-go"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    midway(&h, &run, "T1", 1).await;
    let (peer, seat) = client_mcp_cred(&h, "T2").await;
    let asked = json!({ "subtask": "T1", "activity": true });
    let (seen, err) = call_with_cred(&h.runs, &run, &peer, &seat, "board", asked.clone()).await.unwrap();
    assert!(!err, "{seen}");
    let (list, err) = tool(&h.runs, &run, "lead", "board", asked.clone()).await;
    assert!(!err, "{list}");
    assert_eq!(seen.lines().count(), list.lines().count(), "a collaborator sees what the lead sees");
    assert!(list.starts_with("T1「") && list.contains("— 第 1 次尝试 · "), "{list}");
    assert!(
        list.contains("先想一想") && list.contains("T1 的测试都通过了。") && list.contains("发现说完了。"),
        "{list}"
    );
    assert!(list.contains("工具 [失败，退出码 101]") && list.contains("工具 [还在运行]"), "{list}");
    assert!(!list.contains("mcp.janus.board"), "Janus has its own record of those: {list}");

    let failed = number(&list, "失败");
    let (one, err) = tool(&h.runs, &run, "T2", "board", json!({ "subtask": "T1", "entry": failed })).await;
    assert!(!err && one.contains("参数：\ncargo test -p pay") && one.contains("pay::refund ... FAILED"), "{one}");
    assert!(one.contains("这里是最后 8000 字") && one.contains("工作目录里的文件"), "{one}");

    // Its number does not open it as another subtask's, and the default view is as it was.
    let (refused, err) = tool(&h.runs, &run, "lead", "board", json!({ "subtask": "T2", "entry": failed })).await;
    assert!(err && refused.contains(&format!("没有 #{failed}")), "{refused}");
    let (overview, err) = tool(&h.runs, &run, "lead", "board", json!({ "subtask": "T1" })).await;
    assert!(!err && overview.contains("验收标准") && !overview.contains("发现说完了"), "{overview}");
    // What a model that fills in every argument sends, for the whole board and for one subtask.
    for (subtask, has) in [("", "协作者："), ("T1", "验收标准")] {
        let filled = json!({ "subtask": subtask, "activity": false, "after": 0, "entry": 0 });
        let (text, err) = tool(&h.runs, &run, "lead", "board", filled).await;
        assert!(!err && text.contains(has), "{text}");
    }
    let (wrong, err) = tool(&h.runs, &run, "lead", "board", json!({ "activity": true })).await;
    assert!(err && wrong.contains("subtask"), "{wrong}");

    // The attempt fails and the next one goes on: only that is new.
    let build = number(&list, "还在运行");
    release(&h, "one", "");
    midway(&h, &run, "T1", 2).await;
    let (new, err) = tool(&h.runs, &run, "lead", "board", json!({ "subtask": "T1", "after": build })).await;
    assert!(!err && new.contains("— 第 1 次尝试 · ") && new.contains("— 第 2 次尝试 · "), "{new}");
    assert_eq!(new.matches("cargo build").count(), 2, "the one that came back and the one running: {new}");
    assert_eq!(new.matches("失败，退出码 101").count(), 1, "the first attempt's was seen: {new}");
    let (back, err) = tool(&h.runs, &run, "lead", "board", json!({ "subtask": "T1", "entry": build })).await;
    assert!(!err && back.contains("Finished"), "seen running, it opens with what came of it: {back}");
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Whoever critiques, with the very credential its session was given, has no board to see it on, and
/// what the makers said is not in its prompt either, though one's agent reported a look at the
/// board as a command. Nobody sees the critique's own activity.
#[tokio::test(flavor = "multi_thread")]
async fn a_critique_sees_nobodys_activity_and_nobody_sees_its() {
    let h = harness(
        "activity-critique",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["midway:one"], "T2": ["write:a.txt"], "C1": ["hold:c1-go"] }),
    );
    release(&h, "one", "");
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T2", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    finish_lead(&h);
    wait_until(&h.runs, &run, "C1", |e| subtask_event(e, "attempt.started", "C1")).await;

    let (token, seat) = client_mcp_cred(&h, "C1").await;
    for args in [json!({ "subtask": "T1", "activity": true }), json!({ "subtask": "T1", "entry": 1 }), json!({})] {
        let (text, err) = call_with_cred(&h.runs, &run, &token, &seat, "board", args).await.unwrap();
        assert!(err && !text.contains("T1 的"), "{text}");
    }
    assert!(
        call_with_cred(&h.runs, &run, &token, &SessionKey::Lead, "board", json!({})).await.is_err(),
        "nor as the lead"
    );
    let evs = events(&h.runs, &run);
    let prompt = evs.iter().find(|e| subtask_event(std::slice::from_ref(e), "attempt.started", "C1")).unwrap();
    let prompt = prompt.data.as_ref().unwrap()["prompt"].as_str().unwrap();
    assert!(prompt.contains("cargo test -p pay"), "the commands on record: {prompt}");
    assert!(!prompt.contains("自己说做得很好") && !prompt.contains("测试都通过了"), "{prompt}");

    let of_critique = evs.iter().rfind(|e| e.subtask.as_deref() == Some("C1")).unwrap().seq;
    for args in [json!({ "activity": true }), json!({ "after": 0 }), json!({ "entry": of_critique })] {
        let mut args = args;
        args["subtask"] = json!("C1");
        let (text, err) = tool(&h.runs, &run, "lead", "board", args).await;
        assert!(err && text.contains("C1 是挑错"), "{text}");
    }
    let (text, err) = tool(&h.runs, &run, "lead", "board", json!({ "subtask": "T1", "entry": of_critique })).await;
    assert!(err, "{text}");
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}
