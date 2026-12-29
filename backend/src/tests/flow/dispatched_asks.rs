//! What the work a chat dispatched asks: a lead's question goes to the chat before the person and
//! comes to them when the chat does not answer; approvals are the person's alone, shown on the chat's
//! page and in the inbox once, answered on either page.

use super::steward::lead_ready;
use super::*;
use janus_base::lang::Lang;
use janus_base::sys::RealPath;
use janus_holding::inbox::Inbox;
use janus_kernel::records::RecordOrigin;
use janus_model::chat::NewChat;
use janus_model::run::origin::Origin;
use janus_model::who::One;
use janus_session::first_asked::Stands;

/// A chat with 接口人, who may dispatch, that has said its first words.
async fn desk(h: &Harness) -> String {
    let desk = janus_library::testkit::test_employee(
        "liaison",
        json!({ "name": "接口人", "agent": "fake", "canDispatch": true }),
    );
    h.app.k.db.put_config(ConfigKind::Employee, "liaison", &desk, now_ms()).unwrap();
    // The scripted agent chats in a folder under a `chats` one.
    let folder = h.dir.join("chats").join("notes");
    std::fs::create_dir_all(&folder).unwrap();
    let mut notes = h.app.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    (notes["id"], notes["name"], notes["path"]) = (json!("notes"), json!("笔记"), json!(folder.real_path().unwrap()));
    h.app.k.db.put_config(ConfigKind::Project, "notes", &notes, now_ms()).unwrap();
    let begin = json!({ "project": "notes", "who": { "employee": "liaison" }, "text": "先聊聊" });
    let desk = post_ok(h, "/api/start?lang=zh", begin).await["id"].as_str().unwrap().to_string();
    wait_until(&h.app, &desk, "the reply", |e| replied(e, "先聊聊")).await;
    desk
}

/// A goal the chat dispatched to the project's team, its lead at work.
async fn team(h: &Harness, desk: &str) -> String {
    let origin = Origin::Chat { id: desk.to_string() };
    let goal = NewGoal { goal: "改导出".into(), project: "ws".into(), origin, ..Default::default() };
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
    let stands = h.app.runs.answer_from_chat(&desk, &run, &key, "先做 A").await.unwrap();
    assert!(matches!(stands, Stands::Answered { .. }), "{stands:?}");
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
    let work = NewChat { who: One::Employee("m1".into()), project: "notes".into(), ..Default::default() };
    let work = h.app.solos.start_chat(work, RecordOrigin::Chat { chat_id: desk.clone() }).unwrap();
    let solo = h.app.solos.solo(&work).unwrap();
    let said = h.app.sessions.post_from_chat(&*solo, "写说明 [ask-diff]");
    h.app.sessions.send_steer(&*solo, janus_session::SendTo::LEAD, janus_session::Steer::Message(said)).unwrap();
    wait_until(&h.app, &work, "the approval", |e| has(e, "approval.requested")).await;
    let key = data_of(&events(&h.app, &work), "approval.requested")[0]["key"].as_str().unwrap().to_string();

    let waits = inbox(&h);
    let [entry] = waits.pending.as_slice() else { panic!("one entry: {:?}", waits.pending) };
    assert_eq!(entry.at.as_ref().map(|a| a.id.as_str()), Some(desk.as_str()));
    let shown = page(&h, &desk).await;
    let card = shown["cards"].as_array().unwrap().iter().find(|c| c["of"]["id"] == work.as_str()).unwrap().clone();
    assert!(card["diffs"][0]["path"].as_str().unwrap().ends_with("team.md"), "{card}");
    assert!(!card["diffs"][0]["lines"].as_array().unwrap().is_empty());

    assert!(h.app.runs.answer_from_chat(&desk, &work, &key, "同意").await.is_err(), "not the agent's");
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

/// Janus restarts while the chat has a question: the person is asked after it, once, and can answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_leaves_the_chats_questions_to_the_person() {
    let h = harness("asks-restart", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    let run = team(&h, &desk).await;
    let key = ask(&h, &run, "先做哪个？[hold]").await;
    assert!(returned(&h.app, &run).is_empty());
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    app.recover().unwrap();
    app.recover().unwrap();
    assert_eq!(returned(&app, &run), ["restarted"]);
    // The run goes on by itself once the service answers requests.
    app.runs.resume_run(&run).await.unwrap();
    let waits = app.holding.inbox(Lang::Zh, now_ms()).unwrap();
    let question = waits.pending.iter().find(|e| e.kind.as_str() == "question").expect("it waits");
    assert_eq!(question.at.as_ref().map(|a| a.id.as_str()), Some(desk.as_str()));
    let answer = json!({ "type": "answer", "key": key, "subtask": "", "answer": "A" });
    let (status, said) = post(&app, &format!("/api/runs/{run}/actions"), answer).await;
    assert_eq!(status, 200, "{said}");
    wait_until(&app, &run, "the answer", |e| has(e, "question.answered")).await;
    stop(&app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
