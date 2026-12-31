//! A chat whose digital employee dispatches work: who may, what one person is handed and does in a copy,
//! what comes back of it and when, and what stops it.

use super::*;
use crate::testkit::{chat, restart};
use janus_base::lang::Lang;
use janus_base::sys::RealPath;
use janus_base::testkit::{git, write};
use janus_kernel::records::RecordRow;
use janus_model::chat::NewChat;
use janus_model::dispatch::{HandedBack, HandedTo, HandedWhy};
use janus_model::who::One;
use janus_ports::SoloStarts;

fn back(id: &str) -> HandedBack {
    HandedBack {
        id: id.into(),
        title: id.into(),
        who: "m1".into(),
        why: HandedWhy::Done,
        until: 1,
        said: format!("{id} 做完了"),
        key: None,
    }
}

/// `SoloStarts::hand_back` of the piece of work `id`, the agent told `<id> 交回来了`.
async fn hand_back(h: &Harness, chat: &str, id: &str) -> HandedTo {
    let ports: &dyn SoloStarts = &*h.solos;
    let words = |_: Lang| format!("{id} 交回来了");
    ports.hand_back(chat, &back(id), &words).await.unwrap()
}

/// What comes back while the chat is in a turn waits for its end and goes in together, each on record
/// as Janus's word with what the person reads of it, never the person's.
#[tokio::test(flavor = "multi_thread")]
async fn what_comes_back_in_a_turn_goes_in_together_after_it() {
    let h = harness("dispatch-back", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "[hold] 先等等").await;
    wait_until(&h.solos, &id, "the turn", |e| has(e, "session.prompt")).await;
    for work in ["甲", "乙"] {
        assert_eq!(hand_back(&h, &id, work).await, HandedTo::Told);
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!has(&events(&h.solos, &id), "message.delivered"), "nothing joins the turn");
    release(&h, "chat-go", "");
    wait_until(&h.solos, &id, "one reply to both", |e| replied(e, "甲 交回来了\n\n乙 交回来了")).await;
    let evs = events(&h.solos, &id);
    let told: Vec<&Event> = evs.iter().filter(|e| e.data.as_ref().is_some_and(|d| d["handed"].is_object())).collect();
    assert!(told.len() == 2 && told.iter().all(|e| e.actor() == janus_model::record::Actor::Janus), "{told:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// `restart` of chat `id`, its session's last word on record: it leaves memory then, and would take the next one's
/// place with it.
async fn lose(h: &Harness, id: &str) {
    restart(&h.solos, id).await;
    wait_until(&h.solos, id, "its session ended", |e| has(e, "run.failed")).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
}

/// A closed chat opens again for it; one out of quota keeps it for when it goes on; a stopped one and
/// one that is not there take nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_is_not_open_is_told_too() {
    let h = harness("dispatch-closed", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "你好").await;
    wait_until(&h.solos, &id, "the first reply", |e| replied(e, "你好")).await;
    lose(&h, &id).await;
    assert_eq!(hand_back(&h, &id, "甲").await, HandedTo::Told);
    wait_until(&h.solos, &id, "the reply", |e| replied(e, "甲 交回来了")).await;

    quota_out(&h, "fake", true);
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "还有别的吗" }));
    wait_until(&h.solos, &id, "it asks", |e| has(e, "quota.ran_out")).await;
    assert!(settle(&h.solos, Duration::from_secs(20), || h.solos.solo(&id).is_none()).await);
    assert_eq!(hand_back(&h, &id, "乙").await, HandedTo::Left);
    assert!(h.solos.solo(&id).is_none(), "not opened to fail again");
    quota_out(&h, "fake", false);
    let out = data_of(&events(&h.solos, &id), "quota.ran_out").pop().unwrap();
    let settled = json!({ "type": "quota", "key": out["key"] });
    h.solos.act_on_solo(&h.solos.k.db.record(&id).unwrap().unwrap(), &action_of(settled)).await.unwrap();
    wait_until(&h.solos, &id, "it reads it then", |e| {
        data_of(e, "session.prompt").iter().any(|d| d["prompt"].as_str().is_some_and(|p| p.contains("乙 交回来了")))
    })
    .await;
    wait_until(&h.solos, &id, "its reply", |e| replied(e, "乙 交回来了")).await;
    rested(&h, &id).await;

    act(&h, &id, json!({ "type": "cancel" }));
    wait_status(&h.solos, &id, "cancelled").await;
    let before = events(&h.solos, &id).len();
    assert_eq!(hand_back(&h, &id, "丙").await, HandedTo::Stopped);
    assert_eq!(events(&h.solos, &id).len(), before);
    assert_eq!(hand_back(&h, "nobody", "丙").await, HandedTo::Gone);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Employee `lead` is the project hub, `m1` and `m2` are not; the project's folder is one the scripted agent answers
/// in as in a chat, with nothing uncommitted. What ends of the work is followed.
fn dispatching(name: &str) -> Harness {
    let mut h = harness(name, &[("lead", false), ("m1", true), ("m2", true)], json!({}));
    super::loop_hands::chats_in_project(&h);
    h.repo = h.dir.join("chats/repo");
    std::fs::remove_file(h.repo.join(LEFT_OPEN)).unwrap();
    let db = &h.solos.k.db;
    let mut lead = db.get_config(ConfigKind::Employee, "lead").unwrap().unwrap();
    lead["seed"] = janus_library::testkit::seed("project-hub");
    db.put_config(ConfigKind::Employee, "lead", &lead, now_ms()).unwrap();
    h.solos.follow_dispatched();
    h
}

/// A chat in the project with `who`, its first reply there and its turn over.
async fn chat_with(h: &Harness, who: &str) -> String {
    let who = One::Employee(who.into());
    let c = NewChat { who, project: "ws".into(), text: "你好".into(), ..NewChat::default() };
    let id = h.solos.create_chat(c).await.unwrap();
    wait_until(&h.solos, &id, "the first reply", |e| replied(e, "你好")).await;
    rested(h, &id).await;
    id
}

async fn rested(h: &Harness, id: &str) {
    eventually("between turns", || {
        h.solos.solo(id).is_some_and(|s| s.hub.st.lock().unwrap().main.idle_since().is_some())
    })
    .await;
}

async fn call(h: &Harness, chat: &str, name: &str, args: Value) -> Result<String, String> {
    let (text, err) = tool(&h.solos, chat, "lead", name, args).await;
    if err { Err(text) } else { Ok(text) }
}

/// The id a `dispatch` answered with `made` gave the work.
fn id_in(made: &str) -> String {
    made.strip_prefix("派出去了：").and_then(|m| m.split_once('，')).unwrap_or_else(|| panic!("{made}")).0.to_string()
}

/// How `status` says work `id` stands.
async fn stands(h: &Harness, chat: &str, id: &str) -> String {
    call(h, chat, "status", json!({ "id": id })).await.unwrap()
}

/// `dispatch` of `goal` to the scripted Agent: the id of the work.
async fn handed(h: &Harness, chat: &str, goal: &str) -> String {
    id_in(&call(h, chat, "dispatch", json!({ "goal": goal, "to": "fake" })).await.unwrap())
}

/// What chat `chat` was told came back of `id`, each time.
fn heard(h: &Harness, chat: &str, id: &str) -> Vec<Value> {
    data_of(&events(&h.solos, chat), "user.message").into_iter().filter(|d| d["handed"]["id"] == id).collect()
}

async fn heard_is(h: &Harness, chat: &str, id: &str, whys: &[&str]) {
    let all =
        || heard(h, chat, id).iter().map(|d| d["handed"]["why"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    wait_until(&h.solos, chat, &format!("told of {id}: {whys:?}"), |_| all() == whys).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(all(), whys, "and no more than once each");
}

fn row(h: &Harness, id: &str) -> RecordRow {
    h.solos.k.db.record(id).unwrap().unwrap()
}

fn copy_of(h: &Harness, id: &str) -> PathBuf {
    h.solos.k.cfg.layout.chat_copy(id).real_path().unwrap()
}

/// Commit `text` as file `name` in the work's copy, on top of what the copy stands on.
fn commit(copy: &Path, name: &str, text: &str) -> String {
    write(&copy.join(name), text);
    git(copy, &["add", "-A"]);
    git(copy, &["commit", "-qm", name]);
    git(copy, &["rev-parse", "HEAD"])
}

/// Only the project hub, in a project, has the tools and reads of them; who it hands work to has neither,
/// and calls refused by the server leave nothing behind.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_project_hub_has_the_tools_and_not_who_it_hands_work_to() {
    let h = dispatching("dispatch-may");
    let layer = |id: &str| {
        let solo = h.solos.solo(id).unwrap();
        h.solos.kinds.of(SoloKind::Chat).collaboration(&h.solos, &solo)
    };
    let hub = chat_with(&h, "lead").await;
    assert!(layer(&hub).contains("可以派给") && layer(&hub).contains("Fake（fake）"), "{}", layer(&hub));
    let plain = chat_with(&h, "m1").await;
    let alone = chat(&h.solos, "lead", "你好").await;
    let work = handed(&h, &hub, "看一下").await;
    for id in [&plain, &alone, &work] {
        for (name, args) in
            [("dispatch", json!({ "goal": "修" })), ("status", json!({})), ("stop", json!({ "id": work }))]
        {
            let refused = call(&h, id, name, args).await.unwrap_err();
            assert!(refused.contains("没有这个工具"), "{refused}");
        }
        assert!(!layer(id).contains("可以派给"), "{}", layer(id));
        assert!(h.solos.k.db.dispatched_by_chat(id).unwrap().is_empty());
    }
    assert!(layer(&work).contains("项目主控「lead」派给你"), "{}", layer(&work));
    assert!(call(&h, &hub, "dispatch", json!({ "goal": "修", "who": "fake" })).await.is_err(), "unknown arguments");
    assert_eq!(h.solos.k.db.dispatched_by_chat(&hub).unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Work goes to an Agent that can work now or to a team, by id or name: to no digital employee, to nobody the
/// chat did not name, and each refusal says why and who there is, leaving no record behind.
#[tokio::test(flavor = "multi_thread")]
async fn work_goes_to_an_agent_or_a_team_and_to_no_employee() {
    let h = dispatching("dispatch-to");
    let db = &h.solos.k.db;
    let put = |id: &str, name: &str, more: Value| {
        let mut a = db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
        (a["id"], a["name"]) = (json!(id), json!(name));
        a.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        db.put_config(ConfigKind::Agent, id, &a, now_ms()).unwrap();
    };
    put("expired", "过期的", json!({ "signedOutAt": 1 }));
    put("unchecked", "没查过的", json!({ "status": "unchecked" }));
    put("empty", "没额度的", json!({ "outOfQuotaAt": 1 }));
    // An Agent and a digital employee of one name: the Agent is meant.
    put("same", "m2", json!({}));
    let team = json!({ "id": "p1", "name": "小队", "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "employee": "m1" }] });
    db.put_config(ConfigKind::Preset, "p1", &team, now_ms()).unwrap();
    // An Agent and a team of one name, and two teams of another: none of them is meant by it.
    put("twin", "重名", json!({}));
    for (id, name) in [("p2", "重名"), ("p3", "同名队"), ("p4", "同名队")] {
        let mut twin = team.clone();
        (twin["id"], twin["name"]) = (json!(id), json!(name));
        db.put_config(ConfigKind::Preset, id, &twin, now_ms()).unwrap();
    }
    let hub = chat_with(&h, "lead").await;
    let there = "- Fake（fake）：Agent\n- 没额度的（empty）：Agent，额度用完了\n- m2（same）：Agent\n- 重名（twin）：Agent\n- 小队（p1）：团队\n- 重名（p2）：团队\n- 同名队（p3）：团队\n- 同名队（p4）：团队\n- ws（ws-team）：团队";
    let guide = {
        let solo = h.solos.solo(&hub).unwrap();
        h.solos.kinds.of(SoloKind::Chat).collaboration(&h.solos, &solo)
    };
    assert!(sorted(&guide) == sorted(there), "{guide}");

    let records = || db.record_heads().unwrap().len();
    let before = records();
    let mut m1 = db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
    m1["name"] = json!("小王");
    db.put_config(ConfigKind::Employee, "m1", &m1, now_ms()).unwrap();
    for (args, why) in [
        (json!({ "goal": "修", "to": "m1" }), "「m1」是数字员工"),
        (json!({ "goal": "修", "to": "小王" }), "「小王」是数字员工"),
        (json!({ "goal": "修", "to": "lead" }), "「lead」是数字员工"),
        (json!({ "goal": "修" }), "没写 to。项目里默认接活的就是你自己"),
        (json!({ "goal": "修", "to": "重名" }), "叫「重名」的不止一个，写编号：Agent twin、团队 p2"),
        (json!({ "goal": "修", "to": "同名队" }), "叫「同名队」的不止一个，写编号：团队 p3、团队 p4"),
        (json!({ "goal": "修", "to": "没有的" }), "没有叫「没有的」的 Agent 或团队"),
        (json!({ "goal": "修", "to": "expired" }), "「expired」现在用不了：登录失效"),
        (json!({ "goal": "修", "to": "没查过的" }), "「没查过的」现在用不了：未检查"),
    ] {
        let refused = call(&h, &hub, "dispatch", args).await.unwrap_err();
        assert!(refused.contains(why) && sorted(&refused) == sorted(there), "{refused}");
    }
    assert_eq!(records(), before, "nothing was begun");
    assert!(h.solos.k.db.dispatched_by_chat(&hub).unwrap().is_empty());

    for (to, who) in [("Fake", "Fake"), ("m2", "m2"), ("twin", "重名")] {
        let made = call(&h, &hub, "dispatch", json!({ "goal": "看一下", "to": to })).await.unwrap();
        assert!(made.contains(&format!("交给 Agent「{who}」")), "{made}");
        heard_is(&h, &hub, &id_in(&made), &["done"]).await;
    }
    for id in ["fake", "same", "empty", "twin"] {
        put(id, id, json!({ "signedOutAt": 1 }));
    }
    let none = call(&h, &hub, "dispatch", json!({ "goal": "修", "to": "没有的" })).await.unwrap_err();
    assert!(none.contains("现在没有能用的 Agent") && none.contains("小队（p1）"), "{none}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Work that was made but could not be sent its goal is told with its id, so it is not handed out a second time;
/// more can be said there once what was wrong is over.
#[tokio::test(flavor = "multi_thread")]
async fn work_whose_goal_did_not_get_there_is_told_with_its_id() {
    let h = dispatching("dispatch-unsent");
    let hub = chat_with(&h, "lead").await;
    let id = handed(&h, &hub, "甲").await;
    heard_is(&h, &hub, &id, &["done"]).await;
    act(&h, &id, json!({ "type": "cancel" }));
    wait_status(&h.solos, &id, "cancelled").await;
    eventually("closed", || h.solos.solo(&id).is_none()).await;
    let by = h.solos.hands(&h.solos.solo(&hub).unwrap()).unwrap();
    let note = h.solos.begin_work(&by, &row(&h, &id), "乙").await;
    assert!(note.contains("没有送到") && note.contains("不要另派"), "{note}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lines of `said` that name who there is, in one order.
fn sorted(said: &str) -> String {
    let mut lines: Vec<&str> = said.lines().filter(|l| l.starts_with("- ") && l.contains("）：")).collect();
    lines.sort_unstable();
    lines.join("\n")
}

/// Two pieces of work go on side by side, each in a copy, and each comes back once. Merged as the guide
/// says; the one behind goes back to whoever did it, resolves the conflict in its copy, and is merged.
#[tokio::test(flavor = "multi_thread")]
async fn two_pieces_of_work_are_done_checked_and_merged() {
    let h = dispatching("dispatch-two");
    write(&h.repo.join("mine.txt"), "mine\n");
    let hub = chat_with(&h, "lead").await;
    assert_eq!(PathBuf::from(row(&h, &hub).workdir), h.repo.real_path().unwrap(), "in the folder itself");
    let (a, b) = (handed(&h, &hub, "甲").await, handed(&h, &hub, "乙").await);
    for id in [&a, &b] {
        heard_is(&h, &hub, id, &["done"]).await;
        let said = heard(&h, &hub, id)[0]["text"].as_str().unwrap().to_string();
        assert!(said.starts_with("（Janus 送来的，不是用户说的。带 > 的") && said.contains("\n> 回复："), "{said}");
        assert!(!copy_of(&h, id).join("mine.txt").exists(), "what is not committed stays");
    }
    let first = events(&h.solos, &a).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    assert_eq!((first.actor.as_str(), &first.data.unwrap()["by"]), ("janus", &json!("chat")));

    let done = commit(&copy_of(&h, &a), "same.txt", "甲\n");
    commit(&copy_of(&h, &b), "same.txt", "乙\n");
    let seen = stands(&h, &hub, &a).await;
    assert!(seen.contains("：做完了\n") && seen.contains("它改了 1 个文件：same.txt"), "{seen}");
    assert!(seen.contains(&format!("要核对的提交：{done}。")) && seen.contains("在它的最新提交之上"), "{seen}");
    git(&h.repo, &["merge", "-q", "--ff-only", &done]);
    let behind = stands(&h, &hub, &b).await;
    assert!(behind.contains("不在它的最新提交之上"), "{behind}");

    call(&h, &hub, "send", json!({ "to": b, "text": "跟上最新提交，解决冲突" })).await.unwrap();
    heard_is(&h, &hub, &b, &["done", "done"]).await;
    let told = events(&h.solos, &b);
    assert!(
        told.iter().any(|e| e.kind == "member.message" && e.text.contains("）\n> 跟上最新提交，解决冲突")),
        "the agent reads whose words they are"
    );
    let told = told.iter().rfind(|e| e.kind.as_str() == "user.message").unwrap().data.clone().unwrap();
    assert_eq!(
        (&told["text"], &told["byName"]),
        (&json!("跟上最新提交，解决冲突"), &json!("lead")),
        "beside them, not in them"
    );
    let copy = copy_of(&h, &b);
    git(&copy, &["reset", "-q", "--hard", &done]);
    let both = commit(&copy, "same.txt", "甲\n乙\n");
    git(&h.repo, &["merge", "-q", "--ff-only", &both]);
    assert_eq!(std::fs::read_to_string(h.repo.join("same.txt")).unwrap(), "甲\n乙\n");
    assert_eq!(std::fs::read_to_string(h.repo.join("mine.txt")).unwrap(), "mine\n");
    assert_eq!(h.solos.k.db.dispatched_by_chat(&hub).unwrap().len(), 2, "sent back, not handed out anew");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The result of `id` as the log of `place` has it on the branch, each time.
fn merged(h: &Harness, place: &str, id: &str) -> Vec<Value> {
    data_of(&events(&h.solos, place), "work.merged").into_iter().filter(|d| d["id"] == id).collect()
}

/// A result that got to its branch in a turn of whoever handed it out was brought there by them; one that was
/// there before is nobody's by name. Each is told once, what comes after it again, and one thrown away never.
#[tokio::test(flavor = "multi_thread")]
async fn a_result_on_its_branch_is_told_where_it_was_handed_out() {
    let h = dispatching("dispatch-merged");
    let hub = chat_with(&h, "lead").await;
    let say = |text: &str| act(&h, &hub, json!({ "type": "message", "member": "lead", "text": text }));
    let done = |id: &str, name: &str| {
        let at = commit(&copy_of(&h, id), name, "好了\n");
        h.solos.tell_left(id).unwrap();
        at
    };
    let mut ids = vec![];
    for goal in ["甲", "乙", "丙"] {
        let id = handed(&h, &hub, goal).await;
        heard_is(&h, &hub, &id, &["done"]).await;
        ids.push(id);
    }
    let (a, b, c) = (&ids[0], &ids[1], &ids[2]);
    rested(&h, &hub).await;

    // The person merged it themselves, between turns.
    let first = done(a, "a.txt");
    git(&h.repo, &["merge", "-q", "--ff-only", &first]);
    say("看看");
    wait_until(&h.solos, &hub, "the reply", |e| replied(e, "看看")).await;
    let told = merged(&h, &hub, a);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (&told[0]["branch"], &told[0]["result"], &told[0]["files"], &told[0]["commits"], &told[0]["by"]),
        (&json!("main"), &json!(first), &json!(1), &json!(1), &Value::Null),
    );
    assert_eq!(left_in(&h, a), Some(0));

    // More of it, by a squash, before a turn; and the second in that turn, caught up in its copy first.
    let more = done(a, "more.txt");
    git(&h.repo, &["merge", "-q", "--squash", &more]);
    git(&h.repo, &["commit", "-qm", "squashed"]);
    let squashed = git(&h.repo, &["rev-parse", "HEAD"]);
    git(&copy_of(&h, b), &["rebase", "-q", "main"]);
    let second = done(b, "b.txt");
    rested(&h, &hub).await;
    say("[hold] 合并吧");
    wait_until(&h.solos, &hub, "told of what was there", |_| merged(&h, &hub, a).len() == 2).await;
    let told = merged(&h, &hub, a);
    assert_eq!((&told[1]["onto"], &told[1]["files"], &told[1]["by"]), (&json!(first), &json!(1), &Value::Null));
    git(&h.repo, &["merge", "-q", "--ff-only", &second]);
    release(&h, "chat-go", "");
    wait_until(&h.solos, &hub, "told of the merge", |_| !merged(&h, &hub, b).is_empty()).await;
    let told = merged(&h, &hub, b);
    assert_eq!(
        (&told[0]["result"], &told[0]["onto"], &told[0]["by"]),
        (&json!(second), &json!(squashed), &json!("chat"))
    );
    // Thrown away, and nothing on any branch.
    done(c, "c.txt");
    git(&copy_of(&h, c), &["reset", "-q", "--hard", "HEAD~1"]);
    h.solos.tell_left(c).unwrap();
    for text in ["再看看", "还有吗"] {
        say(text);
        wait_until(&h.solos, &hub, "the reply", |e| replied(e, text)).await;
        rested(&h, &hub).await;
    }
    assert_eq!([a, b, c].map(|id| merged(&h, &hub, id).len()), [2, 1, 0]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// How many files the copy of `id` was last said to have that its branch does not.
fn left_in(h: &Harness, id: &str) -> Option<i64> {
    data_of(&events(&h.solos, id), "chat.changes").last()?["files"].as_i64()
}

/// What the person has not committed is set apart as a commit no branch of theirs has, told to whoever does
/// the work; one command brings all of it into the copy, and nothing of the person's folder changes.
#[tokio::test(flavor = "multi_thread")]
async fn work_may_go_on_from_what_is_not_committed() {
    let h = dispatching("dispatch-carry");
    write(&h.repo.join("mine.txt"), "mine\n");
    write(&h.repo.join("staged.txt"), "staged\n");
    git(&h.repo, &["add", "staged.txt"]);
    let before = || {
        (git(&h.repo, &["status", "--porcelain"]), git(&h.repo, &["for-each-ref"]), git(&h.repo, &["stash", "list"]))
    };
    let was = before();
    let hub = chat_with(&h, "lead").await;
    let args = json!({ "goal": "接着我没提交的写", "to": "fake" });
    let id = id_in(&call(&h, &hub, "dispatch", args).await.unwrap());
    heard_is(&h, &hub, &id, &["done"]).await;
    let copy = copy_of(&h, &id);
    assert!(!copy.join("mine.txt").exists(), "not brought in until it is asked for");
    let layer = {
        let solo = h.solos.solo(&id).unwrap();
        h.solos.kinds.of(SoloKind::Chat).collaboration(&h.solos, &solo)
    };
    let bring =
        layer.split_once("运行 `git ").and_then(|(_, rest)| rest.split_once('`')).expect("how to bring it in").0;
    assert!(stands(&h, &hub, &id).await.contains("没有带进来"), "said as it is");
    git(&copy, &bring.split(' ').collect::<Vec<_>>());
    assert_eq!(std::fs::read_to_string(copy.join("mine.txt")).unwrap(), "mine\n");
    assert_eq!(std::fs::read_to_string(copy.join("staged.txt")).unwrap(), "staged\n");
    assert_eq!(git(&copy, &["rev-list", "--count", "HEAD", "^main"]), "1", "a commit of its own");
    commit(&copy, "more.txt", "more\n");
    let seen = stands(&h, &hub, &id).await;
    assert!(seen.contains("也在里面，是单独的提交") && seen.contains("它改了 1 个文件：more.txt"), "{seen}");
    assert_eq!(before(), was, "the person's folder, index, branches and stash are as they were");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A folder that is no Git repository takes one piece at a time, and the next once that is over.
#[tokio::test(flavor = "multi_thread")]
async fn outside_git_one_piece_goes_out_at_a_time() {
    let h = dispatching("dispatch-plain");
    std::fs::remove_dir_all(h.repo.join(".git")).unwrap();
    let hub = chat_with(&h, "lead").await;
    let first = handed(&h, &hub, "[hold] 甲").await;
    assert_eq!(PathBuf::from(row(&h, &first).workdir), h.repo.real_path().unwrap());
    let refused = call(&h, &hub, "dispatch", json!({ "goal": "乙", "to": "fake" })).await.unwrap_err();
    assert!(refused.contains("不是 Git 仓库") && refused.contains(&first), "{refused}");
    assert_eq!(h.solos.k.db.dispatched_by_chat(&hub).unwrap().len(), 1);
    release(&h, "chat-go", "");
    heard_is(&h, &hub, &first, &["done"]).await;
    let second = handed(&h, &hub, "乙").await;
    heard_is(&h, &hub, &second, &["done"]).await;

    // What the steward handed to an Agent there counts; its own chat with the project hub does not.
    let ports: &dyn SoloStarts = &*h.solos;
    let start = |who: One, text: &str| {
        let c = NewChat { who, project: "ws".into(), text: text.into(), ..NewChat::default() };
        ports.start_chat(c, janus_model::record::status::RunOrigin::Steward).unwrap()
    };
    let desk = start(One::Employee("lead".into()), "[slow] 问问");
    wait_until(&h.solos, &desk, "at work", |e| has(e, "session.prompt")).await;
    assert_eq!(ports.folder_taken("ws", "").unwrap(), None);
    let theirs = start(One::Agent("fake".into()), "[slow] 丙");
    let taken = ports.folder_taken("ws", "").unwrap().unwrap();
    assert!(taken.contains(&theirs), "{taken}");
    assert_eq!(ports.folder_taken("ws", &theirs).unwrap(), None, "but itself");
    let refused = call(&h, &hub, "dispatch", json!({ "goal": "丁", "to": "fake" })).await.unwrap_err();
    assert!(refused.contains(&theirs), "{refused}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the person stops is told as their decision, what broke off as that; what the chat stops itself it
/// is not told of. Each goes on in the same chat when it is given more.
#[tokio::test(flavor = "multi_thread")]
async fn stopped_and_broken_off_work_is_told_as_such() {
    let h = dispatching("dispatch-stop");
    let hub = chat_with(&h, "lead").await;
    let id = handed(&h, &hub, "[slow] 甲").await;
    wait_until(&h.solos, &id, "at work", |e| has(e, "session.prompt")).await;
    let all = call(&h, &hub, "status", json!({})).await.unwrap();
    assert!(
        all.starts_with(&format!("- 「[slow] 甲」（{id}，Fake）：在做")) && all.contains("\n\n可以派给：\n"),
        "{all}"
    );
    let ports: &dyn SoloStarts = &*h.solos;
    assert_eq!(ports.still_out(&hub).unwrap(), [format!("「[slow] 甲」（{id}）")], "it goes on without the chat");
    act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
    heard_is(&h, &hub, &id, &["stopped"]).await;
    assert!(heard(&h, &hub, &id)[0]["text"].as_str().unwrap().contains("被用户停掉了"));
    assert!(ports.still_out(&hub).unwrap().is_empty(), "nothing of it goes on");

    let own = handed(&h, &hub, "[slow] 乙").await;
    wait_until(&h.solos, &own, "at work", |e| has(e, "session.prompt")).await;
    call(&h, &hub, "stop", json!({ "id": own })).await.unwrap();
    rested(&h, &own).await;
    heard_is(&h, &hub, &own, &[]).await;
    assert!(stands(&h, &hub, &own).await.contains("：派它的一方停掉的"));
    assert!(stands(&h, &hub, &id).await.contains("：用户停掉的"), "told apart");
    assert!(call(&h, &hub, "stop", json!({ "id": own })).await.unwrap_err().contains("没有在做"));
    call(&h, &hub, "send", json!({ "to": own, "text": "接着做" })).await.unwrap();
    heard_is(&h, &hub, &own, &["done"]).await;

    call(&h, &hub, "send", json!({ "to": own, "text": "[fail] 再来" })).await.unwrap();
    wait_until(&h.solos, &hub, "told it failed", |_| heard(&h, &hub, &own).len() == 2).await;
    assert_eq!(heard(&h, &hub, &own)[1]["handed"]["why"], "failed");
    let other = chat_with(&h, "lead").await;
    assert!(call(&h, &other, "stop", json!({ "id": own })).await.unwrap_err().contains("没有派出过"), "another's");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// How many turns began: what goes into the system layer is on record as a prompt too.
fn turns_of(evs: &[Event]) -> usize {
    data_of(evs, "session.prompt").iter().filter(|d| d["via"] != "system").count()
}

/// When a piece of work is stopped, as `status` says it stands; it rests, and began no turn but `turns`.
async fn stays_stopped(h: &Harness, hub: &str, id: &str, turns: usize) {
    assert!(stands(h, hub, id).await.contains("停掉的"));
    rested(h, id).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let evs = events(&h.solos, id);
    assert_eq!(turns_of(&evs), turns, "{evs:?}");
    assert_eq!(count(&evs, "session.interrupted"), 1, "{evs:?}");
    assert!(call(h, hub, "stop", json!({ "id": id })).await.unwrap_err().contains("没有在做"));
}

/// Told more, stopped work goes on, and reads what it had not read before that.
async fn goes_on(h: &Harness, hub: &str, id: &str, unread: &str) {
    call(h, hub, "send", json!({ "to": id, "text": "接着做" })).await.unwrap();
    wait_until(&h.solos, id, "it goes on", |e| {
        let last = data_of(e, "session.prompt").pop();
        let last = last.and_then(|d| d["prompt"].as_str().map(str::to_string)).unwrap_or_default();
        last.contains(unread) && last.contains("接着做")
    })
    .await;
}

/// Handed out while something keeps its session from opening, work is stopped by the person and by the
/// chat alike; what kept it gone, neither begins, and each goes on when told more.
async fn stopped_while_kept_from_opening<K>(name: &str, keep: impl FnOnce(&Harness) -> K, kept: &str) {
    let h = dispatching(name);
    let hub = chat_with(&h, "lead").await;
    // In a turn, it does not give up its seat.
    act(&h, &hub, json!({ "type": "message", "member": "lead", "text": "[hold] 派活" }));
    wait_until(&h.solos, &hub, "its turn", |e| turns_of(e) == 2).await;
    let keeps = keep(&h);
    let (theirs, own) = (handed(&h, &hub, "甲").await, handed(&h, &hub, "乙").await);
    for id in [&theirs, &own] {
        match kept {
            "" => {
                wait_until(&h.solos, id, "it waits for a seat", |e| {
                    data_of(e, "member.status").iter().any(|d| d["status"] == "waiting_for_seat")
                })
                .await
            }
            line => eventually(line, || h.calls().matches(line).count() == 2).await,
        }
    }
    act(&h, &theirs, json!({ "type": "interrupt", "member": "lead" }));
    call(&h, &hub, "stop", json!({ "id": own })).await.unwrap();
    drop(keeps);
    for id in ["start-hold", "open-hold"] {
        let _ = std::fs::remove_file(h.dir.join("fake").join(id));
    }
    for id in [&theirs, &own] {
        stays_stopped(&h, &hub, id, 0).await;
    }
    release(&h, "chat-go", "");
    heard_is(&h, &hub, &theirs, &["stopped"]).await;
    heard_is(&h, &hub, &own, &[]).await;
    goes_on(&h, &hub, &theirs, "甲").await;
    goes_on(&h, &hub, &own, "乙").await;
    heard_is(&h, &hub, &theirs, &["stopped", "done"]).await;
    heard_is(&h, &hub, &own, &["done"]).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn work_is_stopped_while_it_waits_for_a_seat() {
    let all = |h: &Harness| {
        let seats = h.solos.sessions.seats.clone();
        std::iter::from_fn(move || seats.take(janus_model::seats::Asker::Person).ok()).collect::<Vec<_>>()
    };
    stopped_while_kept_from_opening("dispatch-seat", all, "").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn work_is_stopped_while_its_agent_starts() {
    let hold = |h: &Harness| release(h, "start-hold", "");
    stopped_while_kept_from_opening("dispatch-starts", hold, "start held").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn work_is_stopped_while_its_session_opens() {
    let hold = |h: &Harness| release(h, "open-hold", "");
    stopped_while_kept_from_opening("dispatch-opens", hold, "open held").await;
}

/// Stopped the moment it was told, whether it had read that or not, work is stopped: just handed out, and
/// told more between turns.
#[tokio::test(flavor = "multi_thread")]
async fn work_is_stopped_the_moment_it_was_told() {
    let h = dispatching("dispatch-moment");
    let hub = chat_with(&h, "lead").await;
    let id = handed(&h, &hub, "[slow] 甲").await;
    call(&h, &hub, "stop", json!({ "id": id })).await.unwrap();
    let is_stopped = |n: usize| {
        let (h, hub, id) = (&h, &hub, &id);
        async move {
            wait_until(&h.solos, id, "stopped", |e| count(e, "session.interrupted") == n).await;
            rested(h, id).await;
            assert!(stands(h, hub, id).await.contains("停掉的"));
        }
    };
    is_stopped(1).await;
    for n in 2..5 {
        call(&h, &hub, "send", json!({ "to": id, "text": "[slow] 再来" })).await.unwrap();
        call(&h, &hub, "stop", json!({ "id": id })).await.unwrap();
        is_stopped(n).await;
    }
    heard_is(&h, &hub, &id, &[]).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What it is told in a turn waits for the end of that turn; stopped meanwhile, it begins no turn with it,
/// nor after a restart, and reads it with what it is told next.
#[tokio::test(flavor = "multi_thread")]
async fn what_waits_for_the_end_of_a_turn_is_stopped_with_it() {
    let h = dispatching("dispatch-queued");
    let hub = chat_with(&h, "lead").await;
    let (theirs, own) = (handed(&h, &hub, "[slow] 甲").await, handed(&h, &hub, "[slow] 乙").await);
    for id in [&theirs, &own] {
        wait_until(&h.solos, id, "at work", |e| has(e, "session.prompt")).await;
        call(&h, &hub, "send", json!({ "to": id, "text": "还有一处" })).await.unwrap();
        wait_until(&h.solos, id, "it waits", |e| {
            data_of(e, "message.routed").iter().any(|d| d["delivery"] == "queued")
        })
        .await;
    }
    act(&h, &theirs, json!({ "type": "interrupt", "member": "lead" }));
    call(&h, &hub, "stop", json!({ "id": own })).await.unwrap();
    heard_is(&h, &hub, &theirs, &["stopped"]).await;
    for id in [&theirs, &own] {
        stays_stopped(&h, &hub, id, 1).await;
    }
    lose(&h, &own).await;
    h.solos.act_on_solo(&row(&h, &own), &action_of(json!({ "type": "open" }))).await.unwrap();
    stays_stopped(&h, &hub, &own, 1).await;
    for id in [&theirs, &own] {
        goes_on(&h, &hub, id, "还有一处").await;
    }
    heard_is(&h, &hub, &own, &["done"]).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the person says in the work's own chat makes it theirs: the chat that dispatched it hears no more,
/// sees that, and may not stop it.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_takes_over_comes_back_no_more() {
    let h = dispatching("dispatch-taken");
    let hub = chat_with(&h, "lead").await;
    let id = handed(&h, &hub, "甲").await;
    heard_is(&h, &hub, &id, &["done"]).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[hold] 我来说" }));
    let in_turn = || h.solos.solo(&id).unwrap().hub.st.lock().unwrap().main.in_turn();
    eventually("in the person's turn", in_turn).await;
    assert!(call(&h, &hub, "stop", json!({ "id": id })).await.unwrap_err().contains("接手"));
    release(&h, "chat-go", "");
    wait_until(&h.solos, &id, "answered", |e| replied(e, "[hold] 我来说")).await;
    rested(&h, &id).await;
    heard_is(&h, &hub, &id, &["done"]).await;
    let seen = call(&h, &hub, "status", json!({})).await.unwrap();
    assert!(seen.contains("用户自己接手了"), "{seen}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Work that ended while Janus was down is told after it is back, once, whatever the restarts.
#[tokio::test(flavor = "multi_thread")]
async fn what_ended_while_janus_was_down_is_told_once() {
    let h = harness("dispatch-restart", &[("lead", false), ("m1", true)], json!({}));
    let mut lead = h.solos.k.db.get_config(ConfigKind::Employee, "lead").unwrap().unwrap();
    lead["seed"] = janus_library::testkit::seed("project-hub");
    h.solos.k.db.put_config(ConfigKind::Employee, "lead", &lead, now_ms()).unwrap();
    super::loop_hands::chats_in_project(&h);
    let hub = chat_with(&h, "lead").await;
    // Nobody follows it, as when Janus stops right after its last event.
    let id = handed(&h, &hub, "甲").await;
    wait_until(&h.solos, &id, "its reply", |e| replied(e, "")).await;
    rested(&h, &id).await;
    let cut = handed(&h, &hub, "[slow] 乙").await;
    wait_until(&h.solos, &cut, "at work", |e| has(e, "session.prompt")).await;
    assert!(heard(&h, &hub, &id).is_empty());
    stop(&h.solos).await;
    let mut told = vec![];
    for _ in 0..2 {
        let solos = served_solos(&h.dir, |_| {});
        solos.recover().unwrap();
        solos.follow_dispatched();
        let of = |id: &str| {
            let said = data_of(&events(&solos, &hub), "user.message");
            said.into_iter().filter(|d| d["handed"]["id"] == id).map(|d| d["handed"]["why"].clone()).collect::<Vec<_>>()
        };
        wait_until(&solos, &hub, "both told", |e| {
            of(&id).len() == 1 && of(&cut).len() == 1 && replied(e, "（Janus 送来的")
        })
        .await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        told.push((of(&id), of(&cut)));
        stop(&solos).await;
    }
    let once = (vec![json!("done")], vec![json!("failed")]);
    assert_eq!(told, [once.clone(), once]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the person says after a restart, before the chat has read what came back to it, is answered: the two go
/// in together, in the order they came, once. The chat goes on from there.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_says_before_it_read_what_came_back_is_answered_with_it() {
    let h = dispatching("dispatch-said-early");
    let hub = chat_with(&h, "lead").await;
    let cut = handed(&h, &hub, "[slow] 甲").await;
    wait_until(&h.solos, &cut, "at work", |e| has(e, "session.prompt")).await;
    stop(&h.solos).await;
    // Told of it, but Janus stops again before its agent is up.
    release(&h, "start-hold", "");
    let told = |solos: &Solos| {
        let said = data_of(&events(solos, &hub), "user.message");
        said.iter().filter(|d| d["handed"]["id"] == json!(cut)).count()
    };
    let again = || {
        let solos = served_solos(&h.dir, |_| {});
        solos.recover().unwrap();
        solos.follow_dispatched();
        solos
    };
    let solos = again();
    wait_until(&solos, &hub, "told", |_| told(&solos) == 1).await;
    stop(&solos).await;

    let solos = again();
    let before = turns_of(&events(&solos, &hub));
    let say = |text: &str| req(json!({ "type": "message", "member": "lead", "text": text }));
    request_to(&solos, &hub, &say("看看进展")).await.unwrap();
    std::fs::remove_file(h.dir.join("fake/start-hold")).unwrap();
    let last_reply = |e: &[Event]| {
        let last = data_of(e, "member.message").pop();
        last.and_then(|d| d["text"].as_str().map(str::to_string)).unwrap_or_default()
    };
    wait_until(&solos, &hub, "one reply to both", |e| {
        let said = last_reply(e);
        said.starts_with("回复：（Janus 送来的") && said.contains(&cut) && said.ends_with("\n\n看看进展")
    })
    .await;
    request_to(&solos, &hub, &say("还有吗")).await.unwrap();
    wait_until(&solos, &hub, "it goes on", |e| last_reply(e) == "回复：还有吗").await;
    assert_eq!((told(&solos), turns_of(&events(&solos, &hub))), (1, before + 2), "each is read once");
    stop(&solos).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The same piece of work sent back and forth with nothing new changed is held until the person says
/// something.
#[tokio::test(flavor = "multi_thread")]
async fn work_that_goes_in_circles_waits_for_the_person() {
    let h = dispatching("dispatch-circles");
    let hub = chat_with(&h, "lead").await;
    let id = handed(&h, &hub, "甲").await;
    let mut whys = vec!["done"];
    heard_is(&h, &hub, &id, &whys).await;
    let again = || call(&h, &hub, "send", json!({ "to": id, "text": "再看看" }));
    for _ in 1..janus_session::watch::LOOP_REPEAT {
        again().await.unwrap();
        whys.push("done");
        heard_is(&h, &hub, &id, &whys).await;
    }
    let refused = again().await.unwrap_err();
    assert!(refused.contains("没有新的改动"), "{refused}");
    act(&h, &hub, json!({ "type": "message", "member": "lead", "text": "再试一次" }));
    again().await.unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The chat that dispatched work deleted, the work stays with its copy, and nobody is told of it.
#[tokio::test(flavor = "multi_thread")]
async fn work_outlives_the_chat_that_dispatched_it() {
    let h = dispatching("dispatch-gone");
    let hub = chat_with(&h, "lead").await;
    let id = handed(&h, &hub, "[hold] 甲").await;
    write(&copy_of(&h, &id).join("half.txt"), "half\n");
    h.solos.delete_solo(&hub).await.unwrap();
    release(&h, "chat-go", "");
    wait_until(&h.solos, &id, "it goes on", |e| replied(e, "")).await;
    assert_eq!(std::fs::read_to_string(copy_of(&h, &id).join("half.txt")).unwrap(), "half\n");
    assert!(h.solos.k.db.record(&hub).unwrap().is_none(), "nothing brings the chat back");
    let _ = std::fs::remove_dir_all(&h.dir);
}
