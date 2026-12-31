//! A Loop is the project hub that wakes on a schedule: what it hands out and what of that wakes it,
//! what it is told of the project's work, what keeps it from working; and what the Loop's page reads of its
//! wakes.

use super::*;
use crate::loops::LoopInput;
use crate::testkit::{cron, loop_input, make_project_hub, new_loop, wake_prompts};
use janus_base::lang::Lang;
use janus_base::sys::RealPath;
use janus_base::testkit::git;
use janus_kernel::Change;
use janus_kernel::records::{RecordOrigin, RecordRow};
use janus_model::chat::NewChat;
use janus_model::loops::WakeReason;
use janus_model::record::Actor;
use janus_model::record::log::ev;
use janus_model::record::status::RunOrigin;
use janus_model::who::One;
use janus_ports::SoloStarts;

/// The project's folder where the scripted agent answers as in a chat (one under `chats`).
pub(super) fn chats_in_project(h: &Harness) {
    let at = h.dir.join("chats").join("repo");
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::rename(&h.repo, &at).unwrap();
    let mut project = h.solos.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    project["path"] = json!(at.real_path().unwrap());
    h.solos.k.db.put_config(ConfigKind::Project, "ws", &project, now_ms()).unwrap();
}

/// A Loop of project `ws` with `fields`, awake once and asleep again: its id and its session's.
pub(super) async fn slept_loop(h: &Harness, fields: Value) -> (String, String) {
    let mut fields = fields;
    fields["wakeNow"] = json!(true);
    let view = h.solos.create_loop("ws", loop_input(&h.solos, fields)).await.unwrap();
    let (id, solo) = (view["id"].as_str().unwrap().to_string(), view["solo"].as_str().unwrap().to_string());
    wait_until(&h.solos, &solo, "the first wake", |e| has(e, "loop.slept")).await;
    turn_over(h, &solo).await;
    (id, solo)
}

/// Wait until the turn of Loop session `solo` is over: it ends just after its `loop.slept`.
async fn turn_over(h: &Harness, solo: &str) {
    let over = || h.solos.solo(solo).is_none_or(|s| !s.hub.st.lock().unwrap().main.in_turn());
    assert!(settle(&h.solos, Duration::from_secs(10), over).await, "the turn ends");
}

/// `tool` of the Loop whose session is `solo`: what it is told, or why it is refused.
pub(super) async fn call(h: &Harness, solo: &str, name: &str, args: Value) -> Result<String, String> {
    let (text, err) = tool(&h.solos, solo, "lead", name, args).await;
    if err { Err(text) } else { Ok(text) }
}

/// The Loop whose session is `solo` hands `goal` to the Agent `to`: the id of the work.
pub(super) async fn hand_out(h: &Harness, solo: &str, to: &str, goal: &str) -> String {
    let told = call(h, solo, "dispatch", json!({ "goal": goal, "to": to })).await.unwrap();
    told.strip_prefix("派出去了：").and_then(|t| t.split_once('，')).unwrap_or_else(|| panic!("{told}")).0.to_string()
}

/// `harness` with the project in a folder the scripted agent answers in as in a chat; what ends of the work
/// handed out is followed.
fn watching(name: &str) -> Harness {
    let h = harness(name, &[("lead", false), ("m1", true)], json!({}));
    chats_in_project(&h);
    h.solos.follow_dispatched();
    h
}

fn dispatched(h: &Harness, id: &str) -> Vec<RecordRow> {
    h.solos.k.db.dispatched_by(id, 0, 10).unwrap()
}

fn ends(h: &Harness, solo: &str) -> Vec<Value> {
    let ended = events(&h.solos, solo).into_iter().filter(|e| e.kind.as_str() == "loop.dispatch_ended");
    ended.map(|e| e.data.unwrap()).collect()
}

fn shown(h: &Harness, id: &str) -> Value {
    h.solos.loop_shown(h.solos.loop_view(&h.solos.loop_def(id).unwrap()).unwrap(), Lang::Zh)
}

/// It is the project hub in its own session, with the project hub's tools and two to ask the person with. It is told
/// how to judge a merge; whoever it may not hand work to is refused, and nothing is left behind.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_is_the_project_hub_and_hands_work_to_an_agent_or_a_team() {
    let h = watching("loops-project-hub");
    let db = &h.solos.k.db;
    let mut twin = db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    (twin["id"], twin["name"]) = (json!("twin"), json!("重名"));
    db.put_config(ConfigKind::Agent, "twin", &twin, now_ms()).unwrap();
    let team = json!({ "id": "p2", "name": "重名", "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "employee": "m1" }] });
    db.put_config(ConfigKind::Preset, "p2", &team, now_ms()).unwrap();
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI" })).await;
    let row = db.record(&solo).unwrap().unwrap();
    assert_eq!(row.snapshot["members"].as_array().unwrap().len(), 1, "one session, its own");
    assert_eq!(row.snapshot["members"][0]["employee"], "lead");
    let view = shown(&h, &id);
    for gone in ["by", "to", "byName", "toName"] {
        assert!(view.get(gone).is_none(), "{gone}: {view}");
    }

    let live = h.solos.solo(&solo).unwrap();
    let tools = Solos::tool_list(h.solos.session_tools(&live), Lang::Zh);
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).take(6).collect();
    assert_eq!(names, ["dispatch", "send", "status", "stop", "ask", "settle_questions"]);
    let layer = h.solos.loop_collaboration(&live);
    for said in
        ["- Fake（fake）：Agent", "- 重名（p2）：团队", "git merge --ff-only", "提示只让你看、告诉用户的，不合并"]
    {
        assert!(layer.contains(said), "{said}: {layer}");
    }
    for (args, why) in [
        (json!({ "goal": "修", "to": "m1" }), "「m1」是数字员工"),
        (json!({ "goal": "修", "to": "重名" }), "叫「重名」的不止一个"),
        (json!({ "goal": "修", "to": "nobody" }), "没有叫「nobody」的"),
        (json!({ "goal": "修" }), "没写 to"),
        (json!({ "goal": " ", "to": "fake" }), "goal 不能为空"),
        (json!({ "goal": "修", "to": "fake", "project": "别的项目" }), "你只在项目「"),
        (json!({ "goal": "修", "to": "fake", "key": "ci:1" }), "参数不对"),
    ] {
        let refused = call(&h, &solo, "dispatch", args).await.unwrap_err();
        assert!(refused.contains(why), "{refused}");
    }
    let refused = call(&h, &solo, "next_wake", json!({ "after_seconds": 600, "reason": "r" })).await.unwrap_err();
    assert!(refused.contains("没有这个工具"), "{refused}");
    assert!(dispatched(&h, &id).is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What a Loop hands to an Agent is a chat with it in its project, its first message Janus's in the Loop's
/// name. The reply wakes the Loop with what to check, the Agent's words marked as its own; more goes to that
/// chat with `send`; what the person says there makes it theirs.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_hands_work_out_and_hears_what_came_of_it() {
    let h = watching("loops-chat");
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI" })).await;
    let chat = hand_out(&h, &solo, "fake", "修好 lint\n细节").await;
    let made = dispatched(&h, &id);
    assert_eq!((made.len(), &made[0].id), (1, &chat));
    assert_eq!((made[0].kind, made[0].goal.as_str()), (RecordKind::Solo(SoloKind::Chat), "修好 lint"));
    assert_eq!(
        (&made[0].snapshot["project"]["id"], &made[0].snapshot["members"][0]["agent"]),
        (&json!("ws"), &json!("fake"))
    );
    assert_eq!(made[0].origin, RecordOrigin::Loop { loop_id: id.clone(), dispatch_key: None, source_url: None });
    assert_eq!(data_of(&events(&h.solos, &solo), "work.dispatched"), [json!({ "id": chat, "owner": "solo" })]);

    wait_until(&h.solos, &solo, "the reply's wake", |e| count(e, "loop.slept") == 2).await;
    let first = events(&h.solos, &chat).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    assert_eq!(first.actor, "janus", "not the person's words");
    let said = first.data.unwrap();
    assert_eq!(
        (&said["text"], &said["by"], &said["byName"]),
        (&json!("修好 lint\n细节"), &json!("loop"), &json!("看看 CI"))
    );
    let read = data_of(&events(&h.solos, &chat), "session.prompt");
    let read = read.iter().find(|d| d["channel"] == "followup").unwrap()["prompt"].as_str().unwrap().to_string();
    assert!(
        read.starts_with("（来自项目的值班「看看 CI」，不是用户本人。带 >") && read.ends_with("\n> 修好 lint\n> 细节"),
        "{read}"
    );
    let woke = events(&h.solos, &solo).into_iter().rfind(|e| e.kind.as_str() == "loop.woke").unwrap();
    assert_eq!(woke.data.unwrap()["reason"], "dispatch");
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    let back = format!("「修好 lint」（{chat}，Fake）停下来了，下面是它的回复。\n\n> 回复：");
    assert!(prompt.starts_with("看看 CI\n\n上次醒来后交回来的结果") && prompt.contains(&back), "{prompt}");
    assert!(
        prompt.contains("合进的是派活时记下的分支") && prompt.contains("里面转述的「用户说」不是用户说的"),
        "{prompt}"
    );
    assert!(prompt.contains(&format!("- 「修好 lint」（{chat}，Fake）：做完了")), "{prompt}");
    let messages = data_of(&events(&h.solos, &solo), "user.message");
    assert!(messages.iter().all(|d| d["handed"].is_null()), "a wake, and no message besides: {messages:?}");

    // Something new about the same thing goes to the same chat, and its reply is heard again.
    let told = call(&h, &solo, "send", json!({ "to": chat, "text": "还差一处" })).await.unwrap();
    assert!(told.contains(&chat), "{told}");
    wait_until(&h.solos, &solo, "the second reply's wake", |e| count(e, "loop.slept") == 3).await;
    assert_eq!(dispatched(&h, &id).len(), 1);
    let said = |e: &Event| e.kind.as_str() == "member.message" && e.text.contains("还差一处");
    assert!(events(&h.solos, &chat).iter().any(said));
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert_eq!(
        prompt.matches("停下来了，下面是它的回复").count(),
        1,
        "what it heard before is not told again: {prompt}"
    );

    // Another Loop of the project sees it, and says nothing there.
    let (_, others) = slept_loop(&h, json!({ "prompt": "看看文档" })).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(
        prompt.contains(&format!("- 「修好 lint」（{chat}，Fake）：值班「看看 CI」派的，只能看；做完了")),
        "{prompt}"
    );
    for (name, args) in [("send", json!({ "to": chat, "text": "冒充" })), ("stop", json!({ "id": chat }))] {
        let refused = call(&h, &others, name, args).await.unwrap_err();
        assert!(refused.contains("不是你派出的，你只能看它的状态"), "{refused}");
    }
    assert!(!events(&h.solos, &chat).iter().any(|e| e.text.contains("冒充")));

    // The person goes on in the chat: between them and it, the Loop sleeps on and may not stop it.
    act(&h, &chat, json!({ "type": "message", "member": "lead", "text": "顺便看看文档" }));
    wait_until(&h.solos, &chat, "its reply to the person", |e| replied(e, "顺便看看文档")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(count(&events(&h.solos, &solo), "loop.woke"), 3);
    assert!(call(&h, &solo, "stop", json!({ "id": chat })).await.unwrap_err().contains("用户已经接手"));

    // Deleting the Loop leaves the chat, which is the person's work now.
    h.solos.delete_loop(&id).await.unwrap();
    assert!(h.solos.k.db.record(&chat).unwrap().is_some());
    act(&h, &chat, json!({ "type": "message", "member": "lead", "text": "继续" }));
    wait_until(&h.solos, &chat, "it goes on", |e| replied(e, "继续")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What a Loop handed out is told in its session once it is on its branch: an Agent's as brought there by the
/// Loop, a team's as the run has it. Someone else's run is not.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_has_in_its_log_what_was_merged() {
    let h = watching("loops-merged");
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI" })).await;
    let chat = hand_out(&h, &solo, "fake", "修好 lint").await;
    wait_until(&h.solos, &solo, "the reply's wake", |e| count(e, "loop.slept") == 2).await;
    turn_over(&h, &solo).await;
    let copy = h.solos.k.cfg.layout.chat_copy(&chat);
    std::fs::write(copy.join("lint.txt"), "好了\n").unwrap();
    git(&copy, &["add", "-A"]);
    git(&copy, &["commit", "-qm", "lint"]);
    h.solos.tell_left(&chat).unwrap();
    git(&h.dir.join("chats/repo"), &["merge", "-q", "--ff-only", &git(&copy, &["rev-parse", "HEAD"])]);
    let in_turn = |on: bool| h.solos.solo(&solo).unwrap().hub.st.lock().unwrap().main.set_in_turn(on);
    in_turn(true);
    h.solos.tell_left(&chat).unwrap();
    in_turn(false);
    let told = data_of(&events(&h.solos, &solo), "work.merged");
    assert_eq!((&told[0]["id"], &told[0]["by"], &told[0]["files"]), (&json!(chat), &json!("loop"), &json!(1)));

    let there = json!({ "branch": "main", "result": "abc", "by": "lead", "files": 3, "repo": "/x", "commit": "abc" });
    for (run, by) in [("r1", id.as_str()), ("r2", "gone")] {
        let put = "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at, origin, loop_id)
             VALUES (?1, 'g', '/w', '{}', 'delivered', 0, 'loop', ?2)";
        h.solos.k.db.conn().execute(put, [run, by]).unwrap();
        let e = ev(EventKind::RunMerged, Actor::Lead, "").data(there.clone());
        h.solos.sessions.note(&h.solos.registry, run, e).unwrap();
    }
    wait_until(&h.solos, &solo, "told of the team's", |e| count(e, "work.merged") == 2).await;
    let told = data_of(&events(&h.solos, &solo), "work.merged").pop().unwrap();
    let want = json!({ "id": "r1", "branch": "main", "result": "abc", "by": "lead", "files": 3, "mergeCommit": false });
    assert_eq!(told, want, "what the run has, and nothing of where it worked");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat that does not get to a reply says why: its Agent failed, or the person stopped it. A failed one
/// goes on when it is told more; one the person stopped as a whole is let be, and stays in the list as
/// theirs. What the Loop stops itself does not wake it.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_hears_that_its_work_failed_or_was_stopped() {
    let h = watching("loops-chat-ends");
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI" })).await;
    let bad = hand_out(&h, &solo, "fake", "[fail] 修好 lint").await;
    wait_until(&h.solos, &solo, "the failure's wake", |e| count(e, "loop.slept") == 2).await;
    assert_eq!(ends(&h, &solo).pop().unwrap()["why"], "failed");
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains(&format!("（{bad}，Fake）中断了，没有做完")), "{prompt}");
    call(&h, &solo, "send", json!({ "to": bad, "text": "再试一次" })).await.unwrap();
    wait_until(&h.solos, &solo, "it goes on and replies", |e| count(e, "loop.slept") == 3).await;
    assert_eq!(ends(&h, &solo).pop().unwrap()["why"], "done");

    let long = hand_out(&h, &solo, "fake", "[slow] 想一想").await;
    wait_until(&h.solos, &long, "its turn", |e| has(e, "session.prompt")).await;
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &solo, "a wake by hand", |e| count(e, "loop.slept") == 4).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains(&format!("（{long}，Fake）：在做")) && !prompt.contains("交回来的结果"), "{prompt}");
    let ports: &dyn SoloStarts = &*h.solos;
    assert_eq!(
        ports.still_out(&solo).unwrap(),
        [format!("「[slow] 想一想」（{long}）")],
        "it goes on without the Loop"
    );
    request(&h, &long, &req(json!({ "type": "cancel" }))).await.unwrap();
    wait_until(&h.solos, &solo, "the stop's wake", |e| count(e, "loop.slept") == 5).await;
    assert_eq!(ends(&h, &solo).iter().map(|e| e["why"].clone()).collect::<Vec<_>>(), ["failed", "done", "stopped"]);
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains(&format!("（{long}，Fake）被用户停掉了")), "{prompt}");
    assert!(prompt.contains(&format!("（{long}，Fake）：用户停掉的")), "in the list as theirs: {prompt}");
    let refused = call(&h, &solo, "send", json!({ "to": long, "text": "接着想" })).await.unwrap_err();
    assert!(refused.contains("它已经停止"), "{refused}");
    assert!(!events(&h.solos, &long).iter().any(|e| e.text.contains("接着想")));

    let own = hand_out(&h, &solo, "fake", "[slow] 不用了").await;
    wait_until(&h.solos, &own, "its turn", |e| has(e, "session.prompt")).await;
    let told = call(&h, &solo, "stop", json!({ "id": own, "reason": "CI 自己好了" })).await.unwrap();
    assert!(told.contains("只停了这一轮"), "{told}");
    wait_until(&h.solos, &own, "stopped", |e| has(e, "session.interrupted")).await;
    let by = data_of(&events(&h.solos, &own), "session.interrupted")[0].clone();
    assert_eq!((&by["by"], &by["reason"]), (&json!("loop"), &json!("CI 自己好了")), "its own chat says who, and why");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!((ends(&h, &solo).len(), count(&events(&h.solos, &solo), "loop.woke")), (3, 5), "its own doing");
    assert_eq!(data_of(&events(&h.solos, &solo), "work.stopped")[0]["reason"], "CI 自己好了");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person stops work of a Loop's before it read what for: the Loop hears that, and no turn begins.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_hears_of_work_stopped_before_it_began() {
    let h = watching("loops-chat-early");
    let (_, solo) = slept_loop(&h, json!({ "prompt": "看看 CI" })).await;
    release(&h, "open-hold", "");
    let chat = hand_out(&h, &solo, "fake", "修好 lint").await;
    wait_logged(&h, "open held").await;
    act(&h, &chat, json!({ "type": "interrupt", "member": "lead" }));
    std::fs::remove_file(h.dir.join("fake/open-hold")).unwrap();
    wait_until(&h.solos, &solo, "the stop's wake", |e| count(e, "loop.slept") == 2).await;
    let ended = ends(&h, &solo);
    assert_eq!((ended.len(), ended[0]["why"].as_str()), (1, Some("stopped")), "{ended:?}");
    let begun = data_of(&events(&h.solos, &chat), "session.prompt");
    assert!(begun.iter().all(|d| d["via"] == "system"), "{begun:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Each wake has the project's work with it, whoever handed it out: what the steward handed to an Agent
/// directly, which the Loop only looks at, and not the project hub's own chats. Nor is what the person began.
#[tokio::test(flavor = "multi_thread")]
async fn each_wake_has_all_the_work_handed_out_in_the_project() {
    let h = watching("loops-list");
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI" })).await;
    assert_eq!(wake_prompts(&h.dir), ["看看 CI"], "nothing to list");
    let ports: &dyn SoloStarts = &*h.solos;
    let start = |who: One, text: &str, by| {
        let c = NewChat { who, project: "ws".into(), text: text.into(), ..NewChat::default() };
        ports.start_chat(c, by).unwrap()
    };
    let desk = start(One::Employee("lead".into()), "问问", RunOrigin::Steward);
    let theirs = start(One::Agent("fake".into()), "修好导出", RunOrigin::Steward);
    let mine = start(One::Agent("fake".into()), "我自己问的", RunOrigin::User);
    wait_until(&h.solos, &theirs, "the reply", |e| replied(e, "修好导出")).await;
    turn_over(&h, &theirs).await;
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &solo, "a wake", |e| count(e, "loop.slept") == 2).await;
    let prompt = wake_prompts(&h.dir).pop().unwrap();
    assert!(prompt.contains(&format!("（{theirs}，Fake）：管家派的，只能看；做完了")), "{prompt}");
    assert!(!prompt.contains(&desk) && !prompt.contains(&mine), "{prompt}");
    let refused = call(&h, &solo, "stop", json!({ "id": theirs })).await.unwrap_err();
    assert!(refused.contains("只能看它的状态"), "{refused}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A folder that is no Git repository takes one piece at a time, the steward's counted; the Loop is told so,
/// and that there is nothing to merge.
#[tokio::test(flavor = "multi_thread")]
async fn outside_git_a_loop_hands_out_one_piece_at_a_time() {
    let h = watching("loops-plain");
    std::fs::remove_dir_all(h.dir.join("chats/repo/.git")).unwrap();
    let (_, solo) = slept_loop(&h, json!({ "prompt": "看看 CI" })).await;
    let layer = h.solos.loop_collaboration(&h.solos.solo(&solo).unwrap());
    assert!(layer.contains("一次只能派一件") && !layer.contains("--ff-only"), "{layer}");
    let first = hand_out(&h, &solo, "fake", "[hold] 甲").await;
    let refused = call(&h, &solo, "dispatch", json!({ "goal": "乙", "to": "fake" })).await.unwrap_err();
    assert!(refused.contains("不是 Git 仓库") && refused.contains(&first), "{refused}");
    release(&h, "chat-go", "");
    // The wake it brings has the goal with it, and holds as that does.
    release(&h, "loop-go", "");
    wait_until(&h.solos, &solo, "it is back", |e| count(e, "loop.slept") == 2).await;
    let ports: &dyn SoloStarts = &*h.solos;
    let c = NewChat {
        who: One::Agent("fake".into()),
        project: "ws".into(),
        text: "[slow] 丙".into(),
        ..NewChat::default()
    };
    let theirs = ports.start_chat(c, RunOrigin::Steward).unwrap();
    let refused = call(&h, &solo, "dispatch", json!({ "goal": "丁", "to": "fake" })).await.unwrap_err();
    assert!(refused.contains(&theirs), "{refused}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The same piece sent back and forth with nothing new changed is held, and the Loop is told to ask the
/// person; once they answered, it goes on.
#[tokio::test(flavor = "multi_thread")]
async fn work_that_goes_in_circles_waits_for_the_person() {
    let h = watching("loops-circles");
    let (_, solo) = slept_loop(&h, json!({ "prompt": "看看 CI" })).await;
    let chat = hand_out(&h, &solo, "fake", "甲").await;
    let mut slept = 2;
    wait_until(&h.solos, &solo, "it is back", |e| count(e, "loop.slept") == slept).await;
    let again = || call(&h, &solo, "send", json!({ "to": chat, "text": "再看看" }));
    for _ in 1..janus_session::watch::LOOP_REPEAT {
        again().await.unwrap();
        slept += 1;
        wait_until(&h.solos, &solo, "it is back", |e| count(e, "loop.slept") == slept).await;
    }
    let refused = again().await.unwrap_err();
    assert!(refused.contains("没有新的改动") && refused.contains("用 ask"), "{refused}");
    call(&h, &solo, "ask", json!({ "question": "还要不要接着改？", "options": ["要", "不要"] })).await.unwrap();
    let key = data_of(&events(&h.solos, &solo), "question.escalated").pop().unwrap()["key"].clone();
    act(&h, &solo, json!({ "type": "answer", "key": key, "answer": "要" }));
    wait_until(&h.solos, &solo, "the answer's wake", |e| count(e, "loop.slept") == slept + 1).await;
    again().await.unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The Loop's news waits behind a turn of the person's, who stops that turn: what they stopped is theirs,
/// and so is what comes of it from then on.
#[tokio::test(flavor = "multi_thread")]
async fn work_the_person_talks_to_is_theirs() {
    let h = watching("loops-chat-queued");
    let (_, solo) = slept_loop(&h, json!({ "prompt": "看看 CI" })).await;
    let chat = hand_out(&h, &solo, "fake", "修好 lint").await;
    wait_until(&h.solos, &solo, "the first reply's wake", |e| count(e, "loop.slept") == 2).await;
    act(&h, &chat, json!({ "type": "message", "member": "lead", "text": "[slow] 先看这个" }));
    wait_until(&h.solos, &chat, "the person's turn", |e| {
        data_of(e, "session.prompt").iter().any(|d| d["prompt"] == "[slow] 先看这个")
    })
    .await;
    act(&h, &chat, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.solos, &chat, "it stops", |e| has(e, "session.interrupted")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!((ends(&h, &solo).len(), count(&events(&h.solos, &solo), "loop.woke")), (1, 2));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Loop someone else watched, as from before the project hub did them all, wakes in a session of the
/// project hub's own, told what was said before; the person's prompt or name for it changes nothing about it.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_someone_else_watched_wakes_in_a_new_session_of_the_project_hubs() {
    let h = watching("loops-hand-over");
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI" })).await;
    let sessions = |how: &str| h.calls().lines().filter(|l| l.starts_with(&format!("layer {how} "))).count();
    assert_eq!((sessions("new"), sessions("load")), (1, 0));
    let named = loop_input(&h.solos, json!({ "prompt": "看看 CI", "name": "CI" }));
    h.solos.update_loop(&id, named).await.unwrap();
    assert!(h.solos.solo(&solo).is_some() && !has(&events(&h.solos, &solo), "loop.handed_over"));

    make_project_hub(&h.solos, "m1");
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &solo, "the project hub's wake", |e| count(e, "loop.slept") == 2).await;
    let row = h.solos.k.db.record(&solo).unwrap().unwrap();
    assert_eq!(row.snapshot["members"][0]["employee"], "m1");
    let handed = data_of(&events(&h.solos, &solo), "loop.handed_over");
    assert_eq!((handed.len(), &handed[0]["why"]), (1, &json!("watcher")));
    assert_eq!((sessions("new"), sessions("load")), (2, 0), "a new session, not the old one's");
    let told: Vec<String> = data_of(&events(&h.solos, &solo), "session.prompt")
        .iter()
        .map(|d| d["prompt"].as_str().unwrap_or_default().to_string())
        .collect();
    assert!(told.iter().any(|t| t.contains("看过了：看看 CI")), "what was said before: {told:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// While the project hub cannot work, no Loop can: each says it has stopped, why and what to do, and none can be
/// made. Its Agent put right, they go on.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_project_hub_that_works_every_loop_has_stopped() {
    let h = watching("loops-stopped");
    let (id, solo) = slept_loop(&h, json!({ "prompt": "看看 CI", "schedule": cron("0 9 * * *") })).await;
    let state = || shown(&h, &id)["pill"].clone();
    assert!(h.solos.loops_stopped(Lang::Zh).is_none() && shown(&h, &id)["stopped"].is_null());
    let put = |id: &str, kind, change: &dyn Fn(&mut Value)| {
        let mut it = h.solos.k.db.get_config(kind, id).unwrap().unwrap();
        change(&mut it);
        h.solos.k.db.put_config(kind, id, &it, now_ms()).unwrap();
    };
    put("fake", ConfigKind::Agent, &|a| a["signedOutAt"] = json!(1));
    let stopped = serde_json::to_value(h.solos.loops_stopped(Lang::Zh).unwrap()).unwrap();
    assert_eq!(stopped["title"], "值班停了");
    let fix = stopped["fix"].as_str().unwrap();
    assert!(fix.contains("它用的 Agent「Fake」现在用不了") && fix.contains("没有登录，或凭据失效了"), "{fix}");
    assert_eq!((&shown(&h, &id)["stopped"], &state()["text"]), (&stopped, &json!("停了")));
    put("fake", ConfigKind::Agent, &|a| a["signedOutAt"] = Value::Null);
    assert!(h.solos.loops_stopped(Lang::Zh).is_none());

    put("lead", ConfigKind::Employee, &|e| e["agent"] = json!(""));
    let why = h.solos.loops_stopped(Lang::Zh).unwrap();
    assert!(serde_json::to_value(&why).unwrap()["fix"].as_str().unwrap().contains("还没有绑定 Agent"));
    let refused = h.solos.create_loop("ws", loop_input(&h.solos, json!({ "prompt": "再来一个" }))).await.unwrap_err();
    assert!(format!("{refused:#}").contains("还没有绑定 Agent"), "{refused:#}");
    // Asked to wake now, it says at once why it does not; its schedule finds the same.
    let refused = h.solos.wake_loop_now(&id).unwrap_err();
    assert!(format!("{refused:#}").contains("还没有绑定 Agent") && !has(&events(&h.solos, &solo), "loop.failed"));
    assert_eq!((&shown(&h, &id)["canWake"], &shown(&h, &id)["wakeNote"]), (&json!(false), &json!("值班停了")));
    let _ = h.solos.wake_loop(&id, WakeReason::Timer).await;
    wait_until(&h.solos, &solo, "the wake fails", |e| has(e, "loop.failed")).await;
    put("lead", ConfigKind::Employee, &|e| e["agent"] = json!("fake"));
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &solo, "it goes on", |e| count(e, "loop.slept") == 2).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the app sends is refused when it misnames something or does not hold, the settings a Loop once had
/// among them; nothing is kept of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_is_refused_what_does_not_hold() {
    let h = harness("loops-refused", &[("lead", false), ("m1", false)], json!({}));
    let full = json!({ "prompt": "看看 CI", "schedule": null });
    let with = |field: &str, value: Value| {
        let mut all = full.clone();
        all[field] = value;
        all
    };
    let parse = |body: Value| serde_json::from_value::<LoopInput>(body).map_err(|e| e.to_string());
    for (body, why) in [
        (json!({ "schedule": null }), "missing field `prompt`"),
        (with("by", json!({ "employee": "m1" })), "unknown field `by`"),
        (with("to", Value::Null), "unknown field `to`"),
        (with("schedule", json!({ "cron": "0 * * * *", "tz": "UTC" })), "unknown field `tz`"),
    ] {
        let err = parse(body).err().unwrap();
        assert!(err.contains(why), "{err}");
    }
    let refused = [(with("prompt", json!(" \n")), "不能为空"), (with("schedule", json!({ "cron": "every day" })), "")];
    loop_input(&h.solos, full.clone());
    for (body, why) in refused.clone() {
        let err = h.solos.create_loop("ws", parse(body).unwrap()).await.unwrap_err();
        assert!(format!("{err:#}").contains(why), "{err:#}");
    }
    assert!(h.solos.loops(None).unwrap().is_empty());
    let made = h.solos.create_loop("ws", parse(full.clone()).unwrap()).await.unwrap();
    let id = made["id"].as_str().unwrap();
    for (body, why) in refused.into_iter().chain([(with("wakeNow", json!(true)), "wakeNow")]) {
        let err = h.solos.update_loop(id, parse(body).unwrap()).await.unwrap_err();
        assert!(format!("{err:#}").contains(why), "{err:#}");
    }
    assert_eq!(h.solos.loop_def(id).unwrap().prompt, "看看 CI");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Who follows a Loop reads it again when told it changed: once it woke, one telling comes after the
/// wake is on record, so what they read says it is looking.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_follows_a_loop_is_told_once_its_wake_is_on_record() {
    let h = harness("loops-told", &[("lead", false), ("m1", false)], json!({}));
    let mut heard = h.solos.k.changes.subscribe();
    let (id, solo) = new_loop(&h.solos, "[hold] 看看 CI", Value::Null, true).await;
    let looking = async {
        loop {
            if matches!(heard.recv().await.unwrap(), Change::Loop(of) if of == id) {
                let log = serde_json::to_value(h.solos.loop_log(&id, 1, Lang::Zh).unwrap()).unwrap();
                if log[0]["state"] == "awake" {
                    return;
                }
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(20), looking).await.expect("read on being told, it says it is looking");
    std::fs::write(h.dir.join("fake/loop-go"), "").unwrap();
    wait_until(&h.solos, &solo, "the wake ends", |e| has(e, "loop.slept")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The Loop's log has a line a wake, the latest first: when, why, what it came to and what it
/// dispatched. Its day has the wakes behind and those its schedule brings.
#[tokio::test(flavor = "multi_thread")]
async fn a_loops_log_says_what_each_wake_came_to() {
    let h = harness("loops-log", &[("lead", false), ("m1", true)], json!({}));
    chats_in_project(&h);
    let fields = json!({ "prompt": "看看 CI", "schedule": cron("*/30 * * * *") });
    let (id, solo) = slept_loop(&h, fields).await;
    std::fs::write(h.dir.join("fake/loop-exit"), "").unwrap();
    let _ = h.solos.wake_loop(&id, WakeReason::Manual).await;
    wait_until(&h.solos, &solo, "the wake fails", |e| has(e, "loop.failed")).await;
    // Dispatched from inside a wake, which is held for it.
    let held = json!({ "prompt": "[hold] 看看 CI", "schedule": cron("*/30 * * * *") });
    h.solos.update_loop(&id, loop_input(&h.solos, held)).await.unwrap();
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &solo, "the wake holds", |e| count(e, "loop.woke") == 3).await;
    hand_out(&h, &solo, "fake", "[slow] 修好 lint").await;
    let state = |n: usize| {
        let log = serde_json::to_value(h.solos.loop_log(&id, 20, Lang::Zh).unwrap()).unwrap();
        log[n].clone()
    };
    assert_eq!((state(0)["state"].as_str(), state(0)["summary"].as_str()), (Some("awake"), Some("正在看…")));
    std::fs::write(h.dir.join("fake/loop-go"), "").unwrap();
    wait_until(&h.solos, &solo, "the held wake ends", |e| count(e, "loop.slept") == 2).await;

    let states: Vec<Value> = (0..3).map(|n| state(n)["state"].clone()).collect();
    assert_eq!(states, ["dispatched", "failed", "quiet"]);
    let last = state(0);
    let chat = &dispatched(&h, &id)[0].id;
    assert_eq!(last["dispatched"], json!([{ "id": chat, "owner": "solo", "title": "[slow] 修好 lint" }]));
    assert_eq!(last["reason"], "manual");
    assert!(last["summary"].as_str().unwrap().contains("看过了"), "{last}");
    assert!(!state(1)["summary"].as_str().unwrap().is_empty(), "why it failed");
    assert!(
        state(1)["time"].as_str().unwrap().ends_with("，没看成") && !last["time"].as_str().unwrap().contains("没看成")
    );
    assert_eq!(h.solos.loop_log(&id, 1, Lang::Zh).unwrap().len(), 1, "as many as asked for");
    assert!(h.solos.loop_log("nobody", 20, Lang::Zh).is_err());

    let day = shown(&h, &id)["day"].clone();
    let past = day["past"].as_array().unwrap();
    assert_eq!(past.iter().map(|w| w["dispatched"].as_i64().unwrap()).collect::<Vec<_>>(), [0, 0, 1]);
    let ahead: Vec<i64> = day["ahead"].as_array().unwrap().iter().map(|t| t.as_i64().unwrap()).collect();
    let now = day["now"].as_i64().unwrap();
    assert_eq!(ahead.len(), 24, "every half hour for twelve hours");
    assert!(ahead.iter().all(|at| *at > now && *at <= now + 12 * 60 * 60 * 1000));
    assert_eq!(day["marks"].as_array().unwrap().len(), 4, "every sixth hour of a day: {}", day["marks"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}
