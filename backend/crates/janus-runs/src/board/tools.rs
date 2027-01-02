//! What the board offers: the tool schemas and the orchestration check. What it says to the lead is
//! in `entries`.

use crate::orchestrator::*;
use anyhow::Result;
use janus_agents::kinds::BoardWait;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::wire_enum;
use janus_model::run::event_data::BoardPostKind;
use janus_model::run::status::SubtaskStatus;
use janus_model::run::subtasks::MAX_ATTEMPTS;
use janus_model::run::subtasks::SubtaskDef;
use janus_model::tools::common::CommonTool;
use janus_model::tools::{act_hints, read_hints, settle_questions_definition};
use serde_json::Value;
use serde_json::json;

wire_enum! {
    /// A tool of the lead's. Those it shares with other roles are `CommonTool`'s. `status` and `wait` stay
    /// two: `wait` takes the messages it returns as read and may hold the turn, which a look must not do.
    pub enum LeadTool {
        Orchestrate = "orchestrate",
        Send = "send",
        Status = "status",
        Stop = "stop",
        Ask = "ask",
        Wait = "wait",
        Amend = "amend",
        Issues = "issues",
        SettleQuestions = "settle_questions",
    }
}

impl LeadTool {
    /// What the `janus` server's `instructions` say of the lead's tools, one line each.
    pub const LINES: &[(&str, &str)] = &[
        (
            "orchestrate：把一组子任务派给协作者；要换人、换验收标准或新开会话重做时，写在 redo 里。",
            "orchestrate: hand a set of subtasks to collaborators; to redo one with someone else, other criteria or a new session, list it in redo.",
        ),
        CommonTool::Send.line(),
        CommonTool::Status.line(),
        CommonTool::Stop.line(),
        CommonTool::Ask.line(),
        (
            "wait：读看板，等子任务完成或有需要你处理的消息。",
            "wait: read the board, waiting for a subtask to finish or for a message that needs you.",
        ),
        (
            "amend：修订已完成子任务的结论，让下游用修订后的。",
            "amend: correct a finished subtask's findings so downstream work uses the correction.",
        ),
        (
            "issues：看问题清单；把你自己发现的问题记进去，或写明某个问题为什么不改。",
            "issues: see the list of issues; add ones you found yourself, or say why one stays as it is.",
        ),
        (
            "settle_questions：用户在对话里答了你交出的问题时，撤回答到的那几个。",
            "settle_questions: withdraw the questions you handed the user that they answered in the conversation.",
        ),
    ];

    /// What `tools/list` says about the tool, in the run's language; its name is the enum's. Each
    /// description carries how the tool is used and its limits, `attempts` being how many subtasks
    /// a run works on at once (`max_concurrent_attempts`) and `wait` how the lead's agent waits for
    /// the board: no collaboration text explains the tools.
    pub fn definition(self, lang: Lang, attempts: usize, wait: &BoardWait) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        let mut d = match self {
            LeadTool::Send => CommonTool::Send.definition(
                (
                    "你派出的活就是子任务，写它的 id（T1）：正在做的马上收到；没开始的，开始时带给它；已经结束的重新开工，回到它原来的会话里返工，或从断掉的地方接着做，重新给满尝试次数，被它阻塞的和因它取消的随之继续。看板上带编号的提问和审批，写编号回答。",
                    "The work you hand out is subtasks; give the id (T1). One at work gets it at once; one that has not started gets it when it starts; one that has ended starts again, in its own session, to redo its work or go on from where it broke off, with a full set of attempts, and what was blocked on it or cancelled because of it goes on too. A question or an approval on the board is answered by its number.",
                ),
                lang,
            ),
            LeadTool::Status => CommonTool::Status.definition(
                (
                    "不写 id 是协作者名单和所有子任务的状态。写子任务的 id，是它的描述、结果、问题、改过的文件和最近的过程。怀疑方向偏了、很久没有动静，或者要用到别人做到一半的发现时才看；等它做完用 wait，不要反复看。思考是草稿，不代表已经决定。",
                    "Without id, the collaborators and where every subtask stands. With a subtask's id, its description, result, issues, the files it changed and what was done lately. Look when you suspect it is going the wrong way, when it has been quiet for long, or when you need something found midway; to wait for it to finish use wait, not this again and again. Thoughts are drafts, not decisions.",
                ),
                lang,
            ),
            LeadTool::Stop => CommonTool::Stop.definition(
                (
                    "停的是不再需要的子任务，依赖它的一起取消；已经完成的不受影响。取消的不再算没做完，原因和它一起列在交付里给用户看，所以写上。之后又要做，用 send。",
                    "What you stop is a subtask no longer needed; those that depend on it are cancelled with it, and finished ones are not affected. What is cancelled no longer counts as left undone, and the reason is listed with it in the delivery for the user, so give one. If it is needed after all, use send.",
                ),
                lang,
            ),
            LeadTool::Ask => CommonTool::Ask.definition(
                (
                    "不等回答：它之后出现在 wait 里，这之前接着做不受影响的部分。交付时还没回答的，随交付列给用户，之后的回答作为消息发给你。",
                    "It does not wait: the answer comes with wait later, and until then you go on with what does not depend on it. One still unanswered at delivery is listed with it for the user, and the answer reaches you later as a message.",
                ),
                lang,
            ),
            LeadTool::Orchestrate => json!({
                "description": tr!(
                    lang,
                    "派出一批子任务（subtasks），或让已有的子任务重做（redo），可以一起交。Janus 先校验整份：执行者是协作者、id 不重复、依赖存在且无环、可能同时执行的子任务负责的文件不重叠；不通过时返回全部错误，什么都不执行。通过后写入共享看板，按依赖执行：执行者不同、相互没有依赖的同时执行，同一个协作者一次做一个。一个任务同时最多进行 {attempts} 个子任务，超出上限或执行者正忙时排队，按看板顺序开始，挑错的排在最前。可以多次提交，后面的可以依赖前面的。一次写得太长会被截断、整份作废：子任务多或描述长时分几次提交。",
                    "Hand out a set of subtasks (subtasks), have existing ones redone (redo), or both in one call. Janus checks the whole call first: assignees are collaborators, ids are unique, dependencies exist and form no cycle, subtasks that may run at the same time own no overlapping files; if anything fails, every error comes back and nothing starts. Otherwise it goes on the shared board and runs by dependency: subtasks with different assignees and no dependency between them run at the same time, and a collaborator works on one at a time. The run has at most {attempts} subtasks in progress at once; beyond that, or while the assignee is busy, they queue and start in board order, critiques ahead of the rest. You can submit more than once; later subtasks may depend on earlier ones. A call too long to fit in one model reply is cut off and lost whole: with many subtasks or long descriptions, submit them over several calls."
                ),
                "inputSchema": orchestration_schema(lang),
                "annotations": act_hints()
            }),
            LeadTool::Wait => json!({
                "description": wait_description(lang, wait),
                "inputSchema": { "type": "object", "properties": { "timeout_sec": { "type": "integer", "minimum": 1, "maximum": wait.limit_secs } } },
                "annotations": read_hints()
            }),
            LeadTool::Amend => json!({
                "description": t(
                    "修订一个已完成子任务的结论（例如推翻它的判断），之后以修订为准。正在执行的下游子任务立即收到修订，还没开始的在开始时拿到，已经基于旧结论完成的会列出来，由你决定是否重做。挑错的结论不能用它改。",
                    "Revise the conclusion of a finished subtask (for example, overturn its judgment); the revision then stands. Running downstream subtasks get it at once, those not started get it when they start, and those already finished on the old conclusion are listed for you to decide whether to redo them. It cannot change what a critique found."
                ),
                "inputSchema": {
                    "type": "object",
                    "required": ["subtask", "text"],
                    "properties": {
                        "subtask": { "type": "string" },
                        "text": { "type": "string", "description": t(
                            "修订后的结论，以及和原结论的区别",
                            "The revised conclusion, and how it differs from the original"
                        ) }
                    }
                },
                "annotations": act_hints()
            }),
            LeadTool::Issues => json!({
                "description": t(
                    "问题清单：挑错的人、你和 Janus 发现的问题，和协作者自己写明的已知缺口（只告诉用户，不影响合并），整个任务一份。不带参数时列出全部。raise 把你自己发现的问题记进去；decline 写明某个问题为什么不改：它不再发回去改，你的理由只给用户看，它仍列为没解决，结果不会自动合并。问题不能删除或改写，之后挑错的人确认它不在了才算解决。",
                    "The list of issues: everything those who critique, you and Janus found, and the known gaps collaborators reported (told to the user, holding nothing), one list for the whole run. Without arguments it lists them all. raise adds ones you found yourself; decline says why one stays as it is: it is not sent back to be fixed any more, your reason goes to the user alone, and it still counts as unresolved, so the result is not merged by itself. No issue can be deleted or reworded; it is resolved once a later critique finds it gone."
                ),
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "raise": { "type": "array", "items": found_schema(lang, true) },
                        "decline": { "type": "array", "items": {
                            "type": "object",
                            "required": ["issue", "reason"],
                            "properties": {
                                "issue": { "type": "string", "description": t("问题编号，例如 I2", "The issue's id, e.g. I2") },
                                "reason": { "type": "string", "description": t("为什么不改，写给用户看", "Why it stays, for the user to read") }
                            }
                        } }
                    }
                },
                "annotations": act_hints()
            }),
            LeadTool::SettleQuestions => settle_questions_definition(lang),
        };
        d["name"] = json!(self.as_str());
        d
    }
}

/// One issue as a tool takes it (`issues::Found`); `subtask` when the caller may say whose work it
/// is about.
fn found_schema(lang: Lang, subtask: bool) -> Value {
    let t = |zh, en| lang.pick(zh, en);
    let mut schema = json!({
        "type": "object",
        "required": ["what", "basis"],
        "properties": {
            "what": { "type": "string", "description": t("哪里不对，一句话说清", "What is wrong, in a sentence") },
            "basis": { "type": "string", "description": t(
                "怎样看到它：复现的步骤、命令和输出、文件和行号、出处",
                "How to see it: the steps that reproduce it, the command and its output, the file and line, the source"
            ) }
        }
    });
    if subtask {
        schema["properties"]["subtask"] = json!({ "type": "string", "description": t(
            "是哪个子任务的结果有问题；分不清就不填",
            "The subtask whose result it is about; leave it out when you cannot tell"
        ) });
    }
    schema
}

/// `schema` of something a critique wants fixed, with who fixes it and whose work follows.
fn with_fixing(mut schema: Value, lang: Lang) -> Value {
    let t = |zh, en| lang.pick(zh, en);
    schema["properties"]["fix_by"] = json!({ "type": "string", "description": t(
        "由哪个子任务的执行者改；不填就是问题所在的子任务。几处小改动（文字、数字、口径）写同一个最合适的，由他一次改完",
        "The subtask whose assignee fixes it; left out, the one it is about. Give several small changes (wording, figures, terms) to the same, most suitable one, who makes them all in one go"
    ) });
    schema["properties"]["affects"] = json!({ "type": "array", "items": { "type": "string" }, "description": t(
        "改了它，哪些别的子任务的成果确实要跟着改；它们等改完再开始。没有就不填",
        "Other subtasks whose results really have to change once this is fixed; they start after the fix. Leave it out when there are none"
    ) });
    schema
}

/// What `orchestrate` takes: `tools/list` says it, and `validate_orchestration` refuses any field it
/// does not name.
pub(super) fn orchestration_schema(lang: Lang) -> Value {
    let t = |zh, en| lang.pick(zh, en);
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "subtasks": {
                "type": "array",
                "description": t("新的子任务", "New subtasks"),
                "items": {
                    "type": "object",
                    "required": ["id", "title", "description", "member", "accept"], "additionalProperties": false,
                    "properties": {
                        "id": { "type": "string", "description": t(
                            "子任务 id：字母、数字、- 和 _，最长 32 个字符，在整个看板里唯一，例如 T1",
                            "Subtask id: letters, digits, - and _, at most 32 characters, unique across the board, e.g. T1"
                        ) },
                        "title": { "type": "string" },
                        "description": { "type": "string", "description": t(
                            "给执行者的完整描述：背景、要做什么、注意什么。执行者看不到你的对话。工作目录里已有的资料写路径，不要整段抄进来。",
                            "A complete description for the assignee: context, what to do, what to watch for. The assignee cannot see your conversation. Point to material already in the working directory by its path instead of copying it in."
                        ) },
                        "member": { "type": "string", "description": t("协作者 id", "Collaborator id") },
                        "deps": { "type": "array", "items": { "type": "string" }, "description": t(
                            "必须先成功完成的子任务 id",
                            "Ids of subtasks that must succeed first"
                        ) },
                        "accept": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": t(
                            "可核对的验收标准：做到什么、怎样算做到。执行者照它做，挑错的人对照它找问题",
                            "Checkable acceptance criteria: the outcome and how to tell it is reached. The assignee works to them, and whoever critiques the work checks it against them"
                        ) },
                        "owns": { "type": "array", "items": { "type": "string" }, "description": t(
                            "这个子任务负责修改的文件或目录（相对工作目录，目录包含其下所有文件）。可能同时执行的子任务不能重叠",
                            "Files or directories this subtask is responsible for changing (relative to the working directory; a directory covers every file below it). Subtasks that may run at the same time must not overlap"
                        ) },
                        "critique": { "type": "boolean", "description": t(
                            "它一完成就先让没做过的人挑错，有问题改好，再开始依赖它的子任务。只给别的子任务都要用到、错了会白做的用；整个结果在交付前 Janus 总会找人挑错，不用在这里安排",
                            "Once it finishes, have someone who did no work on it find fault with it, and get what they find fixed, before what depends on it starts. Only for a subtask others build on, whose mistakes would waste their work; before delivery Janus always has the whole result critiqued, so do not arrange that here"
                        ) },
                        "continues": { "type": "string", "description": t(
                            "续接原会话：同一个协作者之前某个子任务的 id，新工作要用到那个子任务的上下文时用（自动加入依赖）。那个会话的上下文已超过 75% 时编排被拒绝；它还没开过会话、开始时才超过 75%，或 Agent 不支持加载时改为新会话。不填则新开会话",
                            "Continue a session: the id of an earlier subtask of the same collaborator, for new work that needs that subtask's context (added to deps automatically). The orchestration is refused when that session's context is already over 75%; when it has no session yet and is over 75% by the time this starts, or the agent cannot load sessions, a new session is opened instead. Leave it out for a fresh session"
                        ) }
                    }
                }
            },
            "redo": {
                "type": "array",
                "description": t(
                    "让已有的子任务再做一次，重新给满尝试次数。只有上下文快用满、要换人、要换验收标准或推倒重来时才用；会话断了、做到一半失败的，和照原来的要求补漏、修改的，用 send 接着做",
                    "Existing subtasks to do again, each with a full set of attempts. Only when its context is nearly full, someone else is to do it, its criteria change or it has to start over; when its session broke off or it failed halfway, or it is to fill a gap or make a change within what was asked, have it go on with send"
                ),
                "items": {
                    "type": "object",
                    "required": ["id", "session", "note"], "additionalProperties": false,
                    "properties": {
                        "id": { "type": "string", "description": t("子任务 id", "The subtask's id") },
                        "session": { "type": "string", "enum": SessionChoice::ALL.iter().map(|c| c.as_str()).collect::<Vec<_>>(), "description": t(
                            "continue：回到它原来的会话，上下文都在，上下文用过 75% 时不能选；new：新开会话，之前的都不记得。换人只能选 new",
                            "continue: back into its own session with all its context, not when that is over 75% used; new: a fresh session that remembers nothing. Someone else needs new"
                        ) },
                        "note": { "type": "string", "description": t(
                            "这一轮要做什么、为什么重做；新开会话时，写清要知道的上下文",
                            "What this round is to do and why it is redone; for a new session, the context it needs"
                        ) },
                        "member": { "type": "string", "description": t(
                            "换给哪个协作者（id）；不填还由原来的人做。没开始的也能换，正在做的先用 stop 停下",
                            "The collaborator (id) it goes to instead; left out, whoever had it does it again. One that has not started can change hands too; one at work has to be stopped first with stop"
                        ) },
                        "accept": { "type": "array", "items": { "type": "string" }, "description": t(
                            "新的验收标准；不填沿用原来的",
                            "New acceptance criteria; left out, the current ones stay"
                        ) },
                        "description": { "type": "string", "description": t(
                            "新的完整描述；不填沿用原来的",
                            "A new complete description; left out, the current one stays"
                        ) }
                    }
                }
            }
        }
    })
}

/// What of `given` `schema` does not take, as errors on `label`: the fields it does not name, and those written as
/// something else than it says. Passed over, a dependency under another name, or not in an array, would start its
/// subtask at once.
pub(super) fn misfits(given: &Value, schema: &Value, label: &str, lang: Lang) -> Vec<String> {
    let (Some(given), Some(known)) = (given.as_object(), schema["properties"].as_object()) else { return vec![] };
    let quoted = |names: Vec<&String>| names.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(lang.list_sep());
    let mut errors = vec![];
    let extra: Vec<&String> = given.keys().filter(|k| !known.contains_key(*k)).collect();
    if !extra.is_empty() {
        let (extra, known) = (quoted(extra), quoted(known.keys().collect()));
        errors.push(tr!(
            lang,
            "{label}：不认识的字段 {extra}，可用的字段：{known}",
            "{label}: unknown field {extra}; the fields are {known}"
        ));
    }
    for (name, value) in given.iter().filter(|(_, v)| !v.is_null()) {
        let wanted = match known.get(name).and_then(|f| f["type"].as_str()) {
            Some("string") if !value.is_string() => lang.pick("字符串", "a string"),
            Some("boolean") if !value.is_boolean() => lang.pick(" true 或 false", "true or false"),
            Some("array") if known[name]["items"]["type"] == "string" && !all_strings(value) => {
                lang.pick("字符串数组，例如 [\"…\"]", "an array of strings, such as [\"…\"]")
            }
            _ => continue,
        };
        errors.push(tr!(lang, "{label}：{name} 要写成{wanted}", "{label}: {name} must be {wanted}"));
    }
    errors
}

fn all_strings(v: &Value) -> bool {
    v.as_array().is_some_and(|a| a.iter().all(Value::is_string))
}

/// What `wait` does: how long a call holds, at most what the lead's agent allows.
fn wait_description(lang: Lang, wait: &BoardWait) -> String {
    let max = wait.limit_secs;
    tr!(
        lang,
        "从共享看板取回发给你的新消息：子任务开始、完成（结果、没解决的问题、输出）、失败，协作者写回的进展和备注，协作者的提问、审批和用户的回答。有子任务完成、需要你处理的消息或发给你的消息时立即返回，连同之前攒下的开始、进展等消息；否则最多等 timeout_sec 秒（默认也是最大值 {max}），超时返回攒下的消息和运行中子任务的实时进展。Janus 已经推送进你会话的看板消息算作读过，不会再出现在这里。",
        "Fetch the new board messages for you: subtasks started, finished (its result, what it left unresolved, outputs) or failed, progress and notes from collaborators, their questions and approvals and the user's answers. Returns as soon as a subtask finishes, something needs you or a message for you arrives, together with the starts, progress and other messages held so far; otherwise waits up to timeout_sec seconds ({max} by default, which is also the most) and then returns what it holds plus the live progress of running subtasks. Board messages Janus already pushed into your session count as read and do not come back here."
    )
}

/// The strings of a tool's array argument, trimmed, without the empty ones; none when it is not
/// an array.
pub fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter().filter_map(|x| x.as_str().map(str::trim)).filter(|s| !s.is_empty()).map(str::to_owned).collect()
        })
        .unwrap_or_default()
}

/// A tool named a subtask the board does not have.
pub fn no_subtask(lang: Lang, subtask: &str) -> String {
    tr!(lang, "看板上没有子任务 {subtask}", "There is no subtask {subtask} on the board")
}

/// What one collaborator call may put on the board: enough for any real report, not enough to
/// flood the database or the lead's context (AT-17). The tools' schemas state them too.
pub const POST_MAX_CHARS: usize = 8000;
pub const SUMMARY_MAX_CHARS: usize = 2000;

wire_enum! {
    /// A tool of a collaborator's. `board_post` and `ask` stay two: after one it goes on
    /// working, the other waits for the lead. What it waited for, written as progress, went unanswered.
    pub enum MemberTool {
        Submit = "submit",
        Ask = "ask",
        Status = "status",
        BoardPost = "board_post",
    }
}

impl MemberTool {
    /// What the `janus` server's `instructions` say of a collaborator's tools, one line each.
    pub const LINES: &[(&str, &str)] = &[
        ("submit：交子任务的结果。", "submit: hand in your subtask's result."),
        CommonTool::Ask.line(),
        CommonTool::Status.line(),
        (
            "board_post：在看板上写进展或备注，写完照常继续。",
            "board_post: post progress or a note on the board; it does not stop you.",
        ),
    ];

    /// What `tools/list` says about the tool, in the run's language; its name is the enum's. Each
    /// description carries how the tool is used and its limits: the collaborator's rules do not
    /// explain the tools.
    pub fn definition(self, lang: Lang) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        let mut d = match self {
            MemberTool::Ask => CommonTool::Ask.definition(
                (
                    "问的是负责人：要超出你权限的决定才能继续时用。问完就结束这一轮，回答作为下一条消息送来。子任务比预期大得多、该拆开或调整分工时也用它，把怎么拆、已经做完哪些写进 question。",
                    "You ask the lead, when you need a decision beyond your authority to go on. End your turn after asking; the answer comes as your next message. Use it too when your subtask is far bigger than expected and should be split or its boundaries moved: put how to split it, and what is done already, in question.",
                ),
                lang,
            ),
            MemberTool::Status => CommonTool::Status.definition(
                (
                    "不写 id 是其他子任务的状态、负责和改过的文件、和你的关系，以及最近写回看板的内容。写一个子任务的 id，是它的描述、结果、问题和最近的过程。要用到别人的结论或做到一半的发现时才看，不要反复看来等它做完。思考是草稿，不代表已经决定。",
                    "Without id, the other subtasks: where they stand, the files they own and changed, how they relate to yours, and what was lately written to the board. With a subtask's id, its description, result, issues and what was done lately. Look when you need someone's conclusion or something found midway, not again and again to wait for it to finish. Thoughts are drafts, not decisions.",
                ),
                lang,
            ),
            MemberTool::Submit => json!({
                "description": t(
                    "交子任务的结果。同一轮里再交会替换上一份。",
                    "Hand in your subtask's result. Handing in again in the same turn replaces the earlier one."
                ),
                "inputSchema": {
                    "type": "object",
                    "required": ["summary"],
                    "properties": {
                        "summary": { "type": "string", "maxLength": SUMMARY_MAX_CHARS, "description": t(
                            "一段话：做成了什么，接着做的人要知道什么（接口、关键决定、要注意的）。负责人和下游子任务读的就是它",
                            "A short paragraph: what is done, and what whoever goes on from it needs to know (interfaces, key decisions, caveats). The lead and the downstream subtasks read exactly this"
                        ) },
                        "unresolved": { "type": "array", "items": found_schema(lang, false), "description": t(
                            "已知缺口：没做到、没核实、查不到或估算的，一条写一个，原样告诉用户；默认不会因此返工。没有就不填",
                            "Known gaps: what you did not do, could not check or find, or estimated, one each; the user is told as you word them, and by itself none sends the subtask back. Leave it out when there are none"
                        ) },
                        "unchanged": { "type": "array", "items": { "type": "string" }, "description": t(
                            "发回来让你改的问题里没有改的，写编号，理由写在 summary 里；没有就不填",
                            "Issues you were sent back to fix and left as they are, by id, with the reason in summary. Leave it out when there are none"
                        ) }
                    }
                },
                "annotations": act_hints()
            }),
            MemberTool::BoardPost => json!({
                "description": t(
                    "执行子任务期间，把进展或需要负责人注意的事写到共享看板，随负责人下一次查看看板送达，不单独叫它。需要负责人做决定才能继续时，用 ask 提问，不要写在这里等。",
                    "While working on your subtask, write progress or anything the lead should notice to the shared board; it reaches the lead the next time it reads the board, without calling it. When you need the lead's decision to go on, use ask instead of waiting here."
                ),
                "inputSchema": {
                    "type": "object",
                    "required": ["text"],
                    "properties": {
                        "kind": { "type": "string", "enum": BoardPostKind::ALL.iter().map(|k| k.as_str()).collect::<Vec<_>>(), "description": t("默认 progress", "Defaults to progress") },
                        "text": { "type": "string", "maxLength": POST_MAX_CHARS, "description": t(
                            "写结论和负责人要知道的事；长内容写进文件，在这里给出路径",
                            "Conclusions and what the lead needs to know; put long content in a file and give its path here"
                        ) }
                    }
                },
                "annotations": read_hints()
            }),
        };
        d["name"] = json!(self.as_str());
        d
    }
}

wire_enum! {
    /// A tool of whoever critiques a run's work.
    pub enum CriticTool {
        ReportIssues = "report_issues",
    }
}

impl CriticTool {
    /// What the `janus` server's `instructions` say of it.
    pub const LINES: &[(&str, &str)] =
        &[("report_issues：交你发现的问题。", "report_issues: hand in the issues you found.")];

    /// What `tools/list` says about the tool, in the run's language.
    pub fn definition(self, lang: Lang) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        json!({
            "name": self.as_str(),
            "description": t(
                "交这一轮的结论，检查完一定要交一次。没有发现问题时 found 交空数组。Janus 只把你写在 found、gaps 里的和 earlier 里还在的发回去改，不会自己加。Janus 当场核对：问题没有依据、之前没解决的问题没有逐条说明、有已知缺口却没交 gaps 时不收下，返回全部要补的，补好再交。同一轮里再交会替换上一份。",
                "Hand in this round's conclusion; always do so once you are done checking. When you found nothing, found is an empty array. Janus sends back to be fixed only what you put in found and gaps and what earlier says is still there, and adds nothing of its own. It checks the conclusion at once: an issue without a basis, an earlier unresolved issue you did not answer for, or known gaps without a gaps argument come back with everything that is missing for you to complete and hand in again. Handing in again in the same turn replaces the earlier one."
            ),
            "inputSchema": {
                "type": "object",
                "required": ["found", "earlier"],
                "properties": {
                    "found": { "type": "array", "items": with_fixing(found_schema(lang, true), lang), "description": t(
                        "新发现的问题，一条写一个；之前的问题还在时写在 earlier 里，不在这里再写一遍",
                        "Issues new this round, one each; an earlier one still there goes in earlier, not here again"
                    ) },
                    "earlier": { "type": "array", "description": t(
                        "提示里列出的每个没解决的问题各一条；没有就交空数组",
                        "One item for each unresolved issue your prompt lists; an empty array when there are none"
                    ), "items": {
                        "type": "object",
                        "required": ["issue", "still"],
                        "properties": {
                            "issue": { "type": "string", "description": t("问题编号", "The issue's id") },
                            "still": { "type": "boolean", "description": t(
                                "现在还在不在：你重新核对过还在，true；不在了或本来就不成立，false",
                                "Whether it is still there: true when you checked again and it is; false when it is gone or never held"
                            ) }
                        }
                    } },
                    "gaps": { "type": "array", "description": t(
                        "提示里列出要你判断的已知缺口中，要补上的那几个；没列出的照原样告诉用户，不返工。都不用补就交空数组；提示里没有缺口时不填",
                        "Of the known gaps your prompt asks you to judge, those that have to be closed; the user is told of the others as they are and nothing is redone for them. An empty array when none has to be; leave it out when your prompt lists no gaps"
                    ), "items": with_fixing(json!({
                        "type": "object",
                        "required": ["issue", "how"],
                        "properties": {
                            "issue": { "type": "string", "description": t("缺口的编号", "The gap's id") },
                            "how": { "type": "string", "description": t(
                                "怎样算改好：补上什么，从哪里能得到",
                                "When it counts as closed: what to add, and where it can be had"
                            ) }
                        }
                    }), lang) }
                }
            },
            "annotations": act_hints()
        })
    }
}

/// Who the lead can hand a subtask to: the collaborators in the team now, by id.
pub fn collaborators(run: &Run) -> Vec<String> {
    run.hub.members().iter().filter(|m| !m.lead).map(|m| m.id.clone()).collect()
}

/// `member`, whom `label` (a subtask) was to go to, is none of `members`.
pub fn not_collaborator(label: &str, member: &str, members: &[String], lang: Lang) -> String {
    let choices = if members.is_empty() {
        tr!(lang, "（没有协作者）", "(no collaborators)")
    } else {
        members.join(lang.list_sep())
    };
    tr!(
        lang,
        "{label}：执行者 `{member}` 不是协作者，可选：{choices}",
        "{label}: member `{member}` is not a collaborator; choose from: {choices}"
    )
}

/// Check the new subtasks of an orchestration the lead submitted, against the run's members and the
/// subtasks already on the board, as they are once what it has redone is open again. Every problem is reported at once, so one round of fixes is enough.
pub fn validate_orchestration(
    run: &Run,
    board: &[(SubtaskDef, SubtaskStatus)],
    args: &Value,
) -> std::result::Result<Vec<SubtaskDef>, Vec<String>> {
    let lang = run.hub.lang;
    let schema = orchestration_schema(lang);
    let whole = lang.pick("整份编排", "The orchestration");
    let mut errors = misfits(args, &schema, whole, lang);
    let existing: Vec<String> = board.iter().map(|(d, _)| d.id.clone()).collect();
    let items = match &args["subtasks"] {
        Value::Null => &[][..],
        Value::Array(items) => items,
        _ => {
            errors.push(tr!(lang, "subtasks 要写成数组", "subtasks must be an array"));
            return Err(errors);
        }
    };
    let members = collaborators(run);
    let mut ids: Vec<String> = vec![];
    let mut defs = vec![];
    for (i, t) in items.iter().enumerate() {
        let id = t["id"].as_str().unwrap_or("").trim().to_string();
        let n = i + 1;
        let label = if id.is_empty() {
            tr!(lang, "第 {n} 个子任务", "Subtask #{n}")
        } else {
            tr!(lang, "子任务 {id}", "Subtask {id}")
        };
        errors.extend(misfits(t, &schema["properties"]["subtasks"]["items"], &label, lang));
        if id.is_empty() || id.len() > 32 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            errors.push(tr!(
                lang,
                "{label}：id 只能用字母、数字、- 和 _，最长 32 个字符",
                "{label}: id may use only letters, digits, - and _, at most 32 characters"
            ));
        } else if existing.contains(&id) || ids.contains(&id) {
            errors.push(tr!(
                lang,
                "{label}：id 和看板上已有的子任务重复",
                "{label}: id repeats a subtask already on the board"
            ));
        }
        let title = t["title"].as_str().unwrap_or("").trim().to_string();
        let description = t["description"].as_str().unwrap_or("").trim().to_string();
        if title.is_empty() {
            errors.push(tr!(lang, "{label}：缺少 title", "{label}: title is missing"));
        }
        if description.is_empty() {
            errors.push(tr!(lang, "{label}：缺少 description", "{label}: description is missing"));
        }
        let member = t["member"].as_str().unwrap_or("").trim().to_string();
        if !members.contains(&member) {
            errors.push(not_collaborator(&label, &member, &members, lang));
        }
        let accept = strings(&t["accept"]);
        if accept.is_empty() && (t["accept"].is_null() || all_strings(&t["accept"])) {
            errors.push(tr!(lang, "{label}：缺少 accept", "{label}: accept is missing"));
        }
        let owns = janus_model::run::subtasks::read_owns(&t["owns"], &label, &mut errors, lang);
        let continues = t["continues"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        ids.push(id.clone());
        defs.push(SubtaskDef {
            id,
            title,
            description,
            // A dependency named twice is one dependency, not a cycle (AT-06).
            deps: strings(&t["deps"]).into_iter().fold(vec![], |mut deps, d| {
                if !deps.contains(&d) {
                    deps.push(d);
                }
                deps
            }),
            accept,
            member,
            max_attempts: MAX_ATTEMPTS,
            owns,
            critiqued: t["critique"] == true,
            critique: None,
            continues,
        });
    }
    for d in &defs {
        let id = &d.id;
        for dep in &d.deps {
            if dep == id {
                errors.push(tr!(lang, "子任务 {id}：不能依赖自己", "Subtask {id}: cannot depend on itself"));
            } else if !ids.contains(dep) && !existing.contains(dep) {
                errors.push(tr!(
                    lang,
                    "子任务 {id}：依赖 {dep} 不存在",
                    "Subtask {id}: dependency {dep} does not exist"
                ));
            }
        }
    }
    if errors.is_empty() {
        janus_model::run::subtasks::check(&mut defs, board, &mut errors, lang);
    }
    if errors.is_empty() { Ok(defs) } else { Err(errors) }
}
