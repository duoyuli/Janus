//! A plan an agent hands over in a chat, as the person reads and answers it, and the plan mode among the chat's
//! session options.

use super::super::aside;
use super::super::cards::{CardKind, RequestCard};
use super::super::lines::Line;
use super::*;
use janus_model::session::permission::offered;

const PLAN: &str = "# 改 README\n\n1. 加一行\n";

/// A chat whose agent hands over `PLAN` with `options`, which its reply has `said` already.
fn handed_over(options: Value, said: bool) -> Log {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "写说明" })));
    log.add(
        ev("user.message")
            .actor("user")
            .text("写说明")
            .data(json!({ "id": "m1", "text": "写说明", "delivery": "prompt" })),
    );
    log.add(ev("approval.requested").actor("lead").data(json!({
        "key": "p1", "member": "lead", "title": "Approve Plan", "command": "", "toolCallId": "t1", "options": options,
        "plan": { "text": PLAN, "said": said },
    })));
    log
}

fn claude() -> Value {
    json!([
        { "optionId": "auto", "name": "Yes, and use auto mode", "kind": "allow_always", "plan": "approve_auto" },
        { "optionId": "ask", "name": "Yes, manually approve edits", "kind": "allow_once", "plan": "approve_asking" },
        { "optionId": "no", "name": "No, keep planning", "kind": "reject_once", "plan": "revise" },
    ])
}

fn view(log: &Log, l: Lang) -> RecordView {
    log.view_in(l, true, &json!({ "members": [{ "id": "lead", "name": "Claude Code", "lead": true }] }))
}

fn card(log: &Log) -> RequestCard {
    view(log, Lang::Zh).cards.remove(0)
}

fn asked(log: &Log, l: Lang) -> janus_model::shown::Asked {
    match view(log, l).lines.remove(&3) {
        Some(Line::Asked(asked)) => asked,
        other => panic!("{other:?}"),
    }
}

/// A plan one of its subagents hands over says so, where it was asked and in the inbox.
#[test]
fn a_subagents_plan_is_told_from_the_agents_own() {
    let mut log = handed_over(claude(), false);
    log.events.last_mut().unwrap().data.as_mut().unwrap()["subagent"] = json!({ "id": "s1", "name": "查排序" });
    assert_eq!(asked(&log, Lang::Zh).line, "Claude Code 的子 Agent「查排序」写好了计划");
    assert_eq!(asked(&log, Lang::En).line, "Claude Code’s subagent “查排序” wrote a plan");
    let c = card(&log);
    assert!(c.kind == CardKind::Plan && c.facts.contains(&("子 Agent".into(), "查排序".into())), "{:?}", c.facts);
    let e = super::inbox::entries(&log, RecordStatus::Running);
    assert!(e[0].title.contains("的子 Agent 写好了计划"), "{}", e[0].title);
}

/// The card has the whole plan, each way to approve it in the person's words, one that gives it up, and where to
/// say what to change; the conversation shows the plan where it was handed over.
#[test]
fn a_plan_is_read_whole_and_answered_in_the_persons_words() {
    let log = handed_over(claude(), false);
    let c = card(&log);
    assert_eq!((c.kind, c.text.as_str()), (CardKind::Plan, PLAN));
    let labels: Vec<_> = c.actions.iter().map(|a| (a.label.as_str(), a.deny)).collect();
    assert_eq!(labels, [("同意，由它判断要不要问", false), ("同意，改文件前问我", false), ("不做", true)]);
    assert!(c.always.is_empty(), "approving a plan allows nothing for good: {}", c.always);
    let reply = serde_json::to_value(c.reply.unwrap()).unwrap();
    assert_eq!(
        (&reply["text"], &reply["body"]["option"], &reply["body"]["allow"]),
        (&json!("note"), &json!("no"), &json!(false))
    );

    let a = asked(&log, Lang::Zh);
    assert_eq!((a.text.as_str(), a.markdown, a.plan, a.command.as_str()), (PLAN, true, true, ""));
    assert_eq!(a.line, "Claude Code 写好了计划");
    assert_eq!(asked(&log, Lang::En).line, "Claude Code wrote a plan");
    assert_eq!(asked(&handed_over(claude(), true), Lang::Zh).text, "", "said in the reply right above");

    // Grok has an answer of its own that gives the plan up.
    let grok = json!([
        { "optionId": "approve", "name": "Approve", "kind": "allow_once", "plan": "approve" },
        { "optionId": "revise", "name": "Request changes", "kind": "reject_once", "plan": "revise" },
        { "optionId": "drop", "name": "Quit plan mode", "kind": "reject_once", "plan": "drop" },
    ]);
    let c = card(&handed_over(grok, false));
    let options: Vec<_> = c.actions.iter().map(|a| a.body["option"].as_str().unwrap()).collect();
    assert_eq!(options, ["approve", "drop"]);
    assert!(c.actions[0].prominent && !card(&log).actions.iter().any(|a| a.prominent), "only the one way is suggested");
    assert_eq!(serde_json::to_value(c.reply.unwrap()).unwrap()["body"]["option"], "revise");
}

/// The inbox leads to the plan, and approves nothing from where it cannot be read.
#[test]
fn a_plan_is_approved_only_where_it_is_read() {
    let log = handed_over(claude(), false);
    let e = super::inbox::entries(&log, RecordStatus::Running);
    assert_eq!(e.len(), 1, "{e:?}");
    assert!(e[0].actions.is_empty() && e[0].title.contains("写好了计划"), "{e:?}");
}

/// Once answered, the conversation says how: approved and how it goes on, sent back, or given up.
#[test]
fn a_plan_says_what_became_of_it() {
    for (kind, data, state, said) in [
        ("approval.granted", json!({ "option": "ask", "label": "Yes" }), "已同意", "改文件前问我"),
        ("approval.denied", json!({ "option": "no", "label": "No", "note": "用英文" }), "要它改", "要它改计划"),
        ("approval.denied", json!({ "option": "no", "label": "No" }), "没有做", "没有同意"),
    ] {
        let mut log = handed_over(claude(), false);
        let mut data = data;
        data["key"] = json!("p1");
        log.add(ev(kind).actor("user").data(data));
        assert!(view(&log, Lang::Zh).cards.is_empty());
        let a = asked(&log, Lang::Zh);
        let all = serde_json::to_string(&a).unwrap();
        assert!(a.state.text == state && all.contains(said), "{kind}: {all}");
    }
}

/// A plan mode shows in a chat alone, where the agent has it; the switch of an agent that lists none is on or off in
/// the reader's words and follows what the agent says.
#[test]
fn the_plan_mode_shows_in_a_chat_alone() {
    let mut log = Log::default();
    let mode = json!({ "id": "mode", "name": "Mode", "category": "mode", "type": "select", "via": "config", "current": "default",
        "options": [{ "value": "default", "name": "Manual" }, { "value": "auto", "name": "Auto" }] });
    log.add(ev("session.controls").actor("lead").data(json!({ "controls": [mode],
        "plan": { "control": "mode", "at": 1, "option": { "value": "plan", "name": "Plan" } } })));
    let values = |plans: bool| -> Vec<String> {
        let evs: Vec<&Event> = log.events.iter().collect();
        aside::controls(&evs, plans, Lang::Zh)[0].options.iter().map(|o| o.value.clone()).collect()
    };
    assert_eq!(values(true), ["default", "plan", "auto"]);
    assert_eq!(values(false), ["default", "auto"]);

    let mut log = Log::default();
    log.add(ev("session.controls").actor("lead").data(json!({ "controls": [], "plan": { "switch": {
        "id": "plan-mode", "name": "Plan mode", "category": "plan", "type": "select", "via": "mode", "current": "default",
        "permission": true, "options": [{ "value": "default", "name": "Off" }, { "value": "plan", "name": "On" }] } } })));
    let label = |log: &Log| {
        let evs: Vec<&Event> = log.events.iter().collect();
        aside::controls(&evs, true, Lang::Zh).iter().map(|c| c.value.clone()).collect::<Vec<_>>()
    };
    assert_eq!(label(&log), ["计划模式：关"]);
    log.add(ev("session.control").actor("lead").data(json!({ "id": "plan-mode", "value": "plan", "via": "mode" })));
    assert_eq!(label(&log), ["计划模式：开"]);
    // Grok says the mode it goes on in once a plan is approved.
    log.add(ev("session.control").actor("lead").data(json!({ "id": "mode", "value": "default", "via": "mode" })));
    assert_eq!(label(&log), ["计划模式：关"]);
}

/// The steward and the phone answer a request by its option's place: a plan's are in the agent's order, all of them.
#[test]
fn a_plans_options_keep_the_agents_order() {
    let ids: Vec<_> = offered(&claude(), Lang::Zh).into_iter().map(|o| o.id).collect();
    assert_eq!(ids, ["auto", "ask", "no"]);
}
