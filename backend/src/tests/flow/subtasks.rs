//! How collaborators work together on the board: shared context, amended conclusions,
//! edits that conflict and traces checked against results.

use super::*;

/// The project's shared context reaches the lead (subtasks: `subtask_prompts_carry_the_shared_context`), and the lines the lead
/// suggests for it with `remember` this round come back with the delivery, each once. A collaborator
/// has no such field.
#[tokio::test(flavor = "multi_thread")]
async fn shared_context_reaches_everyone_and_suggestions_come_back() {
    let h = harness("shared-context", &[("lead", false), ("m1", false)], json!({}));
    let mut ws = h.app.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    ws["sharedContext"] = json!("目标用户是独立开发者");
    h.app.k.db.put_config(ConfigKind::Project, "ws", &ws, now_ms()).unwrap();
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
        prompts.iter().any(|p| p.contains("项目共享资料") && p.contains("目标用户是独立开发者")),
        "the lead sees it: {prompts:?}"
    );
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert_eq!(d["sharedContextSuggestions"], json!(["定价页在 docs/pricing.md", "免费版限 3 个项目"]));
    let live = h.app.runs.run(&run).unwrap();
    let lead = h.app.runs.tool_list(
        janus_runs::tools(&live, &SessionKey::Lead),
        janus_base::lang::Lang::Zh,
        &janus_agents::kinds::BoardWait::SHORT,
    );
    let member = h.app.runs.tool_list(
        janus_runs::tools(&live, &SessionKey::Subtask("T1".into())),
        janus_base::lang::Lang::Zh,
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

/// What a collaborator does with Janus's tools is on record as theirs, by the member the log and the
/// audit know, not by the subtask they are on; also of one named as the lead is.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_collaborator_calls_is_on_record_as_the_members() {
    let h = harness("caller", &[("lead", false), ("m1", true)], json!({ "T1": ["slow"], "lead": ["slow"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("lead", "m1", json!({}))])).await;
    let t1 = SessionKey::Subtask("T1".into());
    let named_lead = SessionKey::Subtask("lead".into());
    for seat in [&t1, &named_lead, &SessionKey::Lead] {
        let (said, err) = tool_as(&h.app, &run, seat, "recall", json!({})).await;
        assert!(!err, "{said}");
    }
    let by = |subtask: Option<&str>| -> Vec<(String, Actor)> {
        let mine =
            |e: &Event| e.subtask.as_deref() == subtask && e.data.as_ref().is_some_and(|d| d["tool"] == "janus.recall");
        events(&h.app, &run).iter().filter(|e| mine(e)).map(|e| (e.kind.clone(), e.actor())).collect()
    };
    let calls = |who: &str| ["tool.started", "tool.completed"].map(|k| (k.to_string(), Actor::of(who))).to_vec();
    assert_eq!(by(Some("T1")), calls("m1"));
    assert_eq!(by(Some("lead")), calls("m1"), "the subtask's name makes nobody the lead");
    assert_eq!(by(None), calls("lead"));
    h.app.runs.action(&h.app.runs.run(&run).unwrap(), &action_of(json!({ "type": "cancel" }))).unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What a kept diff covers is said in the language the run was started in: its page lists it so.
#[tokio::test(flavor = "multi_thread")]
async fn a_diff_says_what_it_covers_in_the_runs_language() {
    let h = harness("diff-words", &[("lead", false), ("m1", true)], json!({ "T1": ["edit:a.txt"] }));
    h.app.k.save_language(&json!({ "language": "en" })).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.app, &run);
    let kept = evs.iter().find(|e| e.kind.as_str() == "output.created" && e.text.contains("T1-a1.diff")).unwrap();
    let said = kept.data.as_ref().unwrap()["desc"].as_str().unwrap();
    assert!(said.ends_with("T1's changes against HEAD, not committed"), "{said}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask that also writes a file outside the working directory (a scratch script in the temp
/// directory): its diff still comes out and holds only the files in the working directory, and the
/// file outside is reported on a line of its own, never as a mismatch or a conflict.
#[tokio::test(flavor = "multi_thread")]
async fn edits_outside_the_working_directory_stay_out_of_the_diff() {
    let h = harness("outside", &[("lead", false), ("m1", true), ("m2", true)], json!({}));
    let (scratch, recheck) = (h.dir.join("scratch.py"), h.dir.join("recheck.py"));
    let script = json!({
        "T1": [format!("edit:a.txt,{}", scratch.display())],
        "V1": [format!("edit:{}", recheck.display())],
    });
    std::fs::write(h.dir.join("fake/script.json"), script.to_string()).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("V1", "m2", json!({ "deps": ["T1"] }))])).await;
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
        "nor for a subtask that changed nothing else"
    );
    let view = json!(
        h.app
            .pages
            .record_view(&run, None, janus_base::lang::Lang::Zh, janus_view::Layout::default())
            .unwrap()
            .unwrap()
    );
    let board = view["board"].to_string();
    assert!(!board.contains("和工作目录对不上") && !board.contains("\"trace\""), "{board}");
    assert!(!evs.iter().any(|e| e.kind.as_str() == "subtask.conflict"), "a scratch file is no conflict");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    // The delivery says it beside where the result is, and nothing is unfinished or unresolved.
    let view = json!(
        h.app
            .pages
            .record_view(&run, None, janus_base::lang::Lang::Zh, janus_view::Layout::default())
            .unwrap()
            .unwrap()
    );
    let note = view["deliveries"][0]["d"]["merge"]["note"].as_str().unwrap();
    assert!(
        note.contains(&format!(
            "改了工作目录之外的文件：{}、{}（不会随交付合并）",
            recheck.display(),
            scratch.display()
        )),
        "{note}"
    );
    assert!(view["review"]["unresolved"].is_null(), "{}", view["review"]);
    assert_eq!((view["capsule"]["text"].as_str(), view["review"]["tone"].as_str()), (Some("已交付"), Some("green")));
    let _ = std::fs::remove_dir_all(&h.dir);
}
