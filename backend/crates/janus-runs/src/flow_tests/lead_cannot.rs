//! Runs led by an Agent of a kind that leads nothing any more, left from when it did: none goes on,
//! each says why and who can lead instead, and what was done and said stays.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_model::record::said::said;

/// Why a run Grok led does not go on.
const WHY: &str = "负责人用的是 Grok，Grok 不能再担任负责人，所以不能接着做";
const INSTEAD: &str = "用 Codex 或 Claude Code 当负责人重新发起";

/// As data from before has it: the lead of `run` is on a Grok Agent.
fn led_by_grok(h: &Harness, run: &str) {
    own_programs::on_kind(h, "lead", "grok");
    let changed = h
        .runs
        .k
        .db
        .conn()
        .execute(
            "UPDATE runs SET snapshot = json_set(snapshot, '$.members[0].kind', 'grok', '$.members[0].agent', 'grok')
               WHERE id = ?1 AND snapshot ->> '$.members[0].id' = 'lead'",
            [run],
        )
        .unwrap();
    assert_eq!(changed, 1);
}

async fn refused(h: &Harness, run: &str, body: Value) -> String {
    match request_action(&h.runs, run, &req(body)).await {
        Ok(_) => panic!("{run} went on"),
        Err(Refused::Conflict(why) | Refused::Invalid(why)) => format!("{why:#}"),
        Err(Refused::NotFound) => panic!("{run} is gone"),
    }
}

/// One at work when Janus was upgraded stops for good, once, and takes nothing that would have it go on;
/// its changes and its log are as they were.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_under_way_stops_and_says_why() {
    let script = json!({ "T1": ["write:half.md"], "T2": ["hold:t2-go"] });
    let mut h = harness("lead-cannot-going", &[("lead", false), ("m1", true)], script);
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))])).await;
    wait_until(&h.runs, &run, "T2 started", |e| subtask_event(e, "attempt.started", "T2")).await;
    let worktree = h.runs.worktree_root(&run);
    let left = || janus_base::git::read(&worktree, &["status", "--porcelain"]).unwrap();
    let (files, log) = (left(), events(&h.runs, &run).len());
    led_by_grok(&h, &run);
    // The person had it paused: it still says what stands in the way, not that they can go on.
    act(&h, &run, json!({ "type": "pause" }));
    for _ in 0..2 {
        restarted(&mut h).await;
        h.runs.continue_after_restart();
        h.runs.pump();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(h.runs.run(&run).is_none(), "nothing of it is at work");
        assert_eq!(status(&h.runs, &run), "interrupted");
        let evs = events(&h.runs, &run);
        let stops: Vec<String> =
            evs.iter().filter(|e| e.kind.as_str() == "run.interrupted").map(|e| said(e, Lang::Zh)).collect();
        assert_eq!(stops.len(), 1, "said once: {stops:?}");
        assert!(stops[0].contains(WHY) && stops[0].contains(INSTEAD), "{stops:?}");
        assert!(!stops[0].contains("从中断处继续"), "{stops:?}");
        assert!(!has(&evs, "run.recovered"));
        let en = said(evs.iter().find(|e| e.kind.as_str() == "run.interrupted").unwrap(), Lang::En);
        assert!(en.contains("lead is on Grok") && en.contains("led by Codex or Claude Code"), "{en}");
    }
    for body in [
        json!({ "type": "resumeRun" }),
        json!({ "type": "message", "member": "lead", "text": "接着做" }),
        json!({ "type": "message", "member": "lead", "text": "/goal 换个目标" }),
        json!({ "type": "message", "subtask": "T2", "text": "接着做" }),
        json!({ "type": "goal", "text": "换个目标" }),
    ] {
        let why = refused(&h, &run, body.clone()).await;
        assert!(why.contains(WHY) && why.contains(INSTEAD), "{body}: {why}");
    }
    let row = h.runs.k.db.record(&run).unwrap().unwrap();
    let facts = h.runs.stored_goal_facts(&row);
    use janus_model::record::ops::RecordOp;
    assert!(facts.allowed(RecordOp::ResumeRun).unwrap_err().text(Lang::Zh).contains(WHY));
    assert!(facts.allowed(RecordOp::Delete).is_ok());
    assert_eq!(left(), files, "what it did is still there");
    assert!(!has(&events(&h.runs, &run), "user.message") && events(&h.runs, &run).len() > log);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// One delivered stays so, with its result: nothing says it broke, and asking for more is refused with why.
/// A turn of its lead's that the upgrade cut off says the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_delivered_run_stands_and_takes_no_more() {
    let mut h = harness("lead-cannot-done", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered_run(&h).await;
    lead_idle(&h.runs, &run).await;
    led_by_grok(&h, &run);
    restarted(&mut h).await;
    let log = events(&h.runs, &run).len();
    let why = refused(&h, &run, json!({ "type": "message", "member": "lead", "text": "再改一处" })).await;
    assert!(why.contains(WHY) && why.contains(INSTEAD), "{why}");
    assert_eq!((status(&h.runs, &run).as_str(), events(&h.runs, &run).len()), ("delivered", log), "as it was");

    h.runs.sessions.record_message(&run, Actor::User, "lead", "还在吗").unwrap();
    restarted(&mut h).await;
    let told: Vec<String> =
        events(&h.runs, &run).iter().filter(|e| e.kind.as_str() == "lead.failed").map(|e| said(e, Lang::Zh)).collect();
    assert!(matches!(told.as_slice(), [one] if one.contains(WHY) && !one.contains("从中断处继续")), "{told:?}");
    assert_eq!(status(&h.runs, &run), "delivered");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A result that waited for another run to leave the folder conflicts with it when its turn comes: with no lead
/// to take that on, it is the person's to merge, and nothing of theirs was touched.
#[tokio::test(flavor = "multi_thread")]
async fn a_result_that_waited_and_conflicts_is_left_to_the_person() {
    let script = json!({ "T1": ["sh:same.md,t1-go"], "T2": ["sh:same.md"] });
    let h = harness("lead-cannot-merge", &[("lead", false), ("m1", true), ("m2", true)], script);
    // Nothing uncommitted: the first works in the folder itself.
    std::fs::remove_file(h.repo.join(LEFT_OPEN)).unwrap();
    let first = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let second = start(&h, json!([subtask("T2", "m2", json!({}))])).await;
    wait_until(&h.runs, &second, "T2 done", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    release(&h, "lead-go", "目标已完成");
    wait_delivered(&h.runs, &second).await;
    let merge = |run: &str, kind: &str| {
        events(&h.runs, run).iter().rfind(|e| e.kind.as_str() == kind).unwrap().data.clone().unwrap()["merge"].clone()
    };
    assert_eq!(merge(&second, "run.delivered")["state"], "waiting");
    lead_idle(&h.runs, &second).await;
    led_by_grok(&h, &second);
    release(&h, "t1-go", "");
    wait_delivered(&h.runs, &first).await;
    wait_until(&h.runs, &second, "handed back", |e| has(e, "run.merge_handed_back")).await;
    let back = merge(&second, "run.merge_handed_back");
    let note = back["note"].as_str().unwrap();
    assert!(back["state"] == "conflict" && note.contains("same.md") && note.contains(WHY), "{back}");
    assert_eq!(std::fs::read_to_string(h.repo.join("same.md")).unwrap(), "T1\n");
    assert!(!has(&events(&h.runs, &second), "lead.failed") && status(&h.runs, &second) == "delivered");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// None is taken under a lead who cannot. One that waited for a slot since they could fails with who to put in
/// charge when its turn comes, and goes once its team has someone who can.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_run_fails_with_who_can_lead_it() {
    let one_slot = |c: &mut crate::testkit::Setup| c.runs.max_running_runs = 1;
    let h = harness_with("lead-cannot-queued", &[("lead", false), ("m1", true)], json!({}), one_slot);
    let first = new_run(&h.runs, "占着名额").await;
    wait_live(&h.runs, &first).await;
    let run = new_run(&h.runs, "测试").await;
    own_programs::on_kind(&h, "lead", "grok");
    let refused = format!("{:#}", h.runs.enqueue(ws_goal("再来一个")).await.unwrap_err());
    let why = "是 Grok，不能担任负责人，可以换成 Codex 或 Claude Code";
    assert!(refused.contains(why), "{refused}");
    act(&h, &first, json!({ "type": "cancel" }));
    wait_status(&h.runs, &run, "failed").await;
    let failed = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "run.failed").unwrap();
    let text = said(&failed, Lang::Zh);
    assert!(text.contains(why), "{text}");
    own_programs::on_kind(&h, "lead", "codex");
    assert!(request_action(&h.runs, &run, &req(json!({ "type": "resumeRun" }))).await.is_ok());
    wait_live(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
