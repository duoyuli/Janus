//! Runs that change the person's folder itself: a clean
//! repository nobody else works in gets no copy, and a delivery commits all that is there, the
//! person's changes too; who comes second gets a copy, whose result waits until the first is over; and
//! whatever becomes of the run, nothing in the folder is lost and it is free again.

use super::*;
use janus_base::sys::RealPath;
use janus_kernel::records::RecordsDb;
use janus_model::record::RecordKind;
use janus_session::action::ActionRequest;

/// `harness` over a repository with nothing uncommitted.
fn clean(name: &str, script: Value) -> Harness {
    let h = harness(name, &[("lead", false), ("m1", true), ("m2", true)], script);
    std::fs::remove_file(h.repo.join(LEFT_OPEN)).unwrap();
    h
}

/// A run with one subtask. Its lead works until the next `finish_lead`, whatever told the last run's to end.
async fn one(h: &Harness, id: &str) -> String {
    let _ = std::fs::remove_file(h.dir.join("fake/lead-go"));
    start(h, json!([subtask(id, "m1", json!({}))])).await
}

fn place(h: &Harness, run: &str) -> Value {
    data_of(&events(&h.runs, run), "run.created")[0]["place"].clone()
}

fn in_folder(h: &Harness, run: &str) -> bool {
    cwd_of(h, run) == h.repo.real_path().unwrap()
}

fn last(h: &Harness, run: &str, kind: &str) -> Value {
    data_of(&events(&h.runs, run), kind).pop().unwrap_or_default()
}

fn commits(h: &Harness) -> usize {
    git_out(&h.repo, &["rev-list", "--count", "HEAD"]).trim().parse().unwrap()
}

/// The files of the last commit.
fn committed(h: &Harness) -> Vec<String> {
    git_out(&h.repo, &["show", "--name-only", "--format=", "HEAD"]).lines().map(str::to_owned).collect()
}

fn status_of(h: &Harness) -> String {
    git_out(&h.repo, &["status", "--porcelain"])
}

fn read(h: &Harness, file: &str) -> String {
    std::fs::read_to_string(h.repo.join(file)).unwrap()
}

/// How many worktrees git knows of, the person's own checkout among them.
fn worktrees(h: &Harness) -> usize {
    git_out(&h.repo, &["worktree", "list"]).lines().count()
}

async fn subtask_done(h: &Harness, run: &str, id: &str) {
    wait_until(&h.runs, run, id, |e| subtask_event(e, "subtask.succeeded", id)).await;
}

/// The subtask that stays at work after changing `file` has changed it.
async fn wrote(h: &Harness, file: &str) {
    let path = h.repo.join(file);
    assert!(settle(&h.runs, Duration::from_secs(60), || path.exists()).await, "{file}");
}

fn person(text: &str) -> ActionRequest {
    req(json!({ "type": "message", "member": "lead", "text": text }))
}

async fn deliveries(h: &Harness, run: &str, n: usize) {
    wait_until(&h.runs, run, "a delivery", |e| data_of(e, "run.delivered").len() == n).await;
}

async fn restarted(h: &mut Harness) {
    stop_runs(&h.runs).await;
    h.runs = served_runs(&h.dir, |_| {});
    h.runs.recover().unwrap();
    h.runs.sessions.recover().unwrap();
}

/// A clean repository: the run works in the folder with no worktree, its subtasks side by side, and the delivery
/// adds one commit with all that changed there meanwhile, the person's own changes to other files and to the same
/// one too, staged or not. The folder is free afterwards.
#[tokio::test(flavor = "multi_thread")]
async fn a_clean_folder_is_changed_itself_and_all_of_it_committed_on_delivery() {
    let h = clean("direct", json!({ "T1": ["sh:notes.md,t1-go"], "T2": ["edit:README.md"] }));
    let before = commits(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    assert!(in_folder(&h, &run));
    assert_eq!(place(&h, &run), json!({ "why": "clean" }));
    assert_eq!(worktrees(&h), 1);
    wrote(&h, "notes.md").await;
    subtask_done(&h, &run, "T2").await;
    std::fs::write(h.repo.join("mine.txt"), "staged\n").unwrap();
    sh(&h.repo, &["add", "mine.txt"]);
    std::fs::write(h.repo.join("idea.txt"), "an idea\n").unwrap();
    std::fs::write(h.repo.join("README.md"), "test\nT2\nmine\n").unwrap();
    release(&h, "t1-go", "");
    subtask_done(&h, &run, "T1").await;
    assert_eq!(commits(&h), before, "nothing before the delivery");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;

    let d = last(&h, &run, "run.delivered");
    let (state, note) = merge_of(&d);
    let all = ["README.md", "idea.txt", "mine.txt", "notes.md"];
    assert_eq!((state.as_str(), &d["changed"]), ("merged", &json!(all)), "{d}");
    assert_eq!((commits(&h), committed(&h)), (before + 1, all.map(str::to_owned).to_vec()));
    assert_eq!(status_of(&h), "");
    assert!(note.contains("共 4 个文件"), "{note}");
    assert_eq!((read(&h, "notes.md"), read(&h, "README.md")), ("T1\n".into(), "test\nT2\nmine\n".into()));
    let merged = last(&h, &run, "run.merged");
    assert_eq!(merged["commit"], json!(git_out(&h.repo, &["rev-parse", "HEAD"]).trim()), "{merged}");
    assert!(!h.runs.k.cfg.layout.home().join("work/goals").join(&run).exists(), "no copy anywhere");
    lead_idle(&h.runs, &run).await;
    assert_eq!(h.runs.at_work_there(&h.repo.real_path().unwrap(), ""), None, "free once delivered");
}

/// Delivered, the folder is the person's again: what they begin there is not committed because they ask the lead
/// something, nor listed as the run's, also after Janus was started anew. A turn that changes files delivers again,
/// with all that is there.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_turn_that_changes_the_folder_commits_after_a_delivery() {
    for anew in [false, true] {
        let mut h = clean(&format!("direct-again-{anew}"), json!({ "T1": ["sh:notes.md"] }));
        let run = one(&h, "T1").await;
        subtask_done(&h, &run, "T1").await;
        finish_lead(&h);
        wait_delivered(&h.runs, &run).await;
        lead_idle(&h.runs, &run).await;
        let before = commits(&h);
        if anew {
            restarted(&mut h).await;
        }
        std::fs::write(h.repo.join("half.txt"), "half\n").unwrap();
        for _ in 0..2 {
            request_action(&h.runs, &run, &person("谢谢")).await.ok().unwrap();
            lead_idle(&h.runs, &run).await;
        }
        let evs = events(&h.runs, &run);
        assert_eq!((commits(&h), data_of(&evs, "run.delivered").len()), (before, 1));
        assert_eq!(status_of(&h), "?? half.txt\n");
        request_action(&h.runs, &run, &person("[write lead.md]")).await.ok().unwrap();
        deliveries(&h, &run, 2).await;
        assert_eq!((commits(&h), committed(&h)), (before + 1, vec!["half.txt".to_string(), "lead.md".into()]));
        assert_eq!(last(&h, &run, "run.delivered")["changed"], json!(["half.txt", "lead.md"]));
    }
}

/// A run delivered in the folder, that goes on for the person with `text` and is cut off by a restart in that
/// turn; `half.txt` is the person's, begun before it.
async fn cut_off(name: &str, text: &str) -> (Harness, String, usize) {
    let mut h = clean(name, json!({ "T1": ["sh:notes.md"] }));
    let run = one(&h, "T1").await;
    subtask_done(&h, &run, "T1").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    lead_idle(&h.runs, &run).await;
    let before = commits(&h);
    std::fs::write(h.repo.join("half.txt"), "half\n").unwrap();
    request_action(&h.runs, &run, &person(text)).await.ok().unwrap();
    wait_logged(&h, "stays").await;
    if text.contains("[write") {
        wait_until(&h.runs, &run, "the edit", |e| data_of(e, "tool.call").iter().any(|d| d["paths"] != json!([])))
            .await;
    }
    restarted(&mut h).await;
    (h, run, before)
}

async fn thanked(h: &Harness, run: &str) {
    request_action(&h.runs, run, &person("谢谢")).await.ok().unwrap();
    wait_until(&h.runs, run, "the reply", |e| {
        let at = e.iter().rposition(|e| e.kind == "user.message").unwrap();
        e[at..].iter().any(|e| e.kind == "run.delivered" || e.kind == "member.status" && e.text.contains("已结束"))
    })
    .await;
    lead_idle(&h.runs, run).await;
}

/// Janus restarts in a turn after the delivery that has changed a file: the result says that it is not committed,
/// also after another restart, and the end of the next turn commits it, though that one changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_turn_cut_off_after_a_delivery_changed_is_committed() {
    let (mut h, run, before) = cut_off("direct-cut", "[write lead.md] [stay]").await;
    let (state, note) = merge_of(&last(&h, &run, "run.merge_handed_back"));
    assert_eq!(state, "blocked");
    assert!(note.contains("还没提交") && note.contains("2 个文件") && note.contains("重启"), "{note}");
    restarted(&mut h).await;
    assert_eq!(data_of(&events(&h.runs, &run), "run.merge_handed_back").len(), 1, "said once");
    assert_eq!(commits(&h), before);
    thanked(&h, &run).await;
    deliveries(&h, &run, 2).await;
    assert_eq!((commits(&h), committed(&h)), (before + 1, vec!["half.txt".to_string(), "lead.md".into()]));
    assert_eq!((merge_of(&last(&h, &run, "run.delivered")).0.as_str(), status_of(&h)), ("merged", String::new()));

    // The folder is the person's again.
    std::fs::write(h.repo.join("later.txt"), "later\n").unwrap();
    lead_idle(&h.runs, &run).await;
    restarted(&mut h).await;
    thanked(&h, &run).await;
    assert_eq!((commits(&h), status_of(&h)), (before + 1, "?? later.txt\n".into()));
}

/// The turn cut off changed nothing: what the person began before it and goes on with after is theirs, and
/// nothing is said of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_cut_off_that_changed_nothing_commits_nothing() {
    let (h, run, before) = cut_off("direct-cut-none", "[stay]").await;
    std::fs::write(h.repo.join("half.txt"), "half\nmore\n").unwrap();
    thanked(&h, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!((commits(&h), data_of(&evs, "run.delivered").len()), (before, 1));
    assert_eq!((status_of(&h), has(&evs, "run.merge_handed_back")), ("?? half.txt\n".into(), false));
}

/// So it is with a change no edit is on record for, a command's or the person's own: all there is committed at the
/// end of the next turn, one that asks for the commit too, unless the person commits it themselves.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_wrote_it_what_a_turn_cut_off_left_is_committed() {
    for next in ["谢谢", "[merge] 提交吧", ""] {
        let name = format!("direct-cut-any-{}", next.len());
        let (h, run, before) = cut_off(&name, "[quiet lead.md] [stay]").await;
        let (state, note) = merge_of(&last(&h, &run, "run.merge_handed_back"));
        assert!(state == "blocked" && note.contains("2 个文件") && note.contains("重启"), "{note}");
        if next.is_empty() {
            sh(&h.repo, &["add", "half.txt", "lead.md"]);
            sh(&h.repo, &["commit", "-q", "-m", "mine"]);
            h.runs.merge_waiting().await;
            assert_eq!(data_of(&events(&h.runs, &run), "run.merged").len(), 2);
            thanked(&h, &run).await;
            assert_eq!(data_of(&events(&h.runs, &run), "run.delivered").len(), 1, "nothing is left to deliver");
        } else {
            request_action(&h.runs, &run, &person(next)).await.ok().unwrap();
            deliveries(&h, &run, 2).await;
            assert_eq!(committed(&h), ["half.txt", "lead.md"]);
        }
        assert_eq!((commits(&h), status_of(&h)), (before + 1, String::new()));
    }
}

/// The person throws away what a turn cut off left: the folder is theirs again, also after another restart.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_turn_cut_off_left_may_be_thrown_away() {
    let (mut h, run, before) = cut_off("direct-cut-away", "[write lead.md] [stay]").await;
    std::fs::remove_file(h.repo.join("lead.md")).unwrap();
    thanked(&h, &run).await;
    restarted(&mut h).await;
    std::fs::write(h.repo.join("later.txt"), "later\n").unwrap();
    thanked(&h, &run).await;
    assert_eq!((commits(&h), status_of(&h)), (before, "?? half.txt\n?? later.txt\n".into()));
}

/// A round stopped after its turn changed a file says so at once, a restart after that says nothing more, and the
/// next turn commits it; one stopped before it changed anything says and commits nothing.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_stopped_round_left_is_committed_by_the_next() {
    for anew in [false, true] {
        let mut h = clean(&format!("direct-stop-{anew}"), json!({ "T1": ["sh:notes.md"] }));
        let run = one(&h, "T1").await;
        subtask_done(&h, &run, "T1").await;
        finish_lead(&h);
        wait_delivered(&h.runs, &run).await;
        lead_idle(&h.runs, &run).await;
        // Only of what a chat dispatched is a round stopped by itself.
        h.runs.k.db.conn().execute("UPDATE runs SET chat_id = 'c1', origin = 'chat' WHERE id = ?1", [&run]).unwrap();
        let before = commits(&h);
        let stopped = async |text: &str, n: usize| {
            request_action(&h.runs, &run, &person(text)).await.ok().unwrap();
            eventually("the turn", || h.calls().lines().filter(|l| *l == "stays").count() == n).await;
            request_action(&h.runs, &run, &req(json!({ "type": "cancel" }))).await.ok().unwrap();
        };
        stopped("[stay]", 1).await;
        assert!(!has(&events(&h.runs, &run), "run.merge_handed_back"));
        stopped("[quiet lead.md] [stay]", 2).await;
        let (state, note) = merge_of(&last(&h, &run, "run.merge_handed_back"));
        assert!(state == "blocked" && note.contains("停下了") && note.contains("1 个文件"), "{note}");
        assert_eq!((commits(&h), status_of(&h)), (before, "?? lead.md\n".into()));
        if anew {
            restarted(&mut h).await;
            assert_eq!(data_of(&events(&h.runs, &run), "run.merge_handed_back").len(), 1, "said once");
        }
        thanked(&h, &run).await;
        deliveries(&h, &run, 2).await;
        assert_eq!((commits(&h), committed(&h), status_of(&h)), (before + 1, vec!["lead.md".into()], String::new()));
    }
}

/// Of two runs started at once, one gets the folder and the other a copy; the one in the copy,
/// delivered first, is not merged under the other's feet and says what it waits for. Once the other is
/// delivered it is merged by itself, and the next run gets the folder.
#[tokio::test(flavor = "multi_thread")]
async fn who_comes_second_gets_a_copy_and_waits_to_be_merged() {
    let h = clean("direct-two", json!({ "T1": ["sh:first.md,t1-go"], "T2": ["sh:second.md"], "T3": ["ok"] }));
    let new = |goal: &str| NewGoal { goal: goal.into(), project: "ws".into(), ..Default::default() };
    let (a, b) = tokio::join!(h.runs.enqueue(new("甲")), h.runs.enqueue(new("乙")));
    let (a, b) = (a.unwrap(), b.unwrap());
    for run in [&a, &b] {
        wait_until(&h.runs, run, "created", |e| has(e, "run.created")).await;
    }
    let (first, second) = if in_folder(&h, &a) { (a, b) } else { (b, a) };
    assert!(in_folder(&h, &first) && !in_folder(&h, &second), "one of them, not both");
    let title = if place(&h, &second)["other"] == "甲" { "甲" } else { "乙" };
    assert_eq!(place(&h, &second), json!({ "why": "at_work", "other": title }));
    for (run, id) in [(&first, "T1"), (&second, "T2")] {
        wait_until(&h.runs, run, "its lead", |_| {
            h.runs.run(run).is_some_and(|r| r.hub.with_watch(&SessionKey::Lead, 0, |_| ()).is_some())
        })
        .await;
        let given = json!({ "subtasks": [subtask(id, "m1", json!({}))] });
        let (text, err) = tool(&h.runs, run, "lead", "orchestrate", given).await;
        assert!(!err, "{text}");
    }
    wrote(&h, "first.md").await;
    subtask_done(&h, &second, "T2").await;
    let before = commits(&h);
    // Both leads finish; the first run's subtask still works.
    finish_lead(&h);
    wait_delivered(&h.runs, &second).await;
    let (state, note) = merge_of(&last(&h, &second, "run.delivered"));
    assert_eq!(state, "waiting", "{note}");
    assert!(note.contains(title), "{note}");
    assert_eq!(commits(&h), before);
    assert!(!h.repo.join("second.md").exists());

    release(&h, "t1-go", "");
    wait_delivered(&h.runs, &first).await;
    wait_until(&h.runs, &second, "merged", |e| has(e, "run.merged")).await;
    assert_eq!((read(&h, "first.md"), read(&h, "second.md")), ("T1\n".into(), "T2\n".into()));
    assert_eq!(status_of(&h), "", "both are committed");
    assert!(git_out(&h.repo, &["show", "--name-only", "--format=", ":/甲"]).lines().count() == 1);
    let third = one(&h, "T3").await;
    assert!(in_folder(&h, &third), "{}", place(&h, &third));
}

/// The run before commits as the next one starts and waits for its turn at the repository: the next starts
/// from that commit, in the folder or in a copy, and none of it counts as its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_starts_from_what_was_committed_while_it_waited() {
    for in_copy in [false, true] {
        let h = clean(&format!("direct-waited-{in_copy}"), json!({ "T1": ["sh:mine.md"] }));
        let old = git_out(&h.repo, &["rev-parse", "HEAD"]);
        let (held, holding) = std::sync::mpsc::channel();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (runs, repo) = (h.runs.clone(), h.repo.clone());
        // The run before, at its delivery.
        let before = std::thread::spawn(move || {
            let _writing = runs.worktree_writes.take();
            held.send(()).unwrap();
            wait.recv().unwrap();
            std::fs::write(repo.join("before.md"), "before\n").unwrap();
            sh(&repo, &["add", "before.md"]);
            sh(&repo, &["commit", "-q", "-m", "before"]);
            if in_copy {
                std::fs::write(repo.join(LEFT_OPEN), "").unwrap();
            }
        });
        holding.recv().unwrap();
        let new =
            janus_model::run::origin::NewGoal { goal: "测试".into(), project: "ws".into(), ..Default::default() };
        let (runs, here) = (h.runs.clone(), tokio::runtime::Handle::current());
        // Off the runtime's workers: one that waits for a lock may hold up its timers.
        let enqueued = tokio::task::spawn_blocking(move || here.block_on(runs.enqueue(new)).unwrap());
        let starting = || {
            let all = h.runs.k.db.records(RecordKind::Goal).unwrap();
            all.iter().any(|r| has(&events(&h.runs, &r.id), "run.starting"))
        };
        assert!(settle(&h.runs, Duration::from_secs(10), starting).await);
        // Time to look at the repository, if it does before its turn.
        tokio::time::sleep(Duration::from_millis(500)).await;
        go.send(()).unwrap();
        before.join().unwrap();
        let run = enqueued.await.unwrap();

        let head = git_out(&h.repo, &["rev-parse", "HEAD"]);
        assert_ne!(old, head);
        plan(&h, &run, json!([subtask("T1", "m1", json!({}))])).await;
        assert_eq!(place(&h, &run)["why"], if in_copy { "uncommitted" } else { "clean" });
        assert_eq!(data_of(&events(&h.runs, &run), "run.created")[0]["baseRef"], head.trim(), "in a copy: {in_copy}");
        subtask_done(&h, &run, "T1").await;
        finish_lead(&h);
        wait_delivered(&h.runs, &run).await;
        let d = last(&h, &run, "run.delivered");
        assert_eq!((merge_of(&d).0.as_str(), &d["changed"]), ("merged", &json!(["mine.md"])), "{d}");
    }
}

/// Outside Git a run works in the folder, with no repository or worktree made; in one with no commit
/// too, and there Janus makes none.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_without_a_commit_gets_no_worktree() {
    let h = clean("direct-no-git", json!({ "T1": ["sh:a.md"], "T2": ["sh:b.md"] }));
    std::fs::remove_dir_all(h.repo.join(".git")).unwrap();
    let run = one(&h, "T1").await;
    assert!(in_folder(&h, &run));
    assert_eq!(place(&h, &run), json!({ "why": "no_git" }));
    subtask_done(&h, &run, "T1").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    assert_eq!(merge_of(&last(&h, &run, "run.delivered")).0, "in_place");
    assert!(!h.repo.join(".git").exists() && read(&h, "a.md") == "T1\n");
    assert!(!h.runs.k.cfg.layout.home().join("work/goals").join(&run).exists());

    sh(&h.repo, &["init", "-q"]);
    let run = one(&h, "T2").await;
    assert_eq!(place(&h, &run), json!({ "why": "no_commit" }));
    subtask_done(&h, &run, "T2").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    assert_eq!(worktrees(&h), 1);
    assert!(git_out(&h.repo, &["rev-list", "--all"]).is_empty() && read(&h, "b.md") == "T2\n");
}

/// A run cancelled lets go of the folder and leaves what it did there, uncommitted; paused, or cut off as
/// Janus was killed, it keeps the folder until it is over.
#[tokio::test(flavor = "multi_thread")]
async fn the_folder_is_free_once_the_run_is_over_and_not_before() {
    let mut h = clean("direct-over", json!({ "T1": ["sh:notes.md,never"], "T2": ["ok"] }));
    let top = h.repo.real_path().unwrap();
    let before = commits(&h);
    let run = one(&h, "T1").await;
    wrote(&h, "notes.md").await;
    let held = |h: &Harness| h.runs.at_work_there(&top, "");
    assert_eq!(held(&h).as_deref(), Some("测试"));
    assert_eq!(h.runs.at_work_there(&top, &run), None, "it is not in its own way");
    act(&h, &run, json!({ "type": "pause" }));
    wait_until(&h.runs, &run, "paused", |e| has(e, "run.paused")).await;
    assert!(held(&h).is_some(), "paused, it goes on there");

    restarted(&mut h).await;
    assert!(held(&h).is_some(), "it can be continued: {}", status(&h.runs, &run));
    let second = one(&h, "T2").await;
    assert_eq!(place(&h, &second)["why"], "at_work");

    request_action(&h.runs, &run, &req(json!({ "type": "resumeRun" }))).await.ok().unwrap();
    wait_live(&h.runs, &run).await;
    act(&h, &run, json!({ "type": "cancel" }));
    wait_status(&h.runs, &run, "cancelled").await;
    // Its agent may still write until its process is gone.
    assert!(settle(&h.runs, Duration::from_secs(30), || held(&h).is_none()).await, "free once its agent is gone");
    assert_eq!((commits(&h), read(&h, "notes.md")), (before, "T1\n".into()), "what it did stays");
    let third = one(&h, "T2").await;
    assert_eq!(place(&h, &third), json!({ "why": "uncommitted", "files": 1 }));
}

/// Janus killed while the run works and started again: the run goes on in the folder, and what was changed there
/// before, meanwhile and after is committed.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_cut_off_goes_on_in_the_folder() {
    for touched in [false, true] {
        let mut h = clean(&format!("direct-cut-{touched}"), json!({ "T1": ["sh:notes.md,never", "sh:more.md"] }));
        let before = commits(&h);
        let run = one(&h, "T1").await;
        wrote(&h, "notes.md").await;
        stop_runs(&h.runs).await;
        if touched {
            std::fs::write(h.repo.join("notes.md"), "T1\nmine\n").unwrap();
        }
        restarted(&mut h).await;
        request_action(&h.runs, &run, &req(json!({ "type": "resumeRun" }))).await.ok().unwrap();
        subtask_done(&h, &run, "T1").await;
        finish_lead(&h);
        wait_delivered(&h.runs, &run).await;
        assert!(in_folder(&h, &run));
        let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
        assert_eq!((state.as_str(), commits(&h)), ("merged", before + 1), "{note}");
        assert_eq!(committed(&h), ["more.md", "notes.md"]);
        assert_eq!(read(&h, "notes.md"), if touched { "T1\nmine\n" } else { "T1\n" });
    }
}

/// The person switches branches while the run works in their folder: nothing goes on the branch they are on
/// now, nor on the one it started on, and the delivery says so.
#[tokio::test(flavor = "multi_thread")]
async fn another_branch_checked_out_meanwhile_gets_no_commit() {
    let h = clean("direct-switched", json!({ "T1": ["sh:notes.md,t1-go"] }));
    let (branch, before) = (git_branch(&h.repo), commits(&h));
    let run = one(&h, "T1").await;
    wrote(&h, "notes.md").await;
    sh(&h.repo, &["switch", "-q", "-c", "elsewhere"]);
    release(&h, "t1-go", "");
    subtask_done(&h, &run, "T1").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
    assert_eq!(state, "blocked", "{note}");
    assert!(note.contains(&branch) && note.contains("elsewhere"), "{note}");
    assert_eq!((commits(&h), status_of(&h)), (before, "?? notes.md\n".into()));
    assert_eq!(git_out(&h.repo, &["rev-parse", &branch]), git_out(&h.repo, &["rev-parse", "HEAD"]));
}

/// What is left unfinished keeps the changes uncommitted until the person asks, and then they are
/// committed with the issue let be.
#[tokio::test(flavor = "multi_thread")]
async fn work_with_an_open_issue_is_committed_when_the_person_asks() {
    let h = clean("direct-held", json!({ "T1": ["sh:notes.md"], "C1": ["still"], "C2": ["still"] }));
    let before = commits(&h);
    let run = one(&h, "T1").await;
    subtask_done(&h, &run, "T1").await;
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
    let d = last(&h, &run, "run.delivered");
    assert_eq!((merge_of(&d).0.as_str(), commits(&h)), ("held", before), "{d}");
    assert_eq!(status_of(&h), "?? notes.md\n");
    let (text, err) = tool(&h.runs, &run, "lead", "merge", json!({ "message": "nobody" })).await;
    assert!(err && commits(&h) == before, "not without the person's words: {text}");

    act_on(&h.runs, &run, json!({ "type": "message", "member": "lead", "text": "就这样提交" }));
    let id = last(&h, &run, "user.message")["id"].clone();
    let (text, err) = tool(&h.runs, &run, "lead", "merge", json!({ "message": id })).await;
    assert!(!err, "{text}");
    assert_eq!((commits(&h), committed(&h)), (before + 1, vec!["notes.md".to_string()]));
    assert_eq!(last(&h, &run, "run.merged")["acceptedIssues"], json!(["I1"]));
}

/// What a critique in the folder finds is sent back and committed with the rest, once.
#[tokio::test(flavor = "multi_thread")]
async fn critiqued_work_is_committed_once_with_its_fixes() {
    let script = json!({ "T1": ["sh:notes.md", "sh:notes.md"], "C1": ["find:T1"], "C2": ["ok"] });
    let h = clean("direct-critique", script);
    let before = commits(&h);
    let run = one(&h, "T1").await;
    subtask_done(&h, &run, "T1").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let ran =
        |id: &str| evs.iter().filter(|e| e.kind == "subtask.succeeded" && e.subtask.as_deref() == Some(id)).count();
    assert_eq!((ran("C1"), ran("T1")), (1, 2), "critiqued, then done again");
    let d = last(&h, &run, "run.delivered");
    assert_eq!((merge_of(&d).0.as_str(), &d["changed"]), ("merged", &json!(["notes.md"])), "{d}");
    assert_eq!((commits(&h), committed(&h)), (before + 1, vec!["notes.md".to_string()]));
    assert_eq!((read(&h, "notes.md"), status_of(&h)), ("T1\nT1\n".into(), String::new()));
}

/// The lead commits its work itself: the delivery adds no commit of its own and says where the work is.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_lead_committed_is_not_committed_again() {
    let h = clean("direct-by-lead", json!({ "T1": ["ok"] }));
    let run = one(&h, "T1").await;
    subtask_done(&h, &run, "T1").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    lead_idle(&h.runs, &run).await;
    let before = commits(&h);
    request_action(&h.runs, &run, &person("[write lead.md] [commit]")).await.ok().unwrap();
    deliveries(&h, &run, 2).await;
    assert_eq!((commits(&h), status_of(&h)), (before + 1, String::new()));
    let d = last(&h, &run, "run.delivered");
    assert_eq!(merge_of(&d).0, "merged", "{d}");
}

/// What Claude Code notes of the person's answers in their folder is in no commit and keeps no later run
/// out of it.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_own_settings_are_not_committed() {
    let settings = ".claude/settings.local.json";
    let h = clean(
        "direct-settings",
        json!({ "T1": ["sh:notes.md", "ok"], "T2": [format!("edit:{settings}")], "T3": ["ok"] }),
    );
    sh(&h.repo, &["config", "core.excludesFile", "/dev/null"]);
    std::fs::create_dir_all(h.repo.join(".claude")).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    subtask_done(&h, &run, "T1").await;
    subtask_done(&h, &run, "T2").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
    assert_eq!((state.as_str(), committed(&h)), ("merged", vec!["notes.md".to_string()]), "{note}");
    assert!(h.repo.join(settings).exists() && !note.contains("settings"), "{note}");
    let next = one(&h, "T3").await;
    assert!(in_folder(&h, &next), "{}", place(&h, &next));
}

/// The person commits themselves what Janus left uncommitted: the delivery says it is committed, also when
/// Janus was started anew meanwhile; half of it committed changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_commits_themselves_is_seen() {
    for anew in [false, true] {
        let mut h = clean(&format!("direct-theirs-{anew}"), json!({ "T1": ["sh:a.md"], "T2": ["sh:b.md,t2-go"] }));
        let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
        subtask_done(&h, &run, "T1").await;
        wrote(&h, "a.md").await;
        // One version staged and another in the folder: a commit would lose the staged one.
        std::fs::write(h.repo.join("a.md"), "T1\nmine\n").unwrap();
        sh(&h.repo, &["add", "a.md"]);
        std::fs::write(h.repo.join("a.md"), "T1\nmine\nmore\n").unwrap();
        release(&h, "t2-go", "");
        subtask_done(&h, &run, "T2").await;
        finish_lead(&h);
        wait_delivered(&h.runs, &run).await;
        let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
        assert_eq!((state.as_str(), note.contains("a.md") && note.contains("暂存")), ("blocked", true), "{note}");
        assert_eq!((read(&h, "a.md"), status_of(&h)), ("T1\nmine\nmore\n".into(), "AM a.md\n?? b.md\n".into()));
        lead_idle(&h.runs, &run).await;
        if anew {
            restarted(&mut h).await;
        }
        for (file, seen) in [("a.md", false), ("b.md", true)] {
            sh(&h.repo, &["add", file]);
            sh(&h.repo, &["commit", "-q", "-m", file]);
            h.runs.merge_waiting().await;
            assert_eq!(has(&events(&h.runs, &run), "run.merged"), seen, "{file}");
        }
        let merged = last(&h, &run, "run.merged");
        assert_eq!(merged["result"], json!(git_out(&h.repo, &["rev-parse", "HEAD"]).trim()), "{merged}");
        assert!(merged["note"].as_str().unwrap().contains("已经提交在"), "{merged}");
        h.runs.merge_waiting().await;
        assert_eq!(data_of(&events(&h.runs, &run), "run.merged").len(), 1, "once");
    }
}

/// A run of whose file `a.md` the person staged another version: delivered with nothing committed.
async fn left_uncommitted(name: &str) -> (Harness, String) {
    let h = clean(name, json!({ "T1": ["sh:a.md", "sh:b.md"], "T2": ["sh:b.md,t2-go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    subtask_done(&h, &run, "T1").await;
    wrote(&h, "a.md").await;
    // One version staged and another in the folder: a commit would lose the staged one.
    std::fs::write(h.repo.join("a.md"), "T1\nmine\n").unwrap();
    sh(&h.repo, &["add", "a.md"]);
    std::fs::write(h.repo.join("a.md"), "T1\nmine\nmore\n").unwrap();
    release(&h, "t2-go", "");
    subtask_done(&h, &run, "T2").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    lead_idle(&h.runs, &run).await;
    assert_eq!(merge_of(&last(&h, &run, "run.delivered")).0, "blocked");
    (h, run)
}

fn commit(h: &Harness, file: &str) {
    std::fs::write(h.repo.join(file), "x\n").unwrap();
    sh(&h.repo, &["add", file]);
    sh(&h.repo, &["commit", "-q", "-m", file]);
}

/// The person put away what a run left uncommitted: its log is read once, however often the branch moves
/// on after that, and the day they bring it back and commit it is still seen.
#[tokio::test(flavor = "multi_thread")]
async fn a_result_put_away_is_not_read_again_and_not_forgotten() {
    let (h, run) = left_uncommitted("direct-away").await;
    sh(&h.repo, &["stash", "push", "-q", "-u"]);
    commit(&h, "other.md");
    h.runs.merge_waiting().await;
    // Whoever reads which files it changed from now on finds none.
    let own = "UPDATE events SET data = json_set(data, '$.changed', json('[]')) WHERE record_id = ?1 AND type = 'run.delivered'";
    assert!(h.runs.k.db.conn().execute(own, [&run]).unwrap() > 0);
    for file in ["more.md", "again.md"] {
        commit(&h, file);
        h.runs.merge_waiting().await;
        assert!(!has(&events(&h.runs, &run), "run.merged"));
    }
    sh(&h.repo, &["stash", "pop", "-q"]);
    sh(&h.repo, &["add", "a.md", "b.md"]);
    sh(&h.repo, &["commit", "-q", "-m", "back"]);
    h.runs.merge_waiting().await;
    let merged = last(&h, &run, "run.merged");
    assert_eq!(merged["result"], json!(git_out(&h.repo, &["rev-parse", "HEAD"]).trim()), "{merged}");
}

/// The person committed one of the files and threw the other away after: nothing of it is left to commit,
/// though the branch did not move again.
#[tokio::test(flavor = "multi_thread")]
async fn a_result_half_committed_and_half_thrown_away_is_committed() {
    let (h, run) = left_uncommitted("direct-half").await;
    sh(&h.repo, &["add", "a.md"]);
    sh(&h.repo, &["commit", "-q", "-m", "half"]);
    for _ in 0..2 {
        h.runs.merge_waiting().await;
        assert!(!has(&events(&h.runs, &run), "run.merged"));
    }
    std::fs::remove_file(h.repo.join("b.md")).unwrap();
    h.runs.merge_waiting().await;
    assert!(has(&events(&h.runs, &run), "run.merged"));
}

/// The chats in the person's folder, as goal runs hear of them: one, in a turn or not.
struct AChat(std::sync::atomic::AtomicBool);

impl janus_ports::FolderWork for AChat {
    fn chat_at_work(&self, _: &Path) -> Option<String> {
        self.0.load(std::sync::atomic::Ordering::SeqCst).then(|| "随口一问".into())
    }
}

/// A chat is in the middle of a turn in the folder as the run delivers: nothing is committed, since that would take
/// in what the chat has half done, and the delivery says who it waits for. The turn over, all of it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_delivery_waits_for_a_chat_at_work_in_the_folder() {
    let h = clean("direct-chat", json!({ "T1": ["sh:notes.md,t1-go"] }));
    let chat = Arc::new(AChat(true.into()));
    let chats: Arc<dyn janus_ports::FolderWork> = chat.clone();
    let before = commits(&h);
    let run = one(&h, "T1").await;
    assert!(in_folder(&h, &run));
    // It begins its turn after the run got the folder.
    h.runs.meet_chats(Arc::downgrade(&chats));
    std::fs::write(h.repo.join("chat.md"), "half\n").unwrap();
    release(&h, "t1-go", "");
    subtask_done(&h, &run, "T1").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    lead_idle(&h.runs, &run).await;
    let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
    assert_eq!((state.as_str(), note.contains("随口一问")), ("waiting", true), "{note}");
    h.runs.merge_waiting().await;
    assert_eq!((commits(&h), status_of(&h)), (before, "?? chat.md\n?? notes.md\n".into()));

    std::fs::write(h.repo.join("chat.md"), "all\n").unwrap();
    chat.0.store(false, std::sync::atomic::Ordering::SeqCst);
    h.runs.merge_waiting().await;
    assert_eq!((commits(&h), committed(&h)), (before + 1, vec!["chat.md".to_string(), "notes.md".into()]));
    let merged = last(&h, &run, "run.merged");
    assert!(merged["note"].as_str().unwrap().contains("共 2 个文件"), "{merged}");
    h.runs.merge_waiting().await;
    assert_eq!(data_of(&events(&h.runs, &run), "run.merged").len(), 1, "once");
}

/// A delivered run goes on in the folder while the next one works there: it does not commit what that one has half
/// done. Whoever is last commits the work of both, and the other's result is said to be on the branch.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_runs_in_the_folder_the_last_commits_for_both() {
    let h = clean("direct-both", json!({ "T1": ["sh:one.md"], "T2": ["sh:two.md,t2-go"] }));
    let first = one(&h, "T1").await;
    subtask_done(&h, &first, "T1").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &first).await;
    lead_idle(&h.runs, &first).await;
    let second = one(&h, "T2").await;
    assert!(in_folder(&h, &second));
    wrote(&h, "two.md").await;
    let before = commits(&h);
    request_action(&h.runs, &first, &person("[write lead.md]")).await.ok().unwrap();
    deliveries(&h, &first, 2).await;
    let (state, note) = merge_of(&last(&h, &first, "run.delivered"));
    assert_eq!((state.as_str(), commits(&h)), ("waiting", before), "{note}");
    assert_eq!(status_of(&h), "?? lead.md\n?? two.md\n");

    release(&h, "t2-go", "");
    subtask_done(&h, &second, "T2").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &second).await;
    lead_idle(&h.runs, &second).await;
    assert!(
        settle(&h.runs, Duration::from_secs(30), || data_of(&events(&h.runs, &first), "run.merged").len() == 2).await
    );
    assert_eq!((commits(&h), committed(&h)), (before + 1, vec!["lead.md".to_string(), "two.md".into()]));
    assert_eq!(status_of(&h), "");
}
