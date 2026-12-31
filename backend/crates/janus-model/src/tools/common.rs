//! The tools several roles hold (`CommonTool`): the steward, the project hub, a Loop, a goal run's lead and
//! its collaborators each have those they need. A tool has one name, one set of parameters and one
//! meaning, whoever holds it, so what they are and what is said of them in general is written here
//! alone; a role adds only its own sentences (`CommonTool::definition`), and reads the arguments as they
//! are typed here. Which role has which, and what each does with a call, is in that role's module.

use super::{act_hints, read_hints};
use crate::session::number;
use janus_base::lang::Lang;
use janus_base::{tr, wire_enum};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

wire_enum! {
    /// A tool several roles hold.
    pub enum CommonTool {
        /// Hand out a new piece of work.
        Dispatch = "dispatch",
        /// Say something to one that is there already, or answer it.
        Send = "send",
        /// See how things stand.
        Status = "status",
        /// Stop a piece of work.
        Stop = "stop",
        /// Ask whoever gave it the work.
        Ask = "ask",
    }
}

impl CommonTool {
    /// What the `janus` server's `instructions` say of the tool, in one line.
    pub const fn line(self) -> (&'static str, &'static str) {
        match self {
            CommonTool::Dispatch => ("dispatch：派一件新活。", "dispatch: hand out a new piece of work."),
            CommonTool::Send => (
                "send：对已经在的一方说话：补要求、发回返工，或回答它的提问。",
                "send: say something to one already there: add to its work, send it back, or answer its question.",
            ),
            CommonTool::Status => ("status：看进展和对话。", "status: see how things stand, and what was said."),
            CommonTool::Stop => ("stop：停下一件活。", "stop: stop a piece of work."),
            CommonTool::Ask => ("ask：问交给你活的人。", "ask: ask whoever gave you the work."),
        }
    }

    /// What `tools/list` says of the tool to a role, in `lang`: what holds for everyone, then the
    /// role's own sentences (`role`, the Chinese and the English; both empty for none).
    pub fn definition(self, role: (&str, &str), lang: Lang) -> Value {
        json!({
            "name": self.as_str(),
            "description": self.describe(role, lang),
            "inputSchema": self.parameters(lang),
            "annotations": match self {
                CommonTool::Status => read_hints(),
                CommonTool::Dispatch | CommonTool::Send | CommonTool::Stop | CommonTool::Ask => act_hints(),
            },
        })
    }

    /// The description alone, for a role whose tools are listed in another form (the steward's).
    pub fn describe(self, (zh, en): (&str, &str), lang: Lang) -> String {
        let role = lang.pick(zh, en);
        let sep = if role.is_empty() { "" } else { lang.pick("", " ") };
        format!("{}{sep}{role}", self.about(lang))
    }

    fn about(self, lang: Lang) -> &'static str {
        let t = |zh, en| lang.pick(zh, en);
        match self {
            CommonTool::Dispatch => t(
                "派一件新活，立即返回它的编号和去向，不等它做完；停下时结果会送来。一次派一件，互不相干的几件分几次派。已经派过的事不再派，用 send 接着说。",
                "Hand out a new piece of work. Returns its id and where it went at once, without waiting: when it stops, what came of it is sent to you. One piece a call; unrelated pieces take a call each. Do not hand out again what is out already: go on with it with send.",
            ),
            CommonTool::Send => t(
                "对已经在的一方说话。to 写一件活的编号，就是补充要求、发回返工，或让它接着做，它做完了、停着也行；写一个提问或审批的编号（例如 #4），就是回答它，写什么都算答案，提问随即关掉：用户还没定的，不要往提问编号里写「还没定」，要让对方先做别的就写活的编号。它从不新开一件活。",
                "Say something to one already there. With the id of a piece of work in `to`, that adds to it, sends it back, or has it go on, also when it is done or idle; with the number of a question or an approval (#4, say), that answers it: whatever you write is the answer, and the question closes. While the user has not decided, do not write that to the question's number; to have the other side do something else first, write to the id of the work. It never starts new work.",
            ),
            CommonTool::Status => t(
                "看进展和对话。不写 id 就看你管的全部；写了就只看那一个：状态、结果、在等什么，和对话的骨架，每条带编号。它只看，不改变什么。",
                "See how things stand and what was said. Without id, everything that is yours; with it, that one alone: its state, what came of it, what it waits for, and an outline of the conversation, each entry numbered. It only looks and changes nothing.",
            ),
            CommonTool::Stop => t(
                "停下一件活。已经改的不撤回。停下之后能不能接着做，返回里写明。",
                "Stop a piece of work. What it changed is not undone. Whether it can go on afterwards is said in what comes back.",
            ),
            CommonTool::Ask => t(
                "问交给你活的人：Janus 把问题送过去，再把回答送回来，返回里写明送到了哪里。只问你自己定不了、要对方定的事，一次问一件。",
                "Ask whoever gave you the work: Janus takes the question there and brings the answer back; what comes back now says where it went. Ask only what you cannot settle and they can, one thing a call.",
            ),
        }
    }

    /// Its parameters, the same for every role.
    pub fn parameters(self, lang: Lang) -> Value {
        let s = |zh, en| json!({ "type": "string", "description": lang.pick(zh, en) });
        let (properties, required): (Value, &[&str]) = match self {
            CommonTool::Dispatch => (
                json!({
                    "goal": s(
                        "做什么。第一行是标题，几个字，用户在列表里看到它；背景接着写。写给做的人看：它看不到你这边的对话。",
                        "What to do. The first line is its title, a few words the user sees in the list; the background follows. Write for whoever does it: they do not see your conversation.",
                    ),
                    "project": s("在哪个项目做，写名字或编号。不写就在你自己所在的地方。", "The project it is done in, by name or id. Left out: where you are yourself."),
                    "to": s(
                        "谁来做：一个 Agent 或一支团队，写名字或编号。不写就交给那里默认接活的。",
                        "Who does it: an Agent or a team, by name or id. Left out: whoever takes on work there by default.",
                    ),
                }),
                &["goal"],
            ),
            CommonTool::Send => (
                json!({
                    "to": s(
                        "一件活的编号，或提问、审批的编号（#4）。照抄给你的编号，不写名字。",
                        "The id of a piece of work, or the number of a question or an approval (#4). Copy it as it was given to you; not a name.",
                    ),
                    "text": s(
                        "要说的话，写给收到的人看：它看不到你这边的对话。回答审批时先写选哪一项，例如「允许」，后面可以接着写补充。",
                        "What you say, written for whoever gets it: they do not see your conversation. For an approval, start with the option you pick (Allow, say); more may follow.",
                    ),
                }),
                &["to", "text"],
            ),
            CommonTool::Status => (
                json!({
                    "id": s("看哪一个，写编号。不写就看你管的全部。", "Which one, by its id. Left out: everything that is yours."),
                    "entry": { "type": "integer", "minimum": 1, "description": lang.pick(
                        "展开对话里的哪一条，写 status 给出的条目编号；同时列出它前后的条目和中间过程，写更早的编号就往前翻。要和 id 一起写。",
                        "The entry of the conversation to open, by the number status gave it; those around it and what went on between are listed too, so an earlier number reads further back. Goes with id.",
                    ) },
                }),
                &[],
            ),
            CommonTool::Stop => (
                json!({
                    "id": s("停哪一件，写编号。", "Which one to stop, by its id."),
                    "reason": s("为什么停，会留在记录里给用户看。", "Why; it stays on record for the user to see."),
                }),
                &["id"],
            ),
            CommonTool::Ask => (
                json!({
                    "question": s(
                        "要问什么，和为什么要问：不同的回答会怎样影响结果。写给对方看，它不一定知道你做到哪了。",
                        "What you ask, and why: how the answers would change the result. Write for them: they may not know where you are.",
                    ),
                    "options": { "type": "array", "items": { "type": "string" }, "description": lang.pick(
                        "可以选的回答，每项几个字。", "The answers to choose from, a few words each.",
                    ) },
                    "recommend": s("你建议选哪个。", "The one you suggest."),
                }),
                &["question"],
            ),
        };
        json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
    }
}

/// What `dispatch` takes.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DispatchArgs {
    pub goal: String,
    pub project: Option<String>,
    pub to: Option<String>,
}

/// What `send` takes.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SendArgs {
    pub to: String,
    pub text: String,
}

/// What `status` takes.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StatusArgs {
    pub id: Option<String>,
    pub entry: Option<i64>,
}

/// What `stop` takes.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StopArgs {
    pub id: String,
    pub reason: Option<String>,
}

/// What `ask` takes.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AskArgs {
    pub question: String,
    #[serde(default)]
    pub options: Vec<String>,
    pub recommend: Option<String>,
}

/// Whom `send` goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Addressee<'a> {
    /// The question or approval of this number (`#4`), which `text` answers.
    Request(i64),
    /// The piece of work of this id: a record, or a subtask in a lead's hands.
    Work(&'a str),
}

impl SendArgs {
    pub fn addressee(&self) -> Addressee<'_> {
        number::of(&self.to).map_or(Addressee::Work(self.to.trim()), Addressee::Request)
    }
}

/// The arguments of a common tool's call as `T`; else what the agent reads of what is wrong with them.
pub fn read<T: DeserializeOwned>(args: &Value, lang: Lang) -> Result<T, String> {
    let args = if args.is_null() { json!({}) } else { args.clone() };
    serde_json::from_value(args).map_err(|err| tr!(lang, "参数不对：{err}", "Bad arguments: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// What a role adds follows what is said to everyone and changes nothing else of the tool.
    #[test]
    fn a_role_adds_only_its_own_sentences() {
        for tool in CommonTool::ALL {
            for lang in [Lang::Zh, Lang::En] {
                let mut plain = tool.definition(("", ""), lang);
                let mut said = tool.definition(("送给负责人。", "It goes to the lead."), lang);
                let (general, whole) = (plain["description"].take(), said["description"].take());
                assert_eq!(plain, said, "{tool:?}");
                let added = whole.as_str().unwrap().strip_prefix(general.as_str().unwrap()).unwrap();
                assert_eq!(added, lang.pick("送给负责人。", " It goes to the lead."));
            }
            let (zh, en) = tool.line();
            let named = [format!("{}：", tool.as_str()), format!("{}: ", tool.as_str())];
            assert!(zh.starts_with(&named[0]) && en.starts_with(&named[1]), "{tool:?}");
        }
    }

    /// The parameters a tool lists are the ones its arguments read, no more and no fewer, and those it
    /// requires are the ones it cannot do without.
    #[test]
    fn what_is_listed_is_what_is_read() {
        fn check<T: DeserializeOwned>(tool: CommonTool, whole: Value) {
            let schema = tool.parameters(Lang::En);
            let names = |v: &Value| -> BTreeSet<String> { v.as_object().unwrap().keys().cloned().collect() };
            assert_eq!(names(&schema["properties"]), names(&whole), "{tool:?}");
            assert_eq!(schema["properties"], {
                let zh = tool.parameters(Lang::Zh);
                let mut zh = zh["properties"].clone();
                for (name, p) in zh.as_object_mut().unwrap() {
                    p["description"] = schema["properties"][name]["description"].clone();
                }
                zh
            });
            assert!(read::<T>(&whole, Lang::En).is_ok(), "{tool:?}");
            let required: Vec<&str> =
                schema["required"].as_array().unwrap().iter().map(|r| r.as_str().unwrap()).collect();
            for name in names(&whole) {
                let mut without = whole.clone();
                without.as_object_mut().unwrap().remove(&name);
                assert_eq!(
                    read::<T>(&without, Lang::En).is_err(),
                    required.contains(&name.as_str()),
                    "{tool:?} {name}"
                );
            }
            let mut more = whole;
            more["question_key"] = json!("q-1");
            let refused = read::<T>(&more, Lang::Zh).err().unwrap();
            assert!(refused.contains("question_key"), "{refused}");
        }
        check::<DispatchArgs>(CommonTool::Dispatch, json!({ "goal": "g", "project": "p", "to": "Codex" }));
        check::<SendArgs>(CommonTool::Send, json!({ "to": "r-1", "text": "t" }));
        check::<StatusArgs>(CommonTool::Status, json!({ "entry": 14, "id": "r-1" }));
        check::<StopArgs>(CommonTool::Stop, json!({ "id": "r-1", "reason": "w" }));
        check::<AskArgs>(CommonTool::Ask, json!({ "options": ["a"], "question": "q", "recommend": "a" }));
        assert!(read::<StatusArgs>(&Value::Null, Lang::Zh).is_ok(), "an agent may send no arguments at all");
    }

    #[test]
    fn send_goes_to_a_question_only_by_its_number() {
        let to = |to: &str| SendArgs { to: to.into(), text: String::new() };
        assert_eq!(to("#4").addressee(), Addressee::Request(4));
        assert_eq!(to(" T1 ").addressee(), Addressee::Work("T1"));
        assert_eq!(to("4").addressee(), Addressee::Work("4"));
    }
}
