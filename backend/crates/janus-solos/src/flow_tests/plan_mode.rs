//! A chat in its agent's plan mode (`janus_session::plan_mode`): the plan it hands over and the person's word on it,
//! what the chat keeps of the mode, and who never has one.

use super::background::{finish, gone, idle, pid};
use super::*;
use crate::testkit::{chat, new_loop, restart};
use janus_agents::kinds::AgentKind;
use janus_base::process::is_running;
use janus_model::chat::NewChat;
use janus_model::who::One;
use janus_session::action::ActionReply;

/// The Solos with Agent `id` of `kind`, whose own plan mode was read from a session of its own, as a check does.
fn with_planner(name: &str, id: &str, kind: &str) -> Harness {
    let h = harness(name, &[("lead", false), ("m1", true)], json!({}));
    std::fs::write(h.dir.join("fake/plan-mode"), "").unwrap();
    account(&h, id, kind);
    let select = |id: &str, values: &[&str]| {
        let options: Vec<Value> = values.iter().map(|v| json!({ "value": v, "name": v })).collect();
        json!({ "id": id, "name": id, "category": id, "type": "select", "currentValue": values[0], "options": options })
    };
    let listed = match kind {
        "claude" => vec![select("mode", &["default", "acceptEdits", "plan", "bypassPermissions"])],
        "codex" => vec![select("mode", &["read-only", "full"]), select("collaboration_mode", &["default", "plan"])],
        "antigravity" => vec![select("mode", &["default", "accept-edits", "auto", "plan"])],
        _ => vec![],
    };
    let opened = json!({ "configOptions": listed });
    let mut options = janus_agents::session_options::session_options(&opened);
    janus_agents::session_options::offer_opening_modes(&mut options, AgentKind::parse(kind).unwrap());
    let mut agent = stored_agent(&h, id);
    agent["options"] = options;
    h.solos.k.db.put_config(ConfigKind::Agent, id, &agent, now_ms()).unwrap();
    h
}

/// The pick that has a chat on an agent of `kind` plan.
fn plan_pick(kind: &str) -> Value {
    json!({ match kind { "codex" => "collaboration_mode", "claude" => "mode", _ => "plan-mode" }: "plan" })
}

/// A chat with Agent `id` opened with `picks`.
async fn open(h: &Harness, id: &str, picks: Value) -> String {
    let Value::Object(controls) = picks else { unreachable!() };
    h.solos.create_chat(NewChat { who: One::Agent(id.into()), controls, ..NewChat::default() }).await.unwrap()
}

fn say(h: &Harness, id: &str, text: &str) {
    act(h, id, json!({ "type": "message", "member": "lead", "text": text }));
}

/// Whether the agent said `text`.
fn said(evs: &[Event], text: &str) -> bool {
    evs.iter().any(|e| e.kind == "member.message" && e.text.contains(text))
}

/// The plans handed over in chat `id` so far.
fn plans(h: &Harness, id: &str) -> Vec<Value> {
    data_of(&events(&h.solos, id), "approval.requested").into_iter().filter(|d| d["plan"].is_object()).collect()
}

/// The `n`th plan of chat `id`, once it is there.
async fn plan(h: &Harness, id: &str, n: usize) -> Value {
    wait_until(&h.solos, id, "the plan", |e| {
        data_of(e, "approval.requested").iter().filter(|d| d["plan"].is_object()).count() >= n
    })
    .await;
    plans(h, id).remove(n - 1)
}

/// The person's answer to `plan`: its option that is `answer`, with `note`.
fn answer(h: &Harness, id: &str, plan: &Value, answer: &str, note: &str) {
    let o =
        plan["options"].as_array().unwrap().iter().find(|o| o["plan"] == answer).unwrap_or_else(|| panic!("{plan}"));
    let allow = o["kind"].as_str().unwrap().starts_with("allow");
    act(
        h,
        id,
        json!({ "type": "approve", "key": plan["key"], "member": "lead", "allow": allow,
        "option": o["optionId"], "label": o["name"], "note": note }),
    );
}

/// The file `name` in chat `id`'s own directory.
fn file(h: &Harness, id: &str, name: &str) -> Option<String> {
    let dir = h.solos.solo(id).unwrap().hub.workdir.clone();
    std::fs::read_to_string(dir.join(name)).ok()
}

/// The control values chat `id`'s next session opens with.
fn kept(h: &Harness, id: &str) -> Value {
    let row = h.solos.k.db.record(id).unwrap().unwrap();
    row.snapshot["members"][0]["session"].clone()
}

/// In a chat in its agent's plan mode the person reads the whole plan, has it changed, and approves it: no file
/// is touched before that, and it goes on in the mode the agent says, which a chat loaded again is in too.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_is_changed_and_approved_before_any_file_is() {
    for (kind, approve, goes_on) in [
        ("claude", "approve_auto", json!({ "mode": "auto" })),
        ("codex", "approve", json!({})),
        ("grok", "approve", json!({})),
    ] {
        let h = with_planner(&format!("plan-{kind}"), "planner", kind);
        let id = open(&h, "planner", plan_pick(kind)).await;
        say(&h, &id, "写一句问候 [change:hello.txt]");
        let first = plan(&h, &id, 1).await;
        assert!(first["plan"]["text"].as_str().unwrap().contains("1. 写一句问候"), "{kind}: {first}");
        assert!(first["rawInput"].is_null() && first["command"] == "", "{kind}: said once: {first}");
        assert_eq!(file(&h, &id, "hello.txt"), None, "{kind}");

        answer(&h, &id, &first, "revise", "换成英文");
        let second = plan(&h, &id, 2).await;
        assert!(second["plan"]["text"].as_str().unwrap().contains("换成英文"), "{kind}: {second}");
        let evs = events(&h.solos, &id);
        let denied = data_of(&evs, "approval.denied");
        assert_eq!((denied.len(), &denied[0]["note"]), (1, &json!("换成英文")), "{kind}");
        let posted = evs.iter().filter(|e| e.kind == "user.message" && e.text.contains("换成英文")).count();
        assert_eq!(posted, 1, "{kind}: what to change is a message of theirs, once");
        assert_eq!(file(&h, &id, "hello.txt"), None, "{kind}: it still plans");
        assert!(janus_agents::plan_mode::plans(&kept(&h, &id)), "{kind}: {}", kept(&h, &id));

        answer(&h, &id, &second, approve, "");
        wait_until(&h.solos, &id, "the change", |e| said(e, "改好了")).await;
        assert!(file(&h, &id, "hello.txt").unwrap().contains("换成英文"), "{kind}");
        assert!(!janus_agents::plan_mode::plans(&kept(&h, &id)), "{kind}: {}", kept(&h, &id));
        assert_eq!(kept(&h, &id), goes_on, "{kind}");

        restart(&h.solos, &id).await;
        let body = json!({ "type": "message", "member": "lead", "text": "再写一份 [change:again.txt]" });
        assert!(matches!(request(&h, &id, &req(body)).await, Ok(ActionReply::Done)));
        wait_until(&h.solos, &id, "the change after it", |e| said(e, "改好了 again.txt")).await;
        assert_eq!(plans(&h, &id).len(), 2, "{kind}: loaded again it does not plan");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// An answer the plan does not offer is refused, and the plan waits on: nobody but the person says what the agent
/// goes on in.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_takes_only_an_answer_it_offers() {
    let h = with_planner("plan-offered", "planner", "claude");
    let id = open(&h, "planner", plan_pick("claude")).await;
    say(&h, &id, "写一句问候 [change:hello.txt]");
    let asked = plan(&h, &id, 1).await;
    let option = |answer: &str| {
        asked["options"].as_array().unwrap().iter().find(|o| o["plan"] == answer).unwrap()["optionId"].clone()
    };
    for (allow, option) in [
        (true, Value::Null),
        (true, json!("nope")),
        (false, json!("nope")),
        (true, option("revise")),
        (false, option("approve_auto")),
    ] {
        let body = json!({ "type": "approve", "key": asked["key"], "member": "lead", "allow": allow, "option": option, "note": "改" });
        let said = h.solos.solo_action(&h.solos.solo(&id).unwrap(), &action_of(body));
        assert!(said.is_err(), "{allow} {option}");
    }
    let evs = events(&h.solos, &id);
    assert!(!has(&evs, "approval.granted") && !has(&evs, "approval.denied"), "nothing is decided");
    assert!(!evs.iter().any(|e| e.kind == "user.message" && e.text == "改"), "and nothing is sent");
    assert_eq!(file(&h, &id, "hello.txt"), None);
    answer(&h, &id, &asked, "approve_auto", "");
    wait_until(&h.solos, &id, "the change", |e| said(e, "改好了")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A plan given up changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_given_up_changes_nothing() {
    for (kind, no) in [("claude", "revise"), ("codex", "revise"), ("grok", "drop")] {
        let h = with_planner(&format!("plan-no-{kind}"), "planner", kind);
        let id = open(&h, "planner", plan_pick(kind)).await;
        say(&h, &id, "写一句问候 [change:hello.txt]");
        answer(&h, &id, &plan(&h, &id, 1).await, no, "");
        let solo = h.solos.solo(&id).unwrap();
        let over = || !solo.hub.st.lock().unwrap().main.in_turn();
        assert!(settle(&h.solos, Duration::from_secs(10), over).await, "{kind}: the turn ends");
        assert_eq!((file(&h, &id, "hello.txt"), plans(&h, &id).len()), (None, 1), "{kind}");
        assert_eq!(janus_agents::plan_mode::plans(&kept(&h, &id)), kind != "grok", "{kind}: where the agent leaves it");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// Stopped or lost to a restart while its plan waits, a chat approves nothing, and plans on when it goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_stopped_while_its_plan_waits_still_plans() {
    for kind in ["claude", "codex", "grok"] {
        let h = with_planner(&format!("plan-stop-{kind}"), "planner", kind);
        let id = open(&h, "planner", plan_pick(kind)).await;
        say(&h, &id, "写一句问候 [change:hello.txt]");
        let asked = plan(&h, &id, 1).await;
        act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
        wait_until(&h.solos, &id, "the request withdrawn", |e| has(e, "decision.withdrawn")).await;
        let late = json!({ "type": "approve", "key": asked["key"], "member": "lead", "allow": true });
        assert!(h.solos.solo_action(&h.solos.solo(&id).unwrap(), &action_of(late)).is_err(), "{kind}");

        say(&h, &id, "加个感叹号");
        plan(&h, &id, 2).await;
        restart(&h.solos, &id).await;
        let body = json!({ "type": "message", "member": "lead", "text": "重新来 [change:hello.txt]" });
        assert!(matches!(request(&h, &id, &req(body)).await, Ok(ActionReply::Done)));
        let third = plan(&h, &id, 3).await;
        assert!(third["plan"]["text"].as_str().unwrap().contains("重新来"), "{kind}: {third}");
        assert_eq!(file(&h, &id, "hello.txt"), None, "{kind}");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// A chat is switched to the plan mode while it is open, is in it when it is loaded again, and passes it on to no
/// other chat. One on Antigravity that never asks is switched beside that, and goes on not asking.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_switched_to_plan_keeps_it_for_itself() {
    for (kind, control, via) in [
        ("claude", "mode", "config"),
        ("codex", "collaboration_mode", "config"),
        ("grok", "plan-mode", "mode"),
        ("antigravity", "plan-mode", "mode"),
    ] {
        let h = with_planner(&format!("plan-switch-{kind}"), "planner", kind);
        let id = open(&h, "planner", json!({})).await;
        say(&h, &id, "你好");
        wait_until(&h.solos, &id, "the first reply", |e| replied(e, "你好")).await;
        let before = kept(&h, &id);
        assert!(!janus_agents::plan_mode::plans(&before), "{kind}: no chat plans by itself: {before}");
        let to = |value: &str| {
            act(&h, &id, json!({ "type": "control", "member": "lead", "id": control, "value": value, "via": via }))
        };
        to("plan");
        wait_until(&h.solos, &id, "the switch", |e| has(e, "session.control")).await;
        assert!(janus_agents::plan_mode::plans(&kept(&h, &id)), "{kind}: {}", kept(&h, &id));
        restart(&h.solos, &id).await;
        let body = json!({ "type": "message", "member": "lead", "text": "写一句 [change:hello.txt]" });
        assert!(matches!(request(&h, &id, &req(body)).await, Ok(ActionReply::Done)));
        let written = || h.calls().contains("plan written");
        assert!(settle(&h.solos, Duration::from_secs(10), written).await, "{kind}: {}", h.calls());
        assert_eq!(file(&h, &id, "hello.txt"), None, "{kind}");

        let next = open(&h, "planner", json!({})).await;
        assert_eq!(kept(&h, &next), before, "{kind}: a new chat is as this one began");
        if kind == "antigravity" {
            assert!(!h.calls().contains(" asks"), "it goes on not asking: {}", h.calls());
            to("default");
            wait_until(&h.solos, &id, "the switch back", |e| count(e, "session.control") >= 2).await;
            assert_eq!(kept(&h, &id), before);
        }
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// Only a chat plans: a Loop cannot be switched to it, and an employee with it among its settings opens in none,
/// in a chat of theirs too until the person picks it.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_else_plans() {
    let h = with_planner("plan-others", "planner", "claude");
    for who in ["lead", "m1"] {
        on_agent(&h, who, "planner");
        let mut e = h.solos.k.db.get_config(ConfigKind::Employee, who).unwrap().unwrap();
        e["session"] = json!({ "mode": "plan" });
        h.solos.k.db.put_config(ConfigKind::Employee, who, &e, now_ms()).unwrap();
    }
    let (_, solo) = new_loop(&h.solos, "看看 CI", Value::Null, true).await;
    wait_until(&h.solos, &solo, "the wake", |e| has(e, "loop.slept")).await;
    assert!(!janus_agents::plan_mode::plans(&kept(&h, &solo)), "{}", kept(&h, &solo));
    let r = h.solos.solo(&solo).unwrap();
    let to_plan = json!({ "type": "control", "member": "lead", "id": "mode", "value": "plan", "via": "config" });
    let _ = h.solos.solo_action(&r, &action_of(to_plan));
    let refused = || data_of(&events(&h.solos, &solo), "session.control").iter().any(|d| d["failed"] == true);
    assert!(
        settle(&h.solos, Duration::from_secs(10), refused).await,
        "{:?}",
        data_of(&events(&h.solos, &solo), "session.control")
    );

    let own = chat(&h.solos, "m1", "你好").await;
    wait_until(&h.solos, &own, "the reply", |e| replied(e, "你好")).await;
    assert!(!janus_agents::plan_mode::plans(&kept(&h, &own)), "{}", kept(&h, &own));
    assert!(!h.calls().contains("set mode \"plan\""), "{}", h.calls());
    let Value::Object(controls) = json!({ "mode": "plan" }) else { unreachable!() };
    let picked = NewChat { who: One::Employee("m1".into()), controls, ..NewChat::default() };
    let picked = h.solos.create_chat(picked).await.unwrap();
    assert_eq!(kept(&h, &picked)["mode"], "plan", "picked for this one chat");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the chat left running goes on while a plan waits on the person, each command stopped by itself: the plan still
/// waits, and is carried out once approved.
#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_plan_leaves_the_background_commands_to_the_person() {
    for kind in ["claude", "codex", "grok"] {
        let h = with_planner(&format!("plan-bg-{kind}"), "planner", kind);
        let id = open(&h, "planner", plan_pick(kind)).await;
        say(&h, &id, "[bg:one] [bg:two]");
        wait_until(&h.solos, &id, "both running", |e| count(e, "background.started") == 2 && idle(e)).await;
        say(&h, &id, "写一句问候 [change:hello.txt]");
        let first = plan(&h, &id, 1).await;
        act(&h, &id, json!({ "type": "stopBackground", "member": "lead", "id": "task-one" }));
        wait_until(&h.solos, &id, "one stopped", |e| has(e, "background.ended")).await;
        gone("its process", pid(&h, "one")).await;
        let evs = events(&h.solos, &id);
        assert!(is_running(pid(&h, "two")), "{kind}");
        assert!(!has(&evs, "approval.resolved") && file(&h, &id, "hello.txt").is_none(), "{kind}: the plan waits");
        let yes = if kind == "claude" { "approve_auto" } else { "approve" };
        answer(&h, &id, &first, yes, "");
        wait_until(&h.solos, &id, "the plan carried out", |e| said(e, "改好了 hello.txt") && idle(e)).await;
        assert!(is_running(pid(&h, "two")), "{kind}: it outlives that turn too");
        finish(&h, "two", "");
        wait_until(&h.solos, &id, "the other over", |e| count(e, "background.ended") == 2).await;
    }
}

/// What the person says as they approve a plan joins the turn that carries it out: it does not wait for its end.
#[tokio::test]
async fn words_with_an_approved_plan_join_the_turn() {
    let h = with_planner("plan-words", "planner", "claude");
    for file in ["steer", "plan-hold"] {
        std::fs::write(h.dir.join("fake").join(file), "").unwrap();
    }
    let id = open(&h, "planner", plan_pick("claude")).await;
    for n in 1..=3 {
        say(&h, &id, &format!("写一句问候 [change:{n}.txt]"));
        answer(&h, &id, &plan(&h, &id, n).await, "approve_auto", &format!("第 {n} 次：也更新测试"));
        let joined = || h.calls().lines().any(|l| l == format!("steer 第 {n} 次：也更新测试"));
        assert!(settle(&h.solos, Duration::from_secs(10), joined).await, "{n}: {}", h.calls());
        std::fs::remove_file(h.dir.join("fake/plan-hold")).unwrap();
        wait_until(&h.solos, &id, "the change", |e| said(e, &format!("改好了 {n}.txt")) && idle(e)).await;
        std::fs::write(h.dir.join("fake/plan-hold"), "").unwrap();
        let to = json!({ "type": "control", "member": "lead", "id": "mode", "value": "plan", "via": "config" });
        act(&h, &id, to);
        wait_until(&h.solos, &id, "it plans again", |e| count(e, "session.control") == 2 * n).await;
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Two say at the same moment what to change in a plan: one of them answers it, and what the other said reaches the
/// agent with the next message instead of staying on its way for good.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_said_to_a_plan_just_answered_is_not_lost() {
    let h = with_planner("plan-two", "planner", "claude");
    let id = open(&h, "planner", plan_pick("claude")).await;
    say(&h, &id, "写一句问候 [change:hello.txt]");
    for n in 1..=4 {
        let asked = plan(&h, &id, n).await;
        let o = asked["options"].as_array().unwrap().iter().find(|o| o["plan"] == "revise").unwrap();
        let word = |note: String| {
            action_of(json!({ "type": "approve", "key": asked["key"], "member": "lead", "allow": false,
                "option": o["optionId"], "label": o["name"], "note": note }))
        };
        let (solo, at_once) = (h.solos.solo(&id).unwrap(), std::sync::Barrier::new(2));
        std::thread::scope(|s| {
            for who in ["甲", "乙"] {
                let (solo, at_once, word, h) = (&solo, &at_once, word(format!("{who}说第 {n} 版")), &h);
                s.spawn(move || {
                    at_once.wait();
                    let _ = h.solos.solo_action(solo, &word);
                });
            }
        });
    }
    plan(&h, &id, 5).await;
    let evs = events(&h.solos, &id);
    let went: Vec<Value> = data_of(&evs, "message.routed").into_iter().map(|d| d["id"].clone()).collect();
    for m in data_of(&evs, "user.message") {
        assert!(went.contains(&m["id"]), "nobody has it: {m}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}
