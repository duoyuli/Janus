//! Project Loops: a wake is one turn of its session; what changes things is dispatched as
//! goal runs (once per key) through the queue; a question's answer wakes the Loop; wakes that
//! arrive while it is awake wait for the turn and merge; its clock follows `loop.scheduled`.

use super::*;
use janus_base::sys::RealPath;
use janus_kernel::records::RecordsDb;
use janus_model::loops::WakeReason;
use janus_model::record::SoloKind;
use janus_model::record::status::RunOrigin;
use janus_model::tools::{ChatMay, Dispatches};
use janus_solos::loops::LoopTool;
use janus_solos::testkit::{cron, loop_input, new_loop, wake_prompts};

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
    assert!(layer.starts_with("你是项目「") && !layer.contains("看看有什么新 issue"), "{layer}");
    // Its tools are named in the server's instructions, one line each, not in the layer; how a
    // tool is used is in its own description.
    let say = janus_solos::Solos::tool_instructions(
        SoloKind::Loop.tools(ChatMay::default(), Dispatches::Runs),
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
    let named = |name: &str| {
        let fields = json!({ "name": name, "prompt": "看看有什么新 issue", "schedule": cron("0 * * * *") });
        loop_input(&h.app.solos, fields)
    };
    h.app.solos.update_loop(&id, named("  issue 分拣\n多余的行")).await.unwrap();
    assert_eq!(h.app.solos.loop_def(&id).unwrap().name, "issue 分拣");
    assert_eq!(serde_json::to_value(h.app.k.db.record(&run).unwrap().unwrap()).unwrap()["goal"], "issue 分拣");
    assert_eq!(h.app.solos.update_loop(&id, named("")).await.unwrap()["title"], "看看有什么新 issue");

    // Its session has the Loop's tools, not the board's.
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [] })).await;
    assert!(err && text.contains("没有这个工具"), "{text}");

    // A dispatch is a goal run of the project, from this Loop, through the queue.
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "dispatch",
        json!({ "goal": "修复导出乱码", "key": "github:o/r#1", "source_url": "https://example.com/1" }),
    )
    .await;
    assert!(!err, "{text}");
    let made = h.app.k.db.dispatched_by(&id, 0, 10).unwrap();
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
    assert_eq!(h.app.k.db.dispatched_by(&id, 0, 10).unwrap().len(), 1, "one run per key");
    let (_, err) = tool(&h.app, &run, "lead", "dispatch", json!({ "goal": "", "key": "k" })).await;
    assert!(err, "a dispatch needs a goal");
    // A question to the person does not hold the Loop; the answer wakes it.
    let (text, err) =
        tool(&h.app, &run, "lead", "ask_user", json!({ "question": "先修哪个？", "why": "只有你知道优先级" })).await;
    assert!(!err, "{text}");
    let asked = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "question.escalated").unwrap();
    let key = asked.data.unwrap()["key"].as_str().unwrap().to_string();
    // The project's page lists it under 待处理 as the Loop's row, a Solo's.
    let inbox = h.app.holding.inbox(janus_base::lang::Lang::Zh, now_ms()).unwrap();
    let row = inbox.by_project.values().flatten().find(|w| w.run == run).expect("the Loop's row on its project's page");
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
            let project = app.solos.loop_def(&app.solos.loop_of(&run).unwrap().id).unwrap().project;
            app.k.db.dispatched(&project, RunOrigin::Loop, &key).unwrap().unwrap().id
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
    let said = note.data.unwrap();
    assert_eq!(
        (&said["text"], &said["by"], &said["byName"]),
        (&json!("导出要支持 UTF-8 BOM"), &json!("loop"), &json!("盯着导出")),
        "says who it is from beside the words"
    );
    assert_eq!(h.app.k.db.dispatched_by(&id, 0, 10).unwrap().len(), 2, "a and b");
    // Only to its own runs: another Loop of the project with the same key passes nothing on.
    let (_, other) = new_loop(&h.app.solos, "盯着别的", Value::Null, true).await;
    wait_until(&h.app, &other, "the other wake", |e| has(e, "loop.slept")).await;
    let (text, err) = tool(&h.app, &other, "lead", "dispatch", json!({ "goal": "冒充", "key": "a" })).await;
    assert!(!err && text.contains("不是你派出的"), "{text}");
    assert!(!events(&h.app, &a).iter().any(|e| e.kind.as_str() == "user.message" && e.text.contains("冒充")));

    // Cancelled by the person: the Loop wakes, told it was their decision.
    h.app.holding.request_action(&b, &req(json!({ "type": "cancel" }))).await.unwrap();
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
    assert!(prompt.contains(&format!("- {a}（key a）：已交付\n  {}", clip(summary.trim(), 600))), "{prompt}");
    let (text, err) = tool(&h.app, &run, "lead", "dispatch", json!({ "goal": "还有", "key": "a" })).await;
    assert!(!err && text.contains("没有再派") && text.contains(summary.trim()), "{text}");

    // Paused: the end is noted but does not wake it; the next wake tells it.
    h.app.solos.pause_loop(&id, true).await.unwrap();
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
    let dispatch = LoopTool::Dispatch.definition(Dispatches::Runs, janus_base::lang::Lang::Zh);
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
    let project = h.app.solos.loop_def(&id).unwrap().project;
    let a = h.app.k.db.dispatched(&project, RunOrigin::Loop, "a").unwrap().unwrap().id;
    wait_until(&h.app, &a, "a's lead works", |e| {
        e.iter().any(|e| e.kind.as_str() == "session.prompt" && e.text.contains("目标提示"))
    })
    .await;
    h.app.holding.request_action(&a, &req(json!({ "type": "pause" }))).await.unwrap();
    h.app.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.app, &run, "the wake by hand", |e| count(e, "loop.slept") == 2).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains(&format!("- {a}（key a）：用户暂停了它，等用户继续")), "{prompt}");
    let (text, err) = tool(&h.app, &run, "lead", "dispatch", json!({ "goal": "还有", "key": "a" })).await;
    assert!(!err && text.contains("没有再派") && text.contains("用户暂停了它"), "{text}");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat a Loop opened that waits for the person is told as such: a wake names what it asks, and so
/// does a dispatch of the same key. Once the person dealt with it, its reply wakes the Loop.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_hears_that_its_chat_waits_for_the_person() {
    let h = harness("loops-chat-waits", &[("lead", false), ("m1", true)], json!({}));
    // The scripted agent answers as in a chat in a folder under a `chats` one.
    let at = h.dir.join("chats").join("repo");
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::rename(&h.repo, &at).unwrap();
    let mut project = h.app.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    project["path"] = json!(at.real_path().unwrap());
    h.app.k.db.put_config(ConfigKind::Project, "ws", &project, now_ms()).unwrap();
    let fields = json!({ "prompt": "看看 CI", "to": { "employee": "m1" }, "wakeNow": true });
    let view = h.app.solos.create_loop("ws", loop_input(&h.app.solos, fields)).await.unwrap();
    let (id, solo) = (view["id"].as_str().unwrap(), view["solo"].as_str().unwrap());
    wait_until(&h.app, solo, "the first wake", |e| has(e, "loop.slept")).await;
    let dispatch = |goal: &str| {
        let (app, solo, args) = (h.app.clone(), solo.to_string(), json!({ "goal": goal, "key": "k" }));
        async move { tool(&app, &solo, "lead", "dispatch", args).await }
    };
    let (text, err) = dispatch("[ask-diff] 写一份说明").await;
    assert!(!err && text.contains("已开对话"), "{text}");
    let chat = h.app.k.db.dispatched_by(id, 0, 10).unwrap()[0].id.clone();
    wait_until(&h.app, &chat, "it asks", |e| has(e, "approval.requested")).await;

    h.app.solos.wake_loop(id, WakeReason::Manual).await.unwrap();
    wait_until(&h.app, solo, "a wake by hand", |e| count(e, "loop.slept") == 2).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    let line = prompt.lines().find(|l| l.starts_with(&format!("- {chat}（key k）"))).unwrap();
    assert!(line.contains("在等用户处理") && line.contains("Write team.md"), "{prompt}");
    let (text, err) = dispatch("顺便写上日期").await;
    assert!(!err && text.contains("它在等用户处理"), "{text}");

    let asked = events(&h.app, &chat).into_iter().find(|e| e.kind.as_str() == "approval.requested").unwrap();
    let allow = json!({ "type": "approve", "key": asked.data.unwrap()["key"], "allow": true, "option": "a1" });
    h.app.solos.solo_action(&h.app.solos.solo(&chat).unwrap(), &action_of(allow)).unwrap();
    wait_until(&h.app, solo, "its reply's wake", |e| count(e, "loop.slept") >= 3).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains(&format!("- {chat}（key k）：回复了")), "{prompt}");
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
    assert!(layer.starts_with("You are the Loop of the project"), "{layer}");
    assert!(
        janus_solos::Solos::tool_instructions(
            SoloKind::Loop.tools(ChatMay::default(), Dispatches::Runs),
            live.hub.lang
        )
        .contains("- next_wake: ")
    );
    assert!(!layer.contains("值班"), "{layer}");
    let tools =
        janus_solos::Solos::tool_list(SoloKind::Loop.tools(ChatMay::default(), Dispatches::Runs), live.hub.lang);
    let about =
        |name: &str| tools.iter().find(|t| t["name"] == name).unwrap()["description"].as_str().unwrap().to_string();
    assert!(about("dispatch").starts_with("Start a goal run") && about("recall").starts_with("Search the project"));
    let (text, err) = tool(&h.app, &run, "lead", "dispatch", json!({ "goal": "", "key": "k" })).await;
    assert!(err && text == "goal and key must both be given", "{text}");
    let (text, err) = tool(&h.app, &run, "lead", "next_wake", json!({ "after_seconds": 120, "reason": "x" })).await;
    assert!(err && text == "This is not a wake: only a wake's turn can set when to wake next", "{text}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
