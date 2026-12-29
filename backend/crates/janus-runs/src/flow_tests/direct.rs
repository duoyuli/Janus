//! Runs that change the person's folder itself: a clean
//! repository nobody else works in gets no copy, and a delivery commits what the run changed and
//! nothing else; who comes second gets a copy, whose result waits until the first is over; and
//! whatever becomes of the run, the person's files stay as they are and the folder is free again.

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

/// The subtask that stays at work on `file` has changed it, and Janus saw it did.
async fn seen(h: &Harness, run: &str, file: &str) {
    wait_until(&h.runs, run, file, |e| data_of(e, "run.own_files").iter().any(|d| !d["changed"][file].is_null())).await;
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

/// A clean repository: the run works in the folder with no worktree, its subtasks side by side, and the
/// delivery adds one commit with the files they changed. What the person staged and wrote meanwhile
/// is in no commit and as it was. Work after the delivery is another commit, a turn that only
/// talks none, and the folder is free in between.
#[tokio::test(flavor = "multi_thread")]
async fn a_clean_folder_is_changed_itself_and_committed_on_delivery() {
    let h = clean("direct", json!({ "T1": ["sh:notes.md,t1-go"], "T2": ["edit:README.md"] }));
    let before = commits(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    assert!(in_folder(&h, &run));
    assert_eq!(place(&h, &run), json!({ "why": "clean" }));
    assert_eq!(worktrees(&h), 1);
    seen(&h, &run, "notes.md").await;
    subtask_done(&h, &run, "T2").await;
    std::fs::write(h.repo.join("mine.txt"), "staged\n").unwrap();
    sh(&h.repo, &["add", "mine.txt"]);
    std::fs::write(h.repo.join("idea.txt"), "an idea\n").unwrap();
    release(&h, "t1-go", "");
    subtask_done(&h, &run, "T1").await;
    assert_eq!(commits(&h), before, "nothing before the delivery");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;

    let d = last(&h, &run, "run.delivered");
    assert_eq!(merge_of(&d).0, "merged", "{d}");
    assert_eq!(d["changed"], json!(["README.md", "notes.md"]));
    assert_eq!((commits(&h), committed(&h)), (before + 1, vec!["README.md".to_string(), "notes.md".into()]));
    assert_eq!(status_of(&h), "A  mine.txt\n?? idea.txt\n", "the person's stay as they were");
    let (_, note) = merge_of(&d);
    assert!(note.contains("只含这个任务改的 2 个文件") && note.contains("你同时在改的 idea.txt、mine.txt"), "{note}");
    assert_eq!((read(&h, "notes.md"), read(&h, "README.md")), ("T1\n".into(), "test\nT2\n".into()));
    let merged = last(&h, &run, "run.merged");
    assert_eq!(merged["commit"], json!(git_out(&h.repo, &["rev-parse", "HEAD"]).trim()), "{merged}");
    assert!(!h.runs.k.cfg.layout.home().join("work/goals").join(&run).exists(), "no copy anywhere");

    lead_idle(&h.runs, &run).await;
    assert_eq!(h.runs.at_work_there(&h.repo.real_path().unwrap(), ""), None, "free once delivered");
    request_action(&h.runs, &run, &person("[write lead.md]")).await.ok().unwrap();
    deliveries(&h, &run, 2).await;
    assert_eq!((commits(&h), committed(&h)), (before + 2, vec!["lead.md".to_string()]));
    lead_idle(&h.runs, &run).await;
    request_action(&h.runs, &run, &person("谢谢")).await.ok().unwrap();
    lead_idle(&h.runs, &run).await;
    assert_eq!(commits(&h), before + 2);
    assert_eq!(status_of(&h), "A  mine.txt\n?? idea.txt\n");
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
    seen(&h, &first, "first.md").await;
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

/// The person writes in a file the run changed too, while it works: nothing is committed, what they wrote is
/// there, and the delivery names the file. Asked to commit, Janus still does not guess.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_the_person_changed_too_is_not_committed() {
    let h = clean("direct-shared", json!({ "T1": ["sh:notes.md"], "T2": ["sh:other.md,t2-go"] }));
    let before = commits(&h);
    let subtasks = json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))]);
    let run = start(&h, subtasks).await;
    subtask_done(&h, &run, "T1").await;
    seen(&h, &run, "notes.md").await;
    std::fs::write(h.repo.join("notes.md"), "T1\nmine\n").unwrap();
    release(&h, "t2-go", "");
    subtask_done(&h, &run, "T2").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
    assert_eq!(state, "blocked", "{note}");
    assert!(note.contains("notes.md") && !note.contains("other.md"), "{note}");
    assert_eq!((commits(&h), read(&h, "notes.md")), (before, "T1\nmine\n".into()));
    assert_eq!(status_of(&h), "?? notes.md\n?? other.md\n", "nor half of it");

    lead_idle(&h.runs, &run).await;
    act_on(&h.runs, &run, json!({ "type": "message", "member": "lead", "text": "提交吧" }));
    let id = last(&h, &run, "user.message")["id"].clone();
    let (text, err) = tool(&h.runs, &run, "lead", "merge", json!({ "message": id })).await;
    assert!(err && text.contains("notes.md"), "{text}");
    assert_eq!((commits(&h), read(&h, "notes.md")), (before, "T1\nmine\n".into()));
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

/// Makes git take long to tell what changed in `h`'s repository, as in a large one or on Windows.
fn slow(h: &Harness) {
    slow_by(h, Duration::from_millis(200));
}

fn slow_by(h: &Harness, by: Duration) {
    let (fast, looks) = (h.dir.join("fast"), h.dir.join("looks"));
    let wait = format!(
        "test -e '{}' || {{ echo >> '{}'; sleep {}; }}; cat",
        fast.display(),
        looks.display(),
        by.as_secs_f64()
    );
    sh(&h.repo, &["config", "filter.slow.clean", &wait]);
    std::fs::write(h.repo.join(".gitattributes"), "slow.txt filter=slow\n").unwrap();
    std::fs::write(h.repo.join("slow.txt"), "x\n").unwrap();
    sh(&h.repo, &["add", "-A"]);
    sh(&h.repo, &["commit", "-q", "-m", "slow"]);
    // Written again as it was: git reads it through the filter each time it is asked what changed.
    let file = std::fs::File::options().write(true).open(h.repo.join("slow.txt")).unwrap();
    file.set_modified(std::time::SystemTime::now() + Duration::from_secs(60)).unwrap();
    let start_of = std::time::Instant::now();
    janus_base::files::differing(&h.repo).unwrap();
    assert!(start_of.elapsed() > by, "it is slow");
}

/// In a repository git takes long to look over, a command writes while Janus still looks because it began:
/// that is the command's all the same, and an edit's.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_command_writes_during_a_slow_look_is_its_own() {
    let h = clean("direct-slow-look", json!({ "T1": ["sh:one.md"], "T2": ["edit:two.md"], "T3": ["sh:one.md"] }));
    slow(&h);
    std::fs::write(h.dir.join("fake/command-takes"), "0.1").unwrap();
    let after = |id: &str| json!({ "deps": [id] });
    let subtasks =
        json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", after("T1")), subtask("T3", "m2", after("T2"))]);
    let run = start(&h, subtasks).await;
    subtask_done(&h, &run, "T3").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
    assert_eq!((state.as_str(), committed(&h)), ("merged", vec!["one.md".to_string(), "two.md".into()]), "{note}");
}

/// The person writes in the run's file as a command of the run's was just over and Janus still looks, as
/// a slow look gives time for: told by when the file was written, here a while ahead.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_written_after_a_command_is_not_the_commands() {
    let h = clean("direct-after", json!({ "T1": ["sh:notes.md,t1-go"], "T2": ["sh:other.md"] }));
    let before = commits(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({ "deps": ["T1"] }))])).await;
    seen(&h, &run, "notes.md").await;
    wait_until(&h.runs, &run, "the command is over", |e| has(e, "tool.call")).await;
    std::fs::write(h.repo.join("notes.md"), "T1\nmine\n").unwrap();
    let file = std::fs::File::options().write(true).open(h.repo.join("notes.md")).unwrap();
    file.set_modified(std::time::SystemTime::now() + Duration::from_secs(60)).unwrap();
    release(&h, "t1-go", "");
    subtask_done(&h, &run, "T2").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
    assert_eq!((state.as_str(), note.contains("notes.md")), ("blocked", true), "{note}");
    assert_eq!((commits(&h), read(&h, "notes.md")), (before, "T1\nmine\n".into()));
}

/// Janus heard that a command is over while it was looking already, and the person writes in the command's
/// file before its own look gets its turn: that is after the command too.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_written_as_the_look_at_a_command_waits_is_not_the_commands() {
    let h = clean("direct-queued", json!({ "T1": ["sh:notes.md,t1-go"] }));
    std::fs::write(h.dir.join("fake/command-takes"), "1").unwrap();
    let before = commits(&h);
    let run = one(&h, "T1").await;
    wait_until(&h.runs, &run, "the command is out", |e| {
        e.iter().any(|e| e.kind == "tool.started" && e.subtask.is_some())
    })
    .await;
    let held = h.runs.run(&run).unwrap();
    tokio::task::spawn_blocking({
        let notes = h.repo.join("notes.md");
        move || {
            let direct = held.direct.as_ref().unwrap();
            direct.as_a_look_goes_on(|| {
                let end = std::time::Instant::now() + Duration::from_secs(30);
                while direct.calls().0 > 0 {
                    assert!(std::time::Instant::now() < end, "the command is out still");
                    std::thread::sleep(Duration::from_millis(20));
                }
                assert_eq!(std::fs::read_to_string(&notes).unwrap(), "T1\n");
                std::fs::write(&notes, "T1\nmine\n").unwrap();
            })
        }
    })
    .await
    .unwrap();
    wait_until(&h.runs, &run, "the look", |e| has(e, "tool.call")).await;
    release(&h, "t1-go", "");
    subtask_done(&h, &run, "T1").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
    assert_eq!((state.as_str(), note.contains("notes.md")), ("blocked", true), "{note}");
    assert_eq!((commits(&h), read(&h, "notes.md")), (before, "T1\nmine\n".into()));
}

/// A call of one member's is over and a command of another's begins and writes, both before Janus looks again:
/// the look at the first leaves what the second wrote to the second's. What the person wrote in between is theirs.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_command_writes_as_anothers_call_waits_for_a_look_is_its_own() {
    for (first, mine) in [("edit", false), ("sh", false), ("sh", true)] {
        let script = json!({ "T1": [format!("{first}:README.md")], "T2": ["sh:notes.md"] });
        let h = clean(&format!("direct-both-{first}-{mine}"), script);
        let fake = |name: &str| h.dir.join("fake").join(name);
        let (edits, hold) = (fake("hold-README.md"), fake("hold-notes.md"));
        std::fs::write(&hold, "").unwrap();
        if first == "edit" {
            std::fs::write(&edits, "").unwrap();
        }
        std::fs::write(fake("command-takes"), "2").unwrap();
        let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
        wait_logged(&h, "T2 sh:notes.md").await;
        let held = h.runs.run(&run).unwrap();
        let out = usize::from(first == "sh");
        wait_logged(&h, &format!("T1 {first}:README.md")).await;
        eventually("the first is out", || held.direct.as_ref().unwrap().calls().0 == out).await;
        let (notes, readme) = (h.repo.join("notes.md"), h.repo.join("README.md"));
        tokio::task::spawn_blocking(move || {
            let direct = held.direct.as_ref().unwrap();
            let until = |what: &str, is: &dyn Fn() -> bool| {
                let end = std::time::Instant::now() + Duration::from_secs(30);
                while !is() {
                    assert!(std::time::Instant::now() < end, "{what}");
                    std::thread::sleep(Duration::from_millis(20));
                }
            };
            direct.as_a_look_goes_on(|| {
                let _ = std::fs::remove_file(&edits);
                until("the first is over", &|| direct.calls() == (0, true, 0));
                if mine {
                    std::fs::write(&readme, "test\nT1\nmine\n").unwrap();
                    std::thread::sleep(Duration::from_millis(1500));
                }
                std::fs::remove_file(&hold).unwrap();
                until("the second begins", &|| direct.calls() == (0, true, 1));
                until("it wrote", &|| std::fs::read_to_string(&notes).is_ok_and(|s| s == "T2\n"));
            });
        })
        .await
        .unwrap();
        subtask_done(&h, &run, "T2").await;
        finish_lead(&h);
        wait_delivered(&h.runs, &run).await;
        let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
        if mine {
            assert_eq!(
                (state.as_str(), note.contains("README.md"), note.contains("notes.md")),
                ("blocked", true, false),
                "{note}"
            );
        } else {
            assert_eq!(
                (state.as_str(), committed(&h)),
                ("merged", vec!["README.md".to_string(), "notes.md".into()]),
                "{note}"
            );
        }
    }
}

/// The person wrote in a file while nobody worked, and the lead then edits it: theirs is not
/// committed as the run's.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_wrote_between_turns_is_not_the_runs() {
    let h = clean("direct-between", json!({ "T1": ["sh:notes.md"] }));
    let run = one(&h, "T1").await;
    subtask_done(&h, &run, "T1").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    lead_idle(&h.runs, &run).await;
    let before = commits(&h);
    std::fs::write(h.repo.join("notes.md"), "T1\nmine\n").unwrap();
    std::fs::write(h.dir.join("fake/write-after"), "3").unwrap();
    request_action(&h.runs, &run, &person("[write notes.md]")).await.ok().unwrap();
    deliveries(&h, &run, 2).await;
    let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
    assert_eq!((state.as_str(), note.contains("notes.md")), ("blocked", true), "{note}");
    assert_eq!((commits(&h), read(&h, "notes.md")), (before, "T1\nmine\nfollow-up\n".into()));
}

/// The person writes in the run's file while nobody works, right before a turn that changes it too, and
/// Janus is slow to look and resting from its last look: it has looked before the turn begins, the lead's, a
/// member's or that of a run paused and resumed.
async fn written_before(turn: &str) {
    written_as_janus_looks(turn, Duration::from_millis(200), false).await;
}

/// The same where one look takes longer than word of an edit does.
async fn written_before_a_long_look(turn: &str) {
    written_as_janus_looks(turn, Duration::from_millis(1200), false).await;
}

/// `during`: as the look before the turn goes on, which may have passed the file already.
async fn written_as_janus_looks(turn: &str, long: Duration, during: bool) {
    let script = json!({ "T1": ["sh:notes.md"], "T2": ["sh:notes.md"], "T3": ["sh:notes.md"] });
    let h = clean(&format!("direct-before-{turn}-{}-{during}", long.as_millis()), script);
    slow_by(&h, long);
    let fast = h.dir.join("fast");
    std::fs::write(&fast, "").unwrap();
    let before = commits(&h);
    let run = one(&h, "T1").await;
    subtask_done(&h, &run, "T1").await;
    let mine = || {
        let (notes, looks) = (h.repo.join("notes.md"), h.dir.join("looks"));
        let write = move || std::fs::write(&notes, "T1\nmine\n").unwrap();
        if !during {
            write();
        }
        std::fs::remove_file(&fast).unwrap();
        tokio::task::spawn_blocking(move || {
            if during {
                let end = std::time::Instant::now() + Duration::from_secs(30);
                while !looks.exists() {
                    assert!(std::time::Instant::now() < end, "nobody looks");
                    std::thread::sleep(Duration::from_millis(10));
                }
                write();
            }
        })
    };
    // The look at what T1 did is over, and nobody looks for a while.
    let resting = Duration::from_millis(1500);
    let mut start_of = before;
    let wrote;
    match turn {
        "lead" => {
            finish_lead(&h);
            wait_delivered(&h.runs, &run).await;
            lead_idle(&h.runs, &run).await;
            start_of = commits(&h);
            tokio::time::sleep(resting).await;
            wrote = mine();
            request_action(&h.runs, &run, &person("[write notes.md]")).await.ok().unwrap();
            deliveries(&h, &run, 2).await;
        }
        "member" => {
            tokio::time::sleep(resting).await;
            wrote = mine();
            plan(&h, &run, json!([subtask("T2", "m2", json!({}))])).await;
            subtask_done(&h, &run, "T2").await;
            std::fs::write(&fast, "").unwrap();
            finish_lead(&h);
            wait_delivered(&h.runs, &run).await;
        }
        _ => {
            act(&h, &run, json!({ "type": "pause" }));
            wait_until(&h.runs, &run, "paused", |e| has(e, "run.paused")).await;
            plan(&h, &run, json!([subtask("T3", "m2", json!({}))])).await;
            tokio::time::sleep(resting).await;
            wrote = mine();
            act(&h, &run, json!({ "type": "resume" }));
            subtask_done(&h, &run, "T3").await;
            std::fs::write(&fast, "").unwrap();
            finish_lead(&h);
            wait_delivered(&h.runs, &run).await;
        }
    }
    wrote.await.unwrap();
    let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
    assert_eq!((state.as_str(), note.contains("notes.md")), ("blocked", true), "{turn}: {note}");
    assert_eq!(commits(&h), start_of, "{turn}");
    assert!(read(&h, "notes.md").starts_with("T1\nmine\n"), "{turn}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_written_before_a_turn_of_the_lead_is_seen() {
    written_before("lead").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_written_before_a_members_turn_is_seen() {
    written_before("member").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_written_before_a_resumed_turn_is_seen() {
    written_before("resumed").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_written_before_a_turn_of_the_lead_is_seen_by_a_long_look() {
    written_before_a_long_look("lead").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_written_before_a_members_turn_is_seen_by_a_long_look() {
    written_before_a_long_look("member").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_written_before_a_resumed_turn_is_seen_by_a_long_look() {
    written_before_a_long_look("resumed").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_written_as_the_look_before_a_turn_went_on_is_seen() {
    let long = Duration::from_millis(1200);
    let looks = ["lead", "member", "resumed"].map(|turn| tokio::spawn(written_as_janus_looks(turn, long, true)));
    for look in looks {
        look.await.unwrap();
    }
}

/// A member begins while another's edit is made and not reported yet: the look before its turn waits for
/// word of it instead of taking it for the person's.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_not_heard_of_yet_as_a_turn_begins_is_the_runs() {
    let h = clean("direct-unheard", json!({ "T1": ["sh:notes.md"], "T2": ["edit:README.md"] }));
    std::fs::write(h.dir.join("fake/edit-told-after"), "0.9").unwrap();
    let run = one(&h, "T2").await;
    let edited = || read(&h, "README.md").contains("T2");
    assert!(settle(&h.runs, Duration::from_secs(30), edited).await);
    plan(&h, &run, json!([subtask("T1", "m2", json!({}))])).await;
    subtask_done(&h, &run, "T1").await;
    subtask_done(&h, &run, "T2").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let d = last(&h, &run, "run.delivered");
    assert_eq!((merge_of(&d).0.as_str(), &d["changed"]), ("merged", &json!(["README.md", "notes.md"])), "{d}");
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
    seen(&h, &run, "notes.md").await;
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
    assert_eq!(held(&h), None);
    assert_eq!((commits(&h), read(&h, "notes.md")), (before, "T1\n".into()), "what it did stays");
    let third = one(&h, "T2").await;
    assert_eq!(place(&h, &third), json!({ "why": "uncommitted", "files": 1 }));
}

/// Janus killed while the run works and started again: the run goes on in the folder. What changed
/// meanwhile may be the person's, so none of it is committed by itself and all of it is there; what was
/// seen before is still known to be the run's.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_cut_off_goes_on_in_the_folder() {
    for touched in [false, true] {
        let mut h = clean(&format!("direct-cut-{touched}"), json!({ "T1": ["sh:notes.md,never", "sh:more.md"] }));
        let before = commits(&h);
        let run = one(&h, "T1").await;
        seen(&h, &run, "notes.md").await;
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
        if touched {
            assert_eq!((state.as_str(), commits(&h)), ("blocked", before), "{note}");
            assert_eq!(read(&h, "notes.md"), "T1\nmine\n");
        } else {
            assert_eq!((state.as_str(), commits(&h)), ("merged", before + 1), "{note}");
            assert_eq!(committed(&h), ["more.md", "notes.md"]);
        }
    }
}

/// The person switches branches while the run works in their folder: nothing goes on the branch they are on
/// now, nor on the one it started on, and the delivery says so.
#[tokio::test(flavor = "multi_thread")]
async fn another_branch_checked_out_meanwhile_gets_no_commit() {
    let h = clean("direct-switched", json!({ "T1": ["sh:notes.md,t1-go"] }));
    let (branch, before) = (git_branch(&h.repo), commits(&h));
    let run = one(&h, "T1").await;
    seen(&h, &run, "notes.md").await;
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

/// A critique in the folder sees the run's own files, not the person's, and what it finds is sent
/// back and committed with the rest, once.
#[tokio::test(flavor = "multi_thread")]
async fn critiqued_work_is_committed_once_with_its_fixes() {
    let script = json!({ "T1": ["sh:notes.md", "sh:notes.md"], "C1": ["find:T1"], "C2": ["ok"] });
    let h = clean("direct-critique", script);
    let before = commits(&h);
    let run = one(&h, "T1").await;
    subtask_done(&h, &run, "T1").await;
    std::fs::write(h.repo.join("mine.txt"), "mine\n").unwrap();
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let ran =
        |id: &str| evs.iter().filter(|e| e.kind == "subtask.succeeded" && e.subtask.as_deref() == Some(id)).count();
    assert_eq!((ran("C1"), ran("T1")), (1, 2), "critiqued, then done again");
    let d = last(&h, &run, "run.delivered");
    assert_eq!((merge_of(&d).0.as_str(), &d["changed"]), ("merged", &json!(["notes.md"])), "{d}");
    assert_eq!((commits(&h), committed(&h)), (before + 1, vec!["notes.md".to_string()]));
    assert_eq!((read(&h, "notes.md"), status_of(&h)), ("T1\nT1\n".into(), "?? mine.txt\n".into()));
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
        seen(&h, &run, "a.md").await;
        std::fs::write(h.repo.join("a.md"), "T1\nmine\n").unwrap();
        release(&h, "t2-go", "");
        subtask_done(&h, &run, "T2").await;
        finish_lead(&h);
        wait_delivered(&h.runs, &run).await;
        assert_eq!(merge_of(&last(&h, &run, "run.delivered")).0, "blocked");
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

/// A run whose one file, `a.md`, the person changed too: delivered with nothing committed.
async fn left_uncommitted(name: &str) -> (Harness, String) {
    let h = clean(name, json!({ "T1": ["sh:a.md", "sh:b.md"], "T2": ["sh:b.md,t2-go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    subtask_done(&h, &run, "T1").await;
    seen(&h, &run, "a.md").await;
    std::fs::write(h.repo.join("a.md"), "T1\nmine\n").unwrap();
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
    // Whoever reads which files were its own from now on finds none.
    let own =
        "UPDATE events SET data = '{\"changed\":{},\"clean\":[]}' WHERE record_id = ?1 AND type = 'run.own_files'";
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
struct AChat {
    in_turn: bool,
}

impl janus_ports::FolderWork for AChat {
    fn chat_at_work(&self, _: &Path) -> Option<String> {
        self.in_turn.then(|| "随口一问".into())
    }

    fn chat_in_turn(&self, _: &Path) -> bool {
        self.in_turn
    }
}

/// A chat writes in the folder while a run's command is out there, in a turn that goes on as Janus looks or
/// that came and went between two looks: it is not committed as the run's, nor is what Janus cannot tell
/// apart from it, and all of it is there.
async fn a_chat_writes_beside_a_run(name: &str, in_turn: bool) {
    let h = clean(name, json!({ "T1": ["sh:notes.md,t1-go"] }));
    std::fs::write(h.dir.join("fake/command-takes"), "3").unwrap();
    let chats: Arc<dyn janus_ports::FolderWork> = Arc::new(AChat { in_turn });
    let before = commits(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    assert!(in_folder(&h, &run));
    // It begins its turn after the run got the folder.
    h.runs.meet_chats(Arc::downgrade(&chats));
    wait_until(&h.runs, &run, "the command is out", |e| has(e, "tool.call")).await;
    std::fs::write(h.repo.join("chat.md"), "the chat's\n").unwrap();
    if !in_turn {
        janus_ports::GoalRuns::chat_was_there(&*h.runs, &h.repo.real_path().unwrap());
    }
    release(&h, "t1-go", "");
    subtask_done(&h, &run, "T1").await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let (state, note) = merge_of(&last(&h, &run, "run.delivered"));
    let expected = if in_turn { ("blocked", before) } else { ("merged", before + 1) };
    assert_eq!((state.as_str(), commits(&h)), expected, "{note}");
    assert!(!committed(&h).contains(&"chat.md".to_string()), "{note}");
    assert_eq!((read(&h, "chat.md"), read(&h, "notes.md")), ("the chat's\n".into(), "T1\n".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_chat_writes_in_its_turn_is_not_the_runs() {
    a_chat_writes_beside_a_run("direct-chat-in-turn", true).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_chat_wrote_between_two_looks_is_not_the_runs() {
    a_chat_writes_beside_a_run("direct-chat-was-there", false).await;
}
