//! An Agent out of quota in a goal run: who stops, who goes on, and how it goes on on another
//! account, another kind, the same one, or the stand-in the person set.

use super::*;
use janus_kernel::records::RecordsDb;
use janus_model::record::RecordKind;

/// A team whose `m1` is on Agent `other`, the lead and `m2` on `fake`.
fn team(name: &str, script: Value) -> Harness {
    let h = harness(name, &[("lead", false), ("m1", true), ("m2", true)], script);
    account(&h, "other", "claude");
    on_agent(&h, "m1", "other");
    h
}

/// The person's answer to the wait `run` has open.
async fn answer(h: &Harness, run: &str, more: Value) -> std::result::Result<(), String> {
    let mut a = json!({ "type": "quota", "key": waits(h, run)["key"] });
    for (k, v) in more.as_object().unwrap() {
        a[k] = v.clone();
    }
    h.runs.act_on_run(run, &action_of(a)).await.map_err(|err| format!("{err:?}"))
}

/// The last wait of `run`.
fn waits(h: &Harness, run: &str) -> Value {
    data_of(&events(&h.runs, run), "quota.ran_out").pop().expect("a wait")
}

fn started(evs: &[Event], subtask: &str) -> Vec<Value> {
    evs.iter()
        .filter(|e| e.kind == "attempt.started" && e.subtask.as_deref() == Some(subtask))
        .map(|e| e.data.clone().unwrap())
        .collect()
}

/// The member on the Agent stops, once and not counted; the others finish what they have. Moved to
/// another account of the kind they go on in the same session, for this run only.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_members_of_the_agent_stop_and_go_on_on_another_account() {
    let h = team("quota-swap", json!({}));
    account(&h, "third", "claude");
    account(&h, "cx", "codex");
    std::fs::write(h.dir.join("fake/own-sessions"), "").unwrap();
    quota_out(&h, "other", true);
    let work = json!([
        subtask("T1", "m1", json!({})),
        subtask("T2", "m2", json!({})),
        subtask("T3", "m1", json!({})),
        subtask("T4", "m2", json!({ "deps": ["T1"] })),
    ]);
    let run = start(&h, work).await;
    wait_until(&h.runs, &run, "T1 stopped, T2 done", |e| {
        has(e, "attempt.failed") && subtask_event(e, "subtask.succeeded", "T2")
    })
    .await;
    // Nobody but the person decides here, even once the lead is done with its goal.
    finish_lead(&h);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let evs = events(&h.runs, &run);
    let out = waits(&h, &run);
    assert_eq!((out["agent"].as_str(), &out["members"]), (Some("other"), &json!(["m1"])), "{out}");
    assert_eq!((count(&evs, "quota.ran_out"), after_failures(&evs, "T1")), (1, vec!["quota".to_string()]));
    assert!(!has(&evs, "subtask.retry_scheduled") && !has(&evs, "run.paused") && !has(&evs, "run.delivered"));
    assert!(started(&evs, "T3").is_empty(), "nothing more starts on it");
    assert!(stored_agent(&h, "other")["outOfQuotaAt"].is_i64());
    assert!(stored_agent(&h, "fake")["outOfQuotaAt"].is_null());

    // What cannot take over is refused, and the wait stays open.
    for (bad, why) in [
        (json!({ "to": "other" }), "itself"),
        (json!({ "to": "nobody" }), "no such Agent"),
        (json!({ "always": true }), "always asks for whom"),
        (json!({ "key": "nope", "to": "third" }), "another wait"),
    ] {
        assert!(answer(&h, &run, bad).await.is_err(), "{why}");
    }
    assert!(!has(&events(&h.runs, &run), "quota.settled"));

    answer(&h, &run, json!({ "to": "third", "always": true })).await.unwrap();
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let settled = &data_of(&evs, "quota.settled")[0];
    assert_eq!(
        (settled["to"].as_str(), &settled["sameKind"], &settled["always"]),
        (Some("third"), &json!(true), &json!(true))
    );
    let t1 = started(&evs, "T1");
    assert_eq!(
        (t1.len(), &t1[1]["session"], &t1[1]["resumed"]),
        (2, &t1[0]["session"], &json!(true)),
        "the same session"
    );
    assert_eq!(t1[1]["agentName"], "third");
    assert_eq!(started(&evs, "T3")[0]["agentName"], "third");
    let moved = data_of(&evs, "session.moved");
    assert!(moved.len() == 1 && moved[0]["carried"] == true && moved[0]["member"] == "m1", "{moved:?}");
    // The run's own members changed, the employee did not.
    let row = serde_json::to_value(h.runs.k.db.record(&run).unwrap().unwrap()).unwrap();
    let on = |id: &str| {
        row["snapshot"]["members"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap()["agent"].clone()
    };
    assert_eq!((on("m1"), on("m2")), (json!("third"), json!("fake")));
    let employee = h.runs.k.db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
    assert_eq!(employee["agent"], "other");
    assert_eq!(stored_agent(&h, "other")["standIn"], "third");
    assert!(stored_agent(&h, "other")["outOfQuotaAt"].is_i64(), "it still has none");
    // A second answer to the same wait finds nothing to settle.
    assert!(answer(&h, &run, json!({ "to": "third" })).await.is_err());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// On another kind of Agent the session cannot come along: a new one is told what was done, and
/// not what its predecessor's account failed with.
#[tokio::test(flavor = "multi_thread")]
async fn another_kind_goes_on_in_a_new_session_that_knows_of_the_work() {
    let h = team("quota-kind", json!({}));
    account(&h, "cx", "codex");
    let mut r = h.runs.k.db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
    r["model"] = json!("opus");
    h.runs.k.db.put_config(ConfigKind::Employee, "m1", &r, now_ms()).unwrap();
    quota_out(&h, "other", true);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 stopped", |e| has(e, "attempt.failed")).await;
    answer(&h, &run, json!({ "to": "cx" })).await.unwrap();
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.runs, &run);
    let t1 = started(&evs, "T1");
    assert_eq!((&t1[1]["resumed"], t1[1]["kind"].as_str()), (&json!(false), Some("codex")));
    assert_ne!(t1[1]["session"], t1[0]["session"]);
    let prompt = t1[1]["prompt"].as_str().unwrap();
    assert!(prompt.contains("验收标准") && prompt.contains("那个会话接不上了"), "{prompt}");
    assert!(!prompt.contains("usage limit"), "{prompt}");
    let moved = data_of(&evs, "session.moved");
    assert!(moved.len() == 1 && moved[0]["carried"] == false, "{moved:?}");
    let m1 = h.runs.run(&run).unwrap().hub.member("m1").unwrap();
    assert_eq!((m1.model.as_str(), m1.kind.as_str()), ("", "codex"), "the other kind's own default model");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A skill changed in the library since the run began: whoever goes on on another kind of Agent reads
/// the one the run began with.
#[tokio::test(flavor = "multi_thread")]
async fn a_member_takes_the_skills_the_run_began_with_along() {
    let h = team("quota-skills", json!({ "T1": ["skill:notes"] }));
    account(&h, "cx", "codex");
    let library = &h.runs.library;
    let skill = |text: &str| json!({ "name": "notes", "description": "整理会议记录", "content": text });
    let notes = library.create_skill(&skill("写短些")).await.unwrap();
    quota_out(&h, "other", true);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 stopped", |e| has(e, "attempt.failed")).await;
    library.edit_skill(&notes.id, &skill("写长些")).await.unwrap();
    answer(&h, &run, json!({ "to": "cx" })).await.unwrap();
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    assert!(h.calls().contains("skill notes read"));
    let bundle = RecordKind::Goal.dirs(&h.runs.k.cfg.layout, &run).bundle("m1");
    let read =
        std::fs::read_to_string(bundle.join(".agents/skills/janus-skill-router/.skills/notes/SKILL.md")).unwrap();
    assert!(read.contains("写短些"), "{read}");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's Agent out of quota stops the whole run: what is at work finishes, nothing starts, the
/// slot is free. Dealt with, the lead goes on with its goal in its own session.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_out_of_quota_stops_the_run_until_it_is_dealt_with() {
    let h = team("quota-lead", json!({}));
    account(&h, "pi", "pi");
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    quota_out(&h, "fake", true);
    wait_until(&h.runs, &run, "the lead stopped", |e| has(e, "lead.failed")).await;
    let evs = events(&h.runs, &run);
    assert_eq!(data_of(&evs, "lead.failed")[0]["next"], "quota");
    assert_eq!(waits(&h, &run)["members"], json!(["lead", "m2"]));
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let live = h.runs.run(&run).unwrap();
    assert!(started(&events(&h.runs, &run), "T2").is_empty(), "nobody starts without the lead");
    assert!(live.lead_out_of_quota(&live.hub.st.lock().unwrap()));
    // One that cannot lead a goal does not take the lead over.
    assert!(answer(&h, &run, json!({ "to": "pi" })).await.is_err());
    quota_out(&h, "fake", false);
    answer(&h, &run, json!({})).await.unwrap();
    assert!(stored_agent(&h, "fake")["outOfQuotaAt"].is_null(), "the person said it is back");
    wait_until(&h.runs, &run, "T2", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    assert!(settle(&h.runs, Duration::from_secs(20), || h.calls().contains("lead resumed s-")).await, "{}", h.calls());
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    assert!(data_of(&events(&h.runs, &run), "session.moved").is_empty(), "nobody changed Agents");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Out of quota after the delivery, and told more all the same: it runs out again, and a restart then says
/// nothing of a turn cut off, what stopped it being on record. Once that is settled, it does.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_leaves_a_lead_out_of_quota_after_the_delivery_as_it_is() {
    let mut h = team("quota-after-restart", json!({}));
    account(&h, "third", "claude");
    let run = delivered_run(&h).await;
    lead_idle(&h.runs, &run).await;
    quota_out(&h, "fake", true);
    let prompts = |h: &Harness| count(&events(&h.runs, &run), "session.prompt");
    for text in ["合并吧", "好了吗"] {
        let before = prompts(&h);
        let more = req(json!({ "type": "message", "member": "lead", "text": text }));
        request_action(&h.runs, &run, &more).await.ok().unwrap();
        wait_until(&h.runs, &run, "the turn that runs out", |_| prompts(&h) > before).await;
        assert!(settle(&h.runs, Duration::from_secs(20), || h.runs.run(&run).is_none()).await);
    }
    restarted(&mut h).await;
    let evs = events(&h.runs, &run);
    let person =
        |h: &Harness| data_of(&events(&h.runs, &run), "lead.failed").iter().filter(|d| d["next"] == "person").count();
    assert_eq!((count(&evs, "quota.ran_out"), person(&h)), (1, 0));

    answer(&h, &run, json!({ "to": "third" })).await.unwrap();
    wait_until(&h.runs, &run, "the lead back", |e| {
        let settled = e.iter().position(|e| e.kind == "quota.settled");
        settled.is_some_and(|i| e[i..].iter().any(|e| e.kind == "member.message"))
    })
    .await;
    lead_idle(&h.runs, &run).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再补一段 [stay]" }));
    wait_logged(&h, "stays").await;
    restarted(&mut h).await;
    assert_eq!(person(&h), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// With its quota back, saying more is all it takes to go on (as the person is told), and the wait stays open until
/// that turn is through. A restart in that turn is told as in any other; out of quota again, the log says so each
/// time, and a restart adds nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_once_the_quota_is_back_tells_of_the_turn_it_cut_off() {
    let mut h = team("quota-back-restart", json!({}));
    let run = delivered_run(&h).await;
    lead_idle(&h.runs, &run).await;
    let broke = |h: &Harness, next: &str| {
        data_of(&events(&h.runs, &run), "lead.failed").iter().filter(|d| d["next"] == next).count()
    };
    let say = async |h: &Harness, text: &str| {
        let more = req(json!({ "type": "message", "member": "lead", "text": text }));
        request_action(&h.runs, &run, &more).await.ok().unwrap();
    };
    quota_out(&h, "fake", true);
    for n in 1..=2 {
        say(&h, "合并吧").await;
        wait_until(&h.runs, &run, "it runs out", |_| broke(&h, "quota") == n).await;
        assert!(settle(&h.runs, Duration::from_secs(20), || h.runs.run(&run).is_none()).await);
        restarted(&mut h).await;
        assert_eq!((broke(&h, "quota"), broke(&h, "person")), (n, 0), "it waits for the quota");
    }

    quota_out(&h, "fake", false);
    say(&h, "额度有了，接着合并 [stay]").await;
    wait_logged(&h, "stays").await;
    for _ in 0..2 {
        restarted(&mut h).await;
        assert_eq!(broke(&h, "person"), 1);
    }
    let evs = events(&h.runs, &run);
    assert_eq!((count(&evs, "quota.ran_out"), count(&evs, "quota.settled")), (1, 0), "the wait was open all along");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// With a stand-in set nobody is asked; one that cannot take over is as good as none.
#[tokio::test(flavor = "multi_thread")]
async fn a_stand_in_takes_over_without_asking() {
    let h = team("quota-stand-in", json!({}));
    account(&h, "third", "claude");
    h.runs.sessions.agents.stand_in("other", "third").unwrap();
    quota_out(&h, "other", true);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let settled = data_of(&events(&h.runs, &run), "quota.settled");
    assert!(settled.len() == 1 && settled[0]["automatic"] == true && settled[0]["to"] == "third", "{settled:?}");
    // The stand-in runs out as well, and the one it stood in for has none: the person is asked.
    quota_out(&h, "third", true);
    h.runs.sessions.agents.stand_in("third", "other").unwrap();
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2 stopped", |e| subtask_event(e, "attempt.failed", "T2")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let evs = events(&h.runs, &run);
    assert_eq!((count(&evs, "quota.ran_out"), count(&evs, "quota.settled")), (2, 1));
    // A lead that did not run out is nobody's business here: it still answers.
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The wait outlives a restart: the run comes back by itself and still waits, and the answer lets
/// the subtask go on. The run stopped for longer than a restart is not one that got nowhere.
#[tokio::test(flavor = "multi_thread")]
async fn a_wait_outlives_a_restart() {
    let h = team("quota-restart", json!({}));
    account(&h, "third", "claude");
    quota_out(&h, "other", true);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 stopped", |e| has(e, "attempt.failed")).await;
    let mut dir = h.dir.clone();
    let mut last = h;
    for _ in 0..2 {
        stop_runs(&last.runs).await;
        let runs = served_runs(&dir, |_| {});
        runs.recover().unwrap();
        runs.sessions.recover().unwrap();
        assert_eq!(left_to(&runs, &run), "goes_on");
        last = Harness { runs, dir: dir.clone(), repo: last.repo.clone() };
        dir = last.dir.clone();
    }
    // Answered on its record, before anything brought it back.
    answer(&last, &run, json!({ "to": "third" })).await.unwrap();
    wait_until(&last.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let t1 = started(&events(&last.runs, &run), "T1");
    assert_eq!(t1.last().unwrap()["agentName"], "third");
    finish_lead(&last);
    wait_delivered(&last.runs, &run).await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// The lead's conversation after delivery runs out too: answered, it goes on with the message that
/// broke off.
#[tokio::test(flavor = "multi_thread")]
async fn the_conversation_after_delivery_goes_on() {
    let h = team("quota-after", json!({}));
    account(&h, "third", "claude");
    let run = delivered_run(&h).await;
    lead_idle(&h.runs, &run).await;
    quota_out(&h, "fake", true);
    act(&h, &run, json!({ "type": "message", "text": "[write note.txt]", "member": "lead" }));
    wait_until(&h.runs, &run, "the lead stopped", |e| has(e, "quota.ran_out")).await;
    settle(&h.runs, Duration::from_secs(20), || h.runs.run(&run).is_none()).await;
    answer(&h, &run, json!({ "to": "third" })).await.unwrap();
    let back = |times: usize| {
        move |e: &[Event]| {
            let settled: Vec<usize> =
                e.iter().enumerate().filter(|(_, e)| e.kind == "quota.settled").map(|(i, _)| i).collect();
            settled.len() == times && e[settled[times - 1]..].iter().any(|e| e.kind == "member.message")
        }
    };
    wait_until(&h.runs, &run, "the lead back", back(1)).await;
    assert!(events(&h.runs, &run).iter().any(|e| e.text.contains("额度用完了；现在可以接着做")));
    assert_eq!(h.runs.run(&run).unwrap().lead_agent(), "third");

    // With a stand-in it goes on by itself.
    quota_out(&h, "fake", false);
    h.runs.sessions.agents.quota_back("fake").unwrap();
    h.runs.sessions.agents.stand_in("third", "fake").unwrap();
    quota_out(&h, "third", true);
    act(&h, &run, json!({ "type": "message", "text": "[write more.txt]", "member": "lead" }));
    wait_until(&h.runs, &run, "the stand-in", back(2)).await;
    assert_eq!(h.runs.run(&run).unwrap().lead_agent(), "fake");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's conversation after delivery ran out and left, and the person opened the run again just before the
/// stand-in goes on: it goes on in the session they opened, which stays. On one thread, so that what goes on
/// by itself starts once they have.
#[tokio::test]
async fn a_stand_in_goes_on_in_the_conversation_opened_meanwhile() {
    let h = team("quota-opened-again", json!({}));
    account(&h, "third", "claude");
    h.runs.sessions.agents.stand_in("fake", "third").unwrap();
    let run = delivered_run(&h).await;
    lead_idle(&h.runs, &run).await;
    let old = h.runs.run(&run).unwrap();
    let conn = old.hub.st.lock().unwrap().sessions.values().next().unwrap().conn.clone();
    conn.kill().await;
    let left = settle(&h.runs, Duration::from_secs(20), || h.runs.run(&run).is_none()).await;
    assert!(left, "the session that broke off leaves");

    h.runs.conversation_broke_off(&old, "fake", "usage limit reached", false);
    let new = h.runs.resume_run(&run).await.unwrap();
    wait_until(&h.runs, &run, "told to go on", |e| {
        e.iter().any(|e| e.kind == "session.prompt" && e.data.as_ref().unwrap()["channel"] == "followup")
    })
    .await;
    assert!(Arc::ptr_eq(&h.runs.run(&run).unwrap(), &new), "the session opened meanwhile stays");
    assert_eq!(new.lead_agent(), "third");
    let _ = std::fs::remove_dir_all(&h.dir);
}
