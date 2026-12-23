//! Flow tests of what goes back to be fixed and what does not
//! (docs/domains/20261031-run_lifecycle.md#issues): what whoever did the work says is missing is told to the
//! person and starts no rework, unless whoever critiques it says it can be closed and has to be; and only those named
//! work again, side by side unless one follows another.

use super::*;

const THREE: &[(&str, bool)] = &[("lead", false), ("m1", true), ("m2", true)];

fn started(evs: &[Event], id: &str, n: i64) -> Option<Value> {
    let of = |e: &&Event| e.kind == "attempt.started" && e.subtask.as_deref() == Some(id) && e.attempt == Some(n);
    evs.iter().find(of).and_then(|e| e.data.clone())
}

/// The subtasks sent back, in order.
fn reopened(evs: &[Event]) -> Vec<&str> {
    evs.iter().filter(|e| e.kind == "subtask.reopened").filter_map(|e| e.subtask.as_deref()).collect()
}

fn finished(evs: &[Event], id: &str) -> usize {
    evs.iter().filter(|e| e.kind == "subtask.succeeded" && e.subtask.as_deref() == Some(id)).count()
}

fn delivered(evs: &[Event]) -> Value {
    data_of(evs, "run.delivered").pop().expect("a delivery")
}

fn over(h: &Harness, runs: &Runs, run: &str) {
    if let Some(run) = runs.run(run) {
        run.hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run of `subtasks` ended by its lead once they are done, in fake agents that go by `script`.
async fn done(name: &str, members: &[(&str, bool)], subtasks: &[(&str, &[&str])], script: Value) -> (Harness, String) {
    let h = harness(name, members, script);
    let defs: Vec<Value> = subtasks
        .iter()
        .enumerate()
        .map(|(i, (id, deps))| subtask(id, members[1 + i % (members.len() - 1)].0, json!({ "deps": deps })))
        .collect();
    let run = start(&h, json!(defs)).await;
    wait_until(&h.runs, &run, "all done", |e| subtasks.iter().all(|(id, _)| finished(e, id) == 1)).await;
    finish_lead(&h);
    (h, run)
}

/// The shape of the run this rule comes from: eight subtasks, each saying what it could not find, every one built on
/// the one before. Sent back by the old rule, all eight worked again after each round, one after another; now
/// only the two that whoever critiqued it named do, once, and beside each other though one builds on the other.
#[tokio::test(flavor = "multi_thread")]
async fn eight_subtasks_with_gaps_send_back_only_the_two_that_are_named() {
    let ids: Vec<String> = (1..=8).map(|n| format!("T{n}")).collect();
    let mut script = json!({});
    for id in &ids {
        script[id] = json!([format!("gaps:8,{id}.md"), format!("gaps:1,{id}.md")]);
    }
    script["T2"][1] = json!("hold:t2-go");
    // I1 to I64 are what the eight said; the critique finds two more, and wants one of T5's gaps closed.
    script["C1"] = json!(["find:T2 find close:I33"]);
    let deps: Vec<Vec<&str>> = (0..8).map(|i| if i == 0 { vec![] } else { vec![ids[i - 1].as_str()] }).collect();
    let subtasks: Vec<(&str, &[&str])> = ids.iter().map(String::as_str).zip(deps.iter().map(Vec::as_slice)).collect();
    let (h, run) = done("gaps-replay", THREE, &subtasks, script).await;

    wait_until(&h.runs, &run, "T5 again while T2 is still at it", |e| finished(e, "T5") == 2).await;
    assert_eq!(finished(&events(&h.runs, &run), "T2"), 1, "T5 did not wait for it");
    release(&h, "t2-go", "");
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let gaps = data_of(&evs, "issue.raised").iter().filter(|d| d["kind"] == "gap").count();
    assert_eq!(gaps, 65, "eight each, and one more of T5's second time");
    let about = |d: &Value| d["subtask"].as_str().map(str::to_owned);
    let by_the_old_rule: std::collections::BTreeSet<String> =
        data_of(&evs, "issue.raised").iter().filter_map(about).collect();
    assert_eq!(by_the_old_rule.len(), 8, "each had something open, so each was sent back after each of two rounds");
    assert_eq!(reopened(&evs), ["T5", "T2"]);
    let sent = &data_of(&evs, "issue.sent_back")[0];
    let back = json!([{ "subtask": "T5", "issues": ["I33"] }, { "subtask": "T2", "issues": ["I65"] }]);
    assert_eq!((&sent["subtasks"], &sent["lead"]), (&back, &json!(["I66"])));
    let p = started(&evs, "T5", 2).unwrap()["prompt"].as_str().unwrap().to_string();
    assert!(p.contains("怎样算改好：I33 查到原始公告") && !p.contains("I34"), "only what is asked for: {p}");

    // The gaps nobody asked to have closed hold nothing and are told as they were put.
    let d = delivered(&evs);
    assert_eq!(merge_of(&d).0, "merged", "{d}");
    let listed = d["issues"].as_array().unwrap();
    assert!(listed.len() == 64 && listed.iter().all(|i| i["kind"] == "gap" && i["required"].is_null()), "{d}");
    assert_eq!(listed[0]["what"], "T1 第 1 次写明的缺口 1：付费数据，公开渠道查不到");
    over(&h, &h.runs, &run);
}

/// Told of nothing but gaps it says can stay, a critique ends it: no rework, no second round, merged. The person
/// reads each on the page Janus publishes, which calls none of them a problem.
#[tokio::test(flavor = "multi_thread")]
async fn gaps_alone_end_after_one_round_and_are_told() {
    let (h, run) = done("gaps-alone", THREE, &[("T1", &[])], json!({ "T1": ["gaps:2,a.md"] })).await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!((count(&evs, "critique.opened"), count(&evs, "issue.sent_back"), reopened(&evs).len()), (1, 0, 0));
    let d = delivered(&evs);
    assert_eq!((merge_of(&d).0.as_str(), d["issues"].as_array().unwrap().len()), ("merged", 2), "{d}");
    let page = data_of(&evs, "artifact.published").pop().unwrap();
    assert_eq!((&page["title"], &page["description"]), (&json!("已知缺口"), &json!("第 1 次交付：2 个已知缺口")));
    let live = h.runs.run(&run).unwrap();
    let root = h.runs.sessions.dirs(&*live).artifacts();
    let file = janus_library::artifacts::file(&root, page["artifact"].as_str().unwrap(), 1, "index.html").unwrap();
    let html = std::fs::read_to_string(file).unwrap();
    for said in ["I1 T1 第 1 次写明的缺口 1：付费数据", "查过公告和年报", "谁写明的", "value=\"要补上\""]
    {
        assert!(html.contains(said), "{said}: {html}");
    }
    assert!(!html.contains("没解决") && !html.contains("可以不改"), "{html}");

    // Delivered with once, they are not told again with the next delivery, nor judged again.
    lead_idle(&h.runs, &run).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再写一份 [write more.md]" }));
    wait_until(&h.runs, &run, "delivered again", |e| count(e, "run.delivered") == 2).await;
    let evs = events(&h.runs, &run);
    assert_eq!(delivered(&evs)["issues"], json!([]));
    let p = started(&evs, "C2", 1).unwrap()["prompt"].as_str().unwrap().to_string();
    assert!(p.contains("之前看过、照原样留着的缺口") && !p.contains("只把要补的写进 gaps"), "{p}");
    over(&h, &h.runs, &run);
}

/// The counterexample: a gap the critique wants closed goes back like what it found, is looked at again, and left
/// open after the last round it holds the merge.
#[tokio::test(flavor = "multi_thread")]
async fn a_gap_that_has_to_be_closed_goes_back_and_holds_the_merge() {
    let script = json!({ "T1": ["gaps:2,a.md", "edit:a.md"], "C1": ["close:I2"], "C2": ["still"] });
    let (h, run) = done("gaps-required", THREE, &[("T1", &[])], script).await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let required = json!({ "id": "I2", "critique": "C1", "how": "I2 查到原始公告并写上日期" });
    assert_eq!(data_of(&evs, "issue.required"), [required]);
    assert_eq!(reopened(&evs), ["T1", "T1"]);
    let why = evs.iter().find(|e| e.kind == "subtask.reopened").unwrap();
    assert!(why.text.contains("m1 自己写明的缺口，C1 认为要补上"), "who said so and why: {}", why.text);
    let p = started(&evs, "C2", 1).unwrap()["prompt"].as_str().unwrap().to_string();
    let (wrong, left) = p.split_once("之前看过、照原样留着的缺口").unwrap();
    assert!(wrong.contains("- I2：") && left.contains("- I1：") && !left.contains("I2"), "{p}");
    let d = delivered(&evs);
    let (state, note) = merge_of(&d);
    assert!(state == "held" && note.contains("1 个问题改过但还没有人确认"), "{d}");
    over(&h, &h.runs, &run);
}

/// A critique that says nothing of the gaps it is to judge is not taken, and one that names a gap that is none, or
/// says the same again as an issue, is told so.
#[tokio::test(flavor = "multi_thread")]
async fn every_gap_is_looked_at_before_a_critique_is_taken() {
    let script = json!({ "T1": ["gaps:1,a.md"], "C1": ["hold:c1-go"] });
    let (h, run) = done("gaps-judged", THREE, &[("T1", &[])], script).await;
    wait_logged(&h, "C1 hold:c1-go").await;
    let same =
        json!({ "what": "T1 第 1 次写明的缺口 1：付费数据，公开渠道查不到", "basis": "看得到", "subtask": "T1" });
    let nobody = json!({ "what": "错", "basis": "看得到", "fix_by": "T9" });
    for (args, why) in [
        (json!({ "found": [], "earlier": [] }), "gaps"),
        (json!({ "found": [], "earlier": [], "gaps": [{ "issue": "I7", "how": "补" }] }), "I7"),
        (json!({ "found": [], "earlier": [], "gaps": [{ "issue": "I1" }] }), "how"),
        (json!({ "found": [same], "earlier": [], "gaps": [] }), "I1"),
        (json!({ "found": [nobody], "earlier": [], "gaps": [] }), "T9"),
        (
            json!({ "found": [], "earlier": [{ "issue": "I1", "still": false }], "gaps": [{ "issue": "I1", "how": "补" }] }),
            "只能选一个",
        ),
    ] {
        let (text, err) = tool(&h.runs, &run, "C1", "report_issues", args.clone()).await;
        assert!(err && text.contains(why), "{args}: {text}");
    }
    release(&h, "c1-go", "");
    wait_delivered(&h.runs, &run).await;
    assert_eq!(count(&events(&h.runs, &run), "issue.required"), 0);
    over(&h, &h.runs, &run);
}

/// The critique says who fixes it and whose work follows: whoever does the subtask it is about is left alone when
/// somebody else is to fix it, the one that follows starts once the fix is in, told what was changed, and a third that
/// builds on it stays as it is.
#[tokio::test(flavor = "multi_thread")]
async fn one_fixes_it_and_only_what_it_affects_follows() {
    let script = json!({
        "T1": ["edit:a.md"], "T2": ["edit:b.md", "hold:t2-go"], "T3": ["edit:c.md"], "T4": ["edit:d.md"],
        "C1": ["find:T1@T2>T3"],
    });
    let subtasks: [(&str, &[&str]); 4] = [("T1", &[]), ("T2", &["T1"]), ("T3", &["T1"]), ("T4", &["T1"])];
    let (h, run) = done("gaps-affects", THREE, &subtasks, script).await;
    wait_until(&h.runs, &run, "T2 at it", |e| started(e, "T2", 2).is_some()).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(started(&events(&h.runs, &run), "T3", 2).is_none(), "it waits for the fix");
    release(&h, "t2-go", "");
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!(reopened(&evs), ["T2", "T3"]);
    let sent = &data_of(&evs, "issue.sent_back")[0]["subtasks"];
    assert_eq!(
        sent,
        &json!([
            { "subtask": "T2", "issues": ["I1"] },
            { "subtask": "T3", "issues": [], "follows": ["I1"], "after": ["T2"] },
        ])
    );
    let p = started(&evs, "T3", 2).unwrap()["prompt"].as_str().unwrap().to_string();
    assert!(p.contains("这条由 T2 改，已经改完"), "{p}");
    over(&h, &h.runs, &run);
}

/// A run of T1 and T2, which builds on it, both changing `a.md`: owned by both when `owned`.
async fn shared_file(name: &str, script: Value) -> (Harness, String) {
    let h = harness(name, THREE, script);
    let defs = json!([
        subtask("T1", "m1", json!({ "owns": ["a.md"] })),
        subtask("T2", "m2", json!({ "owns": ["a.md"], "deps": ["T1"] })),
    ]);
    let run = start(&h, defs).await;
    wait_until(&h.runs, &run, "both done", |e| finished(e, "T1") == 1 && finished(e, "T2") == 1).await;
    finish_lead(&h);
    (h, run)
}

/// Two that go back and own the same file do not write it at once: they go in the order the lead gave them. The
/// second does not depend on what becomes of the first: cancelled, it is not cancelled with it.
#[tokio::test(flavor = "multi_thread")]
async fn those_that_share_a_file_go_back_one_after_the_other() {
    let script = json!({ "T1": ["edit:a.md", "hold:t1-go"], "T2": ["edit:a.md"], "C1": ["find:T1 find:T2"] });
    let (h, run) = shared_file("gaps-owns", script).await;
    wait_until(&h.runs, &run, "T1 at it", |e| started(e, "T1", 2).is_some()).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let evs = events(&h.runs, &run);
    assert!(started(&evs, "T2", 2).is_none(), "T1 is writing the file");
    let sent = &data_of(&evs, "issue.sent_back")[0]["subtasks"];
    let want = json!([{ "subtask": "T1", "issues": ["I1"] }, { "subtask": "T2", "issues": ["I2"], "after": ["T1"] }]);
    assert_eq!(sent, &want);
    let (text, err) = tool(&h.runs, &run, "lead", "cancel", json!({ "subtasks": ["T1"], "reason": "不用改" })).await;
    assert!(!err && text.contains("T1") && !text.contains("T2"), "{text}");
    wait_until(&h.runs, &run, "T2 at its own", |e| finished(e, "T2") == 2).await;
    over(&h, &h.runs, &run);
}

/// Whoever was to make the fix is cancelled: whoever was to follow keeps its result, and is no subtask that did
/// not run.
#[tokio::test(flavor = "multi_thread")]
async fn a_follower_keeps_its_result_when_the_fix_is_cancelled() {
    let script = json!({ "T1": ["edit:a.md", "hold:never"], "T2": ["edit:b.md"], "C1": ["find:T1>T2"] });
    let (h, run) = done("gaps-nofix", THREE, &[("T1", &[]), ("T2", &["T1"])], script).await;
    wait_until(&h.runs, &run, "T1 at it", |e| started(e, "T1", 2).is_some()).await;
    let (text, err) = tool(&h.runs, &run, "lead", "cancel", json!({ "subtasks": ["T1"], "reason": "不改了" })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2 kept", |e| finished(e, "T2") == 2).await;
    let evs = events(&h.runs, &run);
    assert!(started(&evs, "T2", 2).is_none() && !has(&evs, "subtask.blocked"));
    over(&h, &h.runs, &run);
}

/// Whose work should follow and cannot go back with the fix is named to the lead once the fix is made, with who made
/// it; not before, when there is nothing to do about it. It is told once.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_hears_who_could_not_follow() {
    // T2 is to fix I1 and T1 to follow it, while I2 has T1 fixed first and T2 follow.
    let script = json!({
        "T1": ["edit:a.md"], "T2": ["edit:b.md"], "C1": ["find:T1@T2>T1 find:T1@T1>T2"], "lead-told": ["ok"],
    });
    let (h, run) = done("gaps-unsent", THREE, &[("T1", &[]), ("T2", &[])], script).await;
    wait_until(&h.runs, &run, "sent back", |e| has(e, "issue.sent_back")).await;
    let evs = events(&h.runs, &run);
    let sent = &data_of(&evs, "issue.sent_back")[0];
    assert_eq!((&sent["unsent"], &sent["asMessage"]), (&json!([{ "subtask": "T2", "issue": "I2" }]), &json!(false)));
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let held = json!({ "subtasks": ["T2"], "follows": [{ "subtask": "T2", "issue": "I2" }] });
    assert_eq!(data_of(&evs, "run.delivery_held"), [held]);
    let place = |f: &dyn Fn(&Event) -> bool| evs.iter().position(f).unwrap();
    let fixed = evs.iter().rposition(|e| subtask_event(std::slice::from_ref(e), "subtask.succeeded", "T1")).unwrap();
    let word = place(&|e| e.kind == "user.message" && e.text.contains("T1 已经改好 I2"));
    assert!(fixed < word && word < place(&|e| e.kind == "critique.opened" && e.seq > evs[fixed].seq), "then checked");
    over(&h, &h.runs, &run);
}

/// The fix failed, so whoever was to follow kept its result; the lead has the fix made after all: it hears that the
/// other has to follow, though it was told of the failure before.
#[tokio::test(flavor = "multi_thread")]
async fn a_fix_made_at_the_second_try_is_still_followed() {
    let script = json!({
        "T1": ["edit:a.md", "fail", "work-fail", "edit:a.md"], "T2": ["edit:b.md"], "C1": ["find:T1>T2"],
    });
    let (h, run) = done("gaps-late-fix", THREE, &[("T1", &[]), ("T2", &["T1"])], script).await;
    std::fs::write(h.dir.join("fake/check-hold"), "").unwrap();
    wait_until(&h.runs, &run, "told of the failure", |e| count(e, "run.delivery_held") == 1).await;
    assert_eq!(data_of(&events(&h.runs, &run), "run.delivery_held")[0], json!({ "subtasks": ["T1"] }));
    let retry = json!({ "subtask": "T1", "session": "continue", "note": "再改一次" });
    let (text, err) = tool(&h.runs, &run, "lead", "retry", retry).await;
    assert!(!err, "{text}");
    release(&h, "check-go", "## 结论\n改好了。");
    wait_delivered(&h.runs, &run).await;
    let held = data_of(&events(&h.runs, &run), "run.delivery_held");
    let follows = json!({ "subtasks": ["T2"], "follows": [{ "subtask": "T2", "issue": "I1" }] });
    assert_eq!(held, [json!({ "subtasks": ["T1"] }), follows]);
    over(&h, &h.runs, &run);
}

/// One with something of its own to fix goes on when the fix it was to follow too came to nothing, and is told of
/// its own alone: not that the other one was made, nor to make it itself.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_told_to_follow_a_fix_that_failed() {
    let script = json!({
        "T1": ["edit:a.md", "hold:never"], "T2": ["edit:b.md", "edit:b.md"], "C1": ["find:T1>T2 find:T2"],
    });
    let (h, run) = done("gaps-failed-fix", THREE, &[("T1", &[]), ("T2", &["T1"])], script).await;
    wait_until(&h.runs, &run, "T1 at it", |e| started(e, "T1", 2).is_some()).await;
    let (text, err) = tool(&h.runs, &run, "lead", "cancel", json!({ "subtasks": ["T1"], "reason": "不改了" })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2 at its own", |e| started(e, "T2", 2).is_some()).await;
    let p = started(&events(&h.runs, &run), "T2", 2).unwrap()["prompt"].as_str().unwrap().to_string();
    assert!(p.contains("I2") && !p.contains("I1") && !p.contains("已经改完"), "{p}");
    over(&h, &h.runs, &run);
}

/// A critique of one subtask finds only what is in that one's work: said again as an issue without naming it, its
/// known gap is still the same. Everything it found left as it is before the rework began, what waits starts without
/// a second round.
#[tokio::test(flavor = "multi_thread")]
async fn one_subtasks_critique_knows_its_gaps_and_ends_with_nothing_left_to_fix() {
    // T3 keeps m1 busy, so T1's rework is still to begin when the lead declines what it is for.
    let script = json!({ "T1": ["gaps:1,a.md"], "C1": ["hold:c1-go find"], "T3": ["hold:t3-go"] });
    let h = harness("gaps-one", THREE, script);
    let defs = json!([
        subtask("T1", "m1", json!({ "critique": true })),
        subtask("T2", "m2", json!({ "deps": ["T1"] })),
        subtask("T3", "m1", json!({})),
    ]);
    let run = start(&h, defs).await;
    wait_logged(&h, "C1 hold:c1-go find").await;
    let same = json!({ "what": "T1 第 1 次写明的缺口 1：付费数据，公开渠道查不到", "basis": "看得到" });
    let args = json!({ "found": [same], "earlier": [], "gaps": [] });
    let (text, err) = tool(&h.runs, &run, "C1", "report_issues", args).await;
    assert!(err && text.contains("I1"), "{text}");
    release(&h, "c1-go", "");
    wait_until(&h.runs, &run, "T1 back", |e| reopened(e) == ["T1"]).await;
    let decline = json!({ "decline": [{ "issue": "I2", "reason": "用户要的" }] });
    let (text, err) = tool(&h.runs, &run, "lead", "issues", decline).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2 done", |e| finished(e, "T2") == 1).await;
    let evs = events(&h.runs, &run);
    assert_eq!((count(&evs, "critique.opened"), started(&evs, "T1", 2)), (1, None), "nothing new to look at");
    over(&h, &h.runs, &run);
}

/// Whoever was to fix it says it stays as it was: whoever was to follow has nothing to do, and keeps its result
/// without a session of its own.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_follows_a_fix_that_was_not_made() {
    let script = json!({ "T1": ["edit:a.md", "leave:I1,x.md"], "T2": ["edit:b.md"], "C1": ["find:T1>T2"] });
    let (h, run) = done("gaps-moot", THREE, &[("T1", &[]), ("T2", &["T1"])], script).await;
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!(reopened(&evs), ["T1", "T2"]);
    assert!(started(&evs, "T2", 2).is_none(), "nothing to follow");
    let kept: Vec<Value> = data_of(&evs, "subtask.succeeded").into_iter().filter(|d| d["kept"] == true).collect();
    assert_eq!((kept.len(), &kept[0]["unchanged"], &kept[0]["summary"]), (1, &json!(["I1"]), &json!("T2 完成")));
    over(&h, &h.runs, &run);
}

/// A run an earlier Janus was taking back to work for gaps alone: started again after the upgrade, the subtask that was
/// still to begin keeps its result, what the critique found is still fixed, and it is delivered.
#[tokio::test(flavor = "multi_thread")]
async fn rework_for_gaps_alone_is_called_off_after_an_upgrade() {
    let script = json!({
        "T1": ["gaps:2,a.md", "edit:a.md"], "T2": ["gaps:2,b.md"], "C1": ["hold:never", "find:T1"],
        "C2": ["still"], "lead-told": ["ok"],
    });
    let (h, run) = done("gaps-upgrade", THREE, &[("T1", &[]), ("T2", &[])], script).await;
    wait_logged(&h, "C1 hold:never").await;
    stop_runs(&h.runs).await;
    let runs = served_runs(&h.dir, |_| {});
    let add = |e: janus_model::testkit::E| {
        runs.k.db.insert_event(&Event { record_id: run.clone(), ts: now_ms(), ..e.0 }).unwrap();
    };
    use janus_kernel::records::RecordsDb;
    use janus_model::testkit::ev;
    let found =
        json!({ "id": "I5", "kind": "fault", "what": "写错了", "basis": "看得到", "subtask": "T1", "critique": "C1" });
    add(ev("issue.raised").actor("m1").data(found));
    let ended = json!({ "critique": { "round": 1 }, "skipped": false, "summary": "发现 1 个问题" });
    add(ev("subtask.succeeded").subtask("C1").attempt(1).data(ended));
    let back = [("T1", json!(["I1", "I2", "I5"])), ("T2", json!(["I3", "I4"]))];
    for (id, issues) in &back {
        add(ev("subtask.reopened").subtask(id).data(json!({ "reason": "issues", "issues": issues, "critique": "C1" })));
    }
    let subtasks: Vec<Value> = back.iter().map(|(id, issues)| json!({ "subtask": id, "issues": issues })).collect();
    add(ev("issue.sent_back")
        .to("lead")
        .data(json!({ "critique": "C1", "lead": [], "last": false, "subtasks": subtasks })));
    runs.recover().unwrap();
    runs.sessions.recover().unwrap();
    runs.resume_run(&run).await.unwrap();
    wait_until(&runs, &run, "the delivery", |e| has(e, "run.delivered")).await;
    let evs = events(&runs, &run);
    assert!(started(&evs, "T2", 2).is_none(), "nothing is asked of it");
    let p = started(&evs, "T1", 2).unwrap()["prompt"].as_str().unwrap().to_string();
    assert!(p.contains("- I5：写错了") && !p.contains("- I1："), "{p}");
    let kept: Vec<Value> = data_of(&evs, "subtask.succeeded").into_iter().filter(|d| d["kept"] == true).collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    let standing = |id: &str| delivered(&evs)["issues"].as_array().unwrap().iter().any(|i| i["id"] == id);
    assert!(standing("I5") && standing("I3"), "told as they are: {}", delivered(&evs));
    over(&h, &runs, &run);
}
