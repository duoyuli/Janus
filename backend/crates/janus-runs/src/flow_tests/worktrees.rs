//! Runs on a git repository work in their own worktree:
//! delivering commits the result and brings it back to the branch the run started on; a conflict
//! goes to the lead; work after a delivery, committed or not, is delivered (and merged) again; a
//! restart removes the worktree of a run left alone since its result was merged, and work resuming
//! brings one back, deleting
//! keeps work not merged back (committed or not) as a patch, and the person is reminded of uncommitted changes and of
//! runs still working in a directory outside git.

use super::*;
use janus_base::paths::Written;
use janus_base::process::Start;
use janus_base::sys::RealPath;
use janus_kernel::records::RecordsDb;
use janus_model::record::RecordKind;

/// Two runs on one repository each work in their own worktree, and `.worktreeinclude` brings an
/// ignored file along. Delivering brings the result back to the person's branch and checkout
/// while the lead's conversation keeps working in the worktree. A restart soon after leaves the
/// worktree; one a week later removes it, and a new message brings it back at that commit.
#[tokio::test(flavor = "multi_thread")]
async fn runs_work_apart_and_delivering_brings_the_result_back_to_the_branch() {
    let h = harness("worktree-merge", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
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
    assert!(cwd.exists(), "the lead's open conversation still works there");
    assert!(git_out(&cwd, &["symbolic-ref", "-q", "HEAD"]).is_empty(), "detached, so the branch stays free");

    // Restarted while it is fresh, the worktree stays; left alone for a week it goes, and working
    // again brings it back at the result.
    let runs2 = restarted(&h.dir, &h.runs).await;
    assert!(cwd.exists(), "the person may still go on with it");
    a_week_ago(&runs2, &run);
    let runs2 = restarted(&h.dir, &runs2).await;
    assert!(!cwd.exists(), "nobody works there any more");
    request_action(&runs2, &run, &req(json!({ "type": "message", "member": "lead", "text": "再补一份说明" })))
        .await
        .ok()
        .unwrap();
    wait_until(&runs2, &run, "follow-up prompt", |evs| {
        evs.iter()
            .any(|e| e.kind.as_str() == "session.prompt" && e.data.as_ref().is_some_and(|d| d["channel"] == "followup"))
    })
    .await;
    assert_eq!(std::fs::read_to_string(cwd.join("notes.md")).unwrap(), "T1\n", "back at the merged commit");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Files changed and added under names git would quote are delivered under those names, and a
/// subtask that changed the one it owns is not told it did not.
#[tokio::test(flavor = "multi_thread")]
async fn a_delivery_names_files_as_they_are() {
    let quote = janus_base::testkit::system::odd("q\"t.md");
    let script = json!({ "T1": ["write:预算.py"], "T2": ["write:新 增.md"], "T3": [format!("write:{quote}")] });
    let h = harness("worktree-names", &[("lead", false), ("m1", true)], script);
    std::fs::write(h.repo.join("预算.py"), "x = 1\n").unwrap();
    sh(&h.repo, &["add", "-A"]);
    sh(&h.repo, &["commit", "-q", "-m", "budget"]);
    let owns = [("T1", "预算.py"), ("T2", "新 增.md"), ("T3", quote.as_str())];
    let run = start(&h, json!(owns.map(|(id, file)| subtask(id, "m1", json!({ "owns": [file] }))))).await;
    wait_until(&h.runs, &run, "all done", |e| owns.iter().all(|(id, _)| subtask_event(e, "subtask.succeeded", id)))
        .await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    for (id, _) in owns {
        assert_eq!(done(&evs, id)["traceGaps"], json!([]), "{id}");
    }
    let delivery = data_of(&evs, "run.delivered").pop().unwrap();
    assert_eq!(delivery["changed"], json!([quote, "新 增.md", "预算.py"]), "{delivery}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// `harness` with a team of a lead and m1, its project the folder `apps/client` of the repository,
/// where `files` (from the repository's top) are committed.
fn folder_project(name: &str, files: &[&str], script: Value) -> Harness {
    let h = harness(name, &[("lead", false), ("m1", true)], script);
    for f in files {
        let path = h.repo.join(f);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x = 1\n").unwrap();
    }
    sh(&h.repo, &["add", "-A"]);
    sh(&h.repo, &["commit", "-q", "-m", "files"]);
    let mut project = h.runs.library.project("ws").unwrap();
    project.path = h.repo.join("apps/client").real_path().unwrap().written();
    h.runs.k.db.put(&project, janus_base::util::now_ms()).unwrap();
    h
}

/// What is on record of subtask `id` having succeeded.
fn done(evs: &[Event], id: &str) -> Value {
    let done = evs.iter().find(|e| e.kind == "subtask.succeeded" && e.subtask.as_deref() == Some(id));
    done.unwrap().data.clone().unwrap()
}

/// The files of the diff saved for `subtask`, or for the whole run (`None`), none when none was.
fn saved_files(evs: &[Event], subtask: Option<&str>) -> Vec<String> {
    let kind = if subtask.is_some() { "subtask_changes" } else { "run_changes" };
    let saved = evs.iter().rfind(|e| {
        e.kind == "output.created" && e.subtask.as_deref() == subtask && e.data.as_ref().unwrap()["kind"] == kind
    });
    let diff = saved.map(|e| std::fs::read_to_string(e.data.as_ref().unwrap()["path"].as_str().unwrap()).unwrap());
    let mut files: Vec<String> =
        diff.iter().flat_map(|d| d.lines()).filter_map(|l| l.strip_prefix("+++ b/")).map(str::to_owned).collect();
    files.sort();
    files
}

/// In a project that is a folder of its repository, a subtask that changed the file it owns with a
/// command is not told it did not, each diff has the subtask's own files, and the whole run's has
/// every file, new ones beside the folder too, all named from the repository's top.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_in_a_folder_is_checked_against_the_same_files() {
    let script = json!({ "T1": ["write:budget.py"], "T2": ["write:loose.py"], "T3": ["write:../../lib/new.py"] });
    let files = ["apps/client/budget.py", "apps/client/loose.py", "lib/util.py"];
    let h = folder_project("worktree-folder", &files, script);
    let subtasks = json!([
        subtask("T1", "m1", json!({ "owns": ["budget.py"] })),
        subtask("T2", "m1", json!({ "deps": ["T1"] })),
        subtask("T3", "m1", json!({ "deps": ["T2"] })),
    ]);
    let run = start(&h, subtasks).await;
    wait_until(&h.runs, &run, "all done", |e| subtask_event(e, "subtask.succeeded", "T3")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    for id in ["T1", "T2", "T3"] {
        assert_eq!(done(&evs, id)["traceGaps"], json!([]), "{id}");
    }
    let (own, loose, new) = ("apps/client/budget.py", "apps/client/loose.py", "lib/new.py");
    assert_eq!(saved_files(&evs, Some("T1")), [own]);
    assert_eq!(saved_files(&evs, Some("T2")), [loose], "not the file T1 owns");
    assert_eq!(saved_files(&evs, Some("T3")), [loose, new], "nobody is on record for either");
    assert_eq!(saved_files(&evs, None), [own, loose, new]);
    assert_eq!(data_of(&evs, "run.delivered")[0]["changed"], json!([own, loose, new]));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What an edit tool changed beside the project's folder is part of the work: in the subtask's own
/// diff, a conflict when two do it, and nowhere said to be left out of the merge; only a file outside
/// the worktree is. A run an earlier version said so of, continued after a restart, says it no more.
#[tokio::test(flavor = "multi_thread")]
async fn edits_beside_the_projects_folder_are_part_of_the_work() {
    let scratch = janus_base::testkit::scratch::dir("beside-the-folder").join("scratch.py");
    let script = json!({
        "T1": ["edit:../../lib/tool.py"],
        "T2": [format!("edit:../../lib/tool.py,{}", scratch.display())],
    });
    let h = folder_project("worktree-beside", &["apps/client/a.py", "lib/tool.py"], script);
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))])).await;
    wait_until(&h.runs, &run, "all done", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    let evs = events(&h.runs, &run);
    assert_eq!(saved_files(&evs, Some("T1")), ["lib/tool.py"]);
    assert_eq!(done(&evs, "T1")["traceNotes"], json!([]));
    let left_out = format!("改了工作目录之外的文件：{}（不会随交付合并）", scratch.display());
    assert_eq!(done(&evs, "T2")["traceNotes"], json!([left_out]));

    // As an earlier version left it.
    let old = json!(["改了工作目录之外的文件：../../lib/tool.py（不会随交付合并）"]).to_string();
    let of_t1 = "record_id = ?2 AND type = 'subtask.succeeded' AND subtask = 'T1'";
    let set = format!("UPDATE events SET data = json_set(data, '$.traceNotes', json(?1)) WHERE {of_t1}");
    assert_eq!(h.runs.k.db.conn().execute(&set, [&old, &run]).unwrap(), 1);
    let runs = restarted(&h.dir, &h.runs).await;
    runs.continue_after_restart();
    wait_live(&runs, &run).await;
    let board = runs.board_subtask(&runs.run(&run).unwrap(), &json!({ "subtask": "T1" })).unwrap().unwrap();
    assert!(!board.contains("不会随交付合并"), "{board}");
    assert!(board.contains("改过的文件：../../lib/tool.py"), "{board}");

    finish_lead(&h);
    wait_delivered(&runs, &run).await;
    let merge = data_of(&events(&runs, &run), "run.delivered")[0]["merge"].clone();
    let note = merge["note"].as_str().unwrap();
    assert_eq!(merge["state"], "merged", "{merge}");
    assert!(note.contains(&left_out) && !note.contains("tool.py"), "{note}");
    assert!(std::fs::read_to_string(h.repo.join("lib/tool.py")).unwrap().ends_with("T1\nT2\n"));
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

/// A new branch the person named is made at the delivery. One
/// somebody made under that name meanwhile stays as it is: the delivery says so, and the
/// person chooses another, where the next delivery puts it.
#[tokio::test(flavor = "multi_thread")]
async fn a_chosen_name_taken_before_the_delivery_is_left_alone() {
    let h = harness("worktree-named", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let tip = git_out(&h.repo, &["rev-parse", "HEAD"]).trim().to_string();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let choose = |branch: &str| req(json!({ "type": "mergeTarget", "branch": branch }));
    request_action(&h.runs, &run, &choose("pay-page")).await.ok().unwrap();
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
    request_action(&h.runs, &run, &choose("pay-page-2")).await.ok().unwrap();
    request_action(&h.runs, &run, &req(json!({ "type": "message", "member": "lead", "text": "[write lead.md]" })))
        .await
        .ok()
        .unwrap();
    wait_until(&h.runs, &run, "delivered again", |evs| {
        evs.iter().filter(|e| e.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    let there = git_out(&h.repo, &["ls-tree", "--name-only", "pay-page-2"]);
    assert!(there.contains("lead.md") && there.contains("notes.md"), "{there}");
    assert_eq!(git_out(&h.repo, &["rev-parse", "HEAD"]).trim(), tip, "their branch did not");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Outside Git a run changes the folder itself: there is no branch to choose.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_outside_git_has_no_branch_to_put_its_result_on() {
    let h = harness("worktree-none", &[("lead", false), ("m1", true)], json!({}));
    std::fs::remove_dir_all(h.repo.join(".git")).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let said = refusal(&h.runs, &run, json!({ "type": "mergeTarget", "branch": "x" })).await;
    assert!(said.contains("不在 Git 仓库"), "{said}");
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
    assert_eq!(cwd_of(&h, &run), h.repo.real_path().unwrap(), "outside git a run works in place");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run that fails to be created after its worktree was made (an image that is not one) leaves
/// nothing behind: no worktree in the repository, no directory under Janus home.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_fails_to_start_leaves_no_worktree() {
    let h = harness("wt-failed-create", &[("lead", false), ("m1", false)], json!({}));
    let count = || {
        let out =
            std::process::Command::new("git").args(["worktree", "list"]).current_dir(&h.repo).start_output().unwrap();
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
    assert_ne!(cwd, h.repo.real_path().unwrap());
    assert_eq!(std::fs::read_to_string(cwd.join("notes.md")).unwrap(), "T1\n", "written in the worktree");
    assert!(!h.repo.join("notes.md").exists(), "the person's checkout is untouched while it works");
    let head = git_out(&h.repo, &["rev-parse", "HEAD"]).trim().to_string();
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let created = evs.iter().find(|e| e.kind.as_str() == "run.created").unwrap().data.clone().unwrap();
    assert_eq!(created["worktree"]["repo"], json!(h.repo.real_path().unwrap()), "{created}");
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
        json!({ "repo": h.repo.real_path().unwrap(), "branch": branch, "worktree": cwd, "head": head }),
        "each attempt records the Git facts it works with"
    );
    assert!(started.data.as_ref().unwrap()["prompt"].as_str().unwrap().contains("单独建的 Git worktree"));
    assert!(
        evs.iter().any(|e| e.kind.as_str() == "output.created" && e.text.contains("T1-a1.diff")),
        "the change is kept as a diff"
    );
    assert!(!has(&evs, "attempt.failed"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After a delivery the lead commits more work when asked to: a commit leaves nothing uncommitted,
/// and still the run is delivered again, and that delivery brings the commit back. Work a restart
/// cut off before its turn ended keeps the worktree however long it was left alone.
#[tokio::test(flavor = "multi_thread")]
async fn work_after_a_delivery_committed_or_cut_off_is_not_lost() {
    let h = harness("worktree-after", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    wait_status(&h.runs, &run, "delivered").await;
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

    // A turn after it changed a file when the service stopped.
    std::fs::write(cwd.join("cut.md"), "cut off\n").unwrap();
    let runs2 = restarted(&h.dir, &h.runs).await;
    a_week_ago(&runs2, &run);
    let runs2 = restarted(&h.dir, &runs2).await;
    assert_eq!(status(&runs2, &run), "delivered");
    assert_eq!(std::fs::read_to_string(cwd.join("cut.md")).unwrap(), "cut off\n", "it is on no branch yet");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The service stopped and started again on the same data.
async fn restarted(dir: &std::path::Path, old: &Arc<Runs>) -> Arc<Runs> {
    stop_runs(old).await;
    let runs = served_runs(dir, |_| {});
    runs.recover().unwrap();
    runs.sessions.recover().unwrap();
    runs
}

/// Everything on record of the run happened a week and a day earlier than it did.
fn a_week_ago(runs: &Runs, run: &str) {
    let ago = 8 * 24 * 3600 * 1000_i64;
    let db = runs.k.db.conn();
    db.execute("UPDATE events SET ts = ts - ?1 WHERE record_id = ?2", rusqlite::params![ago, run]).unwrap();
}
