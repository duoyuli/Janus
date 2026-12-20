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
        janus_runs::tools(&SessionKey::Lead),
        janus_base::lang::Lang::Zh,
        janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS,
        &janus_agents::kinds::BoardWait::SHORT,
    );
    let member = crate::engine::holding::janus::tool_list(
        janus_runs::tools(&SessionKey::Subtask("T1".into())),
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
        h.app.record_view(&run, None, janus_base::lang::Lang::Zh, janus_view::Layout::default()).unwrap().unwrap()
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
        h.app.record_view(&run, None, janus_base::lang::Lang::Zh, janus_view::Layout::default()).unwrap().unwrap()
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
