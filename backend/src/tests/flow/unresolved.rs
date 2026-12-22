//! Flow tests of the word before delivery (docs/domains/20261031-run_lifecycle.md#delivery_conditions):
//! a round that leaves failures or rejections unresolved is told to the lead once, whatever it
//! then does; a clean round is delivered without it.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;

/// A delivery that leaves work unfinished is delivered, but its result stays in the run's worktree:
/// the person's branch and checkout do not move. A later turn of the lead that only answers a
/// question leaves that delivery as it is (no new delivery, nothing brought back); the person
/// asking for it brings the result back.
#[tokio::test(flavor = "multi_thread")]
async fn unfinished_work_stays_off_the_branch_until_asked_for() {
    let h = harness(
        "unresolved-held",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["fail", "work-fail"] }),
    );
    let tip = head(&h.repo);
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    wait_status(&h.app, &run, "delivered").await;

    let evs = events(&h.app, &run);
    let word = evs
        .iter()
        .find(|e| e.kind.as_str() == "user.message" && e.text.starts_with("[Janus] 交付前核对"))
        .and_then(|e| e.data.as_ref()?["text"].as_str().map(str::to_owned))
        .unwrap_or_default();
    assert!(word.contains("不会放进用户的分支") && !word.contains("照现在的样子合并"), "{word}");
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    let (state, note) = merge_of(&d);
    assert_eq!(state, "held", "{d}");
    assert!(
        note.contains("1 个子任务失败")
            && note.starts_with("结果还没合并进分支")
            && note.lines().count() == 2
            && note.contains("在对话里说一声"),
        "{note}"
    );
    assert!(!has(&evs, "run.merged"), "nothing merged");
    assert_eq!(head(&h.repo), tip, "the branch did not move");
    assert!(!h.repo.join("notes.md").exists(), "the checkout did not change");
    // Its row in the lists says so in amber, as its card does.
    let row = &h.app.holding.listed(vec![h.app.k.db.record(&run).unwrap().unwrap()], Lang::Zh).unwrap()[0];
    assert_eq!((row.label.text.as_str(), row.label.tone), ("已交付 · 有没完成的", janus_base::pill::Tone::Amber));

    // A question answered: the files are as the delivery left them, so it stands as it was, with
    // its list and its note; nothing is brought back.
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "T2 为什么失败了？" }));
    wait_until(&h.app, &run, "the answer", |e| {
        let asked = e.iter().rposition(|x| {
            x.kind.as_str() == "session.prompt"
                && x.data.as_ref().is_some_and(|d| d["prompt"].as_str().is_some_and(|p| p.contains("T2 为什么失败了")))
        });
        asked.is_some_and(|at| {
            e[at..].iter().any(|x| {
                x.kind.as_str() == "member.status"
                    && x.subtask.is_none()
                    && x.data.as_ref().is_some_and(|d| d["status"] == "waiting_for_input")
            })
        })
    })
    .await;
    assert_eq!(status(&h.app, &run), "delivered");
    let evs = events(&h.app, &run);
    assert_eq!(evs.iter().filter(|e| e.kind.as_str() == "run.delivered").count(), 1, "not delivered again");
    assert!(!has(&evs, "run.merged") && head(&h.repo) == tip && !h.repo.join("notes.md").exists());

    // Asked for, it is brought back.
    lead_idle(&h.app, &run).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "就这样合并吧" }));
    let asked = said(&h, &run);
    lead_idle(&h.app, &run).await;
    let (text, err) = tool(&h.app, &run, "lead", "merge", json!({ "message": asked })).await;
    assert!(!err && text.contains("已合并到"), "{text}");
    assert_eq!(status(&h.app, &run), "delivered");
    // What a Loop or the memory reads of the run says where the result is now.
    let told = janus_ports::GoalRuns::last_delivery_text(&*h.app.runs, &run).unwrap();
    assert!(told.contains("结果已合并到") && !told.contains("还没合并进"), "{told}");
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n", "on the branch now");
    assert_ne!(head(&h.repo), tip);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A result held off the branch goes on a new branch when the person asks for one: it is made at
/// the result and recorded as a merge-back, the delivery says where the result is and nothing of
/// the person's moves. What cannot be done is refused with nothing recorded. Asked for again
/// without a branch, the result goes back to the one the run started on.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_result_goes_on_a_new_branch_when_the_person_asks() {
    let h = harness(
        "unresolved-put",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["fail", "work-fail"] }),
    );
    let run = held(&h).await;
    let (tip, branch) = (head(&h.repo), git_branch(&h.repo));
    std::fs::write(h.repo.join("draft.md"), "half done\n").unwrap();
    let own = format!("janus/{run}");
    let view = || h.app.pages.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();

    sh(&h.repo, &["branch", "theirs"]);
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "先放到新分支" }));
    let asked = said(&h, &run);
    lead_idle(&h.app, &run).await;
    let put = async |b: &str| tool(&h.app, &run, "lead", "merge", json!({ "message": asked, "branch": b })).await;
    for name in ["theirs", "a..b", "theirs/x"] {
        let (text, err) = put(name).await;
        assert!(err, "{name:?} is refused: {text}");
    }
    let evs = events(&h.app, &run);
    assert!(!["run.merged", "run.merge_asked", "run.merge_target"].iter().any(|k| has(&evs, k)), "nothing recorded");
    assert_eq!(git_out(&h.repo, &["rev-parse", "theirs"]).trim(), tip);

    let (text, err) = put(&own).await;
    assert!(!err && text.contains(&own), "{text}");
    let evs = events(&h.app, &run);
    let merged = evs.iter().find(|e| e.kind.as_str() == "run.merged").unwrap();
    let d = merged.data.clone().unwrap();
    assert_eq!((merged.actor.as_str(), &d["branch"]), ("lead", &json!(own)));
    assert_eq!(d["result"], json!(git_out(&h.repo, &["rev-parse", &own]).trim()));
    assert_eq!(git_out(&h.repo, &["show", &format!("{own}:notes.md")]), "T1\n", "the result is there");
    assert_eq!((head(&h.repo), git_branch(&h.repo)), (tip.clone(), branch.clone()), "theirs is as it was");
    assert!(!h.repo.join("notes.md").exists() && h.repo.join("draft.md").exists());
    // The page, the text a Loop reads and the lists agree on where it is.
    let v = view();
    let review = v.review.unwrap();
    assert!(!review.held && !review.merge_waits && review.unfinished.any() && review.asked.contains("先放到新分支"));
    let git = v.page.git.unwrap();
    assert!(git.to.starts_with(&format!("结果在新分支 {own}")), "{}", git.to);
    assert_eq!(git.look.unwrap().command, format!("git switch {own}"));
    let told = janus_ports::GoalRuns::last_delivery_text(&*h.app.runs, &run).unwrap();
    assert!(told.contains(&format!("git switch {own}")) && !told.contains("还没合并进"), "{told}");

    // The person has it go back where it started.
    std::fs::remove_file(h.repo.join("draft.md")).unwrap();
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "合并回原来的分支" }));
    let asked = said(&h, &run);
    lead_idle(&h.app, &run).await;
    let (text, err) = tool(&h.app, &run, "lead", "merge", json!({ "message": asked })).await;
    assert!(!err, "{text}");
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n", "on their branch");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What putting the result on a branch would change of the person's is left alone: a branch the
/// run made earlier that they checked out since, and work of the run's own left halfway.
#[tokio::test(flavor = "multi_thread")]
async fn a_checked_out_branch_is_not_moved_under_the_person() {
    let h = harness(
        "unresolved-put-out",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["fail", "work-fail"] }),
    );
    let run = held(&h).await;
    let copy = cwd_of(&h, &run);
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "放到新分支" }));
    let asked = said(&h, &run);
    lead_idle(&h.app, &run).await;
    let put = async |b: &str| tool(&h.app, &run, "lead", "merge", json!({ "message": asked, "branch": b })).await;
    let own = format!("janus/{run}");
    sh(&h.repo, &["switch", "-q", "-c", &own]);
    let (text, err) = put(&own).await;
    assert!(err && text.contains("检出在"), "{text}");
    assert!(!h.repo.join("notes.md").exists() && !has(&events(&h.app, &run), "run.merged"));
    let merge_head = git_out(&copy, &["rev-parse", "--path-format=absolute", "--git-path", "MERGE_HEAD"]);
    std::fs::write(merge_head.trim(), format!("{}\n", head(&h.repo))).unwrap();
    let (text, _) = put("aside").await;
    assert!(text.contains("没做完的合并"), "{text}");
    assert!(!has(&events(&h.app, &run), "run.merged"));
    std::fs::remove_file(merge_head.trim()).unwrap();
    let (text, err) = put("aside").await;
    assert!(!err, "{text}");
    assert_eq!(git_out(&h.repo, &["show", "aside:notes.md"]), "T1\n");
    assert_eq!(status(&h.app, &run), "delivered");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run delivered with a subtask that failed: its result is in its worktree alone, the lead rests.
async fn held(h: &Harness) -> String {
    let run = start(h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(h);
    wait_delivered(&h.app, &run).await;
    wait_status(&h.app, &run, "delivered").await;
    lead_idle(&h.app, &run).await;
    run
}

/// A run whose result was held off the branch can be stopped once it is at work again, and then
/// deleted: nothing of it is on the person's branch for stopping to leave behind. Once a delivery
/// brought it back, stopping is refused as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_run_at_work_again_can_be_stopped() {
    let h = harness(
        "unresolved-held-stop",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["fail", "work-fail", "hold:t2-go"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T2", "session": "new" })).await;
    assert!(!err, "{text}");
    wait_status(&h.app, &run, "running").await;
    let r = h.app.runs.run(&run).unwrap();
    h.app.runs.action(&r, &action_of(json!({ "type": "cancel" }))).unwrap();
    assert_eq!(status(&h.app, &run), "cancelled");
    assert!(!h.repo.join("notes.md").exists(), "nothing reached the branch");
    let _ = std::fs::remove_dir_all(&h.dir);
}
