//! The steward handing the person's asks off to a chat:
//! drafted with who it is with and where it works, sent on the person's go as the first message of
//! a chat the steward started; what each turn said written back into the steward's conversation by
//! Janus, until the person speaks in the chat and takes it over. The steward is the stand-in
//! sidecar (testdata/fake_pi.py), which calls the tools its prompt names (`call <tool> <args>`).

use super::steward::{say, with_project_hub, with_steward};
use super::*;
use janus_base::sys::RealPath;
use janus_kernel::records::RecordsDb;
use janus_model::record::status::RunOrigin;
use janus_model::record::{RecordKind, SoloKind};
use janus_steward::DraftSend;
use janus_steward::store::MessageKind;
use janus_steward::store::StewardDb;
use janus_steward::store::projects::StewardProjectsDb;
use janus_steward::store::projects::TeamMessageKind;
use janus_steward::store::wiki::WikiDb;
use janus_steward::testkit::TestStewardDb;

/// The steward's notes of what a chat it started said, oldest first.
fn replies(app: &App) -> Vec<janus_steward::store::Message> {
    app.k
        .db
        .messages(0)
        .unwrap()
        .into_iter()
        .filter(|m| m.kind == MessageKind::Team)
        .filter(|m| app.k.db.team_message(&m.id).unwrap().is_some_and(|t| t.kind == TeamMessageKind::Replied))
        .collect()
}

pub(super) async fn wait_replies(app: &App, n: usize) -> Vec<janus_steward::store::Message> {
    for _ in 0..100 {
        let got = replies(app);
        if got.len() >= n {
            return got;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("not {n} replies noted: {:?}", app.k.db.messages(0).unwrap());
}

/// The chats the steward started, newest first.
fn chats(app: &App) -> Vec<janus_kernel::records::RecordRow> {
    app.k.db.records(RecordKind::Solo(SoloKind::Chat)).unwrap()
}

/// Asked for no project, the steward drafts a temporary chat with the Agent it names, in a
/// directory of the chat's own; sent, the chat is the steward's (marked so in the list), opens with the goal
/// and the person's words, and each turn's last words come back numbered as Janus writes them, with
/// the chat to open. Its words passed on are not the person's; once the person speaks in the chat
/// themselves, it is theirs and nothing more comes back. A chat is not undone.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_the_steward_starts_talks_back_until_the_person_takes_it_over() {
    let h = harness("steward-chat", &[("lead", false), ("m1", true)], json!({}));
    with_steward(&h);
    let ask = json!({ "goal": "调研 Safari 白屏的成因", "to": "fake" });
    let answer = say(&h.app, &format!("查查白屏\ncall dispatch {ask}")).await;
    assert!(answer.contains("已起草，草稿 1，临时对话，交给 Fake"), "{answer}");
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let draft = &view["projects"]["drafts"][0];
    assert_eq!(draft["to"], "和 Fake 的临时对话");
    assert_eq!((&draft["who"], &draft["whoName"]), (&json!({ "agent": "fake" }), &json!("Fake")));
    assert_eq!((&draft["project"], &draft["projectName"]), (&json!(""), &json!("临时对话")), "in no project");
    assert!(chats(&h.app).is_empty(), "nothing starts before the person says so");

    let went = say(&h.app, "派1").await;
    assert!(went.starts_with("已派出草稿 1：和 Fake 的临时对话"), "{went}");
    let chat = chats(&h.app).into_iter().next().expect("a chat started");
    assert_eq!(chat.origin, RunOrigin::Steward, "the list marks it the steward's");
    let id = chat.id.clone();
    wait_until(&h.app, &id, "the chat's first reply", |e| replied(e, "调研 Safari 白屏的成因")).await;
    let first = events(&h.app, &id).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    // What the steward wrote, then the person's words as Janus copied them, each said for what it is.
    let data = first.data.unwrap();
    let text = data["text"].as_str().unwrap();
    let parts = [
        "调研 Safari 白屏的成因",
        "以上是用户的管家写的",
        "其中的背景是它的推测",
        "用户的原话，经管家转来；和上面写的冲突时以原话为准",
        "「查查白屏",
    ];
    let mut rest = text;
    for part in parts {
        rest = rest.split_once(part).unwrap_or_else(|| panic!("{part}: {text}")).1;
    }
    assert!(text.starts_with(parts[0]), "{text}");

    let noted = wait_replies(&h.app, 1).await;
    assert!(noted[0].text.starts_with("和 Fake 的临时对话 · 回复 · "), "{}", noted[0].text);
    assert!(
        noted[0].text.contains("回复：") && !noted[0].text.contains(&janus_base::here!("在 Mac 上")),
        "{}",
        noted[0].text
    );
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let card = view["messages"].as_array().unwrap().iter().find(|m| m["id"] == noted[0].id.as_str()).unwrap();
    assert_eq!(card["parts"]["solo"], id.as_str(), "{card}");
    assert_eq!(card["parts"]["open"], "打开对话");
    assert!(card["parts"]["run"].is_null(), "{card}");
    assert_eq!(view["projects"]["dispatched"][0]["solo"], id.as_str());

    // Its words go into the chat, and are not the person taking it over.
    let tell = json!({ "to": id, "text": "顺便看看 iOS 上的情况" });
    let told = say(&h.app, &format!("还有 iOS\ncall send {tell}")).await;
    assert!(told.starts_with("已转给和 Fake 的临时对话"), "{told}");
    wait_replies(&h.app, 2).await;
    let status = say(&h.app, &format!("call status {}", json!({ "id": id }))).await;
    assert!(status.contains("对话骨架") && status.contains("顺便看看 iOS") && !status.contains("接手"), "{status}");

    // The person speaks in the chat: theirs from now on.
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "我自己来" }));
    wait_until(&h.app, &id, "the person's turn", |e| replied(e, "我自己来")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(replies(&h.app).len(), 2, "nothing comes back once the person took it over");
    let status = say(&h.app, &format!("call status {}", json!({ "id": id }))).await;
    assert!(status.contains("用户已经在对话里接手"), "{status}");

    // Sending it is not undone: the chat is the person's to close.
    let sent = h
        .app
        .k
        .db
        .activity(50)
        .unwrap()
        .into_iter()
        .find(|a| matches!(a.data, janus_steward::store::activity::ActivityData::Dispatched(_)))
        .unwrap();
    assert!(h.app.steward.undo_steward(&sent.id).await.unwrap_err().to_string().contains("对话不能撤销"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The project `other`, in a folder of its own beside `ws`.
pub(super) fn other_project(h: &Harness) -> PathBuf {
    let path = h.dir.join("elsewhere");
    std::fs::create_dir_all(&path).unwrap();
    let path = path.real_path().unwrap();
    let mut project = h.app.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    (project["id"], project["name"], project["path"]) = (json!("other"), json!("别处"), json!(path));
    h.app.k.db.put_config(ConfigKind::Project, "other", &project, now_ms()).unwrap();
    path
}

/// The steward drafts in any project, or in none: with nobody named for 项目主控 there, and in none for
/// the Agent the person chatted with last; else for the Agent or the team named. A digital employee
/// named, or a team in no project, is refused with what to do.
#[tokio::test(flavor = "multi_thread")]
async fn a_draft_names_a_project_or_a_temporary_chat() {
    let h = harness("steward-place", &[("lead", false), ("m1", true)], json!({}));
    with_steward(&h);
    with_project_hub(&h);
    other_project(&h);
    let preset = json!({ "id": "p1", "name": "修理队", "lead": { "employee": "lead" },
        "seats": [{ "employee": "lead" }, { "employee": "m1" }] });
    h.app.k.db.put_config(ConfigKind::Preset, "p1", &preset, now_ms()).unwrap();
    let ask = async |place: Value| {
        let mut args = place;
        args["goal"] = json!("整理日志");
        say(&h.app, &format!("整理日志\ncall dispatch {args}")).await
    };
    let folder = ask(json!({ "project": h.dir.join("elsewhere") })).await;
    let named = format!("没有叫「{}」的项目：不写 id 调用 status，看有哪些", h.dir.join("elsewhere").display());
    assert!(folder.contains(&named), "{folder}");
    for place in
        [json!({ "project": "ws", "to": "m1" }), json!({ "project": "ws", "to": "项目主控" }), json!({ "to": "m1" })]
    {
        let refused = ask(place.clone()).await;
        assert!(
            refused.contains("- Fake（fake）：Agent") && refused.contains("- 修理队（p1）：团队"),
            "{place}: {refused}"
        );
    }
    let refused = ask(json!({ "to": "修理队" })).await;
    assert!(refused.contains("团队要在项目里做，请写项目"), "{refused}");
    assert!(h.app.k.db.drafts().unwrap().is_empty(), "nothing drafted");
    let all = say(&h.app, "call status {}").await;
    assert!(all.contains("- Fake（fake）：Agent") && all.contains("- 别处（other）"), "{all}");

    let desk = json!({ "employee": "project-hub" });
    for (place, drafted, project, who) in [
        (json!({ "project": "ws" }), "在项目「ws」，交给主控", "ws", &desk),
        (json!({ "project": "别处" }), "在项目「别处」，交给主控", "other", &desk),
        (json!({ "project": "ws", "to": "Fake" }), "在项目「ws」，直接交给 Fake", "ws", &json!({ "agent": "fake" })),
        (
            json!({ "project": "ws", "to": "修理队" }),
            "在项目「ws」，交给团队「修理队」",
            "ws",
            &json!({ "preset": "p1" }),
        ),
        (json!({}), "临时对话，交给 Fake", "", &json!({ "agent": "fake" })),
        (json!({ "to": "Fake" }), "临时对话，交给 Fake", "", &json!({ "agent": "fake" })),
    ] {
        let answer = ask(place).await;
        assert!(answer.contains(drafted), "{answer}");
        let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
        let draft = view["projects"]["drafts"].as_array().unwrap().iter().max_by_key(|d| d["code"].as_i64()).unwrap();
        assert_eq!((draft["project"].as_str(), &draft["who"]), (Some(project), who), "{draft}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// On a draft the person picks the project (any of theirs, or none) and who it goes to. A pick that is not one of these is refused, and the draft waits as it
/// was written. The person's words are passed on to 项目主控 there by what it is, whatever it is called
/// since, and after they took it over.
#[tokio::test(flavor = "multi_thread")]
async fn a_draft_goes_where_the_person_picks() {
    let h = harness("steward-pick", &[("lead", false), ("m1", true)], json!({}));
    with_steward(&h);
    with_project_hub(&h);
    let elsewhere = other_project(&h);
    let ask = json!({ "project": "ws", "goal": "修好白屏" });
    for _ in 0..3 {
        say(&h.app, &format!("修白屏\ncall dispatch {ask}")).await;
    }
    let drafts = h.app.k.db.drafts().unwrap();
    assert_eq!(drafts.len(), 3);
    let send = |i: usize, edit: Value| {
        h.app.steward.send_steward_draft(
            &drafts[i].id,
            janus_steward::testkit::typed(edit),
            janus_steward::store::Via::App,
        )
    };
    let member = |row: &janus_kernel::records::RecordRow| row.snapshot["members"][0]["name"].clone();

    for (edit, why) in [
        (json!({ "who": { "employee": "m1" } }), "只能交给 Agent 或团队"),
        (json!({ "project": "", "who": { "employee": "m1" } }), "只能交给 Agent 或团队"),
        (json!({ "project": "", "who": { "preset": "ws-team" } }), "团队要在项目里做"),
        (json!({ "project": elsewhere }), "没有这个项目"),
    ] {
        let refused = send(0, edit).unwrap_err().to_string();
        assert!(refused.contains(why), "{refused}");
    }
    let d = h.app.k.db.dispatch(&drafts[0].id).unwrap().unwrap();
    assert_eq!(d.to, drafts[0].to, "still as it was written");
    assert!(chats(&h.app).is_empty() && h.app.k.db.records(RecordKind::Goal).unwrap().is_empty());

    // In another project: its 项目主控, there.
    let chat = send(0, json!({ "project": "other", "goal": "修好所有白屏" })).unwrap()["run"].clone();
    let row = h.app.k.db.record(chat.as_str().unwrap()).unwrap().unwrap();
    assert_eq!((row.kind, row.workdir.as_str()), (RecordKind::Solo(SoloKind::Chat), elsewhere.to_str().unwrap()));
    assert_eq!((member(&row), &row.snapshot["project"]["id"]), (json!("项目主控"), &json!("other")));
    // The steward passes the person's words on to it there, and once it has another name; a new piece
    // of work goes to it by that name.
    let tell = json!({ "to": chat, "text": "快一点" });
    let told = say(&h.app, &format!("快一点\ncall send {tell}")).await;
    assert!(told.starts_with("已转给「别处」项目的主控"), "{told}");
    let mut desk = h.app.k.db.get_config(ConfigKind::Employee, "project-hub").unwrap().unwrap();
    desk["name"] = json!("小林");
    h.app.k.db.put_config(ConfigKind::Employee, "project-hub", &desk, now_ms()).unwrap();
    let told = say(&h.app, &format!("再快一点\ncall send {tell}")).await;
    assert!(told.starts_with("已转给「别处」项目的主控"), "{told}");
    // The person took it over: more to it is still said there.
    act(&h, chat.as_str().unwrap(), json!({ "type": "message", "member": "lead", "text": "我来说" }));
    let told = say(&h.app, &format!("还有一点\ncall send {tell}")).await;
    assert!(told.starts_with("已转给「别处」项目的主控"), "{told}");
    let again = say(&h.app, &format!("另一件\ncall dispatch {ask}")).await;
    assert!(again.contains("在项目「ws」，交给主控"), "{again}");

    // In none: a temporary chat with an Agent, in a directory of its own.
    let chat = send(1, json!({ "project": "" })).unwrap()["run"].clone();
    let row = h.app.k.db.record(chat.as_str().unwrap()).unwrap().unwrap();
    assert_eq!(row.kind, RecordKind::Solo(SoloKind::Chat));
    let project = h.app.library.project("ws").unwrap();
    assert!(row.workdir != project.path && row.workdir != elsewhere.to_str().unwrap(), "{}", row.workdir);
    assert_eq!(member(&row), "Fake");
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    assert_eq!(view["projects"]["dispatched"][0]["to"], "和 Fake 的临时对话", "{}", view["projects"]["dispatched"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A draft is claimed under the id its chat will have: when the chat started but the draft could
/// not be written down as sent, it is not a draft again, and the minute's check finds the chat by
/// that id and marks the draft sent, never starting a second.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_started_for_a_draft_is_never_started_again() {
    use janus_steward::store::projects::DispatchState;
    let h = harness("steward-chat-once", &[("lead", false), ("m1", true)], json!({}));
    with_steward(&h);
    let ask = json!({ "goal": "整理发布说明" });
    say(&h.app, &format!("整理\ncall dispatch {ask}")).await;
    let draft = h.app.k.db.drafts().unwrap()[0].id.clone();
    h.app
        .k
        .db
        .conn()
        .execute_batch(
            "CREATE TRIGGER no_went BEFORE UPDATE OF state ON steward_dispatches WHEN NEW.state = 'dispatched'
             BEGIN SELECT RAISE(ABORT, 'disk full'); END",
        )
        .unwrap();
    assert!(
        h.app.steward.send_steward_draft(&draft, DraftSend::default(), janus_steward::store::Via::App).is_err(),
        "not written down as sent"
    );
    let started = chats(&h.app);
    assert_eq!(started.len(), 1, "the chat started");
    let d = h.app.k.db.dispatch(&draft).unwrap().unwrap();
    assert_eq!((d.state, d.run.as_deref()), (DispatchState::Sending, Some(started[0].id.as_str())));
    assert!(h.app.k.db.drafts().unwrap().is_empty(), "not a draft to send again");
    assert!(h.app.steward.send_steward_draft(&draft, DraftSend::default(), janus_steward::store::Via::App).is_err());
    h.app.k.db.conn().execute_batch("DROP TRIGGER no_went").unwrap();

    h.app.steward.settle_sending_drafts().unwrap();
    let d = h.app.k.db.dispatch(&draft).unwrap().unwrap();
    assert_eq!((d.state, d.run.as_deref()), (DispatchState::Dispatched, Some(started[0].id.as_str())));
    assert!(h.app.steward.send_steward_draft(&draft, DraftSend::default(), janus_steward::store::Via::App).is_err());
    assert_eq!(chats(&h.app).len(), 1, "one chat");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A follow-up passed to a digital employee or an Agent starts a chat as a draft does: the
/// steward's, its first message the goal the person read, what each turn says written back, listed
/// on the handoffs page, and the follow-up showing the chat; once while the chat is there, again
/// once it is deleted, to an Agent itself in a project the person picked. Not to an employee or an
/// Agent that is not there, nor once it is done; a chat that cannot start takes it all back.
#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_goes_to_a_chat_with_an_employee_or_an_agent() {
    use janus_steward::store::activity::{ActivityData, DispatchedFrom, PassedTo};
    use janus_steward::store::wiki::FollowUpState;
    let h = harness("steward-follow-up-chat", &[("lead", false), ("m1", true)], json!({}));
    with_steward(&h);
    let add = json!({ "text": "把发布说明整理好", "due": "2099-01-01" });
    say(&h.app, &format!("call add_follow_up {add}")).await;
    let id = h.app.k.db.follow_ups(0).unwrap()[0].id.clone();
    let send = |to: Value| h.app.steward.send_follow_up(&id, janus_steward::testkit::typed(to));
    let refused = send(json!({ "who": { "employee": "nope" }, "goal": "整理" })).unwrap_err();
    assert!(refused.to_string().contains("数字员工 nope 不存在"), "{refused}");
    let refused = send(json!({ "who": { "agent": "nope" }, "goal": "整理" })).unwrap_err();
    assert!(refused.to_string().contains("Agent nope 不存在"), "{refused}");

    // A chat that cannot start: the follow-up is as it was, and no dispatch is left.
    h.app
        .k
        .db
        .conn()
        .execute_batch("CREATE TRIGGER no_chat BEFORE INSERT ON solos BEGIN SELECT RAISE(ABORT, 'disk full'); END")
        .unwrap();
    assert!(send(json!({ "who": { "employee": "m1" }, "goal": "整理发布说明" })).is_err());
    h.app.k.db.conn().execute_batch("DROP TRIGGER no_chat").unwrap();
    assert!(h.app.k.db.follow_up(&id).unwrap().unwrap().sent.is_none(), "put back");
    assert!(h.app.k.db.dispatches(0).unwrap().is_empty(), "no dispatch left");

    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    assert_eq!(view["followUps"]["temporaryWho"], json!({ "agent": "fake" }), "{}", view["followUps"]);
    assert_eq!(view["projects"]["temporary"], "临时对话");
    let sent = send(json!({ "who": { "employee": "m1" }, "goal": "整理发布说明" })).unwrap();
    let chat = sent["run"].as_str().unwrap().to_string();
    let row = h.app.k.db.record(&chat).unwrap().expect("a chat started");
    assert_eq!(row.kind, RecordKind::Solo(SoloKind::Chat));
    assert_eq!(row.origin, RunOrigin::Steward, "the steward's");
    wait_until(&h.app, &chat, "the chat's first reply", |e| replied(e, "整理发布说明")).await;
    let first = events(&h.app, &chat).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    assert_eq!(first.text, "整理发布说明", "the goal the person read, as it is");
    let again = send(json!({ "goal": "再来" })).unwrap_err();
    assert!(again.to_string().contains("已经交出去了"), "{again}");
    assert_eq!(chats(&h.app).len(), 1, "once");

    let noted = wait_replies(&h.app, 1).await;
    assert!(noted[0].text.starts_with("和 m1 的临时对话 · 回复 · "), "{}", noted[0].text);
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let f = &view["followUps"]["open"][0];
    assert_eq!(
        (&f["sent"]["solo"], &f["sent"]["to"], &f["sent"]["open"]),
        (&json!(chat), &json!("和 m1 的临时对话"), &json!("看对话"))
    );
    assert!(f["sent"]["run"].is_null() && !f["sent"]["line"].as_str().unwrap().is_empty(), "{f}");
    assert_eq!(f["sendable"], false);
    let listed = &view["projects"]["dispatched"][0];
    assert_eq!((&listed["solo"], &listed["via"]), (&json!(chat), &json!("跟进")), "{listed}");
    let log = h.app.k.db.activity(20).unwrap();
    let went = log.iter().find_map(|a| match &a.data {
        ActivityData::Dispatched(d) => Some(d.clone()),
        _ => None,
    });
    let went = went.expect("logged");
    assert_eq!(
        (went.from, went.to),
        (DispatchedFrom::FollowUp(id.clone()), PassedTo::Chat { with: "m1".into(), project: None })
    );

    // The chat deleted, it goes again: to the Agent itself, in the project the person picked.
    h.app.holding.delete_record(&chat).await.unwrap();
    let to = json!({ "who": { "agent": "fake" }, "project": "ws", "goal": "整理发布说明" });
    let again = send(to).unwrap()["run"].as_str().unwrap().to_string();
    let row = h.app.k.db.record(&again).unwrap().unwrap();
    assert_eq!(row.snapshot["project"]["id"], "ws");
    // As one the person starts: the folder has something not committed, so in a copy with that.
    let copy = h.app.k.cfg.layout.chat_copy(&again).real_path().unwrap();
    assert_eq!((Path::new(&row.workdir), row.snapshot["worktree"]["carried"].is_object()), (copy.as_path(), true));
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    assert_eq!(view["followUps"]["open"][0]["sent"]["to"], "「ws」项目里和 Fake 的对话");

    // Done, it does not go.
    h.app.steward.mark_follow_up(&id, FollowUpState::Done).unwrap();
    h.app.holding.delete_record(&again).await.unwrap();
    let done = send(json!({ "who": { "employee": "m1" }, "goal": "整理" })).unwrap_err();
    assert!(done.to_string().contains("已经处理过了"), "{done}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// With the steward never set up, a follow-up Janus notes is kept, the same words are not noted
/// twice, and the person can pass it to a digital employee: nothing of it reads the steward's
/// model. Its goal says Janus found it.
#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_is_kept_and_sent_with_the_steward_off() {
    use janus_steward::store::wiki::{FollowUp, NotedBy, Standing};
    let h = harness("steward-off-follow-up", &[("lead", false), ("m1", true)], json!({}));
    let f = |id: &str| FollowUp {
        id: id.into(),
        text: "补上发布流程的记忆".into(),
        due: None,
        standing: Standing::Open,
        created_at: janus_base::util::now_ms(),
        by: NotedBy::Consolidation { consolidation: id.into(), detail: "整理补上的".into() },
        project: Some("ws".into()),
        page: None,
        sent: None,
    };
    h.app.steward.note_follow_up(&f("t1")).unwrap();
    let again = h.app.steward.note_follow_up(&f("t2")).unwrap_err();
    assert!(again.to_string().contains("已经记着这一条了"), "{again}");
    let kept = h.app.k.db.follow_up("t1").unwrap().unwrap();
    assert_eq!(kept.by, NotedBy::Consolidation { consolidation: "t1".into(), detail: "整理补上的".into() });

    let to = json!({ "who": { "employee": "m1" }, "goal": "补上发布流程的记忆" });
    let chat = h.app.steward.send_follow_up("t1", janus_steward::testkit::typed(to)).unwrap()["run"]
        .as_str()
        .unwrap()
        .to_string();
    wait_until(&h.app, &chat, "the chat's first reply", |e| replied(e, "补上发布流程的记忆")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An approval a chat the steward started waits for is written into the conversation with its number,
/// once, and decided there by the person's own words: the steward asking how things stand does not
/// decide it, and what they added goes into the chat without being taken for the person there.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_of_its_chat_is_decided_by_number() {
    let h = harness("steward-chat-approval", &[("m1", true)], json!({}));
    with_steward(&h);
    let ask = json!({ "goal": "写一份说明 [ask-diff]" });
    say(&h.app, &format!("写说明\ncall dispatch {ask}")).await;
    say(&h.app, "派1").await;
    let id = chats(&h.app).into_iter().next().expect("a chat started").id;
    wait_until(&h.app, &id, "the approval", |e| has(e, "approval.requested")).await;
    let asked = super::steward::wait_note(&h.app, TeamMessageKind::Approval).await;
    assert!(asked.text.starts_with("和 Fake 的临时对话 · 等你审批 #1"), "{}", asked.text);

    let refused = say(&h.app, &format!("现在怎样\n{}", super::steward::answers_unnamed(1, "选 A"))).await;
    assert!(refused.contains("没有点到 #1"), "{refused}");
    assert!(!has(&events(&h.app, &id), "approval.granted"));

    let reply = json!({ "to": "#1", "text": "选 A，写短一点" });
    let done = say(&h.app, &format!("#1 选 A，写短一点\ncall send {reply}")).await;
    assert!(done.contains("已把 #1 的回答转给和 Fake 的临时对话"), "{done}");
    wait_until(&h.app, &id, "the approval granted", |e| has(e, "approval.granted")).await;
    let status = say(&h.app, &format!("call status {}", json!({ "id": id }))).await;
    assert!(!status.contains("接手"), "{status}");
    h.app.steward.catch_up_team_messages(0).unwrap();
    let approvals = h.app.k.db.messages(0).unwrap().into_iter().filter(|m| m.text.contains("等你审批 #")).count();
    assert_eq!(approvals, 1, "told once");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Janus restarts, as every update does, in the middle of what the steward handed to Agents, one in a project and one
/// in no project: the conversation says so of each, once however often it restarts, also after the chat was opened to
/// look at it. What is said next goes on; with its turn over, a restart says nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_in_the_middle_of_a_chats_turn_is_written_back() {
    let mut h = super::steward_named::notes("steward-chat-restart");
    say(&h.app, &format!("call dispatch {}", json!({ "project": "笔记", "to": "Fake", "goal": "理一理 [slow]" })))
        .await;
    say(&h.app, &format!("call dispatch {}", json!({ "to": "Fake", "goal": "查白屏 [slow]" }))).await;
    say(&h.app, "派1").await;
    let ids: Vec<String> = chats(&h.app).into_iter().map(|r| r.id).collect();
    assert_eq!(ids.len(), 2);
    for id in &ids {
        wait_until(&h.app, id, "at work", |e| has(e, "session.prompt")).await;
    }
    let told = |app: &App| -> Vec<(String, String)> {
        let all = app.k.db.messages(0).unwrap().into_iter().filter(|m| m.kind == MessageKind::Team);
        let of = |m: &janus_steward::store::Message| app.k.db.team_messages_of(&[m.id.as_str()]).unwrap();
        all.flat_map(|m| of(&m).into_iter().map(move |t| (t, m.text.clone())))
            .filter(|(t, _)| t.kind == TeamMessageKind::Failed)
            .map(|(t, text)| (t.run, text))
            .collect()
    };
    for n in 0..3 {
        restarted(&mut h).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let told = told(&h.app);
        assert_eq!(told.len(), 2, "restart {n}: {told:?}");
        for id in &ids {
            let (_, text) = told.iter().find(|(run, _)| run == id).unwrap();
            assert!(text.contains("Janus 重启了，这一轮没做完。再说一句，它就接着做。"), "{text}");
        }
        if n == 1 {
            // Looked at, its session is open, with nothing going on in it.
            h.app.holding.request_action(&ids[0], &req(json!({ "type": "open" }))).await.unwrap();
            wait_until(&h.app, &ids[0], "open", |e| {
                data_of(e, "member.status").iter().any(|d| d["note"] == "session_open")
            })
            .await;
        }
    }
    for (n, id) in ids.iter().enumerate() {
        say(&h.app, &format!("接着做\ncall send {}", json!({ "to": id, "text": "接着做" }))).await;
        let back = wait_replies(&h.app, n + 1).await;
        assert!(back[n].text.contains("接着做"), "{}", back[n].text);
    }
    restarted(&mut h).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(told(&h.app).len(), 2, "their turns were over");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Why the turns of the chats it started broke off, as the conversation has it: `n` messages, none following.
async fn wait_broke(app: &App, n: usize) -> String {
    let broke = || -> Vec<String> {
        let kind = |m: &janus_steward::store::Message| app.k.db.team_message(&m.id).unwrap().unwrap().kind;
        let all = app.k.db.messages(0).unwrap().into_iter().filter(|m| m.kind == MessageKind::Team);
        all.filter(|m| matches!(kind(m), TeamMessageKind::Failed | TeamMessageKind::OutOfQuota))
            .map(|m| m.text)
            .collect()
    };
    settle(app, Duration::from_secs(20), || broke().len() >= n).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let all = broke();
    assert_eq!(all.len(), n, "{all:?}");
    all.last().cloned().unwrap_or_default()
}

/// A turn that breaks off in what the steward handed to an Agent is told once, with why and what to do: say more,
/// put its sign-in right first, or wait for its quota. Said more, it goes on. On a stand-in it goes on by itself, and
/// a chat the person took over is theirs: nothing is told of either.
#[tokio::test(flavor = "multi_thread")]
async fn why_a_chats_turn_broke_off_is_written_back_once() {
    use janus_session::testkit::flow::{account, quota_out};
    let h = super::steward_named::notes("steward-chat-broke-off");
    account(&h, "other", "claude");
    let send = |id: &str, text: &str| {
        let line = format!("{text}\ncall send {}", json!({ "to": id, "text": text }));
        let app = h.app.clone();
        async move { say(&app, &line).await }
    };
    let away =
        |text: &str| assert!(!text.contains("任务页") && !text.contains("值班页") && !text.contains("回到"), "{text}");
    let signed_out = h.dir.join("fake/signed-out-fake");

    // How it stands on the right, as its card has it.
    let stands = async |id: &str| {
        let view = super::steward_shown::page(&h).await;
        let find = |all: Vec<Value>, key: &str| all.into_iter().find(|w| w[key] == id).unwrap()["state"].clone();
        let listed = find(view["projects"]["dispatched"].as_array().unwrap().clone(), "solo");
        let on = |m: &Value| m["dispatched"].as_array().cloned().unwrap_or_default();
        let card = find(view["messages"].as_array().unwrap().iter().flat_map(on).collect(), "id");
        assert_eq!(listed, card["text"], "one name on both sides");
        assert_ne!(listed, "已结束");
    };

    // In the project and in none, its Agent failing at the first turn.
    say(&h.app, &format!("call dispatch {}", json!({ "project": "笔记", "to": "Fake", "goal": "理一理 [fail]" })))
        .await;
    let text = wait_broke(&h.app, 1).await;
    assert!(text.contains("Model is unavailable") && text.contains("再发一条消息会重新打开会话"), "{text}");
    away(&text);
    let named = super::steward_named::last(&h);
    stands(&named).await;
    say(&h.app, &format!("call dispatch {}", json!({ "to": "Fake", "goal": "查白屏 [fail]" }))).await;
    say(&h.app, "派1").await;
    wait_broke(&h.app, 2).await;
    let loose = super::steward_named::last(&h);
    assert_ne!(named, loose);
    assert!(replies(&h.app).is_empty(), "a turn that failed did not end: {:?}", replies(&h.app));
    send(&named, "接着做").await;
    wait_replies(&h.app, 1).await;

    // Its sign-in expired: that comes first.
    std::fs::write(&signed_out, "").unwrap();
    send(&named, "再查查").await;
    let text = wait_broke(&h.app, 3).await;
    assert!(text.contains("Fake 没有登录，或凭据失效了") && text.contains("重新登录"), "{text}");
    assert!(text.contains("处理好以后再说一句，它就接着做"), "{text}");
    away(&text);
    // Its Agent is known to be signed out, which this says already.
    h.app.steward.steward_tick().await.unwrap();
    h.app.steward.steward_tick().await.unwrap();
    let twice = h.app.k.db.messages(0).unwrap().into_iter().find(|m| m.kind == MessageKind::Trouble);
    assert!(twice.is_none(), "{twice:?}");
    std::fs::remove_file(&signed_out).unwrap();
    send(&named, "登录好了").await;
    wait_replies(&h.app, 2).await;

    // Out of quota: one message, not a failure beside it.
    quota_out(&h, "fake", true);
    send(&named, "还有别的吗").await;
    let text = wait_broke(&h.app, 4).await;
    assert!(
        text.contains(" · 额度用完了 · ")
            && text.contains("Fake 的额度用完了")
            && text.contains("额度恢复后再说一句，它就接着做"),
        "{text}"
    );
    away(&text);
    stands(&named).await;
    quota_out(&h, "fake", false);
    send(&named, "额度有了").await;
    wait_replies(&h.app, 3).await;

    // On a stand-in it goes on by itself.
    h.app.agents.stand_in("fake", "other").unwrap();
    quota_out(&h, "fake", true);
    send(&named, "换一个也行").await;
    wait_replies(&h.app, 4).await;
    wait_broke(&h.app, 4).await;
    quota_out(&h, "fake", false);

    // Written once, also when the logs are looked over again; the other the person took over.
    h.app.steward.catch_up_team_messages(0).unwrap();
    let mine = json!({ "type": "message", "member": "lead", "text": "我自己来 [fail]" });
    h.app.holding.request_action(&loose, &req(mine)).await.unwrap();
    wait_until(&h.app, &loose, "it fails for the person", |e| data_of(e, "run.failed").len() == 2).await;
    wait_broke(&h.app, 4).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Stopped by the steward, what an Agent had said so far is no reply: the steward's own answer says that it stopped.
/// What it says when it goes on is one, also of words that waited behind the turn; and stopped by the person there,
/// it is told as before.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_said_before_the_steward_stopped_it_is_no_reply() {
    let h = super::steward_named::notes("steward-chat-stopped");
    let tell = async |id: &str, text: &str| {
        super::steward_named::ask(&h, text, "send", json!({ "to": id, "text": text })).await;
    };
    let said = |e: &[Event]| data_of(e, "member.message").len();
    let over = |e: &[Event]| data_of(e, "member.status").iter().filter(|d| d["note"] == "turn_over").count();
    super::steward_named::ask(
        &h,
        "让 Fake 升级依赖",
        "dispatch",
        json!({ "project": "笔记", "to": "Fake", "goal": "升级依赖 [work]" }),
    )
    .await;
    let id = super::steward_named::last(&h);
    wait_until(&h.app, &id, "it said something", |e| said(e) > 0).await;
    super::steward_named::ask(&h, "先停", "stop", json!({ "id": id, "reason": "不需要了" })).await;
    wait_until(&h.app, &id, "stopped", |e| over(e) == 1).await;
    h.app.steward.catch_up_team_messages(0).unwrap();
    assert!(replies(&h.app).is_empty(), "{:?}", replies(&h.app));

    // More has it go on, and that is told.
    tell(&id, "接着做").await;
    let got = wait_replies(&h.app, 1).await;
    assert!(got[0].text.contains("接着做"), "{got:?}");

    // What waited behind the turn stopped is the next one.
    tell(&id, "再升一个 [slow]").await;
    wait_until(&h.app, &id, "at work", |e| {
        data_of(e, "session.prompt").iter().any(|d| d["prompt"].as_str().is_some_and(|p| p.contains("[slow]")))
    })
    .await;
    tell(&id, "顺便看看日志").await;
    super::steward_named::ask(&h, "先停", "stop", json!({ "id": id })).await;
    let got = wait_replies(&h.app, 2).await;
    assert!(got[1].text.contains("顺便看看日志"), "{got:?}");

    // The person stops it on its page.
    let before = said(&events(&h.app, &id));
    tell(&id, "再来一遍 [work]").await;
    wait_until(&h.app, &id, "it said something", |e| said(e) > before).await;
    act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
    wait_replies(&h.app, 3).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What a chat said is drawn as the Markdown it is; of several told in one message, which is plain words, the marks go.
#[tokio::test(flavor = "multi_thread")]
async fn a_chats_reply_is_told_as_markdown() {
    let h = super::steward_named::notes("steward-chat-markdown");
    let ask = json!({ "project": "笔记", "to": "Fake", "goal": "看看打印预览" });
    super::steward_named::ask(&h, "让 Fake 看看", "dispatch", ask).await;
    let id = super::steward_named::last(&h);
    wait_replies(&h.app, 1).await;
    let text = "写好\n\n## 打印预览做好了\n\n- **openpyxl** 读 `src/**/*.xlsx`";
    super::steward_named::ask(&h, "再写", "send", json!({ "to": id, "text": text })).await;
    let got = wait_replies(&h.app, 2).await;
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let card = view["messages"].as_array().unwrap().iter().find(|m| m["id"] == got[1].id.as_str()).unwrap();
    assert_eq!(card["parts"]["markdown"], true, "{card}");
    assert!(card["parts"]["words"].as_str().unwrap().contains("\n\n## 打印预览做好了\n\n- **openpyxl**"), "{card}");

    // Both went by unseen, and are told in one.
    let conn = h.app.k.db.conn();
    conn.execute_batch("DELETE FROM steward_messages; DELETE FROM steward_team_messages;").unwrap();
    drop(conn);
    h.app.steward.catch_up_team_messages(0).unwrap();
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let told = view["messages"].as_array().unwrap().iter().find(|m| m["kind"] == "team").unwrap();
    let words = told["parts"]["words"].as_str().unwrap();
    assert!(words.contains("\n\n打印预览做好了\n\n- openpyxl 读 src/**/*.xlsx"), "{told}");
    assert!(!told["parts"]["markdown"].as_bool().unwrap_or_default(), "{told}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The project hub goes over what came of the work it handed out when Janus restarts: it goes on by itself, so the
/// steward's conversation says nothing of the restart, only what it says then. Cut off again before it is
/// through, or its session not opening, it waits for the person, who is told once.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_the_project_hub_goes_on_after_is_no_failure() {
    let mut h = super::steward_named::notes("steward-chat-goes-on");
    h.app.solos.follow_dispatched();
    let content = json!({ "chats": [
        { "when": "（Janus 送来的", "hold": "gone-over", "say": "核对过了" },
        { "when": "[Janus] 你上一轮没做完就停了", "hold": "went-on", "say": "接着核对完了" },
    ] });
    std::fs::write(h.dir.join("fake/content.json"), content.to_string()).unwrap();
    say(&h.app, &format!("理一理\ncall dispatch {}", json!({ "project": "笔记", "goal": "理一理" }))).await;
    let desk = super::steward_named::last(&h);
    let first = wait_replies(&h.app, 1).await;
    assert!(first[0].text.contains("项目的主控"), "{}", first[0].text);
    let broke = |app: &App| -> Vec<String> {
        let kind = |m: &janus_steward::store::Message| app.k.db.team_message(&m.id).unwrap().unwrap().kind;
        let all = app.k.db.messages(0).unwrap().into_iter().filter(|m| m.kind == MessageKind::Team);
        all.filter(|m| kind(m) == TeamMessageKind::Failed).map(|m| m.text).collect()
    };
    let prompts = |app: &App| data_of(&events(app, &desk), "session.prompt").len();

    // One piece of work, whose result it is in the middle of when Janus restarts.
    let hand_out = async |app: &Arc<App>| {
        let had = prompts(app);
        let (told, err) = tool(app, &desk, "lead", "dispatch", json!({ "goal": "写说明", "to": "fake" })).await;
        assert!(!err, "{told}");
        wait_until(app, &desk, "it goes over what came back", |_| prompts(app) > had).await;
    };
    hand_out(&h.app).await;
    let had = prompts(&h.app);
    restarted(&mut h).await;
    h.app.solos.follow_dispatched();
    wait_until(&h.app, &desk, "it goes on by itself", |_| prompts(&h.app) > had).await;
    let evs = events(&h.app, &desk);
    for (kind, field) in [("user.message", "text"), ("session.prompt", "prompt")] {
        let told = data_of(&evs, kind).pop().unwrap()[field].as_str().unwrap().to_string();
        assert!(told.contains("因为 Janus 重启了") && !told.contains("额度"), "{told}");
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(broke(&h.app).is_empty(), "{:?}", broke(&h.app));

    // Cut off again there, nothing takes it further.
    restarted(&mut h).await;
    h.app.solos.follow_dispatched();
    settle(&h.app, Duration::from_secs(20), || broke(&h.app).len() == 1).await;
    let told = broke(&h.app);
    assert!(told.len() == 1 && told[0].contains("Janus 重启了，这一轮没做完"), "{told:?}");
    std::fs::write(h.dir.join("fake/went-on"), "").unwrap();
    std::fs::write(h.dir.join("fake/gone-over"), "").unwrap();
    say(&h.app, &format!("接着做\ncall send {}", json!({ "to": desk, "text": "接着做" }))).await;
    wait_replies(&h.app, 2).await;

    // Going on by itself, its session does not open: that is told.
    let _ = std::fs::remove_file(h.dir.join("fake/gone-over"));
    hand_out(&h.app).await;
    for file in ["fail-load", "new-fail"] {
        std::fs::write(h.dir.join("fake").join(file), "").unwrap();
    }
    restarted(&mut h).await;
    h.app.solos.follow_dispatched();
    settle(&h.app, Duration::from_secs(20), || broke(&h.app).len() == 2).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let told = broke(&h.app);
    assert!(told.len() == 2 && told[1].contains("没有登录，或凭据失效了"), "{told:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The project hub is in the middle of a turn, what came of a piece of work waiting behind it, when Janus restarts. It
/// goes on with the results, the one it was going over too. What it was doing for the person waits for them, and
/// the steward's conversation says so, once.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_drops_nothing_the_project_hub_was_doing() {
    for (name, waits) in [("steward-chat-cut-asked", true), ("steward-chat-cut-back", false)] {
        let mut h = super::steward_named::notes(name);
        h.app.solos.follow_dispatched();
        let content = json!({ "chats": [
            { "when": "[Janus] 你上一轮没做完就停了", "say": "回复：都核对完了" },
            { "when": "接着改", "say": "回复：页脚改好了" },
            { "when": "「写甲」", "hold": "never", "say": "回复：甲核对过了" },
            { "when": "改页脚", "hold": "never", "say": "回复：页脚改好了" },
            { "when": "「写乙」", "say": "回复：乙核对过了" },
        ] });
        std::fs::write(h.dir.join("fake/content.json"), content.to_string()).unwrap();
        say(&h.app, &format!("理一理\ncall dispatch {}", json!({ "project": "笔记", "goal": "理一理" }))).await;
        let desk = super::steward_named::last(&h);
        wait_replies(&h.app, 1).await;
        let hand_out = async |goal: &str| {
            let (told, err) = tool(&h.app, &desk, "lead", "dispatch", json!({ "goal": goal, "to": "fake" })).await;
            assert!(!err, "{told}");
        };
        let prompted = |app: &App, words: &str| {
            data_of(&events(app, &desk), "session.prompt").iter().any(|d| d["prompt"].as_str().unwrap().contains(words))
        };
        if waits {
            say(&h.app, &format!("改页脚\ncall send {}", json!({ "to": desk, "text": "改页脚" }))).await;
            wait_until(&h.app, &desk, "at the footer", |_| prompted(&h.app, "改页脚")).await;
        } else {
            hand_out("写甲").await;
            wait_until(&h.app, &desk, "it goes over the first", |_| prompted(&h.app, "「写甲」")).await;
        }
        hand_out("写乙").await;
        wait_until(&h.app, &desk, "the second waits behind it", |e| {
            data_of(e, "message.routed").iter().any(|d| d["delivery"] == "queued")
        })
        .await;

        restarted(&mut h).await;
        h.app.solos.follow_dispatched();
        wait_until(&h.app, &desk, "it reads of the second", |_| prompted(&h.app, "「写乙」")).await;
        if waits {
            assert!(wait_broke(&h.app, 1).await.contains("Janus 重启了，这一轮没做完。再说一句，它就接着做。"));
            say(&h.app, &format!("接着改\ncall send {}", json!({ "to": desk, "text": "接着改" }))).await;
            wait_until(&h.app, &desk, "the footer", |e| replied(e, "页脚改好了")).await;
        } else {
            wait_until(&h.app, &desk, "it goes on with the first", |_| prompted(&h.app, "因为 Janus 重启了")).await;
            wait_until(&h.app, &desk, "both", |e| replied(e, "都核对完了")).await;
        }
        settle(&h.app, Duration::from_secs(10), || {
            h.app.solos.solo(&desk).is_some_and(|s| s.hub.st.lock().unwrap().main.idle_since().is_some())
        })
        .await;
        restarted(&mut h).await;
        h.app.solos.follow_dispatched();
        wait_broke(&h.app, usize::from(waits)).await;
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// Janus stops at once and starts again, the steward's conversation listening.
async fn restarted(h: &mut Harness) {
    stop(&h.app).await;
    h.app = served_app(&h.dir, |_| {});
    h.app.recover().unwrap();
    janus_steward::testkit::stand_in_sidecar(&h.app.steward);
    h.app.steward.watch_team_messages();
}
