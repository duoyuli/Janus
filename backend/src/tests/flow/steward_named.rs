//! Whom the person names gets the work itself, not through 项目主控: an Agent as a chat in the project,
//! a team as a goal. What comes of it is brought to the steward, which adds to it, stops it and has it go
//! on; and what the steward leaves to others: the person's chats, Loops' sessions, and what a chat with
//! 项目主控 handed out. The steward is the stand-in sidecar (testdata/fake_pi.py).

use super::steward::{answers_unnamed, handed_to_team, lead_ready, say, wait_note, with_project_hub, with_steward};
use super::steward_shown::{line, newest};
use super::*;
use janus_base::sys::RealPath;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_model::chat::NewChat;
use janus_model::who::One;
use janus_session::messages::HandedBy;
use janus_steward::store::StewardDb;
use janus_steward::store::activity::{ActivityData, ActivityKind};
use janus_steward::store::projects::{StewardProjectsDb, TeamMessageKind};
use janus_steward::testkit::typed;

/// The project 笔记, whose folder is no Git repository and where the scripted agent chats, with a 项目主控
/// and the steward; what is dispatched there goes at once.
pub(super) fn notes(name: &str) -> Harness {
    let h = harness_with(name, &[("lead", false)], json!({}), |c| c.runs.max_running_runs = 1);
    with_project_hub(&h);
    let folder = h.dir.join("chats").join("notes");
    std::fs::create_dir_all(&folder).unwrap();
    let mut notes = h.app.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    (notes["id"], notes["name"], notes["path"]) = (json!("notes"), json!("笔记"), json!(folder.real_path().unwrap()));
    h.app.k.db.put_config(ConfigKind::Project, "notes", &notes, now_ms()).unwrap();
    with_steward(&h);
    h.app.steward.save_steward_settings(typed(json!({ "autoDispatch": { "notes": true } }))).unwrap();
    h
}

/// `words`, and the call the stand-in makes of them.
pub(super) async fn ask(h: &Harness, words: &str, name: &str, args: Value) -> String {
    say(&h.app, &format!("{words}\ncall {name} {args}")).await
}

/// What the steward dispatched last, as a run or a chat.
pub(super) fn last(h: &Harness) -> String {
    h.app.k.db.dispatches(0).unwrap().pop().unwrap().run.unwrap()
}

/// Named, an Agent works in the project itself, with no 项目主控 in between, and what it says comes to the
/// steward. More goes to it by its id; stopped, only its turn ends, and more has it go on. Another piece
/// for the same folder, no Git repository, waits for it.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_named_works_in_the_project_and_reports_to_the_steward() {
    let h = notes("steward-named-agent");
    let to = json!({ "project": "笔记", "to": "Fake", "goal": "理一理说明 [slow]" });
    let went = ask(&h, "让 Fake 理一理说明", "dispatch", to).await;
    let id = last(&h);
    assert!(went.contains(&format!("{id}，在项目「笔记」，直接交给 Fake")), "{went}");
    let members = h.app.k.db.record(&id).unwrap().unwrap().snapshot["members"].to_string();
    assert!(!members.contains("project-hub"), "{members}");
    wait_until(&h.app, &id, "at work", |e| has(e, "message.delivered") || has(e, "member.status")).await;
    let said = async |id: &str, l: &str| -> Vec<Value> {
        let (_, body) = get(&h.app, &format!("/api/solos/{id}/view?lang={l}")).await;
        let view: Value = serde_json::from_str(&body).unwrap();
        let lines = view["lines"].as_object().unwrap().values().filter(|l| l["kind"] == "bubbles");
        lines.flat_map(|l| l["items"].as_array().unwrap().clone()).filter(|b| b["by"].is_object()).collect()
    };
    let first = said(&id, "zh").await.remove(0);
    let by = &first["by"];
    assert_eq!((&first["text"], &by["line"]), (&json!("理一理说明 [slow]"), &json!("管家派给 Fake")), "{first}");
    assert!(by["words"].as_str().unwrap().starts_with("让 Fake 理一理说明"), "the person's own words: {first}");
    assert_eq!(said(&id, "en").await[0]["by"]["line"], "Your steward to Fake");
    assert!(!h.app.k.db.taken_over(&id).unwrap(), "the steward's word is not the person taking it over");

    let other = json!({ "project": "笔记", "to": "Fake", "goal": "改页脚" });
    let taken = ask(&h, "再让 Fake 改页脚", "dispatch", other).await;
    assert!(taken.contains("不是 Git 仓库，一次只能做一件"), "{taken}");
    assert_eq!(h.app.k.db.drafts().unwrap().len(), 1, "kept as a draft: {taken}");

    let stopped = ask(&h, "先停一下", "stop", json!({ "id": id, "reason": "先想想" })).await;
    assert!(stopped.contains("已停下这一轮，之后用 send 接着做"), "{stopped}");
    wait_until(&h.app, &id, "stopped", |e| has(e, "session.interrupted") && turn_over(e)).await;
    let by = data_of(&events(&h.app, &id), "session.interrupted")[0].clone();
    assert_eq!((&by["by"], &by["reason"]), (&json!("steward"), &json!("先想想")), "its page says who, and why");
    let more = ask(&h, "接着做，短一点", "send", json!({ "to": id, "text": "接着做，短一点" })).await;
    assert!(more.contains("已转给「笔记」项目里和 Fake 的对话"), "{more}");
    wait_until(&h.app, &id, "it goes on", |e| replied(e, "来自用户的管家，转述用户的话：接着做，短一点")).await;
    let told = said(&id, "zh").await.pop().unwrap();
    assert_eq!((&told["text"], &told["by"]["line"]), (&json!("接着做，短一点"), &json!("管家告诉 Fake")), "{told}");
    let back = wait_note(&h.app, TeamMessageKind::Replied).await;
    assert!(back.text.starts_with("「笔记」项目里和 Fake 的对话 · 回复"), "{}", back.text);
    let log = h.app.k.db.activity(50).unwrap();
    let why = log.iter().find_map(|a| match &a.data {
        ActivityData::Stopped(s) => s.reason.clone(),
        _ => None,
    });
    assert_eq!(why.as_deref(), Some("先想想"));
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "我自己来" }));
    wait_until(&h.app, &id, "the person's turn", |e| replied(e, "我自己来")).await;
    assert!(h.app.k.db.taken_over(&id).unwrap());
    let _ = std::fs::remove_dir_all(&h.dir);
}

pub(super) fn turn_over(e: &[Event]) -> bool {
    data_of(e, "member.status").iter().any(|d| d["note"] == "turn_over")
}

/// One message goes to several it names, to each once.
#[tokio::test(flavor = "multi_thread")]
async fn one_message_goes_once_to_each_it_names() {
    let h = notes("steward-named-twice");
    h.app.steward.save_steward_settings(typed(json!({ "autoDispatch": { "ws": true } }))).unwrap();
    let call = |to: Value| {
        let mut args = json!({ "project": "ws", "goal": "改首页" });
        if !to.is_null() {
            args["to"] = to;
        }
        format!("call dispatch {args}")
    };
    let words = [call(json!("ws-team")), call(Value::Null), call(json!("ws-team"))];
    let said = say(&h.app, &format!("让团队改首页，主控也看看\n{}", words.join("\n"))).await;
    assert!(said.contains("这条消息已经交给过它，没有再派"), "{said}");
    let to: Vec<String> =
        h.app.k.db.dispatches(0).unwrap().iter().map(|d| serde_json::to_string(&d.to.who).unwrap()).collect();
    assert_eq!(to, [r#"{"preset":"ws-team"}"#, r#"{"employee":"project-hub"}"#], "{said}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What only others may do is refused, saying where to go: speaking in a chat of the person's, stopping a
/// Loop's session, and speaking to what 项目主控 handed out, which is stopped directly. Stopping 项目主控's
/// chat says what it leaves at work.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_its_to_move_on_is_refused() {
    let h = notes("steward-named-refused");
    let begin = json!({ "project": "notes", "who": { "agent": "fake" }, "text": "你好" });
    let mine = post_ok(&h, "/api/start?lang=zh", begin).await["id"].as_str().unwrap().to_string();
    wait_until(&h.app, &mine, "the reply", |e| replied(e, "你好")).await;
    for (tool, args) in [("send", json!({ "to": mine, "text": "快点" })), ("stop", json!({ "id": mine }))] {
        let refused = ask(&h, "让他快点", tool, args).await;
        assert!(refused.contains("这是用户自己开的对话"), "{tool}: {refused}");
    }
    assert_eq!(count(&events(&h.app, &mine), "user.message"), 1);

    ask(&h, "说明太乱了，理一理", "dispatch", json!({ "project": "笔记", "goal": "理一理说明 [slow]" })).await;
    let desk = last(&h);
    let out = NewChat { who: One::Agent("fake".into()), project: "ws".into(), ..Default::default() };
    let out = h.app.solos.start_chat(out, RecordOrigin::Chat { chat_id: desk.clone() }).unwrap();
    let solo = h.app.solos.solo(&out).unwrap();
    let said = h.app.sessions.post_from_dispatcher(&*solo, HandedBy::Chat("项目主控"), "改说明 [slow]");
    h.app.sessions.send_steer(&*solo, janus_session::SendTo::LEAD, janus_session::Steer::Message(said)).unwrap();
    for id in [&desk, &out] {
        wait_until(&h.app, id, "at work", |e| has(e, "session.prompt") && !turn_over(e)).await;
    }
    let stopped = ask(&h, "主控先停", "stop", json!({ "id": desk })).await;
    assert!(stopped.contains("它派出去的活没有跟着停，还在做") && stopped.contains(&out), "{stopped}");
    // What it left at work is stopped by its own id, and goes on through whoever handed it out.
    let refused = ask(&h, "让它快点", "send", json!({ "to": out, "text": "快点" })).await;
    assert!(refused.contains(&format!("把话说给派它的对话（to 写 {desk}）")), "{refused}");
    let stopped = ask(&h, "那个也停", "stop", json!({ "id": out })).await;
    assert!(stopped.contains("已停下这一轮。要接着做，跟派它的对话说"), "{stopped}");

    let session = asleep_loop(&h).await;
    let refused = ask(&h, "值班也停", "stop", json!({ "id": session })).await;
    assert!(refused.contains("值班或整理的会话：你只能看"), "{refused}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// #N the person had not seen as they wrote is not answered, though they name it.
#[tokio::test(flavor = "multi_thread")]
async fn a_number_they_had_not_seen_is_not_answered() {
    let h = notes("steward-named-unseen");
    let run = h.app.runs.enqueue(ws_goal("人自己提的")).await.unwrap();
    lead_ready(&h.app, &run).await;
    let args = json!({ "question": "用 A 还是 B？", "options": ["A", "B"] });
    let (text, err) = tool(&h.app, &run, "lead", "ask", args).await;
    assert!(!err, "{text}");
    let asked = wait_note(&h.app, TeamMessageKind::Question).await;
    let put = |at: i64| h.app.k.db.conn().execute("UPDATE steward_messages SET at = ?1 WHERE id = ?2", (at, &asked.id));
    put(now_ms() + 60_000).unwrap();
    let refused = say(&h.app, &format!("#1 选 B\n{}", answers_unnamed(1, "选 B"))).await;
    assert!(refused.contains("还没看到 #1") && !has(&events(&h.app, &run), "question.answered"), "{refused}");
    put(asked.at).unwrap();
    let done = say(&h.app, &format!("#1 选 B\n{}", answers_unnamed(1, "选 B"))).await;
    assert!(done.contains("已把 #1 的回答转给"), "{done}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run that never got to start starts again when told to go on, and the steward learns the words did
/// not reach it.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_never_started_starts_again() {
    let h = notes("steward-named-restart");
    // It waits for the one seat, and its folder is gone by the time it has it.
    let first = h.app.runs.enqueue(ws_goal("占着名额")).await.unwrap();
    lead_ready(&h.app, &first).await;
    let run = h.app.runs.enqueue(ws_goal("测试")).await.unwrap();
    let gone = h.dir.join("away");
    std::fs::rename(&h.repo, &gone).unwrap();
    act(&h, &first, json!({ "type": "cancel" }));
    wait_status(&h.app, &run, "failed").await;
    std::fs::rename(&gone, &h.repo).unwrap();
    let again = ask(&h, "接着做", "send", json!({ "to": run, "text": "接着做" })).await;
    assert!(again.contains("已重新启动。这句话没有带给它"), "{again}");
    lead_ready(&h.app, &run).await;
    let kinds: Vec<ActivityKind> = h.app.k.db.activity(50).unwrap().iter().map(|e| e.kind()).collect();
    assert!(kinds.contains(&ActivityKind::Retried), "{kinds:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A team that delivered goes on when told more; stopped then, only what it did since stops, and its run
/// and what it delivered stand. Nothing at work, there is nothing to stop; delivered, sending it out is not undone.
#[tokio::test(flavor = "multi_thread")]
async fn a_team_stopped_at_rework_keeps_what_it_delivered() {
    let h = harness("steward-named-rework", &[("lead", false)], json!({}));
    with_steward(&h);
    let run = handed_to_team(&h.app, "修好白屏").await;
    lead_ready(&h.app, &run).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    lead_idle(&h.app, &run).await;
    let stop = json!({ "id": run, "reason": "先这样" });
    let idle = ask(&h, "停掉", "stop", stop.clone()).await;
    assert!(idle.contains("这个任务已交付，现在没有在做"), "{idle}");

    ask(&h, "再看看 [stay]", "send", json!({ "to": run, "text": "再看看 [stay]" })).await;
    wait_logged(&h, "stays").await;
    let log = h.app.k.db.activity(50).unwrap();
    let out = log.iter().find(|a| a.kind() == ActivityKind::Dispatched).unwrap();
    let kept = h.app.steward.undo_steward(&out.id).await.unwrap_err().to_string();
    assert!(kept.contains("不能再停止"), "{kept}");

    let stopped = ask(&h, "停掉", "stop", stop.clone()).await;
    assert!(stopped.contains("已停下这次返工，交付过的结果不变，之后用 send 接着做"), "{stopped}");
    let evs = events(&h.app, &run);
    assert!(has(&evs, "run.round_stopped") && !has(&evs, "run.cancelled"));
    let by = data_of(&evs, "run.round_stopped")[0].clone();
    assert_eq!((&by["by"], &by["reason"]), (&json!("steward"), &json!("先这样")));
    assert_eq!(h.app.k.db.record(&run).unwrap().unwrap().status, RecordStatus::Delivered);
    let act = newest(&h, "reply").await["acts"][0].clone();
    let twice = ask(&h, "停掉", "stop", stop).await;
    assert!(twice.contains("现在没有在做"), "{twice}");
    assert_eq!((line(&act).as_str(), &act["tail"]), ("停下「修好白屏」的返工：先这样", &json!("交付过的结果不变")));
    let log = h.app.k.db.activity(50).unwrap();
    let did = log.iter().filter(|a| matches!(&a.data, ActivityData::Stopped(s) if s.rework)).count();
    assert_eq!(did, 1, "only the one that stopped something is on record");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A team told to stop while its run is still being set up stops as soon as it is, and never gets to its goal. When it
/// failed to start meanwhile there is nothing to stop, and the steward hears how it stands now, not how it stood.
#[tokio::test(flavor = "multi_thread")]
async fn a_team_stopped_while_it_is_set_up_does_not_go_on() {
    let h = notes("steward-named-setup");
    let starting = async |h: &Harness| {
        let to = json!({ "project": "笔记", "to": "ws-team", "goal": "改页脚 [slow]" });
        ask(h, "让团队改页脚", "dispatch", to).await;
        let run = last(h);
        wait_status(&h.app, &run, "starting").await;
        run
    };
    let status = |run: &str| h.app.k.db.record(run).unwrap().unwrap().status;
    // Setup waits for its turn to write in the project's folder, which a thread has until told to let go.
    let hold = || {
        let writes = h.app.runs.worktree_writes.clone();
        let ((taken, has_it), (let_go, told)) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
        std::thread::spawn(move || {
            let _writing = writes.take();
            taken.send(()).unwrap();
            let _ = told.recv();
        });
        has_it.recv().unwrap();
        let_go
    };
    let writing = hold();
    let run = starting(&h).await;
    let (said, ()) = tokio::join!(ask(&h, "停掉", "stop", json!({ "id": run })), async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(status(&run), RecordStatus::Starting);
        drop(writing);
    });
    assert!(said.contains("已停止。任务结束了"), "{said}");
    assert_eq!(status(&run), RecordStatus::Cancelled);
    let notes = h.app.k.db.messages(0).unwrap();
    assert!(notes.iter().all(|m| !m.text.contains("已停止 · ")), "its reply says so already: {notes:?}");
    let (_, view) = get(&h.app, &format!("/api/runs/{run}/view?lang=zh")).await;
    let view: Value = serde_json::from_str(&view).unwrap();
    assert_eq!(view["run"]["goal"], "改页脚 [slow]", "what the steward told the team of it is not the goal");
    let by = &view["page"]["goalBy"];
    assert!(by["line"].as_str().unwrap().starts_with("管家派给"), "{by}");
    assert!(by["words"].as_str().unwrap().starts_with("让团队改页脚"), "{by}");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(status(&run) == RecordStatus::Cancelled && !has(&events(&h.app, &run), "run.delivered"));

    let _writing = hold();
    let run = starting(&h).await;
    let (said, ()) = tokio::join!(ask(&h, "停掉", "stop", json!({ "id": run })), async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        h.app.k.db.set_run_status(&run, RecordStatus::Failed).unwrap();
    });
    assert!(said.contains("现在没有在做，没有可停的") && !said.contains("正在开始"), "{said}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The session of a Loop in the project, asleep.
async fn asleep_loop(h: &Harness) -> String {
    let input = json!({ "prompt": "看看", "schedule": { "cron": "0 3 * * *" }, "wakeNow": false });
    let input = janus_solos::testkit::loop_input(&h.app.solos, input);
    h.app.solos.create_loop("ws", input).await.unwrap()["solo"].as_str().unwrap().to_string()
}
