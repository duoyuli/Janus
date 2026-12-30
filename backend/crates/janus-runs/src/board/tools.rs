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
use janus_model::tools::{act_hints, ask_user_schema, read_hints, settle_questions_definition};
use serde_json::Value;
use serde_json::json;

wire_enum! {
    /// A tool on the lead's board. `board` and `wait` stay two: `wait` takes the messages it returns
    /// as read and may hold the turn, which a glance at the board must not do. `reply`, `retry`,
    /// `amend` and `cancel` lead to different things and need different arguments.
    pub enum LeadTool {
        Board = "board",
        Orchestrate = "orchestrate",
        Wait = "wait",
        Reply = "reply",
        Retry = "retry",
        Amend = "amend",
        Cancel = "cancel",
        Issues = "issues",
        Merge = "merge",
        AskUser = "ask_user",
        SettleQuestions = "settle_questions",
    }
}

impl LeadTool {
    /// What the `janus` server's `instructions` say of the lead's tools, one line each.
    pub const LINES: &[(&str, &str)] = &[
        (
            "orchestrate：把一组子任务派给协作者，写明执行者、依赖、验收标准，可选负责的文件、先挑错再往下做和续接会话。",
            "orchestrate: hand a set of subtasks to collaborators, with assignee, dependencies, and acceptance criteria, and optionally owned files, a critique before what depends on it starts, and a continued session.",
        ),
        (
            "wait：读看板，等子任务完成或有需要你处理的消息。",
            "wait: read the board, waiting for a subtask to finish or for a message that needs you.",
        ),
        (
            "board：看团队和所有子任务的状态；传 subtask 看一个子任务的全部信息，也能看它是怎样做的。",
            "board: see the team and every subtask's status; with subtask, everything about one subtask, and how it is being done.",
        ),
        (
            "reply：回答协作者的提问，或给正在执行的子任务补充指示。",
            "reply: answer a collaborator's question, or add instructions to a running subtask.",
        ),
        (
            "retry、cancel：让结束的子任务返工，或把子任务交给别人；取消不再需要的子任务。",
            "retry, cancel: send an ended subtask back for rework, or give one to someone else; cancel a subtask no longer needed.",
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
            "merge：用户在对话里要求合并时，让 Janus 把交付的结果合并进分支。",
            "merge: when the user asks for the merge in the conversation, have Janus merge the delivered result into the branch.",
        ),
        ("ask_user：把只有用户能做的决定交给用户。", "ask_user: hand a decision only the user can make to the user."),
        (
            "settle_questions：用户在对话里答了你交出的问题时，撤回答到的那几个。",
            "settle_questions: withdraw the questions you handed the user that they answered in the conversation.",
        ),
    ];

    /// What `tools/list` says about the tool, in the run's language; its name is the enum's. Each
    /// description carries how the tool is used and its limits, `attempts` being how many subtasks
    /// a run works on at once (`max_concurrent_attempts`) and `wait` how the lead's agent waits for
    /// the board: no collaboration text explains the tools.
    // @project-doc docs/domains/20261223-runs.md#tools
    pub fn definition(self, lang: Lang, attempts: usize, wait: &BoardWait) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        let mut d = match self {
            LeadTool::Board => json!({
                "description": t(
                    "查看共享看板。不传 subtask：协作者（名字和职责）和所有子任务的当前状态。传 subtask：这个子任务的全部信息：描述、验收标准、用量、结果、问题、你的修订、改过的文件、输出、看板上的进展和问答，以及它的上游和下游子任务。看一个子任务是怎样做的，再传 activity: true：最近的发言、工具调用（失败的会标出来）和思考，每条带编号；传 after 只看某个编号之后的；传 entry 看某一条的全文。怀疑方向偏了、很久没有动静，或者要用到别人做到一半的发现时才查，不要反复查来等它做完。思考是草稿，不代表已经决定。",
                    "See the shared board. Without subtask: the collaborators (names and duties) and the current status of every subtask. With subtask: everything the board holds on that subtask: its description, acceptance criteria, usage, its result, the issues in it, your revisions, files changed, outputs, progress and questions on the board, and its upstream and downstream subtasks. To see how a subtask is being done, add activity: true: what its assignee said lately, the tools it called (failed ones marked) and what it thought, each with a number; after shows only what came after a number; entry shows one in full. Look when you suspect it is going the wrong way, when it has been quiet for long, or when you need something found midway; do not check again and again to wait for it to finish. Thoughts are drafts, not decisions."
                ),
                "inputSchema": board_schema(lang),
                "annotations": read_hints()
            }),
            LeadTool::Orchestrate => json!({
                "description": tr!(
                    lang,
                    "提交一份编排：一组交给协作者的子任务。Janus 先校验整份编排（执行者是协作者、id 不重复、依赖存在且无环、可能同时执行的子任务负责的文件不重叠），不通过时返回全部错误，不执行任何子任务；通过后写入共享看板，按依赖执行：执行者不同、相互没有依赖的子任务同时执行，同一个协作者一次做一个子任务。一个任务同时最多进行 {attempts} 个子任务，依赖已满足的子任务超出上限或执行者正忙时排队，按看板顺序开始，挑错的排在最前。可以多次提交，后提交的子任务可以依赖之前提交的子任务。一次调用的内容太长会被模型的单次输出上限截断、整份作废：子任务多或描述长时分几次提交。",
                    "Submit an orchestration: a set of subtasks for collaborators. Janus checks the whole orchestration first (assignees are collaborators, ids are unique, dependencies exist and form no cycle, subtasks that may run at the same time own no overlapping files); if anything fails, every error comes back and no subtask starts. Otherwise the subtasks go on the shared board and run by dependency: subtasks with different assignees and no dependency between them run at the same time, and a collaborator works on one subtask at a time. The run has at most {attempts} subtasks in progress at once: a subtask whose dependencies are met queues while that many are in progress or its assignee is busy. They start in board order, critiques ahead of the rest. You can submit more than once; later subtasks may depend on earlier ones. A call too long to fit in one model reply is cut off and lost whole: with many subtasks or long descriptions, submit them over several calls."
                ),
                "inputSchema": orchestration_schema(lang),
                "annotations": act_hints()
            }),
            LeadTool::Wait => json!({
                "description": wait_description(lang, wait),
                "inputSchema": { "type": "object", "properties": { "timeout_sec": { "type": "integer", "minimum": 1, "maximum": wait.limit_secs } } },
                "annotations": read_hints()
            }),
            LeadTool::Reply => json!({
                "description": t(
                    "回答协作者的提问或审批，或给某个子任务补充指示。subtask 写子任务的 id；看板上写着编号的提问和审批，写它的编号（例如 #4），就是回答那一个。回答审批时，text 开头写选哪一项，例如「允许」，后面可以接着写补充。执行中的子任务立即收到：能插话时插入当前这一轮，否则打断这一轮后发送；还没开始的，在它开始工作时带给它；已经结束的返回错误。",
                    "Answer a collaborator's question or approval, or give a subtask more instructions. `subtask` is the subtask's id; for a question or an approval that has a number on the board, its number (#4, say) answers that one. For an approval, begin text with the option you pick (Allow, say); more may follow. A running subtask gets it at once: steered into the current turn where the agent allows, otherwise the turn is interrupted and the message sent; a subtask that has not started gets it when it starts; one that has ended returns an error."
                ),
                "inputSchema": {
                    "type": "object",
                    "required": ["subtask", "text"],
                    "properties": { "subtask": { "type": "string" }, "text": { "type": "string" } }
                },
                "annotations": act_hints()
            }),
            LeadTool::Retry => json!({
                "description": t(
                    "让一个已经结束的子任务再做一次，重新给满尝试次数：失败或已取消的，或者已完成但需要返工的。每次都要选会话：continue 回到这个子任务原来的会话，上下文都在；new 新开一个会话。被它阻塞的子任务在它成功后自动继续，因它被取消的子任务一并恢复。带上 member 把它交给另一个协作者：原来的人做不了，或者已经离开队伍；没开始的也可以换人，正在执行的先取消。",
                    "Run an ended subtask again with a full set of attempts: one that failed or was cancelled, or a finished one that needs rework. Choose the session each time: continue goes back into the subtask's own session with all its context; new opens a fresh one. Subtasks blocked on it continue once it succeeds, and those cancelled because of it come back. With member, it goes to another collaborator, because the one it had cannot do it or left the team; one that has not started can change hands too, one that is running has to be cancelled first."
                ),
                "inputSchema": {
                    "type": "object",
                    "required": ["subtask", "session"],
                    "properties": {
                        "subtask": { "type": "string" },
                        "session": { "type": "string", "enum": ["continue", "new"], "description": t(
                            "continue：接着原来的会话做（按意见修改、补漏、接着没做完的）；new：新开一个会话（方向要换、上下文已经乱了、原来的进程出错）。原会话上下文超过 75% 时 continue 会被拒绝，改用 new 并在 note 里写清这一轮要知道的上下文；Agent 不支持加载或加载失败时 continue 改为新开会话，看板上这次「开始」会说明",
                            "continue: carry on in the original session (revise per the findings, fill gaps, finish what was left); new: a fresh session (a different direction, a muddled context, a broken process). continue is refused when the original session's context is over 75%: use new and put what this round needs to know in note. When the agent cannot load the session, or loading fails, continue opens a new session and the board's \"Started\" entry says so"
                        ) },
                        "member": { "type": "string", "description": t(
                            "交给哪个协作者（id）；不填还由原来的人做。换人时 session 必须是 new，他看不到原来的会话，要知道的写进 note",
                            "The collaborator (id) to give it to; left out, whoever had it does it again. Someone else needs session new and does not see the earlier session: put what they need to know in note"
                        ) },
                        "note": { "type": "string", "description": t(
                            "你对这一轮的补充：判断、取舍、范围上的决定",
                            "Your additions for this round: judgments, trade-offs, decisions on scope"
                        ) },
                        "description": { "type": "string", "description": t(
                            "新的完整描述；不填则沿用原来的",
                            "A new complete description; left out, the current one stays"
                        ) },
                        "accept": { "type": "array", "items": { "type": "string" }, "description": t(
                            "新的验收标准；不填则沿用",
                            "New acceptance criteria; left out, the current ones stay"
                        ) }
                    }
                },
                "annotations": act_hints()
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
            LeadTool::Cancel => json!({
                "description": t(
                    "取消不再需要的子任务：还没开始的不再开始，执行中的被停止，依赖它们的子任务一并取消；已完成的，和因为挑错同它们一起发回去改的，不受影响。写明理由取消的不再算没做完，理由会和它一起列在交付里给用户看。",
                    "Cancel subtasks no longer needed: those not started will not start, running ones are stopped, and subtasks that depend on them are cancelled too; finished ones, and those a critique sent back together with them, are not affected. What you cancel no longer counts as left undone; your reason is listed with it in the delivery for the user."
                ),
                "inputSchema": {
                    "type": "object",
                    "required": ["subtasks", "reason"],
                    "properties": {
                        "subtasks": { "type": "array", "items": { "type": "string" } },
                        "reason": { "type": "string", "description": t("为什么不做了，用户会看到", "Why it is not done; the user sees it") }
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
            LeadTool::Merge => json!({
                "description": t(
                    "让 Janus 把已经交付的结果合并进分支。只在用户看过交付之后，自己在对话里明确要求合并（或放到某个新分支）时用；拿不准用户是不是这个意思，先问。没有没解决的问题时 Janus 交付时已经自动合并，不用再调用。合并之后，当时列出的问题算用户接受了。用户还要求推送的，合并之后再推；没有说就不推。有冲突时返回要你处理的事，处理完这一轮结束，Janus 再次交付并合并。",
                    "Have Janus merge the delivered result into the branch. Only when the user, after seeing the delivery, clearly asked in the conversation for the merge (or for the result on some new branch); when you are not sure that is what they mean, ask first. A delivery with nothing unresolved is merged by Janus by itself and needs no call. Once merged, the issues listed at that point count as accepted by the user. If they asked for a push too, push after the merge; if they did not, do not push. On a conflict it returns what you are to resolve; after that turn Janus delivers again and merges."
                ),
                "inputSchema": {
                    "type": "object",
                    "required": ["message"],
                    "properties": {
                        "message": { "type": "string", "description": t(
                            "依据的是用户的哪一句话：那条消息的编号，或用户回答的那个问题的编号。Janus 核对它是用户本人在最近一次交付之后说的；管家转告的、页面上的评论、其他人的消息都不算",
                            "Which words of the user it goes by: the id of that message, or of the question they answered. Janus checks that the user said it themselves after the last delivery; what the steward passed on, comments on a page and anyone else's messages do not count"
                        ) },
                        "branch": { "type": "string", "description": t(
                            "用户要求放到某个新分支时写它的名字，之后的交付也放到那里；不填就合并进这次交付说明里写的分支，结果已经在那里的，合并回任务开始时的分支",
                            "The new branch the user asked for, by name; later deliveries go there too. Left out, the result goes to the branch the delivery names or, when it is there already, to the branch the run started on"
                        ) }
                    }
                },
                "annotations": act_hints()
            }),
            LeadTool::AskUser => json!({
                "description": t(
                    "把一个只有用户能做的决定交给用户。不会等待：用户的回答出现在 janus.wait 里，在那之前继续做不依赖这个决定的工作。交付时还没回答的问题随交付列给用户，之后的回答作为消息发给你。",
                    "Hand the user one decision only they can make. It does not wait: the answer arrives in janus.wait, and meanwhile you carry on with work that does not depend on it. Questions still unanswered at delivery are listed with it, and later answers are sent to you as messages."
                ),
                "inputSchema": ask_user_schema(lang),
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
fn orchestration_schema(lang: Lang) -> Value {
    let t = |zh, en| lang.pick(zh, en);
    json!({
        "type": "object",
        "required": ["subtasks"], "additionalProperties": false,
        "properties": {
            "subtasks": {
                "type": "array",
                "minItems": 1,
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
            }
        }
    })
}

/// The fields of `given` that `schema` does not name, as an error on `label` saying which there are.
/// Passed over, a dependency under another name would start its subtask at once.
fn unknown_fields(given: &Value, schema: &Value, label: &str, lang: Lang) -> Option<String> {
    let known = schema["properties"].as_object()?;
    let quoted = |names: Vec<&String>| names.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(lang.list_sep());
    let extra: Vec<&String> = given.as_object()?.keys().filter(|k| !known.contains_key(*k)).collect();
    if extra.is_empty() {
        return None;
    }
    let (extra, known) = (quoted(extra), quoted(known.keys().collect()));
    Some(tr!(
        lang,
        "{label}：不认识的字段 {extra}，可用的字段：{known}",
        "{label}: unknown field {extra}; the fields are {known}"
    ))
}

/// What `board` takes, from the lead and from a collaborator alike (`Runs::board_subtask`).
fn board_schema(lang: Lang) -> Value {
    let t = |zh, en| lang.pick(zh, en);
    json!({
        "type": "object",
        "properties": {
            "subtask": { "type": "string", "description": t("子任务的 id", "The subtask's id") },
            "activity": { "type": "boolean", "description": t(
                "true：看 subtask 最近的过程",
                "true: the latest activity of subtask"
            ) },
            "after": { "type": "integer", "minimum": 0, "description": t(
                "只看 subtask 的过程里这个编号之后的，从早到晚；0 是从头看",
                "Only the activity of subtask after this number, oldest first; 0 reads from the start"
            ) },
            "entry": { "type": "integer", "minimum": 1, "description": t(
                "看 subtask 的过程里这一条的全文：发言、思考，或工具的参数和输出。传了它就不看 activity 和 after",
                "One entry of subtask's activity in full: what was said or thought, or a tool's input and output. With it, activity and after are ignored"
            ) }
        }
    })
}

/// What `wait` does: how long a call holds, at most what the lead's agent allows.
fn wait_description(lang: Lang, wait: &BoardWait) -> String {
    let max = wait.limit_secs;
    tr!(
        lang,
        "从共享看板取回发给你的新消息：子任务开始、完成（结果、没解决的问题、输出）、失败，协作者写回的进展、备注和拆分提议，协作者的提问和用户的回答。有子任务完成、需要你处理的消息或发给你的消息时立即返回，连同之前攒下的开始、进展等消息；否则最多等 timeout_sec 秒（默认也是最大值 {max}），超时返回攒下的消息和运行中子任务的实时进展。Janus 已经推送进你会话的看板消息算作读过，不会再出现在这里。",
        "Fetch the new board messages for you: subtasks started, finished (its result, what it left unresolved, outputs) or failed, progress, notes and split proposals from collaborators, their questions and the user's answers. Returns as soon as a subtask finishes, something needs you or a message for you arrives, together with the starts, progress and other messages held so far; otherwise waits up to timeout_sec seconds ({max} by default, which is also the most) and then returns what it holds plus the live progress of running subtasks. Board messages Janus already pushed into your session count as read and do not come back here."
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
pub const SPLIT_MAX_SUBTASKS: usize = 8;

wire_enum! {
    /// A tool a collaborator has on the board. `board_post` and `ask` stay two: after one it goes on
    /// working, the other waits for the lead. What it waited for, written as progress, went unanswered.
    pub enum MemberTool {
        BoardPost = "board_post",
        Board = "board",
        Submit = "submit",
        Ask = "ask",
    }
}

impl MemberTool {
    /// What the `janus` server's `instructions` say of a collaborator's tools, one line each.
    pub const LINES: &[(&str, &str)] = &[
        ("submit：交子任务的结果。", "submit: hand in your subtask's result."),
        (
            "ask：向负责人提问；子任务远超预期时，附上拆分提议。",
            "ask: ask the lead a question; when the subtask is far bigger than expected, add a split proposal.",
        ),
        (
            "board_post：在看板上写进展或备注，写完照常继续。",
            "board_post: post progress or a note on the board; it does not stop you.",
        ),
        (
            "board：看其他子任务的状态、负责和改过的文件，以及某个子任务的结果和它是怎样做的。",
            "board: see the other subtasks' status, owned and changed files, and any subtask's result and how it is being done.",
        ),
    ];

    /// What `tools/list` says about the tool, in the run's language; its name is the enum's. Each
    /// description carries how the tool is used and its limits: the collaborator's rules do not
    /// explain the tools.
    pub fn definition(self, lang: Lang) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        let mut d = match self {
            MemberTool::BoardPost => json!({
                "description": t(
                    "执行子任务期间，把进展或需要负责人注意的事写到共享看板，随负责人下一次查看看板送达，不单独叫它。需要负责人做决定才能继续时，用 janus.ask 提问，不要写在这里等。",
                    "While working on your subtask, write progress or anything the lead should notice to the shared board; it reaches the lead the next time it reads the board, without calling it. When you need the lead's decision to go on, ask with janus.ask instead of waiting here."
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
            MemberTool::Board => json!({
                "description": t(
                    "查看共享看板。不传 subtask：其他子任务的状态、负责的文件、和你的关系（你的上游、依赖你、和你改了同一批文件）、正在执行的子任务改过的文件、完成后又被别人改过的文件，以及最近写回看板的内容。传 subtask：这个子任务的完整描述、结果、问题和负责人的修订。看一个子任务是怎样做的，再传 activity: true：最近的发言、工具调用（失败的会标出来）和思考，每条带编号；传 after 只看某个编号之后的；传 entry 看某一条的全文。怀疑方向偏了、很久没有动静，或者要用到别人做到一半的发现时才查，不要反复查来等它做完。思考是草稿，不代表已经决定。",
                    "See the shared board. Without subtask: the other subtasks' status, owned files, how they relate to yours (your upstream, depends on you, changed the same files), files running subtasks changed, files changed by others after a subtask finished, and what was recently written to the board. With subtask: that subtask's full description, result, issues and the lead's revisions. To see how a subtask is being done, add activity: true: what its assignee said lately, the tools it called (failed ones marked) and what it thought, each with a number; after shows only what came after a number; entry shows one in full. Look when you suspect it is going the wrong way, when it has been quiet for long, or when you need something found midway; do not check again and again to wait for it to finish. Thoughts are drafts, not decisions."
                ),
                "inputSchema": board_schema(lang),
                "annotations": read_hints()
            }),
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
            MemberTool::Ask => json!({
                "description": t(
                    "向负责人提问：需要超出你权限的决定才能继续时用。问题在这一轮结束时转给负责人。子任务规模远超预期、需要拆成多个子任务或调整负责边界时，附上 split 拆分提议：负责人立即收到，由它决定是否调整编排。",
                    "Ask the lead a question when you need a decision beyond your authority to go on. The question goes to the lead when your turn ends. When your subtask turns out far larger than expected and should be split into several or have its ownership boundaries changed, add a split proposal: the lead gets it at once and decides whether to change the orchestration."
                ),
                "inputSchema": {
                    "type": "object",
                    "required": ["text"],
                    "properties": {
                        "text": { "type": "string", "description": t("问题", "The question") },
                        "options": { "type": "array", "items": { "type": "string" }, "description": t("可选的答案", "Possible answers") },
                        "recommend": { "type": "string", "description": t("你建议的选项", "The option you recommend") },
                        "split": {
                            "type": "object",
                            "description": t("拆分提议（可选）", "A split proposal (optional)"),
                            "required": ["reason", "subtasks"],
                            "properties": {
                                "reason": { "type": "string", "description": t(
                                    "为什么需要拆分或调整边界",
                                    "Why a split or a boundary change is needed"
                                ) },
                                "completed": { "type": "string", "description": t(
                                    "当前已经完成、可保留的前置部分（可选）",
                                    "The part already done that can be kept (optional)"
                                ) },
                                "subtasks": {
                                    "type": "array",
                                    "minItems": 1,
                                    "maxItems": SPLIT_MAX_SUBTASKS,
                                    "items": {
                                        "type": "object",
                                        "required": ["title"],
                                        "properties": {
                                            "title": { "type": "string" },
                                            "owns": { "type": "array", "items": { "type": "string" } },
                                            "accept": { "type": "array", "items": { "type": "string" } }
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
                "annotations": act_hints()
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

/// Check an orchestration the lead submitted, against the run's members and the subtasks already on the
/// board. Every problem is reported at once, so one round of fixes is enough.
pub fn validate_orchestration(
    run: &Run,
    board: &[(SubtaskDef, SubtaskStatus)],
    args: &Value,
) -> std::result::Result<Vec<SubtaskDef>, Vec<String>> {
    let lang = run.hub.lang;
    let schema = orchestration_schema(lang);
    let whole = lang.pick("整份编排", "The orchestration");
    let mut errors: Vec<String> = unknown_fields(args, &schema, whole, lang).into_iter().collect();
    let existing: Vec<String> = board.iter().map(|(d, _)| d.id.clone()).collect();
    let Some(items) = args["subtasks"].as_array().filter(|a| !a.is_empty()) else {
        errors.push(tr!(lang, "subtasks 必须是非空数组", "subtasks must be a non-empty array"));
        return Err(errors);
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
        errors.extend(unknown_fields(t, &schema["properties"]["subtasks"]["items"], &label, lang));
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
        if accept.is_empty() {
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
