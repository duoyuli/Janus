//! Flow tests of the agents an agent hands work to by itself: one line each in the conversation that started
//! them, all they did a click away, and next to nothing of it on record.

use super::*;
use janus_base::paths::Written;
use janus_session::converse::Conversant;
use janus_solos::testkit::chat;

/// The lines of subagents the conversation of `solo` draws with every turn open, in order.
async fn kids(h: &Harness, solo: &str) -> Vec<Value> {
    let (_, body) = get(&h.app, &format!("/api/solos/{solo}/view?session=member:lead&events=1&detail=1&lang=zh")).await;
    let shown: Value = serde_json::from_str(&body).unwrap();
    let lines = shown["lines"].as_object().unwrap();
    let mut all: Vec<(i64, Value)> = lines
        .iter()
        .filter(|(_, l)| l["kind"] == "subagent")
        .map(|(seq, l)| (seq.parse().unwrap(), l.clone()))
        .collect();
    all.sort_by_key(|(seq, _)| *seq);
    all.into_iter().map(|(_, l)| l).collect()
}

/// The opened page of subagent `id` of `solo`, every call shown.
async fn opened(h: &Harness, solo: &str, id: &str) -> Value {
    let path = format!("/api/solos/{solo}/subagents/{id}/view?session=member:lead&events=1&detail=1&lang=zh");
    let (status, body) = get(&h.app, &path).await;
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).unwrap()
}

/// What a page's conversation says, its calls by what they ran.
fn said(page: &Value) -> Vec<String> {
    let events = page["events"].as_array().unwrap().iter();
    events
        .map(|e| {
            let d = &e["data"];
            ["text", "input", "title", "name"].iter().find_map(|k| d[*k].as_str()).unwrap_or_default().to_string()
        })
        .collect()
}

fn on_record(h: &Harness, solo: &str, kind: &str) -> Vec<Value> {
    events(&h.app, solo).into_iter().filter(|e| e.kind.as_str() == kind).filter_map(|e| e.data).collect()
}

/// Say `text` in a new chat and wait until `n` subagents are in their last step.
async fn at_work(h: &Harness, text: &str, n: usize) -> String {
    let id = chat(&h.app.solos, "m1", text).await;
    let mut shown = vec![];
    for _ in 0..600 {
        shown = kids(h, &id).await;
        let busy = shown.iter().filter(|k| k["doing"].as_str().is_some_and(|d| d.contains("pytest"))).count();
        if busy == n {
            return id;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no {n} subagents at work: {shown:?}");
}

/// Two at once are two lines that say what each does now and, over, how long it took and what it answered. What
/// they said and did is on their own pages and nowhere in the conversation or its record; each page is read only,
/// and the same after a restart, read back from the agent once.
#[tokio::test(flavor = "multi_thread")]
async fn subagents_are_lines_that_open_to_all_they_did() {
    let mut h = harness("kids-two", &[("lead", false), ("m1", true)], json!({}));
    let id = at_work(&h, "[kids:two] 查一下", 2).await;
    let lines = kids(&h, &id).await;
    let drawn = |p: &Value| p["lines"].as_object().unwrap().values().filter(|l| l["kind"] == "subagent").count();
    assert_eq!(drawn(&page(&h, &id).await), 2, "in view while they work, the turn folded or not");
    assert_eq!(
        lines.iter().map(|k| (k["name"].as_str().unwrap(), k["state"].as_str().unwrap())).collect::<Vec<_>>(),
        [("查还有哪些列表用了同样的排序", "running"), ("看看测试怎么跑", "running")]
    );
    assert_eq!((&lines[0]["doing"], &lines[0]["opens"]), (&json!("正在运行 pytest -q"), &json!(true)));
    let first = lines[0]["id"].as_str().unwrap().to_string();
    // Open while it is at it: as far as it got.
    let now = opened(&h, &id, &first).await;
    assert_eq!(now["readOnly"], true);
    assert_eq!(now["sessions"]["member:lead"]["busy"], true);
    assert!(said(&now).iter().any(|s| s == "pytest -q"), "{:?}", said(&now));

    release(&h, "kids-go", "");
    wait_until(&h.app, &id, "the reply", |e| replied(e, "[kids:two]")).await;
    let lines = kids(&h, &id).await;
    assert_eq!(lines.len(), 2);
    for k in &lines {
        assert_eq!(k["state"], "done", "{k}");
        assert!(k["said"].as_str().unwrap().ends_with("查完了，一共 3 处。") && k["took"].is_string(), "{k}");
        assert!(k["doing"].is_null() && k["badge"].is_null(), "{k}");
    }
    let main = page(&h, &id).await;
    assert_eq!(drawn(&main), 0, "folded with their turn");
    let all = main["lines"].to_string() + &main["events"].to_string();
    assert!(!all.contains("先想想") && !all.contains("pytest"), "nothing of theirs in the conversation");
    assert!(all.contains("回复：") && main["sessions"].to_string().contains("派出 2 个子 Agent"), "{main}");
    let log = events(&h.app, &id);
    assert!(!log.iter().any(|e| has(std::slice::from_ref(e), "tool.call")), "nor on record");
    assert_eq!((on_record(&h, &id, "subagent.spawned").len(), on_record(&h, &id, "subagent.ended").len()), (2, 2));

    let whole = said(&opened(&h, &id, &first).await);
    assert!(whole[0].starts_with("查还有哪些列表用了同样的排序，"), "what it was told: {whole:?}");
    assert_eq!(whole.last().unwrap(), "查还有哪些列表用了同样的排序：查完了，一共 3 处。");

    // The other page knows nothing of this one, and there is none of an id nobody gave.
    let other = lines[1]["id"].as_str().unwrap();
    assert!(!said(&opened(&h, &id, other).await).iter().any(|s| s.contains("排序")));
    let (status, _) = get(&h.app, &format!("/api/solos/{id}/subagents/nobody/view?session=member:lead")).await;
    assert_eq!(status, 404);

    stop(&h.app).await;
    h.app = restart_service(&h);
    assert_eq!(kids(&h, &id).await, lines, "the same lines");
    let again = said(&opened(&h, &id, &first).await);
    assert_eq!(again, whole, "read back from the agent");
    opened(&h, &id, &first).await;
    assert_eq!(h.calls().matches(&format!("read {first}")).count(), 1, "once");
    let _ = std::fs::remove_dir_all(&h.dir);
}

fn restart_service(h: &Harness) -> Arc<App> {
    served_app(&h.dir, |_| {})
}

/// The chat goes on in its session after a restart: the lines of before stay and still open to all they did.
#[tokio::test(flavor = "multi_thread")]
async fn subagents_still_open_once_the_session_is_gone_back_into() {
    let mut h = harness("kids-reopened", &[("lead", false), ("m1", true)], json!({}));
    let id = at_work(&h, "[kids:two] 查一下", 2).await;
    release(&h, "kids-go", "");
    wait_until(&h.app, &id, "the reply", |e| replied(e, "[kids:two]")).await;
    let lines = kids(&h, &id).await;
    let first = lines[0]["id"].as_str().unwrap().to_string();
    let whole = said(&opened(&h, &id, &first).await);

    stop(&h.app).await;
    h.app = restart_service(&h);
    let body = json!({ "type": "message", "member": "lead", "text": "还在吗" });
    h.app.holding.request_action(&id, &req(body)).await.unwrap();
    wait_until(&h.app, &id, "the reply after reopening", |e| replied(e, "还在吗")).await;
    assert!(h.calls().contains("asked session/resume"));
    assert!(on_record(&h, &id, "session.replaced").is_empty());
    assert_eq!(kids(&h, &id).await, lines, "nothing added, nothing gone");
    assert_eq!(said(&opened(&h, &id, &first).await), whole);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Its agent cannot replay it any more: the page says so and has what it was told and its answer.
#[tokio::test(flavor = "multi_thread")]
async fn one_its_agent_lost_shows_what_is_on_record() {
    let mut h = harness("kids-lost", &[("lead", false), ("m1", true)], json!({}));
    let id = at_work(&h, "[kids:two] 查一下", 2).await;
    release(&h, "kids-go", "");
    wait_until(&h.app, &id, "the reply", |e| replied(e, "[kids:two]")).await;
    let first = kids(&h, &id).await[0]["id"].as_str().unwrap().to_string();
    stop(&h.app).await;
    h.app = restart_service(&h);
    release(&h, "read-fails", "");
    let shown = said(&opened(&h, &id, &first).await);
    assert_eq!(shown.len(), 3, "{shown:?}");
    assert!(shown[0].starts_with("查还有") && shown[1].starts_with("它的过程没有读出来"), "{shown:?}");
    assert!(shown[2].ends_with("一共 3 处。"), "{shown:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Stopping the turn stops them: each says so, and so does one that failed.
#[tokio::test(flavor = "multi_thread")]
async fn stopping_the_turn_stops_its_subagents() {
    let h = harness("kids-stop", &[("lead", false), ("m1", true)], json!({}));
    let id = at_work(&h, "[kids:nest] 查一下", 1).await;
    act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.app, &id, "both ended", |e| e.iter().filter(|e| e.kind.as_str() == "subagent.ended").count() == 2)
        .await;
    let line = kids(&h, &id).await.remove(0);
    assert_eq!((&line["state"], &line["badge"]["text"]), (&json!("stopped"), &json!("已停止")));
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[kids:fail] 再查" }));
    release(&h, "kids-go", "");
    wait_until(&h.app, &id, "the reply", |e| replied(e, "[kids:fail]")).await;
    let line = kids(&h, &id).await.pop().unwrap();
    assert_eq!((&line["state"], &line["badge"]["tone"]), (&json!("failed"), &json!("red")));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// On an agent whose subagents go on once its turn is over (OpenCode): what they do and how they end still arrives, the
/// chat neither rests nor closes meanwhile, and the person can stop them.
#[tokio::test(flavor = "multi_thread")]
async fn some_go_on_after_the_turn() {
    let h = harness("kids-on", &[("lead", false), ("m1", true)], json!({}));
    let agent = janus_agents::testkit::test_agent(
        "oc",
        "opencode",
        json!({ "env": { "FAKE_DIR": h.dir.join("fake").written() }, "options": { "controls": [] } }),
    );
    h.app.k.db.put_config(ConfigKind::Agent, "oc", &agent, now_ms()).unwrap();
    let mut who = h.app.k.db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
    who["agent"] = json!("oc");
    h.app.k.db.put_config(ConfigKind::Employee, "m1", &who, now_ms()).unwrap();
    let mode = async |id: &str| -> Value {
        let (_, body) = get(&h.app, &format!("/api/solos/{id}/view?session=member:lead&lang=zh")).await;
        serde_json::from_str::<Value>(&body).unwrap()["sessions"]["member:lead"]["mode"].clone()
    };
    let over = |n: usize| move |e: &[Event]| e.iter().filter(|e| e.kind.as_str() == "subagent.ended").count() == n;

    let id = at_work(&h, "[kids:on] 慢慢查", 1).await;
    wait_until(&h.app, &id, "the reply", |e| replied(e, "[kids:on]")).await;
    assert_eq!(kids(&h, &id).await[0]["state"], "running");
    let shown = mode(&id).await;
    assert_eq!((&shown["state"], &shown["buttons"][0]["label"]), (&json!("子 Agent 还在做"), &json!("停止子 Agent")));
    let solo = h.app.solos.solo(&id).unwrap();
    assert!(!solo.parkable(), "it would take them along");
    release(&h, "kids-go", "");
    wait_until(&h.app, &id, "it is done", over(1)).await;
    let line = kids(&h, &id).await.remove(0);
    assert_eq!((&line["state"], &line["said"]), (&json!("done"), &json!("慢慢查完了。")));
    assert_eq!(mode(&id).await["state"], "等你回话");
    assert!(solo.parkable());

    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[bg:web] [kids:on] 再来" }));
    let waits = |e: &[Event]| {
        e.iter().filter(|e| e.kind.as_str() == "member.status" && e.text.contains("等待你的消息")).count() == 2
    };
    wait_until(&h.app, &id, "the second turn over", waits).await;
    assert_eq!(mode(&id).await["buttons"][0]["label"], "停止子 Agent 和后台命令", "it says all it stops");
    act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.app, &id, "stopped", over(2)).await;
    assert_eq!(kids(&h, &id).await[1]["state"], "stopped");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A waiting message sent now stops the turn it waited for, and the subagents of that turn with it, also those of an
/// agent that leaves them at work when a turn is cancelled.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_now_stops_the_subagents_of_the_turn() {
    let h = harness("kids-now", &[("lead", false), ("m1", true)], json!({}));
    let mut fake = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    fake["kind"] = json!("opencode");
    h.app.k.db.put_config(ConfigKind::Agent, "fake", &fake, now_ms()).unwrap();
    let id = at_work(&h, "[kids:on] 慢慢查", 1).await;
    wait_until(&h.app, &id, "the turn over", |e| replied(e, "[kids:on]")).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[slow] 一边等" }));
    wait_until(&h.app, &id, "the next turn", |e| e.iter().filter(|e| e.kind == "session.prompt").count() == 2).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "先看这个" }));
    let queued = |e: &[Event]| {
        let of = e.iter().filter(|e| e.kind == "message.routed").filter_map(|e| e.data.as_ref());
        of.into_iter().find(|d| d["delivery"] == "queued").map(|d| d["id"].clone())
    };
    wait_until(&h.app, &id, "queued", |e| queued(e).is_some()).await;
    let now = json!({ "type": "sendNow", "member": "lead", "id": queued(&events(&h.app, &id)) });
    assert!(matches!(h.app.holding.request_action(&id, &req(now)).await, Ok(janus_session::action::ActionReply::Done)));
    wait_until(&h.app, &id, "the message in", |e| replied(e, "先看这个")).await;
    wait_until(&h.app, &id, "the subagent stopped", |e| has(e, "subagent.ended")).await;
    assert_eq!(kids(&h, &id).await[0]["state"], "stopped");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// One handed work on: the conversation shows the first alone, whose page has the line of the second, which opens in
/// turn, live and read back after a restart alike.
#[tokio::test(flavor = "multi_thread")]
async fn a_subagents_own_subagent_is_on_its_page() {
    let mut h = harness("kids-nest", &[("lead", false), ("m1", true)], json!({}));
    let id = at_work(&h, "[kids:nest] 查一下", 1).await;
    release(&h, "kids-go", "");
    wait_until(&h.app, &id, "the reply", |e| replied(e, "[kids:nest]")).await;
    for restarted in [false, true] {
        if restarted {
            stop(&h.app).await;
            h.app = restart_service(&h);
        }
        let lines = kids(&h, &id).await;
        assert_eq!(lines.len(), 1, "{lines:?}");
        let outer = opened(&h, &id, lines[0]["id"].as_str().unwrap()).await;
        let inner = outer["lines"].as_object().unwrap().values().find(|l| l["kind"] == "subagent").unwrap().clone();
        assert_eq!((&inner["name"], &inner["state"]), (&json!("再往里查一层"), &json!("done")), "{restarted}");
        assert!(!said(&outer).iter().any(|s| s.contains("内层说的话")), "{:?}", said(&outer));
        let inner = opened(&h, &id, inner["id"].as_str().unwrap()).await;
        assert!(said(&inner).iter().any(|s| s.contains("内层说的话")), "{restarted}: {:?}", said(&inner));
        assert!(inner["lines"].to_string().contains("「分两步查清楚」派给它的"), "{restarted}: {}", inner["lines"]);
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// One that asks says so on its line and its card; answered, it goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_subagents_request_says_whose_it_is() {
    for allow in [true, false] {
        let h = harness(&format!("kids-ask-{allow}"), &[("lead", false), ("m1", true)], json!({}));
        let id = chat(&h.app.solos, "m1", "[kids:ask] 推一下").await;
        wait_until(&h.app, &id, "the request", |e| has(e, "approval.requested")).await;
        let line = kids(&h, &id).await.remove(0);
        assert_eq!((&line["state"], &line["badge"]["text"]), (&json!("asking"), &json!("等你审批")));
        let shown = page(&h, &id).await;
        let card = &shown["cards"][0];
        assert!(card["title"].as_str().unwrap().contains("的子 Agent 等你拍板：git push origin main"), "{card}");
        assert!(card["facts"].as_array().unwrap().contains(&json!(["子 Agent", "推到远端"])), "{card}");
        // 「在对话里看」 goes to its line.
        let spawned = events(&h.app, &id).into_iter().find(|e| e.kind.as_str() == "subagent.spawned").unwrap().seq;
        assert_eq!(shown["sessions"]["member:lead"]["requests"][0]["row"], spawned);
        let pick = card["actions"].as_array().unwrap().iter().find(|a| (a["deny"] == true) != allow).unwrap();
        act(&h, &id, pick["body"].clone());
        release(&h, "kids-go", "");
        wait_until(&h.app, &id, "the reply", |e| replied(e, "[kids:ask]")).await;
        assert!(h.calls().contains(if allow { "kid push allowed" } else { "kid push refused" }));
        assert_eq!(kids(&h, &id).await[0]["state"], "done", "it went on");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// However much one does, it is two events on record, and the main conversation's view none the bigger.
#[tokio::test(flavor = "multi_thread")]
async fn a_loud_one_leaves_two_events() {
    let h = harness("kids-loud", &[("lead", false), ("m1", true)], json!({}));
    let id = at_work(&h, "[kids:loud] 读完", 1).await;
    release(&h, "kids-go", "");
    wait_until(&h.app, &id, "the reply", |e| replied(e, "[kids:loud]")).await;
    let log = events(&h.app, &id);
    let since = log.iter().position(|e| e.kind.as_str() == "subagent.spawned").unwrap();
    let kinds: Vec<&str> = log[since..].iter().map(|e| e.kind.as_str()).collect();
    assert!(kinds.len() < 8, "{kinds:?}");
    assert_eq!(on_record(&h, &id, "subagent.ended")[0]["calls"], 3_002);
    let line = kids(&h, &id).await.remove(0);
    let whole = opened(&h, &id, line["id"].as_str().unwrap()).await;
    assert!(said(&whole)[0].starts_with("前面还有"), "{}", said(&whole)[0]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Deleted, the record takes what is kept of its subagents along: nothing is left to open.
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_record_takes_its_subagents_along() {
    let h = harness("kids-deleted", &[("lead", false), ("m1", true)], json!({}));
    let id = at_work(&h, "[kids:two] 查一下", 2).await;
    let first = kids(&h, &id).await[0]["id"].as_str().unwrap().to_string();
    release(&h, "kids-go", "");
    wait_until(&h.app, &id, "the reply", |e| replied(e, "[kids:two]")).await;
    assert!(h.app.sessions.subagents.kept(&id, &first).is_some());
    let r = mac(&h.app).delete(format!("http://{}/api/solos/{id}", h.app.k.cfg.addr)).send().await.unwrap();
    assert!(r.status().is_success(), "{}", r.status());
    assert!(h.app.sessions.subagents.kept(&id, &first).is_none());
    let (status, _) = get(&h.app, &format!("/api/solos/{id}/subagents/{first}/view?session=member:lead")).await;
    assert_eq!(status, 404);
    let _ = std::fs::remove_dir_all(&h.dir);
}
