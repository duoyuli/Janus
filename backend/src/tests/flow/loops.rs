//! Project Loops with everything behind them: a wake is one turn of the project hub's session; what it hands to a
//! team is a goal run, through the queue, whose end wakes it; what its work asks, it may answer before the
//! person. What needs no goal run is in `janus_solos::flow_tests`.

use super::*;
use janus_base::sys::RealPath;
use janus_kernel::records::numbers::NumbersDb;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_model::loops::WakeReason;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::tools::ChatMay;
use janus_solos::testkit::{cron, loop_input, new_loop, wake_prompts};

/// `harness` with what ends of the work handed out followed.
fn watching(name: &str, members: &[(&str, bool)]) -> Harness {
    let h = harness(name, members, json!({}));
    h.app.solos.follow_dispatched();
    h
}

/// `name` of the Loop whose session is `solo`.
async fn call(h: &Harness, solo: &str, name: &str, args: Value) -> Result<String, String> {
    let (text, err) = tool(&h.app, solo, "lead", name, args).await;
    if err { Err(text) } else { Ok(text) }
}

/// The Loop whose session is `solo` hands `goal` to `to`: the id of the work.
async fn hand_out(h: &Harness, solo: &str, to: &str, goal: &str) -> String {
    let told = call(h, solo, "dispatch", json!({ "goal": goal, "to": to })).await.unwrap();
    told.strip_prefix("派出去了：").and_then(|t| t.split_once('，')).unwrap_or_else(|| panic!("{told}")).0.to_string()
}

async fn lead_works(h: &Harness, run: &str) {
    wait_until(&h.app, run, "its lead works", |e| {
        e.iter().any(|e| e.kind.as_str() == "session.prompt" && e.text.contains("目标提示"))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_loop_wakes_hands_out_a_run_and_sleeps() {
    let h = watching("loops", &[("lead", false), ("m1", false)]);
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
    let say =
        janus_solos::Solos::tool_instructions(SoloKind::Loop.tools(ChatMay::default()), janus_base::lang::Lang::Zh);
    for tool in ["- dispatch：", "- send：", "- status：", "- stop：", "- ask："] {
        assert_eq!(say.matches(tool).count(), 1, "{tool}: {say}");
        assert!(!layer.contains(&format!("janus.{}", &tool[2..])), "{tool}: {layer}");
    }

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

    // What it hands to a team is a goal run of the project, from this Loop, through the queue.
    let goal_run = hand_out(&h, &run, WS_TEAM, "修复导出乱码\n见 https://example.com/1").await;
    let made = h.app.k.db.dispatched_by(&id, 0, 10).unwrap();
    assert_eq!((made.len(), &made[0].id, made[0].kind), (1, &goal_run, RecordKind::Goal));
    assert_eq!(made[0].origin, RecordOrigin::Loop { loop_id: id.clone(), dispatch_key: None, source_url: None });
    let queued = events(&h.app, &goal_run).into_iter().find(|e| e.kind.as_str() == "run.queued").unwrap();
    assert_eq!(queued.data.unwrap()["origin"]["loop"], id.as_str());
    assert_eq!(data_of(&events(&h.app, &run), "work.dispatched"), [json!({ "id": goal_run, "owner": "run" })]);
    // The goal is over the run's page as the Loop's, not as the person's own words, and leads back to it.
    let page = |lang: &'static str| {
        let (h, goal_run) = (&h, &goal_run);
        async move {
            let (_, body) = get(&h.app, &format!("/api/runs/{goal_run}/view?lang={lang}")).await;
            serde_json::from_str::<Value>(&body).unwrap()["page"].clone()
        }
    };
    let page_zh = page("zh").await;
    let (zh, by) = (&page_zh["from"], &page_zh["goalBy"]);
    let title = h.app.solos.loop_def(&id).unwrap().title();
    assert_eq!((&zh["id"], &zh["owner"], &zh["title"]), (&json!(run), &json!("solo"), &json!(title)), "{zh}");
    assert_eq!(
        (&by["line"], &by["people"], &by["back"]),
        (&json!(format!("来自值班「{title}」")), &json!([]), &json!(true))
    );
    assert_eq!(page("en").await["goalBy"]["line"], format!("From the Loop “{title}”"));
    // A question to the person does not hold the Loop; the answer wakes it.
    let asks = json!({ "question": "先修哪个？只有你知道优先级", "options": ["导出", "导入"] });
    call(&h, &run, "ask", asks).await.unwrap();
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
    // Each wake has the project's work with it, and what the person answered.
    let prompt = events(&h.app, &run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "user.message" && e.actor == "janus")
        .nth(1)
        .and_then(|e| e.data?["text"].as_str().map(str::to_owned))
        .unwrap();
    assert!(prompt.contains(&format!("- 「修复导出乱码」（{goal_run}，团队「")), "{prompt}");
    assert!(prompt.contains("答：先修导出"), "{prompt}");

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
    // Of all it was told, only that is drawn as said by the person: a wake's prompt is not.
    let said = bubbles(&h, &run).await;
    assert!(!said.is_empty() && said.iter().all(|t| t == "[me] 你好"), "{said:?}");
    assert_eq!(
        view["status"]["dispatched"]["starting"].as_i64().or(view["status"]["dispatched"]["running"].as_i64()),
        Some(1)
    );

    // Deleting the Loop removes its session; the run it dispatched stays.
    h.app.solos.delete_loop(&id).await.unwrap();
    assert!(h.app.k.db.record(&run).unwrap().is_none());
    assert!(h.app.k.db.record(&goal_run).unwrap().is_some());
    assert!(h.app.solos.loops(None).unwrap().is_empty());
    // Its goal is still not the person's own words, and leads nowhere now.
    let gone = page("zh").await;
    assert_eq!(
        gone["goalBy"],
        json!({ "line": "来自已删除的值班「看看有什么新 issue」", "people": [], "back": false })
    );
    assert!(gone["from"].is_null(), "{gone}");
    assert_eq!(page("en").await["goalBy"]["line"], "From the deleted Loop “看看有什么新 issue”");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run a Loop handed out owns its goal until it ends: more goes to its lead with `send`, said to be from the
/// Loop, and its end wakes the Loop with what it came to. A paused Loop is not woken, and hears of it in its
/// next wake.
#[tokio::test(flavor = "multi_thread")]
async fn a_dispatched_runs_end_wakes_its_loop_with_what_it_came_to() {
    let h = watching("loops-ended", &[("lead", false), ("m1", false)]);
    let (id, run) = new_loop(&h.app.solos, "盯着导出", Value::Null, true).await;
    wait_until(&h.app, &run, "the first wake", |e| has(e, "loop.slept")).await;
    let (a, b) = (hand_out(&h, &run, WS_TEAM, "处理甲").await, hand_out(&h, &run, WS_TEAM, "处理乙").await);
    lead_works(&h, &a).await;

    let told = call(&h, &run, "send", json!({ "to": a, "text": "导出要支持 UTF-8 BOM" })).await.unwrap();
    assert!(told.contains(&a), "{told}");
    let note = events(&h.app, &a).into_iter().rfind(|e| e.kind.as_str() == "user.message").unwrap();
    assert_eq!((note.actor.as_str(), note.to.as_deref()), ("janus", Some("lead")));
    let said = note.data.unwrap();
    assert_eq!(
        (&said["text"], &said["by"], &said["byName"]),
        (&json!("导出要支持 UTF-8 BOM"), &json!("loop"), &json!("盯着导出")),
        "says who it is from beside the words"
    );
    assert_eq!(h.app.k.db.dispatched_by(&id, 0, 10).unwrap().len(), 2, "nothing new");
    let seen = call(&h, &run, "status", json!({ "id": a })).await.unwrap();
    assert!(seen.contains(&format!("「处理甲」（{a}）：在做")) && seen.contains("\n\n对话：\n"), "{seen}");

    // Cancelled by the person: the Loop wakes, told it was their decision, and it takes no more.
    h.app.holding.request_action(&b, &req(json!({ "type": "cancel" }))).await.unwrap();
    wait_until(&h.app, &run, "the cancel's wake", |e| count(e, "loop.slept") == 2).await;
    let woke = events(&h.app, &run).into_iter().rfind(|e| e.kind.as_str() == "loop.woke").unwrap();
    assert_eq!(woke.data.unwrap()["reason"], "dispatch");
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    let team = "团队「";
    assert!(prompt.starts_with("盯着导出\n\n上次醒来后交回来的结果") && prompt.contains("被用户停掉了"), "{prompt}");
    let line = |of: &str| prompt.lines().find(|l| l.contains(&format!("（{of}，{team}"))).map(str::to_string);
    assert!(line(&a).unwrap().contains("在做") && line(&b).unwrap().contains("用户停掉的"), "{prompt}");
    let refused = call(&h, &run, "send", json!({ "to": b, "text": "接着" })).await.unwrap_err();
    assert!(refused.contains("已经停止"), "{refused}");

    // Delivered: woken with the delivery's summary.
    finish_lead(&h);
    wait_until(&h.app, &run, "the delivery's wake", |e| count(e, "loop.slept") == 3).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    let delivered = events(&h.app, &a).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap();
    let summary = delivered.data.unwrap()["summary"].as_str().unwrap().trim().to_string();
    assert!(prompt.contains(summary.lines().next().unwrap()), "{summary}: {prompt}");

    // Its page is a chat's: the work as it stands, and where the result went, which the run says.
    let there = json!({ "branch": "main", "result": "a1b2c3d4", "by": "janus", "files": 2, "commits": 1 });
    let there = ev(EventKind::RunMerged, Actor::Janus, "").data(there);
    h.app.sessions.note(&h.app.runs.registry, &a, there).unwrap();
    wait_until(&h.app, &run, "told of the merge", |e| has(e, "work.merged")).await;
    let (status, body) = get(&h.app, &format!("/api/solos/{run}/view?lang=zh")).await;
    assert_eq!(status, 200, "{body}");
    let page: Value = serde_json::from_str(&body).unwrap();
    let items = page["page"]["dispatched"]["items"].as_array().unwrap();
    assert!([&a, &b].iter().all(|id| items.iter().any(|i| i["id"] == id.as_str())), "{items:?}");
    let lines: Vec<&Value> = page["lines"].as_object().unwrap().values().collect();
    let of = |kind: &str| lines.iter().filter(|l| l["kind"] == kind).copied().collect::<Vec<_>>();
    assert_eq!(of("dispatched").len(), 2, "{lines:?}");
    let merged = of("merged");
    assert_eq!((merged.len(), &merged[0]["title"]), (1, &json!("Janus 合并到了 main")), "{merged:?}");
    assert_eq!((&merged[0]["work"][0]["text"], &merged[0]["work"][0]["open"]["id"]), (&json!("处理甲"), &json!(a)));

    // Paused: the end is noted but does not wake it; the next wake tells it.
    h.app.solos.pause_loop(&id, true).await.unwrap();
    let c = hand_out(&h, &run, WS_TEAM, "处理丙").await;
    wait_until(&h.app, &run, "its end is noted", |e| count(e, "loop.dispatch_ended") == 3).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(count(&events(&h.app, &run), "loop.woke"), 3, "a paused Loop sleeps on");
    h.app.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.app, &run, "the wake by hand", |e| count(e, "loop.slept") == 4).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    let (back, list) = prompt.split_once("这个项目里派出的活").unwrap();
    assert!(back.contains(&c) && !back.contains(&b) && list.contains(&b), "{prompt}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run that is paused is not "at work" to the Loop that handed it out: the wake says who paused it.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_hears_its_dispatched_run_is_paused() {
    let h = watching("loops-paused-run", &[("lead", false), ("m1", false)]);
    let (id, run) = new_loop(&h.app.solos, "盯着导出", Value::Null, true).await;
    wait_until(&h.app, &run, "the first wake", |e| has(e, "loop.slept")).await;
    let a = hand_out(&h, &run, WS_TEAM, "处理甲").await;
    lead_works(&h, &a).await;
    h.app.holding.request_action(&a, &req(json!({ "type": "pause" }))).await.unwrap();
    h.app.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.app, &run, "the wake by hand", |e| count(e, "loop.slept") == 2).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    let line = prompt.lines().find(|l| l.contains(&a)).unwrap();
    assert!(line.contains("用户暂停了它，等用户继续"), "{prompt}");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Loop that wakes now, in a project whose folder the scripted agent works in as in a chat: its id and its
/// session's.
async fn awake(h: &Harness, prompt: &str) -> (String, String) {
    // The scripted agent answers as in a chat in a folder under a `chats` one.
    let at = h.dir.join("chats").join("repo");
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::rename(&h.repo, &at).unwrap();
    let mut project = h.app.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    project["path"] = json!(at.real_path().unwrap());
    h.app.k.db.put_config(ConfigKind::Project, "ws", &project, now_ms()).unwrap();
    let fields = json!({ "name": "盯 CI", "prompt": prompt, "wakeNow": true });
    let view = h.app.solos.create_loop("ws", loop_input(&h.app.solos, fields)).await.unwrap();
    (view["id"].as_str().unwrap().to_string(), view["solo"].as_str().unwrap().to_string())
}

/// The Loop hands out an edit that needs an approval: the chat that asks for it.
async fn asks_to_edit(h: &Harness, solo: &str) -> String {
    let chat = hand_out(h, solo, "fake", "[ask-diff] 写一份说明").await;
    wait_until(&h.app, &chat, "it asks", |e| has(e, "approval.requested")).await;
    chat
}

/// What the last request of `kind` that `record` made is called in the Loop's session `solo`.
fn numbered(h: &Harness, solo: &str, record: &str, kind: &str) -> String {
    let asked = data_of(&events(&h.app, record), kind).pop().unwrap();
    assert_eq!(asked["firstAsked"]["chat"], solo, "{asked}");
    let n = h.app.k.db.number_of(solo, record, asked["key"].as_str().unwrap()).unwrap().unwrap();
    janus_model::session::number::named(n)
}

fn waits(h: &Harness, record: &str) -> usize {
    let inbox = h.app.holding.inbox(janus_base::lang::Lang::Zh, now_ms()).unwrap();
    inbox.pending.iter().filter(|e| e.run == record).count()
}

/// The Loop settles what the work it handed out asks, by its number, whether a chat's approval or a
/// team's question: the person never has it, and the record says the Loop did.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_answers_what_its_work_asks_before_the_person() {
    let h = watching("loops-answers", &[("lead", false), ("m1", true)]);
    // Its first wake goes on until `loop-go`, so nothing put to it is read and left meanwhile.
    let (id, solo) = awake(&h, "[hold] 看看 CI").await;
    wait_until(&h.app, &solo, "the wake", |e| has(e, "loop.woke")).await;
    let chat = asks_to_edit(&h, &solo).await;
    let named = numbered(&h, &solo, &chat, "approval.requested");
    assert_eq!(waits(&h, &chat), 0, "the Loop has it");
    let answer = async |to: &str, words: &str| call(&h, &solo, "send", json!({ "to": to, "text": words })).await;
    for (to, words, why) in
        [("#99", "允许一次", "没有 #99"), (named.as_str(), "行吧", "可选"), ("k", "允许一次", "你没有派出过「k」")]
    {
        let refused = answer(to, words).await.unwrap_err();
        assert!(refused.contains(why), "{refused}");
    }
    assert!(!has(&events(&h.app, &chat), "approval.granted"));
    let told = answer(&named, "允许一次，只写这一份").await.unwrap();
    assert!(told.contains("已经答给对方"), "{told}");
    let granted = data_of(&events(&h.app, &chat), "approval.granted").pop().unwrap();
    assert_eq!((&granted["by"], &granted["option"]), (&json!("loop"), &json!("a1")), "{granted}");
    // The Loop is a digital employee to the person, by whose name its own page is signed too; what it says to
    // the work it handed out is from the Loop.
    let asked = data_of(&events(&h.app, &chat), "approval.requested").pop().unwrap()["firstAsked"].clone();
    let watcher = h.app.k.db.record(&solo).unwrap().unwrap().snapshot["members"][0]["name"].clone();
    assert_eq!((&asked["name"], &asked["loop"]), (&watcher, &json!("盯 CI")), "{asked}");
    let more = data_of(&events(&h.app, &chat), "user.message").pop().unwrap();
    assert_eq!((&more["text"], &more["byName"]), (&json!("只写这一份"), &json!("盯 CI")), "{more}");
    assert_eq!(h.app.k.db.dispatched_by(&id, 0, 10).unwrap().len(), 1, "an answer hands nothing out");

    // A team's question.
    let run = hand_out(&h, &solo, WS_TEAM, "修好导出").await;
    super::steward::lead_ready(&h.app, &run).await;
    let asks = json!({ "question": "先修哪个？", "options": ["A", "B"] });
    let (text, err) = tool(&h.app, &run, "lead", "ask", asks).await;
    assert!(!err, "{text}");
    let question = numbered(&h, &solo, &run, "question.escalated");
    assert!(question != named && waits(&h, &run) == 0, "each has its own number");
    let told = answer(&question, "先修 A").await.unwrap();
    assert!(told.contains("已经答给对方"), "{told}");
    let answered = data_of(&events(&h.app, &run), "question.answered").pop().unwrap();
    assert_eq!((&answered["by"], &answered["answer"]), (&json!("loop"), &json!("先修 A")), "{answered}");
    release(&h, "loop-go", "");
    wait_until(&h.app, &solo, "the wake over", |e| has(e, "loop.slept")).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!has(&events(&h.app, &chat), "question.returned") && !has(&events(&h.app, &run), "question.returned"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the Loop reads and leaves, has when it is paused, or cannot hear at all is the person's. Reading
/// it is no wake of the Loop's.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_loop_does_not_answer_is_the_persons() {
    let h = watching("loops-leaves", &[("lead", false), ("m1", true)]);
    let (id, solo) = awake(&h, "看看 CI").await;
    wait_until(&h.app, &solo, "the first wake", |e| has(e, "loop.slept")).await;
    let why = |chat: &str| data_of(&events(&h.app, chat), "question.returned").pop().unwrap()["why"].clone();
    let left = asks_to_edit(&h, &solo).await;
    wait_until(&h.app, &left, "come to the person", |e| has(e, "question.returned")).await;
    assert_eq!((why(&left), waits(&h, &left)), (json!("unanswered"), 1));
    let read = wake_prompts(&h.dir).pop().unwrap();
    assert!(read.contains(&format!("to 写 {}", numbered(&h, &solo, &left, "approval.requested"))), "{read}");
    assert_eq!(count(&events(&h.app, &solo), "loop.woke"), 1, "a request put to it is no wake");

    // Paused while it has one, and after.
    let fields = json!({ "name": "盯 CI", "prompt": "[hold] 看看 CI" });
    h.app.solos.update_loop(&id, loop_input(&h.app.solos, fields)).await.unwrap();
    h.app.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.app, &solo, "the wake", |e| count(e, "loop.woke") == 2).await;
    let has_it = asks_to_edit(&h, &solo).await;
    assert_eq!(waits(&h, &has_it), 0);
    h.app.solos.pause_loop(&id, true).await.unwrap();
    wait_until(&h.app, &has_it, "come to the person", |e| has(e, "question.returned")).await;
    assert_eq!((why(&has_it), waits(&h, &has_it)), (json!("paused"), 1));
    let later = asks_to_edit(&h, &solo).await;
    let asked = data_of(&events(&h.app, &later), "approval.requested").pop().unwrap();
    assert!(asked["firstAsked"].is_null() && waits(&h, &later) == 1, "{asked}");
    release(&h, "loop-go", "");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat a Loop opened that waits for the person is told as such: a wake names what it asks. Once the person dealt with it, its reply wakes the Loop.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_hears_that_its_chat_waits_for_the_person() {
    let h = watching("loops-chat-waits", &[("lead", false), ("m1", true)]);
    let (id, solo) = awake(&h, "看看 CI").await;
    let (id, solo) = (id.as_str(), solo.as_str());
    wait_until(&h.app, solo, "the first wake", |e| has(e, "loop.slept")).await;
    let chat = asks_to_edit(&h, solo).await;
    // The Loop reads it first and leaves it.
    wait_until(&h.app, &chat, "it asks the person", |e| has(e, "question.returned")).await;

    h.app.solos.wake_loop(id, WakeReason::Manual).await.unwrap();
    wait_until(&h.app, solo, "a wake by hand", |e| count(e, "loop.slept") == 2).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    let line = prompt.lines().find(|l| l.contains(&format!("（{chat}，"))).unwrap();
    assert!(line.contains("在等用户处理") && line.contains("Write team.md"), "{prompt}");

    let asked = events(&h.app, &chat).into_iter().find(|e| e.kind.as_str() == "approval.requested").unwrap();
    let allow = json!({ "type": "approve", "key": asked.data.unwrap()["key"], "allow": true, "option": "a1" });
    h.app.solos.solo_action(&h.app.solos.solo(&chat).unwrap(), &action_of(allow)).unwrap();
    wait_until(&h.app, solo, "its reply's wake", |e| count(e, "loop.slept") >= 3).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains(&format!("「[ask-diff] 写一份说明」（{chat}，Fake）停下来了")), "{prompt}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// While the project hub cannot work, a Loop's own page says under its composer what the Loops' page says: that
/// they stopped, and why, whether its session is open or not. One the person paused stays as it was, and once
/// the project hub works again so does the other.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_loops_own_page_says_why() {
    let h = watching("loops-stopped-page", &[("lead", false)]);
    let (_, solo) = new_loop(&h.app.solos, "看看 CI", cron("0 9 * * *"), true).await;
    let (paused, theirs) = new_loop(&h.app.solos, "看看 issue", cron("0 9 * * *"), true).await;
    for id in [&solo, &theirs] {
        let over = |e: &Event| e.data.as_ref().is_some_and(|d| d["status"] == "waiting_for_input");
        wait_until(&h.app, id, "the first wake is over", |e| e.last().is_some_and(over)).await;
    }
    h.app.solos.pause_loop(&paused, true).await.unwrap();
    let read = async |path: String| {
        let (status, body) = get(&h.app, &path).await;
        assert_eq!(status, 200, "{path}: {body}");
        serde_json::from_str::<Value>(&body).unwrap()
    };
    let said = async |id: &str, lang: &str| {
        let shown = read(format!("/api/solos/{id}/view?lang={lang}")).await;
        shown["sessions"]["member:lead"]["mode"]["state"].as_str().unwrap().to_string()
    };
    let agent = |id: &str| {
        let mut lead = h.app.k.db.get_config(ConfigKind::Employee, "lead").unwrap().unwrap();
        lead["agent"] = json!(id);
        h.app.k.db.put_config(ConfigKind::Employee, "lead", &lead, now_ms()).unwrap();
    };
    let waits = said(&solo, "zh").await;
    assert_eq!(waits, "摸鱼中，等下次开工或你的消息");
    let still = said(&theirs, "zh").await;

    agent("");
    for (lang, sep) in [("zh", "："), ("en", ". ")] {
        let stopped = read(format!("/api/loops?lang={lang}")).await["stopped"].clone();
        let why = format!("{}{sep}{}", stopped["title"].as_str().unwrap(), stopped["fix"].as_str().unwrap());
        assert_eq!(said(&solo, lang).await, why);
    }
    assert_eq!(said(&theirs, "zh").await, still, "paused by the person");
    agent("fake");
    assert_eq!(said(&solo, "zh").await, waits);

    // Its session closed, it says the same.
    act(&h, &solo, json!({ "type": "finish", "member": "lead" }));
    assert!(settle(&h.app, Duration::from_secs(30), || h.app.solos.solo(&solo).is_none()).await, "it closes");
    assert_eq!(said(&solo, "zh").await, "会话已结束，下次开工时再接上");
    agent("");
    assert!(said(&solo, "zh").await.starts_with("值班停了："));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Loop made while the app is in English is told everything in English: its system layer, its
/// tools and what they return.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_in_english_is_told_everything_in_english() {
    let h = watching("loops-english", &[("lead", false)]);
    h.app.k.save_language(&json!({ "language": "en" })).unwrap();
    let (_, run) = new_loop(&h.app.solos, "Watch the queue", Value::Null, true).await;
    wait_until(&h.app, &run, "the first wake ends", |e| has(e, "loop.slept")).await;
    let live = h.app.solos.solo(&run).unwrap();
    assert_eq!(live.hub.lang, janus_base::lang::Lang::En);
    let layer = h.app.solos.loop_collaboration(&live);
    assert!(layer.starts_with("You are the Loop of the project"), "{layer}");
    assert!(
        janus_solos::Solos::tool_instructions(SoloKind::Loop.tools(ChatMay::default()), live.hub.lang)
            .contains("- send: ")
    );
    assert!(!layer.contains("值班"), "{layer}");
    let tools = janus_solos::Solos::tool_list(SoloKind::Loop.tools(ChatMay::default()), live.hub.lang);
    let about =
        |name: &str| tools.iter().find(|t| t["name"] == name).unwrap()["description"].as_str().unwrap().to_string();
    assert!(
        about("dispatch").starts_with("Hand out a new piece of work")
            && about("recall").starts_with("Search the project")
    );
    let (text, err) = tool(&h.app, &run, "lead", "dispatch", json!({ "goal": "", "to": "fake" })).await;
    assert!(err && text == "goal must be given", "{text}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
