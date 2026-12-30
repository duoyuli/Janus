//! Runs on a git repository work in their own worktree:
//! delivering commits the result and brings it back to the branch the run started on; a conflict
//! goes to the lead, deleting
//! keeps work not merged back (committed or not) as a patch, and the person is reminded of uncommitted changes and of
//! runs still working in a directory outside git.

use super::*;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use janus_model::record::RecordKind;

/// A delivery that runs into the branch's new commits changes nothing on the person's side: the
/// conflict goes to the lead with what it needs to resolve it, and the turn that deals with it
/// delivers the run again. A lead whose turn left the same conflict is not handed it again by that
/// delivery; the person's accept hands it over once more.
#[tokio::test(flavor = "multi_thread")]
async fn a_conflict_at_delivery_goes_to_the_lead() {
    let h = harness("worktree-conflict", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    // Meanwhile the person committed their own notes.md: replaying the run's commit conflicts.
    std::fs::write(h.repo.join("notes.md"), "mine\n").unwrap();
    sh(&h.repo, &["add", "notes.md"]);
    sh(&h.repo, &["commit", "-q", "-m", "mine"]);
    let tip = git_out(&h.repo, &["rev-parse", "HEAD"]).trim().to_string();
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    wait_status(&h.app, &run, "delivered").await;
    let merge = |n: usize| {
        let d = events(&h.app, &run).into_iter().filter(|e| e.kind.as_str() == "run.delivered").nth(n).unwrap();
        let m = d.data.unwrap()["merge"].clone();
        (m["state"].as_str().unwrap().to_string(), m["note"].as_str().unwrap().to_string())
    };
    assert_eq!(merge(0).0, "resolving");
    assert!(merge(0).1.contains("负责人正在处理"), "{}", merge(0).1);
    assert!(!has(&events(&h.app, &run), "run.merged"));
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "mine\n", "the person's side is as it was");
    assert_eq!(git_out(&h.repo, &["rev-parse", "HEAD"]).trim(), tip);
    let told = |evs: &[Event]| {
        evs.iter()
            .filter(|e| e.kind.as_str() == "user.message" && e.actor == "janus")
            .filter_map(|e| e.data.as_ref().unwrap()["text"].as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    let first = told(&events(&h.app, &run));
    assert!(
        first.len() == 1 && first[0].contains(&format!("git rebase {tip}`")) && first[0].contains("notes.md"),
        "{first:?}"
    );

    // The lead's turn did not resolve it: delivered again, left to the person this time.
    wait_until(&h.app, &run, "delivered again", |evs| {
        evs.iter().filter(|e| e.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    lead_idle(&h.app, &run).await;
    assert_eq!(merge(1).0, "conflict");
    assert!(merge(1).1.contains("负责人这一轮之后仍是这样"), "{}", merge(1).1);
    assert_eq!(told(&events(&h.app, &run)).len(), 1, "not handed over again by its own delivery");
    // The person has it tried again: git refuses the same way, and nothing is on record for it.
    ask_lead(&h, &run, "再合并一次 [merge]").await;
    assert!(!has(&events(&h.app, &run), "run.merged"));
    assert_eq!(git_out(&h.repo, &["rev-parse", "HEAD"]).trim(), tip);
    wait_until(&h.app, &run, "delivered a third time", |evs| {
        evs.iter().filter(|e| e.kind.as_str() == "run.delivered").count() == 3
    })
    .await;
    // Resolved in the copy, it goes in, and the delivery that could not is as good as merged.
    let copy = cwd_of(&h, &run);
    sh(&copy, &["reset", "-q", "--soft", &tip]);
    std::fs::write(copy.join("notes.md"), "mine\nT1\n").unwrap();
    sh(&copy, &["commit", "-q", "-am", "both"]);
    ask_lead(&h, &run, "都留着，合并吧 [merge]").await;
    let merged = data_of(&events(&h.app, &run), "run.merged").pop().unwrap();
    assert_eq!((&merged["by"], &merged["onto"]), (&json!("lead"), &json!(tip)), "{merged}");
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "mine\nT1\n");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Deleting a run removes its worktree and keeps what was never committed (a file written after
/// its delivery merged) as a patch, and the person is told where it is.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_run_keeps_its_uncommitted_work_as_a_patch() {
    let h = harness("worktree-delete", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    // Only a finished run can go.
    wait_status(&h.app, &run, "delivered").await;
    let cwd = cwd_of(&h, &run);
    std::fs::write(cwd.join("draft.md"), "half done\n").unwrap();
    let deleted = h.app.holding.delete_record(&run).await.unwrap();
    assert!(!cwd.exists());
    let patch = h.app.k.cfg.layout.deleted_runs().join(format!("{run}.patch"));
    assert_eq!(deleted.patch.as_deref(), Some(patch.as_path()));
    assert!(deleted.note(Lang::Zh).unwrap().ends_with(&patch.display().to_string()));
    assert!(std::fs::read_to_string(patch).unwrap().contains("draft.md"));
    assert!(git_out(&h.repo, &["worktree", "list"]).lines().count() == 1, "git forgot the worktree");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A commit made in the worktree after its last merge-back (the lead committed at the person's
/// request, its result held off the branch) is on no branch: deleting the run keeps it in the
/// patch too, from where the branch has the run's result; what was merged back stays out.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_run_keeps_commits_not_merged_back_in_its_patch() {
    let h = harness("worktree-delete-commits", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    wait_status(&h.app, &run, "delivered").await;
    let cwd = cwd_of(&h, &run);
    std::fs::write(cwd.join("committed.md"), "kept in a commit\n").unwrap();
    git_out(&cwd, &["add", "committed.md"]);
    git_out(&cwd, &["commit", "-q", "-m", "lead's own commit"]);
    std::fs::write(cwd.join("draft.md"), "half done\n").unwrap();
    let deleted = h.app.holding.delete_record(&run).await.unwrap();
    let patch = std::fs::read_to_string(deleted.patch.unwrap()).unwrap();
    assert!(patch.contains("committed.md") && patch.contains("draft.md"), "{patch}");
    assert!(!patch.contains("notes.md"), "already on the branch: {patch}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A project that is a folder of a repository (`apps/client`): the worktree is of the whole
/// repository, sessions start in that folder of it, so the folder's own files are where its paths
/// say; delivering brings the result back into the folder, and deleting removes the whole worktree
/// (FL-09).
#[tokio::test(flavor = "multi_thread")]
async fn a_project_folder_inside_a_repository_is_where_sessions_start() {
    let h = harness("wt-subdir", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let sub = h.repo.join("apps/client");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("local.md"), "client\n").unwrap();
    sh(&h.repo, &["add", "-A"]);
    sh(&h.repo, &["commit", "-q", "-m", "client"]);
    let mut ws = h.app.library.project("ws").unwrap();
    ws.path = sub.real_path().unwrap().written();
    h.app.k.db.put(&ws, now_ms()).unwrap();

    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let cwd = cwd_of(&h, &run);
    assert!(cwd.ends_with("apps/client"), "{}", cwd.display());
    assert!(cwd.join("local.md").exists(), "the folder's own file is where its path says");
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    assert!(cwd.join("notes.md").exists(), "the subtask writes in the folder");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    wait_status(&h.app, &run, "delivered").await;
    assert!(sub.join("notes.md").exists(), "delivering brings it back into the folder");

    let deleted = h.app.holding.delete_record(&run).await.unwrap();
    assert!(deleted.note(Lang::En).is_none(), "nothing uncommitted, nothing to tell");
    assert!(!RecordKind::Goal.dirs(&h.app.k.cfg.layout, &run).work.exists(), "the whole worktree goes");
    assert_eq!(git_out(&h.repo, &["worktree", "list"]).lines().count(), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}
