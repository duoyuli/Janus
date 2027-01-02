//! The steward passing the person's asks on to a project: a chat with its 项目主控, once per message,
//! drafted and sent on the person's go; what a run of the steward's asks and delivers written back
//! into the steward's conversation; the person's answer passed on. The steward is the stand-in sidecar (testdata/fake_pi.py), which calls the tools its
//! prompt names (`call <tool> <args>`).

use super::*;
use janus_kernel::records::RecordsDb;
use janus_model::record::RecordKind;
use janus_model::session::first_asked::Returned;
use janus_steward::store::MessageKind;
use janus_steward::store::StewardDb;
use janus_steward::store::projects::StewardProjectsDb;
use janus_steward::store::projects::TeamMessageKind;
use janus_steward::store::wiki::FollowUpState;
use janus_steward::store::wiki::WikiDb;
use janus_steward::testkit::TestStewardDb;
use janus_steward::testkit::typed;
use janus_steward::{Picked, SettleAs, SettleAsk};

/// Set up the steward of `h`'s app with its project `ws` turned `on` or off, and note what
/// its runs do.
pub(super) fn with_steward(h: &Harness) {
    janus_steward::testkit::stand_in_sidecar(&h.app.steward);
    janus_steward::testkit::set_up(&h.app.steward, json!({}));
    h.app.steward.watch_team_messages();
}

/// The person writes `text` in the app; the steward's answer, once its run has ended. The
/// answer by its id: a project's note can come after it in the conversation.
pub(super) async fn say(app: &Arc<App>, text: &str) -> String {
    let answer = janus_steward::testkit::answered(&app.steward, typed(json!({ "text": text }))).await.unwrap();
    janus_steward::testkit::idle(&app.steward).await;
    let id = answer["id"].as_str().unwrap();
    app.k.db.messages(0).unwrap().into_iter().find(|m| m.id == id).expect("the answer is kept").text
}

/// `send` answering #`n` with `text`, called with no `#n` in the person's message: the stand-in reads the
/// call out of that message, so its number is written escaped.
pub(super) fn answers_unnamed(n: i64, text: &str) -> String {
    format!("call send {}", json!({ "to": format!("#{n}"), "text": text }))
        .replace(&format!("\"#{n}\""), &format!("\"\\u0023{n}\""))
}

/// 项目主控 of `h`'s app, on the scripted agent.
pub(super) fn with_project_hub(h: &Harness) {
    let desk = json!({ "name": "项目主控", "agent": "fake", "seed": janus_library::testkit::seed("project-hub") });
    let desk = janus_library::testkit::test_employee("project-hub", desk);
    h.app.k.db.put_config(ConfigKind::Employee, "project-hub", &desk, now_ms()).unwrap();
}

fn dispatch(goal: &str) -> String {
    format!("call dispatch {}", json!({ "project": "ws", "goal": goal }))
}

/// `goal` for the project's team, as the person sends a follow-up there.
fn to_team<T: serde::de::DeserializeOwned>(goal: &str) -> T {
    typed(json!({ "project": "ws", "who": { "preset": "ws-team" }, "goal": goal }))
}

/// `goal` as the person has the project's team do it: named, it goes straight there, once they say so.
pub(super) async fn handed_to_team(app: &Arc<App>, goal: &str) -> String {
    let ask = json!({ "project": "ws", "to": "ws-team", "goal": goal });
    let drafted = say(app, &format!("让团队做：{goal}\ncall dispatch {ask}")).await;
    let code = app.k.db.drafts().unwrap().pop().unwrap_or_else(|| panic!("no draft: {drafted}")).code.unwrap();
    let sent = say(app, &format!("派{code}")).await;
    assert!(sent.starts_with(&format!("已派出草稿 {code}")), "{sent}");
    app.k.db.dispatches(0).unwrap().pop().unwrap().run.unwrap()
}

/// The chat dispatched to the project for the person's latest message.
fn dispatched_chat(app: &App) -> janus_kernel::records::RecordRow {
    let chats = app.k.db.records(RecordKind::Solo(janus_model::record::SoloKind::Chat)).unwrap();
    chats.into_iter().next().expect("a chat dispatched")
}

pub(super) async fn wait_note(app: &App, kind: TeamMessageKind) -> janus_steward::store::Message {
    for _ in 0..300 {
        let found = app
            .k
            .db
            .messages(0)
            .unwrap()
            .into_iter()
            .filter(|m| m.kind == MessageKind::Team)
            .find(|m| app.k.db.team_message(&m.id).unwrap().is_some_and(|n| n.kind == kind));
        if let Some(m) = found {
            return m;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("no {kind:?} note: {:?}", app.k.db.messages(0).unwrap());
}

pub(super) async fn lead_ready(app: &App, run: &str) {
    for _ in 0..300 {
        if app.runs.run(run).is_some_and(|r| !r.hub.st.lock().unwrap().mcp_token.is_empty()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{run}'s lead did not start");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_team_it_handed_to_asks_and_delivers_comes_back() {
    let h = harness("steward-project", &[("lead", false)], json!({}));
    with_steward(&h);
    let run = handed_to_team(&h.app, "修好 Safari 白屏").await;
    // The lead asks the person: written into the conversation, numbered, by Janus.
    lead_ready(&h.app, &run).await;
    let (text, err) = tool(&h.app, &run, "lead", "ask", json!({ "question": "换正则还是加 polyfill？" })).await;
    assert!(!err, "{text}");
    let asked = wait_note(&h.app, TeamMessageKind::Question).await;
    assert!(asked.text.starts_with("「ws」项目的团队「ws」 · 提问 #1"), "{}", asked.text);
    assert!(asked.text.contains("换正则还是加 polyfill？"), "{}", asked.text);
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let card = view["messages"].as_array().unwrap().iter().find(|m| m["id"] == asked.id.as_str()).unwrap();
    assert_eq!(card["parts"]["run"], run.as_str());
    assert_eq!(card["parts"]["src"], "提问 #1");
    // Under the answer and on the list beside it, it waits for the person in the same words.
    let work = view["messages"].as_array().unwrap().iter().find_map(|m| m["dispatched"].get(0)).unwrap();
    let listed = &view["projects"]["dispatched"][0]["state"];
    assert_eq!((listed, work["waiting"].as_bool()), (&work["state"]["text"], Some(true)), "{work}");
    assert!(listed.as_str().unwrap().starts_with("等你"), "{listed}");

    // The person answers in the conversation; the steward passes it on with their words.
    let answer = say(&h.app, &format!("#1 换正则\ncall send {}", json!({ "to": "#1", "text": "换正则" }))).await;
    assert!(answer.contains("已把 #1 的回答转给「ws」项目的团队「ws」：换正则"), "{answer}");
    let answered = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "question.answered").unwrap();
    let d = answered.data.unwrap();
    assert_eq!(d["answer"], "换正则");
    assert!(d["note"].as_str().unwrap().contains("「#1 换正则"), "{d}");
    // On record as passed on, not said by the person there: no merge can go by it.
    assert_eq!(d["by"], "steward");
    let again =
        say(&h.app, &format!("#1 加 polyfill\ncall send {}", json!({ "to": "#1", "text": "加 polyfill" }))).await;
    assert!(again.contains("已经有人处理过了"), "a question is answered once: {again}");

    // Its next answer knows where the run stands without a tool.
    say(&h.app, "那个修得怎样了").await;
    let prompt = std::fs::read_to_string(h.app.k.cfg.layout.steward_tmp().join("start.json")).unwrap();
    assert!(prompt.contains(&format!("- {run} · 「ws」项目的团队「ws」 · 修好 Safari 白屏")), "{prompt}");

    // The delivery comes back the same way.
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let delivered = wait_note(&h.app, TeamMessageKind::Delivered).await;
    assert!(delivered.text.contains("目标已完成"), "{}", delivered.text);
    assert_eq!(
        h.app.k.db.messages(0).unwrap().iter().filter(|m| m.kind == MessageKind::Team).count(),
        2,
        "each event once"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person replies to an approval or a form in their own words, and the steward acts on it:
/// the option they picked, with what else they said passed to the session that asked; a form declined.
/// Not with no option picked, nor is a form filled in.
#[tokio::test(flavor = "multi_thread")]
async fn the_person_approves_and_fills_in_by_replying() {
    let h = harness(
        "steward-approve",
        &[("lead", false), ("m1", false)],
        json!({ "T1": ["elicit"], "T2": ["permission"] }),
    );
    with_steward(&h);
    let run = handed_to_team(&h.app, "清理构建目录").await;
    lead_ready(&h.app, &run).await;
    let subtasks = json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))]);
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": subtasks })).await;
    assert!(!err, "{text}");
    let reply = |n: i64, text: &str| format!("#{n}\ncall send {}", json!({ "to": format!("#{n}"), "text": text }));
    let said = |subtask: &'static str, what: &'static str| {
        move |e: &[Event]| {
            e.iter()
                .any(|e| e.subtask.as_deref() == Some(subtask) && e.kind.as_str() == "member.message" && e.text == what)
        }
    };

    // The form lists its fields. It is never filled in for the person, only declined as they say.
    let form = wait_note(&h.app, TeamMessageKind::Input).await;
    let n = h.app.k.db.team_message(&form.id).unwrap().unwrap().n;
    assert!(
        form.text.contains("- Name（name），必填") && form.text.contains(&format!("不想填就回「#{n} 不填」")),
        "{}",
        form.text
    );
    assert!(form.text.contains(&janus_base::here!("在 Mac 上的 Janus 里填写")), "{}", form.text);
    let filled = say(&h.app, &format!("名字叫 janus\n{}", reply(n, "名字叫 janus"))).await;
    assert!(filled.contains("表单不能替用户填") && filled.contains(&format!("「#{n} 不填」")), "{filled}");
    assert!(!has(&events(&h.app, &run), "input.answered"), "nothing filled in for them");
    let bare = say(&h.app, &format!("不填\n{}", answers_unnamed(n, "不填"))).await;
    assert!(bare.contains(&format!("没有点到 #{n}")), "{bare}");
    let declined = say(&h.app, &reply(n, "不填")).await;
    assert!(declined.contains(&format!("已把 #{n} 的回答转给")) && declined.contains("：不填"), "{declined}");
    wait_until(&h.app, &run, "T1 declined", |e| has(e, "input.answered")).await;

    // The lead has the approval first; once it left it, its options are listed by letter, to answer in
    // words.
    wait_until(&h.app, &run, "T2 asks", |e| has(e, "approval.requested")).await;
    let key = data_of(&events(&h.app, &run), "approval.requested")[0]["key"].as_str().unwrap().to_string();
    let came = |app: &App| {
        app.k
            .db
            .messages(0)
            .unwrap()
            .iter()
            .any(|m| app.k.db.team_message(&m.id).unwrap().is_some_and(|n| n.kind == TeamMessageKind::Approval))
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!came(&h.app), "the person hears of it once it is theirs");
    assert!(h.app.runs.question_returned(&run, &key, Returned::Unanswered).unwrap());
    let asked = wait_note(&h.app, TeamMessageKind::Approval).await;
    let n = h.app.k.db.team_message(&asked.id).unwrap().unwrap().n;
    for line in ["rm -rf build", "A. 允许一次", "B. 始终允许（之后同类操作不再询问", "C. 拒绝", "回复时带上 #"]
    {
        assert!(asked.text.contains(line), "{line}: {}", asked.text);
    }
    let unsure = say(&h.app, &reply(n, "看着办吧")).await;
    assert!(unsure.contains("要用户选一项") && unsure.contains("A. 允许一次"), "an approval needs an option: {unsure}");
    let wrong = say(&h.app, &reply(n, "选 Z")).await;
    assert!(wrong.contains("C. 拒绝") && !has(&events(&h.app, &run), "approval.granted"), "{wrong}");

    // Asking how things stand approves nothing, whatever the model makes of it: the number is
    // not named, and the reply holds no option.
    let how = say(&h.app, &format!("现在怎样\n{}", answers_unnamed(n, "选 B"))).await;
    assert!(how.contains(&format!("没有点到 #{n}")), "{how}");
    assert!(!has(&events(&h.app, &run), "approval.granted"));

    // Picked by its words, with something more for the agent that asked.
    let approved = say(&h.app, &format!("始终允许，别删 src\n{}", reply(n, "始终允许，别删 src"))).await;
    assert!(approved.contains(&format!("已把 #{n} 的回答转给")) && approved.contains("；别删 src"), "{approved}");
    wait_until(&h.app, &run, "T2 approved", said("T2", "picked a2")).await;
    let evs = events(&h.app, &run);
    let more = evs.iter().find(|e| e.kind.as_str() == "user.message" && e.text.contains("别删 src")).unwrap();
    assert_eq!(more.subtask.as_deref(), Some("T2"), "to the session that asked");
    assert!(more.text.contains("用户的原话") && more.text.contains("「始终允许，别删 src"), "{}", more.text);
    let again = say(&h.app, &reply(n, "选 A")).await;
    assert!(again.contains("已经有人处理过了"), "decided once: {again}");
    let log = h.app.k.db.activity(20).unwrap();
    assert_eq!(log.iter().filter(|e| e.kind() == janus_steward::store::activity::ActivityKind::Answered).count(), 2);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An approval with two options that allow for good: the person reads which is which, and what fits both
/// decides nothing, whether the steward passes it on or picks one for them.
#[tokio::test(flavor = "multi_thread")]
async fn the_person_picks_between_two_options_of_a_kind() {
    let script = json!({ "T1": ["permission-two-always"] });
    let h = harness("steward-alike", &[("lead", false), ("m1", false)], script);
    with_steward(&h);
    let run = handed_to_team(&h.app, "清理构建目录").await;
    lead_ready(&h.app, &run).await;
    let subtasks = json!({ "subtasks": [subtask("T1", "m1", json!({}))] });
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", subtasks).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 asks", |e| has(e, "approval.requested")).await;
    let key = data_of(&events(&h.app, &run), "approval.requested")[0]["key"].as_str().unwrap().to_string();
    assert!(h.app.runs.question_returned(&run, &key, Returned::Unanswered).unwrap());
    let asked = wait_note(&h.app, TeamMessageKind::Approval).await;
    let n = h.app.k.db.team_message(&asked.id).unwrap().unwrap().n;
    let both = ["B. 始终允许（use auto mode）", "C. 始终允许（auto-accept edits）"];
    assert!(both.iter().all(|o| asked.text.contains(o)), "{}", asked.text);

    let send = |text: &str| format!("call send {}", json!({ "to": format!("#{n}"), "text": text }));
    for (said, passed) in [("帮我处理一下", "始终允许"), ("始终允许", "始终允许"), ("始终允许", "选 B")]
    {
        let unclear = say(&h.app, &format!("#{n} {said}\n{}", send(passed))).await;
        assert!(both.iter().all(|o| unclear.contains(o)), "{said} / {passed}: {unclear}");
    }
    assert!(!has(&events(&h.app, &run), "approval.granted"));
    say(&h.app, &format!("#{n} auto-accept edits\n{}", send("始终允许（auto-accept edits）"))).await;
    wait_until(&h.app, &run, "approved", |e| has(e, "approval.granted")).await;
    assert_eq!(data_of(&events(&h.app, &run), "approval.granted")[0]["option"], "a3");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// One message goes to the same one in a project once: drafted twice, the steward is told of the first
/// draft; to someone else there it goes too.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_goes_to_a_project_once() {
    let h = harness("steward-once", &[("lead", false)], json!({}));
    with_steward(&h);
    with_project_hub(&h);
    let twice = format!("{}\n{}", dispatch("修 A"), dispatch("修 A 的另一种写法"));
    let answer = say(&h.app, &twice).await;
    assert!(answer.contains("这条消息已经交给过它，没有再派"), "{answer}");
    assert_eq!(h.app.k.db.drafts().unwrap().len(), 1);
    let named = |to: &str| format!("call dispatch {}", json!({ "project": "ws", "to": to, "goal": "修 A" }));
    let answer = say(&h.app, &format!("{}\n{}\n{}", named("Fake"), named("ws-team"), named("Fake"))).await;
    assert_eq!(answer.matches("没有再派").count(), 1, "{answer}");
    assert_eq!(h.app.k.db.drafts().unwrap().len(), 3);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What it hands off is a draft first; only the person's own words (or the app's button) send it, and
/// the model has no tool to.
#[tokio::test(flavor = "multi_thread")]
async fn a_draft_goes_only_when_the_person_says_so() {
    let h = harness("steward-draft", &[("lead", false)], json!({}));
    with_steward(&h);
    with_project_hub(&h);
    let answer = say(&h.app, &dispatch("整理发布说明")).await;
    assert!(answer.contains("草稿 1") && answer.contains("派1"), "{answer}");
    assert_eq!(h.app.k.db.drafts().unwrap().len(), 1);
    let page =
        |app: &App| app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap()["projects"]["drafts"].clone();
    assert_eq!(page(&h.app)[0]["code"], 1);
    // No tool sends it, whatever the model tries.
    let tried = say(&h.app, "call send_draft {\"id\": \"1\"}").await;
    assert!(tried.contains("没有这个工具"), "{tried}");
    assert!(h.app.k.db.drafts().unwrap().len() == 1);
    // A bare 「好」 is not for a draft written before the message before it.
    let ok = say(&h.app, "好").await;
    assert!(!ok.contains("已派出"), "{ok}");
    // The person's words with its number send it, without the model.
    let sent = say(&h.app, "派1").await;
    assert!(sent.starts_with("已派出草稿 1"), "{sent}");
    assert!(h.app.k.db.drafts().unwrap().is_empty());
    let chat = dispatched_chat(&h.app);
    let run = chat.id.clone();
    assert_eq!(
        (&chat.snapshot["members"][0]["employee"], &chat.snapshot["project"]["id"]),
        (&json!("project-hub"), &json!("ws"))
    );
    // A draft goes once; named again, the person hears where it went.
    let gone = say(&h.app, "派1").await;
    assert!(gone.starts_with("草稿 1 已经派出了：交给 ws 项目的主控，"), "{gone}");
    assert!(say(&h.app, "派9").await.contains("没有编号 9 的草稿"));

    // Declined, a draft does not go, whoever had read it before. Its number is not the sent one's.
    let drafted = say(&h.app, &dispatch("写周报")).await;
    assert!(drafted.contains("草稿 2"), "{drafted}");
    let d = h.app.k.db.drafts().unwrap().pop().unwrap();
    h.app.steward.decline_steward_draft(&d.id).unwrap();
    assert!(h.app.steward.decline_steward_draft(&d.id).is_err(), "declined once");
    assert!(h.app.steward.send_steward_draft(&d.id, typed(json!({})), janus_steward::store::Via::App).is_err());
    assert_eq!(dispatched_chat(&h.app).id, run, "no chat for it");
    assert_eq!(say(&h.app, "派2").await, "草稿 2 已经不派了。");
    assert_eq!(dispatched_chat(&h.app).id, run, "still none");

    // A bare 「好」 to an answer that asked something else answers that, not the draft.
    let drafted = say(&h.app, &dispatch("写月报")).await;
    assert!(drafted.contains("草稿 3"), "numbered past every draft of the day: {drafted}");
    let asked = janus_steward::store::Message {
        id: "a-asked".into(),
        kind: MessageKind::Reply,
        text: "另外，周报要一起写吗？".into(),
        forwarded: None,
        note: String::new(),
        at: janus_base::util::now_ms(),
        via: janus_steward::store::Via::App,
        images: vec![],
        files: vec![],
        looked: vec![],
        calls: vec![],
        pages: vec![],
    };
    h.app.k.db.add_message(&asked).unwrap();
    let ok = say(&h.app, "好").await;
    assert!(!ok.contains("已派出"), "{ok}");
    assert_eq!(h.app.k.db.drafts().unwrap().len(), 1);

    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A draft sent from the app is said in the conversation, as 「派N」 would be, and the agent
/// is told of the run with the draft it came from: it does not take the draft for one still
/// waiting. With nothing waiting, it is told so.
#[tokio::test(flavor = "multi_thread")]
async fn a_draft_sent_from_the_app_is_said_in_the_conversation() {
    let h = harness("steward-draft-app", &[("lead", false)], json!({}));
    with_steward(&h);
    with_project_hub(&h);
    let start = || -> Value {
        serde_json::from_str(&std::fs::read_to_string(h.app.k.cfg.layout.steward_tmp().join("start.json")).unwrap())
            .unwrap()
    };
    say(&h.app, &dispatch("整理发布说明")).await;
    assert!(start()["now"].as_str().unwrap().contains("没有等用户确认的草稿"), "{}", start()["now"]);
    let d = h.app.k.db.drafts().unwrap().pop().unwrap();
    h.app.steward.send_steward_draft(&d.id, typed(json!({})), janus_steward::store::Via::App).unwrap();
    let note = h.app.k.db.messages(0).unwrap().pop().unwrap();
    assert_eq!(note.kind, MessageKind::Reply);
    assert_eq!(note.text, "草稿 1 已在应用里派出：交给 ws 项目的主控。");
    // The line carries what went, as it stands now.
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let row = view["messages"].as_array().unwrap().iter().find(|m| m["id"] == note.id.as_str()).unwrap();
    assert_eq!(row["dispatched"][0]["to"], "交给 ws 项目的主控", "{row}");
    assert_eq!(row["kept"], json!([]), "told once: {row}");

    say(&h.app, "那件事怎样了").await;
    let s = start();
    assert!(s["history"].to_string().contains("已在应用里派出"), "the agent reads the line: {}", s["history"]);
    assert!(s["now"].as_str().unwrap().contains("（草稿 1 派出的）"), "{}", s["now"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What it sees and what it may do: a run of any project is seen and moved on whoever started it,
/// as the person says, with no switch to turn on first; a question that is not in the conversation
/// is not answered. (Only an answer to the person moves a run on: `steward::tests`.)
#[tokio::test(flavor = "multi_thread")]
async fn it_sees_every_project_and_moves_its_runs_on() {
    let h = harness("steward-refused", &[("lead", false)], json!({}));
    with_steward(&h);
    let start = || -> Value {
        serde_json::from_str(&std::fs::read_to_string(h.app.k.cfg.layout.steward_tmp().join("start.json")).unwrap())
            .unwrap()
    };
    // A run the person started: seen in the overview and on its own.
    let theirs = h.app.runs.enqueue(ws_goal("人自己提的")).await;
    let theirs = theirs.unwrap();
    lead_ready(&h.app, &theirs).await;
    let seen = say(&h.app, "call status {}").await;
    assert!(seen.contains(&theirs) && seen.contains("人自己提的") && !seen.contains("只能看"), "{seen}");
    let tools = start()["tools"].to_string();
    assert!(tools.contains("\"dispatch\"") && tools.contains("\"status\""), "{tools}");
    assert!(!start()["now"].to_string().contains("只能看）"), "{}", start()["now"]);
    let one = say(&h.app, &format!("call status {}", json!({ "id": theirs }))).await;
    assert!(one.contains("「ws」项目的团队「ws」 · 人自己提的") && !one.contains("只能看"), "{one}");
    assert!(one.contains("目标：人自己提的") && one.contains("看板："), "{one}");
    assert!(h.app.k.db.activity(50).unwrap().is_empty(), "looking does nothing");

    // Moved on as the person says, whoever started it.
    let told = say(&h.app, &format!("加上暗色\ncall send {}", json!({ "to": theirs, "text": "加上暗色" }))).await;
    assert!(told.contains("已转给「ws」项目的团队「ws」"), "{told}");
    let passed = events(&h.app, &theirs).into_iter().find(|e| e.text.contains("来自用户的管家")).unwrap();
    assert!(passed.text.contains("用户的原话") && passed.text.contains("「加上暗色"), "{}", passed.text);
    assert_eq!(passed.data.unwrap()["by"], "steward");
    let stop = json!({ "id": theirs, "reason": "先不做了" });
    let stopped = say(&h.app, &format!("停掉\ncall stop {stop}")).await;
    assert!(stopped.contains("任务结束了，不能再接着做"), "{stopped}");
    wait_until(&h.app, &theirs, "stopped", |e| e.iter().any(|e| e.kind.as_str() == "run.cancelled")).await;
    use janus_steward::store::activity::ActivityKind;
    let kinds: Vec<ActivityKind> = h.app.k.db.activity(50).unwrap().iter().map(|e| e.kind()).collect();
    assert!(kinds.contains(&ActivityKind::Relayed) && kinds.contains(&ActivityKind::Stopped), "{kinds:?}");

    let log = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap()["messages"].to_string();
    assert!(log.contains("\"said\":\"先不做了\""), "why it was stopped is on record: {log}");
    assert!(say(&h.app, "call send {\"to\": \"#9\", \"text\": \"A\"}").await.contains("对话里没有 #9"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A follow-up the steward noted for a project goes there in one step: the person reads the goal
/// Janus wrote from it, sends it (maybe edited), and the follow-up shows the run's state. Once
/// only; not one that is done.
#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_goes_to_its_project_in_one_step() {
    let h = harness("steward-follow-up", &[("lead", false)], json!({}));
    with_steward(&h);
    let noted = |text: &str, project: &str| {
        format!("call add_follow_up {}", json!({ "text": text, "project": project, "due": "2099-01-01" }))
    };
    let answer = say(&h.app, &noted("周五前把报价单发给王总", "ws")).await;
    assert!(answer.contains("已记进跟进"), "{answer}");
    let refused = say(&h.app, &noted("别的", "nope")).await;
    assert!(refused.contains("没有叫「nope」的项目"), "{refused}");

    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let f = view["followUps"]["open"][0].clone();
    assert_eq!(f["project"]["id"], "ws", "{f}");
    assert!(f["sent"].is_null());
    let goal = f["goal"].as_str().unwrap();
    assert!(goal.starts_with("周五前把报价单发给王总\n\n截止：") && goal.contains("管家"), "{goal}");
    let id = f["id"].as_str().unwrap();
    assert!(h.app.steward.send_follow_up(id, to_team(" ")).is_err(), "an empty goal");
    assert!(
        h.app.steward.send_follow_up(id, typed(json!({ "project": "nope", "goal": goal }))).is_err(),
        "no such project"
    );

    let sent = h.app.steward.send_follow_up(id, to_team("把报价单发给王总")).unwrap();
    let run = sent["run"].as_str().unwrap();
    let row = h.app.k.db.record(run).unwrap().unwrap();
    assert_eq!(row.goal, "把报价单发给王总");
    assert_eq!(row.origin, janus_model::record::status::RunOrigin::Steward);
    assert_eq!(row.origin.dispatch_key(), Some(format!("follow-up:{id}").as_str()));
    assert!(h.app.steward.send_follow_up(id, to_team("再来")).is_err(), "once");
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let f = &view["followUps"]["open"][0];
    assert_eq!(f["sent"]["run"], run, "{f}");
    assert_eq!(f["sent"]["to"], "「ws」项目", "{f}");
    assert!(!f["sent"]["line"].as_str().unwrap().is_empty());
    assert!(
        view["brief"].is_null() || view["brief"]["send"].as_array().unwrap().is_empty(),
        "sent, not listed to send"
    );
    let log = h.app.k.db.activity(10).unwrap();
    let dispatched = log.iter().find(|e| e.kind() == janus_steward::store::activity::ActivityKind::Dispatched).unwrap();
    let janus_steward::store::activity::ActivityData::Dispatched(d) = &dispatched.data else { unreachable!() };
    assert_eq!(d.from, janus_steward::store::activity::DispatchedFrom::FollowUp(id.to_string()));
    // Out with the project, the follow-up is not taken back: the run is stopped first.
    let noting = log
        .iter()
        .find(|e| matches!(&e.data, janus_steward::store::activity::ActivityData::FollowUp(f) if f.follow_up == id))
        .unwrap();
    let kept = h.app.steward.undo_steward(&noting.id).await.unwrap_err().to_string();
    assert!(kept.contains("先停止"), "{kept}");

    // Its run stopped, it can go again, under a key of its own; the stopped run cannot be undone.
    lead_ready(&h.app, run).await;
    h.app.steward.undo_steward(&dispatched.id).await.unwrap();
    for _ in 0..300 {
        if h.app.k.db.record(run).unwrap().unwrap().status == RecordStatus::Cancelled {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(h.app.k.db.record(run).unwrap().unwrap().status, RecordStatus::Cancelled);
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    assert_eq!(view["followUps"]["open"][0]["sendable"], true, "{view}");
    let again = h.app.steward.send_follow_up(id, to_team("把报价单发给王总")).unwrap();
    let again = again["run"].as_str().unwrap();
    assert_ne!(again, run);
    let row = h.app.k.db.record(again).unwrap().unwrap();
    assert_eq!(row.origin.dispatch_key(), Some(format!("follow-up:{id}:{run}").as_str()));
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    assert_eq!(view["followUps"]["open"][0]["sendable"], false, "out again");
    let stopped = h.app.k.db.activity(20).unwrap().into_iter().find(|e| e.id == dispatched.id).unwrap();
    assert!(h.app.steward.undo_steward(&stopped.id).await.is_err(), "undone once");

    // A follow-up done or ignored is not sent.
    for (text, done) in [("回复小李", true), ("回复小张", false)] {
        say(&h.app, &noted(text, "ws")).await;
        let other = h.app.k.db.follow_ups(0).unwrap().into_iter().find(|f| f.text == text).unwrap();
        if done {
            h.app.steward.mark_follow_up(&other.id, FollowUpState::Done).unwrap();
        } else {
            let follow_ups = vec![Picked { id: other.id.clone(), state: FollowUpState::Open }];
            h.app.steward.settle_follow_ups(SettleAsk { to: SettleAs::Dismissed, follow_ups }).unwrap();
        }
        assert!(h.app.steward.send_follow_up(&other.id, to_team(text)).is_err());
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A follow-up names its run before the run is queued, so nothing is left to write once it is
/// there: a send whose note of the follow-up fails queues nothing, and one that fails after its
/// run was queued (the activity row) leaves the follow-up out with that run, never a second.
#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_is_queued_once_whatever_fails_around_it() {
    let h = harness("steward-follow-up-once", &[("lead", false)], json!({}));
    with_steward(&h);
    let add = json!({ "text": "周五前把报价单发给王总", "project": "ws", "due": "2099-01-01" });
    say(&h.app, &format!("call add_follow_up {add}")).await;
    let id = h.app.k.db.follow_ups(0).unwrap()[0].id.clone();
    let runs = |app: &App| app.k.db.records(RecordKind::Goal).unwrap().len();
    let send = || h.app.steward.send_follow_up(&id, to_team("把报价单发给王总"));

    h.app
        .k
        .db
        .conn()
        .execute_batch(
            "CREATE TRIGGER no_note BEFORE UPDATE OF run_id ON steward_follow_ups
             BEGIN SELECT RAISE(ABORT, 'disk full'); END",
        )
        .unwrap();
    assert!(send().is_err());
    assert_eq!(runs(&h.app), 0, "nothing queued before the follow-up names its run");
    h.app.k.db.conn().execute_batch("DROP TRIGGER no_note").unwrap();

    h.app
        .k
        .db
        .conn()
        .execute_batch(
            "CREATE TRIGGER no_log BEFORE INSERT ON steward_activity BEGIN SELECT RAISE(ABORT, 'disk full'); END",
        )
        .unwrap();
    assert!(send().is_err(), "what follows the run failed");
    h.app.k.db.conn().execute_batch("DROP TRIGGER no_log").unwrap();
    let run = h.app.k.db.follow_up(&id).unwrap().unwrap().sent.expect("out with its run").run;
    assert!(h.app.k.db.record(&run).unwrap().is_some());
    let again = send().unwrap_err().to_string();
    assert!(again.contains("已经交出去了"), "{again}");
    assert_eq!(runs(&h.app), 1, "one run");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run the person had paused when Janus restarted asks nothing of them, and the overview still
/// names it, as paused, among what is at work: it can be told to go on.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_paused_across_a_restart_is_in_the_overview() {
    let h = harness("steward-overview-paused", &[("lead", false)], json!({}));
    let paused = h.app.runs.enqueue(ws_goal("先停一停")).await;
    let paused = paused.unwrap();
    lead_ready(&h.app, &paused).await;
    act(&h, &paused, json!({ "type": "pause" }));
    stop(&h.app).await;
    let h = Harness { app: served_app(&h.dir, |_| {}), dir: h.dir.clone(), repo: h.repo.clone() };
    h.app.recover().unwrap();
    with_steward(&h);
    let seen = say(&h.app, "call status {}").await;
    let line = seen.lines().find(|l| l.contains(&paused)).unwrap_or_else(|| panic!("{seen}"));
    assert!(line.contains("先停一停") && line.contains("已暂停"), "{line}");
    assert!(seen.find(&paused) < seen.find("在做的对话"), "among the runs at work: {seen}");
    assert!(seen.contains("失败或中断的：没有"), "{seen}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
