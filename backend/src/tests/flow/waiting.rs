//! Flow tests of what the person does to a message of theirs that waits to go in (`Sessions::on_waiting`): taking it
//! out of the queue, to change or to drop it, and sending it now.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_session::action::ActionReply;
use janus_solos::testkit::{chat, restart};
use janus_view::Layout;

type Acted = Result<ActionReply, Refused>;

/// The messages that wait in the conversation `key`, as the app reads them.
fn waiting(h: &Harness, run: &str, key: &str) -> Vec<Value> {
    let view = h.app.pages.record_view(run, None, Lang::Zh, Layout::default()).unwrap().unwrap();
    serde_json::to_value(&view).unwrap()["sessions"][key]["pending"].as_array().cloned().unwrap_or_default()
}

/// What the buttons beside waiting message `m` do.
fn acts(m: &Value) -> Vec<&str> {
    m["acts"].as_array().unwrap().iter().map(|a| a["act"].as_str().unwrap()).collect()
}

/// The id of the person's message that says `text`.
fn sent(evs: &[Event], text: &str) -> String {
    let m = evs.iter().find(|e| e.kind == "user.message" && e.data.as_ref().is_some_and(|d| d["text"] == text));
    m.and_then(|e| e.data.as_ref()?["id"].as_str().map(str::to_owned)).expect("the message is on record")
}

/// How many of the events of `kind` are about message `id`.
fn about(evs: &[Event], kind: &str, id: &str) -> usize {
    let names = |d: &Value| d["id"] == id || d["ids"].as_array().is_some_and(|ids| ids.iter().any(|v| v == id));
    evs.iter().filter(|e| e.kind == kind && e.data.as_ref().is_some_and(names)).count()
}

/// Whether message `id` went in, as a prompt by itself or along with others.
fn went_in(evs: &[Event], id: &str) -> bool {
    let prompt = |e: &Event| e.data.as_ref().is_some_and(|d| d["id"] == id && d["delivery"] == "prompt");
    about(evs, "message.delivered", id) > 0 || evs.iter().any(|e| e.kind == "message.routed" && prompt(e))
}

/// The prompts the chat's agent was sent, as recorded.
fn prompts(evs: &[Event]) -> Vec<String> {
    evs.iter()
        .filter(|e| e.kind == "session.prompt" && e.data.as_ref().is_some_and(|d| d["channel"] == "followup"))
        .filter_map(|e| e.data.as_ref()?["prompt"].as_str().map(str::to_owned))
        .collect()
}

async fn ask(h: &Harness, run: &str, what: &str, to: Value, id: &str) -> Acted {
    let mut body = to;
    body["type"] = json!(what);
    body["id"] = json!(id);
    h.app.holding.request_action(run, &req(body)).await
}

async fn unsend(h: &Harness, run: &str, id: &str) -> Acted {
    ask(h, run, "unsend", json!({ "member": "lead" }), id).await
}

async fn send_now(h: &Harness, run: &str, id: &str) -> Acted {
    ask(h, run, "sendNow", json!({ "member": "lead" }), id).await
}

fn done(r: &Acted) -> bool {
    matches!(r, Ok(ActionReply::Done))
}

/// What a refusal for coming too late says.
fn too_late(r: Acted) -> String {
    match r {
        Err(Refused::Conflict(why)) => why.to_string(),
        Err(e) => panic!("refused otherwise: {e:?}"),
        Ok(_) => panic!("not refused"),
    }
}

/// Say `text` in the chat and wait until it is queued behind the turn: its id.
async fn queue(h: &Harness, run: &str, text: &str) -> String {
    act(h, run, json!({ "type": "message", "member": "lead", "text": text }));
    let id = sent(&events(&h.app, run), text);
    wait_until(&h.app, run, "queued", |e| about(e, "message.routed", &id) == 1).await;
    id
}

/// A chat whose first turn goes on until it is stopped.
async fn busy_chat(name: &str) -> (Harness, String) {
    let h = harness(name, &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.app.solos, "m1", "[slow] 先想想").await;
    wait_until(&h.app, &id, "the turn at work", |e| !prompts(e).is_empty()).await;
    (h, id)
}

/// Taken out of the queue, a message never reaches the agent and leaves no trace in the conversation; the turn and
/// what else waits go on. It need not be the newest one.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_message_is_taken_out() {
    let h = harness("waiting-unsend", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.app.solos, "m1", "[hold] 先想想").await;
    wait_until(&h.app, &id, "the turn at work", |e| !prompts(e).is_empty()).await;
    let mut ids = vec![];
    for text in ["第一条", "第二条", "第三条"] {
        ids.push(queue(&h, &id, text).await);
    }
    let shown = waiting(&h, &id, "member:lead");
    assert_eq!(shown.iter().map(|m| m["text"].as_str().unwrap()).collect::<Vec<_>>(), ["第一条", "第二条", "第三条"]);
    for m in &shown {
        assert_eq!(acts(m), ["sendNow", "edit", "delete"], "{m}");
    }

    assert!(done(&unsend(&h, &id, &ids[1]).await));
    let shown = waiting(&h, &id, "member:lead");
    assert_eq!(shown.iter().map(|m| m["text"].as_str().unwrap()).collect::<Vec<_>>(), ["第一条", "第三条"]);
    assert!(!has(&events(&h.app, &id), "session.interrupted"), "the turn goes on");
    assert!(too_late(unsend(&h, &id, &ids[1]).await).contains("已经送出去了"), "once");

    release(&h, "chat-go", "");
    wait_until(&h.app, &id, "the others went in", |e| about(e, "message.delivered", &ids[2]) == 1).await;
    wait_until(&h.app, &id, "answered", |e| replied(e, "第一条\n\n第三条")).await;
    let evs = events(&h.app, &id);
    assert_eq!((about(&evs, "message.delivered", &ids[0]), about(&evs, "message.delivered", &ids[1])), (1, 0));
    assert!(!prompts(&evs).iter().any(|p| p.contains("第二条") || p.contains("撤回")), "{:?}", prompts(&evs));
    let seq = evs.iter().find(|e| e.data.as_ref().is_some_and(|d| d["text"] == "第二条")).unwrap().seq;
    let view = h.app.pages.record_view(&id, None, Lang::Zh, Layout::default()).unwrap().unwrap();
    let rows = serde_json::to_value(&view.sessions["member:lead"].rows).unwrap();
    assert!(rows.as_array().unwrap().iter().all(|r| r["seq"] != seq), "no line for it: {rows}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Sent now to an agent that takes no steering, a message stops the turn and goes in ahead of what else waits.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_message_sent_now_interrupts() {
    let (h, id) = busy_chat("waiting-now").await;
    let (first, second) = (queue(&h, &id, "第一条").await, queue(&h, &id, "[hold] 第二条").await);
    assert!(done(&send_now(&h, &id, &second).await));
    wait_until(&h.app, &id, "it went in", |e| about(e, "message.delivered", &second) == 1).await;
    let evs = events(&h.app, &id);
    let said = prompts(&evs);
    assert!(said[1].contains("第二条"), "{said:?}");
    if let Some(at) = said[1].find("第一条") {
        assert!(at > said[1].find("第二条").unwrap(), "ahead of the one before it: {said:?}");
    }
    assert!(too_late(unsend(&h, &id, &second).await).contains("已经送出去了"), "the agent has it");
    release(&h, "chat-go", "");
    wait_until(&h.app, &id, "the other one went in too", |e| about(e, "message.delivered", &first) == 1).await;
    assert_eq!(about(&events(&h.app, &id), "message.delivered", &second), 1, "once");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Sent now to an agent that takes steering, a message goes into the turn, which goes on; a command, which no turn
/// takes in, stops it.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_message_sent_now_is_steered_in() {
    let h = harness("waiting-steer", &[("lead", false), ("m1", true)], json!({}));
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    std::fs::write(h.dir.join("fake/steer-refuse"), "").unwrap();
    let id = chat(&h.app.solos, "m1", "[slow] 先想想").await;
    wait_until(&h.app, &id, "the turn at work", |e| !prompts(e).is_empty()).await;
    let refused = queue(&h, &id, "看看 README").await;
    std::fs::remove_file(h.dir.join("fake/steer-refuse")).unwrap();
    assert!(done(&send_now(&h, &id, &refused).await));
    wait_until(&h.app, &id, "steered in", |e| about(e, "message.delivered", &refused) == 1).await;
    assert!(!has(&events(&h.app, &id), "session.interrupted"), "the turn goes on");
    assert!(waiting(&h, &id, "member:lead").is_empty());

    let command = queue(&h, &id, "/compact").await;
    assert!(done(&send_now(&h, &id, &command).await));
    wait_until(&h.app, &id, "the command ran", |e| replied(e, "/compact")).await;
    assert_eq!(prompts(&events(&h.app, &id)).last().unwrap(), "/compact", "a prompt of its own");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What went in already, belongs to another conversation or is not on record is refused, and nothing stops for it.
#[tokio::test(flavor = "multi_thread")]
async fn what_went_in_cannot_be_changed() {
    let (h, id) = busy_chat("waiting-late").await;
    let at_work = sent(&events(&h.app, &id), "[slow] 先想想");
    let queued = queue(&h, &id, "第二条").await;
    for refused in [&at_work, &"m-nothing".to_string()] {
        assert!(too_late(unsend(&h, &id, refused).await).contains("已经送出去了"));
        assert!(too_late(send_now(&h, &id, refused).await).contains("已经送出去了"));
    }
    let elsewhere = ask(&h, &id, "unsend", json!({ "member": "m1" }), &queued).await;
    assert!(too_late(elsewhere).contains("已经送出去了"), "in no other conversation");
    let evs = events(&h.app, &id);
    assert!(!has(&evs, "session.interrupted") && !has(&evs, "message.retracted"));
    assert_eq!(waiting(&h, &id, "member:lead").len(), 1, "it still waits");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// However close to the turn's end the person takes a message back, it either went in and they are told so, or it
/// never does: not both and not neither. Asked several times at once, only one of them has it.
#[tokio::test(flavor = "multi_thread")]
async fn taken_back_as_it_is_sent_it_is_one_or_the_other() {
    let h = harness("waiting-race", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.app.solos, "m1", "[hold] 开始").await;
    wait_until(&h.app, &id, "the turn at work", |e| !prompts(e).is_empty()).await;
    for round in 0..12u64 {
        let m = queue(&h, &id, &format!("[hold] 第 {round} 次")).await;
        release(&h, "chat-go", "");
        // Across the moment the turn ends and its queue is sent, which the agent looks for every 0.2 s or so.
        tokio::time::sleep(Duration::from_millis(round * 25)).await;
        let (a, b, c) = tokio::join!(unsend(&h, &id, &m), unsend(&h, &id, &m), unsend(&h, &id, &m));
        let taken = [&a, &b, &c].into_iter().filter(|r| done(r)).count();
        for r in [a, b, c] {
            assert!(done(&r) || too_late(r).contains("已经送出去了"));
        }
        assert!(taken <= 1, "round {round}: taken out {taken} times");
        if taken == 0 {
            wait_until(&h.app, &id, "it went in", |e| about(e, "message.delivered", &m) == 1).await;
        } else {
            // A turn to queue the next round behind.
            wait_until(&h.app, &id, "the turn's end", |_| !h.dir.join("fake/chat-go").exists()).await;
            act(&h, &id, json!({ "type": "message", "member": "lead", "text": format!("[hold] 垫 {round}") }));
            let pad = sent(&events(&h.app, &id), &format!("[hold] 垫 {round}"));
            wait_until(&h.app, &id, "the next turn", |e| went_in(e, &pad)).await;
        }
        let evs = events(&h.app, &id);
        let (into, back) = (about(&evs, "message.delivered", &m), about(&evs, "message.retracted", &m));
        assert_eq!((into, back), (1 - taken, taken), "round {round}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Sent now while the agent waits for an approval, a message withdraws it and stops the turn: it would wait on that
/// answer otherwise.
#[tokio::test(flavor = "multi_thread")]
async fn sent_now_it_goes_ahead_of_an_approval() {
    let h = harness("waiting-approval", &[("lead", false), ("m1", false)], json!({ "T1": ["permission", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "permission request", |e| has(e, "approval.requested")).await;
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "先别动 README" }));
    let m = sent(&events(&h.app, &run), "先别动 README");
    wait_until(&h.app, &run, "queued", |e| about(e, "message.routed", &m) == 1).await;
    assert_eq!(acts(&waiting(&h, &run, "subtask:T1")[0]), ["sendNow", "edit", "delete"]);

    assert!(done(&ask(&h, &run, "sendNow", json!({ "subtask": "T1" }), &m).await));
    wait_until(&h.app, &run, "it went in", |e| about(e, "message.delivered", &m) == 1).await;
    assert!(has(&events(&h.app, &run), "decision.withdrawn"), "the approval no longer waits");
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What was still queued when Janus went away waits for the next session: it can be taken out, not sent now, and the
/// session that opens next never gets it.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_left_over_from_a_closed_session_is_taken_out() {
    let (h, id) = busy_chat("waiting-stored").await;
    let (gone, kept) = (queue(&h, &id, "不要了").await, queue(&h, &id, "还要的").await);
    restart(&h.app.solos, &id).await;
    for m in waiting(&h, &id, "member:lead") {
        assert_eq!(acts(&m), ["edit", "delete"], "no turn to send it into: {m}");
    }
    assert!(too_late(send_now(&h, &id, &gone).await).contains("没有正在进行的一轮"));
    assert!(done(&unsend(&h, &id, &gone).await));
    assert!(!h.app.holding.live(&id), "nothing reopened for it");
    assert_eq!(about(&events(&h.app, &id), "message.retracted", &gone), 1);

    let body = json!({ "type": "message", "member": "lead", "text": "继续" });
    assert!(matches!(h.app.holding.request_action(&id, &req(body)).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &id, "the one kept goes in, then the new one", |e| replied(e, "还要的\n\n继续")).await;
    let evs = events(&h.app, &id);
    assert!(!went_in(&evs, &gone) && went_in(&evs, &kept));
    assert!(!prompts(&evs).iter().any(|p| p.contains("不要了")), "{:?}", prompts(&evs));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat's first message taken out before its session opened takes the title it gave along.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_message_taken_out_untitles_the_chat() {
    let h = harness("waiting-title", &[("lead", false), ("m1", true)], json!({}));
    let hold = h.dir.join("fake/open-hold");
    std::fs::write(&hold, "").unwrap();
    let id = chat(&h.app.solos, "m1", "写错了").await;
    let first = sent(&events(&h.app, &id), "写错了");
    assert_eq!(h.app.k.db.record(&id).unwrap().unwrap().goal, "写错了");
    assert!(done(&unsend(&h, &id, &first).await));
    assert_eq!(h.app.k.db.record(&id).unwrap().unwrap().goal, "");
    std::fs::remove_file(&hold).unwrap();
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "改好的" }));
    wait_until(&h.app, &id, "the reply", |e| replied(e, "改好的")).await;
    assert!(!prompts(&events(&h.app, &id)).iter().any(|p| p.contains("写错了")));
    assert_eq!(h.app.k.db.record(&id).unwrap().unwrap().goal, "改好的");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the person took back and the agent still has, their next message says first. That one taken out of the queue
/// too, the one after it says so, whether it waits already or is sent later.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_taken_back_is_still_said_when_the_message_saying_it_goes() {
    for waits in [true, false] {
        let h = harness(&format!("waiting-owed-{waits}"), &[("lead", false), ("m1", true)], json!({}));
        let id = chat(&h.app.solos, "m1", "删掉旧表").await;
        wait_until(&h.app, &id, "the first reply", |e| replied(e, "删掉旧表")).await;
        let first = sent(&events(&h.app, &id), "删掉旧表");
        assert!(done(&ask(&h, &id, "retract", json!({ "member": "lead" }), &first).await));
        // A command goes alone, so what has to be said waits for words.
        act(&h, &id, json!({ "type": "message", "member": "lead", "text": "/go [hold]" }));
        wait_until(&h.app, &id, "the command at work", |e| prompts(e).last().is_some_and(|p| p == "/go [hold]")).await;
        let one = queue(&h, &id, "第一条").await;
        if waits {
            queue(&h, &id, "第二条").await;
        }
        assert!(done(&unsend(&h, &id, &one).await));
        if !waits {
            queue(&h, &id, "第二条").await;
        }
        release(&h, "chat-go", "");
        wait_until(&h.app, &id, "the second goes in", |e| prompts(e).last().is_some_and(|p| p.ends_with("第二条")))
            .await;
        let prompt = prompts(&events(&h.app, &id)).pop().unwrap();
        assert!(prompt.contains("删掉旧表") && !prompt.contains("第一条"), "{waits}: {prompt}");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// Sent now while the agent is in a turn it began by itself, the message ends that turn and goes in next.
#[tokio::test(flavor = "multi_thread")]
async fn one_sent_now_takes_the_place_of_the_agents_own_turn() {
    for kind in ["claude", "grok", "opencode"] {
        let h = harness(&format!("waiting-own-{kind}"), &[("lead", false), ("m1", true)], json!({}));
        let mut fake = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
        fake["kind"] = json!(kind);
        h.app.k.db.put_config(ConfigKind::Agent, "fake", &fake, now_ms()).unwrap();
        let run = chat(&h.app.solos, "m1", "[bg:one]").await;
        wait_until(&h.app, &run, "the command left running", |e| has(e, "background.started")).await;
        std::fs::write(h.dir.join("fake/own-hold"), "").unwrap();
        std::fs::write(h.dir.join("fake/bg-one"), "").unwrap();
        wait_until(&h.app, &run, "its own turn", |e| has(e, "turn.began")).await;
        let id = queue(&h, &run, "先看这个").await;
        assert!(done(&send_now(&h, &run, &id).await), "{kind}");
        wait_logged(&h, "own turn cancelled").await;
        wait_until(&h.app, &run, "the message in", |e| went_in(e, &id)).await;
        assert!(waiting(&h, &run, "lead").is_empty(), "{kind}");
    }
}
