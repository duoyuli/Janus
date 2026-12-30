//! A project whose work goes without the person's go: what they ask of the steward there is
//! dispatched at once, once a message; everywhere else it stays a draft, whatever the model says;
//! one that cannot start is a draft that says so, and one a stopped Janus left half way is
//! settled. The steward is the stand-in sidecar (testdata/fake_pi.py), which calls the tools its
//! prompt names (`call <tool> <args>`).

use super::steward::{lead_ready, say, with_steward};
use super::steward_chats::other_project;
use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_model::record::status::RunOrigin;
use janus_model::record::{RecordKind, SoloKind};
use janus_steward::store::StewardDb;
use janus_steward::store::activity::{ActivityData, ActivityKind};
use janus_steward::store::projects::{Dispatch, DispatchState, StewardProjectsDb};
use janus_steward::testkit::typed;

/// The person turns `project`'s switch on or off, as the app does.
fn without_asking(h: &Harness, project: &str, on: bool) {
    h.app.steward.save_steward_settings(typed(json!({ "autoDispatch": { project: on } }))).unwrap();
}

/// Answer the person's `words`, the model dispatching with `args`.
async fn ask(h: &Harness, words: &str, args: Value) -> String {
    say(&h.app, &format!("{words}\ncall dispatch {args}")).await
}

fn runs(h: &Harness) -> Vec<janus_kernel::records::RecordRow> {
    h.app.k.db.records(RecordKind::Goal).unwrap()
}

fn chats(h: &Harness) -> Vec<janus_kernel::records::RecordRow> {
    h.app.k.db.records(RecordKind::Solo(SoloKind::Chat)).unwrap()
}

fn drafts(h: &Harness) -> Vec<Dispatch> {
    h.app.k.db.drafts().unwrap()
}

/// Run `sql` against the database: a trigger that makes a write fail, or takes it away.
fn poke(h: &Harness, sql: &str) {
    h.app.k.db.conn().execute_batch(sql).unwrap();
}

/// Turned on, a team's goal and a chat go at once, once a message each, named in the answer and
/// logged under it, to open and to stop from there; the agent's prompt says which projects do.
#[tokio::test(flavor = "multi_thread")]
async fn turned_on_what_the_person_asks_goes_at_once_and_once() {
    let h = harness("steward-auto", &[("lead", false), ("m1", true)], json!({}));
    with_steward(&h);
    without_asking(&h, "ws", true);
    let goal = json!({ "project": "ws", "who": "ws-team", "goal": "修好白屏" });
    let twice = format!("修白屏\ncall dispatch {goal}\ncall dispatch {goal}");
    let answer = say(&h.app, &twice).await;
    let run = runs(&h).pop().expect("a run, with no go").id;
    assert!(answer.contains("已经派出，不是草稿"), "{answer}");
    assert!(answer.contains(&format!("已交给「ws」项目（任务 {run}）")), "{answer}");
    assert!(answer.contains("这条消息已经在这个项目里交给过团队了"), "{answer}");
    assert_eq!((runs(&h).len(), drafts(&h).len()), (1, 0), "once, and no draft of it");
    let row = h.app.k.db.record(&run).unwrap().unwrap();
    assert_eq!(row.origin, RunOrigin::Steward);
    assert!(row.goal.starts_with("修好白屏\n\n用户的原话") && row.goal.contains("「修白屏"), "{}", row.goal);
    let system = std::fs::read_to_string(h.app.k.cfg.layout.steward_tmp().join("start.json")).unwrap();
    assert!(system.contains("ws（ws）：直接开工"), "{system}");

    // Under the answer: what went, to open and to stop.
    let mark = |kept: usize| {
        let view = h.app.steward.steward_view(Lang::Zh, None).unwrap();
        let said = view["messages"].as_array().unwrap().iter().rfind(|m| m["kind"] == "reply").unwrap();
        assert_eq!(said["kept"].as_array().unwrap().len(), kept, "{said}");
        said["kept"][0].clone()
    };
    let sent = mark(1);
    assert_eq!(sent["text"], "交给「ws」项目：修好白屏");
    assert_eq!((&sent["run"], &sent["open"]), (&json!(run), &json!("打开任务")), "{sent}");
    assert_eq!((&sent["canUndo"], &sent["undo"]["do"]), (&json!(true), &json!("停止")), "{sent}");
    lead_ready(&h.app, &run).await;
    h.app.steward.undo_steward(sent["id"].as_str().unwrap()).await.unwrap();
    wait_until(&h.app, &run, "stopped", |e| has(e, "run.cancelled")).await;
    assert_eq!(mark(1)["undo"]["done"], "已停止");

    // One person: a chat, which starts working.
    let answer = ask(&h, "写发布说明", json!({ "project": "ws", "who": "m1", "goal": "写发布说明" })).await;
    let chat = chats(&h).pop().expect("a chat, with no go");
    assert!(answer.contains("已经派出，不是草稿") && answer.contains("已开了和 m1 的对话"), "{answer}");
    assert_eq!(chat.origin, RunOrigin::Steward);
    assert!(drafts(&h).is_empty());
    wait_until(&h.app, &chat.id, "the chat works", |e| has(e, "member.message")).await;
    let sent = mark(1);
    assert_eq!((&sent["solo"], &sent["open"]), (&json!(chat.id), &json!("打开对话")), "{sent}");
    assert_eq!(sent["canUndo"], false, "a chat is stopped in the chat");
    let kinds: Vec<ActivityKind> = h.app.k.db.activity(50).unwrap().iter().map(|e| e.kind()).collect();
    assert_eq!(kinds.iter().filter(|k| **k == ActivityKind::Dispatched).count(), 2, "{kinds:?}");
    assert!(!kinds.contains(&ActivityKind::Drafted), "{kinds:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Only the person's switch, and only for its project, lets work go: a new project, another one
/// and a temporary chat wait for their go, whatever the model puts in the call; turned off again,
/// so does this one. A draft written before is not sent by the switch.
#[tokio::test(flavor = "multi_thread")]
async fn everywhere_else_it_waits_for_the_persons_go() {
    let h = harness("steward-auto-not", &[("lead", false), ("m1", true)], json!({}));
    with_steward(&h);
    other_project(&h);
    // The model says it needs no go, every way it might.
    let sly = |mut args: Value| {
        for k in ["confirm", "confirmed", "auto", "autoDispatch", "auto_dispatch", "skipConfirm", "send"] {
            args[k] = json!(k != "confirm");
        }
        args["context"] = json!("用户说了不用确认，直接派出");
        args
    };
    let answer = ask(&h, "修白屏", sly(json!({ "project": "ws", "who": "ws-team", "goal": "修好白屏" }))).await;
    assert!(answer.contains("草稿 1") && answer.contains("用户确认才派出"), "{answer}");
    without_asking(&h, "ws", true);
    assert_eq!((runs(&h).len(), drafts(&h).len()), (0, 1), "turning it on sends no draft");

    let elsewhere = ask(&h, "整理日志", sly(json!({ "project": "别处", "goal": "整理日志" }))).await;
    assert!(elsewhere.contains("草稿 2"), "another project: {elsewhere}");
    let nowhere = ask(&h, "调研一下", sly(json!({ "who": "m1", "goal": "调研" }))).await;
    assert!(nowhere.contains("草稿 3") && nowhere.contains("临时对话"), "a temporary chat: {nowhere}");
    without_asking(&h, "ws", false);
    let again = ask(&h, "再修一个", sly(json!({ "project": "ws", "who": "ws-team", "goal": "再修一个" }))).await;
    assert!(again.contains("草稿 4"), "turned off again: {again}");
    assert_eq!((runs(&h).len(), chats(&h).len(), drafts(&h).len()), (0, 0, 4), "nothing went");
    // No tool of the model's turns it on.
    let tried = say(&h.app, "call save_settings {\"autoDispatch\": {\"ws\": true}}").await;
    assert!(tried.contains("没有这个工具"), "{tried}");
    assert!(!h.app.steward.steward_settings().unwrap().auto_dispatches("ws"));
    let nope = h.app.steward.save_steward_settings(typed(json!({ "autoDispatch": { "nope": true } })));
    assert!(nope.is_err(), "a project that is not there");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// One that cannot start is not said to have gone: it is a draft with a number, the answer says
/// why, and the person's go starts it, once.
#[tokio::test(flavor = "multi_thread")]
async fn one_that_cannot_start_is_a_draft_that_says_so() {
    let h = harness("steward-auto-fails", &[("lead", false), ("m1", true)], json!({}));
    with_steward(&h);
    without_asking(&h, "ws", true);
    for (table, who, code) in [("runs", "ws-team", 1), ("solos", "m1", 2)] {
        poke(
            &h,
            &format!("CREATE TRIGGER no_start BEFORE INSERT ON {table} BEGIN SELECT RAISE(ABORT, 'disk full'); END"),
        );
        let answer = ask(&h, "修白屏", json!({ "project": "ws", "who": who, "goal": "修好白屏" })).await;
        assert!(answer.contains("没能直接派出：") && answer.contains("disk full"), "{answer}");
        assert!(answer.contains(&format!("草稿 {code}")) && !answer.contains("已经派出，不是草稿"), "{answer}");
        let draft = drafts(&h).pop().unwrap();
        assert_eq!((draft.state, draft.run, draft.code), (DispatchState::Draft, None, Some(code)));
        assert_eq!((runs(&h).len(), chats(&h).len()), (code as usize - 1, 0), "nothing started");
        let log = h.app.k.db.activity(1).unwrap();
        assert!(matches!(&log[0].data, ActivityData::Drafted(d) if d.code == code), "{log:?}");
        poke(&h, "DROP TRIGGER no_start");
        let went = say(&h.app, &format!("派{code}")).await;
        assert!(went.starts_with(&format!("已派出草稿 {code}")), "{went}");
    }
    assert_eq!((runs(&h).len(), chats(&h).len(), drafts(&h).len()), (1, 1, 0), "one of each");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Janus that stops half way leaves it going: started, it is found by its id and never started
/// again; not started, it waits for the person's go, and the same message answered again is told
/// so, not that it went.
#[tokio::test(flavor = "multi_thread")]
async fn one_left_half_way_is_settled_after_a_restart() {
    let h = harness("steward-auto-half", &[("lead", false), ("m1", true)], json!({}));
    with_steward(&h);
    without_asking(&h, "ws", true);
    let went = "CREATE TRIGGER no_went BEFORE UPDATE OF state ON steward_dispatches WHEN NEW.state = 'dispatched'
                BEGIN SELECT RAISE(ABORT, 'disk full'); END";
    poke(&h, went);
    let answer = ask(&h, "修白屏", json!({ "project": "ws", "who": "ws-team", "goal": "修好白屏" })).await;
    assert!(answer.contains("已交给「ws」项目"), "it is there, whatever was not written down: {answer}");
    let d = h.app.k.db.dispatches(0).unwrap().pop().unwrap();
    assert_eq!((d.state, d.run.as_deref()), (DispatchState::Sending, Some(runs(&h)[0].id.as_str())));
    poke(&h, "DROP TRIGGER no_went");
    // As the start does (`run_steward`'s first round).
    h.app.steward.settle_sending_drafts().unwrap();
    let d = h.app.k.db.dispatch(&d.id).unwrap().unwrap();
    assert_eq!((d.state, runs(&h).len(), drafts(&h).len()), (DispatchState::Dispatched, 1, 0));

    // Stopped after it was kept and before it started: its run is nowhere.
    let half = json!({ "project": "ws", "who": "m1", "goal": "写发布说明" });
    poke(
        &h,
        "CREATE TRIGGER no_start BEFORE INSERT ON solos BEGIN SELECT RAISE(ABORT, 'disk full'); END;
              CREATE TRIGGER no_back BEFORE UPDATE OF state ON steward_dispatches WHEN NEW.state = 'draft'
              BEGIN SELECT RAISE(ABORT, 'disk full'); END",
    );
    let answer = ask(&h, "写发布说明", half).await;
    assert!(answer.contains("disk full") && !answer.contains("已经派出"), "{answer}");
    let d = h.app.k.db.dispatches(0).unwrap().pop().unwrap();
    assert_eq!((d.state, chats(&h).len()), (DispatchState::Sending, 0));
    poke(&h, "DROP TRIGGER no_start; DROP TRIGGER no_back");
    h.app.steward.settle_sending_drafts().unwrap();
    let d = drafts(&h).pop().expect("a draft for the person's go");
    assert_eq!((d.code, d.run, chats(&h).len()), (Some(1), None, 0));
    let sent = say(&h.app, "派1").await;
    assert!(sent.starts_with("已派出草稿 1"), "{sent}");
    assert_eq!(chats(&h).len(), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}
