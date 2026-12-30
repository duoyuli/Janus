//! The `janus` tools of a Loop's session: what each does, and how it is described to a Loop, which
//! depends on who gets what it finds (`Dispatches`).

use super::{LoopState, NEXT_WAKE_RANGE, WakeReason, next_wake};
use crate::Solos;
use crate::solo::Solo;
use janus_base::lang::Lang;
use janus_base::util::now_ms;
use janus_base::{tr, wire_enum};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::tools::{Dispatches, act_hints, ask_user_schema, settle_questions_definition};
use serde_json::{Value, json};
use std::sync::Arc;

wire_enum! {
    /// A tool a Loop's session has, in place of the board's.
    pub enum LoopTool {
        Dispatch = "dispatch",
        AskUser = "ask_user",
        SettleQuestions = "settle_questions",
        NextWake = "next_wake",
    }
}

/// What `dispatch` does when a team gets what the Loop finds.
const TO_A_TEAM: (&str, &str) = (
    "dispatch：把一件事派成这个项目的一个目标任务；同一件事的任务还在进行时，把新情况转告给它。",
    "dispatch: start a goal run in this project for something; while the run for it is still at work, pass it the news instead.",
);

/// What `dispatch` does when one person gets it.
const TO_ONE: (&str, &str) = (
    "dispatch：为一件事在这个项目里开一个对话，交给一个人去做；已经为它开过的，把新情况转告到那个对话。",
    "dispatch: open a chat in this project for something, for one person to do it; when there is a chat for it already, pass that chat the news instead.",
);

impl LoopTool {
    /// The tools of a Loop whose finds go where `dispatches` says: without anyone to hand them to
    /// there is no `dispatch`.
    pub fn of(dispatches: Dispatches) -> impl Iterator<Item = LoopTool> {
        LoopTool::ALL.iter().copied().filter(move |t| *t != LoopTool::Dispatch || dispatches != Dispatches::Nothing)
    }

    /// Tool `name` of such a Loop, if it has it.
    pub fn named(name: &str, dispatches: Dispatches) -> Option<LoopTool> {
        LoopTool::of(dispatches).find(|t| t.as_str() == name)
    }

    /// What the `janus` server's `instructions` say of a Loop's tools, one line each.
    pub fn lines(dispatches: Dispatches) -> &'static [(&'static str, &'static str)] {
        const LINES: [(&str, &str); 3] = [
            ("ask_user：把只有用户能做的决定交给用户。", "ask_user: hand a decision only the person can make to them."),
            (
                "settle_questions：用户在对话里答了你交出的问题时，撤回答到的那几个。",
                "settle_questions: withdraw the questions you handed the person that they answered in the conversation.",
            ),
            ("next_wake：在时间表之外约一次醒来。", "next_wake: wake once more outside your schedule."),
        ];
        const RUNS: [(&str, &str); 4] = [TO_A_TEAM, LINES[0], LINES[1], LINES[2]];
        const CHATS: [(&str, &str); 4] = [TO_ONE, LINES[0], LINES[1], LINES[2]];
        match dispatches {
            Dispatches::Nothing => &LINES,
            Dispatches::Chats => &CHATS,
            Dispatches::Runs => &RUNS,
        }
    }

    /// What `tools/list` says about the tool, in `lang`: what it does and how and when to use it,
    /// given what the Loop dispatches; its name is the enum's.
    pub fn definition(self, dispatches: Dispatches, lang: Lang) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        let mut d = match self {
            LoopTool::Dispatch => {
                let (about, goal) = match dispatches {
                    Dispatches::Chats => (
                        t(
                            "为会改变东西的事（代码、文档、配置）在这个项目里开一个对话，交给定好的那个人去做。一件事一个 key，不要换个 key 再派同一件事。用派出过的 key 再调用不会另开：goal 作为新情况转告到那个对话。对方回复时会唤醒你并带上回复；那是对话的回复，没有人核对过，用户也可能在那个对话里接着说。",
                            "Open a chat in this project, with the person set to do it, for anything that changes things (code, documents, configuration). One key per thing: do not dispatch the same thing again under another key. A call with a key already dispatched opens nothing: goal goes to that chat as news. Their reply wakes you and comes with it; it is what the chat says, not a delivery anyone checked, and the person may go on talking in that chat.",
                        ),
                        t(
                            "做什么、为什么、来源在哪里、怎样算完成，让对方不靠你也能开工。转告时写它不知道的新情况（新信息、变了的要求），要能独立看懂。",
                            "What to do, why, where the source is and how to tell it is done, so they can work from it without you. When passing news, what the chat does not know (new information, a changed requirement), standing on its own.",
                        ),
                    ),
                    Dispatches::Runs | Dispatches::Nothing => (
                        t(
                            "为会改变东西的事（代码、文档、配置）在这个项目开一个目标任务。它经过 Janus 的派发队列，由团队执行，结果进用户的收件箱。一件事一个 key，不要换个 key 再派同一件事。用派出过的 key 再调用不会再派：那个任务还在进行时，goal 作为新情况转告给它的负责人；已经结束的，返回它的结果。任务结束时会唤醒你并带上结果。",
                            "Start a goal run in this project for anything that changes things (code, documents, configuration). It goes through Janus's dispatch queue, goes to its team and ends in the person's inbox. One key per thing: do not dispatch the same thing again under another key. A call with a key already dispatched starts nothing: while that run is at work, goal goes to its lead as news; once it has ended, you get what it came to. Its end wakes you with what it came to.",
                        ),
                        t(
                            "做什么、为什么、来源在哪里、怎样算完成，让团队不靠你也能开工。转告时写它不知道的新情况（新信息、变了的要求），要能独立看懂。",
                            "What to do, why, where the source is and how to tell it is done, so a team can work from it without you. When passing news, what the run does not know (new information, a changed requirement), standing on its own.",
                        ),
                    ),
                };
                json!({
                    "description": about,
                    "inputSchema": { "type": "object", "properties": {
                        "goal": { "type": "string", "description": goal },
                        "key": { "type": "string", "description": t(
                            "表示这件事的稳定 key，例如 github:owner/repo#123；派事和转告时必写。",
                            "A stable key for what this is about, e.g. github:owner/repo#123; always given when you dispatch or pass news."
                        ) },
                        "question": { "type": "string", "description": t(
                            "回答派出去的问你的问题或审批时写：消息里给出的编号，例如 #4，goal 就是回答，不用写 key。",
                            "To answer a question or an approval of something you dispatched: its number, as its message gave it (#4, say); goal is then the answer, and key is not needed."
                        ) },
                        "source_url": { "type": "string", "description": t("请求来源的链接，如果有。", "Link to where the request came from, if any.") }
                    }, "required": ["goal"] },
                    "annotations": act_hints()
                })
            }
            LoopTool::AskUser => json!({
                "description": t(
                    "把只有用户能做的决定交到用户的收件箱；别人都决定不了时才问。不要等回答：回答会唤醒你，写在那次醒来的提示里。",
                    "Hand a decision only the person can make to their inbox; ask only when nobody else can decide. Do not wait for the answer: it wakes you and comes in that wake's prompt."
                ),
                "inputSchema": ask_user_schema(lang),
                "annotations": act_hints()
            }),
            LoopTool::SettleQuestions => settle_questions_definition(lang),
            LoopTool::NextWake => json!({
                "description": match dispatches {
                    Dispatches::Runs => t(
                        "在时间表之外再醒来一次，在这一轮结束后 60 秒到 24 小时之间，例如再看一眼 Janus 之外的东西；在停下前调用。时间表到点（或只在用户叫你时）、用户回答你、派出的任务结束时你本来就会醒，这些不用它：不要用它等派出的任务。时间表会更早叫醒你时，它会告诉你。时间表照旧。用户能看到时间和原因。",
                        "Wake once more at a time outside your schedule, 60 seconds to 24 hours after this turn ends, for example to look at something outside Janus again; call it before you stop. You wake anyway on your schedule (or only when the person calls you), when they answer you and when a run you dispatched ends, so it is not for those: do not use it to wait for a dispatched run. When your schedule wakes you sooner, it tells you so. Your schedule goes on as before. The person sees when and why.",
                    ),
                    Dispatches::Chats => t(
                        "在时间表之外再醒来一次，在这一轮结束后 60 秒到 24 小时之间，例如再看一眼 Janus 之外的东西；在停下前调用。时间表到点（或只在用户叫你时）、用户回答你、你开的对话回复时你本来就会醒，这些不用它：不要用它等对话的回复。时间表会更早叫醒你时，它会告诉你。时间表照旧。用户能看到时间和原因。",
                        "Wake once more at a time outside your schedule, 60 seconds to 24 hours after this turn ends, for example to look at something outside Janus again; call it before you stop. You wake anyway on your schedule (or only when the person calls you), when they answer you and when a chat you opened replies, so it is not for those: do not use it to wait for a chat's reply. When your schedule wakes you sooner, it tells you so. Your schedule goes on as before. The person sees when and why.",
                    ),
                    Dispatches::Nothing => t(
                        "在时间表之外再醒来一次，在这一轮结束后 60 秒到 24 小时之间，例如再看一眼 Janus 之外的东西；在停下前调用。时间表到点（或只在用户叫你时）、用户回答你时你本来就会醒，这些不用它。时间表会更早叫醒你时，它会告诉你。时间表照旧。用户能看到时间和原因。",
                        "Wake once more at a time outside your schedule, 60 seconds to 24 hours after this turn ends, for example to look at something outside Janus again; call it before you stop. You wake anyway on your schedule (or only when the person calls you) and when they answer you, so it is not for those. When your schedule wakes you sooner, it tells you so. Your schedule goes on as before. The person sees when and why.",
                    ),
                },
                "inputSchema": { "type": "object", "properties": {
                    "after_seconds": { "type": "integer", "description": t("秒数，60 到 86400。", "Seconds, 60 to 86400.") },
                    "reason": { "type": "string", "description": t("一句话说明为什么是那时；用户能看到。", "One short sentence on why then; the person sees it.") }
                }, "required": ["after_seconds", "reason"] },
                "annotations": act_hints()
            }),
        };
        d["name"] = json!(self.as_str());
        d
    }
}

impl Solos {
    /// The tools of a Loop's session (`janus`), in place of the board's.
    pub async fn loop_tool(
        &self,
        run: &Arc<Solo>,
        tool: LoopTool,
        args: &Value,
    ) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let def = self.loop_of(&run.hub.id).ok_or_else(|| deleted(lang))?;
        let failed = |e: anyhow::Error| format!("{e:#}");
        match tool {
            LoopTool::Dispatch => self.loop_dispatch(&def, args, lang).await.map_err(failed),
            LoopTool::AskUser => {
                self.sessions.escalate(&**run, args, None)?;
                Ok(tr!(lang, "已交给用户决定。", "Handed to the person to decide."))
            }
            LoopTool::SettleQuestions => self.sessions.settle_questions(&**run, args),
            LoopTool::NextWake => {
                if def.state == LoopState::Paused {
                    return Err(tr!(
                        lang,
                        "值班暂停着：暂停时只在用户叫你或回答你时醒来，约不了时间",
                        "This Loop is paused: while paused it wakes only when the person calls or answers you, so no time can be set"
                    ));
                }
                let secs = args["after_seconds"]
                    .as_i64()
                    .ok_or_else(|| tr!(lang, "after_seconds 要是秒数", "after_seconds must be a number of seconds"))?;
                let secs = secs.clamp(*NEXT_WAKE_RANGE.start(), *NEXT_WAKE_RANGE.end());
                let reason = args["reason"].as_str().unwrap_or("").trim();
                let now = now_ms();
                {
                    let mut timers = self.loops.timers.lock().unwrap();
                    let Some(wake) = timers.get_mut(&def.id).and_then(|t| t.wake.as_mut()) else {
                        return Err(tr!(
                            lang,
                            "现在不是一次醒来：只有醒来的那一轮能约下次什么时候醒",
                            "This is not a wake: only a wake's turn can set when to wake next"
                        ));
                    };
                    if let Some((at, WakeReason::Timer)) =
                        next_wake(&def, now, Some(now + secs * 1000), &self.k.time_zone())
                    {
                        let at = janus_model::schedule::local(at, &self.k.time_zone());
                        return Ok(tr!(
                            lang,
                            "不用约：按时间表你在 {at} 就会醒，比这更早。",
                            "No need: your schedule wakes you at {at}, which is sooner."
                        ));
                    }
                    wake.chosen_secs = Some(secs);
                }
                self.sessions.emit(
                    run,
                    ev(EventKind::LoopNextWake, Actor::Lead, format!("约了这次干完后 {secs} 秒再来看一眼：{reason}"))
                        .data(json!({ "seconds": secs, "reason": reason })),
                );
                Ok(tr!(
                    lang,
                    "好，这一轮结束后 {secs} 秒再醒来一次；时间表照旧。",
                    "OK: you wake once more {secs} seconds after this turn ends; your schedule goes on as before."
                ))
            }
        }
    }
}

/// What a Loop's tool says when its Loop was deleted meanwhile.
fn deleted(lang: Lang) -> String {
    tr!(lang, "这个值班已经被删除", "This Loop was deleted")
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [Dispatches; 3] = [Dispatches::Nothing, Dispatches::Chats, Dispatches::Runs];

    /// Each tool reads the same way in both languages, and only a Loop that hands work to someone has
    /// `dispatch`: neither its list nor its server's lines name it otherwise, and a call finds none.
    #[test]
    fn a_loop_that_only_tells_the_person_has_no_dispatch() {
        for kind in KINDS {
            for tool in LoopTool::of(kind) {
                let (zh, en) = (tool.definition(kind, Lang::Zh), tool.definition(kind, Lang::En));
                assert_eq!(
                    (zh["name"].clone(), zh["inputSchema"]["required"].clone()),
                    (en["name"].clone(), en["inputSchema"]["required"].clone())
                );
                assert_ne!(zh["description"], en["description"], "{tool:?}");
            }
            let has = kind != Dispatches::Nothing;
            assert_eq!(LoopTool::named("dispatch", kind).is_some(), has, "{kind:?}");
            assert_eq!(LoopTool::lines(kind).iter().any(|(zh, _)| zh.starts_with("dispatch")), has, "{kind:?}");
            assert_eq!(LoopTool::lines(kind).len(), LoopTool::of(kind).count(), "{kind:?}");
        }
        let next = LoopTool::NextWake.definition(Dispatches::Nothing, Lang::Zh);
        assert!(!next["description"].as_str().unwrap().contains("派出"), "{next}");
    }
}
