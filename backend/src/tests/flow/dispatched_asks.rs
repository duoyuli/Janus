//! What the work a chat dispatched asks: a lead's question goes to the chat before the person and
//! comes to them when the chat does not answer; approvals are the person's alone, shown on the chat's
//! page and in the inbox once, answered on either page.

use super::steward::{lead_ready, say, wait_note, with_steward};
use super::*;
use janus_base::lang::Lang;
use janus_base::sys::RealPath;
use janus_holding::inbox::Inbox;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_model::chat::NewChat;
use janus_model::run::origin::Origin;
use janus_model::who::One;
use janus_session::first_asked::Stands;
use janus_steward::store::projects::{StewardProjectsDb, TeamMessageKind};
use janus_steward::store::wechat::WechatDb;
use janus_steward::store::{StewardDb, Via};
use janus_steward::testkit::TestStewardDb;

/// A chat with 接口人 that has said its first words.
async fn desk(h: &Harness) -> String {
    liaison(h);
    let begin = json!({ "project": "notes", "who": { "employee": "liaison" }, "text": "先聊聊" });
    let desk = post_ok(h, "/api/start?lang=zh", begin).await["id"].as_str().unwrap().to_string();
    wait_until(&h.app, &desk, "the reply", |e| replied(e, "先聊聊")).await;
    desk
}

/// 接口人, and the project they work in.
fn liaison(h: &Harness) {
    let desk = janus_library::testkit::test_employee(
        "liaison",
        json!({ "name": "接口人", "agent": "fake", "seed": janus_library::testkit::seed("liaison") }),
    );
    h.app.k.db.put_config(ConfigKind::Employee, "liaison", &desk, now_ms()).unwrap();
    // The scripted agent chats in a folder under a `chats` one.
    let folder = h.dir.join("chats").join("notes");
    std::fs::create_dir_all(&folder).unwrap();
    let mut notes = h.app.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    (notes["id"], notes["name"], notes["path"]) = (json!("notes"), json!("笔记"), json!(folder.real_path().unwrap()));
    h.app.k.db.put_config(ConfigKind::Project, "notes", &notes, now_ms()).unwrap();
}

/// A chat with an Agent the chat `desk` dispatched, waiting for the person's approval of an edit.
async fn work(h: &Harness, desk: &str) -> String {
    let work = NewChat { who: One::Agent("fake".into()), project: "notes".into(), ..Default::default() };
    let work = h.app.solos.start_chat(work, RecordOrigin::Chat { chat_id: desk.to_string() }).unwrap();
    let solo = h.app.solos.solo(&work).unwrap();
    let said = h.app.sessions.post_from_chat(&*solo, "接口人", "写说明 [ask-diff]");
    h.app.sessions.send_steer(&*solo, janus_session::SendTo::LEAD, janus_session::Steer::Message(said)).unwrap();
    wait_until(&h.app, &work, "the approval", |e| has(e, "approval.requested")).await;
    work
}

/// A goal the chat dispatched to the project's team, its lead at work.
async fn team(h: &Harness, desk: &str) -> String {
    let origin = Origin::Chat { id: desk.to_string() };
    let goal = NewGoal { goal: "改导出".into(), project: "ws".into(), who: ws_team(), origin, ..Default::default() };
    let run = h.app.runs.enqueue(goal).await.unwrap();
    lead_ready(&h.app, &run).await;
    run
}

/// The lead asks the person `question`: its key.
async fn ask(h: &Harness, run: &str, question: &str) -> String {
    let args = json!({ "question": question, "why": "要定", "options": ["A", "B"] });
    let (text, err) = tool(&h.app, run, "lead", "ask_user", args).await;
    assert!(!err, "{text}");
    let asked = data_of(&events(&h.app, run), "question.escalated").pop().unwrap();
    asked["key"].as_str().unwrap().to_string()
}

fn inbox(h: &Harness) -> Inbox {
    h.app.holding.inbox(Lang::Zh, now_ms()).unwrap()
}

/// Why each question of `run` came back to the person.
fn returned(app: &App, run: &str) -> Vec<String> {
    data_of(&events(app, run), "question.returned").iter().map(|d| d["why"].as_str().unwrap().to_string()).collect()
}

async fn wait_returned(app: &App, run: &str, why: &str) {
    wait_until(app, run, why, |e| has(e, "question.returned")).await;
    assert_eq!(returned(app, run), [why]);
}

/// The chat's page as the app reads it.
async fn page(h: &Harness, desk: &str) -> Value {
    let (status, body) = get(&h.app, &format!("/api/solos/{desk}/view?session=member:lead&events=1&lang=zh")).await;
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).unwrap()
}

/// The chat reads the question and answers it: the person never has it, in the inbox or as a notice.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_the_chat_answers_never_reaches_the_person() {
    let h = harness("asks-answered", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    let run = team(&h, &desk).await;
    let key = ask(&h, &run, "先做哪个？[hold]").await;
    wait_until(&h.app, &desk, "the question put to the chat", |e| {
        data_of(e, "user.message")
            .iter()
            .filter_map(|d| d["text"].as_str())
            .any(|t| t.contains("先做哪个？") && t.contains(&key))
    })
    .await;
    assert!(inbox(&h).pending.is_empty(), "the chat has it: {:?}", inbox(&h).pending);
    // Words alone answer nothing, and say so; nor does an answer to nothing of its own.
    let (sent, err) = tool(&h.app, &desk, "lead", "dispatch", json!({ "id": run, "goal": "先做 A" })).await;
    assert!(!err && sent.contains(&format!("question 写 {key}")), "{sent}");
    let (refused, err) = tool(&h.app, &desk, "lead", "dispatch", json!({ "question": key, "goal": "先做 A" })).await;
    assert!(err && refused.contains("id 也要写"), "{refused}");
    assert!(!has(&events(&h.app, &run), "question.answered"));
    let answer = json!({ "id": run, "question": key, "goal": "先做 A" });
    let (told, err) = tool(&h.app, &desk, "lead", "dispatch", answer.clone()).await;
    assert!(!err && told.contains("已经答给对方"), "{told}");
    let answered = data_of(&events(&h.app, &run), "question.answered");
    assert!(answered.len() == 1 && answered[0].to_string().contains("先做 A"), "{answered:?}");
    let said = h.app.solos.memories.said_in(&run, |_| true);
    assert!(!said.iter().any(|s| s.text.contains("先做 A")), "no word of the person's for the memory: {said:?}");
    release(&h, "chat-go", "");
    wait_until(&h.app, &desk, "the turn over", |e| count(e, "member.message") == 2).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(returned(&h.app, &run).is_empty() && inbox(&h).pending.is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A turn that read the question and left it: it waits for the person, once, opening the chat; its card
/// is on the chat's page too, and answering there takes it off everywhere and tells the chat.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_the_chat_leaves_waits_for_the_person_once() {
    let h = harness("asks-left", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    let run = team(&h, &desk).await;
    let key = ask(&h, &run, "先做哪个？").await;
    wait_returned(&h.app, &run, "unanswered").await;

    let waits = inbox(&h);
    let [entry] = waits.pending.as_slice() else { panic!("one entry: {:?}", waits.pending) };
    assert_eq!((entry.run.as_str(), entry.at.as_ref().map(|a| a.id.as_str())), (run.as_str(), Some(desk.as_str())));
    let alerts: Vec<_> = waits.alerts.iter().map(|a| a.run.as_str()).collect();
    assert_eq!(alerts, [desk.as_str()], "one notice for the question and the chat's own reply");

    let shown = page(&h, &desk).await;
    let card = shown["cards"].as_array().unwrap().iter().find(|c| c["of"]["id"] == run.as_str()).unwrap();
    assert_eq!(card["key"], format!("{run}/{key}"));
    assert_eq!((&card["of"]["owner"], &card["of"]["by"]["id"]), (&json!("run"), &json!("lead")), "{card}");
    assert!(card["reason"].as_str().unwrap().contains("接口人 看过了，留给你回答"), "{card}");
    let above = shown["sessions"]["member:lead"]["requests"].as_array().unwrap();
    assert!(above.iter().any(|r| r["key"] == card["key"] && r["row"].is_null()), "{above:?}");

    let mut body = card["reply"]["body"].clone();
    body["answer"] = json!("B");
    let at = format!("/api/runs/{run}/actions");
    post_ok(&h, &at, body.clone()).await;
    let (_, late) = post(&h.app, &at, body).await;
    assert!(late.to_string().contains("已经在别处回答了"), "{late}");
    assert!(inbox(&h).pending.is_empty());
    assert!(page(&h, &desk).await["cards"].as_array().unwrap().is_empty());
    let told =
        |e: &[Event]| e.iter().any(|e| e.kind.as_str() == "user.message" && e.text.contains("用户已经直接回答了：B"));
    wait_until(&h.app, &desk, "the chat told", told).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An approval of a chat it dispatched: on the chat's page with the edit it is about, in the inbox once.
/// The chat's agent has no way to decide it, and the first of two answers stands.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_is_the_persons_wherever_they_answer_it() {
    let h = harness("asks-approval", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    let work = work(&h, &desk).await;
    let key = data_of(&events(&h.app, &work), "approval.requested")[0]["key"].as_str().unwrap().to_string();

    let waits = inbox(&h);
    let [entry] = waits.pending.as_slice() else { panic!("one entry: {:?}", waits.pending) };
    assert_eq!(entry.at.as_ref().map(|a| a.id.as_str()), Some(desk.as_str()));
    let shown = page(&h, &desk).await;
    let card = shown["cards"].as_array().unwrap().iter().find(|c| c["of"]["id"] == work.as_str()).unwrap().clone();
    assert!(card["diffs"][0]["path"].as_str().unwrap().ends_with("team.md"), "{card}");
    assert!(!card["diffs"][0]["lines"].as_array().unwrap().is_empty());

    let (refused, err) =
        tool(&h.app, &desk, "lead", "dispatch", json!({ "id": work, "question": key, "goal": "同意" })).await;
    assert!(err, "an approval is not the agent's to give: {refused}");
    assert!(!has(&events(&h.app, &work), "approval.granted"));

    let at = format!("/api/solos/{work}/actions");
    let answer = |n: usize| post(&h.app, &at, card["actions"][n]["body"].clone());
    let last = card["actions"].as_array().unwrap().len() - 1;
    let (first, second) = tokio::join!(answer(0), answer(last));
    let settled = |e: &[Event]| count(e, "approval.granted") + count(e, "approval.denied");
    wait_until(&h.app, &work, "one decision", |e| settled(e) > 0).await;
    assert_eq!(settled(&events(&h.app, &work)), 1);
    let said = format!("{first:?} {second:?}");
    assert_eq!(said.matches("已经在别处回答了").count(), 1, "{said}");
    assert!(inbox(&h).pending.is_empty() && page(&h, &desk).await["cards"].as_array().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person goes into the work and says something there, which takes it over: what it asked still
/// waits, so its card stays on the chat's page, with what they were writing on it, until it is answered.
#[tokio::test(flavor = "multi_thread")]
async fn work_the_person_took_over_still_asks_on_the_chats_page() {
    let h = harness("asks-taken", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    let work = work(&h, &desk).await;
    let before = page(&h, &desk).await["cards"].clone();
    act(&h, &work, json!({ "type": "message", "member": "lead", "text": "改完告诉我" }));
    assert!(h.app.k.db.taken_over(&work).unwrap());
    let shown = page(&h, &desk).await;
    assert_eq!(shown["cards"][0]["key"], before[0]["key"], "{shown}");
    let above = shown["sessions"]["member:lead"]["requests"].as_array().unwrap();
    assert!(above.iter().any(|r| r["key"] == before[0]["key"]), "{above:?}");

    post_ok(&h, &format!("/api/solos/{work}/actions"), before[0]["actions"][0]["body"].clone()).await;
    wait_until(&h.app, &work, "the decision", |e| has(e, "approval.granted")).await;
    assert!(page(&h, &desk).await["cards"].as_array().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person ends the chat while it has a question: they are asked, where the question is, and what is
/// asked later goes straight to them.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_is_gone_leaves_its_questions_to_the_person() {
    let h = harness("asks-gone", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    let run = team(&h, &desk).await;
    ask(&h, &run, "先做哪个？[hold]").await;
    act(&h, &desk, json!({ "type": "cancel" }));
    wait_returned(&h.app, &run, "gone").await;
    let waits = inbox(&h);
    assert!(waits.pending.len() == 1 && waits.pending[0].at.is_none(), "{:?}", waits.pending);

    ask(&h, &run, "再做哪个？").await;
    let asked = data_of(&events(&h.app, &run), "question.escalated").pop().unwrap();
    assert!(asked["firstAsked"].is_null(), "{asked}");
    assert_eq!(inbox(&h).pending.len(), 2);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat busy for long does not keep the team waiting: the person is asked too, and the chat may still
/// answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_the_chat_does_not_get_to_waits_for_the_person_too() {
    let soon = Duration::from_millis(1500);
    let h = harness_with("asks-long", &[("lead", false), ("m1", true)], json!({}), |c| c.sessions.stall_after = soon);
    let desk = desk(&h).await;
    let run = team(&h, &desk).await;
    let key = ask(&h, &run, "先做哪个？[hold]").await;
    wait_returned(&h.app, &run, "took_long").await;
    assert_eq!(inbox(&h).pending.iter().filter(|e| e.kind.as_str() == "question").count(), 1);
    let stands = h.app.runs.answer_from_chat(&desk, &run, &key, "A").await.unwrap();
    assert!(matches!(stands, Stands::Answered { .. }), "{stands:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Janus restarts while the chat has a question: the person is asked after it, once, and can answer. One
/// the chat had answered stays answered.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_leaves_the_chats_questions_to_the_person() {
    let h = harness("asks-restart", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    let run = team(&h, &desk).await;
    let settled = ask(&h, &run, "先做哪个？[hold]").await;
    let stands = h.app.runs.answer_from_chat(&desk, &run, &settled, "A").await.unwrap();
    assert!(matches!(stands, Stands::Answered { .. }), "{stands:?}");
    let key = ask(&h, &run, "再做哪个？").await;
    assert!(returned(&h.app, &run).is_empty());
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    app.recover().unwrap();
    app.recover().unwrap();
    assert_eq!(returned(&app, &run), ["restarted"]);
    // The run goes on by itself once the service answers requests.
    app.runs.resume_run(&run).await.unwrap();
    let waits = app.holding.inbox(Lang::Zh, now_ms()).unwrap();
    let questions: Vec<_> = waits.pending.iter().filter(|e| e.kind.as_str() == "question").collect();
    let [question] = questions[..] else { panic!("the one not answered: {questions:?}") };
    assert_eq!(question.at.as_ref().map(|a| a.id.as_str()), Some(desk.as_str()));
    let answer = json!({ "type": "answer", "key": key, "subtask": "", "answer": "A" });
    let (status, said) = post(&app, &format!("/api/runs/{run}/actions"), answer).await;
    assert_eq!(status, 200, "{said}");
    wait_until(&app, &run, "the answer", |e| data_of(e, "question.answered").iter().any(|d| d["key"] == json!(key)))
        .await;
    assert_eq!(data_of(&events(&app, &run), "question.answered").len(), 2, "each answered once");
    stop(&app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Asked for in WeChat, the steward hands it to 接口人; what the work they dispatch needs of the person
/// comes back there by number and is answered by it, the answer going to the record that asked. A
/// lead's question comes only once the chat left it. Once the person speaks in the chat, no more does.
#[tokio::test(flavor = "multi_thread")]
async fn the_steward_hands_work_to_who_dispatches_and_hears_what_it_needs() {
    let h = harness("asks-steward", &[("lead", false), ("m1", true)], json!({}));
    liaison(&h);
    with_steward(&h);
    janus_steward::testkit::link_wechat(&h.app.steward);
    let people = say(&h.app, "call list_people {}").await;
    assert!(people.contains("接口人（liaison，可以派活）") && people.contains("m1（m1）"), "{people}");
    let to = json!({ "project": "notes", "who": "接口人", "goal": "把说明理一理" });
    let drafted = say(&h.app, &format!("说明太乱了\ncall dispatch {to}")).await;
    assert!(drafted.contains("草稿 1"), "drafted unless the project says otherwise: {drafted}");
    say(&h.app, "派1").await;
    let desk = h.app.k.db.dispatches(0).unwrap().pop().unwrap().run.unwrap();
    // As if they had said it in WeChat.
    h.app.k.db.conn().execute("UPDATE steward_dispatches SET via = 'wechat'", []).unwrap();
    wait_until(&h.app, &desk, "the chat's reply", |e| has(e, "member.message")).await;

    let work = work(&h, &desk).await;
    let asked = wait_note(&h.app, TeamMessageKind::Approval).await;
    assert!(asked.text.starts_with("和 接口人 的对话 · 等你审批 #"), "{}", asked.text);
    assert!(asked.via == Via::Wechat && h.app.k.db.outbox(&asked.id).unwrap().is_some());
    let n = h.app.k.db.team_message(&asked.id).unwrap().unwrap().n;
    let refused = say(&h.app, &format!("快点\ncall tell_run {}", json!({ "run": work, "text": "快点" }))).await;
    assert!(refused.contains(&format!("把话转给派它的对话（{desk}）")), "{refused}");
    let reply = json!({ "n": n, "choice": "A", "answer": "写短一点" });
    let unnamed = say(&h.app, &format!("现在怎样\ncall answer_run {reply}")).await;
    assert!(unnamed.contains("没有点到") && !has(&events(&h.app, &work), "approval.granted"), "{unnamed}");
    say(&h.app, &format!("#{n} 选 A，写短一点\ncall answer_run {reply}")).await;
    wait_until(&h.app, &work, "the approval granted", |e| has(e, "approval.granted")).await;
    let row = h.app.k.db.record(&work).unwrap().unwrap();
    assert!(h.app.k.db.heard_by(&row).unwrap().is_some(), "the steward's words are not the person taking it over");

    let run = team(&h, &desk).await;
    ask(&h, &run, "先做哪个？").await;
    wait_returned(&h.app, &run, "unanswered").await;
    let question = wait_note(&h.app, TeamMessageKind::Question).await;
    assert!(question.text.starts_with("和 接口人 的对话 · 提问 #"), "{}", question.text);
    let n = h.app.k.db.team_message(&question.id).unwrap().unwrap().n;
    say(&h.app, &format!("#{n} 选 B\ncall answer_run {}", json!({ "n": n, "choice": "B" }))).await;
    wait_until(&h.app, &run, "the answer", |e| has(e, "question.answered")).await;

    let mine = json!({ "type": "message", "member": "lead", "text": "我来说" });
    post_ok(&h, &format!("/api/solos/{desk}/actions"), mine).await;
    wait_until(&h.app, &desk, "the reply to the person", |e| replied(e, "我来说")).await;
    let before = h.app.k.db.messages(0).unwrap().len();
    self::work(&h, &desk).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(h.app.k.db.messages(0).unwrap().len(), before, "{:?}", h.app.k.db.messages(0).unwrap().last());
    let _ = std::fs::remove_dir_all(&h.dir);
}
