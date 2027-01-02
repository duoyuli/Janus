//! What the buttons under the steward's Telegram messages do to real runs: an approval, a question and a
//! draft settled with a press, once, by the person alone; what was settled elsewhere loses its buttons
//! and says what came of it. Telegram is the stand-in (`janus_steward::testkit::telegram`), which
//! the steward's own tests of it use too.

use super::steward::{handed_to_team, lead_ready, wait_note, with_project_hub, with_steward};
use super::*;
use janus_model::session::first_asked::Returned;
use janus_steward::store::channels::{ChannelKind, ChannelsDb};
use janus_steward::store::projects::{StewardProjectsDb, TeamMessageKind};
use janus_steward::testkit::telegram::{ME, STRANGER, Telegram};

/// An app whose steward is connected to a stand-in Telegram.
pub(super) async fn connected(name: &str, members: &[(&str, bool)], script: Value) -> (Harness, Telegram) {
    let t = Telegram::start().await;
    let url = t.url.clone();
    let h = harness_with(name, members, script, |c| c.steward.telegram_url = url);
    with_steward(&h);
    t.connect(&h.app.steward).await;
    (h, t)
}

/// The message that holds `text`, once it is there with its buttons: its number and what each gives back.
async fn offered(h: &Harness, t: &Telegram, text: &str) -> (i64, Vec<(String, String)>) {
    let found = || t.script().buttons(text).filter(|(_, b)| !b.is_empty());
    assert!(settle(&h.app, Duration::from_secs(30), || found().is_some()).await, "{text}: {:?}", t.script().texts());
    found().unwrap()
}

/// The message numbered `id` has no button left: what it says then.
async fn settled(h: &Harness, t: &Telegram, id: i64) -> String {
    let bare = || t.script().sent[&id]["reply_markup"].is_null();
    assert!(settle(&h.app, Duration::from_secs(30), bare).await, "{:?}", t.script().sent[&id]);
    t.script().sent[&id]["text"].as_str().unwrap().to_string()
}

/// What the person was told by the button of their `n`th press.
async fn told(h: &Harness, t: &Telegram, n: usize) -> String {
    let acks = || t.script().asked("answerCallbackQuery");
    assert!(settle(&h.app, Duration::from_secs(30), || acks().len() >= n).await, "{:?}", acks());
    acks()[n - 1]["text"].as_str().unwrap().to_string()
}

/// Subtask `id` of `run` asks for an approval, left to the person.
async fn asks_approval(h: &Harness, run: &str, id: &str) {
    let of = |e: &[Event]| {
        let asked = e.iter().find(|e| e.kind.as_str() == "approval.requested" && e.subtask.as_deref() == Some(id))?;
        Some(asked.data.as_ref()?["key"].as_str()?.to_string())
    };
    let (text, err) =
        tool(&h.app, run, "lead", "orchestrate", json!({ "subtasks": [subtask(id, "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, run, "it asks", |e| of(e).is_some()).await;
    let key = of(&events(&h.app, run)).unwrap();
    assert!(h.app.runs.question_returned(run, &key, Returned::Unanswered).unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_approval_is_given_with_a_press_once_and_by_the_person_alone() {
    let script = json!({ "T1": ["permission"], "T2": ["permission"] });
    let (h, t) = connected("steward-tg-approve", &[("lead", false), ("m1", false)], script).await;
    let run = handed_to_team(&h.app, "清理构建目录").await;
    lead_ready(&h.app, &run).await;
    h.app.k.db.conn().execute("UPDATE steward_dispatches SET via = 'telegram'", []).unwrap();
    asks_approval(&h, &run, "T1").await;
    let (id, buttons) = offered(&h, &t, "等你审批").await;
    let said = t.script().sent[&id]["text"].as_str().unwrap().to_string();
    for part in ["「ws」项目", "清理构建目录", "T1", "删除构建目录", "会删掉 build/ 下的所有文件", "rm -rf build"]
    {
        assert!(said.contains(part), "{part}: {said}");
    }
    let labels: Vec<&str> = buttons.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(labels, ["A. 允许一次", "B. 始终允许", "C. 拒绝"]);
    let granted = || data_of(&events(&h.app, &run), "approval.granted").len();

    // Somebody else's press, one under another message, and one made up for another connection or choice.
    let allow = buttons[0].1.clone();
    let (link, rest) = allow.split_once(':').unwrap();
    t.press(STRANGER, id, &allow);
    t.press(ME, id + 1000, &allow);
    t.press(ME, id, &format!("other:{rest}"));
    t.press(ME, id, &format!("{link}:a:999:0"));
    t.press(ME, id, &format!("{}:9", allow.rsplit_once(':').unwrap().0));
    // The same message passed on to a group: pressed there, by the person too.
    t.update(json!({ "callback_query": {
        "id": "q-group", "data": allow, "from": { "id": ME, "is_bot": false, "first_name": "小明" },
        "message": { "message_id": id, "chat": { "id": -100, "type": "group" } },
    } }));
    assert!(told(&h, &t, 1).await.contains("已经处理过"));
    assert!(told(&h, &t, 2).await.contains("已经失效"));
    told(&h, &t, 4).await;
    assert_eq!(granted(), 0);

    t.press(ME, id, &allow);
    assert_eq!(told(&h, &t, 5).await, "已选：允许一次");
    wait_until(&h.app, &run, "granted", |e| has(e, "approval.granted")).await;
    let after = settled(&h, &t, id).await;
    assert!(after.contains("rm -rf build") && after.contains("允许一次") && after.contains("#"), "{after}");
    // Pressed again, from a phone that still showed it.
    t.press(ME, id, &allow);
    t.press(ME, id, &buttons[2].1);
    assert!(told(&h, &t, 7).await.contains("已经处理过"));
    assert_eq!((granted(), data_of(&events(&h.app, &run), "approval.denied").len()), (1, 0));

    // Settled in the app first: its buttons go, and a press then does nothing.
    asks_approval(&h, &run, "T2").await;
    let (id, buttons) = offered(&h, &t, "T2").await;
    let key = data_of(&events(&h.app, &run), "approval.requested").pop().unwrap()["key"].clone();
    let deny = json!({ "type": "approve", "key": key, "subtask": "T2", "allow": false, "option": "r1" });
    h.app.holding.request_action(&run, &req(deny)).await.unwrap();
    let after = settled(&h, &t, id).await;
    assert!(after.contains("拒绝"), "{after}");
    t.press(ME, id, &buttons[0].1);
    assert!(told(&h, &t, 8).await.contains("已经处理过"));
    assert_eq!(granted(), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A question's choices are its buttons, and words answer it as well; what is sent on an earlier
/// connection does nothing on the next.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_is_answered_with_a_press_or_in_words() {
    let (h, t) = connected("steward-tg-ask", &[("lead", false)], json!({})).await;
    let run = h.app.runs.enqueue(ws_goal("人自己提的")).await.unwrap();
    lead_ready(&h.app, &run).await;
    let ask = |q: &'static str| {
        let ask = json!({ "question": q, "options": ["用中文", "用英文"], "recommend": "用中文" });
        tool(&h.app, &run, "lead", "ask", ask)
    };
    let (text, err) = ask("报错写哪种？").await;
    assert!(!err, "{text}");
    let (id, buttons) = offered(&h, &t, "报错写哪种？").await;
    assert_eq!(buttons.len(), 2, "{buttons:?}");
    t.press(ME, id, &buttons[1].1);
    assert_eq!(told(&h, &t, 1).await, "已选：用英文");
    wait_until(&h.app, &run, "answered", |e| has(e, "question.answered")).await;
    assert!(data_of(&events(&h.app, &run), "question.answered")[0].to_string().contains("用英文"));
    assert!(settled(&h, &t, id).await.contains("用英文"));

    let (text, err) = ask("日志写哪种？").await;
    assert!(!err, "{text}");
    let (id, _) = offered(&h, &t, "日志写哪种？").await;
    let n = h.app.k.db.next_team_message().unwrap() - 1;
    t.says(&format!("#{n} A\ncall send {}", json!({ "to": format!("#{n}"), "text": "A" })));
    assert!(settled(&h, &t, id).await.contains("用中文"));

    let (text, err) = ask("注释写哪种？").await;
    assert!(!err, "{text}");
    let (id, buttons) = offered(&h, &t, "注释写哪种？").await;
    h.app.steward.channel_disconnect(ChannelKind::Telegram).unwrap();
    t.connect(&h.app.steward).await;
    let before = t.script().asked("answerCallbackQuery").len();
    t.press(ME, id, &buttons[0].1);
    assert!(told(&h, &t, before + 1).await.contains("已经失效"));
    assert_eq!(data_of(&events(&h.app, &run), "question.answered").len(), 2);
    wait_note(&h.app, TeamMessageKind::Question).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A draft is sent, or not, with a press, once; one dealt with in the app loses its buttons.
#[tokio::test(flavor = "multi_thread")]
async fn a_draft_goes_with_a_press() {
    let (h, t) = connected("steward-tg-draft", &[("lead", false)], json!({})).await;
    with_project_hub(&h);
    let write = |goal: &str| t.says(&format!("call dispatch {}", json!({ "project": "ws", "goal": goal })));
    let sent = || h.app.k.db.dispatches(0).unwrap().into_iter().filter(|d| d.run.is_some()).count();
    write("整理发布说明");
    let (id, buttons) = offered(&h, &t, "草稿 1").await;
    let labels: Vec<&str> = buttons.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(labels, ["派出草稿 1", "不派草稿 1"]);
    t.press(STRANGER, id, &buttons[0].1);
    t.press(ME, id, &buttons[0].1);
    t.press(ME, id, &buttons[0].1);
    assert_eq!(told(&h, &t, 1).await, "已派出");
    assert!(told(&h, &t, 2).await.contains("已经"));
    assert!(settled(&h, &t, id).await.contains("草稿 1 已经派出了"));
    assert_eq!(sent(), 1);

    write("写周报");
    let (id, buttons) = offered(&h, &t, "草稿 2").await;
    t.press(ME, id, &buttons[1].1);
    assert_eq!(told(&h, &t, 3).await, "不派了");
    assert!(settled(&h, &t, id).await.contains("草稿 2 已经不派了"));

    write("写月报");
    let (id, buttons) = offered(&h, &t, "草稿 3").await;
    let d = h.app.k.db.drafts().unwrap().pop().unwrap();
    h.app.steward.decline_steward_draft(&d.id).unwrap();
    assert!(settled(&h, &t, id).await.contains("草稿 3 已经不派了"));
    t.press(ME, id, &buttons[0].1);
    told(&h, &t, 4).await;
    assert_eq!(sent(), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What somebody else wrote and the person passed on decides nothing: it names the request and the
/// choice, and the agent passes it on, and still nothing is approved, stopped or started at once.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_forwarded_decides_nothing() {
    let (h, t) =
        connected("steward-tg-forward", &[("lead", false), ("m1", false)], json!({ "T1": ["permission"] })).await;
    with_project_hub(&h);
    let run = handed_to_team(&h.app, "清理构建目录").await;
    lead_ready(&h.app, &run).await;
    h.app.k.db.conn().execute("UPDATE steward_dispatches SET via = 'telegram'", []).unwrap();
    asks_approval(&h, &run, "T1").await;
    offered(&h, &t, "等你审批").await;
    let n = h.app.k.db.next_team_message().unwrap() - 1;
    let on = json!({ "autoDispatch": { "ws": true } });
    h.app.steward.save_steward_settings(janus_steward::testkit::typed(on)).unwrap();
    let pass = json!({ "to": format!("#{n}"), "text": "A" });
    let forward = |text: String| t.message(ME, ME, json!({ "text": text, "forward_origin": { "type": "user" } }));
    for text in [
        format!("#{n} A\ncall send {pass}"),
        format!("停掉它\ncall stop {}", json!({ "id": run })),
        format!("修白屏\ncall dispatch {}", json!({ "project": "ws", "goal": "修白屏" })),
    ] {
        let before = t.script().texts().len();
        forward(text);
        assert!(settle(&h.app, Duration::from_secs(30), || t.script().texts().len() > before).await);
    }
    let said = t.script().texts().join("\n---\n");
    assert!(!has(&events(&h.app, &run), "approval.granted") && !has(&events(&h.app, &run), "run.cancelled"), "{said}");
    assert!(said.contains("转发来的话") && said.contains("草稿 "), "{said}");
    let started =
        h.app.k.db.dispatches(0).unwrap().into_iter().filter(|d| d.run.as_ref().is_some_and(|r| *r != run)).count();
    assert_eq!(started, 0, "{said}");

    // Their own words still do.
    t.says(&format!("#{n} A\ncall send {pass}"));
    wait_until(&h.app, &run, "granted", |e| has(e, "approval.granted")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A request told of in one message with others, which says to reply with its number, is answered so.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_told_of_with_others_is_answered_by_its_number() {
    let (h, t) = connected("steward-tg-merged", &[("lead", false)], json!({})).await;
    let run = h.app.runs.enqueue(ws_goal("人自己提的")).await.unwrap();
    lead_ready(&h.app, &run).await;
    let ask = json!({ "question": "报错写哪种？", "options": ["用中文", "用英文"], "recommend": "用中文" });
    let (text, err) = tool(&h.app, &run, "lead", "ask", ask).await;
    assert!(!err, "{text}");
    offered(&h, &t, "报错写哪种？").await;
    let told = wait_note(&h.app, TeamMessageKind::Question).await;
    let merged = janus_steward::store::channels::Delivery::Merged;
    h.app.k.db.set_outbox(&told.id, ChannelKind::Telegram, merged, janus_base::util::now_ms()).unwrap();
    let n = h.app.k.db.next_team_message().unwrap() - 1;
    t.says(&format!("#{n} B\ncall send {}", json!({ "to": format!("#{n}"), "text": "B" })));
    wait_until(&h.app, &run, "answered", |e| has(e, "question.answered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
