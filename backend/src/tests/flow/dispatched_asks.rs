//! What the work a chat dispatched asks: a question or an approval goes to the chat before the person,
//! by the number it has there, and comes to them when the chat does not answer; shown then on the
//! chat's page and in the inbox once, answered on either page.

use super::steward::{lead_ready, say, wait_note, with_steward};
use super::*;
use janus_base::lang::Lang;
use janus_base::sys::RealPath;
use janus_holding::inbox::Inbox;
use janus_kernel::records::numbers::NumbersDb;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_model::chat::NewChat;
use janus_model::run::origin::Origin;
use janus_model::who::One;
use janus_session::first_asked::Stands;
use janus_session::messages::HandedBy;
use janus_steward::store::channels::{ChannelKind, ChannelsDb};
use janus_steward::store::projects::{StewardProjectsDb, TeamMessageKind};
use janus_steward::store::{StewardDb, Via};
use janus_steward::testkit::TestStewardDb;

/// A chat with 项目主控 that has said its first words.
async fn desk(h: &Harness) -> String {
    project_hub(h);
    let begin = json!({ "project": "notes", "who": { "employee": "project-hub" }, "text": "先聊聊" });
    let desk = post_ok(h, "/api/start?lang=zh", begin).await["id"].as_str().unwrap().to_string();
    wait_until(&h.app, &desk, "the reply", |e| replied(e, "先聊聊")).await;
    desk
}

/// 项目主控, and the project they work in.
fn project_hub(h: &Harness) {
    super::steward::with_project_hub(h);
    // The scripted agent chats in a folder under a `chats` one.
    let folder = h.dir.join("chats").join("notes");
    std::fs::create_dir_all(&folder).unwrap();
    let mut notes = h.app.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    (notes["id"], notes["name"], notes["path"]) = (json!("notes"), json!("笔记"), json!(folder.real_path().unwrap()));
    h.app.k.db.put_config(ConfigKind::Project, "notes", &notes, now_ms()).unwrap();
}

/// Keep the chat at a turn of its own until `chat-go`: what is put to it meanwhile stays unread.
async fn busy(h: &Harness, desk: &str) {
    act(h, desk, json!({ "type": "message", "member": "lead", "text": "先忙着 [hold]" }));
    wait_until(&h.app, desk, "the turn", |e| {
        e.iter().any(|e| e.kind.as_str() == "message.delivered") || count(e, "user.message") > 1
    })
    .await;
}

/// The key of the approval `work` asks for, and the number it has in the chat `desk`.
fn approval(h: &Harness, desk: &str, work: &str) -> (String, String) {
    let key = data_of(&events(&h.app, work), "approval.requested").pop().unwrap()["key"].as_str().unwrap().to_string();
    let named = number(h, desk, work, &key);
    (key, named)
}

/// What request `key` of `run` is called in the chat `desk`.
fn number(h: &Harness, desk: &str, run: &str, key: &str) -> String {
    janus_model::session::number::named(h.app.k.db.number_of(desk, run, key).unwrap().unwrap())
}

/// The chat answers what is called `named` there.
async fn answer(h: &Harness, desk: &str, named: &str, words: &str) -> (String, bool) {
    tool(&h.app, desk, "lead", "send", json!({ "to": named, "text": words })).await
}

/// A chat with an Agent the chat `desk` dispatched, waiting for the approval of an edit.
async fn work(h: &Harness, desk: &str) -> String {
    let work = NewChat { who: One::Agent("fake".into()), project: "notes".into(), ..Default::default() };
    let work = h.app.solos.start_chat(work, RecordOrigin::Chat { chat_id: desk.to_string() }).unwrap();
    let solo = h.app.solos.solo(&work).unwrap();
    let said = h.app.sessions.post_from_dispatcher(&*solo, HandedBy::Chat("项目主控"), "写说明 [ask-diff]");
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
    let args = json!({ "question": question, "options": ["A", "B"] });
    let (text, err) = tool(&h.app, run, "lead", "ask", args).await;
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

/// What Janus told the chat of an answer the person gave goes in with their next message, and only
/// theirs shows as said by them.
async fn told_out_of_sight(h: &Harness, desk: &str) {
    act(h, desk, json!({ "type": "message", "member": "lead", "text": "那就这样" }));
    wait_until(&h.app, desk, "the reply", |e| replied(e, "那就这样")).await;
    let said = bubbles(h, desk).await;
    assert!(said.iter().any(|t| t == "先聊聊") && said.iter().any(|t| t == "那就这样"), "{said:?}");
    assert!(!said.iter().any(|t| t.contains("用户已经直接")), "{said:?}");
}

/// The chat reads the question and answers it: the person never has it, in the inbox or as a notice.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_the_chat_answers_never_reaches_the_person() {
    let h = harness("asks-answered", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    let run = team(&h, &desk).await;
    let key = ask(&h, &run, "先做哪个？[hold]").await;
    let named = number(&h, &desk, &run, &key);
    wait_until(&h.app, &desk, "the question put to the chat", |e| {
        data_of(e, "user.message")
            .iter()
            .filter_map(|d| d["text"].as_str())
            .any(|t| t.contains("先做哪个？") && t.contains(&format!("to 写 {named}")) && !t.contains(&key))
    })
    .await;
    assert!(inbox(&h).pending.is_empty(), "the chat has it: {:?}", inbox(&h).pending);
    // Words alone answer nothing, and say so; nor does an answer to nothing of its own.
    let (sent, err) = tool(&h.app, &desk, "lead", "send", json!({ "to": run, "text": "先做 A" })).await;
    assert!(!err && sent.contains(&named), "{sent}");
    let (refused, err) = answer(&h, &desk, &key, "先做 A").await;
    assert!(err && refused.contains("你没有派出过"), "{refused}");
    let (refused, err) = answer(&h, &desk, "#99", "先做 A").await;
    assert!(err && refused.contains("没有 #99"), "{refused}");
    assert!(!has(&events(&h.app, &run), "question.answered"));
    let (told, err) = answer(&h, &desk, &named, "先做 A").await;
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
    assert!(card["reason"].as_str().unwrap().contains("项目主控看过了，留给你回答"), "{card}");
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
    told_out_of_sight(&h, &desk).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The chat approves what its work asks for, by its number: the person never has it, and the record says
/// it was the chat. What was not put to it, or was answered already, is not its to answer.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_the_chat_gives_never_reaches_the_person() {
    let h = harness("asks-approved", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    busy(&h, &desk).await;
    let work = work(&h, &desk).await;
    let (_, named) = approval(&h, &desk, &work);
    assert!(inbox(&h).pending.is_empty(), "the chat has it: {:?}", inbox(&h).pending);
    // Its card says who decides, not that the edit is under way.
    let (_, page) = get(&h.app, &format!("/api/solos/{desk}/view?lang=zh")).await;
    let card = serde_json::from_str::<Value>(&page).unwrap()["page"]["dispatched"]["items"][0].clone();
    assert_eq!(card["state"], json!({ "text": "等项目主控审批", "tone": "blue" }), "{card}");
    assert!(!card["detail"].as_str().unwrap().contains("正在"), "{card}");
    assert_eq!((&card["waiting"], &card["canStop"]), (&json!(false), &json!(true)), "{card}");

    // No such number, nothing the agent offers, and a chat that did not hand it out.
    for (to, words, why) in [("#99", "Allow once", "没有 #99"), (named.as_str(), "看着办", "可选")] {
        let (refused, err) = answer(&h, &desk, to, words).await;
        assert!(err && refused.contains(why), "{refused}");
    }
    let other = json!({ "project": "notes", "who": { "employee": "project-hub" }, "text": "别的事" });
    let other = post_ok(&h, "/api/start?lang=zh", other).await["id"].as_str().unwrap().to_string();
    wait_until(&h.app, &other, "the reply", |e| replied(e, "别的事")).await;
    let (refused, err) = answer(&h, &other, &named, "允许一次").await;
    assert!(err, "the number is the other chat's: {refused}");
    let theirs = json!({ "to": work, "text": "允许一次" });
    let (refused, err) = tool(&h.app, &other, "lead", "send", theirs).await;
    assert!(err, "not work it handed out: {refused}");
    assert!(!has(&events(&h.app, &work), "approval.granted"));

    let (told, err) = answer(&h, &desk, &named, "允许一次，写短一点").await;
    assert!(!err && told.contains("已经答给对方"), "{told}");
    let evs = events(&h.app, &work);
    let granted = evs.iter().find(|e| e.kind.as_str() == "approval.granted").unwrap();
    let d = granted.data.as_ref().unwrap();
    assert_eq!((&d["by"], &d["option"]), (&json!("chat"), &json!("a1")), "{granted:?}");
    assert_eq!(d["note"], "写短一点", "{granted:?}");
    assert!(granted.actor != "user" && granted.text.contains("项目主控"), "{granted:?}");
    wait_until(&h.app, &work, "what it added", |e| e.iter().any(|e| e.text.contains("写短一点"))).await;
    // Answered already: a second answer changes nothing.
    answer(&h, &desk, &named, "拒绝").await;
    assert!(!has(&events(&h.app, &work), "approval.denied"));
    release(&h, "chat-go", "");
    wait_until(&h.app, &desk, "the turn over", |e| replied(e, "先忙着")).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(returned(&h.app, &work).is_empty() && !inbox(&h).pending.iter().any(|e| e.run == work));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The chat and the person decide at the same moment: one decision stands, and the chat is told which.
#[tokio::test(flavor = "multi_thread")]
async fn one_decision_stands_when_the_chat_and_the_person_answer_at_once() {
    let h = harness("asks-both", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    busy(&h, &desk).await;
    for _ in 0..4 {
        let work = work(&h, &desk).await;
        let (key, named) = approval(&h, &desk, &work);
        let deny = json!({ "type": "approve", "key": key, "allow": false, "option": "r1" });
        let at = format!("/api/solos/{work}/actions");
        let (person, chat) = tokio::join!(post(&h.app, &at, deny), answer(&h, &desk, &named, "允许一次"));
        let evs = events(&h.app, &work);
        assert_eq!(count(&evs, "approval.granted") + count(&evs, "approval.denied"), 1, "{person:?} {chat:?}");
        assert!(!chat.1, "{chat:?}");
        assert_eq!(chat.0.contains("用户先答了"), has(&evs, "approval.denied"), "{chat:?}");
    }
    release(&h, "chat-go", "");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An approval the chat read and left is the person's: on the chat's page with the edit it is about, in
/// the inbox once with who had it. The first of two answers stands.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_the_chat_leaves_is_the_persons_wherever_they_answer_it() {
    let h = harness("asks-approval", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    let work = work(&h, &desk).await;
    wait_returned(&h.app, &work, "unanswered").await;

    let waits = inbox(&h);
    let [entry] = waits.pending.as_slice() else { panic!("one entry: {:?}", waits.pending) };
    assert_eq!(entry.at.as_ref().map(|a| a.id.as_str()), Some(desk.as_str()));
    let shown = page(&h, &desk).await;
    let card = shown["cards"].as_array().unwrap().iter().find(|c| c["of"]["id"] == work.as_str()).unwrap().clone();
    assert!(card["diffs"][0]["path"].as_str().unwrap().ends_with("team.md"), "{card}");
    assert!(!card["diffs"][0]["lines"].as_array().unwrap().is_empty());
    assert!(card["reason"].as_str().unwrap().contains("项目主控看过了，留给你决定"), "{card}");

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
    // As the card has it, not in the agent's own words (`Allow once`).
    let told = |e: &[Event]| {
        let said = |d: &Value| {
            ["允许一次", "拒绝"].iter().any(|o| d["text"].to_string().contains(&format!("用户已经直接决定了：{o}")))
        };
        data_of(e, "user.message").iter().any(said)
    };
    wait_until(&h.app, &desk, "the chat told", told).await;
    told_out_of_sight(&h, &desk).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The sessions end with Janus, so an approval open then is withdrawn: nobody waits for it after the
/// restart, and the chat that had it cannot give it any more. Its number stays what it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_withdraws_the_approval_the_chat_had() {
    let h = harness("asks-approval-restart", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    busy(&h, &desk).await;
    let work = work(&h, &desk).await;
    let (key, named) = approval(&h, &desk, &work);
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    app.recover().unwrap();
    assert!(app.holding.inbox(Lang::Zh, now_ms()).unwrap().pending.iter().all(|e| e.run != work));
    assert_eq!(app.k.db.number_of(&desk, &work, &key).unwrap().map(janus_model::session::number::named), Some(named));
    let stands = app.sessions.heard_first(&work, &key).unwrap().unwrap().stands;
    assert_eq!(stands, Stands::Withdrawn);
    stop(&app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person goes into the work and says something there, which takes it over: what it asked still
/// waits, so its card stays on the chat's page, with what they were writing on it, until it is answered.
#[tokio::test(flavor = "multi_thread")]
async fn work_the_person_took_over_still_asks_on_the_chats_page() {
    let h = harness("asks-taken", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    let work = work(&h, &desk).await;
    wait_returned(&h.app, &work, "unanswered").await;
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

/// What a deleted chat dispatched stays, and what it said there is still not the person's: it is said to be
/// from a chat that is deleted, which there is no way back to.
#[tokio::test(flavor = "multi_thread")]
async fn work_of_a_deleted_chat_is_not_the_persons_own() {
    let h = harness("asks-deleted", &[("lead", false), ("m1", true)], json!({}));
    let desk = desk(&h).await;
    let work = work(&h, &desk).await;
    h.app.holding.delete_record(&desk).await.unwrap();
    for (lang, by) in [("zh", "来自已删除的对话"), ("en", "From a deleted chat")] {
        let (_, page) = get(&h.app, &format!("/api/solos/{work}/view?lang={lang}")).await;
        let view: Value = serde_json::from_str(&page).unwrap();
        assert!(view["page"]["from"].is_null(), "{}", view["page"]["from"]);
        let drawn =
            view["sessions"]["member:lead"]["rows"].as_array().unwrap().iter().filter_map(|r| r["seq"].as_i64());
        let bubbles = drawn.map(|seq| &view["lines"][seq.to_string()]).filter(|l| l["kind"] == "bubbles");
        let said: Vec<&Value> = bubbles.flat_map(|l| l["items"].as_array().unwrap()).collect();
        assert!(!said.is_empty() && said.iter().all(|b| b["by"]["line"] == by), "{said:?}");
        // Nobody hears of it any more, so writing here takes nothing over.
        let placeholder = &view["sessions"]["member:lead"]["mode"]["placeholder"];
        assert!(!placeholder.as_str().unwrap_or_default().contains("接手"), "{placeholder}");
    }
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

/// Asked for in WeChat, the steward hands it to 项目主控; what the work they dispatch needs of the person
/// comes back there by number and is answered by it, the answer going to the record that asked. What
/// was put to the chat comes only once it left it. Once the person speaks in the chat, no more does.
#[tokio::test(flavor = "multi_thread")]
async fn the_steward_hands_work_to_who_dispatches_and_hears_what_it_needs() {
    let h = harness("asks-steward", &[("lead", false), ("m1", true)], json!({}));
    project_hub(&h);
    with_steward(&h);
    janus_steward::testkit::link_wechat(&h.app.steward);
    let to = json!({ "project": "notes", "goal": "把说明理一理" });
    let drafted = say(&h.app, &format!("说明太乱了\ncall dispatch {to}")).await;
    assert!(drafted.contains("草稿 1"), "drafted unless the project says otherwise: {drafted}");
    say(&h.app, "派1").await;
    let desk = h.app.k.db.dispatches(0).unwrap().pop().unwrap().run.unwrap();
    // As if they had said it in WeChat.
    h.app.k.db.conn().execute("UPDATE steward_dispatches SET via = 'wechat'", []).unwrap();
    wait_until(&h.app, &desk, "the chat's reply", |e| has(e, "member.message")).await;

    let work = work(&h, &desk).await;
    let asked = wait_note(&h.app, TeamMessageKind::Approval).await;
    assert!(asked.text.starts_with("「笔记」项目的主控 · 等你审批 #"), "{}", asked.text);
    assert!(asked.via == Via::Channel(ChannelKind::Wechat) && h.app.k.db.outbox(&asked.id).unwrap().is_some());
    let n = h.app.k.db.team_message(&asked.id).unwrap().unwrap().n;
    let refused = say(&h.app, &format!("快点\ncall send {}", json!({ "to": work, "text": "快点" }))).await;
    assert!(refused.contains(&format!("把话说给派它的对话（to 写 {desk}）")), "{refused}");
    let reply = json!({ "to": format!("#{n}"), "text": "选 A，写短一点" });
    let unnamed = say(&h.app, &format!("现在怎样\n{}", super::steward::answers_unnamed(n, "选 A，写短一点"))).await;
    assert!(unnamed.contains("没有点到") && !has(&events(&h.app, &work), "approval.granted"), "{unnamed}");
    say(&h.app, &format!("#{n} 选 A，写短一点\ncall send {reply}")).await;
    wait_until(&h.app, &work, "the approval granted", |e| has(e, "approval.granted")).await;
    let row = h.app.k.db.record(&work).unwrap().unwrap();
    assert!(h.app.k.db.heard_by(&row).unwrap().is_some(), "the steward's words are not the person taking it over");

    let run = team(&h, &desk).await;
    ask(&h, &run, "先做哪个？").await;
    wait_returned(&h.app, &run, "unanswered").await;
    let question = wait_note(&h.app, TeamMessageKind::Question).await;
    assert!(question.text.starts_with("「笔记」项目的主控 · 提问 #"), "{}", question.text);
    let n = h.app.k.db.team_message(&question.id).unwrap().unwrap().n;
    say(&h.app, &format!("#{n} 选 B\ncall send {}", json!({ "to": format!("#{n}"), "text": "选 B" }))).await;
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
