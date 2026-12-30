//! How a collaborator hands its subtask back: its result (`submit`) or a question for the
//! lead (`ask`), each a tool call instead of text in its reply. A result is checked as it
//! comes in, so a malformed one goes straight back to the agent in the same turn; what the agent
//! handed in is taken by the attempt when the turn ends.

use crate::Runs;
use crate::board::tools::no_subtask;
use crate::board::tools::*;
use crate::orchestrator::*;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_model::json::texts;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::run::event_data::BoardPostKind;
use janus_model::run::issues::{Found, ToClose};
use janus_model::run::subtasks::SubtaskDef;
use janus_model::tools::common::{AskArgs, read};
use serde_json::Value;
use serde_json::json;

/// What a collaborator's session handed in during its attempt, kept until the turn ends.
#[derive(Clone, Debug)]
pub enum Handed {
    /// Its result; `at` when it was taken.
    Result { attempt: String, result: HandedIn, at: std::time::Instant },
    /// A question for the lead.
    Question { attempt: String, question: AskArgs },
    /// What a critique came to (`report_issues`); `at` when it was taken.
    Critique { attempt: String, report: Report, at: std::time::Instant },
}

/// A result as `submit` takes it: what whoever goes on from it has to know, in the
/// assignee's words, and what it did not do or could not check, for the run's issues.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HandedIn {
    pub summary: String,
    pub unresolved: Vec<Found>,
    /// The issues it was sent back with and left as they were, by id.
    pub unchanged: Vec<String>,
}

impl HandedIn {
    /// What stands for the result of a subtask the person ended before its agent handed one in: it
    /// says so and nothing more (the reply is not read for one).
    pub fn person_ended(lang: Lang) -> HandedIn {
        let summary = lang.pick(
            "用户在会话里直接结束了这个子任务，Agent 没有交结果；做到哪里以工作目录里的现状为准",
            "The user ended this subtask in its session before the agent handed in a result; what is in the working directory now is what was done",
        );
        HandedIn { summary: summary.into(), ..HandedIn::default() }
    }
}

/// What whoever critiqued the work found: the new issues, and which of the earlier ones are gone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub found: Vec<Found>,
    pub gone: Vec<String>,
    /// The known gaps that are to be closed.
    pub close: Vec<ToClose>,
}

impl Handed {
    pub fn attempt(&self) -> &str {
        match self {
            Handed::Result { attempt, .. } | Handed::Question { attempt, .. } | Handed::Critique { attempt, .. } => {
                attempt
            }
        }
    }
}

impl Runs {
    /// The attempt subtask `subtask` is on, and its definition, for a tool call from its session.
    pub fn running(&self, run: &Run, subtask: &str) -> std::result::Result<(String, SubtaskDef), String> {
        let st = run.hub.st.lock().unwrap();
        let t = st.subtasks.iter().find(|t| t.def.id == subtask);
        match t.and_then(|t| Some((t.attempt()?.to_string(), t.def.clone()))) {
            Some(running) => Ok(running),
            None => Err(tr!(run.hub.lang, "子任务 {subtask} 现在没有在执行", "Subtask {subtask} is not running now")),
        }
    }

    /// `submit`: take the subtask's result: a paragraph on it, and what is left
    /// unresolved, each with its basis. Handed in without the paragraph, too long, or with something unresolved
    /// that rests on nothing, it goes back with every problem.
    pub fn board_submit(&self, run: &Run, subtask: &str, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let (attempt, _) = self.running(run, subtask)?;
        let summary = args["summary"].as_str().unwrap_or("").trim().to_string();
        let mut wrong = vec![];
        let length = summary.chars().count();
        if length == 0 {
            wrong.push(lang.pick("summary 不能为空", "summary cannot be empty").to_string());
        } else if length > SUMMARY_MAX_CHARS {
            wrong.push(tr!(
                lang,
                "summary 有 {length} 个字符，最多 {SUMMARY_MAX_CHARS} 个：长内容写进文件，这里给出路径",
                "summary is {length} characters long, at most {SUMMARY_MAX_CHARS}: put long content in a file and give its path here"
            ));
        }
        let mut unresolved = match &args["unresolved"] {
            Value::Null => vec![],
            given => Found::read(given, "unresolved", lang).unwrap_or_else(|errors| {
                wrong.extend(errors);
                vec![]
            }),
        };
        let unchanged = texts(&args["unchanged"]);
        {
            let critiques = run.critiques.lock().unwrap();
            let unknown = unchanged.iter().filter(|id| !critiques.answers_for(subtask, id));
            wrong.extend(unknown.map(|id| {
                tr!(
                    lang,
                    "unchanged 里的 {id} 不是要这个子任务改的问题",
                    "unchanged: {id} is not an issue this subtask was to fix"
                )
            }));
        }
        if !wrong.is_empty() {
            let list = wrong.iter().map(|g| format!("- {g}")).collect::<Vec<_>>().join("\n");
            return Err(tr!(lang, "结果没有收下：\n{list}", "The result was not taken:\n{list}"));
        }
        unresolved.iter_mut().for_each(|f| f.subtask = Some(subtask.to_string()));
        let taken = Handed::Result {
            attempt: attempt.clone(),
            result: HandedIn { summary, unresolved, unchanged },
            at: std::time::Instant::now(),
        };
        let before = run.hub.st.lock().unwrap().handed.insert(subtask.to_string(), taken);
        // A result after a question in the same turn: the agent settled it itself.
        Ok(match before.filter(|h| h.attempt() == attempt) {
            Some(Handed::Question { .. }) => lang
                .pick("已收下。之前的提问不再转给负责人。", "Taken. Your earlier question no longer goes to the lead."),
            _ => lang.pick("已收下。", "Taken."),
        }
        .into())
    }

    /// `ask`: a question for the lead. It goes there when the turn ends (to the person while no lead is on
    /// duty); the answer comes as the next prompt. A subtask too big for one is put as a question too.
    pub fn board_ask(&self, run: &Run, subtask: &str, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let (attempt, _) = self.running(run, subtask)?;
        let question: AskArgs = read(args, lang)?;
        if question.question.trim().is_empty() {
            return Err(lang.pick("question 不能为空", "question cannot be empty").into());
        }
        // One thing is handed in per turn, and a result taken stays taken: a question after it
        // would silently drop it.
        if matches!(run.hub.st.lock().unwrap().handed.get(subtask), Some(h @ Handed::Result { .. }) if h.attempt() == attempt)
        {
            return Err(lang
                .pick(
                    "这一轮你已经交了结果，不能再提问。还要负责人决定的事写进结果的 summary，再用 submit 交一次（替换这一份），负责人会看到。",
                    "You already handed in a result this turn, so you cannot ask now. Put what still needs the lead's decision in the result's summary and hand it in again with submit (it replaces this one); the lead will see it.",
                )
                .into());
        }
        run.hub.st.lock().unwrap().handed.insert(subtask.to_string(), Handed::Question { attempt, question });
        Ok(if self.lead_decides(run) {
            lang.pick(
                "已记下，这一轮结束后送给负责人。现在就结束这一轮，回答会作为下一条消息送来。",
                "Noted; it goes to the lead when this turn ends. End the turn now: the answer comes as your next message.",
            )
        } else {
            lang.pick(
                "已记下，负责人现在不在，这一轮结束后送给用户。现在就结束这一轮，回答会作为下一条消息送来。",
                "Noted; the lead is not there now, so it goes to the user when this turn ends. End the turn now: the answer comes as your next message.",
            )
        }
        .into())
    }

    /// What the session of subtask `subtask` handed in during attempt `attempt`, taken for good.
    pub fn take_handed(&self, run: &Run, subtask: &str, attempt: &str) -> Option<Handed> {
        let mut st = run.hub.st.lock().unwrap();
        match st.handed.get(subtask) {
            Some(h) if h.attempt() == attempt => st.handed.remove(subtask),
            _ => None,
        }
    }
}

impl Runs {
    /// A collaborator writes progress or a note to the board while it works; what it has to wait on
    /// the lead for is a question (`ask`), which ends its turn.
    pub fn board_post(&self, run: &Run, subtask: &str, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let text = args["text"].as_str().unwrap_or("").trim();
        if text.is_empty() {
            return Err(tr!(lang, "text 不能为空", "text cannot be empty"));
        }
        if text.chars().count() > POST_MAX_CHARS {
            return Err(tr!(lang, "text 超过 {POST_MAX_CHARS} 个字符", "text is over {POST_MAX_CHARS} characters"));
        }
        let kind = match args["kind"].as_str().map(|k| (k, BoardPostKind::parse(k))) {
            None => BoardPostKind::Progress,
            Some((_, Some(kind))) => kind,
            Some((other, None)) => {
                return Err(tr!(
                    lang,
                    "kind 只能是 progress 或 note，不能是 {other}；需要负责人决定才能继续时用 ask",
                    "kind must be progress or note, not {other}; when you need the lead's decision to go on, use ask"
                ));
            }
        };
        let member = run
            .hub
            .st
            .lock()
            .unwrap()
            .subtasks
            .iter()
            .find(|t| t.def.id == subtask)
            .map(|t| t.member.clone())
            .ok_or_else(|| no_subtask(lang, subtask))?;
        let label = kind.label(Lang::Zh);
        self.sessions.emit(
            run,
            ev(EventKind::BoardPosted, Actor::of(&member), format!("{label}：{}", clip(text, 80)))
                .subtask(subtask)
                .to(Actor::Lead)
                .data(json!({ "kind": kind, "text": text })),
        );
        Ok(lang.pick("已写到看板。", "Written to the board.").into())
    }
}
