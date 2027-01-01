//! How a conversation shows what was done with the collaboration tools, as the clients are sent it:
//! one line for something done to work that is there already (`Act`), its words with the places in
//! them that open (`Span`). The view writes them for goal runs and chats (`janus_view::acts`), the
//! steward for its own conversation; what they say is written here once, so both read the same.
//! Cards are the view's (`docs/interfaces/20261230-collaboration_views.md`).

use crate::dispatch::{Merged, MergedBy};
use crate::record::LogOwner;
use crate::session::number;
use crate::session::withdrawal::Withdrawal;
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::text::{capitalized, clip, first_line, joined_zh, plain};
use janus_base::tr;
use serde::Serialize;

/// What a click on a place in a line opens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Open {
    /// A goal run or a chat.
    Record { id: String, owner: LogOwner },
    /// A subtask of the run whose page it is.
    Subtask { id: String },
    /// An issue on that run's list.
    Issue { id: String },
}

/// A piece of a line, in order; the clients put them together as they are.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Span {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<Open>,
}

impl Span {
    pub fn plain(text: impl Into<String>) -> Span {
        Span { text: text.into(), open: None }
    }

    pub fn open(text: impl Into<String>, open: Open) -> Span {
        Span { text: text.into(), open: Some(open) }
    }

    /// Record `id`, by its title.
    pub fn record(title: &str, id: &str, owner: LogOwner) -> Span {
        Span::open(title, Open::Record { id: id.into(), owner })
    }

    pub fn subtask(id: &str) -> Span {
        Span::open(id, Open::Subtask { id: id.into() })
    }

    pub fn issue(id: &str) -> Span {
        Span::open(id, Open::Issue { id: id.into() })
    }

    fn by_id(&self) -> bool {
        matches!(self.open, Some(Open::Subtask { .. } | Open::Issue { .. }))
    }
}

/// `template` with each `{}` in it one of `places`, in order. Only a name that opens keeps the quotation
/// marks around its `{}`: a subtask or an issue goes by its id, which in Chinese stands apart as a number
/// (`#4`) does, and what opens nothing is in plain words.
pub fn fill(template: &str, places: &[Span]) -> Vec<Span> {
    let mut out: Vec<Span> = vec![];
    let mut parts = template.split("{}");
    let mut before = parts.next().unwrap_or_default().to_string();
    let mut spans = vec![];
    for (after, place) in parts.zip(places) {
        let mut after = after.to_string();
        if (place.by_id() || place.open.is_none())
            && let (Some(b), Some(a)) = (before.strip_suffix(['「', '“']), after.strip_prefix(['」', '”']))
        {
            let (pad_before, pad_after) = (b.ends_with(is_han), a.starts_with(is_han));
            let apart = place.by_id() || place.text.starts_with('#') || number::of_subtask(&place.text);
            let (pad_before, pad_after) = (pad_before && apart, pad_after && apart);
            (before, after) = (
                format!("{b}{}", if pad_before { " " } else { "" }),
                format!("{}{a}", if pad_after { " " } else { "" }),
            );
        }
        spans.push((std::mem::replace(&mut before, after), place.clone()));
    }
    for (words, place) in spans {
        if !words.is_empty() {
            out.push(Span::plain(words));
        }
        out.push(place);
    }
    if !before.is_empty() {
        out.push(Span::plain(before));
    }
    out
}

fn is_han(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

/// The pieces as one text.
pub fn said(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

/// `places` one after another, as the language lists them.
pub fn listed(places: Vec<Span>, l: Lang) -> Vec<Span> {
    let mut out: Vec<Span> = vec![];
    for place in places {
        if !out.is_empty() {
            out.push(Span::plain(l.list_sep()));
        }
        out.push(place);
    }
    out
}

/// One line: something done to work, a question or an issue that is there already.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Act {
    /// The SF Symbol before it.
    pub icon: &'static str,
    pub spans: Vec<Span>,
    /// What was said with it, by whoever did it: its opening, on one line. The whole is in `body` when
    /// there is more.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub said: String,
    /// What came of it, after the line and set apart from it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tail: String,
    /// Its colour when it needs the person's eye; most have none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
    /// What the line opens to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<Body>,
}

/// What a line opens to.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Body {
    /// The whole of what was said, in Markdown.
    Text { text: String },
    /// What was changed: each side under its label.
    Change { parts: Vec<Labelled> },
    /// Work that goes on, each piece with its own Stop.
    Work { title: String, items: Vec<LeftWork> },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Labelled {
    pub label: String,
    pub text: String,
}

/// A piece of work still going on after what dispatched it was stopped.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftWork {
    pub id: String,
    pub owner: LogOwner,
    pub title: String,
    pub state: Pill,
    pub can_stop: bool,
    /// Who dispatched it, by name: they hear that it stopped.
    pub told: String,
}

/// What stopping a piece of work leaves of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterStop {
    /// Its turn is over, and it goes on when told to.
    GoesOn,
    /// It is over for good.
    Over,
    /// It goes back to what it had delivered.
    Delivered,
}

/// How much of what was said stands on the line.
const SAID: usize = 160;

impl Act {
    pub fn new(icon: &'static str, spans: Vec<Span>) -> Act {
        Act { icon, spans, said: String::new(), tail: String::new(), tone: None, body: None }
    }

    /// With what was said: its opening on the line, the whole a click away when there is more.
    pub fn saying(mut self, text: &str, l: Lang) -> Act {
        let whole = text.trim();
        if whole.is_empty() {
            return self;
        }
        self.spans.push(Span::plain(l.pick("：", ": ")));
        self.said = clip(&plain(&first_line(whole)), SAID);
        if self.said != whole {
            self.body = Some(Body::Text { text: whole.into() });
        }
        self
    }

    pub fn tail(mut self, tail: impl Into<String>) -> Act {
        self.tail = tail.into();
        self
    }

    pub fn tone(mut self, tone: Tone) -> Act {
        self.tone = Some(tone);
        self
    }

    pub fn body(mut self, body: Body) -> Act {
        self.body = Some(body);
        self
    }

    /// Something said to `work`: more to do, or work sent back.
    pub fn told(work: Span, text: &str, l: Lang) -> Act {
        Act::new("arrowshape.turn.up.right", fill(l.pick("告诉「{}」", "Told “{}”"), &[work])).saying(text, l)
    }

    /// The answer to what `work` asked; an approval's when it asked for one.
    pub fn answered(work: Span, approval: bool, text: &str, l: Lang) -> Act {
        let line = match approval {
            true => l.pick("答复「{}」的审批", "Decided the approval of “{}”"),
            false => l.pick("回答「{}」", "Answered “{}”"),
        };
        Act::new("arrowshape.turn.up.left", fill(line, &[work])).saying(text, l)
    }

    /// `issue` stays as it is, with why.
    pub fn declined(issue: Span, why: &str, l: Lang) -> Act {
        Act::new("hand.raised", fill(l.pick("「{}」不改", "Leaves “{}” as it is"), &[issue])).saying(why, l)
    }

    /// Loop `work` told to run now.
    pub fn woken(work: Span, l: Lang) -> Act {
        Act::new("play", fill(l.pick("让值班「{}」现在跑一次", "Had the Loop “{}” run now"), &[work]))
    }

    /// `work` stopped, with why when that was said.
    pub fn stopped(work: Span, then: AfterStop, reason: &str, l: Lang) -> Act {
        let (line, tail) = match then {
            AfterStop::GoesOn => (
                l.pick("停下「{}」这一轮", "Stopped this turn of “{}”"),
                l.pick("之后还能接着做", "It can go on later"),
            ),
            AfterStop::Over => (l.pick("结束「{}」", "Ended “{}”"), l.pick("不能再接着做", "It cannot go on")),
            AfterStop::Delivered => (
                l.pick("停下「{}」的返工", "Stopped the rework of “{}”"),
                l.pick("交付过的结果不变", "What it delivered stands"),
            ),
        };
        Act::new("stop.circle", fill(line, &[work])).saying(reason, l).tail(tail)
    }

    /// A stopped chat or Loop whose own dispatched work goes on.
    pub fn leaving(self, items: Vec<LeftWork>, l: Lang) -> Act {
        if items.is_empty() {
            return self;
        }
        let n = items.len();
        self.body(Body::Work {
            title: match (l, n) {
                (Lang::En, 1) => "1 job it handed out is still going; stop it separately".into(),
                _ => tr!(
                    l,
                    "它派出去的 {n} 件还在做，要停就逐件停",
                    "{n} jobs it handed out are still going; stop them one by one"
                ),
            },
            items,
        })
    }

    /// Questions taken back because the person had answered them in the conversation.
    pub fn settled(n: usize, why: Withdrawal, l: Lang) -> Act {
        let s = if n == 1 { "" } else { "s" };
        let line = tr!(l, "收回了 {n} 个提问", "Took back {n} question{s}");
        Act::new("arrow.uturn.backward", vec![Span::plain(line)]).tail(match why {
            Withdrawal::Replied => l.pick("你刚才在对话里答过了", "You answered in the conversation"),
            Withdrawal::TakenBack => "",
        })
    }

    /// Something that was not done, for the person to deal with.
    pub fn failed(line: String) -> Act {
        Act::new("exclamationmark.triangle", vec![Span::plain(line)]).tone(Tone::Amber)
    }
}

janus_base::wire_enum! {
    /// What is asked.
    pub enum AskedKind {
        Question = "question",
        Approval = "approval",
        /// A form to fill in, or a link to open.
        Form = "form",
    }
}

/// A question, an approval or a form as its card: who asks whom, what, and who settled it with what.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asked {
    /// Not served: a line says what it is by `kind` too, and its words tell which this is.
    #[serde(skip)]
    pub kind: AskedKind,
    /// The request it is (`RequestCard::key`): while `you`, that card has what the person answers with.
    pub key: String,
    /// What it is called where it is shown (`#4`); empty for one from before requests had numbers.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
    /// Who asks: a member's id in the record whose page it is, for the picture.
    pub by: String,
    /// 「方宁问负责人」.
    pub line: String,
    /// The work it is of, when that is another record: 「来自「登录页扫码」」.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub from: Vec<Span>,
    /// What is asked, as whoever asks wrote it. Empty for an approval whose `command` says it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// It is a plan, which `text` has whole; empty when the agent's reply right above it says it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub plan: bool,
    /// `text` is Markdown. An approval's is not: it names a step, a command or a path as it is written.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub markdown: bool,
    /// What an approval would run, to the letter.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub recommend: String,
    /// Why it is asked.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// How it came to the person when somebody else was asked first.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub came: String,
    pub state: Pill,
    /// Who settled it and with what: 「项目主控回答：用轮询」; empty while it is open.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub answer: String,
    /// What went with the answer, in the words of whoever gave it: drawn as it is written, like `answer`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// It waits for the person now.
    pub you: bool,
}

/// What was brought to a branch, as its card.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Brought {
    /// 「项目主控合并到了 main」, or 「Janus 提交到了 main」 for what was done in the folder itself.
    pub title: String,
    /// 「改了 14 个文件」; empty when nobody counted.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub files: String,
    /// The work it came from, when that is another record.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub work: Vec<Span>,
    /// Why it could go there.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// How it is taken back, and the command that does it when one does (`Merged::undo`).
    pub undo_line: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub undo: String,
}

impl Brought {
    /// `there`, brought by `who` (as the person knows them; the person themselves for
    /// `MergedBy::Person`), who is also asked to take it back. `in_folder`: the work changed the folder
    /// itself, and was committed there instead of merged.
    pub fn of(there: &Merged, who: &str, work: Vec<Span>, in_folder: bool, l: Lang) -> Brought {
        let branch = &there.branch;
        let who_did = if there.by.is_some() { who } else { "" };
        let title = match (l, in_folder) {
            (Lang::Zh, false) => joined_zh(&[who_did, "合并到了", branch]),
            (Lang::Zh, true) => joined_zh(&[who_did, "提交到了", branch]),
            (Lang::En, false) if who_did.is_empty() => format!("Merged into {branch}"),
            (Lang::En, true) if who_did.is_empty() => format!("Committed to {branch}"),
            (Lang::En, false) => format!("{} merged it into {branch}", capitalized(who_did)),
            (Lang::En, true) => format!("{} committed it to {branch}", capitalized(who_did)),
        };
        let files = match (there.files, l) {
            (None, _) => String::new(),
            (Some(1), Lang::En) => "1 file changed".into(),
            (Some(n), _) => tr!(l, "改了 {n} 个文件", "{n} files changed"),
        };
        let undo = there.undo().unwrap_or_default();
        let theirs = matches!(there.by, Some(MergedBy::Lead | MergedBy::Chat | MergedBy::Loop));
        let undo_line = match (theirs, undo.is_empty()) {
            (true, false) => l
                .pick(
                    &joined_zh(&["想撤回，对", who, "说一声，或者自己运行"]),
                    &format!("To take it back, tell {who}, or run"),
                )
                .to_string(),
            (true, true) => {
                l.pick(&joined_zh(&["想撤回，对", who, "说一声"]), &format!("To take it back, tell {who}")).to_string()
            }
            (false, false) => l.pick("想撤回，运行", "To take it back, run").into(),
            (false, true) => l
                .pick(
                    "中间夹着别的提交，要撤回得逐个挑出来",
                    "Other commits lie in between, so it can only be taken back commit by commit",
                )
                .into(),
        };
        Brought { title, files, work, why: there.why.clone(), undo_line, undo }
    }
}

/// Whom a piece of work goes to, as its card says it in one sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination<'a> {
    /// The hub of a project, who decides who does it.
    ProjectHub { project: &'a str },
    /// An Agent or a team the person named, in a project.
    Named { project: &'a str, who: &'a str, team: bool },
    /// A chat with an Agent, in no project.
    Temporary { who: &'a str },
    /// An Agent or a team, from where the project is known already: a chat's or a Loop's own work.
    Here { who: &'a str, team: bool },
}

impl Destination<'_> {
    pub fn text(&self, l: Lang) -> String {
        let named = |who: &str, team: bool| match (l, team) {
            (Lang::Zh, true) => format!("团队「{who}」"),
            (Lang::En, true) => format!("the team “{who}”"),
            (_, false) => who.to_string(),
        };
        match *self {
            Destination::ProjectHub { project } => {
                l.pick(&joined_zh(&["交给", project, "项目的主控"]), &format!("To {project}'s hub")).to_string()
            }
            Destination::Named { project, who, team } => {
                let who = named(who, team);
                l.pick(&joined_zh(&["在", project, "里交给", &who]), &format!("To {who}, in {project}")).to_string()
            }
            Destination::Temporary { who } => {
                l.pick(&joined_zh(&["和", who, "的临时对话"]), &format!("A temporary chat with {who}")).to_string()
            }
            Destination::Here { who, team } => {
                let who = named(who, team);
                l.pick(&joined_zh(&["派给", &who]), &format!("To {who}")).to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn work() -> Span {
        Span::record("登录页扫码", "r_82", LogOwner::Solo)
    }

    #[test]
    fn a_line_names_what_it_is_about_and_opens_to_all_that_was_said() {
        let short = Act::told(work(), "超时也要提示", Lang::Zh);
        assert_eq!(said(&short.spans) + &short.said, "告诉「登录页扫码」：超时也要提示");
        assert_eq!(short.body, None, "nothing more to open");
        assert_eq!(
            json!(short.spans[1]),
            json!({ "text": "登录页扫码", "open": { "kind": "record", "id": "r_82", "owner": "solo" } })
        );
        let long = Act::told(work(), "超时也要提示\n\n两种情况……", Lang::En);
        assert_eq!(said(&long.spans) + &long.said, "Told “登录页扫码”: 超时也要提示");
        assert_eq!(long.body, Some(Body::Text { text: "超时也要提示\n\n两种情况……".into() }));
    }

    #[test]
    fn stopping_says_whether_it_can_go_on() {
        let line = |then, reason: &str| {
            let act = Act::stopped(work(), then, reason, Lang::Zh);
            (said(&act.spans) + &act.said, act.tail)
        };
        assert_eq!(line(AfterStop::GoesOn, ""), ("停下「登录页扫码」这一轮".into(), "之后还能接着做".into()));
        assert_eq!(line(AfterStop::Over, "不做了"), ("结束「登录页扫码」：不做了".into(), "不能再接着做".into()));
        assert_eq!(line(AfterStop::Delivered, "").0, "停下「登录页扫码」的返工");
    }

    #[test]
    fn a_stopped_chat_lists_what_still_goes_on() {
        let left = LeftWork {
            id: "r_90".into(),
            owner: LogOwner::Run,
            title: "导出".into(),
            state: Pill { text: "干活中".into(), tone: Tone::Blue },
            can_stop: true,
            told: "项目主控".into(),
        };
        let act = Act::stopped(work(), AfterStop::GoesOn, "", Lang::Zh);
        assert_eq!(act.clone().leaving(vec![], Lang::Zh), act);
        let of = |n: usize, l| match act.clone().leaving(vec![left.clone(); n], l).body {
            Some(Body::Work { title, items }) => (title, items.len()),
            other => panic!("{other:?}"),
        };
        assert_eq!(of(1, Lang::Zh), ("它派出去的 1 件还在做，要停就逐件停".into(), 1));
        assert_eq!(of(1, Lang::En).0, "1 job it handed out is still going; stop it separately");
        assert_eq!(of(2, Lang::En).0, "2 jobs it handed out are still going; stop them one by one");
    }

    #[test]
    fn questions_taken_back_are_counted() {
        let line = |n, l| said(&Act::settled(n, Withdrawal::Replied, l).spans);
        assert_eq!([line(1, Lang::En), line(2, Lang::En)], ["Took back 1 question", "Took back 2 questions"]);
        assert_eq!(line(1, Lang::Zh), "收回了 1 个提问");
    }

    /// A subtask goes by its id, a piece of work by its title.
    #[test]
    fn an_id_stands_without_quotation_marks() {
        let line = |act: Act| said(&act.spans) + &act.said;
        let t1 = || Span::subtask("T1");
        assert_eq!(line(Act::told(t1(), "旧模板也要", Lang::Zh)), "告诉 T1：旧模板也要");
        assert_eq!(line(Act::told(t1(), "old ones too", Lang::En)), "Told T1: old ones too");
        assert_eq!(line(Act::answered(t1(), true, "允许", Lang::Zh)), "答复 T1 的审批：允许");
        assert_eq!(line(Act::declined(Span::issue("I4"), "保持这样", Lang::Zh)), "I4 不改：保持这样");
    }

    /// Where work goes is told apart at a glance, in both languages.
    #[test]
    fn a_card_says_whom_the_work_goes_to() {
        let say = |to: Destination<'_>| (to.text(Lang::Zh), to.text(Lang::En));
        let of = |zh: &str, en: &str| (zh.to_string(), en.to_string());
        assert_eq!(say(Destination::ProjectHub { project: "Janus" }), of("交给 Janus 项目的主控", "To Janus's hub"));
        assert_eq!(
            say(Destination::Named { project: "Janus", who: "Codex", team: false }),
            of("在 Janus 里交给 Codex", "To Codex, in Janus")
        );
        assert_eq!(
            say(Destination::Named { project: "官网", who: "产品研发队", team: true }),
            of("在官网里交给团队「产品研发队」", "To the team “产品研发队”, in 官网")
        );
        assert_eq!(
            say(Destination::Temporary { who: "Codex" }),
            of("和 Codex 的临时对话", "A temporary chat with Codex")
        );
        assert_eq!(say(Destination::Here { who: "Codex", team: false }), of("派给 Codex", "To Codex"));
    }

    /// A merge card says who, where to and how to take it back; without a command it says what to do.
    #[test]
    fn what_was_merged_says_who_and_how_to_take_it_back() {
        let there = Merged {
            branch: "main".into(),
            result: "a1b2c3d4".into(),
            files: Some(14),
            by: Some(MergedBy::Chat),
            ..Merged::default()
        };
        let card = Brought::of(&there, "项目主控", vec![], false, Lang::Zh);
        assert_eq!((card.title.as_str(), card.files.as_str()), ("项目主控合并到了 main", "改了 14 个文件"));
        assert_eq!(
            (card.undo_line.as_str(), card.undo.as_str()),
            ("想撤回，对项目主控说一声，或者自己运行", "git revert a1b2c3d4")
        );
        let by_lead = |in_folder| Brought::of(&there, "the lead", vec![], in_folder, Lang::En).title;
        assert_eq!([by_lead(false), by_lead(true)], ["The lead merged it into main", "The lead committed it to main"]);
        let mixed = Merged { mixed: true, by: None, files: None, ..there };
        let card = Brought::of(&mixed, "", vec![], false, Lang::En);
        assert_eq!((card.title.as_str(), card.files.as_str(), card.undo.as_str()), ("Merged into main", "", ""));
        assert!(card.undo_line.starts_with("Other commits lie in between"), "{}", card.undo_line);
    }
}
