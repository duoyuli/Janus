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
        .enqueue(NewGoal { goal: "写一份笔记".into(), project: "ws".into(), ..Default::default() })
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
        .runs
        .janus(&run, &token, &lead, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .await
        .unwrap()
        .unwrap();
    // The board's eleven, the project memory's two (`forget` is a consolidation's) and the artifacts' two.
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 15);
    // The server's instructions name the lead's tools, one line each; how each is used is in its
    // own description.
    let init = h
        .app
        .runs
        .janus(&run, &token, &lead, json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize", "params": {} }))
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
        .runs
        .janus(&run, &member_token, &t1, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .await
        .unwrap()
        .unwrap();
    let names: Vec<&str> =
        member["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names, ["board_post", "board", "submit", "ask", "recall", "remember"], "no artifacts");
    // Posting progress is a collaborator's: the lead has no subtask to post for.
    let (text, err) = tool(&h.app, &run, "lead", "board_post", json!({ "text": "x" })).await;
    assert!(err && text.contains("没有这个工具"), "{text}");
    assert!(
        h.app
            .runs
            .janus(&run, "wrong", &lead, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
            .await
            .is_err()
    );
    // A collaborator's URL renamed to the lead, or to another subtask, is refused.
    assert!(
        h.app
            .runs
            .janus(&run, &member_token, &lead, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
            .await
            .is_err()
    );
    assert!(
        h.app
            .runs
            .janus(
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
            .solos
            .janus(&run, &token, &lead, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
            .await
            .is_err()
    );
    assert!(
        h.app
            .runs
            .janus(&run, &secret, &lead, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
            .await
            .is_err()
    );
    assert!(
        h.app
            .runs
            .janus(&run, &token, &lead, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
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

/// When the lead's agent cannot load its old session, a new one starts with the goal again and a
/// collaboration text that says it is new: where each subtask stands, and the conversation so far.
#[tokio::test(flavor = "multi_thread")]
async fn goal_mode_resumes_in_a_new_session_when_the_lead_cannot_load() {
    let h = harness("goal-resume-new", &[("lead", false), ("m1", true)], json!({}));
    let run = h
        .app
        .runs
        .enqueue(NewGoal { goal: "两步完成".into(), project: "ws".into(), ..Default::default() })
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
    app2.recover().unwrap();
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
    assert_eq!(app2.holding.at_work(), vec![run.clone()]);

    release(&h, "lead-go", "两步都完成了");
    wait_delivered(&app2, &run).await;
    // Delivered, its lead waiting for the person: nothing an update would cut off.
    for _ in 0..50 {
        if app2.holding.at_work().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(app2.holding.at_work().is_empty(), "{:?}", app2.holding.at_work());
    assert!(app2.runs.run(&run).is_some(), "its session is still open");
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
        h.app.runs.enqueue(NewGoal { goal: "测试".into(), project: "ws".into(), ..Default::default() }).await.unwrap();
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
    let inbox = h.app.holding.inbox(Lang::Zh, now_ms()).unwrap();
    let entry = inbox.pending.iter().find(|e| e.run == run && e.kind.as_str() == "run_paused").unwrap();
    assert!(entry.title.contains("负责人重新打开会话后还是断了"), "{}", entry.title);
    let view = h.app.pages.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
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
    assert!(!h.app.holding.inbox(Lang::Zh, now_ms()).unwrap().pending.iter().any(|e| e.kind.as_str() == "run_paused"));
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead ends its turns while a collaborator is still at work: nothing asks the person at any
/// moment on the way to the delivery (the inbox, what it notifies of, the sidebar), its state says
/// it waits for the collaborator, and the person can still write to it. A later round is the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_waiting_for_a_collaborator_asks_the_person_nothing() {
    let h = harness(
        "lead-waits-collab",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "T3": ["hold:t3-go"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    // Every state the run went through, as someone reading the inbox after each event sees it.
    let asked = |app: &Arc<App>| {
        let evs = events(app, &run);
        (1..=evs.len())
            .filter(|n| {
                let view = janus_view::fold(&evs[..*n]);
                view.state.inbox.iter().any(|r| r.kind == janus_view::RequestKind::Session)
            })
            .map(|n| evs[n - 1].kind.clone())
            .collect::<Vec<_>>()
    };
    let lead_says = |app: &Arc<App>| {
        let view = app.pages.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
        view.members.into_iter().find(|m| m.lead).unwrap().line
    };
    let quiet = |app: &Arc<App>| {
        let inbox = app.holding.inbox(Lang::Zh, now_ms()).unwrap();
        inbox.pending.is_empty() && inbox.alerts.is_empty()
    };
    let turns_over = |e: &[Event]| {
        e.iter().filter(|x| x.kind.as_str() == "member.status" && x.actor == "lead" && x.text.contains("已")).count()
    };
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_until(&h.app, &run, "the lead's goal ending", |e| turns_over(e) == 1).await;
    lead_idle(&h.app, &run).await;
    assert!(quiet(&h.app));
    assert_eq!(lead_says(&h.app), "这一轮已结束，在等协作者：T2");

    // The person writes to it meanwhile: it answers, and waits for T2 again.
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "进展如何？" }));
    wait_until(&h.app, &run, "its answer's turn ending", |e| turns_over(e) == 2).await;
    lead_idle(&h.app, &run).await;
    assert!(quiet(&h.app));
    assert_eq!(lead_says(&h.app), "这一轮已结束，在等协作者：T2");
    release(&h, "t2-go", "");
    wait_delivered(&h.app, &run).await;
    assert_eq!(asked(&h.app), Vec::<String>::new());

    // A later round: more work handed out, and a turn that ends before it is done.
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T3", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T3 at work", |e| subtask_event(e, "attempt.started", "T3")).await;
    let before = turns_over(&events(&h.app, &run));
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再看看 T3" }));
    wait_until(&h.app, &run, "the round's turn ending", |e| turns_over(e) == before + 1).await;
    assert!(quiet(&h.app));
    assert_eq!(lead_says(&h.app), "这一轮已结束，在等协作者：T3");
    release(&h, "t3-go", "");
    wait_until(&h.app, &run, "the second delivery", |e| count(e, "run.delivered") == 2).await;
    assert_eq!(asked(&h.app), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What went into the lead's session as a prompt of its own, in order.
fn lead_prompts(evs: &[Event]) -> Vec<String> {
    evs.iter()
        .filter(|e| e.kind == "session.prompt" && e.to.as_deref() == Some("lead"))
        .filter_map(|e| e.data.as_ref())
        .filter(|d| d["channel"] != "collaboration" && d["channel"] != "instructions" && d["channel"] != "board")
        .filter_map(|d| d["prompt"].as_str().map(str::to_owned))
        .collect()
}

/// The person takes over a lead that is out of its turn, waiting for its collaborators, with
/// either button: it is theirs, on record and on the page. Janus starts no turn of it and delivers
/// nothing meanwhile, also once the last subtask is done; they can write to it as they hold it.
/// Handed back, it hears what the subtasks came to, and the run goes on to its delivery.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_taken_over_between_its_turns_is_the_persons() {
    for button in ["takeOver", "interrupt"] {
        let h = harness(
            &format!("lead-idle-{button}"),
            &[("lead", false), ("m1", true), ("m2", true)],
            json!({ "T1": ["hold:t1-go"], "T2": ["hold:t2-go"] }),
        );
        let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
        wait_until(&h.app, &run, "both at work", |e| {
            ["T1", "T2"].iter().all(|t| subtask_event(e, "attempt.started", t))
        })
        .await;
        finish_lead(&h);
        wait_until(&h.app, &run, "the lead's goal ending", |e| {
            e.iter().any(|x| x.kind == "member.status" && x.data.as_ref().is_some_and(|d| d["note"] == "goal_done"))
        })
        .await;
        lead_idle(&h.app, &run).await;

        act(&h, &run, json!({ "type": button, "member": "lead" }));
        wait_until(&h.app, &run, "the lead waiting for the person", |e| {
            e.iter().any(|x| x.data.as_ref().is_some_and(|d| d["note"] == "turn_over_taken_over"))
        })
        .await;
        let taken = |e: &Event| e.kind == "session.taken_over" && e.to.as_deref() == Some("lead") && e.actor == "user";
        assert!(events(&h.app, &run).iter().any(taken), "on record");
        let page = || {
            let view = h.app.pages.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
            view.sessions["member:lead"].mode.state.clone()
        };
        assert_eq!(page(), "人工接管 · 等你回话");
        let held = || h.app.runs.run(&run).unwrap().hub.with_watch(&SessionKey::Lead, 0, |w| w.human);
        assert_eq!(held(), Some(true), "its silence is the person's");
        let asks = || {
            let inbox = h.app.holding.inbox(Lang::Zh, now_ms()).unwrap();
            inbox.pending.iter().map(|e| e.title.clone()).collect::<Vec<_>>()
        };
        assert_eq!(asks(), ["你接管了负责人，它在等你的消息"]);

        // Everything is done: the lead is not woken, and nothing is delivered.
        let before = lead_prompts(&events(&h.app, &run)).len();
        release(&h, "t1-go", "");
        release(&h, "t2-go", "");
        wait_until(&h.app, &run, "both done", |e| {
            ["T1", "T2"].iter().all(|t| subtask_event(e, "subtask.succeeded", t))
        })
        .await;
        tokio::time::sleep(Duration::from_secs(4)).await;
        let evs = events(&h.app, &run);
        assert_eq!(lead_prompts(&evs).len(), before, "{:?}", lead_prompts(&evs));
        assert!(!has(&evs, "run.delivered") && !has(&evs, "critique.opened"));

        // Their word is the next turn, and the lead stays theirs after it.
        act(&h, &run, json!({ "type": "message", "member": "lead", "text": "先别交付" }));
        wait_until(&h.app, &run, "theirs again", |e| {
            e.iter().filter(|x| x.data.as_ref().is_some_and(|d| d["note"] == "turn_over_taken_over")).count() == 2
        })
        .await;
        assert_eq!((page().as_str(), held()), ("人工接管 · 等你回话", Some(true)));
        assert!(!has(&events(&h.app, &run), "run.delivered"));

        act(&h, &run, json!({ "type": "handBack", "member": "lead" }));
        wait_delivered(&h.app, &run).await;
        let evs = events(&h.app, &run);
        let back = lead_prompts(&evs)[before + 1].clone();
        assert!(back.starts_with("人工介入结束"), "{back}");
        assert!(back.contains("T1") && back.contains("T2") && back.contains("看板"), "what they came to: {back}");
        assert!(asks().iter().all(|t| !t.contains("接管")), "{:?}", asks());
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// Taken over between its turns and let go with what is there: its report stands, and the run is
/// delivered once the last subtask is done, with no turn of the lead in between.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_taken_over_between_its_turns_and_finished_delivers_its_report() {
    let h = harness("lead-idle-finish", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    finish_lead(&h);
    wait_until(&h.app, &run, "the lead's goal ending", |e| {
        e.iter().any(|x| x.data.as_ref().is_some_and(|d| d["note"] == "goal_done"))
    })
    .await;
    lead_idle(&h.app, &run).await;
    let before = lead_prompts(&events(&h.app, &run)).len();
    act(&h, &run, json!({ "type": "takeOver", "member": "lead" }));
    wait_until(&h.app, &run, "taken over", |e| has(e, "session.taken_over")).await;
    act(&h, &run, json!({ "type": "finish", "member": "lead" }));
    wait_until(&h.app, &run, "let go", |e| has(e, "session.interrupted")).await;
    lead_idle(&h.app, &run).await;
    let lead_line = || {
        let view = h.app.pages.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
        view.members.into_iter().find(|m| m.lead).unwrap().line
    };
    assert_eq!(lead_line(), "这一轮已结束，在等协作者：T1");
    assert!(h.app.holding.inbox(Lang::Zh, now_ms()).unwrap().pending.is_empty());
    release(&h, "t1-go", "");
    wait_delivered(&h.app, &run).await;
    let evs = events(&h.app, &run);
    assert_eq!(lead_prompts(&evs).len(), before);
    let delivered = evs.iter().rfind(|e| e.kind == "run.delivered").unwrap().data.clone().unwrap();
    assert!(delivered["summary"].as_str().unwrap().contains("目标已完成"), "{delivered}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
