//! What `status` shows, and how a subtask is being done: what its assignee said, thought and called, read from the run's events and bounded in
//! length, and one entry of it in full. Facts only: what they mean is the reader's to judge.

use crate::Runs;
use crate::board::tools::no_subtask;
use crate::lead::member_lines;
use crate::orchestrator::*;
use janus_base::lang::Lang;
use janus_base::numbered;
use janus_base::text::{clip, duration, one_line, span, tail};
use janus_base::tr;
use janus_base::util::now_ms;
use janus_kernel::records::RecordsDb;
use janus_model::quote::quoted;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::status::SubtaskStatus;
use janus_model::tools::common::{StatusArgs, read};
use janus_model::tools::{CallEnd, janus_echo};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// How many characters of entries `status` lists with a subtask's state, and before and after one it opens.
const OUTLINE: usize = 8000;
const BEFORE: usize = 6000;
const AFTER: usize = 3000;
/// The most entries of one listing.
const ENTRIES: usize = 80;
/// How much of the latest thought a listing shows, and of an earlier one.
const THOUGHT: usize = 1000;
const THOUGHT_LINE: usize = 80;
/// How much of a call's input a listing shows, and of a message to the assignee.
const CALL_LINE: usize = 160;
const TOLD_LINE: usize = 300;
/// How much of a call's input and output one entry shows.
const INPUT: usize = 4000;
const OUTPUT: usize = 8000;

/// The events a subtask's activity is read from.
const KINDS: [EventKind; 9] = [
    EventKind::AttemptStarted,
    EventKind::MemberMessage,
    EventKind::MemberThought,
    EventKind::ToolCall,
    EventKind::ToolStarted,
    EventKind::ToolCompleted,
    EventKind::UserMessage,
    EventKind::MessageRouted,
    EventKind::MessageRetracted,
];

impl Runs {
    /// What `status` answers the lead (`me` none) and the collaborator on subtask `me`: without `id` the team, all
    /// subtasks and where the result is; with it that subtask, what came of it and how it is being done; with `entry`
    /// one entry of that in full, and those around it. It only looks: what `wait` has for the lead stays there.
    // @project-doc docs/domains/20261223-runs.md#tools
    pub fn board_status(&self, run: &Run, me: Option<&str>, args: &Value) -> Result<String, String> {
        let lang = run.hub.lang;
        let StatusArgs { id, entry } = read(args, lang)?;
        // Some models fill in every argument: what is empty asks for nothing.
        let id = id.as_deref().map(str::trim).filter(|id| !id.is_empty());
        let entry = entry.filter(|n| *n != 0);
        let Some(id) = id else {
            if entry.is_some() {
                return Err(tr!(
                    lang,
                    "entry 要和 id 一起写：写明是哪个子任务的",
                    "entry goes with id: say whose conversation it is in"
                ));
            }
            let subtasks = self.board_subtasks(run, me)?;
            if me.is_some() {
                return Ok(subtasks);
            }
            let team = member_lines(run);
            let mut said = tr!(lang, "协作者：\n{team}\n\n{subtasks}", "Collaborators:\n{team}\n\n{subtasks}");
            if let Some(result) = self.where_result_is(run) {
                said.push_str(&tr!(lang, "\n\n结果：\n{result}", "\n\nThe result:\n{result}"));
            }
            return Ok(said);
        };
        let (critique, running) = {
            let st = run.hub.st.lock().unwrap();
            let Some(t) = st.subtasks.iter().find(|t| t.def.id == id) else { return Err(no_subtask(lang, id)) };
            (t.def.critique.is_some(), t.status() == SubtaskStatus::Running)
        };
        // A critique judges on its own; what it found is on the board once it hands it in.
        if critique {
            return match entry {
                None => self.subtask_detail(run, id),
                Some(_) => Err(tr!(
                    lang,
                    "{id} 是挑错，它的过程不给别人看。它发现的问题，只写 id 就能看到。",
                    "{id} is a critique, whose conversation is not shown to others. Give id alone to see the issues it found."
                )),
            };
        }
        let events = self.k.db.events_of_kinds(&run.hub.id, &KINDS).map_err(|e| format!("{e:#}"))?;
        let entries = entries(&events, id, running);
        let page = Page { subtask: id, entries: &entries, name: &|m| run.hub.member_name(m), now: now_ms(), lang };
        match entry {
            Some(n) => page.entry(n),
            None => Ok(format!("{}\n\n{}", self.subtask_detail(run, id)?, page.outline())),
        }
    }
}

/// One thing the assignee of a subtask did, or was told.
struct Entry<'a> {
    e: &'a Event,
    /// Where its call started, once it came back: a reader who saw it running asks for it by that.
    began: Option<i64>,
    /// The attempt it belongs to and whose that was; 0 before the first.
    attempt: i64,
    member: &'a str,
    /// A call that has not come back and still may.
    running: bool,
}

/// The activity of `subtask` in `events`, a run's in order; `running` says it is at work now. A
/// call that came back stands where it ended, and its start is gone. An agent's own report of a call
/// to Janus's tools is left out: Janus's record of it is there.
fn entries<'a>(events: &'a [Event], subtask: &str, running: bool) -> Vec<Entry<'a>> {
    let data = |e: &'a Event| e.data.as_ref().unwrap_or(&Value::Null);
    let taken = janus_session::history::taken_back(events);
    // A message to the member, not to a subtask, belongs to the one it was routed to.
    let routed: HashSet<&str> = events
        .iter()
        .filter(|e| e.kind() == EventKind::MessageRouted && e.subtask.as_deref() == Some(subtask))
        .filter_map(|e| data(e)["id"].as_str())
        .collect();
    let mut out: Vec<Entry<'a>> = vec![];
    // The calls still out, by whether the agent or Janus reports them and their id there.
    let mut open: HashMap<(bool, &str), i64> = HashMap::new();
    let mut members: HashMap<i64, &str> = HashMap::new();
    let mut current = 0;
    for e in events {
        let (kind, d) = (e.kind(), data(e));
        let mine = e.subtask.as_deref() == Some(subtask);
        let told = kind == EventKind::UserMessage;
        if !mine && !(told && d["id"].as_str().is_some_and(|id| routed.contains(id))) {
            continue;
        }
        let mut began = None;
        let by_agent = kind == EventKind::ToolCall || d["live"] == true;
        let call = (by_agent, d["callId"].as_str().unwrap_or(""));
        match kind {
            EventKind::AttemptStarted => {
                current = e.attempt.unwrap_or(current);
                members.insert(current, e.to.as_deref().unwrap_or(""));
                open.clear();
                continue;
            }
            EventKind::UserMessage if d["id"].as_str().is_some_and(|id| taken.contains(id)) => continue,
            EventKind::ToolStarted if janus_echo(d) => continue,
            EventKind::ToolStarted => {
                open.insert(call, e.seq);
            }
            EventKind::ToolCall | EventKind::ToolCompleted => {
                began = open.remove(&call);
                if let Some(at) = began.and_then(|n| out.iter().rposition(|x| x.e.seq == n)) {
                    out.remove(at);
                }
                // Some agents name the server only once the call is done: its start is gone by now.
                if janus_echo(d) {
                    continue;
                }
            }
            EventKind::MemberMessage | EventKind::MemberThought | EventKind::UserMessage => {}
            _ => continue,
        }
        let attempt = e.attempt.unwrap_or(current);
        let member = members.get(&attempt).copied().unwrap_or("");
        out.push(Entry { e, began, attempt, member, running: false });
    }
    if running {
        let open: HashSet<i64> = open.into_values().collect();
        out.iter_mut().for_each(|x| x.running = open.contains(&x.e.seq));
    }
    out
}

/// A subtask's activity as one call of `status` answers it.
struct Page<'a> {
    subtask: &'a str,
    entries: &'a [Entry<'a>],
    /// A member's name.
    name: &'a dyn Fn(&str) -> String,
    now: i64,
    lang: Lang,
}

impl Page<'_> {
    /// The latest entries: what does not fit is counted, and says how to read it.
    fn outline(&self) -> String {
        let lang = self.lang;
        if self.entries.is_empty() {
            return tr!(
                lang,
                "还没有过程：没有发言，也没有工具调用。",
                "No activity yet: nothing said, no tool called."
            );
        }
        let mut shown = self.fitting((0..self.entries.len()).rev(), OUTLINE);
        shown.reverse();
        let (n, all) = (shown.len(), self.entries.len());
        let mut out = vec![match all - n {
            0 => tr!(lang, "过程，共 {n} 条：", "What went on, {n} entries:"),
            rest => tr!(
                lang,
                "最近的过程，{n} 条，更早还有 {rest} 条：",
                "What went on lately, {n} entries; {rest} earlier ones are not listed:"
            ),
        }];
        out.extend(shown.first().and_then(|(i, _)| self.last_words(self.entries[*i].e.seq)));
        out.extend(self.under_attempts(shown));
        out.push(
            lang.pick(
                "看某一条的全文和前后的过程，把它的编号写进 entry，和 id 一起写；写更早的编号就往前翻。",
                "For one entry in full and what is around it, give its number as entry, together with id; an earlier number reads further back.",
            )
            .into(),
        );
        out.join("\n")
    }

    /// The entries at `places` in turn, each written, until one does not fit in `room` characters.
    fn fitting(&self, places: impl Iterator<Item = usize>, room: usize) -> Vec<(usize, String)> {
        let thought = self.entries.iter().rposition(|x| x.e.kind() == EventKind::MemberThought);
        let mut left = room;
        let mut out = vec![];
        for i in places.take(ENTRIES) {
            let Some(b) = self.block(&self.entries[i], thought == Some(i), left) else { break };
            left = left.saturating_sub(b.chars().count());
            out.push((i, b));
        }
        out
    }

    /// Entries in order, each attempt's under a line that says whose it was.
    fn under_attempts(&self, shown: Vec<(usize, String)>) -> Vec<String> {
        let mut attempt = 0;
        let mut out = vec![];
        for (i, block) in shown {
            let x = &self.entries[i];
            if x.attempt != attempt {
                attempt = x.attempt;
                out.push(format!("— {} —", self.attempt(x)));
            }
            out.push(block);
        }
        out
    }

    /// Where the latest message and thought are when they came before `from`, the first entry
    /// listed: a long row of calls leaves them out, and they say what the calls are for.
    fn last_words(&self, from: i64) -> Option<String> {
        let lang = self.lang;
        let before = |kind| self.entries.iter().rfind(|x| x.e.kind() == kind).filter(|x| x.e.seq < from);
        let at: Vec<String> = [EventKind::MemberMessage, EventKind::MemberThought]
            .into_iter()
            .filter_map(before)
            .map(|x| format!("{} {}", self.what(x), x.e.seq))
            .collect();
        let at = (!at.is_empty()).then(|| at.join(lang.list_sep()))?;
        Some(tr!(lang, "最近的发言或思考在更前面：{at}", "What it last said or thought came earlier: {at}"))
    }

    /// Entry `x` in a listing with room for `left` characters; `None` when it does not fit. What
    /// was said comes whole, cut only at the end of the room; a call is one line.
    fn block(&self, x: &Entry<'_>, latest: bool, left: usize) -> Option<String> {
        let lang = self.lang;
        let (n, what, ago) = (x.e.seq, self.what(x), self.ago(x));
        let head = tr!(lang, "{n} {what}（{ago}）：", "{n} {what} ({ago}): ");
        let text = said(x.e);
        let block = match x.e.kind() {
            EventKind::MemberMessage => {
                return numbered::long(head.trim_end(), text, quoted, left, n, lang);
            }
            EventKind::MemberThought if latest => format!("{}\n{}", head.trim_end(), quoted(&clip(text, THOUGHT))),
            EventKind::MemberThought => format!("{}\n{}", head.trim_end(), quoted(&one_line(text, THOUGHT_LINE))),
            EventKind::UserMessage if by_user(x.e) => format!("{head}{}", one_line(text, TOLD_LINE)),
            EventKind::UserMessage => format!("{}\n{}", head.trim_end(), quoted(&one_line(text, TOLD_LINE))),
            _ => format!("{head}{}", one_line(&called(x.e), CALL_LINE)),
        };
        (block.chars().count() <= left).then_some(block)
    }

    /// Entry `n` in full, with those before and after it. A number of anything else, another subtask's or another kind of event,
    /// is as unknown as one that does not exist.
    fn entry(&self, n: i64) -> Result<String, String> {
        let (lang, subtask) = (self.lang, self.subtask);
        let Some(at) = self.entries.iter().position(|x| x.e.seq == n || x.began == Some(n)) else {
            return Err(tr!(
                lang,
                "{subtask} 的过程里没有第 {n} 条。先只写 id 看有哪些编号。",
                "{subtask} has no entry {n}. Give id alone first to see the numbers."
            ));
        };
        let x = &self.entries[at];
        let (n, what, ago) = (x.e.seq, self.what(x), self.ago(x));
        let mut head = format!("{subtask} · {n} {what} · {ago}");
        if x.attempt > 0 {
            head.push_str(&format!(" · {}", self.attempt(x)));
        }
        let mut out = vec![head];
        if matches!(x.e.kind(), EventKind::ToolCall | EventKind::ToolStarted | EventKind::ToolCompleted) {
            out.extend(self.call(x));
        } else {
            let lay = if by_user(x.e) { str::to_owned } else { quoted };
            out.push(numbered::full(said(x.e), lay, lang));
        }
        let mut before = self.fitting((0..at).rev(), BEFORE);
        before.reverse();
        let after = self.fitting(at + 1..self.entries.len(), AFTER);
        if !before.is_empty() {
            let head = match at - before.len() {
                0 => tr!(lang, "\n在它之前：", "\nBefore it:"),
                rest => {
                    tr!(lang, "\n在它之前（更早还有 {rest} 条）：", "\nBefore it ({rest} earlier ones are not listed):")
                }
            };
            out.push(head);
            out.extend(self.under_attempts(before));
        }
        if !after.is_empty() {
            let head = match self.entries.len() - at - 1 - after.len() {
                0 => tr!(lang, "\n在它之后：", "\nAfter it:"),
                rest => {
                    tr!(lang, "\n在它之后（后面还有 {rest} 条）：", "\nAfter it ({rest} later ones are not listed):")
                }
            };
            out.push(head);
            out.extend(self.under_attempts(after));
        }
        Ok(out.join("\n"))
    }

    /// A call in full: how long it took, what it was given, what it gave back and what it changed.
    fn call(&self, x: &Entry<'_>) -> Vec<String> {
        let lang = self.lang;
        let d = x.e.data.as_ref().unwrap_or(&Value::Null);
        let mut out = vec![];
        if let Some(ms) = d["ms"].as_i64() {
            let took = duration(ms, lang);
            out.push(tr!(lang, "用时：{took}", "Took: {took}"));
        }
        let input = d["full"]["input"].as_str().map(str::to_owned).unwrap_or_else(|| match &d["args"] {
            Value::Null => d["input"].as_str().unwrap_or("").to_string(),
            args => serde_json::to_string_pretty(args).unwrap_or_default(),
        });
        let whole = d["full"]["inputChars"].as_u64().map_or_else(|| input.chars().count(), |n| n as usize);
        let shown = quoted(&clip(&input, INPUT));
        out.push(tr!(lang, "参数：\n{shown}", "Input:\n{shown}"));
        if whole > INPUT {
            out.push(tr!(
                lang,
                "（参数共 {whole} 字，只列出前 {INPUT} 字）",
                "(input of {whole} characters, only the first {INPUT} shown)"
            ));
        }
        if let Some(paths) = d["paths"].as_array().filter(|p| !p.is_empty()) {
            let paths = paths.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(lang.list_sep());
            out.push(tr!(lang, "改了：{paths}", "Changed: {paths}"));
        }
        if x.e.kind() == EventKind::ToolStarted {
            return out;
        }
        let full = d["full"]["output"].as_str();
        let output = full.or(d["output"].as_str()).unwrap_or("").trim();
        if output.is_empty() {
            out.push(lang.pick("没有输出。", "No output.").into());
            return out;
        }
        let kept = output.chars().count();
        let whole = d["full"]["outputChars"].as_u64().map_or(kept, |n| n as usize);
        // The record keeps the end of an agent's own call, as a terminal does, and the start of
        // everything else, marked where it was cut.
        let at_end = full.is_some();
        let cut_on_record = !at_end && output.ends_with('…');
        let shown = quoted(&if at_end { tail(output, OUTPUT) } else { clip(output, OUTPUT) });
        out.push(tr!(lang, "输出：\n{shown}", "Output:\n{shown}"));
        if whole > OUTPUT || cut_on_record {
            let part = match (at_end, cut_on_record) {
                (true, _) => tr!(
                    lang,
                    "输出共 {whole} 字，这里是最后 {OUTPUT} 字",
                    "Output of {whole} characters; these are the last {OUTPUT}"
                ),
                (false, true) => {
                    tr!(lang, "输出太长，记录里只有开头这一段", "The output was long; only its start is on record")
                }
                (false, false) => tr!(
                    lang,
                    "输出共 {whole} 字，这里是前 {OUTPUT} 字",
                    "Output of {whole} characters; these are the first {OUTPUT}"
                ),
            };
            out.push(tr!(
                lang,
                "（{part}。要看更多，直接看工作目录里的文件。）",
                "({part}. For more, look at the files in the working directory.)"
            ));
        }
        out
    }

    /// What entry `x` is, a call with how it stands when it did not simply succeed.
    fn what(&self, x: &Entry<'_>) -> String {
        let lang = self.lang;
        let d = x.e.data.as_ref().unwrap_or(&Value::Null);
        let tool = lang.pick("工具", "Tool");
        let exit = d["exit"].as_i64().filter(|n| *n != 0);
        let ends = match (x.e.kind(), d["status"].as_str().and_then(CallEnd::parse), exit) {
            (EventKind::MemberMessage, ..) => return lang.pick("发言", "Said").into(),
            (EventKind::MemberThought, ..) => return lang.pick("思考", "Thought").into(),
            (EventKind::UserMessage, ..) if by_user(x.e) => {
                return lang.pick("用户对它说", "The user told it").into();
            }
            (EventKind::UserMessage, ..) if x.e.actor() == Actor::Lead => {
                return lang.pick("负责人对它说", "The lead told it").into();
            }
            (EventKind::UserMessage, ..) => return lang.pick("收到的话", "Was told").into(),
            (EventKind::ToolStarted, ..) if x.running => lang.pick("还在运行", "still running").into(),
            (EventKind::ToolStarted, ..) => lang.pick("没有返回", "never came back").into(),
            (_, Some(CallEnd::Failed), Some(code)) => tr!(lang, "失败，退出码 {code}", "failed, exit code {code}"),
            (_, Some(CallEnd::Failed), None) => lang.pick("失败", "failed").into(),
            (_, Some(CallEnd::Cancelled), _) => lang.pick("已取消", "cancelled").into(),
            (_, _, Some(code)) => tr!(lang, "退出码 {code}", "exit code {code}"),
            _ => return tool.into(),
        };
        format!("{tool} [{ends}]")
    }

    /// The attempt entry `x` is of, and whose.
    fn attempt(&self, x: &Entry<'_>) -> String {
        let (n, who) = (x.attempt, (self.name)(x.member));
        tr!(self.lang, "第 {n} 次尝试 · {who}", "Attempt {n} · {who}")
    }

    fn ago(&self, x: &Entry<'_>) -> String {
        let ago = span((self.now - x.e.ts).max(0), self.lang);
        tr!(self.lang, "{ago}前", "{ago} ago")
    }
}

/// Whether the person wrote it.
fn by_user(e: &Event) -> bool {
    e.kind() == EventKind::UserMessage && e.actor() == Actor::User
}

/// What a message or thought says, whole.
fn said(e: &Event) -> &str {
    e.data.as_ref().and_then(|d| d["text"].as_str()).unwrap_or(&e.text).trim()
}

/// A call in a line: its tool and what it was given, the files it changed for an edit.
fn called(e: &Event) -> String {
    let d = e.data.as_ref().unwrap_or(&Value::Null);
    let tool = match (d["mcp"]["server"].as_str(), d["mcp"]["tool"].as_str()) {
        (Some(server), Some(tool)) => format!("{server}.{tool}"),
        _ => d["tool"].as_str().unwrap_or("tool").to_string(),
    };
    let paths: Vec<&str> = d["paths"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let input = if paths.is_empty() { d["input"].as_str().unwrap_or(&e.text).to_string() } else { paths.join(" ") };
    format!("{tool} {input}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::numbered::LISTED;
    use janus_model::testkit::{E, Log, ev};
    use serde_json::json;

    fn of(kind: &str, data: Value) -> E {
        ev(kind).actor("m1").subtask("T1").attempt(1).data(data)
    }

    fn started(n: i64, member: &str) -> E {
        ev("attempt.started").subtask("T1").attempt(n).to(member).data(json!({}))
    }

    fn said(text: &str) -> E {
        of("member.message", json!({ "text": text }))
    }

    fn call(id: &str, more: Value) -> E {
        let mut d =
            json!({ "callId": id, "tool": "execute", "input": "cargo test", "output": "ok", "status": "completed" });
        d.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        of("tool.call", d)
    }

    fn running(id: &str) -> E {
        of(
            "tool.started",
            json!({ "callId": id, "tool": "execute", "input": "cargo build", "status": "in_progress", "live": true }),
        )
    }

    /// What the board answers about T1 in `log`, while T1 is `at_work`.
    fn on<T>(log: &Log, at_work: bool, f: impl FnOnce(&Page<'_>) -> T) -> T {
        let entries = entries(&log.events, "T1", at_work);
        let name = |m: &str| m.to_uppercase();
        f(&Page { subtask: "T1", entries: &entries, name: &name, now: log.last_ts(), lang: Lang::En })
    }

    fn list(log: &Log) -> String {
        on(log, true, |p| p.outline())
    }

    fn entry(log: &Log, n: i64) -> Result<String, String> {
        on(log, true, |p| p.entry(n))
    }

    /// The numbers of the entries a listing shows.
    fn numbers(list: &str) -> Vec<i64> {
        list.lines().filter_map(|l| l.split_once(' ')?.0.parse().ok()).collect()
    }

    fn log(events: impl IntoIterator<Item = E>) -> Log {
        let mut log = Log::default();
        events.into_iter().for_each(|e| log.add(e));
        log
    }

    /// What was said comes whole, a call as one line with how it ended, and claims stand beside
    /// facts without a word on which holds.
    #[test]
    fn the_latest_activity_reads_as_it_happened() {
        let log = log([
            started(1, "m1"),
            of("member.thought", json!({ "text": "maybe\nanother way" })),
            said("All tests pass.\n\n- one\n- two"),
            call("a", json!({ "status": "failed", "exit": 101 })),
            call("b", json!({ "tool": "edit", "input": "{…}", "paths": ["a.rs", "b.rs"] })),
            call("c", json!({ "exit": 1, "mcp": { "server": "github", "tool": "get_issue", "via": "router" } })),
            running("d"),
        ]);
        let text = list(&log);
        assert_eq!(
            text,
            "What went on, 6 entries:\n— Attempt 1 · M1 —\n2 Thought (5 s ago):\n> maybe\n> another way\n\
             3 Said (4 s ago):\n> All tests pass.\n>\n> - one\n> - two\n\
             4 Tool [failed, exit code 101] (3 s ago): execute cargo test\n\
             5 Tool (2 s ago): edit a.rs b.rs\n\
             6 Tool [exit code 1] (1 s ago): github.get_issue cargo test\n\
             7 Tool [still running] (0 s ago): execute cargo build\n\
             For one entry in full and what is around it, give its number as entry, together with id; an earlier number reads further back."
        );
        assert!(on(&log, false, |p| p.outline()).contains("7 Tool [never came back]"), "nobody is at work any more");
    }

    /// Only the latest thought is shown at length; the ones before it are a line each.
    #[test]
    fn an_earlier_thought_is_one_line() {
        let long = "word ".repeat(400);
        let log = log([of("member.thought", json!({ "text": long })), of("member.thought", json!({ "text": long }))]);
        let text = list(&log);
        let sizes: Vec<usize> = text.lines().filter(|l| l.starts_with('>')).map(|l| l.chars().count()).collect();
        assert!(sizes[0] < 120 && (1000..1100).contains(&sizes[1]), "{sizes:?}");
        assert!(entry(&log, 1).unwrap().contains(long.trim()), "both are there in full");
    }

    /// A call that came back takes its start's place, and is found by either number; its id may be
    /// used again, by Janus's own calls every time. An agent's own report of one of those is left out.
    #[test]
    fn a_call_is_one_entry() {
        let janus = |kind: &str| {
            of(
                kind,
                json!({ "callId": "1", "tool": "janus.status", "args": { "id": "T2" }, "output": "…", "status": "completed" }),
            )
        };
        let echo = json!({ "server": "janus", "tool": "status" });
        let log = log([
            running("1"),
            janus("tool.started"),
            call("x", json!({ "mcp": echo })),
            janus("tool.completed"),
            call("1", json!({})),
            janus("tool.started"),
            janus("tool.completed"),
        ]);
        assert_eq!(numbers(&list(&log)), [4, 5, 7]);
        assert_eq!(entry(&log, 1).unwrap(), entry(&log, 5).unwrap(), "asked for by the number it had while it ran");
        assert!(entry(&log, 3).is_err(), "the agent's report of a call Janus has on record");
    }

    /// An agent may name the server of a call only after it started: its report of a call Janus has on
    /// record is left out all the same, not shown as one that never came back.
    #[test]
    fn an_agents_report_named_late_leaves_nothing_running() {
        let echo = json!({ "server": "janus", "tool": "status" });
        let done = of("tool.completed", json!({ "callId": "1", "tool": "janus.status", "status": "completed" }));
        let mut log = log([running("x"), done, call("x", json!({ "mcp": echo }))]);
        for at_work in [true, false] {
            assert_eq!(numbers(&on(&log, at_work, |p| p.outline())), [2]);
        }
        assert!(entry(&log, 1).is_err());
        log.add(running("y"));
        assert_eq!(numbers(&list(&log)), [2, 4], "a call of its own still shows");
    }

    /// Each attempt is told from the others, also for what is recorded without one.
    #[test]
    fn attempts_are_told_apart() {
        let mut by_janus = of("tool.completed", json!({ "callId": "1", "tool": "janus.submit", "status": "failed" }));
        by_janus.0.attempt = None;
        let mut second = said("second");
        second.0.attempt = Some(2);
        let log = log([started(1, "m1"), said("first"), running("a"), started(2, "m2"), second, by_janus]);
        let text = list(&log);
        let heads: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with('—') || !numbers(l).is_empty())
            .map(|l| l.split(" (").next().unwrap())
            .collect();
        assert_eq!(
            heads,
            [
                "— Attempt 1 · M1 —",
                "2 Said",
                "3 Tool [never came back]",
                "— Attempt 2 · M2 —",
                "5 Said",
                "6 Tool [failed]"
            ]
        );
        assert!(entry(&log, 6).unwrap().starts_with("T1 · 6 Tool [failed] · 0 s ago · Attempt 2 · M2"));
    }

    /// What the assignee was told is there, from whom, unless it was taken back; one sent to the
    /// member belongs to the subtask it was routed to.
    #[test]
    fn what_the_assignee_was_told_is_listed() {
        let to_member =
            |id: &str, by: &str| ev("user.message").actor(by).to("m1").data(json!({ "id": id, "text": id }));
        let log = log([
            to_member("use blue", "user"),
            to_member("taken back", "user").subtask("T1"),
            to_member("elsewhere", "user"),
            to_member("go on", "lead").subtask("T1"),
            ev("message.routed").subtask("T1").data(json!({ "id": "use blue", "delivery": "steer" })),
            ev("message.routed").subtask("T2").data(json!({ "id": "elsewhere", "delivery": "steer" })),
            ev("message.retracted").data(json!({ "id": "taken back" })),
        ]);
        let text = list(&log);
        assert!(
            text.contains("1 The user told it (6 s ago): use blue\n4 The lead told it (3 s ago):\n> go on"),
            "{text}"
        );
        assert_eq!(numbers(&text), [1, 4]);
    }

    /// Hundreds of entries come as the latest that fit, with how many came before; opening the first one listed
    /// each time reads all the way back.
    #[test]
    fn a_long_activity_is_bounded_and_read_in_parts() {
        let long = "长".repeat(3000);
        let log = log((0..400)
            .map(|i| if i % 9 == 0 { said(&long) } else { call(&i.to_string(), json!({ "input": "x".repeat(240) })) }));
        let within = |text: &str| assert!(text.chars().count() < LISTED + 3000, "{}", text.chars().count());
        let latest = list(&log);
        within(&latest);
        let shown = numbers(&latest);
        assert_eq!(shown.last(), Some(&400));
        assert!(latest.contains(&format!("; {} earlier ones are not listed", 400 - shown.len())), "{latest}");

        let mut at = shown[0];
        let mut seen = shown.len();
        while at > 1 {
            let part = entry(&log, at).unwrap();
            within(&part);
            let before: Vec<i64> = numbers(&part).into_iter().filter(|n| *n < at).collect();
            assert!(before.windows(2).all(|w| w[1] == w[0] + 1) && before.last() == Some(&(at - 1)), "{part}");
            assert!(numbers(&part).contains(&(at + 1)), "and what came next: {part}");
            let rest = before[0] - 1;
            assert!(rest == 0 || part.contains(&format!("({rest} earlier ones are not listed)")), "{part}");
            seen += before.len();
            at = before[0];
        }
        assert_eq!(seen, 400);
    }

    /// A row of calls long enough to leave out what was last said and thought says where they are.
    #[test]
    fn a_row_of_calls_says_where_the_last_words_are() {
        let words = [said("the plan"), of("member.thought", json!({ "text": "hm" }))];
        let mut log = log(words.into_iter().chain((0..200).map(|i| call(&i.to_string(), json!({})))));
        let text = list(&log);
        assert_eq!(text.lines().nth(1), Some("What it last said or thought came earlier: Said 1, Thought 2"), "{text}");
        log.add(said("done"));
        assert_eq!(list(&log).lines().nth(1), Some("What it last said or thought came earlier: Thought 2"));
    }

    /// The longest thing an agent said comes whole; one longer than a listing holds is cut and says so.
    #[test]
    fn a_long_message_is_whole_or_says_it_is_cut() {
        let whole = "话".repeat(7000);
        assert!(list(&log([said(&whole)])).contains(&whole));
        let huge = log([said("before"), said(&"话".repeat(20_000))]);
        let text = list(&huge);
        assert!(text.contains("(20000 characters, cut here; entry: 2 has the rest)"), "{text}");
        assert_eq!(numbers(&text), [2]);
        let text = entry(&huge, 2).unwrap();
        assert!(text.contains("(20000 characters, only the first 12000 shown)") && text.chars().count() < LISTED + 200);
    }

    /// A call in full has the fullest record of its input and output, and says when that is not all.
    #[test]
    fn a_call_in_full_says_what_it_leaves_out() {
        let log = log([
            call(
                "a",
                json!({ "ms": 2000, "input": "sum…", "output": "sum…", "paths": ["a.rs"],
                "full": { "input": "the whole command", "output": format!("{}THE END", "x".repeat(15_993)), "outputChars": 52_311 } }),
            ),
            call("b", json!({ "output": "only the start…" })),
            call("c", json!({ "output": "" })),
            of(
                "tool.completed",
                json!({ "callId": "1", "tool": "janus.recall", "args": { "query": "ports" }, "output": "7878", "status": "completed" }),
            ),
        ]);
        let text = entry(&log, 1).unwrap();
        assert!(text.contains("Took: 2 sec\nInput:\n> the whole command\nChanged: a.rs\nOutput:\n> xxx"), "{text}");
        assert!(text.contains("THE END\n(Output of 52311 characters; these are the last 8000. For more, look at the files in the working directory.)"));
        assert!(text.chars().count() < OUTPUT + 800);
        assert!(entry(&log, 2).unwrap().contains("(The output was long; only its start is on record."));
        assert!(entry(&log, 3).unwrap().contains("No output."));
        let text = entry(&log, 4).unwrap();
        assert!(text.contains("\"query\": \"ports\"") && text.contains("Output:\n> 7878"), "{text}");
    }

    /// A number that is no entry of this subtask's activity is refused in the same words, whatever
    /// it is a number of.
    #[test]
    fn only_this_subtasks_entries_open() {
        let log = log([
            started(1, "m1"),
            said("mine"),
            ev("member.message").actor("m2").subtask("T2").data(json!({ "text": "theirs" })),
            ev("member.message").actor("lead").data(json!({ "text": "the lead's" })),
            of("session.usage", json!({})),
        ]);
        assert!(entry(&log, 2).unwrap().ends_with("> mine"));
        for n in [0, 1, 3, 4, 5, 99] {
            let refused = entry(&log, n).unwrap_err();
            assert!(refused.starts_with(&format!("T1 has no entry {n}.")), "{refused}");
        }
        assert_eq!(numbers(&list(&log)), [2]);
    }
}
