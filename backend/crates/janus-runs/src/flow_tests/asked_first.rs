//! The questions and approvals of a run someone hears before the person: a chat that dispatched it, or
//! its lead for a collaborator's approval. Whoever answers first settles them, what they leave comes to
//! the person, and what never went to them is not theirs to answer.

use super::*;
use janus_kernel::records::RecordsDb;
use janus_model::session::first_asked::{FirstAsked, Returned};
use janus_ports::GoalRuns;
use janus_ports::HearsFirst;
use janus_session::action::{ActionReply, RecordAction};
use janus_session::first_asked::Stands;
use std::sync::Mutex;

/// The chat that dispatched every run: what it was asked, and what it was told the person answered.
#[derive(Default)]
struct Chat(Mutex<Vec<String>>, Mutex<Vec<String>>);

impl HearsFirst for Chat {
    fn first_asked(&self, _: &str) -> Option<FirstAsked> {
        Some(FirstAsked { chat: Some("c1".into()), name: "小林".into(), of_loop: None })
    }

    fn ask(&self, _: &str, key: &str) {
        self.0.lock().unwrap().push(key.to_string());
    }

    fn answered(&self, _: &str, key: &str) {
        self.1.lock().unwrap().push(key.to_string());
    }
}

/// `h`'s runs with a chat that dispatched them.
fn chat(h: &Harness) -> Arc<Chat> {
    let chat = Arc::new(Chat::default());
    let asking: Arc<dyn HearsFirst> = chat.clone();
    h.runs.meet_askers(Arc::downgrade(&asking));
    chat
}

async fn ask(h: &Harness, run: &str, question: &str) -> String {
    let (text, err) = tool(&h.runs, run, "lead", "ask", json!({ "question": question, "options": ["A", "B"] })).await;
    assert!(!err && text.contains("小林") && !text.contains("已交给用户"), "{text}");
    let evs = events(&h.runs, run);
    let asked = evs.iter().rfind(|e| e.kind.as_str() == "question.escalated").unwrap().data.clone().unwrap();
    assert_eq!(asked["firstAsked"], json!({ "chat": "c1", "name": "小林" }));
    asked["key"].as_str().unwrap().to_string()
}

fn answers(h: &Harness, run: &str) -> Vec<Value> {
    let evs = events(&h.runs, run);
    evs.iter().filter(|e| e.kind.as_str() == "question.answered").map(|e| e.data.clone().unwrap()).collect()
}

/// The chat answers with its own words: the lead reads that they are not the person's. A question that
/// came back to the person comes back once and can be answered from either side; two answers at the
/// same moment leave one, and the other side is told which.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_answers_first_settles_the_question() {
    let h = harness("asked-first", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let chat = chat(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;

    let first = ask(&h, &run, "先做哪个？").await;
    assert_eq!(*chat.0.lock().unwrap(), std::slice::from_ref(&first), "the chat is told");
    let stands = h.runs.answer_from_chat("c1", &run, &first, "先做 A").await.unwrap();
    assert_eq!(stands, Stands::Answered { answer: "先做 A".into(), by: "chat".into() });
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("先做 A") && board.contains("不是用户说的") && !board.contains("[用户决定]"), "{board}");
    assert!(!h.runs.question_returned(&run, &first, Returned::TookLong).unwrap(), "it is settled");

    // Come back to the person, once, and still the chat's to answer.
    let second = ask(&h, &run, "再做哪个？").await;
    assert!(h.runs.question_returned(&run, &second, Returned::OutOfQuota).unwrap());
    assert!(!h.runs.question_returned(&run, &second, Returned::TookLong).unwrap());
    let evs = events(&h.runs, &run);
    let back: Vec<_> = evs.iter().filter(|e| e.kind.as_str() == "question.returned").collect();
    assert!(back.len() == 1 && back[0].text.contains("额度用完"), "{back:?}");
    act(&h, &run, json!({ "type": "answer", "key": second, "subtask": "", "answer": "B" }));
    let late = h.runs.answer_from_chat("c1", &run, &second, "A").await.unwrap();
    assert_eq!(late, Stands::Answered { answer: "B".into(), by: String::new() }, "the person was first");
    assert_eq!(*chat.1.lock().unwrap(), [second], "the chat hears of the person's answer, not of its own");

    // Both at once.
    for n in 0..5 {
        let key = ask(&h, &run, &format!("同时答 {n}")).await;
        let before = answers(&h, &run).len();
        let theirs = req(json!({ "type": "answer", "key": key, "subtask": "", "answer": "用户" }));
        let (person, agent) =
            tokio::join!(request_action(&h.runs, &run, &theirs), h.runs.answer_from_chat("c1", &run, &key, "项目主控"));
        let now = answers(&h, &run);
        assert_eq!(now.len(), before + 1, "one answer stands");
        let stood = now.last().unwrap()["answer"].as_str().unwrap().to_string();
        let Stands::Answered { answer, .. } = agent.unwrap() else { panic!("settled") };
        assert_eq!(answer, stood, "the chat is told the answer that stands");
        match person.unwrap() {
            ActionReply::Done => assert_eq!(stood, "用户"),
            _ => assert_eq!(stood, "项目主控", "the person is told it was answered"),
        }
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the chat answered, or a Loop said, is on record as not the person's: whoever critiques the work reads who it is from,
/// apart from what the person said.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_chat_or_a_loop_says_is_not_the_persons_word() {
    let members = [("lead", false), ("m1", true), ("m2", true)];
    let h = harness("asked-first-word", &members, json!({ "T1": ["write:a.txt"] }));
    let _chat = chat(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let theirs = ask(&h, &run, "用什么格式？").await;
    act(&h, &run, json!({ "type": "answer", "key": theirs, "subtask": "", "answer": "用 CSV" }));
    let key = ask(&h, &run, "先做哪个？").await;
    h.runs.answer_from_chat("c1", &run, &key, "先做 A").await.unwrap();
    let from = janus_session::messages::HandedBy::Loop("看看 CI");
    h.runs.tell_from_dispatcher(&run, from, "CI 又红了").await.unwrap();
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;

    let evs = events(&h.runs, &run);
    let by: Vec<&str> = evs.iter().filter(|e| e.kind == "question.answered").map(|e| e.actor.as_str()).collect();
    assert_eq!(by, ["user", "janus"]);
    let started = evs.iter().find(|e| e.kind == "attempt.started" && e.subtask.as_deref() == Some("C1")).unwrap();
    let prompt = started.data.as_ref().unwrap()["prompt"].as_str().unwrap();
    let (before, others) = prompt.split_once("不是用户说的").expect("whose it is");
    let persons = before.split_once("用户后来说过的话").unwrap().1;
    assert!(persons.contains("用 CSV"), "{prompt}");
    for words in ["先做 A", "CI 又红了"] {
        assert!(!persons.contains(words) && others.contains(words), "{prompt}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run whose T1 asks for an approval, still open: its key and how the board numbers it.
async fn approval(h: &Harness) -> (String, String, String) {
    let run = start(h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "permission request", |e| has(e, "approval.requested")).await;
    let asked = data_of(&events(&h.runs, &run), "approval.requested").pop().unwrap();
    let key = asked["key"].as_str().unwrap().to_string();
    let named = h.runs.sessions.named(&run, &key);
    assert!(named.starts_with('#'), "{named}");
    (run, key, named)
}

async fn reply(h: &Harness, run: &str, to: &str, text: &str) -> (String, bool) {
    tool(&h.runs, run, "lead", "send", json!({ "to": to, "text": text })).await
}

/// Why each request of `run` came to the person.
fn returned(h: &Harness, run: &str) -> Vec<Value> {
    data_of(&events(&h.runs, run), "question.returned")
}

/// The lead decides its collaborator's approval by the number the board gave it, with an option the agent
/// offers; the record says it was the lead, and what it added reaches the collaborator.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_decides_its_collaborators_approval() {
    let h = harness("asked-first-lead", &[("lead", false), ("m1", true)], json!({ "T1": ["permission", "ok"] }));
    let chat = chat(&h);
    let (run, key, named) = approval(&h).await;
    let q = h.runs.sessions.heard_first(&run, &key).unwrap().unwrap();
    assert!(q.first.chat.is_none() && !q.first.name.is_empty() && q.stands == Stands::WithFirst, "{q:?}");
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[审批]") && board.contains(&named) && board.contains("删除构建目录"), "{board}");
    assert!(board.contains("rm -rf build") && board.contains("拒绝"), "{board}");

    // What the agent does not offer, no such number, and a chat the approval never went to.
    let (text, err) = reply(&h, &run, &named, "随便").await;
    assert!(err && text.contains("可选") && text.contains("拒绝"), "{text}");
    let (text, err) = reply(&h, &run, "#99", "允许").await;
    assert!(err && text.contains("没有 #99"), "{text}");
    assert!(h.runs.answer_from_chat("c1", &run, &key, "允许").await.is_err());
    assert!(!has(&events(&h.runs, &run), "approval.granted"));

    let (text, err) = reply(&h, &run, &named, "允许，只删这一个目录").await;
    assert!(!err && text.contains(&named), "{text}");
    let evs = events(&h.runs, &run);
    let granted = evs.iter().find(|e| e.kind == "approval.granted").unwrap();
    let d = granted.data.as_ref().unwrap();
    assert_eq!((granted.actor.as_str(), &d["by"], &d["option"]), ("lead", &json!("lead"), &json!("a1")));
    assert!(granted.text.contains(&q.first.name), "{}", granted.text);
    let added = evs.iter().find(|e| e.kind == "user.message" && e.subtask.as_deref() == Some("T1")).unwrap();
    assert!(added.actor == "janus" && added.text.contains("只删这一个目录"), "{added:?}");
    wait_until(&h.runs, &run, "T1 went on", |e| subtask_event(e, "subtask.succeeded", "T1")).await;

    let (text, err) = reply(&h, &run, &named, "拒绝").await;
    assert!(err && text.contains("已经有了回答"), "{text}");
    assert!(returned(&h, &run).is_empty() && chat.0.lock().unwrap().is_empty(), "nobody else was asked");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An approval the lead read and left goes to the person as it asks for more news; the lead reads what
/// they decided, and does not decide it again.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_the_lead_leaves_is_the_persons() {
    let h = harness("asked-first-leaves", &[("lead", false), ("m1", true)], json!({ "T1": ["permission", "ok"] }));
    let (run, key, named) = approval(&h).await;
    let wait = || tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 }));
    // Not read yet: asking for news hands it over.
    let (board, _) = wait().await;
    assert!(board.contains(&named) && returned(&h, &run).is_empty(), "{board}");
    // The scripted lead's calls to the tools are not in its session; a real one's are.
    let live = h.runs.run(&run).unwrap();
    live.hub.st.lock().unwrap().lead.called_at = h.runs.k.db.max_seq(&run).unwrap() + 1;
    let (board, _) = wait().await;
    assert!(board.contains("[转给用户]") && board.contains(&named), "{board}");
    let back = returned(&h, &run);
    assert!(back.len() == 1 && back[0]["why"] == "unanswered" && back[0]["approval"] == true, "{back:?}");

    act(
        &h,
        &run,
        json!({ "type": "approve", "key": key, "subtask": "T1", "member": "m1", "allow": false, "option": "r1", "label": "拒绝" }),
    );
    let evs = events(&h.runs, &run);
    let denied = evs.iter().find(|e| e.kind == "approval.denied").unwrap();
    assert!(denied.actor == "user" && denied.data.as_ref().unwrap()["by"].is_null(), "{denied:?}");
    let (board, _) = wait().await;
    assert!(board.contains("[用户已决定]") && board.contains("拒绝"), "{board}");
    let (text, err) = reply(&h, &run, &named, "允许").await;
    assert!(err, "{text}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What keeps the lead from deciding sends the approval to the person with why: it takes long, its
/// Agent is out of quota, or its goal ends. The lead may still decide one that came to them.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_cannot_decide_leaves_it_to_the_person() {
    let script = json!({ "T1": ["permission", "ok"] });
    let team = [("lead", false), ("m1", true)];
    let slow = harness_with("asked-first-slow", &team, script.clone(), |c| {
        c.sessions.stall_after = Duration::from_millis(600)
    });
    let quota = harness("asked-first-quota", &team, script.clone());
    let ended = harness("asked-first-ended", &team, script);

    let (run, _, named) = approval(&slow).await;
    wait_until(&slow.runs, &run, "come back", |e| has(e, "question.returned")).await;
    assert_eq!(returned(&slow, &run)[0]["why"], "took_long");
    let (text, err) = reply(&slow, &run, &named, "允许").await;
    assert!(!err, "still the lead's to decide: {text}");
    assert!(has(&events(&slow.runs, &run), "approval.granted"));

    let (run, ..) = approval(&quota).await;
    let live = quota.runs.run(&run).unwrap();
    let agent = live.hub.lead().unwrap().agent.clone();
    let wait = quota.runs.sessions.stop_record_for_quota(&quota.runs.registry, &run, &agent, "usage limit reached");
    quota.runs.after_quota(&live, &agent, wait.unwrap().as_ref());
    assert_eq!(returned(&quota, &run)[0]["why"], "out_of_quota");

    let (run, ..) = approval(&ended).await;
    finish_lead(&ended);
    wait_until(&ended.runs, &run, "come back", |e| has(e, "question.returned")).await;
    assert_eq!(returned(&ended, &run).len(), 1);
    for h in [slow, quota, ended] {
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// Only what was put to someone first is theirs: an approval is never answered as a question, a form is
/// the person's whoever has its number, and another chat's question stays open.
#[tokio::test(flavor = "multi_thread")]
async fn what_never_went_to_them_is_not_theirs_to_answer() {
    let script = json!({ "T1": ["permission", "ok"], "T2": ["elicit-choices", "ok"] });
    let h = harness("asked-first-form", &[("lead", false), ("m1", true), ("m2", true)], script);
    let _chat = chat(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    wait_until(&h.runs, &run, "both ask", |e| has(e, "approval.requested") && has(e, "input.requested")).await;
    let open = |key: &str| h.runs.run(&run).unwrap().hub.st.lock().unwrap().pending.contains_key(key);
    let key_of = |kind: &str| {
        let asked = data_of(&events(&h.runs, &run), kind).pop().unwrap();
        asked["key"].as_str().unwrap().to_string()
    };

    let (key, form) = (key_of("approval.requested"), key_of("input.requested"));
    let forced = RecordAction::Answer {
        key: key.clone(),
        subtask: "T1".into(),
        answer: "允许".into(),
        note: String::new(),
        by: janus_session::action::By::Chat,
    };
    assert!(h.runs.action(&h.runs.run(&run).unwrap(), &forced).is_err(), "an approval is not a question");
    let (text, err) = reply(&h, &run, &h.runs.sessions.named(&run, &form), "发到预发").await;
    assert!(err && text.contains("由用户决定"), "{text}");
    assert!(h.runs.answer_from_chat("c1", &run, &form, "发到预发").await.is_err());
    assert!(open(&key) && open(&form), "both still wait");

    let question = ask(&h, &run, "先做哪个？").await;
    assert!(h.runs.answer_from_chat("c2", &run, &question, "A").await.is_err(), "another chat's");
    let (text, err) = reply(&h, &run, &h.runs.sessions.named(&run, &question), "A").await;
    assert!(err && text.contains("你自己问的"), "{text}");
    assert!(open(&question));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A collaborator's question nobody on the board answers any more goes to the chat too, with its own
/// words, and the chat's answer reaches the collaborator.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_left_by_the_lead_goes_to_the_chat_first() {
    let h = harness("asked-first-left", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
    let chat = chat(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "question", |e| has(e, "question.asked")).await;
    finish_lead(&h);
    wait_until(&h.runs, &run, "escalation", |e| has(e, "question.escalated")).await;
    let key = chat.0.lock().unwrap()[0].clone();
    let q = h.runs.sessions.heard_first(&run, &key).unwrap().unwrap();
    assert!(q.subtask == "T1" && !q.question.is_empty() && q.stands == Stands::WithFirst, "{q:?}");
    assert_eq!(h.runs.sessions.first_with(Some("c1")).unwrap(), [q]);
    assert!(h.runs.sessions.first_with(Some("c2")).unwrap().is_empty());
    h.runs.answer_from_chat("c1", &run, &key, "beta").await.unwrap();
    wait_until(&h.runs, &run, "the answer reached T1", |e| {
        e.iter().any(|e| e.kind.as_str() == "result.submitted" && e.text.contains("beta"))
    })
    .await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A critique is Janus's, not the lead's: what it asks to be approved goes to the person alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_critiques_approval_is_the_persons() {
    let script = json!({ "T1": ["write:a.txt"], "C1": ["permission"] });
    let h = harness("asked-first-critique", &[("lead", false), ("m1", true), ("m2", true)], script);
    let chat = chat(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_until(&h.runs, &run, "the critique asks", |e| has(e, "approval.requested")).await;
    let asked = data_of(&events(&h.runs, &run), "approval.requested").pop().unwrap();
    assert!(asked["firstAsked"].is_null() && chat.0.lock().unwrap().is_empty(), "{asked}");
    let (text, err) = reply(&h, &run, &h.runs.sessions.named(&run, asked["key"].as_str().unwrap()), "允许").await;
    assert!(err && !has(&events(&h.runs, &run), "approval.granted"), "{text}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Two options that allow for good are listed apart, on the board and in what a refusal says, and only the
/// one named is given: words that fit both decide nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_with_two_options_of_a_kind_takes_the_one_named() {
    let script = json!({ "T1": ["permission-two-always"] });
    let h = harness("asked-first-alike", &[("lead", false), ("m1", true)], script);
    let (run, _, named) = approval(&h).await;
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    let both = ["始终允许（use auto mode）", "始终允许（auto-accept edits）"];
    assert!(both.iter().all(|o| board.contains(o)), "{board}");
    let (text, err) = reply(&h, &run, &named, "始终允许，去做吧").await;
    assert!(err && both.iter().all(|o| text.contains(o)), "{text}");
    assert!(!has(&events(&h.runs, &run), "approval.granted"));
    let (text, err) = reply(&h, &run, &named, both[1]).await;
    assert!(!err, "{text}");
    let granted = data_of(&events(&h.runs, &run), "approval.granted").pop().unwrap();
    assert_eq!(granted["option"], "a3", "{granted}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
