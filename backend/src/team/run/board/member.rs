//! How a collaborator hands its subtask back: its result (`janus.submit`) or a question for the
//! lead (`janus.ask`), each a tool call instead of text in its reply. A result is checked as it
//! comes in, so a malformed one goes straight back to the agent in the same turn; what the agent
//! handed in is taken by the attempt when the turn ends.

use crate::app::App;
use crate::engine::record::Actor;
use crate::engine::record::events::EventKind;
use crate::engine::record::log::ev;
use crate::team::run::board::tools::no_subtask;
use crate::team::run::board::tools::*;
use crate::team::run::model::event_data::BoardPostKind;
use crate::team::run::model::evidence::Check;
use crate::team::run::model::subtasks::SubtaskDef;
use crate::team::run::orchestrator::prompts::result_from_json;
use crate::team::run::orchestrator::prompts::*;
use crate::team::run::orchestrator::*;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use serde_json::Value;
use serde_json::json;

/// What a collaborator's session handed in during its attempt, kept until the turn ends.
#[derive(Clone, Debug)]
pub(crate) enum Handed {
    /// Its result; `warned` once Janus told it a criterion is unmet and it may hand in once more,
    /// `again` when Janus told it so on taking this one; `at` when it was taken.
    Result { attempt: String, result: SubtaskResult, warned: bool, again: bool, at: std::time::Instant },
    /// A question for the lead; `split` when a split proposal went with it this turn (such a
    /// pause does not count against the questions an attempt may ask).
    Question { attempt: String, question: Question, split: bool },
}

impl Handed {
    fn attempt(&self) -> &str {
        match self {
            Handed::Result { attempt, .. } | Handed::Question { attempt, .. } => attempt,
        }
    }
}

/// A question for the lead, as the session asked it with `janus.ask`.
#[derive(Clone, Debug)]
pub(crate) struct Question {
    pub text: String,
    pub options: Vec<String>,
    /// The option the collaborator recommends, if any.
    pub recommend: Option<String>,
}

impl Question {
    fn of(args: &Value) -> Option<Question> {
        let text = args["text"].as_str().map(str::trim).filter(|t| !t.is_empty())?.to_string();
        let options = args["options"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|o| o.as_str().map(str::trim))
                    .filter(|o| !o.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let recommend = args["recommend"].as_str().map(str::trim).filter(|r| !r.is_empty()).map(str::to_owned);
        Some(Question { text, options, recommend })
    }
}

impl App {
    /// The attempt subtask `subtask` is on, and its definition, for a tool call from its session.
    fn running(&self, run: &Run, subtask: &str) -> std::result::Result<(String, SubtaskDef), String> {
        let st = run.hub.st.lock().unwrap();
        let t = st.subtasks.iter().find(|t| t.def.id == subtask);
        match t.and_then(|t| Some((t.attempt()?.to_string(), t.def.clone()))) {
            Some(running) => Ok(running),
            None => Err(tr!(run.hub.lang, "子任务 {subtask} 现在没有在执行", "Subtask {subtask} is not running now")),
        }
    }

    /// `janus.submit`: take the subtask's result. One that leaves out a criterion, gives no
    /// evidence, names a method that does not exist, has too long a handoff or (for a
    /// verification) has no verdict goes back with every problem; one that reports a criterion unmet is kept, and the first time the
    /// agent hears it may fix it and hand in once more.
    // @project-doc docs/domains/20261031-run_lifecycle.md#structured_result
    pub(crate) fn board_submit(&self, run: &Run, subtask: &str, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let (attempt, def) = self.running(run, subtask)?;
        let mut result = result_from_json(args);
        // The checks answer the criteria in order: each is named by the criterion it answers.
        for (c, criterion) in result.checks.iter_mut().zip(&def.accept) {
            c.criterion = criterion.clone();
        }
        let verifier = def.verifies.is_some();
        // What is wrong with its form: every criterion answered with evidence and a known method,
        // a verdict from a verification. A criterion reported unmet is not a problem of form.
        let as_formed: Vec<Check> =
            result.checks.iter().map(|c| Check { passed: c.passed || !verifier, ..c.clone() }).collect();
        let mut malformed = crate::team::run::model::evidence::gaps_for(
            &def.accept,
            &result.summary,
            &as_formed,
            verifier,
            result.verdict.as_ref(),
            lang,
        );
        let handoff = args["handoff"].as_str().map_or(0, |h| h.trim().chars().count());
        if handoff > HANDOFF_LIMIT {
            malformed.push(tr!(
                lang,
                "handoff 有 {handoff} 个字符，最多 {HANDOFF_LIMIT} 个：只留下游要用的",
                "handoff is {handoff} characters long, at most {HANDOFF_LIMIT}: keep what downstream needs"
            ));
        }
        let unmet: Vec<&str> = def
            .accept
            .iter()
            .zip(&result.checks)
            .filter(|(_, c)| !verifier && !c.passed)
            .map(|(a, _)| a.as_str())
            .collect();
        if !malformed.is_empty() {
            let list = malformed.iter().map(|g| format!("- {g}")).collect::<Vec<_>>().join("\n");
            return Err(tr!(lang, "结果没有收下：\n{list}", "The result was not taken:\n{list}"));
        }
        // The files its checks were made on, as they are now: a later turn of the same attempt (a
        // queued message, the person's takeover) may change them before the result is handed in.
        result.files = if run.git { janus_base::git::FilesState::of(&run.hub.workdir) } else { None };
        let mut st = run.hub.st.lock().unwrap();
        let before = st.handed.get(subtask).filter(|h| h.attempt() == attempt);
        let warned_before = matches!(before, Some(Handed::Result { warned: true, .. }));
        // A result after a question in the same turn: the agent settled it itself.
        let dropped = matches!(before, Some(Handed::Question { .. }));
        let warn = !unmet.is_empty() && !warned_before;
        let taken = Handed::Result {
            attempt,
            result,
            warned: warned_before || warn,
            again: warn,
            at: std::time::Instant::now(),
        };
        st.handed.insert(subtask.to_string(), taken);
        drop(st);
        let dropped = if dropped {
            lang.pick("之前的提问不再转给负责人。", " Your earlier question no longer goes to the lead.")
        } else {
            ""
        };
        if warn {
            let list = unmet.iter().map(|u| format!("- {u}")).collect::<Vec<_>>().join("\n");
            return Ok(tr!(
                lang,
                "已收下，但这些标准你写了没达到：\n{list}\n能修好就修好再交一次，否则结束这一轮。{dropped}",
                "Taken, but you reported these criteria as not met:\n{list}\nFix them and hand in once more if you can; otherwise end your turn.{dropped}"
            ));
        }
        Ok(tr!(lang, "已收下。{dropped}", "Taken.{dropped}"))
    }

    /// `janus.ask`: a question for the lead. It goes to the lead when the turn ends; the answer
    /// comes as the next prompt. A split proposal with it goes to the lead at once.
    pub(crate) fn board_ask(&self, run: &Run, subtask: &str, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let (attempt, _) = self.running(run, subtask)?;
        let Some(question) = Question::of(args) else {
            return Err(lang.pick("text 不能为空", "text cannot be empty").into());
        };
        // One thing is handed in per turn, and a result taken stays taken: a question after it
        // would silently drop it.
        if matches!(run.hub.st.lock().unwrap().handed.get(subtask), Some(h @ Handed::Result { .. }) if h.attempt() == attempt)
        {
            return Err(lang
                .pick(
                    "这一轮你已经交了结果，不能再提问。还要负责人决定的事写进结果的 risks，再用 janus.submit 交一次（替换这一份），负责人会看到。",
                    "You already handed in a result this turn, so you cannot ask now. Put what still needs the lead's decision in the result's risks and hand it in again with janus.submit (it replaces this one); the lead will see it.",
                )
                .into());
        }
        let split = !args["split"].is_null();
        if split {
            self.propose_split(run, subtask, &args["split"])?;
        }
        let mut st = run.hub.st.lock().unwrap();
        let proposed =
            matches!(st.handed.get(subtask), Some(h @ Handed::Question { split: true, .. }) if h.attempt() == attempt);
        st.handed.insert(subtask.to_string(), Handed::Question { attempt, question, split: split || proposed });
        drop(st);
        Ok(if split {
            lang.pick("已记下，拆分提议已发给负责人。", "Noted; the split proposal went to the lead.")
        } else {
            lang.pick("已记下。", "Noted.")
        }
        .into())
    }

    /// What the session of subtask `subtask` handed in during attempt `attempt`, taken for good.
    pub(crate) fn take_handed(&self, run: &Run, subtask: &str, attempt: &str) -> Option<Handed> {
        let mut st = run.hub.st.lock().unwrap();
        match st.handed.get(subtask) {
            Some(h) if h.attempt() == attempt => st.handed.remove(subtask),
            _ => None,
        }
    }
}

impl App {
    /// A collaborator writes progress or a note to the board while it works; what it has to wait on
    /// the lead for is a question (`ask`), which ends its turn.
    pub(crate) fn board_post(&self, run: &Run, subtask: &str, args: &Value) -> std::result::Result<String, String> {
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
                    "kind 只能是 progress 或 note，不能是 {other}；需要负责人决定才能继续时用 janus.ask",
                    "kind must be progress or note, not {other}; when you need the lead's decision to go on, use janus.ask"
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
        self.emit(
            run,
            ev(EventKind::BoardPosted, Actor::of(&member), format!("{label}：{}", clip(text, 80)))
                .subtask(subtask)
                .to(Actor::Lead)
                .data(json!({ "kind": kind, "text": text })),
        );
        Ok(lang.pick("已写到看板。", "Written to the board.").into())
    }

    /// A collaborator's question comes with a proposal to split its oversized subtask into smaller
    /// subtasks (`janus.ask`, `split`); only the lead may actually submit an orchestration
    /// (`janus.orchestrate`). The lead gets the proposal at once.
    // @project-doc docs/interfaces/20261031-board_mcp.md#ask
    pub(crate) fn propose_split(&self, run: &Run, subtask: &str, args: &Value) -> std::result::Result<(), String> {
        let lang = run.hub.lang;
        let reason = args["reason"].as_str().unwrap_or("").trim();
        if reason.is_empty() {
            return Err(tr!(lang, "reason 不能为空", "reason cannot be empty"));
        }
        let completed = args["completed"].as_str().map(str::trim).filter(|s| !s.is_empty());
        let Some(items) = args["subtasks"].as_array().filter(|a| !a.is_empty()) else {
            return Err(tr!(lang, "subtasks 必须是非空数组", "subtasks must be a non-empty array"));
        };
        if items.len() > SPLIT_MAX_SUBTASKS {
            return Err(tr!(
                lang,
                "一次最多建议 {SPLIT_MAX_SUBTASKS} 个子任务",
                "At most {SPLIT_MAX_SUBTASKS} subtasks per proposal"
            ));
        }
        let member = {
            let st = run.hub.st.lock().unwrap();
            let me = st.subtasks.iter().find(|t| t.def.id == subtask).ok_or_else(|| no_subtask(lang, subtask))?;
            if me.def.verifies.is_some() {
                return Err(tr!(
                    lang,
                    "{subtask} 是验证子任务，不能提拆分",
                    "{subtask} is a verification subtask and cannot propose a split"
                ));
            }
            me.member.clone()
        };
        let mut errors = vec![];
        let mut subtasks = vec![];
        for (i, item) in items.iter().enumerate() {
            let title = item["title"].as_str().unwrap_or("").trim();
            let n = i + 1;
            if title.is_empty() {
                errors.push(tr!(lang, "第 {n} 个建议子任务缺少 title", "Proposed subtask #{n} has no title"));
                continue;
            }
            let label = tr!(lang, "建议子任务 {title}", "Proposed subtask {title}");
            let owns = crate::team::run::model::subtasks::read_owns(&item["owns"], &label, &mut errors, lang);
            let accept: Vec<String> = item["accept"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::trim))
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            subtasks.push(json!({ "title": title, "owns": owns, "accept": accept }));
        }
        if !errors.is_empty() {
            return Err(errors.join("\n"));
        }
        let mut data = json!({ "reason": reason, "subtasks": subtasks });
        if let Some(c) = completed {
            data["completed"] = json!(c);
        }
        self.emit(
            run,
            ev(EventKind::SubtaskSplitRequested, Actor::of(&member), format!("请求拆分子任务：{}", clip(reason, 80)))
                .subtask(subtask)
                .to(Actor::Lead)
                .data(data),
        );
        Ok(())
    }
}
