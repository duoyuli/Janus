//! An Agent out of quota as the person meets it: in the inbox, on the record's page and by its
//! action. What stopping and going on do to the work is in the `janus-runs` and `janus-solos` flows.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_session::testkit::flow::{account, quota_out};
use janus_solos::testkit::chat;

fn asked(h: &Harness, run: &str) -> Vec<Value> {
    let inbox = serde_json::to_value(h.app.holding.inbox(Lang::Zh, now_ms()).unwrap()).unwrap();
    let mine = |e: &&Value| e["run"] == run && e["kind"] == "quota";
    inbox["pending"].as_array().unwrap().iter().filter(mine).cloned().collect()
}

/// A chat that broke off for quota has ended, and still asks: its entry's answer is the action, its
/// page offers the Agents that can take it over now, and settled it asks no more.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_out_of_quota_asks_in_the_inbox() {
    let h = harness("quota-inbox", &[("lead", false)], json!({}));
    account(&h, "other", "claude");
    let id = chat(&h.app.solos, "lead", "你好").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    assert!(asked(&h, &id).is_empty());
    quota_out(&h, "fake", true);
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "还有别的吗" }));
    wait_until(&h.app, &id, "it asks", |e| has(e, "quota.ran_out")).await;
    settle(&h.app, Duration::from_secs(20), || h.app.k.db.record(&id).unwrap().unwrap().status == RecordStatus::Failed)
        .await;

    let entry = asked(&h, &id).pop().expect("an entry in the inbox");
    let actions = entry["actions"].as_array().unwrap();
    assert_eq!(
        (actions.len(), &actions[0]["body"]["to"], &actions[1]["body"]["to"]),
        (2, &json!("other"), &Value::Null)
    );
    let view = h.app.pages.record_view(&id, None, Lang::Zh, Default::default()).unwrap().unwrap();
    let open = serde_json::to_value(&view.board).unwrap()["pending"][0].clone();
    assert_eq!(
        (&open["quota"]["choices"][0]["agent"], &open["quota"]["choices"][0]["sameKind"]),
        (&json!("other"), &json!(true))
    );
    assert_eq!(view.capsule.text, "额度用完");

    // The chat is not live any more: its action goes where the HTTP API takes it.
    let req = |body: Value| serde_json::from_value(body).unwrap();
    let mut wrong = actions[0]["body"].clone();
    wrong["to"] = json!("fake");
    assert!(matches!(h.app.holding.request_action(&id, &req(wrong)).await, Err(Refused::Invalid(_))));
    assert_eq!(asked(&h, &id).len(), 1, "a refused answer settles nothing");
    let team = json!({ "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "agent": "other" }] });
    let err = match h.app.holding.request_action(&id, &req(json!({ "type": "crew", "team": team }))).await {
        Err(Refused::Conflict(err)) => format!("{err}"),
        other => format!("{:?}", other.is_ok()),
    };
    assert!(err.contains("先选好怎么接着做"), "how it goes on comes first: {err}");
    h.app.holding.request_action(&id, &req(actions[0]["body"].clone())).await.unwrap();
    wait_until(&h.app, &id, "it goes on", |e| replied(e, "[Janus] 你上一轮没做完就停了")).await;
    assert!(asked(&h, &id).is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What Agent `fake` reports of its account from now on; `refused` is what a turn refused for quota says.
fn reports(h: &Harness, report: Value, refused: Value) {
    let file = json!({ "fake": { "report": report, "refused": refused } });
    std::fs::write(h.dir.join("fake/quota-status.json"), file.to_string()).unwrap();
}

/// A report as claude-agent-acp makes it, with `used` percent of the five hours used.
fn five_hours(used: i64) -> Value {
    json!({ "pools": [{ "poolId": "plan", "label": "Plan usage", "state": "available", "meters": [
        { "meterId": "five_hour", "label": "5-hour limit", "usedPercent": used, "window": "PT5H", "resetsAt": "2100-01-01T00:00:00Z", "status": "ok" },
    ] }] })
}

/// The first window's use on the settings page of Agent `fake`; null without a report.
async fn used(h: &Harness, lang: &str) -> Value {
    let (_, setup) = get(&h.app, &format!("/api/setup?lang={lang}")).await;
    let setup: Value = serde_json::from_str(&setup).unwrap();
    let agents = setup["agents"].as_array().unwrap();
    agents.iter().find(|a| a["id"] == "fake").unwrap()["quota"]["windows"][0]["used"].clone()
}

/// Wait until Janus keeps a report of Agent `fake` with `used` percent used.
async fn kept(h: &Harness, used: u64) {
    let read = || h.app.k.db.get_config(ConfigKind::AgentQuota, "fake").unwrap();
    let there = settle(&h.app, Duration::from_secs(20), || read().is_some_and(|q| q["windows"][0]["used"] == used));
    assert!(there.await, "{:?}", read());
}

/// The settings page tells how the account stands from the first session on and after each turn; the
/// card of one that ran out tells the reset time the refusal gave, and only while it gave one.
#[tokio::test(flavor = "multi_thread")]
async fn the_quota_left_is_read_through_a_session() {
    let h = harness("quota-left", &[("lead", false)], json!({}));
    account(&h, "other", "claude");
    reports(&h, five_hours(12), json!({ "poolId": "plan", "resetsAt": "2100-01-01T00:00:00Z" }));
    let id = chat(&h.app.solos, "lead", "你好").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    kept(&h, 12).await;
    assert_eq!(used(&h, "zh").await, "用了 12%");

    reports(&h, five_hours(40), json!({ "poolId": "plan", "resetsAt": "2100-01-01T00:00:00Z" }));
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "再问一句" }));
    kept(&h, 40).await;
    assert_eq!(used(&h, "en").await, "40% used");
    let told = serde_json::to_string(&events(&h.app, &id)).unwrap();
    assert!(!told.contains("five_hour"), "of the account, not in a record's log");

    let resets = |id: &str| {
        let view = h.app.pages.record_view(id, None, Lang::Zh, Default::default()).unwrap().unwrap();
        serde_json::to_value(&view.board).unwrap()["pending"][0]["quota"]["resets"].clone()
    };
    quota_out(&h, "fake", true);
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "还有别的吗" }));
    wait_until(&h.app, &id, "it asks", |e| has(e, "quota.ran_out")).await;
    let line = resets(&id);
    assert!(line.as_str().unwrap().starts_with("Fake 给的重置时间："), "{line}");
    let entry = asked(&h, &id).pop().expect("an entry in the inbox");
    assert!(!entry["text"].as_str().unwrap().contains("重置时间"), "{entry}");

    // Refused again, without a time.
    reports(&h, five_hours(40), json!({ "poolId": "plan" }));
    let again = chat(&h.app.solos, "lead", "你好").await;
    wait_until(&h.app, &again, "it asks", |e| has(e, "quota.ran_out")).await;
    assert_eq!((resets(&again), resets(&id)), (json!(""), json!("")));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// One that does not declare it is not asked; one that refuses, never answers or answers in another
/// shape shows nothing, and holds nothing up.
#[tokio::test(flavor = "multi_thread")]
async fn a_quota_that_cannot_be_read_holds_nothing_up() {
    let h = harness("quota-unread", &[("lead", false)], json!({}));
    let talk = async || {
        let id = chat(&h.app.solos, "lead", "你好").await;
        wait_until(&h.app, &id, "the reply", |e| replied(e, "你好")).await;
        assert_eq!(used(&h, "zh").await, Value::Null);
    };
    talk().await;
    assert!(!h.calls().contains("quota status"), "not declared, not asked");
    for (n, report) in
        [json!("fail"), json!("hang"), json!({ "windows": [] }), json!({ "pools": [] })].into_iter().enumerate()
    {
        reports(&h, report.clone(), Value::Null);
        talk().await;
        assert!(settle(&h.app, Duration::from_secs(20), || h.calls().matches("quota status").count() == n + 1).await);
        assert_eq!(used(&h, "zh").await, Value::Null, "{report}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Before something starts the page is told whose Agent is out and uses the suggested one unless the
/// person says otherwise; what is started runs on it, a chat and a team alike, and an Agent that
/// cannot take over is refused.
#[tokio::test(flavor = "multi_thread")]
async fn something_starts_on_another_agent_than_the_one_out_of_quota() {
    let h = harness("quota-start", &[("lead", false), ("m1", true)], json!({}));
    let one = json!({ "employee": "m1" });
    let team =
        json!({ "team": { "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "employee": "m1" }] } });
    let draft = async |body: Value| post_ok(&h, "/api/start/draft?lang=zh", body).await;
    assert_eq!(draft(json!({ "project": "ws", "who": team })).await["quota"], json!([]), "nobody is out");
    account(&h, "other", "claude");
    h.app.agents.ran_out("fake").unwrap();

    let d = draft(json!({ "project": "ws", "who": team })).await;
    assert_eq!((&d["quota"][0]["agent"]["id"], &d["quota"][0]["instead"]["agent"]), (&json!("fake"), &json!("other")));
    assert_eq!(d["quota"][0]["members"].as_array().unwrap().len(), 2, "both are on it");
    assert_eq!(d["swap"], json!({ "fake": "other" }));
    assert_eq!(draft(json!({ "project": "ws", "who": one, "swap": {} })).await["swap"], json!({}), "their own");
    // Only the Agent they work on now has to pass its check: an account with nothing left may not.
    let mut out = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    out["status"] = json!("error");
    h.app.k.db.put_config(ConfigKind::Agent, "fake", &out, now_ms()).unwrap();
    for who in [&one, &json!({ "agent": "fake" }), &team] {
        let on = async |swap: Value| {
            let d = draft(json!({ "project": "ws", "who": who, "swap": swap })).await;
            d["problems"].as_array().unwrap().len()
        };
        assert_eq!((on(json!({})).await, on(json!({ "fake": "other" })).await), (1, 0), "{who}");
    }

    let agents = |id: &str| -> Vec<String> {
        let row = h.app.k.db.record(id).unwrap().unwrap();
        let members = row.snapshot["members"].as_array().unwrap().clone();
        members.iter().map(|m| m["agent"].as_str().unwrap().to_string()).collect()
    };
    let start = async |who: &Value, swap: Value| {
        let body = json!({ "project": "ws", "who": who, "text": "你好", "swap": swap });
        post(&h.app, "/api/start", body).await
    };
    let swap = json!({ "fake": "other" });
    for (who, on) in
        [(&one, vec!["other"]), (&json!({ "agent": "fake" }), vec!["other"]), (&team, vec!["other", "other"])]
    {
        let (status, made) = start(who, swap.clone()).await;
        assert_eq!(status, 200, "{made}");
        assert_eq!(agents(made["id"].as_str().unwrap()), on, "{who}");
        assert_eq!(start(who, json!({ "fake": "nobody" })).await.0, 400, "{who}");
    }
    let (_, made) = start(&one, json!({})).await;
    assert_eq!(agents(made["id"].as_str().unwrap()), ["fake"]);
    assert_eq!(h.app.library.employee("m1").unwrap().agent, "fake", "the digital employee stays as it is");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The steward's conversation says that an Agent it handed something to goes on once its quota is back and somebody
/// says more: a restart in that turn is told, one while it still waits is not.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_once_the_quota_is_back_is_told_the_steward() {
    use super::steward::{say, with_steward};
    use janus_steward::store::projects::TeamMessageKind;
    use janus_steward::store::{MessageKind, StewardDb};
    use janus_steward::testkit::TestStewardDb;
    let mut h = super::steward_named::notes("quota-steward-restart");
    let told = |h: &Harness, kind: TeamMessageKind| {
        let all = h.app.k.db.messages(0).unwrap().into_iter().filter(|m| m.kind == MessageKind::Team);
        all.filter(|m| h.app.k.db.team_message(&m.id).unwrap().is_some_and(|t| t.kind == kind)).count()
    };
    let restarted = async |h: &mut Harness| {
        stop(&h.app).await;
        h.app = served_app(&h.dir, |_| {});
        h.app.recover().unwrap();
        with_steward(h);
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    let send = async |h: &Harness, id: &str, text: &str| {
        say(&h.app, &format!("{text}\ncall send {}", json!({ "to": id, "text": text }))).await
    };
    quota_out(&h, "fake", true);
    say(&h.app, &format!("call dispatch {}", json!({ "project": "笔记", "to": "Fake", "goal": "理一理" }))).await;
    let id = super::steward_named::last(&h);
    eventually("it ran out", || told(&h, TeamMessageKind::OutOfQuota) == 1).await;
    send(&h, &id, "好了吗").await;
    eventually("it ran out again", || told(&h, TeamMessageKind::OutOfQuota) == 2).await;
    restarted(&mut h).await;
    assert_eq!(told(&h, TeamMessageKind::Failed), 0, "it waits for the quota");

    quota_out(&h, "fake", false);
    let begun = |h: &Harness| data_of(&events(&h.app, &id), "session.prompt").len();
    let before = begun(&h);
    send(&h, &id, "额度有了，接着理 [slow]").await;
    wait_until(&h.app, &id, "at work", |_| begun(&h) > before).await;
    for _ in 0..2 {
        restarted(&mut h).await;
        assert_eq!(told(&h, TeamMessageKind::Failed), 1);
    }
    assert!(!has(&events(&h.app, &id), "quota.settled"), "the wait was open all along");
    let _ = std::fs::remove_dir_all(&h.dir);
}
