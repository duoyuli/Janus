//! Project Loops that dispatch nothing: a wake is one turn of its session; a question's
//! answer wakes the Loop; wakes that arrive while it is awake wait for the turn and merge; its
//! clock follows `loop.scheduled`.

use super::*;
use crate::testkit::{cron, loop_input, new_loop, wake_prompts};
use janus_model::loops::WakeReason;
use janus_model::record::Actor;
use janus_model::record::log::ev;

#[tokio::test(flavor = "multi_thread")]
async fn wakes_while_awake_merge_and_a_paused_loop_only_wakes_by_hand() {
    let h = harness("loops-pending", &[("lead", false), ("m1", false)], json!({}));
    let go = h.dir.join("fake/loop-go");
    let (id, run) = new_loop(&h.solos, "[hold] 慢慢看 [write loop-notes.md]", Value::Null, true).await;
    wait_until(&h.solos, &run, "the wake holds", |e| has(e, "loop.woke")).await;
    // Without a schedule it asks to look again in ten minutes; the wakes before then keep it.
    let (text, err) =
        tool(&h.solos, &run, "lead", "next_wake", json!({ "after_seconds": 600, "reason": "等 CI 跑完" })).await;
    assert!(!err, "{text}");
    // Two more wakes while it is awake: they wait for this turn and become one.
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    assert_eq!(count(&events(&h.solos, &run), "loop.woke"), 1);
    std::fs::write(&go, "").unwrap();
    wait_until(&h.solos, &run, "the merged wake", |e| count(e, "loop.woke") == 2).await;
    std::fs::write(&go, "").unwrap();
    wait_until(&h.solos, &run, "the second wake ends", |e| count(e, "loop.slept") == 2).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(count(&events(&h.solos, &run), "loop.woke"), 2, "the two waiting wakes were one");
    // It works in its own copy of the repository: the file it wrote is noticed there, and the
    // person's folder never had it.
    let copy = RecordKind::Solo(SoloKind::Loop).dirs(&h.solos.k.cfg.layout, &run).work;
    let touched = events(&h.solos, &run).into_iter().find(|e| e.kind.as_str() == "loop.touched").unwrap();
    assert_eq!(touched.data.unwrap()["files"], json!(["loop-notes.md"]));
    assert!(!h.repo.join("loop-notes.md").exists(), "the project is untouched");
    // Each wake starts from a clean copy: the second one wrote the file again, it did not add to it.
    assert_eq!(std::fs::read_to_string(copy.join("loop-notes.md")).unwrap(), "loop\n");
    let session_cwd = serde_json::to_value(h.solos.k.db.record(&run).unwrap().unwrap()).unwrap()["workdir"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(PathBuf::from(&session_cwd), copy.canonicalize().unwrap(), "its session works in the copy");
    // The person commits meanwhile: the next wake starts from that commit, without its old file.
    std::fs::write(h.repo.join("new.md"), "new\n").unwrap();
    for args in [&["add", "new.md"][..], &["commit", "-q", "-m", "new"]] {
        sh(&h.repo, args);
    }
    // The time it asked for outlived the merged wake; the person sees when and why.
    let slept = events(&h.solos, &run).into_iter().rfind(|e| e.kind.as_str() == "loop.slept").unwrap().data.unwrap();
    assert_eq!(slept["reason"], "self");
    assert!((slept["until"].as_i64().unwrap() - now_ms() - 600_000).abs() < 60_000, "{slept}");
    let status = h.solos.loop_view(&h.solos.loop_def(&id).unwrap()).unwrap()["status"].clone();
    assert_eq!((status["nextWakeReason"].as_str(), status["nextWakeWhy"].as_str()), (Some("self"), Some("等 CI 跑完")));

    // Paused: its clock does not wake it, the person still can.
    h.solos.pause_loop(&id, true).await.unwrap();
    h.solos.wake_loop(&id, WakeReason::Timer).await.unwrap();
    assert_eq!(count(&events(&h.solos, &run), "loop.woke"), 2);
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    std::fs::write(&go, "").unwrap();
    wait_until(&h.solos, &run, "a wake by hand", |e| count(e, "loop.woke") == 3).await;
    assert!(has(&events(&h.solos, &run), "loop.paused"));
    wait_until(&h.solos, &run, "the wake by hand ends", |e| count(e, "loop.slept") == 3).await;
    assert_eq!(std::fs::read_to_string(copy.join("loop-notes.md")).unwrap(), "loop\n", "what it left went first");
    assert!(copy.join("new.md").exists(), "at the project's latest commit");

    // Deleting the Loop removes its copy and the repository's entry for it.
    h.solos.delete_loop(&id).await.unwrap();
    assert!(!copy.exists());
    let list = std::process::Command::new("git").args(["worktree", "list"]).current_dir(&h.repo).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&list.stdout).lines().count(), 1, "only the person's own checkout");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Loop is not named by the person: until its agent titles its session it goes by the first
/// line of its prompt, and changing the prompt changes that.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_goes_by_its_prompt_until_its_agent_names_it() {
    let h = harness("loops-title", &[("lead", false), ("m1", false)], json!({}));
    let view = h
        .solos
        .create_loop(
            "ws",
            loop_input(&h.solos, json!({ "prompt": "\n  盯一下依赖更新\n细节……", "schedule": null, "wakeNow": false })),
        )
        .await
        .unwrap();
    assert_eq!(view["name"], "");
    assert_eq!(view["title"], "盯一下依赖更新");
    let id = view["id"].as_str().unwrap();
    let changed =
        h.solos.update_loop(id, loop_input(&h.solos, json!({ "prompt": "看 CI", "schedule": null }))).await.unwrap();
    assert_eq!(changed["title"], "看 CI");
    assert_eq!(
        serde_json::to_value(h.solos.k.db.record(view["solo"].as_str().unwrap()).unwrap().unwrap()).unwrap()["goal"],
        "看 CI"
    );
    let refused = h.solos.create_loop("ws", loop_input(&h.solos, json!({ "prompt": "  ", "schedule": null }))).await;
    assert!(refused.is_err(), "a Loop needs something to do");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An answer whose wake broke off is not lost (D7): the next wake that goes through brings it,
/// whether or not the agent ever read the wake that failed.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_whose_wake_failed_comes_in_the_next_wake() {
    let h = harness("loops-answer-failed", &[("lead", false), ("m1", false)], json!({}));
    let (id, run) = new_loop(&h.solos, "看看队列", Value::Null, true).await;
    wait_until(&h.solos, &run, "the first wake", |e| has(e, "loop.slept")).await;
    let (text, err) =
        tool(&h.solos, &run, "lead", "ask_user", json!({ "question": "先修哪个？", "why": "只有你能定" })).await;
    assert!(!err, "{text}");
    let key = events(&h.solos, &run)
        .into_iter()
        .rfind(|e| e.kind.as_str() == "question.escalated")
        .and_then(|e| e.data.unwrap()["key"].as_str().map(str::to_owned))
        .unwrap();
    std::fs::write(h.dir.join("fake/loop-exit"), "").unwrap();
    let live = h.solos.solo(&run).unwrap();
    h.solos.solo_action(&live, &action_of(json!({ "type": "answer", "key": key, "answer": "先修导出" }))).unwrap();
    wait_until(&h.solos, &run, "the answer's wake fails", |e| has(e, "loop.failed")).await;
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &run, "the next wake", |e| count(e, "loop.slept") == 2).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains("问：先修哪个？\n  答：先修导出"), "{prompt}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Loop's questions go the way the lead's do: the person's message in its conversation carries
/// those still open with their keys, withdraws none itself, and the Loop withdraws those it
/// answers with `settle_questions`; the others stay for the person.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_settles_the_questions_answered_in_its_conversation() {
    let h = harness("loops-settle", &[("lead", false), ("m1", false)], json!({}));
    let (_, run) = new_loop(&h.solos, "看看队列", Value::Null, true).await;
    wait_until(&h.solos, &run, "the first wake", |e| has(e, "loop.slept")).await;
    for q in ["先修哪个？", "要不要发版？"] {
        let (text, err) = tool(&h.solos, &run, "lead", "ask_user", json!({ "question": q, "why": "只有你能定" })).await;
        assert!(!err, "{text}");
    }
    let keys: Vec<String> = events(&h.solos, &run)
        .iter()
        .filter(|e| e.kind.as_str() == "question.escalated")
        .map(|e| e.data.as_ref().unwrap()["key"].as_str().unwrap().to_string())
        .collect();
    let live = h.solos.solo(&run).unwrap();
    h.solos
        .solo_action(&live, &action_of(json!({ "type": "message", "member": "lead", "text": "[me] 先修导出" })))
        .unwrap();
    // The fake agent says back what it read.
    wait_until(&h.solos, &run, "its reply", |e| {
        e.iter().any(|e| {
            e.kind.as_str() == "member.message"
                && e.text.contains("回复：先修导出")
                && keys.iter().all(|k| e.text.contains(k.as_str()))
        })
    })
    .await;
    let sent = events(&h.solos, &run).into_iter().rfind(|e| e.kind.as_str() == "user.message").unwrap();
    assert_eq!(sent.data.as_ref().unwrap()["questions"], json!(keys));
    assert!(!has(&events(&h.solos, &run), "decision.withdrawn"), "the message withdraws nothing itself");

    let (text, err) = tool(&h.solos, &run, "lead", "settle_questions", json!({ "keys": [keys[0]] })).await;
    assert!(!err, "{text}");
    let gone: Vec<Event> =
        events(&h.solos, &run).into_iter().filter(|e| e.kind.as_str() == "decision.withdrawn").collect();
    assert_eq!(gone.len(), 1);
    let d = gone[0].data.as_ref().unwrap();
    assert!(d["key"] == keys[0].as_str() && d["reason"] == "replied" && gone[0].seq > sent.seq);
    let open = |solos: &Solos| {
        let st = solos.solo(&run).unwrap();
        let st = st.hub.st.lock().unwrap();
        st.pending.keys().cloned().collect::<Vec<_>>()
    };
    assert_eq!(open(&h.solos), [keys[1].clone()], "the other one still waits for the person");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A wake whose agent exits in the middle fails on record and frees the clock: the next wake
/// works. `next_wake` belongs to a wake's turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_wake_frees_the_clock_and_next_wake_counts_from_the_turns_end() {
    let h = harness("loops-failed", &[("lead", false), ("m1", false)], json!({}));
    std::fs::write(h.dir.join("fake/loop-exit"), "").unwrap();
    let (id, run) = new_loop(&h.solos, "巡检", cron("*/30 * * * *"), true).await;
    wait_until(&h.solos, &run, "the wake fails", |e| has(e, "loop.failed")).await;
    let view = h.solos.loop_view(&h.solos.loop_def(&id).unwrap()).unwrap();
    assert_eq!(view["status"]["phase"], "failed");
    assert!(view["status"]["nextWakeAt"].is_i64(), "the clock goes on");
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &run, "the next wake works", |e| has(e, "loop.slept")).await;
    assert_eq!(h.solos.loop_view(&h.solos.loop_def(&id).unwrap()).unwrap()["status"]["phase"], "sleeping");

    // Outside a wake there is nothing to ask for.
    let (text, err) = tool(&h.solos, &run, "lead", "next_wake", json!({ "after_seconds": 600, "reason": "r" })).await;
    assert!(err && text.contains("不是一次醒来"), "{text}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Whoever reads a Loop the moment its wake ends on record (`loop.failed`, `loop.slept`) finds it
/// no longer awake, as the app does when it reads the Loop on that event: the wake is freed in
/// the same hold of the Loop's clock that writes the event. A thread of its own keeps holding the
/// clock and looking at both, so it would catch the event written while the wake still stood.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_read_on_the_event_that_ends_its_wake_is_no_longer_awake() {
    let h = harness("loops-read-on-end", &[("lead", false), ("m1", false)], json!({}));
    let ended = |solos: &Solos, solo: &str| {
        let ends = [EventKind::LoopFailed, EventKind::LoopSlept];
        ends.into_iter().filter(|k| solos.k.db.latest_event(solo, *k).unwrap().is_some()).count()
    };
    let watch = |id: String, solo: String| {
        let solos = h.solos.clone();
        std::thread::spawn(move || {
            let mut caught = vec![];
            let deadline = std::time::Instant::now() + Duration::from_secs(60);
            while std::time::Instant::now() < deadline {
                let (awake, ended) =
                    crate::testkit::with_loop_clock(&solos, &id, |awake| (awake, ended(&solos, &solo)));
                if awake && ended > 0 {
                    caught.push(ended);
                }
                if !awake && ended > 0 {
                    break;
                }
            }
            caught
        })
    };
    // Each Loop wakes once: the first's agent exits in the middle of the wake, the others sleep.
    std::fs::write(h.dir.join("fake/loop-exit"), "").unwrap();
    for (n, end) in ["loop.failed", "loop.slept", "loop.slept", "loop.slept"].into_iter().enumerate() {
        let (id, solo) = new_loop(&h.solos, &format!("巡检 {n}"), Value::Null, false).await;
        let watcher = watch(id.clone(), solo.clone());
        h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
        wait_until(&h.solos, &solo, "the wake ends", |e| has(e, end)).await;
        let caught = tokio::task::spawn_blocking(move || watcher.join().unwrap()).await.unwrap();
        assert!(caught.is_empty(), "{end} was on record while the wake stood");
        let phase = h.solos.loop_view(&h.solos.loop_def(&id).unwrap()).unwrap()["status"]["phase"].clone();
        assert_eq!(phase, if n == 0 { "failed" } else { "sleeping" });
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Deleting a Loop's session as a run deletes the Loop; it is not paused or stopped as a run.
#[tokio::test(flavor = "multi_thread")]
async fn a_loops_session_is_not_a_subtask_to_pause_stop_or_delete_alone() {
    let h = harness("loops-session", &[("lead", false), ("m1", false)], json!({}));
    let (id, run) = new_loop(&h.solos, "巡检", Value::Null, true).await;
    wait_until(&h.solos, &run, "the wake", |e| has(e, "loop.slept")).await;
    for kind in ["pause", "cancel"] {
        let refused = request(&h, &run, &req(json!({ "type": kind }))).await;
        assert!(refused.is_err(), "{kind}");
    }
    assert_eq!(h.solos.loop_of(&run).map(|d| d.id).as_deref(), Some(id.as_str()));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// When a Loop wakes next is on record whenever it changes, so a restart keeps a new schedule, a
/// pause and a resume.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_keeps_when_it_wakes_after_a_new_schedule_or_a_pause() {
    let h = harness("loops-schedule", &[("lead", false), ("m1", false)], json!({}));
    let (id, _) = new_loop(&h.solos, "巡检", Value::Null, false).await;
    let next_after_restart = || {
        let restarted = served_solos(&h.dir, |_| {});
        restarted.start_loops().unwrap();
        restarted.loop_view(&restarted.loop_def(&id).unwrap()).unwrap()["status"]["nextWakeAt"].clone()
    };
    assert!(next_after_restart().is_null());
    h.solos
        .update_loop(&id, loop_input(&h.solos, json!({ "prompt": "巡检", "schedule": cron("*/30 * * * *") })))
        .await
        .unwrap();
    let next = next_after_restart().as_i64().unwrap();
    assert!(next % 1_800_000 == 0 && next > now_ms() - 60_000 && next <= now_ms() + 1_800_000, "{next}");
    let refused =
        h.solos.update_loop(&id, loop_input(&h.solos, json!({ "prompt": "巡检", "schedule": cron("0 9 * *") }))).await;
    assert!(format!("{:#}", refused.unwrap_err()).contains("5 段"));
    h.solos.pause_loop(&id, true).await.unwrap();
    assert!(next_after_restart().is_null());
    h.solos.pause_loop(&id, false).await.unwrap();
    assert!(next_after_restart().is_i64());
    h.solos.update_loop(&id, loop_input(&h.solos, json!({ "prompt": "巡检", "schedule": null }))).await.unwrap();
    assert!(next_after_restart().is_null());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Every Loop's clock is read in Janus's time zone: choosing another moves each next wake to that
/// zone's wall clock, and an unknown zone is refused.
#[tokio::test(flavor = "multi_thread")]
async fn loops_wake_by_janus_time_zone() {
    let h = harness("loops-zone", &[("lead", false), ("m1", false)], json!({}));
    h.solos.k.save_time_zone(&json!({ "zone": "Etc/UTC" })).unwrap();
    let (id, _) = new_loop(&h.solos, "早报", cron("0 9 * * *"), false).await;
    let next = || h.solos.loop_view(&h.solos.loop_def(&id).unwrap()).unwrap()["status"]["nextWakeAt"].as_i64().unwrap();
    let wall = |zone: &str| {
        jiff::Timestamp::from_millisecond(next())
            .unwrap()
            .to_zoned_datetime(jiff::tz::TimeZone::get(zone).unwrap())
            .time()
    };
    assert_eq!(wall("UTC"), jiff::civil::time(9, 0, 0, 0));
    h.solos.k.save_time_zone(&json!({ "zone": "Asia/Shanghai" })).unwrap();
    assert_eq!(wall("Asia/Shanghai"), jiff::civil::time(9, 0, 0, 0), "nine in Shanghai now");
    let view = h.solos.k.time_zone_view(janus_base::lang::Lang::Zh).unwrap();
    assert_eq!((view["zone"].as_str(), view["using"].as_str()), (Some("Asia/Shanghai"), Some("Asia/Shanghai")));
    assert!(view["zones"].as_array().unwrap().iter().any(|z| z["label"] == "GMT+08:00 Asia/Shanghai"), "{view}");
    assert!(h.solos.k.save_time_zone(&json!({ "zone": "Mars/Olympus" })).is_err(), "no such zone");
    assert_eq!(
        h.solos.k.time_zone_view(janus_base::lang::Lang::Zh).unwrap()["zone"],
        "Asia/Shanghai",
        "a refused zone changes nothing"
    );
    h.solos.k.save_time_zone(&json!({ "zone": "" })).unwrap();
    assert_eq!(
        h.solos.k.time_zone_view(janus_base::lang::Lang::Zh).unwrap()["using"],
        janus_kernel::prefs::zone_name(&jiff::tz::TimeZone::system())
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Deleting a project is told (`Happened::ProjectGone`): its Loop goes with its session, and its project
/// memory with it, each by the part it belongs to.
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_projects_loop_and_memories_go_with_it() {
    let h = harness("loops-project-gone", &[("lead", false), ("m1", false)], json!({}));
    let (id, solo) = new_loop(&h.solos, "看看有什么新 issue", Value::Null, false).await;
    crate::testkit::write_memory(&h.solos.k.db, "ws", "n1", "先装依赖");
    h.solos.library.delete_project("ws").unwrap();
    assert!(h.solos.k.db.memories("ws").unwrap().is_empty(), "the memories go at once");
    let gone = settle(&h.solos, Duration::from_secs(10), || {
        h.solos.loop_def(&id).is_err() && h.solos.k.db.record(&solo).unwrap().is_none()
    })
    .await;
    assert!(gone, "the Loop and its session go");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After a restart, a Loop wakes when its last `loop.scheduled` said; one whose time passed while
/// Janus was down wakes once, in a session reopened from its log.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_that_missed_its_time_wakes_once_after_a_restart() {
    let h = harness("loops-restart", &[("lead", false), ("m1", false)], json!({}));
    let (id, run) = new_loop(&h.solos, "巡检", cron("0 * * * *"), true).await;
    wait_until(&h.solos, &run, "the first wake", |e| has(e, "loop.slept")).await;
    // Pretend the hour passed while the service was down.
    let live = h.solos.solo(&run).unwrap();
    h.solos.sessions.emit(
        &live,
        ev(EventKind::LoopScheduled, Actor::Janus, "排好下次开工")
            .data(json!({ "until": now_ms() - 1, "reason": "timer" })),
    );
    stop(&h.solos).await;
    let restarted = served_solos(&h.dir, |_| {});
    restarted.recover().unwrap();
    restarted.sessions.recover().unwrap();
    assert_eq!(status(&restarted, &run), "interrupted");
    restarted.start_loops().unwrap();
    wait_until(&restarted, &run, "it wakes once after the restart", |e| count(e, "loop.woke") == 2).await;
    let second = events(&restarted, &run).into_iter().filter(|e| e.kind.as_str() == "loop.woke").nth(1).unwrap();
    assert_eq!(second.data.unwrap()["reason"], "timer");
    wait_until(&restarted, &run, "and sleeps again", |e| count(e, "loop.slept") == 2).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(count(&events(&restarted, &run), "loop.woke"), 2, "missed wakes are not made up one by one");
    assert!(restarted.loop_def(&id).is_ok());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What a Loop dispatched came to an end and Janus stopped before it woke for it: it wakes for it
/// once Janus starts again, and only once.
#[tokio::test(flavor = "multi_thread")]
async fn a_result_no_wake_heard_of_wakes_the_loop_after_a_restart() {
    let h = harness("loops-heard", &[("lead", false), ("m1", false)], json!({}));
    let (_, run) = new_loop(&h.solos, "巡检", Value::Null, true).await;
    wait_until(&h.solos, &run, "the first wake", |e| has(e, "loop.slept")).await;
    let ended = json!({ "run": "r-gone", "key": "k", "status": "delivered" });
    h.solos.sessions.record(&run, ev(EventKind::LoopDispatchEnded, Actor::Janus, "派出的任务").data(ended)).unwrap();
    for _ in 0..2 {
        stop(&h.solos).await;
        let restarted = served_solos(&h.dir, |_| {});
        restarted.recover().unwrap();
        restarted.sessions.recover().unwrap();
        restarted.start_loops().unwrap();
        wait_until(&restarted, &run, "it wakes for it", |e| count(e, "loop.slept") == 2).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let woke = events(&restarted, &run).into_iter().rfind(|e| e.kind() == EventKind::LoopWoke).unwrap();
        assert_eq!(woke.data.unwrap()["reason"], "dispatch");
        assert_eq!(count(&events(&restarted, &run), "loop.woke"), 2);
        stop(&restarted).await;
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person's answers reach the agent in the wake they cause, with the questions; a question
/// the Loop asked outlives its session and a restart, and answering it brings the session back.
#[tokio::test(flavor = "multi_thread")]
async fn answers_come_in_the_next_wake_and_questions_outlive_the_session() {
    let h = harness("loops-answers", &[("lead", false), ("m1", false)], json!({}));
    let (_, run) = new_loop(&h.solos, "看看队列", Value::Null, true).await;
    wait_until(&h.solos, &run, "the first wake", |e| has(e, "loop.slept")).await;
    let ask = |q: &str| {
        let (app, run, q) = (h.solos.clone(), run.clone(), q.to_string());
        async move {
            let (text, err) = tool(&app, &run, "lead", "ask_user", json!({ "question": q, "why": "只有你能定" })).await;
            assert!(!err, "{text}");
            events(&app, &run)
                .into_iter()
                .rfind(|e| e.kind.as_str() == "question.escalated")
                .and_then(|e| e.data.unwrap()["key"].as_str().map(str::to_owned))
                .unwrap()
        }
    };
    let first = ask("先修哪个？").await;
    let live = h.solos.solo(&run).unwrap();
    h.solos
        .solo_action(
            &live,
            &action_of(json!({ "type": "answer", "key": first, "answer": "先修导出", "note": "今天就要" })),
        )
        .unwrap();
    wait_until(&h.solos, &run, "the answer's wake", |e| count(e, "loop.slept") == 2).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.starts_with("看看队列\n\n用户回答了你的问题："), "{prompt}");
    assert!(prompt.contains("问：先修哪个？\n  答：先修导出\n  备注：今天就要"), "{prompt}");

    // Asked, then the service restarts: the question still waits, and answering it reopens the
    // session and wakes the Loop with the answer.
    let second = ask("要不要发版？").await;
    stop(&h.solos).await;
    let restarted = served_solos(&h.dir, |_| {});
    restarted.recover().unwrap();
    restarted.sessions.recover().unwrap();
    restarted.start_loops().unwrap();
    let body = json!({ "type": "answer", "key": second, "answer": "发" });
    request_to(&restarted, &run, &req(body)).await.unwrap();
    wait_until(&restarted, &run, "the wake after the restart", |e| count(e, "loop.slept") == 3).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains("问：要不要发版？\n  答：发") && !prompt.contains("先修哪个"), "{prompt}");
    assert!(!has(&events(&restarted, &run), "decision.withdrawn"), "a Loop's questions are not withdrawn");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A project deleted while its Loop stayed (the deletion stopped halfway): the next start deletes
/// the Loop.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_whose_project_is_gone_goes_at_the_next_start() {
    let h = harness("loops-orphan", &[("lead", false), ("m1", false)], json!({}));
    let (id, solo) = new_loop(&h.solos, "看看有什么新 issue", Value::Null, false).await;
    stop(&h.solos).await;
    let restarted = served_solos(&h.dir, |_| {});
    restarted.k.db.delete_config(janus_store::ConfigKind::Project, "ws").unwrap();
    restarted.recover().unwrap();
    restarted.sessions.recover().unwrap();
    assert!(restarted.loop_def(&id).is_ok(), "it outlived its project");
    restarted.start_loops().unwrap();
    let gone = settle(&restarted, Duration::from_secs(10), || {
        restarted.loop_def(&id).is_err() && restarted.k.db.record(&solo).unwrap().is_none()
    })
    .await;
    assert!(gone, "the Loop and its session go");
    let _ = std::fs::remove_dir_all(&h.dir);
}
