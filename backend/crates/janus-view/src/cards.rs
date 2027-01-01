//! The card each request waiting on the person is answered with, in their language: who asks and
//! where, what about, the options or the form, and what the answer does. A form's JSON Schema is
//! read here into the fields a client draws (`Field`), so no client interprets a schema itself.

use super::words::Words;
use super::{DiffView, PermissionKind};
use super::{Request, RequestKind, RunState, list, text, texts, truthy};
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::text::joined_zh;
use janus_base::tr;
use janus_library::employee::Face;
use janus_model::pending::Approval;
use janus_model::pending::{InputMode, PendingFact, PendingKind, QuickAction};
use janus_model::record::{LogOwner, RecordKind};
use janus_model::session::first_asked::Returned;
use janus_model::session::plan_answer::PlanAnswer;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

janus_base::wire_enum! {
    /// Which card: what the request asks and how it is answered.
    pub enum CardKind {
        /// A collaborator's question to the person, answered with one of its options.
        Question = "question",
        /// The lead's decision handed to the person (`janus.ask`).
        Decision = "decision",
        /// An agent's permission request, answered with one of its own options.
        Approval = "approval",
        /// A plan an agent made before it starts, approved with one of its own options, or sent back with what
        /// to change.
        Plan = "plan",
        /// A form to finish elsewhere: a link to open.
        Link = "link",
        /// A form built from the agent's JSON Schema.
        Form = "form",
        /// A session the person holds waits for their reply.
        Session = "session",
    }
}

/// One request's card.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestCard {
    pub kind: CardKind,
    /// The decision it answers; empty for a session's turn.
    pub key: String,
    /// What it is called on this page: `#4`; empty for one from before requests had numbers.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
    pub seq: i64,
    pub ts: i64,
    pub pill: Pill,
    /// Who asks (a member id), for the avatar.
    pub member: String,
    pub title: String,
    /// What it says: the question, the form's message, what the agent says of an approval.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// A line to read before answering: an approval holds characters that do not show.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub warning: String,
    /// Why it came to the person.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// The command an approval would run, to the letter; a path is relative to the working directory.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// Label and value rows under it: who asks and where, and why an approval came to the person.
    pub facts: Vec<(String, String)>,
    /// A question's or a decision's options, and the one the lead recommends.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub recommend: String,
    /// The answers an approval gives, as the agent offered them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<QuickAction>,
    /// What the agent says the approval affects, and what its 「always」 option means.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub impact: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub always: String,
    /// A form's fields.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
    /// The line under the controls: where the answer goes, what waits on it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub footnote: String,
    /// The conversation a session's card opens (`subtask:<id>` or `member:<id>`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub session: String,
    /// How the person's answer is sent; none for an approval, whose `actions` carry their bodies, as a plan's
    /// do beside what is to change in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply: Option<Reply>,
    /// It can be answered now (`answerable`); a client draws its controls disabled otherwise.
    pub answerable: bool,
    /// The record it is of, when that is not the one whose page shows it: a chat shows what the work
    /// it dispatched waits on the person for, and the answer goes to that record's own `/actions`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub of: Option<Of>,
    /// The edits it asks about, for a card of another record: that record's `diffs` are not here.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub diffs: Vec<DiffView>,
}

/// The dispatched work a card on its chat's page is of.
#[derive(Clone, Debug, Serialize)]
pub struct Of {
    pub id: String,
    pub owner: LogOwner,
    pub title: String,
    pub people: Vec<Face>,
    /// Who of them asks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<Face>,
    /// Where it works, which its paths are relative to.
    pub folder: String,
}

/// How the person's answer to a card is sent (`POST /api/runs/{id}/actions`): the body with their
/// values still empty, the field each value goes into, and what must be filled before it can go.
/// A client puts the picked option, the written text and the form's values where it says and reads
/// whether every need is filled; it knows no card's rules.
#[derive(Clone, Debug, Serialize)]
pub struct Reply {
    pub body: Value,
    /// The body field the picked option goes into.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pick: String,
    /// The body field the written text goes into, trimmed.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Where the written text goes instead while no option is picked: a question answered in words.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub free: String,
    /// The body field the form's values go into, without those left empty (no value, an empty
    /// text, no choice).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub form: String,
    /// What must be filled before it can be sent, in the order the card shows it.
    pub needs: Vec<Need>,
}

/// One value a reply needs: where it is in the body (each step a key), and what the card calls it.
#[derive(Clone, Debug, Serialize)]
pub struct Need {
    pub at: Vec<String>,
    pub title: String,
}

impl Reply {
    fn new(body: Value) -> Reply {
        Reply {
            body,
            pick: String::new(),
            text: String::new(),
            free: String::new(),
            form: String::new(),
            needs: vec![],
        }
    }

    fn need(mut self, at: &[&str], title: impl Into<String>) -> Reply {
        self.needs.push(Need { at: at.iter().map(|s| s.to_string()).collect(), title: title.into() });
        self
    }
}

janus_base::wire_enum! {
    /// How a form field is answered.
    pub enum FieldKind {
        /// One of `choices`.
        Choice = "choice",
        /// Any of `choices`.
        Multi = "multi",
        Bool = "bool",
        Number = "number",
        /// A short text on one line.
        Line = "line",
        Text = "text",
    }
}

/// One field of a form, as its schema describes it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub key: String,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub required: bool,
    pub kind: FieldKind,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
    /// The field for an answer of the person's own beside the choices, and its placeholder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom: Option<Custom>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Choice {
    /// What the answer carries.
    pub value: Value,
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub desc: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Custom {
    pub key: String,
    pub placeholder: String,
}

/// The cards of every request waiting on the person, in the order they wait. `live`: the service
/// holds the run; `replaying`: a past position.
pub(super) fn cards(st: &RunState, open: &[PendingFact], w: &Words, live: bool, replaying: bool) -> Vec<RequestCard> {
    st.inbox
        .iter()
        .map(|r| {
            let mut c = card(st, r, open, w);
            c.answerable = answerable(c.kind, live, replaying);
            c
        })
        .collect()
}

/// The cards of a record `of` a chat dispatched, as the chat's page shows them: what waits on the
/// person there, a question the chat has first left out; keyed by the record too, as two may use the
/// same key. `diffs`: the record's edits, by event.
pub(super) fn dispatched_cards(
    cards: Vec<RequestCard>,
    st: &RunState,
    (of, w): (&Of, &Words),
    diffs: &BTreeMap<i64, Vec<DiffView>>,
    asks: impl Fn(&str) -> Option<Face>,
) -> Vec<RequestCard> {
    let theirs = |c: &RequestCard| c.kind != CardKind::Session && st.waiting().any(|r| r.key == c.key);
    cards
        .into_iter()
        .filter(theirs)
        .map(|mut c| {
            c.key = format!("{}/{}", of.id, c.key);
            c.diffs = diffs.get(&c.seq).cloned().unwrap_or_default();
            // `of` says whose it is.
            c.facts.retain(|(label, _)| label != whence_label(w.lang));
            c.of = Some(Of { by: asks(&c.member), ..of.clone() });
            c
        })
        .collect()
}

/// What the fact that says who asks is called.
fn whence_label(l: janus_base::lang::Lang) -> &'static str {
    l.pick("来自", "From")
}

/// The fact that names the subagent that asks.
fn subagent_label(l: janus_base::lang::Lang) -> &'static str {
    l.pick("子 Agent", "Subagent")
}

/// Whether a card can be answered now: never at a past position; any card of a run the service
/// holds; and the lead's decision also when it does not, since it outlives the session that asked
/// and answering it brings the run back (`Pending::outlives_session`, `Runs::act_on_run`).
fn answerable(kind: CardKind, live: bool, replaying: bool) -> bool {
    !replaying && (live || kind == CardKind::Decision)
}

fn card(st: &RunState, r: &Request, open: &[PendingFact], w: &Words) -> RequestCard {
    let l = w.lang;
    let d = &r.d;
    let subtask = r.subtask.as_deref().and_then(|t| st.subtask(t));
    let subtask_member = subtask.map(|t| t.member.clone()).unwrap_or_default();
    // Whose it is and where in a team's run; a conversation with one has nobody else's.
    let whence = |member: &str| -> Option<(String, String)> {
        if st.run.kind != RecordKind::Goal {
            return None;
        }
        let place = match (&r.subtask, subtask) {
            (Some(id), t) => format!("{id} · {}", t.map(|t| t.title.as_str()).unwrap_or("")),
            (None, _) => l.pick("负责人会话", "Lead Session").into(),
        };
        Some((whence_label(l).into(), format!("{} · {place}", w.name(member))))
    };
    // Which of its subagents asks, when one does.
    let subagent = Some(text(&d["subagent"]["name"]))
        .filter(|name| !name.is_empty())
        .map(|name| (subagent_label(l).to_string(), name));
    let mut c = RequestCard {
        kind: CardKind::Session,
        key: r.key.clone(),
        code: w.number(&r.key),
        seq: r.seq,
        ts: r.ts,
        pill: Pill { text: String::new(), tone: Tone::Amber },
        member: String::new(),
        title: String::new(),
        text: String::new(),
        warning: String::new(),
        reason: String::new(),
        command: String::new(),
        url: String::new(),
        facts: vec![],
        options: vec![],
        recommend: String::new(),
        actions: vec![],
        impact: String::new(),
        always: String::new(),
        fields: vec![],
        footnote: String::new(),
        session: String::new(),
        reply: None,
        answerable: false,
        of: None,
        diffs: vec![],
    };
    let subtask_id = r.subtask.clone().unwrap_or_default();
    let answer = l.pick("回答", "Answer");
    // A question's answer: the option picked with a note, or, with no option picked, the text
    // alone: an agent's question may have no options, or none that fit.
    let answer_body = || {
        let mut reply =
            Reply::new(json!({ "type": "answer", "key": r.key, "subtask": subtask_id, "answer": "", "note": "" }));
        reply.pick = "answer".into();
        reply.text = "note".into();
        reply.free = "answer".into();
        reply.need(&["answer"], answer)
    };
    match r.kind {
        RequestKind::Question if r.subtask.is_none() => {
            c.kind = CardKind::Decision;
            c.pill.text = l.pick("等你拍板", "Your Call").into();
            c.member = "lead".into();
            let why = text(&d["reason"]);
            let whole = text(&d["question"]);
            let (q, below) = super::asked::asks_and_why(&whole, &why);
            c.title = w.your_call(st, q);
            c.reason = if why.is_empty() {
                below.into()
            } else {
                tr!(l, "为什么要你决定：{why}", "Why your decision is needed: {why}")
            };
            c.options = texts(&d["options"]);
            c.recommend = text(&d["recommend"]);
            c.facts.extend(whence("lead"));
            c.reply = Some(answer_body());
            c.footnote = match st.run.kind {
                RecordKind::Goal => l.pick(
                    "负责人在等这个决定期间，会继续做不依赖它的工作。",
                    "The lead will continue work that does not depend on this decision.",
                ),
                // It asked and ended its turn: the answer is what it goes on with.
                RecordKind::Solo(_) => l.pick("你回答以后它接着做。", "It goes on once you answer."),
            }
            .into();
        }
        RequestKind::Question => {
            c.kind = CardKind::Question;
            c.pill.text = l.pick("问题", "Question").into();
            let id = r.subtask.clone().unwrap_or_default();
            let q = subtask.and_then(|t| t.question.as_ref());
            let from = q.map(|q| q.from.clone()).filter(|f| !f.is_empty()).unwrap_or(subtask_member.clone());
            let name = w.name(&from);
            let blocking = if q.is_some_and(|q| q.blocking) { l.pick(" · 阻塞中", " · Blocking") } else { "" };
            c.title =
                tr!(l, "「{name}」在 {id} 问你一个问题{blocking}", "{name} has a question for you in {id}{blocking}");
            c.member = from.clone();
            c.text = q.map(|q| q.question.clone()).unwrap_or_default();
            let why = text(&d["reason"]);
            if !why.is_empty() {
                c.reason = tr!(l, "↳ 负责人 Agent 转交给你：{why}", "↳ The lead forwarded this to you: {why}");
            }
            c.options = q.map(|q| q.options.clone()).unwrap_or_default();
            c.recommend = text(&d["recommend"]);
            c.facts.extend(whence(&from));
            c.reply = Some(answer_body());
            let downstream: Vec<&str> =
                st.subtasks.iter().filter(|t| t.deps.contains(&id)).map(|t| t.id.as_str()).collect();
            let affected = if downstream.is_empty() {
                String::new()
            } else {
                let list = downstream.join(w.and());
                tr!(l, "受影响的下游子任务：{list}。", " Affected downstream subtasks: {list}.")
            };
            c.footnote = tr!(
                l,
                "回答会记入日志，并发回给 Agent。{affected}",
                "Your answer is logged and sent back to the Agent.{affected}"
            );
        }
        RequestKind::Approval => {
            c.kind = CardKind::Approval;
            c.pill = Pill { text: l.pick("审批", "Approval").into(), tone: Tone::Red };
            c.member = r.member.clone().unwrap_or(subtask_member);
            let name = w.name(&c.member);
            let ask = Approval::of(d);
            let op = ask.title(l);
            let who = super::subagents::titled(&name, &d["subagent"], l);
            c.title = tr!(l, "{who}等你拍板：{op}", "{who} needs your call: {op}");
            c.text = ask.description.clone();
            if !ask.command.is_empty() && ask.command != ask.title {
                c.command = format!("$ {}", st.run.told(&ask));
            }
            if ask.hidden {
                c.warning = l
                    .pick(
                        "命令、路径或改动里有看不见的字符（下面写成 <U+…>），实际执行的可能和看上去的不一样。「始终允许」已停用。",
                        "The command, a path or the edit holds characters that do not show (written as <U+…> below): what runs may differ from what it looks like. Always-allow is turned off.",
                    )
                    .into();
            }
            c.facts.extend(whence(&c.member.clone()));
            c.facts.extend(subagent.clone());
            if r.first.is_none() {
                c.facts.push((
                    l.pick("原因", "Reason").into(),
                    match l {
                        Lang::Zh => joined_zh(&[&name, "的权限模式要求这一步由你决定"]),
                        Lang::En => format!("{name}'s permission mode leaves this step to you"),
                    },
                ));
            }
            c.actions = open
                .iter()
                .find(|o| o.seq == Some(r.seq) && o.kind == PendingKind::Approval)
                .map(|o| o.actions.clone())
                .unwrap_or_default();
            if let Some(plan) = ask.plan {
                as_plan(&mut c, plan, l);
            } else {
                c.impact = l
                    .pick(
                        "Agent 在等你选择；选项由 Agent 提供，按它自己的含义生效。",
                        "The Agent waits for your choice; the options are its own and work as it means them.",
                    )
                    .into();
                let always = c.actions.iter().filter(|a| a.kind == Some(PermissionKind::AllowAlways) && !a.disabled);
                let always = always.map(|a| tr!(l, "「{}」：{}", "“{}”: {}", a.label, a.help));
                c.always = always.collect::<Vec<_>>().join("\n");
            }
        }
        RequestKind::Input => {
            c.member = r.member.clone().unwrap_or_default();
            let name = w.name(&c.member);
            c.text = text(&d["message"]);
            c.facts.extend(whence(&c.member.clone()));
            c.facts.extend(subagent.clone());
            let who = super::subagents::titled(&name, &d["subagent"], l);
            // Accepted with what was filled in; declining or cancelling changes `action` alone.
            let mut reply = Reply::new(json!({
                "type": "input", "key": r.key, "subtask": subtask_id, "member": c.member, "action": "accept", "content": {},
            }));
            if InputMode::of(d) == Some(InputMode::Url) {
                c.kind = CardKind::Link;
                c.pill.text = l.pick("打开链接", "Open Link").into();
                c.title = tr!(l, "{who}需要你打开一个链接", "{who} needs you to open a link");
                c.url = text(&d["url"]);
            } else {
                c.kind = CardKind::Form;
                c.pill.text = l.pick("等你输入", "Needs input").into();
                c.title = tr!(l, "{who}需要你填一张表", "{who} needs you to fill in a form");
                c.fields = fields(&d["schema"], w);
                c.footnote = l.pick("内容原样交回 Agent。", "Your answer goes back to the Agent as written.").into();
                reply.form = "content".into();
                for f in c.fields.iter().filter(|f| f.required) {
                    reply = reply.need(&["content", &f.key], f.title.clone());
                }
            }
            c.reply = Some(reply);
        }
        RequestKind::Session => {
            c.kind = CardKind::Session;
            c.pill.text = l.pick("会话", "Sessions").into();
            c.member = r.member.clone().unwrap_or(subtask_member);
            let name = w.name(&c.member);
            // A word back to the session that waits: the subtask's, or else the agent's.
            let body = match &r.subtask {
                Some(id) => json!({ "type": "message", "subtask": id, "member": "", "text": "" }),
                None => json!({ "type": "message", "subtask": "", "member": c.member, "text": "" }),
            };
            let reply = Reply { text: "text".into(), ..Reply::new(body) };
            c.reply = Some(reply.need(&["text"], l.pick("回复", "Reply")));
            match &r.subtask {
                Some(id) => {
                    c.title = tr!(l, "「{name}」在 {id} 等你回话", "{name} is waiting for you in {id}");
                    c.text = l
                        .pick(
                            "你已接管。Agent 会一直等你：发消息、交还托管或结束子任务。",
                            "You've taken over. The Agent waits until you send a message, hand back control, or finish the subtask.",
                        )
                        .into();
                    c.session = super::sessions::subtask_key(id);
                }
                None => {
                    if let Some(stop) = st.lead_stop() {
                        (c.pill.text, c.title, c.text) = w.lead_stopped(stop, st);
                    }
                    c.session = super::sessions::member_key(&c.member);
                }
            }
        }
    }
    if let Some(first) = &r.first {
        c.pill = Pill {
            text: match l {
                Lang::Zh => joined_zh(&["先问了", first.called(l)]),
                Lang::En => format!("{} has it first", first.called_first(l)),
            },
            tone: Tone::Gray,
        };
        c.footnote = super::words::first_has_it(first, l);
    }
    let returned = Returned::told(&d["returned"], l);
    if !returned.is_empty() {
        c.reason = [c.reason, returned].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    }
    c
}

/// Makes `c`, an approval by now, the card of the `plan` it hands over: the answers that settle it as it is,
/// and a reply that has it changed.
fn as_plan(c: &mut RequestCard, plan: String, l: janus_base::lang::Lang) {
    c.kind = CardKind::Plan;
    c.pill = Pill { text: l.pick("计划", "Plan").into(), tone: Tone::Amber };
    c.title = l.pick("计划写好了，等你定", "The plan is ready for your call").into();
    c.text = plan;
    c.facts.retain(|(label, _)| label == whence_label(l) || label == subagent_label(l));
    let revise = |a: &QuickAction| a.plan == Some(PlanAnswer::Revise);
    if let Some(a) = c.actions.iter().find(|a| revise(a)) {
        let mut reply = Reply::new(a.body.clone());
        reply.text = "note".into();
        c.reply = Some(reply.need(&["note"], l.pick("要改什么", "What to change")));
    }
    // An agent without an answer that gives the plan up just stops when it is sent back with nothing said.
    if c.actions.iter().any(|a| a.plan == Some(PlanAnswer::Drop)) {
        c.actions.retain(|a| !revise(a));
    }
    for a in c.actions.iter_mut().filter(|a| a.kind.is_some_and(|k| !k.allows())) {
        a.label = PlanAnswer::Drop.word(l).into();
        a.help = l.pick("不按这份计划做，这一轮到此为止", "Leaves the plan; this turn ends here").into();
        a.deny = true;
    }
    // The one way to go on is what is suggested; of several, which one is the person's own choice.
    let ways = c.actions.iter().filter(|a| !a.deny).count();
    for a in &mut c.actions {
        a.prominent = ways == 1 && !a.deny;
    }
    c.footnote = l.pick("同意之前，它不会动手。", "It starts nothing before you approve.").into();
}

/// The fields of a form's schema in name order: single and multiple choices (`oneOf`, `anyOf`,
/// `enum`), yes or no, a number, a line or a text; a field that only adds the person's own answer
/// to another (`customAnswer`, `<name>_custom`, `<name>_note`) goes with that one.
fn fields(schema: &Value, w: &Words) -> Vec<Field> {
    let props = schema["properties"].as_object().cloned().unwrap_or_default();
    let mut names: Vec<String> = props.keys().cloned().collect();
    names.sort();
    let required: Vec<String> = texts(&schema["required"]);
    let custom_of: Vec<(String, String)> =
        names.iter().filter_map(|k| custom_for(k, &props[k], &names).map(|base| (base, k.clone()))).collect();
    names
        .iter()
        .filter(|k| custom_for(k, &props[*k], &names).is_none())
        .map(|k| {
            let p = &props[k];
            let choices = choices(p);
            let kind = if !choices.is_empty() {
                if text(&p["type"]) == "array" { FieldKind::Multi } else { FieldKind::Choice }
            } else {
                match text(&p["type"]).as_str() {
                    "boolean" => FieldKind::Bool,
                    "number" | "integer" => FieldKind::Number,
                    _ if p["maxLength"].as_i64().is_some_and(|m| m <= 120) => FieldKind::Line,
                    _ => FieldKind::Text,
                }
            };
            let custom = custom_of.iter().find(|(base, _)| base == k).map(|(_, c)| {
                let desc = text(&props[c]["description"]);
                Custom {
                    key: c.clone(),
                    placeholder: if desc.is_empty() {
                        w.lang.pick("或者写下你自己的回答", "Or Enter Your Own Answer").into()
                    } else {
                        desc
                    },
                }
            });
            Field {
                key: k.clone(),
                title: if truthy(&p["title"]) { text(&p["title"]) } else { k.clone() },
                description: text(&p["description"]),
                required: required.contains(k),
                kind,
                choices,
                custom,
            }
        })
        .collect()
}

/// The field `k` adds the person's own answer to, if that is what it is.
fn custom_for(k: &str, p: &Value, names: &[String]) -> Option<String> {
    let custom = &p["_meta"]["jetbrains"]["air"]["customAnswer"];
    if truthy(custom) {
        let marked = text(&custom["questionId"]);
        if !marked.is_empty() {
            return Some(marked);
        }
        let codex = text(&p["_meta"]["codex"]["questionId"]);
        if !codex.is_empty() {
            return Some(codex);
        }
    }
    for suffix in ["_custom", "_note"] {
        if let Some(base) = k.strip_suffix(suffix)
            && names.iter().any(|n| n == base)
        {
            return Some(base.to_string());
        }
    }
    None
}

fn choices(p: &Value) -> Vec<Choice> {
    let mut items: Vec<Value> = list(&p["oneOf"]).to_vec();
    for alt in [&p["anyOf"], &p["items"]["anyOf"], &p["items"]["oneOf"]] {
        if items.is_empty() {
            items = list(alt).to_vec();
        }
    }
    if items.is_empty() {
        let en = if list(&p["enum"]).is_empty() { list(&p["items"]["enum"]) } else { list(&p["enum"]) };
        items = en.iter().map(|v| json!({ "const": v, "title": text(v) })).collect();
    }
    items
        .iter()
        .map(|o| {
            let title = if truthy(&o["title"]) { text(&o["title"]) } else { text(&o["const"]) };
            let parts: Vec<&str> = title.split(" — ").collect();
            let label = if truthy(&o["_meta"]["label"]) { text(&o["_meta"]["label"]) } else { parts[0].to_string() };
            let desc = if truthy(&o["description"]) {
                text(&o["description"])
            } else if truthy(&o["_meta"]["description"]) {
                text(&o["_meta"]["description"])
            } else {
                parts[1..].join(" — ")
            };
            Choice { value: o["const"].clone(), label, desc }
        })
        .collect()
}
