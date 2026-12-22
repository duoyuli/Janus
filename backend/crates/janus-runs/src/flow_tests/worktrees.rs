//! Runs on a git repository work in their own worktree (docs/decisions/20261119-run_worktrees.md):
//! delivering commits the result and brings it back to the branch the run started on, and
//! accepting brings what a delivery could not; a conflict goes to the lead; work after a delivery,
//! committed or not, is delivered (and merged) again; a restart removes accepted worktrees
//! (delivering one with work after its acceptance) and brings one back when work resumes, deleting
//! keeps work not merged back (committed or not) as a patch, and the person is reminded of uncommitted changes and of
//! runs still working in a directory outside git.

use super::*;
use janus_kernel::records::RecordsDb;
use janus_model::record::RecordKind;

/// Two runs on one repository each work in their own worktree, and `.worktreeinclude` brings an
/// ignored file along. Delivering brings the result back to the person's branch and checkout
/// while the lead's conversation keeps working in the worktree, and accepting finds it there;
/// after a restart the accepted worktree is gone, and a new message brings it back at that commit.
#[tokio::test(flavor = "multi_thread")]
async fn runs_work_apart_and_delivering_brings_the_result_back_to_the_branch() {
    let h = harness("worktree-accept", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    std::fs::write(h.repo.join(".gitignore"), ".env\n").unwrap();
    std::fs::write(h.repo.join(".worktreeinclude"), ".env\n").unwrap();
    sh(&h.repo, &["add", "-A"]);
    sh(&h.repo, &["commit", "-q", "-m", "ignore"]);
    std::fs::write(h.repo.join(".env"), "KEY=1\n").unwrap();

    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let other = start(&h, json!([subtask("T9", "m1", json!({}))])).await;
    let (cwd, other_cwd) = (cwd_of(&h, &run), cwd_of(&h, &other));
    assert_ne!(cwd, other_cwd, "each run has its own worktree");
    assert_eq!(std::fs::read_to_string(cwd.join(".env")).unwrap(), "KEY=1\n", ".worktreeinclude brought it");
    let created = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "run.created").unwrap().data.unwrap();
    assert_eq!(created["worktree"]["included"], json!([".env"]));
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    assert!(cwd.join("notes.md").exists() && !other_cwd.join("notes.md").exists() && !h.repo.join("notes.md").exists());

    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    wait_status(&h.runs, &run, "delivered").await;
    let evs = events(&h.runs, &run);
    let merged = evs.iter().find(|e| e.kind.as_str() == "run.merged").unwrap();
    assert_eq!(merged.actor, "janus");
    let d = merged.data.clone().unwrap();
    let branch = git_branch(&h.repo);
    let tip = git_out(&h.repo, &["rev-parse", "HEAD"]).trim().to_string();
    assert_eq!(d["branch"], json!(branch), "{d}");
    assert_eq!(d["commit"], json!(tip), "{d}");
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n", "back in the checkout");
    let delivery = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert_eq!(delivery["merge"]["state"], "merged", "{delivery}");
    assert!(delivery["merge"]["note"].as_str().unwrap().contains("结果已合并到"), "{delivery}");
    assert_eq!(delivery["changed"], json!(["notes.md"]), "this round's files, listed before the merge took them");
    assert!(git_out(&h.repo, &["branch", "--list", "janus/*"]).trim().is_empty(), "no branch of its own");
    act(&h, &run, json!({ "type": "accept" }));
    let accepted = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "run.accepted").unwrap();
    assert!(accepted.text.contains("结果已在"), "{}", accepted.text);
    assert_eq!(accepted.data.unwrap()["commit"], Value::Null, "nothing more to bring");
    assert_eq!(git_out(&h.repo, &["rev-parse", "HEAD"]).trim(), tip);
    assert!(cwd.exists(), "the lead's open conversation still works there");
    assert!(git_out(&cwd, &["symbolic-ref", "-q", "HEAD"]).is_empty(), "detached, so the branch stays free");

    // A restart removes it; working again brings it back on the branch.
    stop_runs(&h.runs).await;
    let runs2 = served_runs(&h.dir, |_| {});
    runs2.recover().unwrap();
    runs2.sessions.recover().unwrap();
    assert!(!cwd.exists(), "nothing works there after a restart");
    request_action(&runs2, &run, &req(json!({ "type": "message", "member": "lead", "text": "再补一份说明" })))
        .await
        .ok()
        .unwrap();
    wait_until(&runs2, &run, "follow-up prompt", |evs| {
        evs.iter()
            .any(|e| e.kind.as_str() == "session.prompt" && e.data.as_ref().is_some_and(|d| d["channel"] == "followup"))
    })
    .await;
    assert_eq!(std::fs::read_to_string(cwd.join("notes.md")).unwrap(), "T1\n", "back at the accepted commit");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Bringing the result back never overwrites the person's files: a file the run created that is
/// in their checkout untracked stops it, and the lead is told to ask them; its turn ending without
/// that changing is not handed over again. Once the person moved it away and told the lead, the
/// lead's turn delivers again and the result comes back, a restart in between notwithstanding.
#[tokio::test(flavor = "multi_thread")]
async fn the_persons_files_in_the_way_go_to_the_lead_who_asks_them() {
    let h = harness("worktree-dirty", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    std::fs::write(h.repo.join("notes.md"), "mine\n").unwrap();
    finish_lead(&h);
    wait_until(&h.runs, &run, "delivered twice", |evs| {
        evs.iter().filter(|e| e.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    lead_idle(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let merges: Vec<Value> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "run.delivered")
        .map(|e| e.data.clone().unwrap()["merge"].clone())
        .collect();
    assert_eq!(merges[0]["state"], "resolving", "{merges:?}");
    assert!(merges[0]["note"].as_str().unwrap().contains("notes.md"), "{merges:?}");
    assert_eq!(merges[1]["state"], "conflict", "the lead's turn left it as it was: {merges:?}");
    let told: Vec<&Event> = evs.iter().filter(|e| e.kind.as_str() == "user.message" && e.actor == "janus").collect();
    let text = told[0].data.as_ref().unwrap()["text"].as_str().unwrap();
    assert!(told.len() == 1 && text.contains("notes.md") && text.contains("ask_user"), "{text}");
    assert!(!has(&evs, "run.merged"));
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "mine\n", "theirs stays");

    // Janus restarts; a turn that still leaves it as it was is not handed it again.
    stop_runs(&h.runs).await;
    let runs = served_runs(&h.dir, |_| {});
    runs.recover().unwrap();
    runs.sessions.recover().unwrap();
    request_action(&runs, &run, &req(json!({ "type": "message", "member": "lead", "text": "再看看" })))
        .await
        .ok()
        .unwrap();
    wait_until(&runs, &run, "delivered a third time", |evs| {
        evs.iter().filter(|e| e.kind.as_str() == "run.delivered").count() == 3
    })
    .await;
    let evs = events(&runs, &run);
    let third = evs.iter().filter(|e| e.kind.as_str() == "run.delivered").nth(2).unwrap();
    assert_eq!(third.data.as_ref().unwrap()["merge"]["state"], "conflict", "the stop outlives the restart");
    assert_eq!(evs.iter().filter(|e| e.kind.as_str() == "user.message" && e.actor == "janus").count(), 1);

    // The person moves theirs away and tells the lead: its turn delivers again, which merges.
    std::fs::remove_file(h.repo.join("notes.md")).unwrap();
    request_action(&runs, &run, &req(json!({ "type": "message", "member": "lead", "text": "移走了" })))
        .await
        .ok()
        .unwrap();
    wait_until(&runs, &run, "merged", |evs| has(evs, "run.merged")).await;
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person chooses where the result goes: the branch the run started on or a new branch, never
/// another one they have. The lead hears of it, with where to push now. With the new branch chosen, the
/// delivery puts the result there and leaves their branch and checkout as they were.
#[tokio::test(flavor = "multi_thread")]
async fn the_person_chooses_where_the_result_goes() {
    let h = harness("worktree-target", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let start_at = git_out(&h.repo, &["rev-parse", "HEAD"]).trim().to_string();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let choose = |branch: &str| req(json!({ "type": "mergeTarget", "branch": branch }));
    sh(&h.repo, &["branch", "theirs"]);
    for (name, why) in
        [("theirs", "已经有分支 theirs"), ("no good", "不能用作分支名"), ("theirs/x", "已经有分支 theirs")]
    {
        let said = refusal(&h.runs, &run, json!({ "type": "mergeTarget", "branch": name })).await;
        assert!(said.contains(why), "{said}");
    }
    let said = refusal(&h.runs, &run, json!({ "type": "mergeTarget", "branch": "ahead", "now": true })).await;
    assert!(said.contains("只有交付了"), "at work, nothing to put there yet: {said}");
    assert!(!has(&events(&h.runs, &run), "run.merge_target"), "a refusal records nothing");
    let own = format!("janus/{run}");
    request_action(&h.runs, &run, &choose(&own)).await.ok().unwrap();
    let chosen = events(&h.runs, &run).into_iter().rfind(|e| e.kind.as_str() == "run.merge_target").unwrap();
    assert_eq!((chosen.actor.as_str(), chosen.data.unwrap()["branch"].clone()), ("user", json!(own)));
    // The lead's session is open: it hears where the result goes now and where to push.
    let told = events(&h.runs, &run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "user.message" && e.actor == "janus" && e.to.as_deref() == Some("lead"))
        .filter_map(|e| e.data.and_then(|d| d["text"].as_str().map(str::to_owned)))
        .collect::<Vec<_>>();
    assert!(
        told.len() == 1
            && told[0].contains(&format!("新分支 {own}"))
            && told[0].contains(&format!("git push origin HEAD:{own}")),
        "{told:?}"
    );

    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_until(&h.runs, &run, "merged", |e| has(e, "run.merged")).await;
    let merged = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "run.merged").unwrap().data.unwrap();
    assert_eq!(merged["branch"], json!(own));
    assert_eq!(git_out(&h.repo, &["rev-parse", "HEAD"]).trim(), start_at, "their branch did not move");
    assert!(!h.repo.join("notes.md").exists(), "nor their checkout");
    assert_eq!(git_out(&h.repo, &["show", &format!("{own}:notes.md")]), "T1\n", "the result is on the new branch");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the service says when it refuses the person's action `a` on `run`.
async fn refusal(runs: &Arc<Runs>, run: &str, a: Value) -> String {
    match request_action(runs, run, &req(a.clone())).await {
        Err(Refused::Invalid(err) | Refused::Conflict(err)) => format!("{err:#}"),
        Err(Refused::NotFound) => "not found".into(),
        Ok(_) => panic!("{a} was not refused"),
    }
}

/// A new branch the person named is made at the delivery, and later deliveries move it on. One
/// somebody made under that name meanwhile stays as it is: the delivery says so, and the person
/// can put the result somewhere else at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_chosen_name_taken_before_the_delivery_is_left_alone() {
    let h = harness("worktree-named", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let tip = git_out(&h.repo, &["rev-parse", "HEAD"]).trim().to_string();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let choose = |branch: &str, now: bool| req(json!({ "type": "mergeTarget", "branch": branch, "now": now }));
    request_action(&h.runs, &run, &choose("pay-page", false)).await.ok().unwrap();
    sh(&h.repo, &["branch", "pay-page"]);
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    wait_status(&h.runs, &run, "delivered").await;
    let evs = events(&h.runs, &run);
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert_eq!(d["merge"]["state"], "blocked", "{d}");
    assert!(d["merge"]["note"].as_str().unwrap().contains("pay-page"), "{d}");
    assert_eq!(git_out(&h.repo, &["rev-parse", "pay-page"]).trim(), tip, "theirs did not move");
    lead_idle(&h.runs, &run).await;
    request_action(&h.runs, &run, &choose("pay-page-2", true)).await.ok().unwrap();
    assert_eq!(git_out(&h.repo, &["show", "pay-page-2:notes.md"]), "T1\n");

    // The next delivery goes on the same branch by itself.
    request_action(&h.runs, &run, &req(json!({ "type": "message", "member": "lead", "text": "[write lead.md]" })))
        .await
        .ok()
        .unwrap();
    wait_until(&h.runs, &run, "delivered again", |evs| {
        evs.iter().filter(|e| e.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    assert!(git_out(&h.repo, &["ls-tree", "--name-only", "pay-page-2"]).contains("lead.md"), "moved on");
    assert_eq!(git_out(&h.repo, &["rev-parse", "HEAD"]).trim(), tip, "their branch did not");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Outside Git a run changes the folder itself: there is no branch to choose, now or later.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_outside_git_has_no_branch_to_put_its_result_on() {
    let h = harness("worktree-none", &[("lead", false), ("m1", true)], json!({}));
    std::fs::remove_dir_all(h.repo.join(".git")).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    for now in [false, true] {
        let said = refusal(&h.runs, &run, json!({ "type": "mergeTarget", "branch": "x", "now": now })).await;
        assert!(said.contains("不在 Git 仓库"), "{said}");
    }
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The whole run's diff (`run_changes`) comes with the delivery and keeps up with the lead's own
/// edits, which no subtask's diff has; an edit after the delivery is delivered and merged again.
#[tokio::test(flavor = "multi_thread")]
async fn the_runs_whole_diff_and_work_after_a_delivery_are_delivered() {
    let h = harness("worktree-diff", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    wait_status(&h.runs, &run, "delivered").await;
    let evs = events(&h.runs, &run);
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    let first = &d["deliverables"][0];
    assert_eq!(first["kind"], "run_changes", "{d}");
    let diff = std::fs::read_to_string(first["path"].as_str().unwrap()).unwrap();
    assert!(diff.contains("notes.md"), "{diff}");
    let created = evs
        .iter()
        .find(|e| e.kind.as_str() == "output.created" && e.data.as_ref().unwrap()["kind"] == "run_changes")
        .unwrap();
    assert!(created.subtask.is_none(), "the whole run's, not a subtask's");

    // The lead edits a file itself after delivery: the run's diff has it, and it is delivered
    // and merged again.
    request_action(&h.runs, &run, &req(json!({ "type": "message", "member": "lead", "text": "[write lead.md]" })))
        .await
        .ok()
        .unwrap();
    wait_until(&h.runs, &run, "delivered again", |evs| {
        evs.iter().filter(|e| e.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    let diff = events(&h.runs, &run)
        .into_iter()
        .rfind(|e| e.kind.as_str() == "output.created" && e.data.as_ref().unwrap()["kind"] == "run_changes")
        .unwrap();
    let diff = std::fs::read_to_string(diff.data.unwrap()["path"].as_str().unwrap()).unwrap();
    assert!(diff.contains("lead.md") && !diff.contains("notes.md"), "only what was not merged yet: {diff}");
    assert!(h.repo.join("lead.md").exists(), "merged with the second delivery");
    assert_eq!(events(&h.runs, &run).iter().filter(|e| e.kind.as_str() == "run.merged").count(), 2);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run can start from the person's changes not committed too: its worktree has them (a tracked
/// file's edit, a new file) and the person's checkout keeps them as they are. Outside git a run
/// works in the folder itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_can_bring_the_persons_changes() {
    let h = harness("worktree-carry", &[("lead", false), ("m1", true)], json!({ "T1": ["slow"] }));
    std::fs::write(h.repo.join("draft.md"), "half done\n").unwrap();
    std::fs::write(h.repo.join("README.md"), "edited\n").unwrap();

    let carried = h
        .runs
        .enqueue(NewGoal { goal: "带上改动".into(), project: "ws".into(), carry: true, ..Default::default() })
        .await
        .unwrap();
    wait_until(&h.runs, &carried, "created", |e| has(e, "run.created")).await;
    let cwd = cwd_of(&h, &carried);
    assert_eq!(std::fs::read_to_string(cwd.join("draft.md")).unwrap(), "half done\n");
    assert_eq!(std::fs::read_to_string(cwd.join("README.md")).unwrap(), "edited\n");
    let created = events(&h.runs, &carried).into_iter().find(|e| e.kind.as_str() == "run.created").unwrap();
    assert_eq!(created.data.unwrap()["worktree"]["carried"], json!(["README.md", "draft.md"]));
    assert_eq!(std::fs::read_to_string(h.repo.join("README.md")).unwrap(), "edited\n", "theirs stays");
    assert_eq!(git_out(&h.repo, &["status", "--porcelain"]).lines().count(), 2, "still not committed");
    let plain = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    assert!(!cwd_of(&h, &plain).join("draft.md").exists(), "without asking, from the last commit only");

    std::fs::remove_dir_all(h.repo.join(".git")).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    assert_eq!(cwd_of(&h, &run), h.repo.canonicalize().unwrap(), "outside git a run works in place");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run that fails to be created after its worktree was made (an image that is not one) leaves
/// nothing behind: no worktree in the repository, no directory under Janus home.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_fails_to_start_leaves_no_worktree() {
    let h = harness("wt-failed-create", &[("lead", false), ("m1", false)], json!({}));
    let count = || {
        let out = std::process::Command::new("git").args(["worktree", "list"]).current_dir(&h.repo).output().unwrap();
        String::from_utf8_lossy(&out.stdout).lines().count()
    };
    let before = count();
    for _ in 0..2 {
        let bad = NewGoal {
            goal: "带一张坏图".into(),
            project: "ws".into(),
            images: vec![json!({ "data": "not base64!", "name": "x.png" })],
            ..Default::default()
        };
        assert!(h.runs.enqueue(bad).await.is_err());
    }
    assert_eq!(count(), before, "git has no worktree left from the failed runs");
    let left: Vec<_> = std::fs::read_dir(h.runs.k.cfg.layout.home().join("work/goals"))
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "no worktree directory left: {left:?}");
    assert!(h.runs.k.db.records(RecordKind::Goal).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run on a git repository works in its own worktree, even when every member's mode says
/// read-only (the lead's call, not Janus's): its change lands there, not in the person's
/// checkout until the delivery, and is kept as a diff.
#[tokio::test(flavor = "multi_thread")]
async fn subtasks_work_in_the_runs_own_worktree() {
    let h = harness("inplace", &[("lead", false), ("m1", false)], json!({ "T1": ["write:notes.md"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    let cwd = PathBuf::from(
        serde_json::to_value(h.runs.k.db.record(&run).unwrap().unwrap()).unwrap()["workdir"].as_str().unwrap(),
    );
    assert_ne!(cwd, h.repo.canonicalize().unwrap());
    assert_eq!(std::fs::read_to_string(cwd.join("notes.md")).unwrap(), "T1\n", "written in the worktree");
    assert!(!h.repo.join("notes.md").exists(), "the person's checkout is untouched while it works");
    let head = git_out(&h.repo, &["rev-parse", "HEAD"]).trim().to_string();
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let created = evs.iter().find(|e| e.kind.as_str() == "run.created").unwrap().data.clone().unwrap();
    assert_eq!(created["worktree"]["repo"], json!(h.repo.canonicalize().unwrap()), "{created}");
    let branch = git_branch(&h.repo);
    assert_eq!(created["worktree"]["branch"], json!(branch), "the branch the run started on");
    // The lead commits, pushes or deploys when the user asks, and is told that a delivery brings
    // the result to the branch and how a push goes from a detached worktree; nothing in its collaboration text
    // forbids what the user asked for.
    let brief = evs
        .iter()
        .filter(|e| e.kind.as_str() == "session.prompt")
        .filter_map(|e| e.data.as_ref().unwrap()["prompt"].as_str())
        .find(|p| p.contains("你是 Janus 团队的负责人"))
        .unwrap();
    assert!(brief.contains("只有用户要求时（在目标里、回答里或之后的消息里）才 commit、push、部署或发布"), "{brief}");
    assert!(brief.contains(&format!("git push origin HEAD:{branch}")), "{brief}");
    assert!(brief.contains(&format!("git rebase {branch}")), "{brief}");
    assert!(!brief.contains("Do not commit"), "{brief}");
    let started = evs.iter().find(|e| e.kind.as_str() == "attempt.started").unwrap();
    assert_eq!(started.data.as_ref().unwrap()["workdir"], json!(cwd));
    let git = &started.data.as_ref().unwrap()["git"];
    assert_eq!(
        *git,
        json!({ "repo": h.repo.canonicalize().unwrap(), "branch": branch, "worktree": cwd, "head": head }),
        "each attempt records the Git facts it works with"
    );
    assert!(started.data.as_ref().unwrap()["prompt"].as_str().unwrap().contains("单独建的 Git worktree"));
    assert!(
        evs.iter().any(|e| e.kind.as_str() == "output.created" && e.text.contains("T1-a1.diff")),
        "the change is kept as a diff"
    );
    assert!(!has(&evs, "verification.failed"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After the person accepted, the lead commits more work when asked to: a commit leaves nothing
/// uncommitted, and still the run is delivered again, and that delivery brings the commit back.
/// Work a restart cut off before its turn ended (after an acceptance) is not removed with the
/// worktree: the run is delivered again, which brings the work back.
#[tokio::test(flavor = "multi_thread")]
async fn work_after_acceptance_committed_or_cut_off_is_delivered_again() {
    let h = harness("worktree-after", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    wait_status(&h.runs, &run, "delivered").await;
    act(&h, &run, json!({ "type": "accept" }));
    let cwd = cwd_of(&h, &run);

    request_action(
        &h.runs,
        &run,
        &req(json!({ "type": "message", "member": "lead", "text": "再写一份 [write more.md] 并提交 [commit]" })),
    )
    .await
    .ok()
    .unwrap();
    wait_until(&h.runs, &run, "delivered again", |evs| {
        evs.iter().filter(|e| e.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    wait_status(&h.runs, &run, "delivered").await;
    assert!(git_out(&cwd, &["status", "--porcelain"]).trim().is_empty(), "the lead committed everything");
    assert_eq!(std::fs::read_to_string(h.repo.join("more.md")).unwrap(), "follow-up\n", "on the branch");
    assert_eq!(git_out(&h.repo, &["log", "-1", "--format=%s"]).trim(), "follow-up", "the lead's own commit");
    lead_idle(&h.runs, &run).await;
    act(&h, &run, json!({ "type": "accept" }));
    assert_eq!(status(&h.runs, &run), "accepted");

    // A turn after acceptance changed a file when the service stopped.
    std::fs::write(cwd.join("cut.md"), "cut off\n").unwrap();
    stop_runs(&h.runs).await;
    let runs2 = served_runs(&h.dir, |_| {});
    runs2.recover().unwrap();
    runs2.sessions.recover().unwrap();
    assert_eq!(status(&runs2, &run), "delivered");
    let again = events(&runs2, &run).into_iter().rfind(|e| e.kind.as_str() == "run.delivered").unwrap();
    assert!(again.data.unwrap()["summary"].as_str().unwrap().contains("服务重启"), "{}", again.text);
    assert_eq!(std::fs::read_to_string(h.repo.join("cut.md")).unwrap(), "cut off\n", "brought back");
    request_action(&runs2, &run, &req(json!({ "type": "accept" }))).await.ok().unwrap();
    assert_eq!(status(&runs2, &run), "accepted");
    assert!(!cwd.exists(), "nothing works there now");
    let _ = std::fs::remove_dir_all(&h.dir);
}
