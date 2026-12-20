//! How collaborators work together on the board: shared context, amended conclusions,
//! independent verification, edits that conflict and traces checked against results.

use super::*;

/// The team's shared context reaches the lead (subtasks: `subtask_prompts_carry_the_shared_context`), and the lines the lead
/// suggests for it with `remember` this round come back with the delivery, each once. A collaborator
/// has no such field.
#[tokio::test(flavor = "multi_thread")]
async fn shared_context_reaches_everyone_and_suggestions_come_back() {
    let h = harness("shared-context", &[("lead", false), ("m1", false)], json!({}));
    let mut ws = h.app.k.db.get_config(ConfigKind::Team, "ws").unwrap().unwrap();
    ws["sharedContext"] = json!("目标用户是独立开发者");
    h.app.k.db.put_config(ConfigKind::Team, "ws", &ws, now_ms()).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let memory = |title: &str, line: &str| json!({ "kind": "fact", "title": title, "hook": title, "body": title, "shared_context": line });
    for (title, line) in [
        ("定价页", "定价页在 docs/pricing.md"),
        ("免费版", "免费版限 3 个项目"),
        ("定价页的位置", "定价页在 docs/pricing.md"),
    ] {
        let (said, err) = tool(&h.app, &run, "lead", "remember", memory(title, line)).await;
        assert!(!err && said.contains("随交付列给用户"), "{said}");
    }
    let (said, err) = tool(&h.app, &run, "lead", "remember", memory("两行", "一行\n两行")).await;
    assert!(err && said.contains("一行"), "{said}");
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let (said, err) = tool(&h.app, &run, "T1", "remember", memory("组员的", "组员建议的")).await;
    assert!(!err && !said.contains("随交付列给用户"), "{said}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let evs = events(&h.app, &run);
    let prompts: Vec<String> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "session.prompt")
        .map(|e| e.data.as_ref().unwrap()["prompt"].as_str().unwrap_or("").to_string())
        .collect();
    assert!(
        prompts.iter().any(|p| p.contains("团队共享资料") && p.contains("目标用户是独立开发者")),
        "the lead sees it: {prompts:?}"
    );
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert_eq!(d["sharedContextSuggestions"], json!(["定价页在 docs/pricing.md", "免费版限 3 个项目"]));
    let lead = crate::engine::holding::janus::tool_list(
        crate::team::run::tools(&SessionKey::Lead),
        janus_base::lang::Lang::Zh,
        janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS,
        &janus_agents::kinds::BoardWait::SHORT,
    );
    let member = crate::engine::holding::janus::tool_list(
        crate::team::run::tools(&SessionKey::Subtask("T1".into())),
        janus_base::lang::Lang::Zh,
        janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS,
        &janus_agents::kinds::BoardWait::SHORT,
    );
    let suggests = |tools: &[Value]| {
        tools
            .iter()
            .find(|t| t["name"] == "remember")
            .is_some_and(|t| t["inputSchema"]["properties"]["shared_context"].is_object())
    };
    assert!(suggests(&lead) && !suggests(&member), "only the lead's remember suggests for the shared context");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// When the lead overrules a finished subtask's conclusion, subtasks that build on it use the new one:
/// a running one hears it at once, one that starts later gets it with the handoff.
#[tokio::test(flavor = "multi_thread")]
async fn amended_conclusions_reach_downstream_subtasks() {
    let h = harness(
        "amend",
        &[("lead", false), ("m1", true), ("m2", true), ("m3", true)],
        json!({ "A": ["ok"], "B": ["slow", "ok"], "C": ["ok"] }),
    );
    let run = start(&h, json!([subtask("A", "m1", json!({})), subtask("B", "m2", json!({ "deps": ["A"] }))])).await;
    wait_until(&h.app, &run, "B running", |e| subtask_event(e, "attempt.started", "B")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let (text, err) = tool(&h.app, &run, "lead", "amend", json!({ "subtask": "B", "text": "x" })).await;
    assert!(err && text.contains("只能修订已完成子任务"), "{text}");
    let (text, err) =
        tool(&h.app, &run, "lead", "amend", json!({ "subtask": "A", "text": "改用经典 8 邻域规则" })).await;
    assert!(!err && text.contains("B"), "{text}");
    wait_until(&h.app, &run, "B after the amendment", |e| subtask_event(e, "subtask.succeeded", "B")).await;
    let evs = events(&h.app, &run);
    assert!(subtask_event(&evs, "result.amended", "A"));
    assert!(evs.iter().any(|e| e.kind.as_str() == "user.message"
        && e.subtask.as_deref() == Some("B")
        && e.data.as_ref().is_some_and(|d| d["text"].as_str().unwrap_or("").contains("改用经典 8 邻域规则"))));

    let (_, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [subtask("C", "m3", json!({ "deps": ["A"] }))] }),
    )
    .await;
    assert!(!err);
    wait_until(&h.app, &run, "C started", |e| subtask_event(e, "attempt.started", "C")).await;
    let started = events(&h.app, &run)
        .into_iter()
        .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("C"))
        .unwrap();
    assert!(
        started.data.as_ref().unwrap()["prompt"]
            .as_str()
            .unwrap()
            .contains("负责人修订了这个结论，以修订为准：改用经典 8 邻域规则")
    );
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Team structure in an orchestration: subtasks that may run together cannot own the same files;
/// a verification subtask goes to someone else, waits for the work, is told what to check, and
/// its failure cannot be accepted away.
#[tokio::test(flavor = "multi_thread")]
async fn verifiers_check_others_work_and_cannot_be_waved_through() {
    let h = harness("verifier", &[("lead", false), ("m1", true), ("m2", true)], json!({ "V1": ["unmet"] }));
    let run = start(&h, json!([subtask("T0", "m1", json!({}))])).await;

    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [
        subtask("T1", "m1", json!({ "owns": ["src"] })), subtask("T2", "m2", json!({ "owns": ["src/main.rs"] })),
        subtask("V0", "m1", json!({ "verifies": "T1" }))] }),
    )
    .await;
    assert!(err && text.contains("T1 和 T2") && text.contains("V0") && text.contains("另一个协作者"), "{text}");

    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [
        subtask("T1", "m1", json!({ "owns": ["src"], "accept": ["src 里有新函数"] })),
        subtask("V1", "m2", json!({ "verifies": "T1", "accept": ["测试通过"] })),
        subtask("D1", "m1", json!({ "deps": ["V1"] }))] }),
    )
    .await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "V1 reviewed", |e| subtask_event(e, "subtask.succeeded", "V1")).await;
    // What depends on a verification that rejected the work does not start on it.
    wait_until(&h.app, &run, "D1 blocked", |e| subtask_event(e, "subtask.blocked", "D1")).await;
    let evs = events(&h.app, &run);
    let at = |kind: &str, subtask: &str| {
        evs.iter().position(|e| e.kind == kind && e.subtask.as_deref() == Some(subtask)).unwrap()
    };
    assert!(at("subtask.succeeded", "T1") < at("attempt.started", "V1"), "the verifier waits for the work");
    assert!(
        !evs.iter().any(|e| e.kind.as_str() == "session.prompt"
            && e.subtask.as_deref() == Some("V1")
            && e.data.as_ref().is_some_and(|d| d["channel"] == "fix")),
        "a verifier reporting a defect with evidence never gets a pointless fix round"
    );
    let prompt = |subtask: &str| -> String {
        evs.iter()
            .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some(subtask))
            .and_then(|e| e.data.as_ref()?["prompt"].as_str().map(str::to_owned))
            .unwrap_or_default()
    };
    assert!(prompt("T1").contains("你负责的文件：src"), "{}", prompt("T1"));
    assert!(
        prompt("V1").contains("独立验证：你验证子任务 T1") && prompt("V1").contains("- src 里有新函数"),
        "{}",
        prompt("V1")
    );

    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[验证未通过] V1") && board.contains("验证 T1，判定「需要修改」"), "{board}");
    assert!(board.contains("[无法开始] D1") && board.contains("验证 V1 判定「需要修改」"), "{board}");
    let blocked =
        evs.iter().find(|e| e.kind.as_str() == "subtask.blocked" && e.subtask.as_deref() == Some("D1")).unwrap();
    assert_eq!(blocked.data.as_ref().unwrap()["verdict"], "rejected", "{blocked:?}");
    let (text, err) = tool(&h.app, &run, "lead", "amend", json!({ "subtask": "V1", "text": "我看过了" })).await;
    assert!(err && text.contains("janus.amend 不能改"), "{text}");

    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    // The delivery says a verifier whose verdict rejected the work did not confirm the subtask.
    let d = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    let t1 = d["acceptance"].as_array().unwrap().iter().find(|a| a["subtask"] == "T1").unwrap().clone();
    assert_eq!(t1["verifications"][0]["subtask"], "V1", "{t1}");
    assert_eq!(t1["verifications"][0]["verdict"], "rejected", "{t1}");
    assert_eq!(t1["verifications"][0]["passed"], false, "a rejected verdict is not a pass: {t1}");
    assert!(
        d["risks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["subtask"] == "T1" && r["text"].as_str().is_some_and(|r| r.contains("独立验证 V1"))),
        "{d}"
    );
    assert!(
        !events(&h.app, &run)
            .iter()
            .any(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("D1")),
        "D1 never ran on rejected work"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask blocked on a rejecting verification is freed when the lead has it checked again, and the
/// event log says so: a restart restores it as freed and does not mark it blocked once more.
#[tokio::test(flavor = "multi_thread")]
async fn a_freed_subtask_stays_freed_across_a_restart() {
    let h = harness(
        "unblocked",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "V1": ["unmet", "ok"], "D1": ["hold:d1"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({ "accept": ["src 里有新函数"] })),
            subtask("V1", "m2", json!({ "verifies": "T1", "accept": ["测试通过"] })),
            subtask("D1", "m1", json!({ "deps": ["V1"] }))
        ]),
    )
    .await;
    wait_until(&h.app, &run, "D1 blocked", |e| subtask_event(e, "subtask.blocked", "D1")).await;
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "V1", "session": "new" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "D1 at work", |e| subtask_event(e, "attempt.started", "D1")).await;
    let evs = events(&h.app, &run);
    let at = |kind: &str| evs.iter().rposition(|e| e.kind == kind && e.subtask.as_deref() == Some("D1")).unwrap();
    assert!(at("subtask.blocked") < at("subtask.unblocked") && at("subtask.unblocked") < at("attempt.started"));

    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.recover().unwrap();
    app2.resume_run(&run).await.unwrap();
    let recovered = events(&app2, &run).into_iter().rfind(|e| e.kind.as_str() == "run.recovered").unwrap();
    let d1 = recovered.data.unwrap()["subtasks"].as_array().unwrap().iter().find(|t| t["id"] == "D1").unwrap().clone();
    assert_ne!(d1["status"], "blocked", "{d1}");
    assert!(d1["blockedBy"].is_null(), "{d1}");
    app2.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Two subtasks running at once edit the same file: the lead reads a conflict on the board, both
/// collaborators that take steering get a notice, and the files stay recallable per subtask.
#[tokio::test(flavor = "multi_thread")]
async fn conflicting_edits_reach_the_lead_and_both_sides() {
    let h = harness(
        "conflict",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["edit:shared.txt"], "T2": ["edit:shared.txt"] }),
    );
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    wait_until(&h.app, &run, "conflict", |e| has(e, "subtask.conflict")).await;
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[冲突]") && board.contains("shared.txt"), "{board}");
    wait_until(&h.app, &run, "both done", |e| {
        subtask_event(e, "subtask.succeeded", "T1") && subtask_event(e, "subtask.succeeded", "T2")
    })
    .await;
    let notices = h.calls().matches("steer [Janus] 子任务").count();
    assert_eq!(notices, 2, "each side hears about the other");
    assert_eq!(
        events(&h.app, &run).iter().filter(|e| e.kind.as_str() == "subtask.conflict").count(),
        1,
        "one report per file and pair"
    );

    let (detail, err) = tool(&h.app, &run, "lead", "board", json!({ "subtask": "T1" })).await;
    assert!(!err && detail.contains("改过的文件：shared.txt") && detail.contains("[冲突] 和 T2"), "{detail}");
    let (peers, err) = tool(&h.app, &run, "T2", "board", json!({})).await;
    assert!(!err && peers.contains("T1") && peers.contains("和你都改了 shared.txt"), "{peers}");
    let (full, _) = tool(&h.app, &run, "T2", "board", json!({ "subtask": "T1" })).await;
    assert!(full.contains("验收标准"), "{full}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask that also writes a file outside the working directory (a scratch script in the temp
/// directory): its diff still comes out and holds only the files in the working directory, and the
/// file outside is reported on a line of its own, for a verifier as for any subtask, never as an
/// unverified change or a conflict.
#[tokio::test(flavor = "multi_thread")]
async fn edits_outside_the_working_directory_stay_out_of_the_diff() {
    let h = harness("outside", &[("lead", false), ("m1", true), ("m2", true)], json!({}));
    let (scratch, recheck) = (h.dir.join("scratch.py"), h.dir.join("recheck.py"));
    let script = json!({
        "T1": [format!("edit:a.txt,{}", scratch.display())],
        "V1": [format!("edit:{}", recheck.display())],
    });
    std::fs::write(h.dir.join("fake/script.json"), script.to_string()).unwrap();
    let run =
        start(&h, json!([subtask("T1", "m1", json!({})), subtask("V1", "m2", json!({ "verifies": "T1" }))])).await;
    wait_until(&h.app, &run, "V1", |e| subtask_event(e, "subtask.succeeded", "V1")).await;
    assert!(scratch.exists() && recheck.exists(), "the agents wrote outside the working directory");
    let evs = events(&h.app, &run);
    let diff = evs
        .iter()
        .find(|e| e.kind.as_str() == "output.created" && e.text.contains("T1-a1.diff"))
        .expect("T1's diff is kept");
    let path = diff.data.as_ref().unwrap()["path"].as_str().unwrap();
    let body = std::fs::read_to_string(path).unwrap();
    assert!(body.contains("a.txt") && !body.contains("scratch.py"), "{body}");
    let traces = |t: &str, field: &str| {
        evs.iter()
            .find(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some(t))
            .unwrap()
            .data
            .as_ref()
            .unwrap()[field]
            .clone()
    };
    let line = |p: &std::path::Path| format!("改了工作目录之外的文件：{}（不会随交付合并）", p.display());
    // A note, not a mismatch: nothing waits on the lead for it (issue #37).
    assert_eq!((traces("T1", "traceGaps"), traces("T1", "traceNotes")), (json!([]), json!([line(&scratch)])));
    assert_eq!(
        (traces("V1", "traceGaps"), traces("V1", "traceNotes")),
        (json!([]), json!([line(&recheck)])),
        "not an unverified change by the verifier"
    );
    let view = json!(
        h.app
            .record_view(&run, None, janus_base::lang::Lang::Zh, crate::engine::view::Layout::default())
            .unwrap()
            .unwrap()
    );
    let board = view["board"].to_string();
    assert!(!board.contains("和工作目录对不上") && !board.contains("\"trace\""), "{board}");
    assert_eq!(
        view["subtasks"].as_array().unwrap().iter().find(|t| t["id"] == "T1").unwrap()["traceNotes"],
        json!([line(&scratch)])
    );
    let v1_prompt = evs
        .iter()
        .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("V1"))
        .and_then(|e| e.data.as_ref()?["prompt"].as_str().map(str::to_owned))
        .unwrap();
    assert!(v1_prompt.contains("T1-a1.diff"), "the verifier gets the diff: {v1_prompt}");
    assert!(v1_prompt.contains("需要临时的脚本或构建输出时，放在工作目录外的临时目录里"), "{v1_prompt}");
    assert!(v1_prompt.lines().any(|l| l == "- 执行者实际改动的文件：a.txt"), "{v1_prompt}");
    assert!(!evs.iter().any(|e| e.kind.as_str() == "subtask.conflict"), "a scratch file is no conflict");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    // On the delivery it is listed and marks nothing: no mismatch count, nothing unfinished.
    let view = json!(
        h.app
            .record_view(&run, None, janus_base::lang::Lang::Zh, crate::engine::view::Layout::default())
            .unwrap()
            .unwrap()
    );
    let t1 = view["delivery"]["subtasks"].as_array().unwrap().iter().find(|a| a["subtask"] == "T1").unwrap().clone();
    assert!(t1["traceGaps"] == json!([]) && t1["traceNotes"] == json!([line(&scratch)]), "{t1}");
    assert!(!t1["markers"].to_string().contains("对不上") && t1["needsAttention"] != true, "{t1}");
    let signals = view["review"]["signals"].as_array().unwrap().clone();
    assert!(signals.iter().any(|s| s["kind"] == "trace_notes" && s["serious"] == false), "{signals:?}");
    assert!(!signals.iter().any(|s| s["kind"] == "trace_gaps"), "{signals:?}");
    assert_eq!(
        (view["capsule"]["text"].as_str(), view["review"]["tone"].as_str()),
        (Some("已交付 · 等你验收"), Some("green"))
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What subtasks leave in the working directory is read back: a subtask editing files another subtask owns
/// is reported at once, a result that disagrees with its traces is flagged for the lead,
/// diffs cover each subtask's own files, a conclusion whose files changed afterwards is marked
/// out of date for downstream subtasks, and all of it survives a restart.
#[tokio::test(flavor = "multi_thread")]
async fn traces_check_results_and_mark_stale_conclusions() {
    let h = harness(
        "traces",
        &[("lead", false), ("m1", true), ("m2", true), ("m3", true)],
        json!({ "T1": ["edit:a.txt"], "T2": ["edit:a.txt"], "T3": ["edit:a.txt"], "T4": ["ok"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({ "owns": ["a.txt"] })),
            subtask("T2", "m2", json!({ "owns": ["c.txt"] })),
            subtask("T3", "m3", json!({ "deps": ["T1", "T2"] })),
            subtask("T4", "m1", json!({ "deps": ["T1", "T3"] })),
        ]),
    )
    .await;
    wait_until(&h.app, &run, "T4", |e| subtask_event(e, "subtask.succeeded", "T4")).await;
    let evs = events(&h.app, &run);
    let trespass = evs
        .iter()
        .find(|e| e.kind.as_str() == "subtask.conflict" && e.data.as_ref().unwrap()["owned"] == true)
        .expect("T2 stepped on T1's file");
    assert_eq!(
        (
            trespass.subtask.as_deref(),
            &trespass.data.as_ref().unwrap()["other"],
            &trespass.data.as_ref().unwrap()["paths"]
        ),
        (Some("T2"), &json!("T1"), &json!(["a.txt"]))
    );
    let gaps = |t: &str| {
        evs.iter()
            .find(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some(t))
            .unwrap()
            .data
            .as_ref()
            .unwrap()["traceGaps"]
            .clone()
    };
    assert_eq!(gaps("T1"), json!([]), "did what it owns");
    let g = gaps("T2").to_string();
    assert!(g.contains("以外的文件：a.txt") && g.contains("负责 c.txt"), "{g}");
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[越界] T2") && board.contains("痕迹核对"), "{board}");
    // Each diff covers the subtask's own files; T4 changed nothing, so it has none.
    let diffs: Vec<&Event> =
        evs.iter().filter(|e| e.kind.as_str() == "output.created" && e.text.contains(".diff")).collect();
    assert!(
        diffs.iter().any(|e| e.subtask.as_deref() == Some("T1"))
            && !diffs.iter().any(|e| e.subtask.as_deref() == Some("T4")),
        "{diffs:?}"
    );
    // T3 changed a.txt after T1 finished: T4 is told T1's conclusion may be out of date.
    let handoff = evs
        .iter()
        .find(|e| {
            e.kind.as_str() == "context.handoff"
                && e.subtask.as_deref() == Some("T4")
                && e.data.as_ref().unwrap()["from"] == "T1"
        })
        .unwrap();
    assert_eq!(handoff.data.as_ref().unwrap()["stale"], json!([{ "path": "a.txt", "by": "T3" }]));
    assert_eq!(handoff.data.as_ref().unwrap()["files"], json!(["a.txt"]));

    // The traces outlive the process.
    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.recover().unwrap();
    let r = app2.resume_run(&run).await.unwrap();
    while r.hub.st.lock().unwrap().mcp_token.is_empty() {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (detail, _) = tool(&app2, &run, "lead", "board", json!({ "subtask": "T1" })).await;
    assert!(
        detail.contains("负责的文件：a.txt")
            && detail.contains("改过的文件：a.txt")
            && detail.contains("a.txt（T3 改）")
            && detail.contains("[越界] T2"),
        "{detail}"
    );
    let (detail, _) = tool(&app2, &run, "lead", "board", json!({ "subtask": "T2" })).await;
    assert!(detail.contains("痕迹核对"), "{detail}");
    let (peers, _) = tool(&app2, &run, "T4", "board", json!({})).await;
    assert!(peers.contains("完成后 a.txt 又被改过"), "{peers}");
    finish_lead(&h);
    wait_delivered(&app2, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A result taken with `janus.submit` stays handed in when the turn it came in then breaks off
/// (the model API answers 429, the agent process dies): the attempt ends as submitted, its result
/// is checked as usual, and a warning in the session says what happened. Without a result such a
/// turn is tried again (`retry_revives_a_failed_subtask_and_its_dependent`).
#[tokio::test(flavor = "multi_thread")]
async fn a_result_handed_in_survives_a_turn_that_then_breaks_off() {
    let h = harness(
        "submit-then-fail",
        &[("lead", false), ("m1", false), ("m2", false)],
        json!({ "T1": ["submit-fail", "ok"], "T2": ["submit-crash", "ok"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    wait_until(&h.app, &run, "T1 and T2 settled", |e| {
        ["T1", "T2"].iter().all(|t| {
            subtask_event(e, "subtask.succeeded", t)
                || subtask_event(e, "attempt.failed", t)
                || subtask_event(e, "subtask.failed", t)
        })
    })
    .await;
    let evs = events(&h.app, &run);
    for t in ["T1", "T2"] {
        let of = |kind: &str| evs.iter().filter(|e| e.kind.as_str() == kind && e.subtask.as_deref() == Some(t)).count();
        assert_eq!(of("attempt.failed"), 0, "{t}: the attempt is not failed");
        assert_eq!(of("attempt.started"), 1, "{t}: no second attempt");
        assert_eq!(of("result.submitted"), 1, "{t}: the result is handed in");
        assert!(subtask_event(&evs, "subtask.succeeded", t), "{t}: and checked as usual");
        let notice = evs
            .iter()
            .find(|e| e.kind.as_str() == "session.notice" && e.subtask.as_deref() == Some(t))
            .unwrap_or_else(|| panic!("{t}: a notice says what happened"));
        let d = notice.data.as_ref().unwrap();
        assert_eq!(d["severity"], "warning", "{d}");
        assert!(d["title"].as_str().unwrap().contains("已收下的结果"), "{d}");
        assert!(!d["description"].as_str().unwrap_or_default().is_empty(), "{d}");
    }
    let failed = evs.iter().find(|e| e.kind.as_str() == "session.notice" && e.subtask.as_deref() == Some("T1"));
    assert!(failed.unwrap().data.as_ref().unwrap()["description"].as_str().unwrap().contains("429"), "{failed:?}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A result records the files as they were when it was taken, which its checks were made on: work
/// after it in the same attempt (here still in its turn) does not slip into that state, so a
/// verifier hears the files changed since.
#[tokio::test(flavor = "multi_thread")]
async fn a_result_records_the_files_it_was_taken_on() {
    let h = harness("files-at-take", &[("lead", false), ("m1", true)], json!({ "T1": ["submit-hold:t1-go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_logged(&h, "submit T1 taken").await;
    let workdir = h.app.run(&run).unwrap().hub.workdir.clone();
    std::fs::write(workdir.join("later.txt"), "after the result\n").unwrap();
    std::fs::write(h.dir.join("fake").join("t1-go"), "").unwrap();
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.app, &run);
    let done =
        evs.iter().find(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).unwrap();
    let files = &done.data.as_ref().unwrap()["files"];
    assert!(files["files"].is_object(), "{files}");
    assert!(files["files"].get("later.txt").is_none(), "taken before later.txt was written: {files}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Janus failing to keep a taken result's diff (its disk is full, its folder unwritable) is Janus's
/// own trouble: logged, and the attempt still ends as submitted, not as a failed one that uses up
/// a retry.
#[tokio::test(flavor = "multi_thread")]
async fn a_taken_result_survives_janus_failing_to_keep_its_diff() {
    use std::os::unix::fs::PermissionsExt;
    let h = harness(
        "taken-then-bookkeeping",
        &[("lead", false), ("m1", true)],
        json!({ "T0": ["submit-hold:t0-go"], "T1": ["write:a.txt", "ok"] }),
    );
    let run = start(&h, json!([subtask("T0", "m1", json!({})), subtask("T1", "m1", json!({ "deps": ["T0"] }))])).await;
    wait_logged(&h, "submit T0 taken").await;
    let outputs = h.app.sessions.dirs(&*h.app.run(&run).unwrap()).outputs("T1");
    std::fs::create_dir_all(&outputs).unwrap();
    std::fs::set_permissions(&outputs, std::fs::Permissions::from_mode(0o555)).unwrap();
    std::fs::write(h.dir.join("fake").join("t0-go"), "").unwrap();
    wait_until(&h.app, &run, "T1 settled", |e| {
        subtask_event(e, "subtask.succeeded", "T1") || subtask_event(e, "attempt.failed", "T1")
    })
    .await;
    std::fs::set_permissions(&outputs, std::fs::Permissions::from_mode(0o755)).unwrap();
    let evs = events(&h.app, &run);
    assert!(!subtask_event(&evs, "attempt.failed", "T1"), "the attempt is not failed");
    assert!(subtask_event(&evs, "subtask.succeeded", "T1"));
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A turn that breaks off keeps only a result it handed in for good: not one Janus asked it to fix
/// and hand in again (T3, a criterion reported unmet), nor one from an earlier turn before the
/// person's queued message started this one (T4). Both are tried again, as a turn that handed
/// nothing in.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_breaks_off_keeps_no_result_still_being_worked_on() {
    let h = harness(
        "submit-then-work",
        &[("lead", false), ("m1", false), ("m2", false)],
        json!({ "T3": ["unmet-fail", "ok"], "T4": ["submit-hold:t4-go", "fail", "ok"] }),
    );
    let run = start(&h, json!([subtask("T3", "m1", json!({})), subtask("T4", "m2", json!({}))])).await;
    wait_logged(&h, "submit T4 taken").await;
    act(&h, &run, json!({ "type": "message", "subtask": "T4", "text": "改一下再交" }));
    wait_until(&h.app, &run, "queued", |e| {
        e.iter()
            .any(|e| e.kind.as_str() == "message.routed" && e.data.as_ref().is_some_and(|d| d["delivery"] == "queued"))
    })
    .await;
    std::fs::write(h.dir.join("fake").join("t4-go"), "").unwrap();
    wait_until(&h.app, &run, "T3 and T4 done", |e| {
        subtask_event(e, "subtask.succeeded", "T3") && subtask_event(e, "subtask.succeeded", "T4")
    })
    .await;
    let evs = events(&h.app, &run);
    for t in ["T3", "T4"] {
        let of = |kind: &str| evs.iter().filter(|e| e.kind.as_str() == kind && e.subtask.as_deref() == Some(t)).count();
        assert_eq!((of("attempt.failed"), of("attempt.started")), (1, 2), "{t}: tried again");
        assert_eq!(of("session.notice"), 0, "{t}: nothing kept");
        assert_eq!(of("result.submitted"), 1, "{t}: only the second attempt's result");
    }
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask that writes by command leaves no record of its files: its diff holds the changes no
/// one else claims, file names in any script included, and not another subtask's edits (review B6).
#[tokio::test(flavor = "multi_thread")]
async fn a_diff_without_a_record_leaves_out_what_others_changed() {
    let h = harness(
        "unclaimed-diff",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["edit:b.txt"], "T2": ["write:报告.md"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({ "deps": ["T1"] }))])).await;
    wait_until(&h.app, &run, "T2 done", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    let evs = events(&h.app, &run);
    let diff = evs
        .iter()
        .find(|e| e.kind.as_str() == "output.created" && e.text.contains("T2-a1.diff"))
        .expect("T2's diff is kept");
    let body = std::fs::read_to_string(diff.data.as_ref().unwrap()["path"].as_str().unwrap()).unwrap();
    assert!(body.contains("报告.md") && !body.contains("b.txt"), "{body}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
