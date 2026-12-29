//! A consolidation that kept the person's corrections as preferences or ways of working leaves one
//! follow-up, suggested to the recruiter, whose goal has the memories, the person's words and to
//! whom, and the runs they were said in; one that kept none, or was undone, leaves none.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::RecordKind;
use janus_solos::testkit::{remember, write_memory};
use janus_steward::store::projects::DispatchTarget;
use janus_steward::store::wiki::WikiDb;
use janus_steward::store::wiki::{NotedBy, Sent};

/// A delivered goal run of project `ws` whose members are 李雷 (the lead, `lead`) and 马化腾 (`m1`),
/// in which checks failed at length, then the person said things to both and turned down a
/// request of 马化腾's.
fn delivered_with_words(h: &Harness, id: &str) {
    let member = |key: &str, name: &str| {
        let employee = h.app.library.employee(key).unwrap();
        let mut m = serde_json::to_value(h.app.solos.single_member(&employee).unwrap()).unwrap();
        m["id"] = json!(key);
        m["name"] = json!(name);
        m
    };
    let config =
        json!({ "project": { "id": "ws", "name": "ws" }, "members": [member("lead", "李雷"), member("m1", "马化腾")] });
    h.app.k.db.insert_record(id, RecordKind::Goal, "改版首页", "/tmp", &config, now_ms() - 1000).unwrap();
    h.app.sessions.record(id, ev(EventKind::RunDelivered, Actor::Janus, "交付")).unwrap();
    h.app.k.db.set_run_status(id, RecordStatus::Delivered).unwrap();
    // More than all that is said in a run is given: the person's words are picked out first.
    for _ in 0..6 {
        let failure = "cargo test 失败：".to_string() + &"x".repeat(400);
        let e = ev(EventKind::AttemptFailed, Actor::Janus, "核对没通过").data(json!({ "failures": [failure] }));
        h.app.sessions.record(id, e).unwrap();
    }
    for e in [
        ev(EventKind::UserMessage, Actor::User, "改版首页").to(Actor::Lead).data(json!({ "text": "改版首页" })),
        ev(EventKind::UserMessage, Actor::User, "先给我看计划").to(Actor::Lead).data(json!({ "text": "先给我看计划" })),
        ev(EventKind::SubtaskAssigned, Actor::Lead, "T2 交给 m1").subtask("T2").to(Actor::Member("m1".into())),
        ev(EventKind::UserMessage, Actor::User, "别用 7878 端口")
            .subtask("T2")
            .to(Actor::Member("m1".into()))
            .data(json!({ "text": "别用 7878 端口" })),
        ev(EventKind::ApprovalRequested, Actor::Member("m1".into()), "请求批准")
            .subtask("T2")
            .data(json!({ "key": "k1", "title": "rm -rf build" })),
        ev(EventKind::ApprovalDenied, Actor::User, "拒绝执行")
            .subtask("T2")
            .to(Actor::Member("m1".into()))
            .data(json!({ "key": "k1" })),
        ev(EventKind::SubtaskReopened, Actor::Lead, "返工")
            .subtask("T2")
            .data(json!({ "description": "改用空闲端口" })),
    ] {
        h.app.sessions.record(id, e).unwrap();
    }
}

/// Start a consolidation of `ws`, have its lead `write` (each a `remember`'s arguments), and end it.
async fn consolidate(h: &Harness, write: &[Value]) -> String {
    let id = h.app.solos.consolidate("ws").await.unwrap();
    wait_until(&h.app, &id, "its prompt", |e| has(e, "user.message")).await;
    for args in write {
        let (said, err) = tool(&h.app, &id, "lead", "remember", args.clone()).await;
        assert!(!err, "{said}");
    }
    release(h, "consolidation-go", "整理完了");
    wait_until(&h.app, &id, "it is delivered", |_| status(&h.app, &id) == "delivered").await;
    id
}

fn preference(title: &str) -> Value {
    json!({ "kind": "preference", "title": title, "hook": "用户的要求", "body": "动手之前先列计划，等用户确认。" })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_consolidation_that_kept_corrections_leaves_one_follow_up_for_the_recruiter() {
    let h = harness("memory-follow-up", &[("lead", false), ("m1", true)], json!({}));
    let recruiter = janus_library::testkit::test_employee(
        "recruiter",
        json!({ "name": "招聘顾问", "agent": "fake", "seed": janus_library::testkit::seed("recruiter") }),
    );
    h.app.k.db.put_config(ConfigKind::Employee, "recruiter", &recruiter, now_ms()).unwrap();
    for (id, name) in [("lead", "李雷"), ("m1", "马化腾")] {
        let mut e = h.app.k.db.get_config(ConfigKind::Employee, id).unwrap().unwrap();
        e["name"] = json!(name);
        h.app.k.db.put_config(ConfigKind::Employee, id, &e, now_ms()).unwrap();
    }
    delivered_with_words(&h, "r-done");
    write_memory(&h.app.k.db, "ws", "m-a", "测试命令");

    // It wrote a preference: a follow-up, from Janus, for the project, with the steward never set up.
    let first = consolidate(&h, &[preference("先给计划再动手"), remember("怎么跑测试")]).await;
    let of = |c: &str| h.app.k.db.follow_up_of_consolidation(c).unwrap();
    assert!(settle(&h.app, Duration::from_secs(30), || of(&first).is_some()).await, "a follow-up is noted");
    let f = of(&first).unwrap();
    assert_eq!(f.text, "看看要不要按「ws」项目最近的纠正调整数字员工的做法（2 条：先给计划再动手、怎么跑测试）");
    assert_eq!(f.project.as_deref(), Some("ws"));
    let NotedBy::Consolidation { consolidation, detail } = &f.by else { panic!("Janus's: {:?}", f.by) };
    assert_eq!(consolidation, &first);
    for said in [
        "1.［偏好］先给计划再动手：用户的要求\n   动手之前先列计划，等用户确认。",
        "2.［做法］怎么跑测试：跑测试之前先装依赖",
        "这个项目的数字员工：李雷（负责人）、马化腾",
        "\n- 任务 r-done「改版首页」\n  · 用户对 李雷（负责人）说：先给我看计划\n  · 用户对 马化腾（子任务 T2）说：别用 7878 端口\n  · 用户拒绝了 马化腾（子任务 T2）的请求：rm -rf build",
        "由用户确认后再保存",
    ] {
        assert!(detail.contains(said), "{said} in {detail}");
    }
    assert!(
        !detail.contains("改用空闲端口") && !detail.contains("list_employees"),
        "the person's words only: {detail}"
    );

    // It ends again: still one.
    h.app.steward.note_consolidation_follow_up(&first).unwrap();
    assert_eq!(h.app.k.db.follow_ups(0).unwrap().len(), 1);

    // On the follow-ups page: where it came from, suggested to the recruiter, its goal whole.
    let view = h.app.steward.steward_view(Lang::Zh, None).unwrap();
    let row = &view["followUps"]["open"][0];
    assert_eq!((row["source"].as_str(), row["sourceLabel"].as_str()), (Some("consolidation"), Some("项目记忆整理")));
    assert_eq!(row["suggest"], json!({ "employee": "recruiter", "name": "招聘顾问", "label": "交给 招聘顾问" }));
    let goal = row["goal"].as_str().unwrap().to_string();
    // A recruiter with no Agent to run on, or archived, is suggested to none.
    for (field, value) in [("agent", json!("")), ("archivedAt", json!(1))] {
        let mut idle = recruiter.clone();
        idle[field] = value;
        h.app.k.db.put_config(ConfigKind::Employee, "recruiter", &idle, now_ms()).unwrap();
        assert!(h.app.steward.steward_view(Lang::Zh, None).unwrap()["followUps"]["open"][0]["suggest"].is_null());
    }
    h.app.k.db.put_config(ConfigKind::Employee, "recruiter", &recruiter, now_ms()).unwrap();
    assert!(goal.starts_with(&f.text) && goal.contains(detail) && goal.ends_with("拿不准的地方问用户。"), "{goal}");
    assert!(goal.chars().count() <= 2000, "it can be sent as it is");

    // Passed to the recruiter: a chat whose first message is that goal, the memory in it.
    let to = json!({ "who": { "employee": "recruiter" }, "goal": goal });
    let chat = h.app.steward.send_follow_up(&f.id, janus_steward::testkit::typed(to)).unwrap()["run"]
        .as_str()
        .unwrap()
        .to_string();
    wait_until(&h.app, &chat, "its first message", |e| has(e, "user.message")).await;
    let first_said = events(&h.app, &chat).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    let first_said = first_said.data.and_then(|d| d["text"].as_str().map(str::to_owned)).unwrap_or(first_said.text);
    assert!(first_said.contains("先给计划再动手：用户的要求") && first_said.starts_with(&f.text), "{first_said}");

    // Only a fact corrected: none.
    let mut fixed = remember("测试命令（改正）");
    (fixed["id"], fixed["kind"]) = (json!("m-a"), json!("fact"));
    let facts = consolidate(&h, &[fixed]).await;
    h.app.steward.note_consolidation_follow_up(&facts).unwrap();
    assert!(of(&facts).is_none(), "a fact is no correction of how to work");

    // Undone: the follow-up it left goes, and it is not noted again.
    let undone = consolidate(&h, &[preference("提交前先跑 lint")]).await;
    assert!(settle(&h.app, Duration::from_secs(30), || of(&undone).is_some()).await, "a follow-up is noted");
    // Passed on to a chat that then failed: not out, so it goes all the same.
    h.app
        .k
        .db
        .insert_record(
            "c-failed",
            RecordKind::Solo(janus_model::record::SoloKind::Chat),
            "看看",
            "/tmp",
            &json!({}),
            now_ms(),
        )
        .unwrap();
    h.app.k.db.set_solo_status("c-failed", RecordStatus::Failed).unwrap();
    let failed = Sent { to: DispatchTarget::Chat, run: "c-failed".into() };
    let left = of(&undone).unwrap().id;
    assert!(h.app.k.db.follow_up_sent(&left, (Some("ws"), Some(&failed)), None).unwrap());
    h.app.solos.undo_consolidation(&undone).unwrap();
    assert!(of(&undone).is_none(), "it goes with the consolidation");
    h.app.steward.note_consolidation_follow_up(&undone).unwrap();
    assert!(of(&undone).is_none(), "an undone consolidation leaves none");
    assert_eq!(h.app.k.db.follow_ups(0).unwrap().len(), 1, "the one passed on stays");
    let _ = std::fs::remove_dir_all(&h.dir);
}
