//! The lead's goal session end to end: orchestrating through the board, resuming with it,
//! questions it leaves behind, board pushes into its turn, and a goal that does not settle or a
//! lead that falls silent.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;

/// Goal mode end to end: the lead (a fake Codex) gets the collaboration text and `/goal`; it orchestrates
/// through the board tools, which validate before anything runs; collaborators report back
/// on the board, a question goes to the lead and its answer back into the session; the run
/// is delivered once the lead is done, with the lead's summary.
#[tokio::test(flavor = "multi_thread")]
async fn goal_mode_orchestrates_through_the_board() {
    let h = harness(
        "goal",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["ask", "ok"] }),
    );
    let run = h
        .app
        .runs
        .create_run(NewRun { goal: "写一份笔记".into(), team: "ws".into(), ..Default::default() })
        .await
        .unwrap();
    let calls = h.dir.join("fake/calls.log");
    for _ in 0..100 {
        if h.calls().contains("goal 写一份笔记") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let log = std::fs::read_to_string(&calls).unwrap_or_else(|_| {
        panic!(
            "the lead got nothing: {:#?}",
            events(&h.app, &run).iter().map(|e| format!("{} {}", e.kind, e.text)).collect::<Vec<_>>()
        )
    });
    assert!(
        log.contains("collaboration ok") && log.contains("goal 写一份笔记"),
        "collaboration text, then /goal: {log}"
    );
    let evs = events(&h.app, &run);
    assert!(
        evs.iter().any(|e| {
            e.kind.as_str() == "session.prompt"
                && e.to.as_deref() == Some("lead")
                && e.data.as_ref().is_some_and(|d| d["channel"] == "collaboration" && d["via"] == "system")
        }),
        "the collaboration text goes in the system layer"
    );
    assert!(evs.iter().any(|e| {
        e.kind.as_str() == "session.prompt"
            && e.to.as_deref() == Some("lead")
            && e.data.as_ref().is_some_and(|d| d["channel"] == "goal")
    }));

    // The board's MCP surface, and its token.
    let secret = h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().mcp_token.clone();
    let (lead, t1) = (SessionKey::Lead, SessionKey::Subtask("T1".into()));
    let token = session_token(&secret, &lead);
    let member_token = session_token(&secret, &t1);
    let tools = h
        .app
        .mcp(LogOwner::Run, &run, &token, &lead, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .await
        .unwrap()
        .unwrap();
    // The board's nine, the team memory's two (`forget` is a consolidation's) and the artifacts' four.
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 15);
    // The server's instructions name the lead's tools, one line each; how each is used is in its
    // own description.
    let init = h
        .app
        .mcp(
            LogOwner::Run,
            &run,
            &token,
            &lead,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize", "params": {} }),
        )
        .await
        .unwrap()
        .unwrap();
    let say = init["result"]["instructions"].as_str().unwrap_or_default();
    assert!(init["result"]["serverInfo"]["name"] == "janus", "{init}");
    assert!(
        say.contains("- orchestrate：") && say.contains("- recall、remember：") && !say.contains("submit"),
        "{say}"
    );
    let member = h
        .app
        .mcp(LogOwner::Run, &run, &member_token, &t1, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .await
        .unwrap()
        .unwrap();
    let names: Vec<&str> =
        member["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    let artifacts = ["publish_artifact", "edit_artifact", "list_artifacts", "read_artifact"];
    assert_eq!(names, [&["board_post", "board", "submit", "ask", "recall", "remember"][..], &artifacts].concat());
    // Posting progress is a collaborator's: the lead has no subtask to post for.
    let (text, err) = tool(&h.app, &run, "lead", "board_post", json!({ "text": "x" })).await;
    assert!(err && text.contains("没有这个工具"), "{text}");
    assert!(
        h.app
            .mcp(LogOwner::Run, &run, "wrong", &lead, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
            .await
            .is_err()
    );
    // A collaborator's URL renamed to the lead, or to another subtask, is refused.
    assert!(
        h.app
            .mcp(
                LogOwner::Run,
                &run,
                &member_token,
                &lead,
                json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })
            )
            .await
            .is_err()
    );
    assert!(
        h.app
            .mcp(
                LogOwner::Run,
                &run,
                &member_token,
                &SessionKey::Subtask("T2".into()),
                json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })
            )
            .await
            .is_err()
    );
    // The lead's own URL with the owner changed to a Solo's is refused.
    assert!(
        h.app
            .mcp(LogOwner::Solo, &run, &token, &lead, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
            .await
            .is_err()
    );
    assert!(
        h.app
            .mcp(LogOwner::Run, &run, &secret, &lead, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
            .await
            .is_err()
    );
    assert!(
        h.app
            .mcp(LogOwner::Run, &run, &token, &lead, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .await
            .unwrap()
            .is_none()
    );

    // Validation first: every problem at once, and nothing starts.
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [
        { "id": "T1", "title": "写笔记", "description": "写", "member": "nobody" },
        { "id": "T2", "title": "定名", "description": "定", "member": "m2", "deps": ["T9"] },
        { "id": "T3", "title": "查", "description": "查", "member": "m1" }] }),
    )
    .await;
    assert!(err && text.contains("nobody") && text.contains("T9") && text.contains("子任务 T3：缺少 accept"), "{text}");
    assert!(h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().subtasks.is_empty());

    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [
        { "id": "T1", "title": "写笔记", "description": "在 notes.md 写笔记", "member": "m1", "accept": ["notes.md 里有笔记"] },
        { "id": "T2", "title": "定名", "description": "给笔记定个名字", "member": "m2", "deps": ["T1"], "accept": ["给出一个名字"] }] })).await;
    assert!(!err, "{text}");
    let evs = events(&h.app, &run);
    assert!(evs.iter().any(|e| {
        e.kind.as_str() == "tool.started" && e.data.as_ref().is_some_and(|d| d["tool"] == "janus.orchestrate")
    }));
    assert!(evs.iter().any(|e| {
        e.kind.as_str() == "tool.completed"
            && e.data.as_ref().is_some_and(|d| d["tool"] == "janus.orchestrate" && d["status"] == "completed")
    }));
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [{ "id": "T1", "title": "x", "description": "x", "member": "m1" }] }),
    )
    .await;
    assert!(err && text.contains("重复"), "ids stay unique across orchestrations: {text}");

    // A collaborator writes back while it works.
    let (text, err) =
        tool(&h.app, &run, "T1", "board_post", json!({ "kind": "progress", "text": "笔记写了一半" })).await;
    assert!(!err, "{text}");
    let evs = events(&h.app, &run);
    assert!(evs.iter().any(|e| {
        e.kind.as_str() == "tool.started"
            && e.subtask.as_deref() == Some("T1")
            && e.data.as_ref().is_some_and(|d| d["tool"] == "janus.board_post")
    }));
    assert!(evs.iter().any(|e| {
        e.kind.as_str() == "tool.completed"
            && e.subtask.as_deref() == Some("T1")
            && e.data.as_ref().is_some_and(|d| d["tool"] == "janus.board_post" && d["status"] == "completed")
    }));
    let (_, err) = tool(&h.app, &run, "T1", "orchestrate", json!({ "subtasks": [] })).await;
    assert!(err, "collaborators cannot orchestrate");

    // The lead reads the board until the question arrives, answers it, and reads on.
    let mut board = String::new();
    let mut answered = false;
    for _ in 0..60 {
        let (text, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 2 })).await;
        board.push_str(&text);
        board.push('\n');
        if !answered && board.contains("[提问] T2") {
            let (text, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T2", "text": "alpha" })).await;
            assert!(!err && text.contains("已回答"), "{text}");
            answered = true;
        }
        if board.contains("[完成] T2") {
            break;
        }
    }
    assert!(board.contains("[进展] T1") && board.contains("[完成] T1"), "{board}");
    assert!(board.contains("按回答 alpha 完成"), "the answer went back into T2's session: {board}");
    let evs = events(&h.app, &run);
    assert!(
        evs.iter().any(|e| {
            e.kind.as_str() == "tool.started" && e.data.as_ref().is_some_and(|d| d["tool"] == "janus.wait")
        })
    );
    assert!(evs.iter().any(|e| {
        e.kind.as_str() == "tool.completed"
            && e.data.as_ref().is_some_and(|d| d["tool"] == "janus.wait" && d["status"] == "completed")
    }));
    assert!(!has(&evs, "question.escalated"), "questions go to the lead, not the person");
    assert!(has(&evs, "orchestration.rejected") && has(&evs, "orchestration.accepted") && has(&evs, "board.posted"));
    assert!(!has(&evs, "run.delivered"), "not before the lead is done");

    // The lead finishes; the run is delivered with its summary.
    release(&h, "lead-go", "目标已完成：笔记写好了");
    wait_delivered(&h.app, &run).await;
    let evs = events(&h.app, &run);
    let delivered = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap();
    assert!(delivered.data.as_ref().unwrap()["summary"].as_str().unwrap().contains("笔记写好了"));
    let cwd = PathBuf::from(
        serde_json::to_value(h.app.k.db.record(&run).unwrap().unwrap()).unwrap()["workdir"].as_str().unwrap(),
    );
    assert_eq!(std::fs::read_to_string(cwd.join("notes.md")).unwrap(), "T1\n");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead can end its goal while a collaborator still waits on a question; nobody reads
/// the board any more, so the question goes to the person and the run still finishes.
#[tokio::test(flavor = "multi_thread")]
async fn questions_left_by_the_lead_go_to_the_person() {
    let h = harness("goal-left", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
    let run = h
        .app
        .runs
        .create_run(NewRun { goal: "定个名字".into(), team: "ws".into(), ..Default::default() })
        .await
        .unwrap();
    for _ in 0..100 {
        if h.app.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().mcp_token.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [{ "id": "T1", "title": "定名", "description": "定个名字", "member": "m1", "accept": ["给出一个名字"] }] })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "question", |e| has(e, "question.asked")).await;
    assert!(!has(&events(&h.app, &run), "question.escalated"), "the lead answers while it is there");

    release(&h, "lead-go", "目标已完成");
    wait_until(&h.app, &run, "escalation", |e| has(e, "question.escalated")).await;
    let evs = events(&h.app, &run);
    assert!(!has(&evs, "run.delivered"), "the run waits for the answer");
    let key = evs.iter().find(|e| e.kind.as_str() == "question.asked").unwrap().data.as_ref().unwrap()["key"].clone();
    act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "T1", "answer": "beta" }));
    wait_delivered(&h.app, &run).await;
    let evs = events(&h.app, &run);
    assert_eq!(evs.iter().filter(|e| e.kind.as_str() == "question.escalated").count(), 1);
    assert!(
        evs.iter().any(|e| e.kind.as_str() == "result.submitted" && e.text.contains("beta")),
        "the answer reached T1"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Goal mode survives a restart: the board's subtasks come back as they were, and the lead's own
/// session is loaded again, so it keeps everything it did. It is not given the goal again; it is
/// told where the board stands now (a subtask it had sent back and that was at work when Janus
/// stopped) and gets the message the person left meanwhile. Then it builds on the board it found.
#[tokio::test(flavor = "multi_thread")]
async fn goal_mode_resumes_the_leads_own_session() {
    let h = harness("goal-resume", &[("lead", false), ("m1", true)], json!({ "T1": ["ok", "hold:t1-go"] }));
    // Left over from earlier work: not this run's change.
    std::fs::write(h.repo.join("leftover.txt"), "old\n").unwrap();
    let run = h
        .app
        .runs
        .create_run(NewRun { goal: "两步完成".into(), team: "ws".into(), ..Default::default() })
        .await
        .unwrap();
    let calls = h.dir.join("fake/calls.log");
    let logged = |needle: &'static str| {
        let calls = calls.clone();
        async move {
            for _ in 0..100 {
                let log = std::fs::read_to_string(&calls).unwrap_or_default();
                if let Some(line) = log.lines().find(|l| l.contains(needle)) {
                    return line.to_string();
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            panic!("not logged: {needle}");
        }
    };
    logged("goal 两步完成").await;
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [{ "id": "T1", "title": "第一步", "description": "做第一步", "member": "m1", "accept": ["第一步完成"] }] })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    assert!(
        !events(&h.app, &run).iter().any(|e| e.kind.as_str() == "output.created" && e.text.contains("T1-a1.diff")),
        "T1 changed nothing"
    );
    let lead_sid = events(&h.app, &run)
        .iter()
        .find_map(|e| (e.actor == "lead").then(|| e.data.as_ref()?["session"].as_str().map(str::to_owned)).flatten())
        .unwrap();
    // The lead sends T1 back, and the person leaves it a message while it works.
    let (text, err) =
        tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T1", "session": "new", "note": "按新要求再做一遍" }))
            .await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 again", |e| {
        e.iter()
            .any(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1") && e.attempt == Some(2))
    })
    .await;
    // At work: stopped before it read the prompt, its agent would not know the session's subtask.
    wait_logged(&h, "T1 hold:t1-go").await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "先别急着交付" }));

    // The process goes away while the lead and T1 are still working.
    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.runs.recover().unwrap();
    app2.runs.resume_run(&run).await.unwrap();
    let evs = events(&app2, &run);
    let recovered = evs.iter().rev().find(|e| e.kind.as_str() == "run.recovered").unwrap();
    assert_eq!(recovered.data.as_ref().unwrap()["subtasks"][0]["status"], "pending");

    // Its own session, loaded with the layer it had: no new collaboration text, no second /goal.
    let resumed = logged("lead resumed").await;
    assert!(resumed.starts_with(&format!("lead resumed {lead_sid} ")), "{resumed}");
    for told in [
        "T1 (m1): 第一步",
        "你用 janus.retry 把它发回返工（session=new）；你的说明：按新要求再做一遍",
        "Janus 停下时它正在工作，会打开自己原来的会话接着做",
        "之前一次尝试的结果：T1 完成",
        "用户补充的信息",
        "先别急着交付",
    ] {
        assert!(resumed.contains(told), "{told}: {resumed}");
    }
    let log = h.calls();
    assert!(log.contains(&format!("load {lead_sid}")), "{log}");
    // Loaded with the very layer it opened with: nothing new is put in.
    let layer = |how: &str| {
        let head = format!("layer {how} {lead_sid} ");
        log.lines().find_map(|l| l.strip_prefix(head.as_str())).map(str::to_owned)
    };
    assert_eq!(layer("load"), layer("new"));
    assert!(!log.contains("collaboration ok resumed"), "{log}");
    assert_eq!(log.matches("goal 两步完成").count(), 1, "the goal is not set again: {log}");
    let evs = events(&app2, &run);
    let restart = evs.iter().rposition(|e| e.kind.as_str() == "run.recovered").unwrap();
    let after = &evs[restart..];
    assert!(after.iter().any(|e| e.kind.as_str() == "session.prompt"
        && e.data.as_ref().is_some_and(|d| d["channel"] == "resume" && d["session"] == lead_sid.as_str())));
    assert!(!after.iter().any(|e| e.kind.as_str() == "session.prompt"
        && e.data.as_ref().is_some_and(|d| d["channel"] == "collaboration" || d["channel"] == "goal")));
    assert!(after.iter().any(|e| e.kind.as_str() == "member.status" && e.text.contains("恢复了原来的会话")));

    // It builds on the board it found.
    std::fs::write(h.dir.join("fake/t1-go"), "").unwrap();
    wait_until(&app2, &run, "T1 done again", |e| {
        e.iter().filter(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).count() == 2
    })
    .await;
    let (text, err) = tool(&app2, &run, "lead", "orchestrate", json!({ "subtasks": [{ "id": "T2", "title": "第二步", "description": "做第二步", "member": "m1", "deps": ["T1"], "accept": ["第二步完成"] }] })).await;
    assert!(!err, "{text}");
    wait_until(&app2, &run, "T2", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    let (board, _) = tool(&app2, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[完成] T2"), "only what is new: {board}");
    release(&h, "lead-go", "两步都完成了");
    wait_delivered(&app2, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// When the lead's agent cannot load its old session, a new one starts with the goal again and a
/// collaboration text that says it is new: where each subtask stands, and the conversation so far.
#[tokio::test(flavor = "multi_thread")]
async fn goal_mode_resumes_in_a_new_session_when_the_lead_cannot_load() {
    let h = harness("goal-resume-new", &[("lead", false), ("m1", true)], json!({}));
    let run = h
        .app
        .runs
        .create_run(NewRun { goal: "两步完成".into(), team: "ws".into(), ..Default::default() })
        .await
        .unwrap();
    let calls = h.dir.join("fake/calls.log");
    let lead_started = |n: usize| {
        let calls = calls.clone();
        async move {
            for _ in 0..100 {
                if std::fs::read_to_string(&calls).unwrap_or_default().matches("goal 两步完成").count() >= n {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            panic!("lead did not start");
        }
    };
    lead_started(1).await;
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [{ "id": "T1", "title": "第一步", "description": "做第一步", "member": "m1", "accept": ["第一步完成"] }] })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;

    stop(&h.app).await;
    std::fs::write(h.dir.join("fake/no-load"), "").unwrap();
    let app2 = served_app(&h.dir, |_| {});
    app2.runs.recover().unwrap();
    app2.runs.resume_run(&run).await.unwrap();
    lead_started(2).await;
    assert!(h.calls().contains("collaboration ok resumed"), "the lead is told it continues");
    let evs = events(&app2, &run);
    let restart = evs.iter().rposition(|e| e.kind.as_str() == "run.recovered").unwrap();
    let brief = evs[restart..]
        .iter()
        .find(|e| {
            e.kind.as_str() == "session.prompt" && e.data.as_ref().is_some_and(|d| d["channel"] == "collaboration")
        })
        .and_then(|e| e.data.as_ref()?["prompt"].as_str().map(str::to_owned))
        .unwrap();
    assert!(brief.contains("这是一个新会话"), "{brief}");
    assert!(brief.contains("- T1 (m1): 第一步 · 已完成：T1 完成"), "{brief}");
    assert!(brief.contains("你和用户最近的对话"), "{brief}");
    assert!(evs[restart..].iter().any(|e| e.kind.as_str() == "member.status" && e.text.contains("新开会话")));
    // An app update waits for it: its lead is at work.
    assert_eq!(app2.at_work(), vec![run.clone()]);

    release(&h, "lead-go", "两步都完成了");
    wait_delivered(&app2, &run).await;
    // Delivered, its lead waiting for the person: nothing an update would cut off.
    for _ in 0..50 {
        if app2.at_work().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(app2.at_work().is_empty(), "{:?}", app2.at_work());
    assert!(app2.runs.run(&run).is_some(), "its session is still open");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead whose agent takes steering hears about a collaborator's question while it works,
/// without calling `wait`: one board push steered into its turn, recorded in its session and
/// counted as seen. A message the person steers in is marked delivered once the agent says it
/// applied it.
#[tokio::test(flavor = "multi_thread")]
async fn board_events_are_pushed_into_a_steerable_lead() {
    let h = harness("push", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    for _ in 0..100 {
        let log = h.calls();
        if log.contains("steer [Janus 看板推送]") && log.contains("[提问] T1") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let log = h.calls();
    assert!(log.contains("steer [Janus 看板推送]") && log.contains("[提问] T1"), "{log}");
    let evs = events(&h.app, &run);
    assert!(evs.iter().any(|e| e.kind.as_str() == "session.prompt"
        && e.to.as_deref() == Some("lead")
        && e.data.as_ref().is_some_and(|d| d["channel"] == "board")));
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(!board.contains("[提问]"), "a pushed entry does not come again: {board}");

    // The person steers into the lead's turn: routed at once, delivered when applied.
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "先处理 T1 的提问" }));
    let id = events(&h.app, &run).into_iter().rev().find(|e| e.kind.as_str() == "user.message").unwrap().data.unwrap()
        ["id"]
        .as_str()
        .unwrap()
        .to_string();
    let with = |e: &Event, kind: &str| {
        e.kind == kind
            && e.data.as_ref().is_some_and(|d| {
                d["id"] == id.as_str() || d["ids"].as_array().is_some_and(|ids| ids.iter().any(|v| v == id.as_str()))
            })
    };
    wait_until(&h.app, &run, "steered and applied", |e| {
        e.iter().any(|e| with(e, "message.routed") && e.data.as_ref().unwrap()["delivery"] == "steer")
            && e.iter().any(|e| with(e, "message.delivered") && e.data.as_ref().unwrap()["applied"] == true)
    })
    .await;

    let (text, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T1", "text": "alpha" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead whose goal never settles by itself (Claude Code whose own check does not run) is
/// asked once its session goes quiet; it confirms, Janus clears the goal, and the run delivers
/// with the lead's summary.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_that_never_settles_is_confirmed_with_the_lead() {
    let h = harness_with("goalsettle", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.goal_settle = Duration::from_secs(1)
    });
    std::fs::write(h.dir.join("fake/goal-sticky"), "").unwrap();
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    wait_until(&h.app, &run, "goal active", |e| {
        e.iter().any(|e| e.kind.as_str() == "goal.status" && e.data.as_ref().unwrap()["status"] == "active")
    })
    .await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let calls = h.calls();
    assert!(calls.contains("goal check") && calls.contains("goal clear"), "{calls}");
    let evs = events(&h.app, &run);
    assert!(
        evs.iter().any(|e| e.kind.as_str() == "session.prompt" && e.data.as_ref().unwrap()["channel"] == "goal_check")
    );
    let delivered = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap();
    assert!(
        !delivered.data.as_ref().unwrap().to_string().contains("GOAL_DONE"),
        "the marker is not part of the summary: {}",
        delivered.data.as_ref().unwrap()
    );
    assert!(delivered.data.as_ref().unwrap()["summary"].as_str().unwrap().starts_with("目标已完成"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead that shows no sign of work is reported to the person, once, and the report is
/// withdrawn when it moves again.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_lead_is_reported_to_the_person() {
    let h = harness_with("leadstall", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.stall_after = Duration::from_secs(1)
    });
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    let stalls = |e: &[Event], resolved: bool| {
        e.iter()
            .filter(|e| {
                e.kind.as_str() == "lead.stalled"
                    && e.to.as_deref() == Some("user")
                    && (e.data.as_ref().unwrap()["resolved"] == true) == resolved
            })
            .count()
    };
    wait_until(&h.app, &run, "lead stall", |e| stalls(e, false) > 0).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(stalls(&events(&h.app, &run), false), 1, "one report per quiet spell");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    assert_eq!(stalls(&events(&h.app, &run), true), 1, "withdrawn once the lead moves");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead whose agent dies in the middle of its goal goes back into its own session after a pause,
/// told what broke it off and where the board stands, and carries the goal to delivery.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_breaks_off_goes_back_into_its_session() {
    let h = harness_with("lead-reopen", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.runs.retry_after = Duration::from_millis(300)
    });
    std::fs::write(h.dir.join("fake/lead-exit"), "").unwrap();
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    wait_until(&h.app, &run, "the lead reopened", |e| has(e, "lead.failed")).await;
    for _ in 0..100 {
        if h.calls().contains("lead resumed") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let log = h.calls();
    let failed = events(&h.app, &run).into_iter().find(|e| e.kind == "lead.failed").unwrap();
    assert_eq!(failed.data.as_ref().unwrap()["next"], "reopen");
    let sid = events(&h.app, &run)
        .iter()
        .find_map(|e| (e.actor == "lead").then(|| e.data.as_ref()?["session"].as_str().map(str::to_owned)).flatten())
        .unwrap();
    assert!(log.contains(&format!("load {sid}")), "the lead's own session is loaded again: {log}");
    let resumed = log.lines().find(|l| l.starts_with("lead resumed")).unwrap();
    assert!(resumed.contains("你推进这个目标时会话中断了") && resumed.contains("协作者一直在工作"), "{resumed}");
    assert_eq!(log.matches("goal 测试").count(), 1, "the goal is not given again");
    finish_lead(&h);
    wait_until(&h.app, &run, "delivered", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead that breaks off again without having done anything since it was reopened is not
/// reopened forever, nor does the run fail: Janus pauses it and tells the person why. Once they
/// continue it, the lead goes back into its own session and delivers. An agent that refuses
/// `/goal` still stops the run.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_keeps_breaking_off_pauses_the_run() {
    let h = harness_with("lead-dies", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.runs.retry_after = Duration::from_millis(300)
    });
    std::fs::write(h.dir.join("fake/lead-dies"), "").unwrap();
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    wait_until(&h.app, &run, "the run paused", |e| has(e, "run.paused")).await;
    let evs = events(&h.app, &run);
    let next: Vec<String> = evs
        .iter()
        .filter(|e| e.kind == "lead.failed")
        .map(|e| e.data.as_ref().unwrap()["next"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(next, ["reopen", "pause"]);
    let paused = evs.iter().find(|e| e.kind == "run.paused").unwrap();
    assert_eq!((paused.actor.as_str(), paused.to.as_deref()), ("janus", Some("user")));
    let d = paused.data.as_ref().unwrap();
    assert_eq!((d["reason"].as_str(), d["member"].as_str()), (Some("no_progress"), Some("lead")));
    assert!(!has(&evs, "run.failed"), "the run does not fail");
    assert_eq!(status(&h.app, &run), "running");
    // The person hears why, in the inbox and above the run card, with 「继续」.
    let inbox = h.app.inbox(Lang::Zh, now_ms()).unwrap();
    let entry = inbox.pending.iter().find(|e| e.run == run && e.kind.as_str() == "run_paused").unwrap();
    assert!(entry.title.contains("负责人重新打开会话后还是断了"), "{}", entry.title);
    let view = h.app.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
    let note = view.pause_note.as_ref().expect("a pause note");
    assert_eq!(note.actions[0].label, "继续");
    // Dealt with: the lead goes back into its own session.
    std::fs::remove_file(h.dir.join("fake/lead-dies")).unwrap();
    act(&h, &run, json!({ "type": "resume" }));
    assert!(settle(&h.app, Duration::from_secs(30), || h.calls().contains("lead resumed")).await, "{}", h.calls());
    let sid = events(&h.app, &run)
        .iter()
        .find_map(|e| (e.actor == "lead").then(|| e.data.as_ref()?["session"].as_str().map(str::to_owned)).flatten())
        .unwrap();
    assert!(h.calls().contains(&format!("load {sid}")), "back into the lead's own session");
    assert!(!h.app.inbox(Lang::Zh, now_ms()).unwrap().pending.iter().any(|e| e.kind.as_str() == "run_paused"));
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead that only thinks before breaking off again, the same way every time, is reopened a few
/// times and then the run pauses for the person, instead of reopening it forever.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_only_thinks_before_breaking_off_pauses_the_run() {
    let h = harness_with("lead-thinks-dies", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.runs.retry_after = Duration::from_millis(200)
    });
    std::fs::write(h.dir.join("fake/lead-thinks-dies"), "").unwrap();
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    wait_until(&h.app, &run, "the run paused", |e| has(e, "run.paused")).await;
    let evs = events(&h.app, &run);
    let failed: Vec<&Event> = evs.iter().filter(|e| e.kind == "lead.failed").collect();
    let next: Vec<&str> = failed.iter().map(|e| e.data.as_ref().unwrap()["next"].as_str().unwrap()).collect();
    // Broken off on its goal, then three reopens that only thought.
    assert_eq!(next, ["reopen", "reopen", "reopen", "pause"]);
    assert!(failed[3].text.contains("连续 3 次只思考"), "{}", failed[3].text);
    assert!(evs.iter().filter(|e| e.kind == "member.thought" && e.actor == "lead").count() >= 4);
    assert_eq!(status(&h.app, &run), "running");
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead whose agent turns `/goal` away is not reopened: the run fails and waits for the person.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_refuses_the_goal_stops() {
    let h = harness("lead-refuses", &[("lead", false), ("m1", true)], json!({}));
    std::fs::write(h.dir.join("fake/goal-refuse"), "").unwrap();
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    wait_status(&h.app, &run, "failed").await;
    let evs = events(&h.app, &run);
    let failed = evs.iter().find(|e| e.kind == "lead.failed").unwrap();
    assert_eq!(failed.data.as_ref().unwrap()["next"], "stop");
    assert!(!has(&evs, "run.paused"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A round after delivery is watched like the goal: a lead that goes quiet in it is reported to the
/// person even though no subtask runs (TA-09).
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_silent_in_a_round_after_delivery_is_reported() {
    let h = harness_with(
        "leadstall-round",
        &[("lead", false), ("m1", true)],
        json!({ "unknown": ["hold:round-go"] }),
        |c| c.sessions.stall_after = Duration::from_secs(1),
    );
    finish_lead(&h);
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    wait_delivered(&h.app, &run).await;
    let stalls = |e: &[Event]| {
        e.iter().filter(|e| e.kind.as_str() == "lead.stalled" && e.data.as_ref().unwrap()["resolved"] != true).count()
    };
    let before = stalls(&events(&h.app, &run));
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再做一件事" }));
    wait_until(&h.app, &run, "a stall in the round", |e| stalls(e) > before).await;
    std::fs::write(h.dir.join("fake/round-go"), "").unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead whose last reply already was its report confirms with the marker alone: the delivery
/// keeps that report, not the bare marker (TA-05).
#[tokio::test(flavor = "multi_thread")]
async fn a_bare_confirmation_keeps_the_report_before_it() {
    let h = harness_with("goalsettle-bare", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.goal_settle = Duration::from_secs(1)
    });
    std::fs::write(h.dir.join("fake/goal-sticky"), "").unwrap();
    std::fs::write(h.dir.join("fake/goal-check-bare"), "").unwrap();
    release(&h, "lead-go", "## 结论\n目标已完成，报告在这里");
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    wait_delivered(&h.app, &run).await;
    let evs = events(&h.app, &run);
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert_eq!(d["headline"], "目标已完成，报告在这里", "{d}");
    assert!(!d.to_string().contains("GOAL_DONE"), "{d}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead whose `/goal` is a command that returns at once (OpenCode) is told to carry on: that
/// turn holds the goal's work, and the run delivers once the goal is reported complete, without
/// asking whether it is done.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_command_is_carried_on_in_a_turn_of_its_own() {
    let h = harness_with("goal-command", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.goal_settle = Duration::from_secs(1)
    });
    let mut agent = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["kind"] = json!("opencode");
    h.app.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    std::fs::write(h.dir.join("fake/goal-command"), "").unwrap();
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    wait_until(&h.app, &run, "carried on", |e| {
        e.iter().any(|e| e.kind.as_str() == "session.prompt" && e.data.as_ref().unwrap()["channel"] == "followup")
    })
    .await;
    // Longer than the settle wait: a turn that holds the goal's work is never asked about.
    tokio::time::sleep(Duration::from_secs(2)).await;
    release(&h, "lead-go", "目标已完成：按命令推进");
    wait_delivered(&h.app, &run).await;
    let calls = h.calls();
    assert!(calls.contains("goal command") && calls.contains("carry on"), "{calls}");
    assert!(!calls.contains("goal check"), "{calls}");
    let evs = events(&h.app, &run);
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert!(
        d["summary"].as_str().unwrap_or_default().contains("按命令推进")
            || d["headline"].as_str().unwrap_or_default().contains("按命令推进"),
        "{d}"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A collaborator's question that came in while the lead's session was away (broken off, the run
/// paused until the person continues it) still reaches the lead once it is back: the board is not
/// skipped to the latest event when it reopens.
#[tokio::test(flavor = "multi_thread")]
async fn a_reopened_lead_reads_what_came_in_while_it_was_away() {
    let h = harness_with("lead-away-question", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }), |c| {
        c.runs.retry_after = Duration::from_millis(300)
    });
    std::fs::write(h.dir.join("fake/lead-dies"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 asked and the run paused", |e| {
        subtask_event(e, "question.asked", "T1") && has(e, "run.paused")
    })
    .await;
    std::fs::remove_file(h.dir.join("fake/lead-dies")).unwrap();
    act(&h, &run, json!({ "type": "resume" }));
    assert!(settle(&h.app, Duration::from_secs(30), || h.calls().contains("lead resumed")).await, "{}", h.calls());
    let resumed = h.calls().lines().find(|l| l.starts_with("lead resumed")).unwrap().to_string();
    assert!(resumed.contains("下一次 wait"), "{resumed}");
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[提问]") && board.contains("T1"), "the question waits for the lead: {board}");
    let (text, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T1", "text": "用方案A" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What came in after the lead last read the board, before Janus restarted, reaches it after the
/// restart: where it read to is kept with the run, and what it read before stays read.
#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_lead_reads_from_where_it_left_the_board() {
    let h = harness_with(
        "lead-read-restart",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["ok"], "T2": ["fail", "work-fail"] }),
        |c| c.runs.retry_after = Duration::from_millis(300),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("T1"), "{board}");
    // Read up to here. T2 then fails for good, and Janus stops before the lead reads again.
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m2", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.runs.recover().unwrap();
    app2.runs.resume_run(&run).await.unwrap();
    let (board, _) = tool(&app2, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[失败]") && board.contains("T2"), "what came in before the restart: {board}");
    assert!(!board.contains("T1「"), "what the lead read before stays read: {board}");
    app2.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A new goal set while the lead's session is away (the run paused after it broke off) goes to it
/// once it is back as its own `/goal`, alone: after the resume prompt in its own session, or as
/// the new session's goal. It is never words in the resume prompt or in the collaboration text.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_set_while_the_lead_is_away_goes_in_as_its_goal_command() {
    for load in [true, false] {
        let name = if load { "lead-away-goal-load" } else { "lead-away-goal-new" };
        let h = harness_with(name, &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }), |c| {
            c.runs.retry_after = Duration::from_millis(300)
        });
        if !load {
            std::fs::write(h.dir.join("fake/no-load"), "").unwrap();
        }
        std::fs::write(h.dir.join("fake/lead-dies"), "").unwrap();
        let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
        wait_until(&h.app, &run, "the run paused", |e| has(e, "run.paused")).await;
        // The last goal replaces an earlier one.
        act(&h, &run, json!({ "type": "goal", "text": "先做乘法" }));
        act(&h, &run, json!({ "type": "goal", "text": "只加除法" }));
        std::fs::remove_file(h.dir.join("fake/lead-dies")).unwrap();
        act(&h, &run, json!({ "type": "resume" }));
        let given = settle(&h.app, Duration::from_secs(30), || h.calls().lines().any(|l| l == "goal 只加除法")).await;
        let prompts: Vec<String> = events(&h.app, &run)
            .iter()
            .filter(|e| e.kind.as_str() == "session.prompt" && e.to.as_deref() == Some("lead"))
            .map(|e| e.data.as_ref().unwrap()["prompt"].to_string())
            .collect();
        assert!(given, "the new goal as the agent's own /goal (load: {load}): {prompts:#?}");
        let log = h.calls();
        assert!(!log.lines().any(|l| l.starts_with("lead resumed") && l.contains("/goal")), "{log}");
        assert!(!log.contains("先做乘法"), "{log}");
        // Only the goal prompt itself carries it.
        for e in events(&h.app, &run).iter().filter(|e| e.kind.as_str() == "session.prompt") {
            let d = e.data.as_ref().unwrap();
            if d["prompt"].as_str().unwrap_or_default().contains("/goal ") && d["channel"] != "goal" {
                panic!("a goal inside other words: {d}");
            }
            if d["prompt"].as_str().unwrap_or_default().contains("/goal 只加除法") {
                assert_eq!(d["channel"], "goal", "{d}");
            }
        }
        finish_lead(&h);
        wait_delivered(&h.app, &run).await;
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// A lead that comes back in a new session after a restart pursues the goal the person set last,
/// not the one the run started with.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_session_pursues_the_goal_set_last() {
    let h = harness("lead-goal-new-session", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    assert!(settle(&h.app, Duration::from_secs(30), || h.calls().contains("goal 测试")).await, "{}", h.calls());
    act(&h, &run, json!({ "type": "goal", "text": "只加除法" }));
    let given = || h.calls().lines().filter(|l| *l == "goal 只加除法").count();
    assert!(settle(&h.app, Duration::from_secs(30), || given() == 1).await, "{}", h.calls());
    stop(&h.app).await;
    std::fs::write(h.dir.join("fake/no-load"), "").unwrap();
    let app2 = served_app(&h.dir, |_| {});
    app2.runs.recover().unwrap();
    app2.runs.resume_run(&run).await.unwrap();
    assert!(settle(&app2, Duration::from_secs(30), || given() == 2).await, "{}", h.calls());
    app2.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}
