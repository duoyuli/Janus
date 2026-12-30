//! Flow tests of a result brought to its branch with git (docs/domains/20261206-run_workdir.md#workdir_found): by the
//! lead when the person asks for what a delivery held back, or by the person. Janus moves nothing, says who it was, and
//! goes on from there.

use super::*;
use janus_kernel::records::RecordsDb;

/// A run delivered with one issue nobody fixed: its result (`notes.md`) is on no branch.
async fn held_run(name: &str) -> (Harness, String) {
    let h = harness(
        name,
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "C1": ["still"], "C2": ["still"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    for issue in [
        json!({ "raise": [{ "what": "漏了单位", "basis": "notes.md 第 1 行" }] }),
        json!({ "decline": [{ "issue": "I1", "reason": "等用户定" }] }),
    ] {
        let (text, err) = tool(&h.runs, &run, "lead", "issues", issue).await;
        assert!(!err, "{text}");
    }
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    lead_idle(&h.runs, &run).await;
    assert_eq!(merge_of(&last(&h, &run, "run.delivered")).0, "held");
    (h, run)
}

/// The last event of `kind`'s data.
fn last(h: &Harness, run: &str, kind: &str) -> Value {
    data_of(&events(&h.runs, run), kind).pop().unwrap_or_default()
}

/// The person says `text` to the lead, whose turn does as it says in brackets.
async fn say(h: &Harness, run: &str, text: &str) {
    let turns = |h: &Harness| count(&events(&h.runs, run), "session.prompt");
    let before = turns(h);
    act(h, run, json!({ "type": "message", "member": "lead", "text": text }));
    assert!(settle(&h.runs, Duration::from_secs(60), || turns(h) > before).await, "{text}");
    lead_idle(&h.runs, run).await;
}

fn count(evs: &[Event], kind: &str) -> usize {
    evs.iter().filter(|e| e.kind == kind).count()
}

/// The person's folder went on by a commit of theirs meanwhile.
fn theirs(h: &Harness) -> String {
    std::fs::write(h.repo.join("theirs.md"), "theirs\n").unwrap();
    sh(&h.repo, &["add", "theirs.md"]);
    sh(&h.repo, &["commit", "-q", "-m", "theirs"]);
    head(&h.repo)
}

/// The person asks for the merge and the lead does it with git, forward, with a merge commit or squashed: it is on record
/// as the lead's with what came and how it is taken back, what was unresolved counts as let be, and the run is not
/// delivered once more for it.
async fn found_as(name: &str, how: &str, by_merge_commit: bool) {
    let (h, run) = held_run(name).await;
    let onto = theirs(&h);
    let (state, err) = tool(&h.runs, &run, "lead", "status", json!({})).await;
    assert!(!err && state.contains("还没合并，要合进分支") && state.contains("有 1 个提交这里还没有"), "{state}");
    assert!(state.contains("现在没有别的活在直接改用户的文件夹"), "{state}");

    say(&h, &run, &format!("单位不用管，合并吧 {how}")).await;
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n", "{how}: {}", h.calls());
    let evs = events(&h.runs, &run);
    let merged = evs.iter().rfind(|e| e.kind == "run.merged").unwrap_or_else(|| panic!("{how} was not found"));
    let d = merged.data.as_ref().unwrap();
    assert_eq!((merged.actor.as_str(), &d["by"]), ("lead", &json!("lead")), "{how}");
    assert_eq!((&d["branch"], &d["result"]), (&json!(git_branch(&h.repo)), &json!(head(&h.repo))), "{how}");
    assert_eq!((&d["onto"], &d["files"], &d["commits"]), (&json!(onto), &json!(1), &json!(1)), "{how}: {d}");
    assert_eq!((&d["mergeCommit"], &d["mixed"]), (&json!(by_merge_commit), &Value::Null), "{how}: {d}");
    assert_eq!(d["acceptedIssues"], json!(["I1"]));
    assert_eq!(h.runs.run(&run).unwrap().critiques.lock().unwrap().issues.open().count(), 0);
    let now = h.runs.k.db.last_delivery(&run).unwrap().unwrap().data.unwrap();
    assert_eq!((&now["merge"]["state"], &now["merge"]["settled"]), (&json!("merged"), &json!(true)), "{now}");
    assert_eq!(count(&evs, "run.delivered"), 1, "{how}: nothing more to deliver");
    let (state, _) = tool(&h.runs, &run, "lead", "status", json!({})).await;
    assert!(state.contains("已经在分支") && !state.contains("还没合并"), "{state}");

    // More work goes on from there, and its delivery brings that alone.
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再补一份 [write more.md]" }));
    wait_until(&h.runs, &run, "delivered again", |e| count(e, "run.delivered") == 2).await;
    lead_idle(&h.runs, &run).await;
    assert_eq!(merge_of(&last(&h, &run, "run.delivered")).0, "merged", "{how}");
    assert_eq!(last(&h, &run, "run.merged")["by"], "janus", "{how}");
    assert!(h.repo.join("more.md").exists() && h.repo.join("theirs.md").exists(), "{how}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fast_forward_of_the_leads_is_found() {
    found_as("merged-ff", "[merge]", false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_merge_commit_of_the_leads_is_found() {
    found_as("merged-no-ff", "[merge:no-ff]", true).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_squash_of_the_leads_is_found() {
    found_as("merged-squash", "[merge:squash]", false).await;
}

/// The person merges it themselves: found before the lead's next turn begins, which did not do it.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_merges_is_not_the_leads() {
    let (h, run) = held_run("merged-by-person").await;
    let copy = h.runs.run(&run).unwrap().hub.workdir.clone();
    sh(&copy, &["add", "-A"]);
    sh(&copy, &["commit", "-q", "-m", "result"]);
    sh(&h.repo, &["merge", "-q", "--ff-only", &head(&copy)]);
    say(&h, &run, "我自己合并了").await;
    let merged = last(&h, &run, "run.merged");
    assert_eq!((&merged["by"], &merged["result"]), (&json!("person"), &json!(head(&h.repo))), "{merged}");
    assert_eq!(count(&events(&h.runs, &run), "run.delivered"), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What of the person's is not committed and is in the way stays: git refuses, nothing is on record, and the turn
/// ending in that does not deliver.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_has_not_committed_stays_and_nothing_is_on_record() {
    let (h, run) = held_run("merged-in-the-way").await;
    let tip = head(&h.repo);
    std::fs::write(h.repo.join("notes.md"), "mine\n").unwrap();
    say(&h, &run, "合并吧 [merge]").await;
    assert!(h.calls().contains("merge refused"), "{}", h.calls());
    assert_eq!((std::fs::read_to_string(h.repo.join("notes.md")).unwrap().as_str(), head(&h.repo)), ("mine\n", tip));
    assert!(!has(&events(&h.runs, &run), "run.merged"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// On a new branch the person asked for, the result is found there, and theirs stays as it was; asked for it on theirs
/// afterwards, it goes back where the run started, and so does what comes next.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_branch_is_where_it_goes_until_it_comes_back() {
    let (h, run) = held_run("merged-new-branch").await;
    let (tip, branch) = (head(&h.repo), git_branch(&h.repo));
    say(&h, &run, "先放到新分支 look [merge:look]").await;
    assert_eq!((&last(&h, &run, "run.merged")["branch"], head(&h.repo)), (&json!("look"), tip));
    assert_eq!(git_out(&h.repo, &["show", "look:notes.md"]), "T1\n");
    assert_eq!(last(&h, &run, "run.merge_target")["branch"], "look");
    assert!(!h.repo.join("notes.md").exists());

    say(&h, &run, "看过了，合并回来吧 [merge]").await;
    assert_eq!(last(&h, &run, "run.merged")["branch"], json!(branch));
    assert_eq!(last(&h, &run, "run.merge_target")["branch"], json!(branch));
    assert!(h.repo.join("notes.md").exists());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Something else at work in the person's folder is named to the lead before it merges there.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_changes_the_folder_itself_is_named() {
    let (h, run) = held_run("merged-folder-busy").await;
    std::fs::remove_file(h.repo.join(LEFT_OPEN)).unwrap();
    let _ = std::fs::remove_file(h.dir.join("fake/lead-go"));
    std::fs::write(h.dir.join("fake/script.json"), json!({ "U1": ["hold:u1-go"] }).to_string()).unwrap();
    let other = start(&h, json!([subtask("U1", "m1", json!({}))])).await;
    assert!(h.runs.run(&other).unwrap().direct.is_some(), "it works in the folder itself");
    let (state, err) = tool(&h.runs, &run, "lead", "status", json!({})).await;
    assert!(!err && state.contains("正在直接改用户的文件夹") && state.contains("等它结束再合并"), "{state}");
    act(&h, &other, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}
