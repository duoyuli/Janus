//! A goal run's team changed after it was handed over: who joins gets work, who leaves gives theirs
//! back for the lead to hand on, the lead stays, and one that waits to start changes whole.

use super::*;
use janus_kernel::records::RecordsDb;
use janus_model::run::origin::Origin;
use janus_model::who::Who;

fn people(lead: &str, others: &[&str]) -> Value {
    let seats: Vec<Value> = [lead].iter().chain(others).map(|id| json!({ "employee": id })).collect();
    json!({ "lead": { "employee": lead }, "seats": seats })
}

/// The lead, `m1`, `m2` and `m3` are there; project `ws`'s team is the lead and `team`.
fn crew(name: &str, team: &[&str], script: Value) -> Harness {
    let h = harness(name, &[("lead", false), ("m1", true), ("m2", true), ("m3", true)], script);
    let mut preset = people("lead", team);
    (preset["id"], preset["name"]) = (json!(WS_TEAM), json!("ws"));
    h.runs.k.db.put_config(ConfigKind::Preset, WS_TEAM, &preset, now_ms()).unwrap();
    h
}

async fn change(runs: &Arc<Runs>, run: &str, team: Value) -> std::result::Result<(), String> {
    let done = runs.act_on_run(run, &action_of(json!({ "type": "crew", "team": team }))).await;
    done.map_err(|err| format!("{err:?}"))
}

/// The snapshot's members by id, `-` before those who left.
fn members(runs: &Arc<Runs>, run: &str) -> Vec<String> {
    let row = runs.k.db.record(run).unwrap().unwrap();
    let left = |m: &Value| if m["left"] == true { "-" } else { "" };
    let all = row.snapshot["members"].as_array().unwrap();
    all.iter().map(|m| format!("{}{}", left(m), m["id"].as_str().unwrap())).collect()
}

/// What Janus told the lead of its team.
fn told(evs: &[Event]) -> Vec<String> {
    let texts = evs.iter().filter(|e| e.kind == "user.message" && e.actor() == Actor::Janus);
    let texts = texts.filter_map(|e| e.data.as_ref()?["text"].as_str().map(str::to_owned));
    texts.filter(|t| t.contains("改了这个任务的队伍")).collect()
}

/// The message went to the lead's session: into its turn, or behind it when the Agent takes nothing
/// in the middle of one.
fn sent_to_lead(evs: &[Event], text: &str) -> bool {
    evs.iter().any(|e| {
        let id = e.data.as_ref().filter(|d| d["text"].as_str().is_some_and(|t| t.contains(text))).map(|d| &d["id"]);
        e.kind == "user.message"
            && id.is_some_and(|id| {
                evs.iter().filter_map(|e| Some((e, e.data.as_ref()?))).any(|(e, d)| {
                    e.kind == "message.delivered" && d["ids"].as_array().is_some_and(|ids| ids.contains(id))
                        || e.kind == "message.routed" && &d["id"] == id
                        || e.kind == "session.prompt" && d.to_string().contains(text)
                })
            })
    })
}

fn started_by<'a>(evs: &'a [Event], subtask: &str) -> Vec<&'a str> {
    let all = evs.iter().filter(|e| e.kind == "attempt.started" && e.subtask.as_deref() == Some(subtask));
    all.filter_map(|e| e.to.as_deref()).collect()
}

async fn redo(h: &Harness, run: &str, one: Value) -> (String, bool) {
    tool(&h.runs, run, "lead", "orchestrate", json!({ "redo": [one] })).await
}

/// Someone joins while others work: the lead hears who they are and hands them work. Someone at
/// work leaves: their subtask stops without counting as a failure and waits for the lead to give it
/// to someone in the team.
#[tokio::test(flavor = "multi_thread")]
async fn people_join_and_leave_a_run_at_work() {
    let h = crew("crew-change", &["m1"], json!({ "T1": ["slow", "ok"], "T2": ["ok"], "T4": ["ok"] }));
    let work = json!([
        subtask("T1", "m1", json!({})),
        subtask("T3", "m1", json!({})),
        subtask("T4", "m1", json!({ "deps": ["T1"] }))
    ]);
    let run = start(&h, work).await;
    wait_until(&h.runs, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m2", json!({}))] })).await;
    assert!(err && text.contains("不是协作者"), "{text}");

    let mut preset = people("lead", &["m1"]);
    (preset["id"], preset["name"]) = (json!("pair"), json!("两个人"));
    h.runs.k.db.put_config(ConfigKind::Preset, "pair", &preset, now_ms()).unwrap();
    let mut team = people("lead", &["m1", "m2"]);
    team["preset"] = json!("pair");
    change(&h.runs, &run, team).await.unwrap();
    let snapshot = h.runs.k.db.record(&run).unwrap().unwrap().snapshot;
    assert_eq!(snapshot["team"], json!({ "name": "两个人", "changed": true }));
    assert_eq!(members(&h.runs, &run), ["lead", "m1", "m2"]);
    let evs = events(&h.runs, &run);
    assert_eq!(data_of(&evs, "run.crew_changed"), [json!({ "joined": [{ "id": "m2", "name": "m2" }], "left": [] })]);
    let note = told(&evs).pop().unwrap();
    assert!(note.contains("- m2：m2 · 职责：") && note.contains("排进来") && !note.contains("离开"), "{note}");
    wait_until(&h.runs, &run, "the lead told", |e| sent_to_lead(e, "改了这个任务的队伍")).await;
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m2", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    assert_eq!(started_by(&events(&h.runs, &run), "T1").len(), 1, "who stays works on");

    change(&h.runs, &run, people("lead", &["m2"])).await.unwrap();
    assert_eq!(members(&h.runs, &run), ["lead", "m2", "-m1"]);
    wait_until(&h.runs, &run, "its attempt ended", |e| has(e, "attempt.late_result")).await;
    let evs = events(&h.runs, &run);
    let back: Vec<&str> = evs
        .iter()
        .filter(|e| e.kind == "subtask.reopened" && e.data.as_ref().unwrap()["reason"] == "member.left")
        .filter_map(|e| e.subtask.as_deref())
        .collect();
    assert_eq!(back, ["T1", "T3", "T4"]);
    assert!(!has(&evs, "attempt.failed") && !has(&evs, "subtask.failed"));
    let note = told(&evs).pop().unwrap();
    assert!(note.contains("离开的：m1（m1）") && note.contains("- T1「T1」") && note.contains("redo"), "{note}");
    let live = h.runs.run(&run).unwrap();
    assert!(!live.going_on(&live.hub.st.lock().unwrap()), "nothing goes on by itself");
    let (text, _) = tool(&h.runs, &run, "lead", "status", json!({})).await;
    assert!(text.contains("没有人做") && !text.contains("- m1："), "{text}");
    let said = json!({ "type": "message", "text": "在吗", "member": "m1" });
    let refused = h.runs.act_on_run(&run, &action_of(said)).await;
    assert!(format!("{refused:?}").contains("已经离开"), "{refused:?}");

    // Nobody has it: the lead has to say who gets it, someone in the team and in a session of their own.
    for (args, why) in [
        (json!({ "id": "T1", "session": "new", "note": "接着做" }), "写明 member"),
        (json!({ "id": "T1", "session": "new", "member": "m1", "note": "接着做" }), "不是协作者"),
        (json!({ "id": "T1", "session": "new", "member": "lead", "note": "接着做" }), "不是协作者"),
        (json!({ "id": "T1", "session": "continue", "member": "m2", "note": "接着做" }), "session 写 new"),
        (json!({ "id": "T2", "session": "new", "member": "m3", "note": "接着做" }), "不是协作者"),
    ] {
        let (text, err) = redo(&h, &run, args).await;
        assert!(err && text.contains(why), "{why}: {text}");
    }
    let (text, err) = tool(&h.runs, &run, "lead", "send", json!({ "to": "T1", "text": "快点" })).await;
    assert!(err && text.contains("离开队伍"), "{text}");
    let (text, err) =
        redo(&h, &run, json!({ "id": "T1", "session": "new", "member": "m2", "note": "先看 README" })).await;
    assert!(!err && text.contains("m2"), "{text}");
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.runs, &run);
    assert_eq!(started_by(&evs, "T1"), ["m1", "m2"]);
    let prompt = data_of(&evs, "attempt.started").pop().unwrap()["prompt"].to_string();
    assert!(prompt.contains("原来派给别人") && prompt.contains("先看 README"), "{prompt}");

    // One whose subtasks wait comes back: they are theirs again.
    change(&h.runs, &run, people("lead", &["m1", "m2"])).await.unwrap();
    for id in ["T3", "T4"] {
        wait_until(&h.runs, &run, id, |e| subtask_event(e, "subtask.succeeded", id)).await;
    }
    assert_eq!(started_by(&events(&h.runs, &run), "T3"), ["m1"]);
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Refused, the team stays as it was: another lead, the same team, one with nobody but the lead,
/// someone who is not there; and any team for a run that was stopped.
#[tokio::test(flavor = "multi_thread")]
async fn a_team_that_cannot_be_is_refused() {
    let h = crew("crew-refused", &["m1", "m2"], json!({ "T1": ["slow"] }));
    let mut m1 = h.runs.k.db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
    m1["lead"] = json!(true);
    h.runs.k.db.put_config(ConfigKind::Employee, "m1", &m1, now_ms()).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    for (team, why) in [
        (people("m1", &["lead", "m2"]), "负责人还是「lead」，不能换"),
        (people("lead", &["m2", "m1"]), "队伍没有变"),
        (people("lead", &[]), "至少还需要一名成员"),
        (people("lead", &["m1", "nobody"]), "nobody"),
    ] {
        let refused = change(&h.runs, &run, team).await.unwrap_err();
        assert!(refused.contains(why) && refused.starts_with("Invalid"), "{why}: {refused}");
    }
    assert_eq!(members(&h.runs, &run), ["lead", "m1", "m2"]);
    let (text, err) = redo(&h, &run, json!({ "id": "T1", "session": "new", "member": "m2", "note": "接着做" })).await;
    assert!(err && text.contains("先用 stop"), "{text}");
    let evs = events(&h.runs, &run);
    assert!(!has(&evs, "run.crew_changed") && !has(&evs, "subtask.reopened") && told(&evs).is_empty());

    h.runs.act_on_run(&run, &action_of(json!({ "type": "cancel" }))).await.unwrap();
    let refused = change(&h.runs, &run, people("lead", &["m1"])).await.unwrap_err();
    assert!(refused.contains("已经停止"), "{refused}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The round ends with a subtask nobody took on: the lead is told once more, and the delivery says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_delivery_names_what_nobody_took_on() {
    let h = crew("crew-unassigned", &["m1", "m2"], json!({ "T1": ["slow"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({ "deps": ["T1"] }))])).await;
    wait_until(&h.runs, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    change(&h.runs, &run, people("lead", &["m2"])).await.unwrap();
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!(data_of(&evs, "run.delivery_held")[0]["subtasks"], json!(["T1"]));
    let not_done = data_of(&evs, "run.delivered")[0]["notDone"].clone();
    assert_eq!(
        not_done.as_array().unwrap().iter().map(|n| (&n["subtask"], &n["nobody"])).collect::<Vec<_>>(),
        [(&json!("T1"), &json!(true)), (&json!("T2"), &Value::Null)],
        "{not_done}"
    );
    // The lead rests after the delivery: it reads of a new team with the person's next message.
    lead_idle(&h.runs, &run).await;
    change(&h.runs, &run, people("lead", &["m2", "m3"])).await.unwrap();
    assert_eq!(status(&h.runs, &run), "delivered");
    let note = told(&events(&h.runs, &run)).pop().unwrap();
    assert!(note.contains("- m3：") && note.contains("- T1「T1」"), "{note}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// List `who` in 「对话」, or in another group.
fn in_group(runs: &Runs, who: &str, group: &str) {
    let mut e = runs.k.db.get_config(ConfigKind::Employee, who).unwrap().unwrap();
    e["group"] = json!(group);
    runs.k.db.put_config(ConfigKind::Employee, who, &e, now_ms()).unwrap();
}

/// Someone listed in 「对话」 is not brought into a run at work, one that waits, or a new one; one who
/// was in before stays while others come and go, and a preset or a Loop that has them still works.
#[tokio::test(flavor = "multi_thread")]
async fn those_who_chat_alone_are_not_brought_into_a_run() {
    let h = crew("crew-chats-alone", &["m1"], json!({}));
    let runs = served_runs(&h.dir, |c| c.runs.max_running_runs = 1);
    let working = new_run(&runs, "占着位置").await;
    wait_live(&runs, &working).await;
    let waiting = new_run(&runs, "排着队").await;
    assert_eq!(status(&runs, &waiting), "queued");
    in_group(&runs, "m1", "对话");
    in_group(&runs, "m2", "对话");
    for run in [&working, &waiting] {
        let refused = change(&runs, run, people("lead", &["m1", "m2"])).await.unwrap_err();
        assert!(refused.contains("「m2」在「对话」分组里") && !refused.contains("「m1」"), "{refused}");
        change(&runs, run, people("lead", &["m1", "m3"])).await.expect("m1 was there");
    }
    let order = |origin: Origin| {
        let team = serde_json::from_value(people("lead", &["m2"])).unwrap();
        NewGoal { who: Who::Team(team), origin, ..ws_goal("新的") }
    };
    let refused = runs.enqueue(order(Origin::User)).await.unwrap_err().to_string();
    assert!(refused.contains("「m2」在「对话」分组里"), "{refused}");
    let from = Origin::Loop { id: "l".into(), key: "k".into(), source: None };
    runs.enqueue(order(from)).await.expect("whom the Loop hands to was set before");
    runs.enqueue(ws_goal("用以前的预设")).await.expect("the preset has m1 from before");
    in_group(&runs, "m2", "研发");
    change(&runs, &working, people("lead", &["m1", "m2", "m3"])).await.expect("moved to another group");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run that waits in the queue starts with the team it was given last, another lead with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_run_changes_its_whole_team() {
    let h = crew("crew-queued", &["m1"], json!({}));
    let runs = served_runs(&h.dir, |c| c.runs.max_running_runs = 1);
    let mut m2 = runs.k.db.get_config(ConfigKind::Employee, "m2").unwrap().unwrap();
    m2["lead"] = json!(true);
    runs.k.db.put_config(ConfigKind::Employee, "m2", &m2, now_ms()).unwrap();
    let first = new_run(&runs, "占着位置").await;
    let second = new_run(&runs, "换一支队伍").await;
    assert_eq!(status(&runs, &second), "queued");
    let refused = change(&runs, &second, people("m3", &["m2"])).await.unwrap_err();
    assert!(refused.contains("可以担任负责人"), "{refused}");
    let mut same = people("lead", &["m1"]);
    same["preset"] = json!(WS_TEAM);
    assert!(change(&runs, &second, same).await.unwrap_err().contains("队伍没有变"));
    change(&runs, &second, people("m2", &["m3"])).await.unwrap();
    let evs = events(&runs, &second);
    let changed = &data_of(&evs, "run.crew_changed")[0];
    let ids = |k: &str| changed[k].as_array().unwrap().iter().map(|m| m["id"].clone()).collect::<Vec<_>>();
    assert_eq!(
        (ids("joined"), ids("left"), &changed["lead"]),
        (vec![json!("m2"), json!("m3")], vec![json!("lead"), json!("m1")], &json!("m2"))
    );
    assert!(told(&evs).is_empty() && status(&runs, &second) == "queued");
    // Was it a chat, its session is not the new lead's to go on in.
    let was = json!({ "was": "lead", "kept": true, "workdir": "/tmp" });
    let mut log = vec![Event { seq: 0, kind: "run.crew".into(), data: Some(was), ..evs[0].clone() }];
    assert!(crate::crew::FromChat::starting(&log).unwrap().kept);
    log.extend(evs.iter().cloned());
    assert!(!crate::crew::FromChat::starting(&log).unwrap().kept);
    runs.act_on_run(&first, &action_of(json!({ "type": "cancel" }))).await.unwrap();
    wait_live(&runs, &second).await;
    let row = runs.k.db.record(&second).unwrap().unwrap();
    let who: Vec<&Value> = row.snapshot["members"].as_array().unwrap().iter().map(|m| &m["employee"]).collect();
    assert_eq!(who, [&json!("m2"), &json!("m3")]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The preset a run waits to start with is deleted: the run starts with the people it had.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_run_of_a_deleted_preset_starts_with_its_people() {
    let h = crew("crew-preset-gone", &["m1"], json!({}));
    let runs = served_runs(&h.dir, |c| c.runs.max_running_runs = 1);
    let seats = json!([{ "employee": "lead" }, { "employee": "m2" }]);
    let preset = json!({ "name": "研发", "lead": { "employee": "lead" }, "seats": seats });
    let preset = runs.library.save_preset(&janus_base::testkit::input(preset)).unwrap();
    let first = new_run(&runs, "占着位置").await;
    let who = Who::Preset(preset.id.clone());
    let project = runs.library.projects().unwrap()[0].id.clone();
    let second = runs.enqueue(NewGoal { goal: "发布".into(), project, who, ..NewGoal::default() }).await.unwrap();
    runs.library.delete_preset(&preset.id).unwrap();
    assert_eq!(status(&runs, &second), "queued");
    runs.act_on_run(&first, &action_of(json!({ "type": "cancel" }))).await.unwrap();
    wait_live(&runs, &second).await;
    assert_eq!(members(&runs, &second), ["lead", "m2"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Changed while Janus does not hold the run, and changed before a restart: it comes back with the
/// new team, and its lead still hears of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_team_outlives_a_restart() {
    let h = crew("crew-restart", &["m1"], json!({ "T1": ["slow", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_logged(&h, "T1 slow").await;
    change(&h.runs, &run, people("lead", &["m1", "m2"])).await.unwrap();
    let restart = |from: Harness| async move {
        stop_runs(&from.runs).await;
        let runs = served_runs(&from.dir, |_| {});
        runs.recover().unwrap();
        runs.sessions.recover().unwrap();
        Harness { runs, dir: from.dir.clone(), repo: from.repo.clone() }
    };
    let h = restart(h).await;
    assert_eq!(status(&h.runs, &run), "interrupted");
    change(&h.runs, &run, people("lead", &["m2", "m3"])).await.unwrap();
    assert!(h.runs.run(&run).is_none(), "a change starts nothing");
    let evs = events(&h.runs, &run);
    assert_eq!(evs.iter().filter(|e| e.kind == "subtask.reopened").count(), 1);
    assert!(told(&evs).pop().unwrap().contains("- T1「T1」"));
    let h = restart(h).await;
    h.runs.resume_run(&run).await.unwrap();
    assert_eq!(members(&h.runs, &run), ["lead", "m2", "m3", "-m1"]);
    let here = h.runs.run(&run).unwrap();
    let ids: Vec<String> = here.hub.members().iter().map(|m| m.id.clone()).collect();
    assert_eq!(ids, ["lead", "m2", "m3"]);
    wait_until(&h.runs, &run, "the lead told", |e| sent_to_lead(e, "离开的：m1")).await;
    let (text, err) = redo(&h, &run, json!({ "id": "T1", "session": "new", "member": "m3", "note": "接着做" })).await;
    assert!(!err, "{text}");
    // Given to someone, it is theirs after another restart too.
    let h = restart(h).await;
    h.runs.resume_run(&run).await.unwrap();
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    assert_eq!(started_by(&events(&h.runs, &run), "T1").last(), Some(&"m3"));
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The only one waiting for an Agent's quota leaves: nobody waits any more, and what they had goes
/// to someone else.
#[tokio::test(flavor = "multi_thread")]
async fn who_leaves_no_longer_waits_for_quota() {
    let h = crew("crew-quota", &["m1", "m2"], json!({}));
    account(&h, "other", "claude");
    on_agent(&h, "m1", "other");
    quota_out(&h, "other", true);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 stopped", |e| has(e, "quota.ran_out")).await;
    change(&h.runs, &run, people("lead", &["m2"])).await.unwrap();
    let evs = events(&h.runs, &run);
    let settled = &data_of(&evs, "quota.settled")[0];
    assert_eq!((&settled["members"], &settled["to"]), (&json!([]), &Value::Null));
    assert!(janus_model::record::quota::open(&evs).is_empty());
    assert!(h.runs.run(&run).unwrap().hub.st.lock().unwrap().quota.is_empty());
    let (text, err) = redo(&h, &run, json!({ "id": "T1", "session": "new", "member": "m2", "note": "接着做" })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Someone the delivery waited for is back in the team and does what was theirs: that is critiqued before
/// it is delivered and brought to the branch, though the lead had no turn of its own.
#[tokio::test(flavor = "multi_thread")]
async fn work_done_by_someone_back_in_the_team_is_critiqued() {
    let h = crew("crew-back", &["m1", "m2"], json!({ "T1": ["hold:never", "write:a.txt"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    assert!(settle(&h.runs, Duration::from_secs(20), || h.calls().contains("T1 hold:never")).await);
    change(&h.runs, &run, people("lead", &["m2"])).await.unwrap();
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    lead_idle(&h.runs, &run).await;
    change(&h.runs, &run, people("lead", &["m1", "m2"])).await.unwrap();
    wait_until(&h.runs, &run, "delivered again", |e| e.iter().filter(|e| e.kind == "run.delivered").count() == 2).await;
    let evs = events(&h.runs, &run);
    let d = data_of(&evs, "run.delivered").pop().unwrap();
    assert_eq!((&d["critique"]["rounds"], &d["critique"]["missing"]), (&json!(1), &Value::Null), "{d}");
    assert_eq!(d["merge"]["state"], "merged", "{d}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
