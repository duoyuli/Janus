//! What a chat's agent leaves running in the background (`testdata/fake_background.py`, which tells of it as each
//! kind does): shown and stopped while it runs, recorded once it is over, the turns the agent then begins by
//! itself, and what ends it all.

use super::*;
use crate::testkit::{chat, new_loop};
use janus_agents::usage::Tokens;
use janus_base::process::is_running;
use janus_model::chat::NewChat;
use janus_model::record::status::CutOff;
use janus_model::who::One;
use janus_ports::Holds;
use janus_session::Decision;
use janus_session::testkit::flow::data_of;

/// The kinds that run commands in the background.
const KINDS: [&str; 4] = ["claude", "codex", "grok", "opencode"];

/// A chat whose agent is of `kind`, with what `set` changes.
fn on_kind(name: &str, kind: &str, set: impl FnOnce(&mut crate::testkit::Setup)) -> Harness {
    let h = harness_with(&format!("{name}-{kind}"), &[("lead", false), ("m1", true)], json!({}), set);
    let mut c = h.solos.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    c["kind"] = json!(kind);
    h.solos.k.db.put_config(ConfigKind::Agent, "fake", &c, now_ms()).unwrap();
    h
}

/// The process the stand-in runs command `name` in.
pub(super) fn pid(h: &Harness, name: &str) -> u32 {
    let calls = h.calls();
    let line = calls.lines().rev().find_map(|l| l.strip_prefix(&format!("bg {name} pid "))).expect("it started");
    line.trim().parse().unwrap()
}

/// Command `name` is over.
pub(super) fn finish(h: &Harness, name: &str, exit: &str) {
    std::fs::write(h.dir.join(format!("fake/bg-{name}")), exit).unwrap();
}

fn says(evs: &[Event], words: &str) -> bool {
    let text = |e: &Event| e.data.as_ref().and_then(|d| d["text"].as_str()).unwrap_or_default().to_string();
    evs.iter().filter(|e| e.kind() == EventKind::MemberMessage).any(|e| text(e).contains(words))
}

/// Whether a message waits for the turn to end.
fn queued(evs: &[Event]) -> bool {
    data_of(evs, "message.routed").iter().any(|d| d["delivery"] == "queued")
}

/// Whether no turn is under way: the session waits for the person, and said so after the last turn began. A turn says
/// nothing of its own beginning in `member.status`, so the last of those alone may be of the turn before.
pub(super) fn idle(evs: &[Event]) -> bool {
    let tells = [EventKind::MemberStatus, EventKind::TurnBegan, EventKind::SessionPrompt];
    let last = evs.iter().rev().find(|e| tells.contains(&e.kind()));
    last.is_some_and(|e| e.data.as_ref().is_some_and(|d| d["status"] == "waiting_for_input"))
}

pub(super) async fn gone(what: &str, pid: u32) {
    eventually(what, || !is_running(pid)).await;
}

/// The turn ends while the command goes on; once it is over that is on record with the end of its output,
/// and the agent's own turn is part of the conversation, for each kind as it tells of them.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_outlives_its_turn_and_the_agent_goes_on_by_itself() {
    for kind in KINDS {
        let h = on_kind("bg-outlives", kind, |_| {});
        let id = chat(&h.solos, "m1", "[bg:build] 编译").await;
        wait_until(&h.solos, &id, "the turn over", |e| replied(e, "[bg:build] 编译") && idle(e)).await;
        let evs = events(&h.solos, &id);
        let started = data_of(&evs, "background.started");
        assert_eq!(started.len(), 1, "{kind}: {started:?}");
        assert_eq!(
            (&started[0]["command"], &started[0]["callId"]),
            (&json!("run build"), &json!("call-build")),
            "{kind}"
        );
        assert_eq!(started[0]["canStop"], kind != "opencode", "{kind}");
        let calls = data_of(&evs, "tool.call");
        assert_eq!((calls.len(), &calls[0]["status"]), (1, &json!("background")), "{kind}: neither done nor cancelled");
        // That it went on is the agent's note to itself; Codex's call is still out, with what the command wrote.
        let wrote = if kind == "codex" { "build 0" } else { "" };
        assert!(calls[0]["output"].as_str().unwrap().starts_with(wrote), "{kind}: {}", calls[0]);
        assert_eq!(calls[0]["output"] == "", kind != "codex", "{kind}: {}", calls[0]);
        assert!(calls[0]["full"]["output"].is_null() || kind == "codex", "{kind}: {}", calls[0]);
        assert!(is_running(pid(&h, "build")), "{kind}");
        finish(&h, "build", "");
        wait_until(&h.solos, &id, "the command over", |e| has(e, "background.ended")).await;
        if kind != "codex" {
            wait_until(&h.solos, &id, "its own turn", |e| says(e, "我看过结果了。") && idle(e)).await;
            let evs = events(&h.solos, &id);
            let own = evs.iter().find(|e| e.kind() == EventKind::TurnBegan).expect("a turn of its own").seq;
            let over = evs.iter().find(|e| e.kind() == EventKind::BackgroundEnded).unwrap().seq;
            assert!(over < own, "{kind}: its end stands before the turn about it");
            assert!(evs.iter().any(|e| e.seq > own && says(std::slice::from_ref(e), "build 跑完了")), "{kind}");
            // Told call by call and, by Grok, as a sum once more: on record once. OpenCode tells only what a prompt used.
            let after: Vec<Event> = evs.iter().filter(|e| e.seq > own).cloned().collect();
            let used = data_of(&after, "session.usage");
            let tokens = used.iter().flat_map(Tokens::rows).filter_map(|(_, t)| t.total).collect::<Vec<_>>();
            let costs = used.iter().filter(|d| d["turnCost"]["amount"].is_number()).count();
            let said: (&[i64], usize) = match kind {
                "claude" => (&[420], 0),
                "grok" => (&[28_698], 1),
                _ => (&[], 0),
            };
            assert_eq!((tokens.as_slice(), costs), said, "{kind}: what its own turn used: {used:?}");
        }
        let evs = events(&h.solos, &id);
        let ended = &data_of(&evs, "background.ended")[0];
        assert_eq!(ended["how"], if kind == "opencode" { "over" } else { "completed" }, "{kind}");
        // All of it, as Codex tells it once more with the end of its call.
        let first = if kind == "codex" { "build 0\nbuild 1" } else { "build 1" };
        assert!(ended["output"].as_str().unwrap().starts_with(first), "{kind}: {ended}");
        assert_eq!(data_of(&evs, "tool.call").len(), 1, "{kind}: what came late of its call is no call of a turn's");
        assert_eq!(count(&evs, "tool.started"), 1, "{kind}");
        // OpenCode does not say when its own turn is over: it is, soon after it last spoke.
        let asked = now_ms();
        act(&h, &id, json!({ "type": "message", "member": "lead", "text": "然后呢" }));
        wait_until(&h.solos, &id, "the next turn", |e| replied(e, "然后呢")).await;
        assert!(now_ms() - asked < 15_000, "{kind}: the person waits for {} ms", now_ms() - asked);
    }
}

/// One of two is stopped, by the kinds that can: its process goes, the other goes on.
#[tokio::test(flavor = "multi_thread")]
async fn one_is_stopped_and_the_other_goes_on() {
    for kind in KINDS {
        let h = on_kind("bg-stop", kind, |_| {});
        let id = chat(&h.solos, "m1", "[bg:one] [bg:two]").await;
        wait_until(&h.solos, &id, "the turn over", |e| count(e, "background.started") == 2 && idle(e)).await;
        act(&h, &id, json!({ "type": "stopBackground", "member": "lead", "id": "task-one" }));
        if kind == "opencode" {
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert!(!h.calls().contains("bg stop"), "it has no way to");
            assert!(is_running(pid(&h, "one")));
            continue;
        }
        wait_until(&h.solos, &id, "one stopped", |e| has(e, "background.ended")).await;
        let ended = data_of(&events(&h.solos, &id), "background.ended");
        assert_eq!((&ended[0]["id"], &ended[0]["how"]), (&json!("task-one"), &json!("stopped")), "{kind}");
        gone("its process", pid(&h, "one")).await;
        assert!(is_running(pid(&h, "two")), "{kind}");
        // One that is over by then is nothing to stop.
        act(&h, &id, json!({ "type": "stopBackground", "member": "lead", "id": "task-one" }));
        // Nor is a turn that is over: what stops it leaves what runs alone.
        act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
        finish(&h, "two", "3");
        wait_until(&h.solos, &id, "the other over", |e| count(e, "background.ended") == 2).await;
        let ended = data_of(&events(&h.solos, &id), "background.ended");
        assert_eq!(ended[1]["how"], "failed", "{kind}");
        assert!(kind == "claude" || ended[1]["exit"] == 3, "{kind}: {}", ended[1]);
        assert_eq!(h.calls().matches("bg stop").count(), 1, "{kind}");
    }
}

/// What the person sends while the agent is in its own turn waits for it to end: both are kept. Stopping
/// that turn is like stopping any, and the chat goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_during_its_own_turn_loses_neither() {
    for kind in ["claude", "grok", "opencode"] {
        let h = on_kind("bg-message", kind, |_| {});
        let id = chat(&h.solos, "m1", "[bg:one]").await;
        wait_until(&h.solos, &id, "the turn over", |e| has(e, "background.started") && idle(e)).await;
        std::fs::write(h.dir.join("fake/own-hold"), "").unwrap();
        finish(&h, "one", "");
        wait_until(&h.solos, &id, "its own turn", |e| has(e, "turn.began")).await;
        assert!(h.solos.solo(&id).unwrap().hub.st.lock().unwrap().main.in_turn(), "{kind}");
        act(&h, &id, json!({ "type": "message", "member": "lead", "text": "顺便看看" }));
        wait_until(&h.solos, &id, "the message queued", queued).await;
        std::fs::remove_file(h.dir.join("fake/own-hold")).unwrap();
        wait_until(&h.solos, &id, "both", |e| says(e, "我看过结果了。") && replied(e, "顺便看看") && idle(e)).await;

        act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[bg:two]" }));
        wait_until(&h.solos, &id, "the next one", |e| count(e, "background.started") == 2 && idle(e)).await;
        std::fs::write(h.dir.join("fake/own-hold"), "").unwrap();
        finish(&h, "two", "");
        wait_until(&h.solos, &id, "its second own turn", |e| count(e, "turn.began") == 2).await;
        act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
        wait_logged(&h, "own turn cancelled").await;
        wait_until(&h.solos, &id, "the turn over", |e| has(e, "session.interrupted") && idle(e)).await;
        act(&h, &id, json!({ "type": "message", "member": "lead", "text": "接着来" }));
        wait_until(&h.solos, &id, "the turn after", |e| replied(e, "接着来")).await;
        let evs = events(&h.solos, &id);
        assert!(!has(&evs, "session.notice"), "{kind}: the person stopped it: {:?}", data_of(&evs, "session.notice"));
    }
}

/// An approval the agent asks for in a turn of its own waits on the person as any.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_in_its_own_turn_waits_on_the_person() {
    for kind in ["claude", "grok", "opencode"] {
        let h = on_kind("bg-asks", kind, |_| {});
        std::fs::write(h.dir.join("fake/own-asks"), "").unwrap();
        let id = chat(&h.solos, "m1", "[bg:one]").await;
        wait_until(&h.solos, &id, "the turn over", |e| has(e, "background.started") && idle(e)).await;
        finish(&h, "one", "");
        wait_until(&h.solos, &id, "the request", |e| has(e, "approval.requested")).await;
        let key = data_of(&events(&h.solos, &id), "approval.requested")[0]["key"].clone();
        act(&h, &id, json!({ "type": "approve", "member": "lead", "key": key, "allow": true, "option": "a1" }));
        wait_logged(&h, "own turn was told a1").await;
        wait_until(&h.solos, &id, "the turn goes on", |e| says(e, "我看过结果了。") && idle(e)).await;
    }
}

/// So does one asked for in no turn (by a subagent in the background): it is not turned down for the person.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_asked_for_between_turns_waits_on_the_person() {
    for kind in KINDS {
        let h = on_kind("bg-between", kind, |_| {});
        std::fs::write(h.dir.join("fake/bg-asks"), "").unwrap();
        let id = chat(&h.solos, "m1", "[bg:one]").await;
        wait_until(&h.solos, &id, "the request", |e| has(e, "approval.requested")).await;
        let key = data_of(&events(&h.solos, &id), "approval.requested")[0]["key"].clone();
        act(&h, &id, json!({ "type": "approve", "member": "lead", "key": key, "allow": true, "option": "a1" }));
        wait_logged(&h, "bg one was told a1").await;
    }
}

/// Once that is answered the agent is in no turn: what goes on in the background keeps neither the chat at work nor
/// the person's message waiting.
#[tokio::test(flavor = "multi_thread")]
async fn an_answered_request_of_no_turn_holds_nothing_up() {
    for kind in ["claude", "codex", "grok"] {
        let h = on_kind("bg-answered", kind, |_| {});
        std::fs::write(h.dir.join("fake/bg-asks"), "").unwrap();
        let id = chat(&h.solos, "m1", "[bg:one]").await;
        wait_until(&h.solos, &id, "asked between turns", |e| has(e, "approval.requested") && has(e, "turn.began"))
            .await;
        act(&h, &id, json!({ "type": "message", "member": "lead", "text": "顺便看看" }));
        wait_until(&h.solos, &id, "the message queued", queued).await;
        let key = data_of(&events(&h.solos, &id), "approval.requested")[0]["key"].clone();
        act(&h, &id, json!({ "type": "approve", "member": "lead", "key": key, "allow": true, "option": "a1" }));
        wait_logged(&h, "bg one was told a1").await;
        let asked = now_ms();
        let answered = || replied(&events(&h.solos, &id), "顺便看看");
        assert!(settle(&h.solos, Duration::from_secs(15), answered).await, "{kind}: {} ms", now_ms() - asked);
        assert!(is_running(pid(&h, "one")), "{kind}: the command goes on");
    }
}

/// The person decides a request just as the turn ends: whoever asked, a subagent that goes on, hears it.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_decided_as_the_turn_ends_is_answered() {
    let h = on_kind("bg-decided", "claude", |_| {});
    for n in 1..=4 {
        std::fs::write(h.dir.join("fake/goal-asks"), "").unwrap();
        let id = chat(&h.solos, "m1", "[hold] 等一下").await;
        wait_until(&h.solos, &id, "asked", |e| has(e, "approval.requested")).await;
        let key = data_of(&events(&h.solos, &id), "approval.requested")[0]["key"].as_str().unwrap().to_string();
        let solo = h.solos.solo(&id).unwrap();
        let ends = || {
            // The turn is over and its loop has not seen to it yet, as the decision comes.
            let mut st = solo.hub.st.lock().unwrap();
            std::fs::write(h.dir.join("fake/chat-go"), "").unwrap();
            std::thread::sleep(Duration::from_millis(600));
            let pending = st.pending.remove(&key).unwrap();
            let yes = Decision::Approval { allow: true, option: Some("a1".into()), said: None };
            assert!(pending.tx.send(yes).is_ok());
        };
        tokio::task::block_in_place(ends);
        let told = || h.calls().matches("goal was told a1").count() == n;
        assert!(settle(&h.solos, Duration::from_secs(10), told).await, "{n}: {}", h.calls());
    }
}

/// The person stops a turn of its own in the middle of a call that never comes back: the turn is over all the same,
/// also where the agent does not say so, and the next message goes in.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_turn_of_its_own_waits_for_no_call() {
    let h = on_kind("bg-stuck", "opencode", |_| {});
    for file in ["own-call", "own-hold"] {
        std::fs::write(h.dir.join("fake").join(file), "").unwrap();
    }
    let id = chat(&h.solos, "m1", "[bg:one]").await;
    wait_until(&h.solos, &id, "the turn over", |e| has(e, "background.started") && idle(e)).await;
    finish(&h, "one", "");
    let in_call = |e: &[Event]| data_of(e, "tool.started").iter().any(|d| d["callId"] == "own-call");
    wait_until(&h.solos, &id, "the call of its own turn", in_call).await;
    act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
    wait_logged(&h, "own turn cancelled").await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "接着来" }));
    let answered = || replied(&events(&h.solos, &id), "接着来");
    assert!(settle(&h.solos, Duration::from_secs(15), answered).await, "it waits for the call");
}

/// A chat with something in the background is at work: it does not close to make room for another, whoever
/// asks, and quitting Janus asks first. Once nothing runs it is as any.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_stays_open_while_something_runs() {
    let h = on_kind("bg-room", "codex", |s| s.sessions.max_open_chats = 1);
    let id = chat(&h.solos, "m1", "[bg:one]").await;
    wait_until(&h.solos, &id, "the turn over", |e| has(e, "background.started") && idle(e)).await;
    let other = chat(&h.solos, "m1", "另一个").await;
    wait_until(&h.solos, &other, "the reply", |e| replied(e, "另一个") && idle(e)).await;
    h.solos.park(&id);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(is_running(pid(&h, "one")) && !has(&events(&h.solos, &id), "session.parked"));
    assert_ne!(h.solos.idlest().map(|(_, id)| id), Some(id.clone()));
    assert_eq!((h.solos.at_work(), h.solos.quit_cuts_off()), (vec![id.clone()], Some(CutOff::Work)));
    finish(&h, "one", "");
    wait_until(&h.solos, &id, "it is over", |e| has(e, "background.ended")).await;
    assert!(h.solos.at_work().is_empty());
    act(&h, &other, json!({ "type": "message", "member": "lead", "text": "再说" }));
    wait_until(&h.solos, &id, "it closes", |e| has(e, "session.parked")).await;
}

/// The person stops the chat, or it is deleted, or its agent dies: the commands end with it, and the
/// conversation says so where there still is one.
#[tokio::test(flavor = "multi_thread")]
async fn the_commands_end_with_the_session() {
    for kind in KINDS {
        let h = on_kind("bg-ends", kind, |_| {});
        let id = chat(&h.solos, "m1", "[bg:one]").await;
        wait_until(&h.solos, &id, "the turn over", |e| has(e, "background.started") && idle(e)).await;
        eventually("it wrote something", || h.calls().contains("bg one wrote")).await;
        act(&h, &id, json!({ "type": "cancel" }));
        wait_until(&h.solos, &id, "its end on record", |e| has(e, "background.ended")).await;
        let ended = &data_of(&events(&h.solos, &id), "background.ended")[0];
        assert_eq!(ended["how"], "closed", "{kind}");
        // What Codex's wrote before its turn was over is the start of it.
        let first = if kind == "codex" { "one 0" } else { "one 1" };
        assert!(ended["output"].as_str().unwrap().starts_with(first), "{kind}: {ended}");
        gone("its process", pid(&h, "one")).await;

        let id = chat(&h.solos, "m1", "[bg:two]").await;
        wait_until(&h.solos, &id, "the turn over", |e| has(e, "background.started") && idle(e)).await;
        assert!(h.solos.delete_solo(&id).await.is_ok());
        gone("the deleted chat's process", pid(&h, "two")).await;
    }
}

/// After a restart the conversation says the commands are gone, once.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_says_they_are_gone() {
    let h = on_kind("bg-restart", "claude", |_| {});
    let id = chat(&h.solos, "m1", "[bg:one] [bg:two]").await;
    wait_until(&h.solos, &id, "the turn over", |e| count(e, "background.started") == 2 && idle(e)).await;
    finish(&h, "one", "");
    wait_until(&h.solos, &id, "one over", |e| has(e, "background.ended") && says(e, "one 跑完了")).await;
    stop(&h.solos).await;
    gone("its process", pid(&h, "two")).await;
    let after = served_solos(&h.dir, |_| {});
    after.recover().unwrap();
    after.recover().unwrap();
    let ended = data_of(&events(&after, &id), "background.ended");
    let how: Vec<_> = ended.iter().map(|d| (d["id"].as_str().unwrap(), d["how"].as_str().unwrap())).collect();
    assert_eq!(how, [("task-one", "completed"), ("task-two", "lost")]);
}

/// A command that writes tens of thousands of lines: what goes out live and on record is its end.
#[tokio::test(flavor = "multi_thread")]
async fn a_flood_of_output_is_kept_short() {
    for kind in KINDS {
        let h = on_kind("bg-flood", kind, |_| {});
        let mut live = h.solos.k.live.subscribe();
        let id = chat(&h.solos, "m1", "[bg:flood:60000]").await;
        wait_until(&h.solos, &id, "the turn over", |e| has(e, "background.started") && idle(e)).await;
        let frame = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let f = live.recv().await;
                if let Ok(f) = f
                    && f.data["kind"] == "background"
                    && f.data["output"].as_str().is_some_and(|o| o.contains("flood 600"))
                {
                    return f.data;
                }
            }
        });
        let frame = frame.await.expect("its output goes out");
        assert!(frame["output"].as_str().unwrap().lines().count() <= 16, "{kind}: {frame}");
        finish(&h, "flood", "");
        wait_until(&h.solos, &id, "over", |e| has(e, "background.ended")).await;
        let ended = data_of(&events(&h.solos, &id), "background.ended").remove(0);
        let size = ended.to_string().len();
        assert!((1000..40_000).contains(&size), "{kind}: {size}");
        let full = ended["full"]["output"].as_str().unwrap();
        assert!(full.contains("flood 600"), "{kind}: its end");
        for (said, of) in [(full, "what is kept"), (ended["output"].as_str().unwrap(), "what the row says")] {
            assert!(said.starts_with("flood "), "{kind}: {of} begins with a whole line: {}", &said[..40]);
        }
    }
}

/// What colors its output and draws over its own line reads as a terminal shows it, while it runs and on record.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_command_draws_reads_as_its_terminal_shows_it() {
    for kind in KINDS {
        let h = on_kind("bg-bar", kind, |_| {});
        let mut live = h.solos.k.live.subscribe();
        let id = chat(&h.solos, "m1", "[bg:bar]").await;
        let plain = |out: &str| !out.is_empty() && out.lines().all(|l| l.starts_with("bar ") && !l.contains('\u{1b}'));
        let frame = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                if let Ok(f) = live.recv().await
                    && f.data["kind"] == "background"
                {
                    return f.data["output"].as_str().unwrap().to_owned();
                }
            }
        });
        let frame = frame.await.expect("its output goes out");
        assert!(plain(&frame), "{kind}: {frame:?}");
        finish(&h, "bar", "");
        wait_until(&h.solos, &id, "over", |e| has(e, "background.ended")).await;
        let ended = data_of(&events(&h.solos, &id), "background.ended").remove(0);
        let out = ended["full"]["output"].as_str().or(ended["output"].as_str()).unwrap();
        assert!(plain(out), "{kind}: {out:?}");
    }
}

/// What a subagent left in the background is followed with the chat's own, in the turn and after it. What the person
/// stops once the turn is over is all of it, the subagent too.
#[tokio::test(flavor = "multi_thread")]
async fn a_subagents_command_is_followed_and_all_stop_together() {
    for kind in ["claude", "codex"] {
        let h = on_kind("bg-kid", kind, |_| {});
        let id = chat(&h.solos, "m1", "[bg:web] [bg-kid:jobs] 都开起来").await;
        wait_until(&h.solos, &id, "the turn over", |e| replied(e, "[bg:web] [bg-kid:jobs] 都开起来") && idle(e)).await;
        let evs = events(&h.solos, &id);
        let mut started: Vec<String> =
            data_of(&evs, "background.started").iter().map(|d| d["id"].as_str().unwrap().to_owned()).collect();
        started.sort();
        assert_eq!(started, ["task-jobs", "task-web"], "{kind}");
        assert_eq!(data_of(&evs, "subagent.spawned").len(), 1, "{kind}");
        assert_eq!(count(&evs, "tool.call"), 1, "{kind}: the subagent's call is on its own page");
        let solo = h.solos.solo(&id).unwrap();
        assert!(solo.subagents_at_work(), "{kind}");

        act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
        let over = |e: &[Event]| count(e, "background.ended") == 2 && has(e, "subagent.ended");
        wait_until(&h.solos, &id, "all of it over", over).await;
        let evs = events(&h.solos, &id);
        assert!(data_of(&evs, "background.ended").iter().all(|d| d["how"] == "stopped"), "{kind}");
        assert_eq!(data_of(&evs, "subagent.ended")[0]["state"], "cancelled", "{kind}");
        assert!(!has(&evs, "session.notice"), "{kind}: nothing it could not stop");
        for name in ["web", "jobs"] {
            gone(name, pid(&h, name)).await;
        }
        assert!(!solo.at_work(), "{kind}");
    }
}

/// A chat handed out (by the project hub, a Loop or the steward) is over for who waits for it once its turn is: its
/// agent does not leave work behind, which would come back as done.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_handed_out_keeps_its_commands_in_the_turn() {
    use janus_kernel::records::RecordOrigin;
    let h = on_kind("bg-handed", "claude", |_| {});
    for origin in [RecordOrigin::Steward { dispatch_key: None }, RecordOrigin::Chat { chat_id: "r1".into() }] {
        let c = NewChat { who: One::Employee("m1".into()), text: "[bg:one]".into(), ..NewChat::default() };
        let id = h.solos.start_chat(c, origin).unwrap();
        wait_until(&h.solos, &id, "its turn over", |e| replied(e, "[bg:one]") && idle(e)).await;
        assert!(!has(&events(&h.solos, &id), "background.started"));
    }
    assert!(!h.calls().contains("background on") && h.calls().matches("background off").count() == 2);
}

/// Only a chat's agent may: of a Loop's nothing is shown, and Claude Code is kept from it.
#[tokio::test(flavor = "multi_thread")]
async fn a_loops_agent_keeps_its_commands_in_the_turn() {
    for kind in KINDS {
        let h = on_kind("bg-loop", kind, |_| {});
        let id = chat(&h.solos, "m1", "你好").await;
        wait_until(&h.solos, &id, "the reply", |e| replied(e, "你好")).await;
        let (_, solo) = new_loop(&h.solos, "[bg:one] 看一眼", Value::Null, true).await;
        wait_until(&h.solos, &solo, "its turn over", idle).await;
        let told: Vec<String> = h.calls().lines().filter(|l| l.starts_with("background ")).map(str::to_owned).collect();
        // Codex is told all the same, and what it says of them goes nowhere.
        let on = if kind == "codex" { "background on" } else { "background off" };
        assert_eq!(told, ["background on", on], "{kind}");
        assert!(!events(&h.solos, &solo).iter().any(|e| e.kind.starts_with("background.")), "{kind}");
    }
}
