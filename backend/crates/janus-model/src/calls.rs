//! What a call of a collaboration tool is to whoever reads the conversation: what it was for (`Purpose`),
//! whether one that was refused was put right (`left_undone`), and what is said of it and counted. The
//! view reads the calls of goal runs and chats off their logs (`janus_view::acts`), the steward keeps
//! those of its own replies; what is judged and said is written here once, so both read the same.

use crate::session::number;
use crate::shown::{Act, Span, fill, said};
use crate::tools::CallEnd;
use janus_base::lang::Lang;
use janus_base::text::{clip, first_line, plain};
use janus_base::tr;
use serde_json::Value;

/// What a call was for. Tools of an earlier Janus are here for the calls on record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    HandOut,
    /// Says something to work that is there, or answers what it asked.
    Say,
    Stop,
    Ask,
    Amend,
    /// Adds an issue, or says why one stays.
    Issues,
    Settle,
    Submit,
    Post,
    Report,
    Merge,
    Look,
    LookIssues,
    Wait,
    Publish,
    Other,
}

impl Purpose {
    /// That of a call of the `janus` tool `call`.
    pub fn of(call: &str, args: &Value) -> Purpose {
        let given = |k: &str| args[k].as_array().is_some_and(|a| !a.is_empty());
        match call {
            "orchestrate" => Purpose::HandOut,
            "dispatch" if text(&args["id"]).is_empty() => Purpose::HandOut,
            "dispatch" | "send" | "reply" | "retry" => Purpose::Say,
            "stop" | "cancel" => Purpose::Stop,
            "ask" | "ask_user" => Purpose::Ask,
            "amend" => Purpose::Amend,
            "issues" if given("raise") || given("decline") => Purpose::Issues,
            "issues" => Purpose::LookIssues,
            "settle_questions" => Purpose::Settle,
            "submit" => Purpose::Submit,
            "board_post" => Purpose::Post,
            "report_issues" => Purpose::Report,
            "merge" => Purpose::Merge,
            "status" | "board" | "dispatched" => Purpose::Look,
            "wait" => Purpose::Wait,
            "publish_artifact" => Purpose::Publish,
            _ => Purpose::Other,
        }
    }

    /// It did something, for the person to know of.
    pub fn acts(self) -> bool {
        !matches!(self, Purpose::Look | Purpose::LookIssues | Purpose::Wait | Purpose::Publish | Purpose::Other)
    }

    /// It only waited for others, or looked at how things stand.
    pub fn quiet(self) -> bool {
        matches!(self, Purpose::Look | Purpose::LookIssues | Purpose::Wait)
    }

    /// Once done it stays so: refused after it went through, it left nothing undone.
    fn stays_done(self) -> bool {
        matches!(self, Purpose::Stop | Purpose::Settle)
    }

    /// It sets work going: told something, or handed out again, what had stopped goes on.
    fn sets_going(self) -> bool {
        matches!(self, Purpose::Say | Purpose::HandOut)
    }

    /// Its SF Symbol.
    pub fn icon(self) -> &'static str {
        match self {
            Purpose::HandOut => "arrow.up.right",
            Purpose::Say => "arrowshape.turn.up.right",
            Purpose::Stop => "stop.circle",
            Purpose::Ask => "questionmark.bubble",
            Purpose::Amend => "pencil",
            Purpose::Issues | Purpose::LookIssues | Purpose::Report => "exclamationmark.bubble",
            Purpose::Settle => "arrow.uturn.backward",
            Purpose::Submit => "tray.and.arrow.up",
            Purpose::Post => "text.bubble",
            Purpose::Merge => "arrow.triangle.merge",
            Purpose::Look => "eye",
            Purpose::Wait => "hourglass",
            Purpose::Publish => "doc.richtext",
            Purpose::Other => "sparkle",
        }
    }

    /// What a call with `args` is about, as `not_done` and `looked` take it: the title it gives the work it
    /// hands out, else the work it names (`target`).
    pub fn about(self, args: &Value) -> String {
        if self == Purpose::HandOut { title(args) } else { target(args) }
    }

    /// Each thing a call with `args` is to be done to, to tell whether another call does the same: the work it
    /// names or hands out, the question it asks. None of what a turn has one of, as its result.
    pub fn things(self, args: &Value) -> Vec<String> {
        let each = |list: &str, keys: &[&str]| -> Vec<String> {
            let mut all = vec![];
            for x in args[list].as_array().into_iter().flatten() {
                all.extend(keys.iter().map(|k| text(&x[*k])).chain([text(x)]).find(|t| !t.is_empty()));
            }
            all.into_iter().map(|t| t.trim().to_string()).collect()
        };
        let things = match self {
            Purpose::HandOut => [each("subtasks", &["id", "title"]), each("redo", &["id"]), vec![title(args)]].concat(),
            Purpose::Issues => [each("raise", &["what"]), each("decline", &["issue"])].concat(),
            Purpose::Settle => each("keys", &[]),
            Purpose::Ask => vec![text(&args["question"]).trim().to_string()],
            _ => vec![target(args)],
        };
        things.into_iter().filter(|t| !t.is_empty()).collect()
    }

    /// What a call with `args` says to whom it is about: its words, or why it stops the work. They tell which
    /// it was where the work it names is none there is (`undone`).
    pub fn words(self, args: &Value) -> String {
        let keys: &[&str] = match self {
            Purpose::Say => &["text", "goal", "description"],
            Purpose::Stop => &["reason"],
            Purpose::Amend => &["text"],
            _ => &[],
        };
        keys.iter().map(|k| text(&args[*k])).find(|t| !t.trim().is_empty()).unwrap_or_default().into()
    }

    /// The line for a call that was refused and left undone: `not_done`, and with work nobody knows what it
    /// was to say (`Purpose::words`).
    pub fn undone(self, about: &str, words: &str, work: Option<Span>, l: Lang) -> Act {
        let unknown = work.is_none();
        let act = Act::failed(self.not_done(about, work, l));
        if unknown { act.saying(words, l) } else { act }
    }

    /// What a call that was refused, or cut off, left undone. `about` is its own (`Purpose::about`), and
    /// `work` how the work that names is called; none when there is no such work.
    pub fn not_done(self, about: &str, work: Option<Span>, l: Lang) -> String {
        let unknown = work.is_none();
        let work = work.unwrap_or_else(|| match about {
            _ if number::of(about).is_some() => numbered(about, l),
            _ if number::of_subtask(about) => Span::plain(about),
            _ if in_words(about) => Span::plain(tr!(l, "「{}」", "“{}”", clip(&plain(&first_line(about)), TITLE))),
            _ => that_work(l),
        });
        let of = |zh: &str, en: &str| said(&fill(l.pick(zh, en), std::slice::from_ref(&work)));
        let plain = |zh: &str, en: &str| l.pick(zh, en).to_string();
        match self {
            Purpose::HandOut if about.is_empty() => plain("有活没有派出", "Some work was not handed out"),
            Purpose::HandOut => tr!(l, "没有派出「{about}」", "Did not hand out “{about}”"),
            Purpose::Say if number::of(about).is_some() => of("没有回答「{}」", "Did not answer “{}”"),
            Purpose::Say if unknown => plain("话没有带到", "The message did not get through"),
            Purpose::Say => of("没有告诉「{}」", "Did not tell “{}”"),
            Purpose::Stop => of("没有停下「{}」", "Did not stop “{}”"),
            Purpose::Ask => plain("没有问出去", "Did not get to ask"),
            Purpose::Amend => of("没有改「{}」的结论", "Did not revise “{}”"),
            Purpose::Issues => plain("没有记下问题", "Did not record the issues"),
            Purpose::Settle => plain("没有收回提问", "Did not take back the questions"),
            Purpose::Submit => plain("没有交出结果", "Did not hand in the result"),
            Purpose::Post => plain("没有写下进展", "Did not post"),
            Purpose::Report => plain("没有交出挑错的结论", "Did not hand in what it found"),
            Purpose::Merge => plain("没有合并", "Did not merge"),
            Purpose::Look | Purpose::LookIssues | Purpose::Wait | Purpose::Publish | Purpose::Other => {
                plain("有一步没做成", "A step did not go through")
            }
        }
    }
}

/// A look at how things stand, once done: at `work`, or at everything.
pub fn looked(work: Option<Span>, l: Lang) -> Vec<Span> {
    match work {
        None => vec![Span::plain(l.pick("看进展", "Checked progress"))],
        Some(work) => fill(l.pick("看「{}」", "Looked at “{}”"), &[work]),
    }
}

/// Whether `about`, given where an id goes and no id there is, is words, as a title: an id says nothing to
/// whoever reads it.
fn in_words(about: &str) -> bool {
    about.contains(|c: char| !c.is_ascii() || c.is_whitespace())
}

/// How work nobody can name any more is called.
pub fn that_work(l: Lang) -> Span {
    Span::plain(l.pick("那件活", "that work"))
}

/// How a call that names `about`, which is none of the work there is, puts it: by the number of what was
/// asked, `#4`, else as `that_work`.
pub fn numbered(about: &str, l: Lang) -> Span {
    number::of(about).map_or_else(|| that_work(l), |n| Span::plain(number::named(n)))
}

/// Whom a call is about: `to` or `id`, or the subtask an earlier Janus's tools named.
pub fn target(args: &Value) -> String {
    let named = ["to", "id", "subtask"].into_iter().map(|k| text(&args[k])).find(|v| !v.is_empty());
    named.or_else(|| args["subtasks"][0].as_str()).unwrap_or_default().trim().to_string()
}

/// The title a call that hands work out gives it; empty when it hands out several pieces.
pub fn title(args: &Value) -> String {
    if args["subtasks"].as_array().is_some_and(|s| !s.is_empty()) {
        return String::new();
    }
    let title = if text(&args["title"]).is_empty() { text(&args["goal"]) } else { text(&args["title"]) };
    if title.trim().is_empty() { String::new() } else { clip(&plain(&first_line(title)), TITLE) }
}

/// How much of a title is said.
const TITLE: usize = 160;

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

/// One call of a turn that acts (`Purpose::acts`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Acting {
    pub purpose: Purpose,
    /// Each thing it is to be done to (`Purpose::things`).
    pub things: Vec<String>,
    /// What it says (`Purpose::words`), where what it names is nothing there is: a wrong id or number, so
    /// only the words tell which was meant. Of one that names something, empty.
    pub meant: String,
    pub words: String,
    /// How it ended; none while it goes on.
    pub end: Option<CallEnd>,
}

impl Acting {
    /// A call that says `words` about `things`; `known` when what it names is there.
    pub fn new(purpose: Purpose, things: Vec<String>, words: String, known: bool, end: Option<CallEnd>) -> Acting {
        let meant = if known { String::new() } else { words.clone() };
        Acting { purpose, things, meant, words, end }
    }

    /// Whether `later`, of the same purpose, does what this one was to do to `thing`: to the same, or, where
    /// that is nothing there is, by the same words for another. The same words for another that are both there
    /// are two things to do.
    fn again(&self, thing: &str, later: &Acting) -> bool {
        later.things.iter().any(|t| t == thing) || !self.meant.is_empty() && later.words == self.meant
    }
}

/// Of a turn's calls that act, in their order, those refused and left undone, by their places, once the
/// turn goes on no more. A refusal is put right once all it was to do went through after it, and refused
/// again, the last one says it. Where it cannot be told whether a later one does the same, it is said. What
/// was so already when it was refused (`Purpose::stays_done`) is not left undone either, unless something
/// in between set the work going again (`Purpose::sets_going`).
pub fn left_undone(calls: &[Acting]) -> Vec<usize> {
    let settled = |i: usize| {
        let call = &calls[i];
        let later: Vec<&Acting> = calls[i + 1..]
            .iter()
            .filter(|c| c.purpose == call.purpose && matches!(c.end, Some(CallEnd::Completed | CallEnd::Failed)))
            .collect();
        // One that named nothing is made again with what it left out.
        if call.things.is_empty() {
            return !later.is_empty();
        }
        let done = |c: &Acting| c.end == Some(CallEnd::Completed);
        let so_already = |thing: &str| {
            let about = |c: &&Acting| done(c) && c.things.iter().any(|t| t == thing);
            let tells = |c: &&Acting| c.purpose == call.purpose || c.purpose.sets_going();
            let last = calls[..i].iter().rev().filter(about).find(tells);
            call.purpose.stays_done() && last.is_some_and(|c| c.purpose == call.purpose)
        };
        call.things.iter().all(|thing| so_already(thing) || later.iter().any(|c| call.again(thing, c)))
    };
    (0..calls.len()).filter(|&i| calls[i].end == Some(CallEnd::Failed) && !settled(i)).collect()
}

/// Something a turn's line counts: what comes before the number, and after it.
#[derive(Clone, Copy, Debug)]
pub struct Counted {
    pub zh: [&'static str; 2],
    /// The second takes an `s` for more than one.
    pub en: [&'static str; 2],
}

impl Counted {
    /// How things stand looked at.
    pub const LOOKED: Counted = Counted { zh: ["看进展", "次"], en: ["Checked progress ", "time"] };
    /// Calls that were refused, and put right after.
    pub const REFUSED: Counted = Counted { zh: ["退回", "次"], en: ["Turned back ", "time"] };

    /// `看进展 2 次`, `Checked progress 2 times`; none for nothing.
    pub fn text(&self, n: usize, l: Lang) -> Option<String> {
        let s = if n == 1 { "" } else { "s" };
        let ([zh, of], [en, times]) = (self.zh, self.en);
        (n > 0).then(|| tr!(l, "{zh} {n} {of}", "{en}{n} {times}{s}"))
    }
}

/// What a turn's line counts, as one line.
pub fn counted(parts: impl IntoIterator<Item = Option<String>>) -> String {
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::LogOwner;
    use serde_json::json;

    /// A call that names what is there, but for `gone`, `T9` and #9.
    fn call(tool: &str, args: Value, end: CallEnd) -> Acting {
        let purpose = Purpose::of(tool, &args);
        let known = !["gone", "T9", "#9"].contains(&target(&args).as_str());
        Acting::new(purpose, purpose.things(&args), purpose.words(&args), known, Some(end))
    }

    /// What was refused is left undone unless the same was done after it; refused again and again, it is
    /// said once.
    #[test]
    fn a_refusal_put_right_is_not_left_undone() {
        use CallEnd::{Cancelled, Completed, Failed};
        let send = |to: &str, end| call("send", json!({ "to": to, "text": "周五要用" }), end);
        let stop = |id: &str, end| call("stop", json!({ "id": id }), end);
        assert_eq!(left_undone(&[send("a", Failed), send("a", Completed)]), [0; 0]);
        assert_eq!(left_undone(&[send("a", Completed), send("a", Failed)]), [1], "it went through before");
        assert_eq!(left_undone(&[send("a", Failed), stop("a", Completed)]), [0], "something else did");
        assert_eq!(left_undone(&[stop("a", Failed), stop("b", Failed), stop("a", Failed)]), [1, 2]);
        assert_eq!(left_undone(&[stop("a", Failed), stop("a", Cancelled)]), [0]);
        assert_eq!(left_undone(&[]), [0; 0]);
    }

    /// Stopped already, being refused to stop it again left nothing undone; told something or handed out again
    /// since, it did.
    #[test]
    fn what_was_so_already_is_not_left_undone() {
        use CallEnd::{Cancelled, Completed, Failed};
        let send = |to: &str, end| call("send", json!({ "to": to, "text": "接着做" }), end);
        let stop = |id: &str, end| call("stop", json!({ "id": id }), end);
        assert_eq!(left_undone(&[stop("a", Completed), stop("a", Failed)]), [0; 0]);
        assert_eq!(left_undone(&[stop("a", Completed), stop("a", Failed), stop("a", Failed)]), [0; 0]);
        assert_eq!(left_undone(&[stop("a", Completed), send("a", Completed), stop("a", Failed)]), [2], "it went on");
        assert_eq!(left_undone(&[stop("a", Completed), send("a", Failed), stop("a", Failed)]), [1]);
        let redo = |id: &str, end| {
            let again = json!({ "id": id, "session": "new", "note": "重新做" });
            call("orchestrate", json!({ "redo": [again] }), end)
        };
        assert_eq!(left_undone(&[stop("a", Completed), redo("a", Completed), stop("a", Failed)]), [2], "handed out");
        assert_eq!(left_undone(&[stop("a", Completed), redo("a", Failed), stop("a", Failed)]), [1]);
        assert_eq!(left_undone(&[stop("a", Completed), redo("b", Completed), stop("a", Failed)]), [0; 0]);
        assert_eq!(
            left_undone(&[stop("a", Completed), redo("a", Completed), stop("a", Completed), stop("a", Failed)]),
            [0; 0]
        );
        assert_eq!(left_undone(&[stop("b", Completed), stop("a", Failed)]), [1], "another");
        assert_eq!(left_undone(&[stop("a", Cancelled), stop("a", Failed)]), [1], "cut off, it may not have stopped");
    }

    /// Done to another, it does not hide what was not done to the first, also in the same words; a wrong id
    /// or number made right does, told by the words. Where neither tells, it is said.
    #[test]
    fn what_went_through_for_another_hides_no_refusal() {
        use CallEnd::{Completed, Failed};
        let undone = |tool: &str, was: Value, then: Value| {
            left_undone(&[call(tool, was, Failed), call(tool, then, Completed)]).len()
        };
        let said = |to: &str, text: &str| json!({ "to": to, "text": text });
        assert_eq!(undone("send", said("a", "周五要用"), said("b", "周五要用")), 1, "two to tell the same");
        assert_eq!(undone("send", said("gone", "周五要用"), said("b", "周五要用")), 0, "a wrong id");
        assert_eq!(undone("send", said("#9", "可以"), said("#4", "可以")), 0, "a wrong number");
        assert_eq!(undone("send", said("gone", "周五要用"), said("b", "别的")), 1);
        let stop = |id: &str, why: &str| json!({ "id": id, "reason": why });
        assert_eq!(undone("stop", stop("a", "先不做"), stop("b", "先不做")), 1);
        assert_eq!(undone("stop", stop("gone", "先不做"), stop("b", "先不做")), 0);
        assert_eq!(undone("stop", stop("gone", ""), stop("b", "")), 1, "nothing tells which was meant");
        assert_eq!(undone("stop", json!({}), stop("b", "")), 0, "it left out which");
        let amend = |id: &str, text: &str| json!({ "subtask": id, "text": text });
        assert_eq!(undone("amend", amend("T1", "x"), amend("T2", "y")), 1);
        assert_eq!(undone("amend", amend("T9", "x"), amend("T2", "x")), 0);
        let out = |to: &str, goal: &str| json!({ "to": to, "goal": goal });
        assert_eq!(undone("dispatch", out("Codex", "改导出\n带表头"), out("Codex", "改首页")), 1);
        assert_eq!(undone("dispatch", out("没有的", "改导出\n带表头"), out("Codex", "改导出")), 0);
        let ask = |q: &str| json!({ "question": q });
        assert_eq!(
            [undone("ask", ask("几次？"), ask("要表头吗？")), undone("ask", ask("几次？"), ask("几次？"))],
            [1, 0]
        );
        let raise = |what: &str| json!({ "raise": [{ "what": what, "basis": "grep" }] });
        assert_eq!(
            [undone("issues", raise("漏了"), raise("错了")), undone("issues", raise("漏了"), raise("漏了"))],
            [1, 0]
        );
        let keys = |k: &str| json!({ "keys": [k] });
        assert_eq!(
            [undone("settle_questions", keys("#4"), keys("#5")), undone("settle_questions", keys("#4"), keys("#4"))],
            [1, 0]
        );
    }

    /// Several in one call are put right when each is, in one call after or in several.
    #[test]
    fn all_of_what_was_refused_together_is_to_be_done() {
        use CallEnd::{Completed, Failed};
        let plan = |ids: &[&str], end| {
            let subtasks: Vec<Value> = ids.iter().map(|id| json!({ "id": id, "title": "写测试" })).collect();
            call("orchestrate", json!({ "subtasks": subtasks }), end)
        };
        assert_eq!(left_undone(&[plan(&["T1", "T2"], Failed), plan(&["T1"], Completed)]), [0]);
        assert_eq!(
            left_undone(&[plan(&["T1", "T2"], Failed), plan(&["T1"], Completed), plan(&["T2"], Completed)]),
            [0; 0]
        );
        // What a turn has one of, as what a critic found, is the same however it is worded.
        let found = |what: &str, end| call("report_issues", json!({ "found": [{ "what": what }], "earlier": [] }), end);
        assert_eq!(left_undone(&[found("漏了", Failed), found("漏了表头", Failed)]), [1], "said once");
        assert_eq!(left_undone(&[found("漏了", Failed), found("漏了表头", Completed)]), [0; 0]);
    }

    #[test]
    fn what_was_not_done_names_the_work() {
        let of = |tool: &str, args: Value, l: Lang| {
            let c = call(tool, args.clone(), CallEnd::Failed);
            c.purpose.not_done(&c.purpose.about(&args), Some(Span::record("登录页扫码", "r1", LogOwner::Solo)), l)
        };
        let goal = json!({ "goal": "## 改导出\n带表头" });
        assert_eq!(of("dispatch", goal.clone(), Lang::Zh), "没有派出「改导出」");
        assert_eq!(of("dispatch", goal, Lang::En), "Did not hand out “改导出”");
        assert_eq!(of("dispatch", json!({ "project": "官网" }), Lang::Zh), "有活没有派出", "no goal");
        assert_eq!(of("send", json!({ "to": "r1" }), Lang::Zh), "没有告诉「登录页扫码」");
        assert_eq!(of("send", json!({ "to": "#4" }), Lang::En), "Did not answer “登录页扫码”");
        assert_eq!(of("stop", json!({ "id": "r1" }), Lang::Zh), "没有停下「登录页扫码」");
        let long = of("dispatch", json!({ "goal": "长".repeat(5000) }), Lang::Zh);
        assert!(long.chars().count() < 200, "{long}");
    }

    /// Where the work it names is none there is, a line still tells which it was: by the number, by what was
    /// to be said, or by what was written for the work.
    #[test]
    fn what_was_not_done_to_no_work_there_is_still_tells_which() {
        let of = |tool: &str, args: Value, l: Lang| {
            let c = call(tool, args.clone(), CallEnd::Failed);
            let act = c.purpose.undone(&c.purpose.about(&args), &c.words, None, l);
            (said(&act.spans) + &act.said, act.body.is_some())
        };
        let zh = |tool: &str, args: Value| of(tool, args, Lang::Zh);
        let line = |s: &str| (s.to_string(), false);
        assert_eq!(zh("send", json!({ "to": "#88", "text": "可以" })), line("没有回答 #88：可以"));
        assert_eq!(zh("send", json!({ "to": "＃88" })), line("没有回答 #88"));
        assert_eq!(zh("send", json!({ "to": "r9", "text": "今天能给吗？" })), line("话没有带到：今天能给吗？"));
        let long = json!({ "to": "r9", "text": "今天能给吗？\n客户在等" });
        assert_eq!(zh("send", long), ("话没有带到：今天能给吗？".into(), true), "the rest a click away");
        assert_eq!(zh("stop", json!({ "id": "旧的导出" })), line("没有停下「旧的导出」"));
        // An id Janus keeps a record by means nothing to them; a number they see does.
        assert_eq!(zh("stop", json!({ "id": "rmyb70sax", "reason": "先不做" })), line("没有停下那件活：先不做"));
        assert_eq!(zh("stop", json!({ "id": "r_no" })), line("没有停下那件活"));
        assert_eq!(zh("stop", json!({ "id": "T9" })), line("没有停下 T9"));
        assert_eq!(zh("stop", json!({ "id": "#9" })), line("没有停下 #9"));
        assert_eq!(zh("amend", json!({ "subtask": "C12", "text": "写错了" })), line("没有改 C12 的结论：写错了"));
        assert_eq!(zh("amend", json!({ "subtask": "wmyb27bg6" })), line("没有改那件活的结论"));
        assert_eq!(of("stop", json!({ "id": "r_no" }), Lang::En), line("Did not stop that work"));
        assert_eq!(zh("stop", json!({})), line("没有停下那件活"), "it named nothing");
        let en = of("send", json!({ "to": "#88", "text": "Yes" }), Lang::En);
        assert_eq!(en, line("Did not answer #88: Yes"));
        assert_eq!(
            of("send", json!({ "to": "r9", "text": "Today?" }), Lang::En),
            line("The message did not get through: Today?")
        );
        // Known, its name says it.
        let known = Purpose::Say.undone("r1", "可以", Some(Span::plain("导出")), Lang::Zh);
        assert!(known.said.is_empty());
    }

    #[test]
    fn a_turns_line_counts_only_what_happened() {
        let line = |looked, refused, l| counted([Counted::LOOKED.text(looked, l), Counted::REFUSED.text(refused, l)]);
        assert_eq!(line(2, 1, Lang::Zh), "看进展 2 次 · 退回 1 次");
        assert_eq!(line(1, 2, Lang::En), "Checked progress 1 time · Turned back 2 times");
        assert_eq!(line(0, 0, Lang::Zh), "");
        assert_eq!(said(&looked(None, Lang::En)), "Checked progress");
        assert_eq!(said(&looked(Some(Span::record("导出", "r1", LogOwner::Run)), Lang::Zh)), "看「导出」");
    }
}
