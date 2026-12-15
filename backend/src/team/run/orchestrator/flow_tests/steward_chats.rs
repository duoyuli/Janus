//! The steward handing the person's asks off to a chat (docs/domains/20261206-steward_teams.md#chats):
//! drafted with who it is with and where it works, sent on the person's go as the first message of
//! a chat the steward started; what each turn said written back into the steward's conversation by
//! Janus, until the person speaks in the chat and takes it over. The steward is the stand-in
//! sidecar (testdata/fake_pi.py), which calls the tools its prompt names (`call <tool> <args>`).

use super::chats::replied;
use super::steward::{say, steward};
use super::*;
use crate::engine::record::status::RunOrigin;
use crate::engine::record::{RecordKind, SoloKind};
use crate::steward::DraftSend;
use crate::steward::store::MessageKind;
use crate::steward::store::teams::TeamMessageKind;

/// The steward's notes of what a chat it started said, oldest first.
fn replies(app: &App) -> Vec<crate::steward::store::Message> {
    app.db
        .messages(0)
        .unwrap()
        .into_iter()
        .filter(|m| m.kind == MessageKind::Team)
        .filter(|m| app.db.team_message(&m.id).unwrap().is_some_and(|t| t.kind == TeamMessageKind::Replied))
        .collect()
}

async fn wait_replies(app: &App, n: usize) -> Vec<crate::steward::store::Message> {
    for _ in 0..100 {
        let got = replies(app);
        if got.len() >= n {
            return got;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("not {n} replies noted: {:?}", app.db.messages(0).unwrap());
}

/// The chats the steward started, newest first.
fn chats(app: &App) -> Vec<crate::store::db::RecordRow> {
    app.db.records(RecordKind::Solo(SoloKind::Chat)).unwrap()
}

/// With no team open to it, the steward drafts a chat with the employee it names in a directory of
/// the chat's own; sent, the chat is the steward's (marked so in the list), opens with the goal
/// and the person's words, and each turn's last words come back numbered as Janus writes them, with
/// the chat to open. Its words passed on are not the person's; once the person speaks in the chat
/// themselves, it is theirs and nothing more comes back. A chat is not undone.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_the_steward_starts_talks_back_until_the_person_takes_it_over() {
    let h = harness("steward-chat", &[("lead", false), ("m1", true)], json!({}));
    steward(&h, "off");
    let ask = json!({ "goal": "调研 Safari 白屏的成因", "employee": "m1", "context": "用户上周提过这个" });
    let answer = say(&h.app, &format!("查查白屏\ncall dispatch {ask}")).await;
    assert!(answer.contains("和 m1 开一个对话") && answer.contains("草稿 1"), "{answer}");
    let view = h.app.steward_view(crate::base::lang::Lang::Zh, None).unwrap();
    let draft = &view["teams"]["drafts"][0];
    assert_eq!(draft["target"], "chat");
    assert_eq!(draft["to"], "和 m1 的对话");
    assert_eq!(draft["chat"]["employee"], "m1");
    assert_eq!(draft["chat"]["project"], "", "a directory of its own");
    assert!(chats(&h.app).is_empty(), "nothing starts before the person says so");

    let went = say(&h.app, "派1").await;
    assert!(went.starts_with("已派出草稿 1：开了和 m1 的对话"), "{went}");
    let chat = chats(&h.app).into_iter().next().expect("a chat started");
    assert_eq!(chat.origin, RunOrigin::Steward, "the list marks it the steward's");
    let id = chat.id.clone();
    wait_until(&h.app, &id, "the chat's first reply", |e| replied(e, "调研 Safari 白屏的成因")).await;
    let first = events(&h.app, &id).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    assert!(first.text.contains("用户的原话") && first.text.contains("「查查白屏"), "{}", first.text);

    let noted = wait_replies(&h.app, 1).await;
    assert!(noted[0].text.starts_with("和 m1 的对话 · 回复 · "), "{}", noted[0].text);
    assert!(noted[0].text.contains("回复：") && noted[0].text.contains("全文在 Mac 上的对话里"), "{}", noted[0].text);
    let view = h.app.steward_view(crate::base::lang::Lang::Zh, None).unwrap();
    let card = view["messages"].as_array().unwrap().iter().find(|m| m["id"] == noted[0].id.as_str()).unwrap();
    assert_eq!(card["parts"]["solo"], id.as_str(), "{card}");
    assert_eq!(card["parts"]["open"], "打开对话");
    assert!(card["parts"]["run"].is_null(), "{card}");
    assert_eq!(view["teams"]["dispatched"][0]["solo"], id.as_str());

    // Its words go into the chat, and are not the person taking it over.
    let tell = json!({ "run": id, "text": "顺便看看 iOS 上的情况" });
    let told = say(&h.app, &format!("还有 iOS\ncall tell_run {tell}")).await;
    assert!(told.starts_with("已转给和 m1 的对话"), "{told}");
    wait_replies(&h.app, 2).await;
    let status = say(&h.app, &format!("call run_status {}", json!({ "run": id }))).await;
    assert!(status.contains("最后说的：") && !status.contains("接手"), "{status}");

    // The person speaks in the chat: theirs from now on.
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "我自己来" }));
    wait_until(&h.app, &id, "the person's turn", |e| replied(e, "我自己来")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(replies(&h.app).len(), 2, "nothing comes back once the person took it over");
    let status = say(&h.app, &format!("call run_status {}", json!({ "run": id }))).await;
    assert!(status.contains("用户已经在对话里接手"), "{status}");

    // Sending it is not undone: the chat is the person's to close.
    let sent = h
        .app
        .db
        .activity(50)
        .unwrap()
        .into_iter()
        .find(|a| matches!(a.data, crate::steward::store::activity::ActivityData::Dispatched(_)))
        .unwrap();
    assert!(h.app.undo_steward(&sent.id).await.unwrap_err().to_string().contains("对话不能撤销"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat the steward drafts works only where it may name: a directory of its own, a project the
/// person chatted in, or the folder of a team open to it; any other folder is the person's to pick
/// on the draft, and the chat then works there. With no one named, it is with the Agent the person
/// chatted with last. A team's draft takes no folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_works_only_where_the_steward_may_name_or_the_person_picks() {
    let h = harness("steward-chat-place", &[("lead", false), ("m1", true)], json!({}));
    steward(&h, "ask");
    let elsewhere = h.dir.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let ask = json!({ "goal": "整理日志", "project": elsewhere });
    let answer = say(&h.app, &format!("整理日志\ncall dispatch {ask}")).await;
    assert!(answer.contains("不能让对话在这个文件夹里做"), "{answer}");
    assert!(h.app.db.drafts().unwrap().is_empty(), "nothing drafted");

    // The team's folder, by its name; with the Agent itself, as no chat named another.
    let ask = json!({ "goal": "整理日志", "project": "ws" });
    let answer = say(&h.app, &format!("整理日志\ncall dispatch {ask}")).await;
    assert!(answer.contains("和 Fake 开一个对话，在「ws」里做"), "{answer}");
    let view = h.app.steward_view(crate::base::lang::Lang::Zh, None).unwrap();
    let projects = view["teams"]["projects"].to_string();
    assert!(projects.contains("\"name\":\"ws\""), "{projects}");
    let team = h.app.team("ws").unwrap();
    let ask = json!({ "team": "ws", "goal": "修好白屏" });
    say(&h.app, &format!("修白屏\ncall dispatch {ask}")).await;

    let drafts = h.app.db.drafts().unwrap();
    let (chat, team_draft) = (&drafts[0], &drafts[1]);
    let to_elsewhere = DraftSend { project: Some(elsewhere.display().to_string()), ..DraftSend::default() };
    let refused = h.app.send_steward_draft(&team_draft.id, to_elsewhere).unwrap_err();
    assert!(refused.to_string().contains("团队"), "{refused}");

    // The person picks another folder and an employee on the draft.
    let picked = DraftSend {
        project: Some(elsewhere.display().to_string()),
        employee: Some("m1".into()),
        ..DraftSend::default()
    };
    h.app.send_steward_draft(&chat.id, picked).unwrap();
    let row = chats(&h.app).into_iter().next().expect("a chat started");
    assert_eq!(row.workdir, elsewhere.canonicalize().unwrap().display().to_string(), "where the person picked");
    let snapshot = serde_json::to_value(&row).unwrap()["snapshot"].clone();
    assert_eq!(snapshot["members"][0]["employee"], "m1", "{snapshot}");
    assert_ne!(team.path, row.workdir);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A draft is claimed under the id its chat will have: when the chat started but the draft could
/// not be written down as sent, it is not a draft again, and the minute's check finds the chat by
/// that id and marks the draft sent, never starting a second.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_started_for_a_draft_is_never_started_again() {
    use crate::steward::store::teams::DispatchState;
    let h = harness("steward-chat-once", &[("lead", false), ("m1", true)], json!({}));
    steward(&h, "off");
    let ask = json!({ "goal": "整理发布说明", "employee": "m1" });
    say(&h.app, &format!("整理\ncall dispatch {ask}")).await;
    let draft = h.app.db.drafts().unwrap()[0].id.clone();
    h.app
        .db
        .exec_for_test(
            "CREATE TRIGGER no_went BEFORE UPDATE OF state ON steward_dispatches WHEN NEW.state = 'dispatched'
             BEGIN SELECT RAISE(ABORT, 'disk full'); END",
        )
        .unwrap();
    assert!(h.app.send_steward_draft(&draft, DraftSend::default()).is_err(), "not written down as sent");
    let started = chats(&h.app);
    assert_eq!(started.len(), 1, "the chat started");
    let d = h.app.db.dispatch(&draft).unwrap().unwrap();
    assert_eq!((d.state, d.run.as_deref()), (DispatchState::Sending, Some(started[0].id.as_str())));
    assert!(h.app.db.drafts().unwrap().is_empty(), "not a draft to send again");
    assert!(h.app.send_steward_draft(&draft, DraftSend::default()).is_err());
    h.app.db.exec_for_test("DROP TRIGGER no_went").unwrap();

    h.app.settle_sending_drafts().unwrap();
    let d = h.app.db.dispatch(&draft).unwrap().unwrap();
    assert_eq!((d.state, d.run.as_deref()), (DispatchState::Dispatched, Some(started[0].id.as_str())));
    assert!(h.app.send_steward_draft(&draft, DraftSend::default()).is_err());
    assert_eq!(chats(&h.app).len(), 1, "one chat");
    let _ = std::fs::remove_dir_all(&h.dir);
}
