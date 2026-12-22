//! Flow tests of the word before delivery (docs/domains/20261031-run_lifecycle.md#delivery_conditions):
//! a round that leaves failures or rejections unresolved is told to the lead once, whatever it
//! then does; a clean round is delivered without it.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;

/// A delivery that leaves work unfinished is delivered, but its result stays in the run's worktree:
/// the person's branch and checkout do not move. A later turn of the lead that only answers a
/// question leaves that delivery as it is (no new delivery, nothing brought back); accepting
/// brings the result back.
#[tokio::test(flavor = "multi_thread")]
async fn unfinished_work_stays_off_the_branch_until_accepted() {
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
    assert!(note.contains("1 个子任务失败") && note.contains("没有放进") && note.contains("验收"), "{note}");
    assert!(!has(&evs, "run.merged"), "nothing merged");
    assert_eq!(head(&h.repo), tip, "the branch did not move");
    assert!(!h.repo.join("notes.md").exists(), "the checkout did not change");
    // Its row in the lists says so in amber, as its card does.
    let row = &h.app.holding.listed(vec![h.app.k.db.record(&run).unwrap().unwrap()], Lang::Zh).unwrap()[0];
    assert_eq!((row.label.text.as_str(), row.label.tone), ("已交付 · 有没完成的", janus_base::pill::Tone::Amber));

    // A question answered: the files are as the delivery left them, so it stands as it was, with
    // its list to accept and its note; nothing is brought back.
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

    // Accepting brings it back.
    for _ in 0..100 {
        if h.app.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().main.in_turn()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    act(&h, &run, json!({ "type": "accept" }));
    assert_eq!(status(&h.app, &run), "accepted");
    let accepted = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.accepted").unwrap();
    assert!(accepted.text.contains("结果已合并到"), "{}", accepted.text);
    // What a Loop or the memory reads of the run says where the result is now.
    let told = janus_ports::GoalRuns::last_delivery_text(&*h.app.runs, &run).unwrap();
    assert!(told.contains("结果已合并到") && !told.contains("没有放进"), "{told}");
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n", "on the branch now");
    assert_ne!(head(&h.repo), tip);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A result held off the branch goes on a new branch the moment the person asks: it is made at
/// the result and recorded as a merge-back, the delivery says where the result is, nothing of the
/// person's moves, and the lead is not woken for it but reads of it with the next message. What
/// cannot be done is refused with nothing recorded. Accepting afterwards has nothing more to
/// bring, and with the branch the run started on chosen again it brings the result there.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_result_goes_on_a_new_branch_when_the_person_asks() {
    let h = harness(
        "unresolved-put",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["fail", "work-fail"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    wait_status(&h.app, &run, "delivered").await;
    lead_idle(&h.app, &run).await;
    let (tip, branch) = (head(&h.repo), git_branch(&h.repo));
    std::fs::write(h.repo.join("draft.md"), "half done\n").unwrap();
    let put = |branch: &str, now: bool| {
        let request = req(json!({ "type": "mergeTarget", "branch": branch, "now": now }));
        let (app, run) = (h.app.clone(), run.clone());
        async move { app.holding.request_action(&run, &request).await }
    };
    let own = format!("janus/{run}");
    let view = || h.app.pages.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
    let offered = view().review.unwrap().new_branch.expect("offered while the result is on no branch");
    assert_eq!(offered.body, json!({ "type": "mergeTarget", "branch": own, "now": true }));

    sh(&h.repo, &["branch", "theirs"]);
    let before = events(&h.app, &run).len();
    for name in ["theirs", "a..b", "", branch.as_str(), "theirs/x"] {
        assert!(put(name, true).await.is_err(), "{name:?} is refused");
    }
    assert_eq!(events(&h.app, &run).len(), before, "a refusal records nothing");
    assert_eq!(git_out(&h.repo, &["rev-parse", "theirs"]).trim(), tip);

    put(&own, true).await.ok().unwrap();
    let evs = events(&h.app, &run);
    let merged = evs.iter().find(|e| e.kind.as_str() == "run.merged").unwrap();
    let d = merged.data.clone().unwrap();
    assert_eq!((merged.actor.as_str(), &d["branch"]), ("user", &json!(own)));
    assert_eq!(d["result"], json!(git_out(&h.repo, &["rev-parse", &own]).trim()));
    assert_eq!(git_out(&h.repo, &["show", &format!("{own}:notes.md")]), "T1\n", "the result is there");
    assert_eq!((head(&h.repo), git_branch(&h.repo)), (tip.clone(), branch.clone()), "theirs is as it was");
    assert!(!h.repo.join("notes.md").exists() && h.repo.join("draft.md").exists());
    assert_eq!(status(&h.app, &run), "delivered", "it still waits for acceptance");
    // The page, the list a Loop reads and the lists agree on where it is.
    let v = view();
    let review = v.review.unwrap();
    assert!(!review.held && !review.merge_waits && review.new_branch.is_none() && review.unfinished.any());
    let git = v.page.git.unwrap();
    assert!(git.to.starts_with(&format!("结果在新分支 {own}")), "{}", git.to);
    assert_eq!(git.look.unwrap().command, format!("git switch {own}"));
    let told = janus_ports::GoalRuns::last_delivery_text(&*h.app.runs, &run).unwrap();
    assert!(told.contains(&format!("git switch {own}")) && !told.contains("没有放进"), "{told}");
    // Again: nothing new to put on another branch.
    let again = put("another", true).await;
    let said = again.err().map(|e| format!("{e:?}")).unwrap_or_default();
    assert!(said.contains(&own), "{said}");

    // The lead rests, and hears of it with the person's next message.
    let prompts = |evs: &[Event]| -> Vec<String> {
        let prompt = |e: &Event| e.data.as_ref().and_then(|d| d["prompt"].as_str().map(str::to_owned));
        evs.iter().filter(|e| e.kind.as_str() == "session.prompt" && e.subtask.is_none()).filter_map(prompt).collect()
    };
    assert!(!prompts(&events(&h.app, &run)).iter().any(|p| p.contains(&own)), "no turn of its own");
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "T2 为什么失败了？" }));
    wait_until(&h.app, &run, "the message", |e| prompts(e).iter().any(|p| p.contains("T2 为什么失败了"))).await;
    let asked = prompts(&events(&h.app, &run)).into_iter().find(|p| p.contains("T2 为什么失败了")).unwrap();
    assert!(asked.contains(&format!("放到了新分支 {own}")), "{asked}");
    lead_idle(&h.app, &run).await;
    assert_eq!(events(&h.app, &run).iter().filter(|e| e.kind.as_str() == "run.delivered").count(), 1);

    // After a restart nothing is live, and the person has the result go back where it started.
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    let back = req(json!({ "type": "mergeTarget", "branch": branch }));
    app.holding.request_action(&run, &back).await.ok().unwrap();
    std::fs::remove_file(h.repo.join("draft.md")).unwrap();
    app.holding.request_action(&run, &req(json!({ "type": "accept" }))).await.ok().unwrap();
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n", "accepted onto their branch");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What putting the result on a branch would change of the person's is left alone: a branch the
/// run made earlier that they checked out since. The run does not have to be live for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_checked_out_branch_is_not_moved_under_the_person() {
    let h = harness(
        "unresolved-put-out",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["fail", "work-fail"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    wait_status(&h.app, &run, "delivered").await;
    lead_idle(&h.app, &run).await;
    let copy = cwd_of(&h, &run);
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    let own = format!("janus/{run}");
    sh(&h.repo, &["switch", "-q", "-c", &own]);
    let put = |b: &str| req(json!({ "type": "mergeTarget", "branch": b, "now": true }));
    let refused = app.holding.request_action(&run, &put(&own)).await;
    let said = refused.err().map(|e| format!("{e:?}")).unwrap_or_default();
    assert!(said.contains("检出在"), "{said}");
    assert!(!h.repo.join("notes.md").exists() && !has(&events(&app, &run), "run.merged"));
    // Work of the run's own left halfway in its copy: said as a refusal, not given to the lead.
    let merge_head = git_out(&copy, &["rev-parse", "--path-format=absolute", "--git-path", "MERGE_HEAD"]);
    std::fs::write(merge_head.trim(), format!("{}\n", head(&h.repo))).unwrap();
    let refused = app.holding.request_action(&run, &put("aside")).await;
    let said = refused.err().map(|e| format!("{e:?}")).unwrap_or_default();
    assert!(said.contains("没做完的合并"), "{said}");
    assert!(!has(&events(&app, &run), "run.merge_handed_back"));
    std::fs::remove_file(merge_head.trim()).unwrap();
    app.holding.request_action(&run, &put("aside")).await.ok().unwrap();
    assert_eq!(git_out(&h.repo, &["show", "aside:notes.md"]), "T1\n");
    assert_eq!(status(&app, &run), "delivered");
    let _ = std::fs::remove_dir_all(&h.dir);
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
