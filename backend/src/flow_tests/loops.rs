//! Team Loops: a wake is one turn of the lead's session; what changes things is dispatched as
//! goal runs (once per key) through the queue; a question's answer wakes the Loop; wakes that
//! arrive while it is awake wait for the turn and merge; its clock follows `loop.scheduled`.

use super::*;
use janus_kernel::records::RecordsDb;
use janus_model::record::SoloKind;
use janus_model::record::status::RunOrigin;
use janus_solos::loops::LoopTool;
use janus_solos::loops::WakeReason;
use janus_solos::testkit::{cron, new_loop, wake_prompts};

#[tokio::test(flavor = "multi_thread")]
async fn a_loop_wakes_dispatches_once_per_key_and_sleeps() {
    let h = harness("loops", &[("lead", false), ("m1", false)], json!({}));
    let (id, run) = new_loop(&h.app.solos, "看看有什么新 issue", cron("0 * * * *"), true).await;
    assert_eq!(serde_json::to_value(h.app.k.db.record(&run).unwrap().unwrap()).unwrap()["kind"], "loop");
    assert_eq!(h.app.solos.loop_of(&run).map(|d| d.id).as_deref(), Some(id.as_str()), "found from the Loop");
    assert!(
        h.app.k.db.record(&run).unwrap().unwrap().origin.loop_id().is_none(),
        "loop_id names only a dispatching Loop"
    );

    // One wake: the prompt goes in as a turn from Janus, the turn ends, the Loop sleeps until its
    // schedule comes round.
    wait_until(&h.app, &run, "the first wake ends", |e| has(e, "loop.slept")).await;
    let evs = events(&h.app, &run);
    let woke = evs.iter().find(|e| e.kind.as_str() == "loop.woke").unwrap();
    assert_eq!(woke.data.as_ref().unwrap()["reason"], "manual");
    assert_eq!(woke.data.as_ref().unwrap()["n"], 1);
    let sent = evs.iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    assert_eq!(sent.actor, "janus", "a wake is Janus's prompt, not the person's");
    let text = sent.data.as_ref().unwrap()["text"].as_str().unwrap();
    assert_eq!(text, "看看有什么新 issue", "a wake sends the person's prompt and nothing else");
    let slept = evs.iter().find(|e| e.kind.as_str() == "loop.slept").unwrap().data.clone().unwrap();
    let until = slept["until"].as_i64().unwrap();
    assert_eq!(until % 3_600_000, 0, "on the hour, not counted from the end of the wake");
    assert!(until > now_ms() - 60_000 && until <= now_ms() + 3_600_000);
    assert_eq!(slept["reason"], "timer");
    assert_eq!(slept["summary"], "看过了：看看有什么新 issue");
    // Its system layer says how a Loop works; the person's prompt comes only in the wake's prompt.
    let layer = evs
        .iter()
        .find(|e| {
            e.kind.as_str() == "session.prompt" && e.data.as_ref().is_some_and(|d| d["channel"] == "collaboration")
        })
        .and_then(|e| e.data.as_ref().unwrap()["prompt"].as_str().map(str::to_owned))
        .unwrap();
    assert!(layer.starts_with("你是团队「") && !layer.contains("看看有什么新 issue"), "{layer}");
    // Its tools are named in the server's instructions, one line each, not in the layer; how a
    // tool is used is in its own description.
    let say = crate::engine::holding::janus::tool_instructions(
        SoloKind::Loop.tools(h.app.solos.solo(&run).unwrap().hub.members[0].propose_employees),
        janus_base::lang::Lang::Zh,
    );
    for tool in ["- dispatch：", "- ask_user：", "- next_wake："] {
        assert_eq!(say.matches(tool).count(), 1, "{tool}: {say}");
        assert!(!layer.contains(&format!("janus.{}", &tool[2..])), "{tool}: {layer}");
    }
    assert!(!layer.contains("github:owner/repo"), "the key's example is in the tool's description: {layer}");

    // The person names it; until then the first line of its prompt stands in, and a session title
    // (the fake agent gives one) does not name it.
    assert_eq!(h.app.solos.loop_def(&id).unwrap().title(), "看看有什么新 issue");
    let named =
        json!({ "name": "  issue 分拣\n多余的行", "prompt": "看看有什么新 issue", "schedule": cron("0 * * * *") });
    h.app.solos.update_loop(&id, &named).unwrap();
    assert_eq!(h.app.solos.loop_def(&id).unwrap().name, "issue 分拣");
    assert_eq!(serde_json::to_value(h.app.k.db.record(&run).unwrap().unwrap()).unwrap()["goal"], "issue 分拣");
    let unnamed = json!({ "name": "", "prompt": "看看有什么新 issue", "schedule": cron("0 * * * *") });
    assert_eq!(h.app.solos.update_loop(&id, &unnamed).unwrap()["title"], "看看有什么新 issue");

    // Its session has the Loop's tools, not the board's.
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [] })).await;
    assert!(err && text.contains("没有这个工具"), "{text}");

    // A dispatch is a goal run of the team, from this Loop, through the queue.
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "dispatch",
        json!({ "goal": "修复导出乱码", "key": "github:o/r#1", "source_url": "https://example.com/1" }),
    )
    .await;
    assert!(!err, "{text}");
    let made = h.app.k.db.dispatched_runs(&id, None, 10).unwrap();
    assert_eq!(made.len(), 1);
    let goal_run = made[0].id.clone();
    assert_eq!(
        made[0].origin,
        janus_kernel::records::RecordOrigin::Loop {
            loop_id: id.clone(),
            dispatch_key: "github:o/r#1".into(),
            source_url: Some("https://example.com/1".into())
        }
    );
    let queued = events(&h.app, &goal_run).into_iter().find(|e| e.kind.as_str() == "run.queued").unwrap();
    assert_eq!(queued.data.unwrap()["origin"]["loop"], id.as_str());
    // The same key again: nothing new, and the Loop is told which run has it.
    let (text, err) =
        tool(&h.app, &run, "lead", "dispatch", json!({ "goal": "再修一次", "key": "github:o/r#1" })).await;
    assert!(!err && text.contains(&goal_run), "{text}");
    assert_eq!(h.app.k.db.dispatched_runs(&id, None, 10).unwrap().len(), 1, "one run per key");
    let (_, err) = tool(&h.app, &run, "lead", "dispatch", json!({ "goal": "", "key": "k" })).await;
    assert!(err, "a dispatch needs a goal");
    // A question to the person does not hold the Loop; the answer wakes it.
    let (text, err) =
        tool(&h.app, &run, "lead", "ask_user", json!({ "question": "先修哪个？", "why": "只有你知道优先级" })).await;
    assert!(!err, "{text}");
    let asked = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "question.escalated").unwrap();
    let key = asked.data.unwrap()["key"].as_str().unwrap().to_string();
    // The team's page lists it under 待处理 as the Loop's row, a Solo's.
    let inbox = h.app.inbox(janus_base::lang::Lang::Zh, now_ms()).unwrap();
    let row = inbox.by_team.values().flatten().find(|w| w.run == run).expect("the Loop's row on its team's page");
    assert_eq!((row.r#loop.as_deref(), row.owner), (Some(id.as_str()), LogOwner::Solo));
    let live = h.app.solos.solo(&run).unwrap();
    h.app.solos.solo_action(&live, &action_of(json!({ "type": "answer", "key": key, "answer": "先修导出" }))).unwrap();
    wait_until(&h.app, &run, "the answer wakes it", |e| count(e, "loop.slept") == 2).await;
    let second = events(&h.app, &run).into_iter().filter(|e| e.kind.as_str() == "loop.woke").nth(1).unwrap();
    assert_eq!(second.data.unwrap()["reason"], "answer");
    // Each wake names the runs it dispatched, still at work or ended since.
    let prompt = events(&h.app, &run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "user.message" && e.actor == "janus")
        .nth(1)
        .and_then(|e| e.data?["text"].as_str().map(str::to_owned))
        .unwrap();
    assert!(prompt.contains(&format!("- {goal_run}（key github:o/r#1）")), "{prompt}");

    // The person talking to it is a turn of its own, not a wake: the clock does not move.
    let before = h.app.solos.loop_view(&h.app.solos.loop_def(&id).unwrap()).unwrap()["status"]["nextWakeAt"].clone();
    h.app
        .solos
        .solo_action(&live, &action_of(json!({ "type": "message", "member": "lead", "text": "[me] 你好" })))
        .unwrap();
    wait_until(&h.app, &run, "its reply", |e| {
        e.iter().any(|e| e.kind.as_str() == "member.message" && e.text.contains("回复：你好"))
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let view = h.app.solos.loop_view(&h.app.solos.loop_def(&id).unwrap()).unwrap();
    assert_eq!(view["status"]["nextWakeAt"], before);
    assert_eq!(count(&events(&h.app, &run), "loop.woke"), 2);
    assert_eq!(
        view["status"]["dispatched"]["starting"].as_i64().or(view["status"]["dispatched"]["running"].as_i64()),
        Some(1)
    );

    // Deleting the Loop removes its session; the run it dispatched stays.
    h.app.solos.delete_loop(&id).await.unwrap();
    assert!(h.app.k.db.record(&run).unwrap().is_none());
    assert!(h.app.k.db.record(&goal_run).unwrap().is_some());
    assert!(h.app.solos.loops(None).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After a restart, a Loop wakes when its last `loop.scheduled` said; one whose time passed while
/// Janus was down wakes once, in a session reopened from its log.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_that_missed_its_time_wakes_once_after_a_restart() {
    let h = harness("loops-restart", &[("lead", false), ("m1", false)], json!({}));
    let (id, run) = new_loop(&h.app.solos, "巡检", cron("0 * * * *"), true).await;
    wait_until(&h.app, &run, "the first wake", |e| has(e, "loop.slept")).await;
    // Pretend the hour passed while the service was down.
    let live = h.app.solos.solo(&run).unwrap();
    h.app.sessions.emit(
        &live,
        ev(EventKind::LoopScheduled, Actor::Janus, "排好下次开工")
            .data(json!({ "until": now_ms() - 1, "reason": "timer" })),
    );
    stop(&h.app).await;
    let restarted = served_app(&h.dir, |_| {});
    restarted.runs.recover().unwrap();
    assert_eq!(status(&restarted, &run), "interrupted");
    restarted.solos.start_loops().unwrap();
    wait_until(&restarted, &run, "it wakes once after the restart", |e| count(e, "loop.woke") == 2).await;
    let second = events(&restarted, &run).into_iter().filter(|e| e.kind.as_str() == "loop.woke").nth(1).unwrap();
    assert_eq!(second.data.unwrap()["reason"], "timer");
    wait_until(&restarted, &run, "and sleeps again", |e| count(e, "loop.slept") == 2).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(count(&events(&restarted, &run), "loop.woke"), 2, "missed wakes are not made up one by one");
    assert!(restarted.solos.loop_def(&id).is_ok());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person's answers reach the agent in the wake they cause, with the questions; a question
/// the Loop asked outlives its session and a restart, and answering it brings the session back.
#[tokio::test(flavor = "multi_thread")]
async fn answers_come_in_the_next_wake_and_questions_outlive_the_session() {
    let h = harness("loops-answers", &[("lead", false), ("m1", false)], json!({}));
    let (_, run) = new_loop(&h.app.solos, "看看队列", Value::Null, true).await;
    wait_until(&h.app, &run, "the first wake", |e| has(e, "loop.slept")).await;
    let ask = |q: &str| {
        let (app, run, q) = (h.app.clone(), run.clone(), q.to_string());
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
    let live = h.app.solos.solo(&run).unwrap();
    h.app
        .solos
        .solo_action(
            &live,
            &action_of(json!({ "type": "answer", "key": first, "answer": "先修导出", "note": "今天就要" })),
        )
        .unwrap();
    wait_until(&h.app, &run, "the answer's wake", |e| count(e, "loop.slept") == 2).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.starts_with("看看队列\n\n用户回答了你的问题："), "{prompt}");
    assert!(prompt.contains("问：先修哪个？\n  答：先修导出\n  备注：今天就要"), "{prompt}");

    // Asked, then the service restarts: the question still waits, and answering it reopens the
    // session and wakes the Loop with the answer.
    let second = ask("要不要发版？").await;
    stop(&h.app).await;
    let restarted = served_app(&h.dir, |_| {});
    restarted.runs.recover().unwrap();
    restarted.solos.start_loops().unwrap();
    let body = json!({ "type": "answer", "key": second, "answer": "发" });
    restarted.request_action(&run, &req(body)).await.unwrap();
    wait_until(&restarted, &run, "the wake after the restart", |e| count(e, "loop.slept") == 3).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains("问：要不要发版？\n  答：发") && !prompt.contains("先修哪个"), "{prompt}");
    assert!(!has(&events(&restarted, &run), "decision.withdrawn"), "a Loop's questions are not withdrawn");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run a Loop dispatched owns its goal until it ends: the Loop can pass it what it knows while
/// it works (`dispatch` with the same key, only to its own runs), and its end wakes the Loop with
/// what it came to. A paused Loop is not woken, and hears of it in its next wake.
#[tokio::test(flavor = "multi_thread")]
async fn a_dispatched_runs_end_wakes_its_loop_with_what_it_came_to() {
    let h = harness("loops-ended", &[("lead", false), ("m1", false)], json!({}));
    let (id, run) = new_loop(&h.app.solos, "盯着导出", Value::Null, true).await;
    wait_until(&h.app, &run, "the first wake", |e| has(e, "loop.slept")).await;
    let dispatch = |key: &str| {
        let (app, run, key) = (h.app.clone(), run.clone(), key.to_string());
        async move {
            let (text, err) =
                tool(&app, &run, "lead", "dispatch", json!({ "goal": format!("处理 {key}"), "key": key })).await;
            assert!(!err, "{text}");
            let team = app.solos.loop_def(&app.solos.loop_of(&run).unwrap().id).unwrap().team;
            app.k.db.dispatched(&team, RunOrigin::Loop, &key).unwrap().unwrap().0
        }
    };
    let (a, b) = (dispatch("a").await, dispatch("b").await);
    wait_until(&h.app, &a, "a's lead works", |e| {
        e.iter().any(|e| e.kind.as_str() == "session.prompt" && e.text.contains("目标提示"))
    })
    .await;

    // While it works, the same key passes what the Loop knows to its lead, said to come from the
    // Loop; nothing new is dispatched.
    let (text, err) =
        tool(&h.app, &run, "lead", "dispatch", json!({ "goal": "导出要支持 UTF-8 BOM", "key": "a" })).await;
    assert!(!err && text.contains("转告给它的负责人"), "{text}");
    let note = events(&h.app, &a).into_iter().rfind(|e| e.kind.as_str() == "user.message").unwrap();
    assert_eq!((note.actor.as_str(), note.to.as_deref()), ("janus", Some("lead")));
    let said = note.data.unwrap()["text"].as_str().unwrap().to_string();
    assert!(said.contains("来自团队的值班") && said.contains("UTF-8 BOM"), "says who it is from: {said}");
    assert_eq!(h.app.k.db.dispatched_runs(&id, None, 10).unwrap().len(), 2, "a and b");
    // Only to its own runs: another Loop of the team with the same key passes nothing on.
    let (_, other) = new_loop(&h.app.solos, "盯着别的", Value::Null, true).await;
    wait_until(&h.app, &other, "the other wake", |e| has(e, "loop.slept")).await;
    let (text, err) = tool(&h.app, &other, "lead", "dispatch", json!({ "goal": "冒充", "key": "a" })).await;
    assert!(!err && text.contains("不是你派出的"), "{text}");
    assert!(!events(&h.app, &a).iter().any(|e| e.kind.as_str() == "user.message" && e.text.contains("冒充")));

    // Cancelled by the person: the Loop wakes, told it was their decision.
    h.app.request_action(&b, &req(json!({ "type": "cancel" }))).await.unwrap();
    wait_until(&h.app, &run, "the cancel's wake", |e| count(e, "loop.slept") == 2).await;
    let woke = events(&h.app, &run).into_iter().rfind(|e| e.kind.as_str() == "loop.woke").unwrap();
    assert_eq!(woke.data.unwrap()["reason"], "dispatch");
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    let at_work =
        format!("盯着导出\n\n你派出、还在进行的任务：\n- {a}（key a）：进行中\n\n上次醒来后结束的、你派出的任务");
    assert!(prompt.starts_with(&at_work), "{prompt}");
    assert!(prompt.contains(&format!("- {b}（key b）：被用户取消")), "{prompt}");

    // Delivered: woken with the delivery's summary; a run that ended takes no more notes.
    finish_lead(&h);
    wait_until(&h.app, &run, "the delivery's wake", |e| count(e, "loop.slept") == 3).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    let delivered = events(&h.app, &a).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap();
    let summary = delivered.data.unwrap()["summary"].as_str().unwrap().to_string();
    assert!(
        prompt.contains(&format!("- {a}（key a）：已交付，用户在收件箱里验收\n  {}", clip(summary.trim(), 600))),
        "{prompt}"
    );
    let (text, err) = tool(&h.app, &run, "lead", "dispatch", json!({ "goal": "还有", "key": "a" })).await;
    assert!(!err && text.contains("没有再派") && text.contains(summary.trim()), "{text}");

    // Paused: the end is noted but does not wake it; the next wake tells it.
    h.app.solos.pause_loop(&id, true).unwrap();
    let c = dispatch("c").await;
    wait_until(&h.app, &run, "c's end is noted", |e| count(e, "loop.dispatch_ended") == 3).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(count(&events(&h.app, &run), "loop.woke"), 3, "a paused Loop sleeps on");
    h.app.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.app, &run, "the wake by hand", |e| count(e, "loop.slept") == 4).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains(&format!("- {c}（key c）：已交付")) && !prompt.contains(&b), "{prompt}");

    // Its system layer says the run owns its goal; dispatch's description, said once there, says
    // how to pass on what it knows and that the run's end wakes the Loop.
    let layer = h.app.solos.loop_collaboration(&h.app.solos.solo(&run).unwrap());
    assert!(layer.contains("在结束前对自己的目标负责") && !layer.contains("唤醒你"), "{layer}");
    let dispatch = LoopTool::Dispatch.definition(janus_base::lang::Lang::Zh);
    let dispatch = dispatch["description"].as_str().unwrap();
    assert!(dispatch.contains("转告给它的负责人") && dispatch.contains("任务结束时会唤醒你"), "{dispatch}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A dispatched run that is paused is not "at work" to its Loop (D2): the wake says who paused
/// it, and dispatching the same key says it waits rather than that it is still going.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_hears_its_dispatched_run_is_paused() {
    let h = harness("loops-paused-run", &[("lead", false), ("m1", false)], json!({}));
    let (id, run) = new_loop(&h.app.solos, "盯着导出", Value::Null, true).await;
    wait_until(&h.app, &run, "the first wake", |e| has(e, "loop.slept")).await;
    let (text, err) = tool(&h.app, &run, "lead", "dispatch", json!({ "goal": "处理 a", "key": "a" })).await;
    assert!(!err, "{text}");
    let team = h.app.solos.loop_def(&id).unwrap().team;
    let a = h.app.k.db.dispatched(&team, RunOrigin::Loop, "a").unwrap().unwrap().0;
    wait_until(&h.app, &a, "a's lead works", |e| {
        e.iter().any(|e| e.kind.as_str() == "session.prompt" && e.text.contains("目标提示"))
    })
    .await;
    h.app.request_action(&a, &req(json!({ "type": "pause" }))).await.unwrap();
    h.app.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.app, &run, "the wake by hand", |e| count(e, "loop.slept") == 2).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains(&format!("- {a}（key a）：用户暂停了它，等用户继续")), "{prompt}");
    let (text, err) = tool(&h.app, &run, "lead", "dispatch", json!({ "goal": "还有", "key": "a" })).await;
    assert!(!err && text.contains("没有再派") && text.contains("用户暂停了它"), "{text}");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Loop made while the app is in English is told everything in English: its system layer, its
/// tools and what they return.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_in_english_is_told_everything_in_english() {
    let h = harness("loops-english", &[("lead", false)], json!({}));
    h.app.k.save_language(&json!({ "language": "en" })).unwrap();
    let (_, run) = new_loop(&h.app.solos, "Watch the queue", Value::Null, true).await;
    wait_until(&h.app, &run, "the first wake ends", |e| has(e, "loop.slept")).await;
    let live = h.app.solos.solo(&run).unwrap();
    assert_eq!(live.hub.lang, janus_base::lang::Lang::En);
    let layer = h.app.solos.loop_collaboration(&live);
    assert!(layer.starts_with("You are the Loop of the team"), "{layer}");
    assert!(
        crate::engine::holding::janus::tool_instructions(
            SoloKind::Loop.tools(live.hub.members[0].propose_employees),
            live.hub.lang
        )
        .contains("- next_wake: ")
    );
    assert!(!layer.contains("值班"), "{layer}");
    let tools = crate::engine::holding::janus::tool_list(
        SoloKind::Loop.tools(live.hub.members[0].propose_employees),
        live.hub.lang,
        janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS,
        &janus_agents::kinds::BoardWait::SHORT,
    );
    let about =
        |name: &str| tools.iter().find(|t| t["name"] == name).unwrap()["description"].as_str().unwrap().to_string();
    assert!(about("dispatch").starts_with("Start a goal run") && about("recall").starts_with("Search the team"));
    let (text, err) = tool(&h.app, &run, "lead", "dispatch", json!({ "goal": "", "key": "k" })).await;
    assert!(err && text == "goal and key must both be given", "{text}");
    let (text, err) = tool(&h.app, &run, "lead", "next_wake", json!({ "after_seconds": 120, "reason": "x" })).await;
    assert!(err && text == "This is not a wake: only a wake's turn can set when to wake next", "{text}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A team deleted while its Loop stayed (the deletion stopped halfway): the next start deletes
/// the Loop.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_whose_team_is_gone_goes_at_the_next_start() {
    let h = harness("loops-orphan", &[("lead", false), ("m1", false)], json!({}));
    let (id, solo) = new_loop(&h.app.solos, "看看有什么新 issue", Value::Null, false).await;
    stop(&h.app).await;
    let restarted = served_app(&h.dir, |_| {});
    restarted.k.db.delete_config(janus_store::ConfigKind::Team, "ws").unwrap();
    restarted.runs.recover().unwrap();
    assert!(restarted.solos.loop_def(&id).is_ok(), "it outlived its team");
    restarted.solos.start_loops().unwrap();
    let gone = settle(&restarted, Duration::from_secs(10), || {
        restarted.solos.loop_def(&id).is_err() && restarted.k.db.record(&solo).unwrap().is_none()
    })
    .await;
    assert!(gone, "the Loop and its session go");
    let _ = std::fs::remove_dir_all(&h.dir);
}
