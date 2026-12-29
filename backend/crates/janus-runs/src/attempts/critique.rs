//! A critique's attempt (`run::critique`): what whoever finds fault with the work is told, and how
//! what they found goes on record. Everything else about it is an attempt like any other.

use super::*;
use crate::board::member::Report;
use janus_library::project::{Wins, shared_context_section};
use janus_model::json::texts;
use janus_model::run::critique::{Critique, Scope};
use janus_model::run::issues::{Fixing, Found, Issue, IssueKind};
use janus_model::tools::janus_echo;
use janus_session::action::By;
use std::collections::BTreeMap;

/// The most characters of one thing the person said that go in the prompt.
const SAID_MAX: usize = 8000;
/// How many of the last commands it is told of, and how much of each one's input and output.
const COMMANDS: usize = 20;
const COMMAND_MAX: usize = 300;
const OUTPUT_MAX: usize = 600;

/// How whoever critiques the work goes about it with Janus, for the whole session, in the system
/// layer as `collaborator_rules` is for the others.
pub fn critic_rules(lang: Lang) -> String {
    lang.pick(
        "你在 Janus 团队里给别人做出的成果挑错，只检查，不改。

- 看成果本身，需要时自己运行。做的人和负责人怎么说自己的成果，不会告诉你；Janus 记下的命令和输出会给你，那是记录，不是结论。
- 问题是没达到目标、验收标准或用户说过的话，或者做错、做坏了的地方。每一条都要有依据，让别人照着能看到它；拿不出依据的不算。
- 做的人自己写明的缺口会原样告诉用户，不是错误。只有现在补得上、不补又会影响结论或用户的要求的，才要求补。
- 不要改、新建或删除工作目录里的文件，也不要提交。运行时要写文件的，写到工作目录之外的临时目录。
- 检查完用 janus.report_issues 交，没有发现问题也要交，然后结束这一轮。",
        "On the Janus team you find fault with work others did. You only check it; you do not change it.

- Look at the work itself, and run it when you need to. You are not told what whoever did it, or the lead, says of it. You are given the commands and output Janus recorded: a record, not a conclusion.
- An issue is where the work falls short of the goal, the acceptance criteria or what the user said, or is wrong or broken. Each needs a basis that lets others see it for themselves; without one it does not count.
- A gap whoever did the work reported is told to the user as it is; it is not an error. Ask for it to be closed only when that can be done now and leaving it would affect the conclusion or what the user asked for.
- Do not change, create or delete files in the working directory, and do not commit. What writes files when you run it goes in a temporary directory outside it.
- When you are done, hand in with janus.report_issues, also when you found nothing, then end your turn.",
    )
    .to_string()
}

/// A critique that ended, before it is on record.
pub(super) struct Ended {
    pub report: Report,
    /// The person ended it.
    pub skipped: bool,
    /// Files that changed while it looked at them, though it was to change none (`None`: it did not
    /// change any). Empty when they cannot be named.
    pub edited: Option<Vec<String>>,
    pub sid: String,
}

impl Runs {
    /// The prompt of critique `id`: the goal, what the person said, the criteria, the work as it is
    /// now, what earlier rounds found and the commands on record. Never what the assignees or the
    /// lead say of the work.
    pub(super) fn critique_prompt(&self, run: &Run, id: &str, critique: &Critique) -> Result<String> {
        let lang = run.hub.lang;
        let scope: Scope<'_> = critique.target.as_deref();
        let kinds = [
            EventKind::UserMessage,
            EventKind::MessageRetracted,
            EventKind::QuestionAsked,
            EventKind::QuestionEscalated,
            EventKind::QuestionAnswered,
            EventKind::ArtifactPublished,
            EventKind::ToolCall,
            EventKind::CritiqueOpened,
        ];
        let events = self.k.db.events_of_kinds(&run.hub.id, &kinds)?;
        let mut p = self.task_section(run, id, critique, &events);
        let goal = &run.goal;
        p.push_str(&tr!(lang, "\n\n目标：\n{goal}", "\n\nGoal:\n{goal}"));
        if !run.goal_images.is_empty() {
            p.push('\n');
            p.push_str(&janus_model::attachments::lines(&run.goal_images));
        }
        let (said, dispatchers) = said(&events, lang);
        if !said.is_empty() {
            p.push_str(&tr!(
                lang,
                "\n\n用户后来说过的话（按时间，后说的为准）：\n{said}",
                "\n\nWhat the user said since (in order; what came later holds):\n{said}"
            ));
        }
        if !dispatchers.is_empty() {
            p.push_str(&tr!(
                lang,
                "\n\n派出这个任务的 Agent 或值班后来说的（不是用户说的，和用户的话不一致时以用户为准）：\n{dispatchers}",
                "\n\nWhat the Agent or Loop that dispatched this run said since (not the user's words; where they differ, the user's hold):\n{dispatchers}"
            ));
        }
        p.push_str(&shared_context_section(&run.shared_context, Wins::Goal, lang));
        p.push_str(&self.work_section(run, scope, &events));
        p.push_str(&issues_section(run, scope));
        let commands = commands(run, scope, &events);
        if !commands.is_empty() {
            p.push_str(&tr!(
                lang,
                "\n\n做的过程中 Janus 记下的最近的命令和输出（是运行记录，不是结论；之后成果没再改过的，不必重跑）：\n{commands}",
                "\n\nThe latest commands and output Janus recorded while the work was done (a record, not a conclusion; no need to run again what the work has not changed since):\n{commands}"
            ));
        }
        p.push_str(lang.pick(
            "\n\n检查完用 janus.report_issues 交，没有发现问题也要交，然后结束这一轮。",
            "\n\nWhen you are done, hand in with janus.report_issues, also when you found nothing, then end your turn.",
        ));
        Ok(p)
    }

    /// What this round is to do: find all that is wrong, or, once somebody has looked, check that what
    /// they found is fixed and that fixing it broke nothing. One nobody handed in leaves the next one
    /// to look for everything.
    fn task_section(&self, run: &Run, id: &str, critique: &Critique, events: &[Event]) -> String {
        let (lang, round) = (run.hub.lang, critique.round);
        let whose = match &critique.target {
            Some(target) => tr!(lang, "子任务 {target} 的成果", "the work of subtask {target}"),
            None => lang.pick("这个任务的成果", "this run's work").to_string(),
        };
        let (looked_at, last) = {
            let critiques = run.critiques.lock().unwrap();
            let scope = critique.target.as_deref();
            (critiques.looked_at(scope), !critiques.another(scope))
        };
        let mut p = match (looked_at, last) {
            (false, false) => tr!(
                lang,
                "第 {round} 轮挑错（{id}）：找出{whose}哪里不对，只检查不改。这一轮全面检查，把问题一次找全：之后只再核对一次它们改好没有。",
                "Critique, round {round} ({id}): find what is wrong with {whose}; check only, change nothing. Look at all of it and find everything at once: after this there is only one more check that it is fixed."
            ),
            (false, true) => tr!(
                lang,
                "第 {round} 轮挑错（{id}）：找出{whose}哪里不对，只检查不改。前一轮没有做成，这一轮全面检查；之后不再挑错。",
                "Critique, round {round} ({id}): find what is wrong with {whose}; check only, change nothing. The round before came to nothing, so look at all of it; there is no critique after this one."
            ),
            (true, _) => tr!(
                lang,
                "第 {round} 轮挑错（{id}）：核对{whose}上一轮的问题改好没有，只检查不改。先逐条核对下面还没解决的问题，再看为改它们做的改动有没有带来新问题。上一轮就有的别的地方不再提，除非它会让成果不能用。",
                "Critique, round {round} ({id}): check whether what the round before found in {whose} is fixed; check only, change nothing. First check each unresolved issue below, then whether what was changed to fix them brought new ones. Raise nothing else that was there in the round before, unless it makes the work unusable."
            ),
        };
        if critique.target.is_some() {
            p.push_str(
                lang.pick("其他子任务的成果不在这一轮里。", " The work of other subtasks is not part of this round."),
            );
        }
        let opened = |e: &&Event| {
            e.kind() == EventKind::CritiqueOpened && e.data.as_ref().is_some_and(|d| d["subtasks"][0]["id"] == id)
        };
        let changed = events.iter().rfind(opened).and_then(|e| e.data.as_ref()).map(|d| texts(&d["changed"]));
        if let Some(changed) = changed.filter(|c| looked_at && !c.is_empty()) {
            let changed = changed.join(lang.list_sep());
            p.push_str(&tr!(
                lang,
                "\n上一轮之后改过的文件：{changed}",
                "\nFiles changed since the round before: {changed}"
            ));
        }
        p
    }

    /// The criteria the work was to meet, and where it is: the directory, its changes, the files
    /// each subtask touched and the artifacts.
    fn work_section(&self, run: &Run, scope: Scope<'_>, events: &[Event]) -> String {
        let lang = run.hub.lang;
        let st = run.hub.st.lock().unwrap();
        let of = |t: &&Subtask| t.def.critique.is_none() && scope.is_none_or(|id| t.def.id == id);
        let subtasks: Vec<String> = st
            .subtasks
            .iter()
            .filter(of)
            .map(|t| {
                let SubtaskDef { id, title, accept, .. } = &t.def;
                let (status, accept) = (t.status().label_in(lang), criteria(accept));
                let files = run.tree.all_said(&st.traces.files(id));
                let files = match files.is_empty() {
                    true => String::new(),
                    false => {
                        let files = files.join(lang.list_sep());
                        tr!(lang, "\n改过的文件：{files}", "\nFiles it changed: {files}")
                    }
                };
                tr!(
                    lang,
                    "{id}「{title}」（{status}）\n{accept}{files}",
                    "{id} \"{title}\" ({status})\n{accept}{files}"
                )
            })
            .collect();
        let mut p = String::new();
        if !subtasks.is_empty() {
            let subtasks = subtasks.join("\n\n");
            p.push_str(&tr!(
                lang,
                "\n\n各子任务的验收标准：\n{subtasks}",
                "\n\nAcceptance criteria of the subtasks:\n{subtasks}"
            ));
        }
        let dir = run.hub.workdir.display();
        let mut work = vec![tr!(lang, "- 工作目录：{dir}", "- Working directory: {dir}")];
        let diff = match scope {
            Some(id) => st.subtasks.iter().find(|t| t.def.id == id).and_then(|t| {
                t.outputs.iter().rev().find(|o| o.kind == OutputKind::SubtaskChanges).map(|o| o.path.as_str())
            }),
            None => st.run_changes.as_ref().map(|(_, o)| o.path.as_str()),
        };
        if let Some(diff) = diff {
            work.push(tr!(lang, "- 改动的 diff：{diff}", "- Diff of the changes: {diff}"));
        }
        if scope.is_none() {
            let lead = run.tree.all_said(&st.traces.lead_edited_since(0));
            if !lead.is_empty() {
                let files = lead.join(lang.list_sep());
                work.push(tr!(lang, "- 负责人自己改过的文件：{files}", "- Files the lead changed itself: {files}"));
            }
        }
        drop(st);
        work.extend(self.artifact_lines(run, scope, events));
        let work = work.join("\n");
        p.push_str(&tr!(lang, "\n\n成果：\n{work}", "\n\nThe work:\n{work}"));
        p
    }

    /// The newest version of each artifact in `scope`, and where its page is.
    fn artifact_lines(&self, run: &Run, scope: Scope<'_>, events: &[Event]) -> Vec<String> {
        let mut newest: BTreeMap<&str, (u32, &str)> = BTreeMap::new();
        for e in events.iter().filter(|e| e.published_work()) {
            if scope.is_some() && e.subtask.as_deref() != scope {
                continue;
            }
            let Some(d) = e.data.as_ref() else { continue };
            if let (Some(id), Some(version)) = (d["artifact"].as_str(), d["version"].as_u64()) {
                newest.insert(id, (version as u32, d["title"].as_str().unwrap_or(id)));
            }
        }
        let root = self.sessions.dirs(run).artifacts();
        newest
            .into_iter()
            .filter_map(|(id, (version, title))| {
                let page = janus_library::artifacts::file(&root, id, version, "index.html")?;
                Some(format!("- Artifact「{title}」v{version}：{}", page.display()))
            })
            .collect()
    }

    /// Put what critique `ended` with on record: the issues it found, the ones it found gone, and
    /// last that it is over, which is what the next step is worked out from. Nothing is recorded
    /// for one that is not this attempt's any more.
    pub(super) fn critique_succeeded(
        &self,
        run: &Run,
        ctx: &Ctx<'_>,
        attempt_id: &str,
        critique: &Critique,
        ended: Ended,
        started_ms: i64,
    ) {
        let (id, n, lang) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0), run.hub.lang);
        let Ended { report, skipped, edited, sid } = ended;
        // Ids are given one at a time.
        let _one_at_a_time = run.orchestrating.lock().unwrap();
        let summary = match (skipped, report.found.len(), report.close.len()) {
            (true, 0, 0) => tr!(lang, "用户提前结束了这一轮挑错", "The user ended this critique early"),
            (_, 0, 0) => tr!(lang, "没有要改的新问题", "Nothing new to fix"),
            (_, n, 0) => tr!(lang, "发现 {n} 个问题", "Found {n} issue(s)"),
            (_, 0, m) => tr!(lang, "要补上 {m} 个已知缺口", "{m} known gap(s) to close"),
            (_, n, m) => {
                tr!(lang, "发现 {n} 个问题，要补上 {m} 个已知缺口", "Found {n} issue(s), and {m} known gap(s) to close")
            }
        };
        if !settle_success(run, id, attempt_id, |t| t.result = Some(summary.clone())) {
            self.late_success(run, id, n, attempt_id);
            return;
        }
        for issue in &report.gone {
            self.sessions.emit(
                run,
                ev(EventKind::IssueResolved, Actor::of(ctx.member), format!("{issue} 已经解决"))
                    .data(json!({ "id": issue, "critique": id })),
            );
        }
        for f in &report.found {
            self.raise_issue(run, Actor::of(ctx.member), f, IssueKind::Fault, Some(id));
        }
        for c in &report.close {
            let title = format!("{} 要补上：{}", c.issue, clip(&c.how, 80));
            self.sessions.emit(run, ev(EventKind::IssueRequired, Actor::of(ctx.member), title).data(c.data(id)));
        }
        if let Some(files) = &edited {
            self.raise_issue(run, Actor::Janus, &edited_meanwhile(id, files, lang), IssueKind::Fault, Some(id));
        }
        let mut data = json!({ "attemptId": attempt_id, "critique": critique, "skipped": skipped, "summary": summary });
        self.add_cost(run, &mut data, &sid, started_ms);
        let seq = self.sessions.emit(
            run,
            ev(EventKind::SubtaskSucceeded, Actor::Janus, format!("{id} 第 {} 轮挑错结束：{summary}", critique.round))
                .subtask(id)
                .attempt(n)
                .data(data),
        );
        if let Some(t) = Run::subtask_mut(&mut run.hub.st.lock().unwrap(), id) {
            t.success_recorded(seq);
        }
        self.store_attempt_end(run, id, n, AttemptStatus::Succeeded, None);
    }
}

/// The issue Janus raises when files changed while critique `id` looked at them.
fn edited_meanwhile(id: &str, files: &[String], lang: Lang) -> Found {
    let what = tr!(
        lang,
        "{id} 只该检查，但挑错期间工作目录里的文件变了，成果可能被改动过",
        "{id} was only to check, but files in the working directory changed meanwhile, so the work may have been altered"
    );
    let basis = match files.is_empty() {
        true => tr!(
            lang,
            "Janus 比较了 {id} 开始前和结束后的文件，改动的文件太多，没有逐个列出",
            "Janus compared the files before {id} started and after it ended; too many changed to list"
        ),
        false => {
            let files = files.iter().take(30).cloned().collect::<Vec<_>>().join(lang.list_sep());
            tr!(
                lang,
                "Janus 比较了 {id} 开始前和结束后的文件，变了的有：{files}",
                "Janus compared the files before {id} started and after it ended; these changed: {files}"
            )
        }
    };
    Found { what, basis, subtask: None, fixing: Fixing::default() }
}

/// What the person said in the run after its goal, and what the chat or Loop that dispatched it did: every message to
/// anyone, those taken back left out, and the answers to questions, in order.
fn said(events: &[Event], lang: Lang) -> (String, String) {
    let taken = janus_session::history::taken_back(events);
    let mut asked: BTreeMap<&str, &str> = BTreeMap::new();
    let (mut persons, mut dispatchers) = (vec![], vec![]);
    for e in events {
        let Some(d) = e.data.as_ref() else { continue };
        let said = match e.actor() {
            Actor::User => &mut persons,
            _ if By::chat_said(d) || By::loop_said(d) => &mut dispatchers,
            // Asked by an agent, or said by the lead or Janus.
            _ if matches!(e.kind(), EventKind::QuestionAsked | EventKind::QuestionEscalated) => &mut persons,
            _ => continue,
        };
        match e.kind() {
            EventKind::QuestionAsked | EventKind::QuestionEscalated => {
                if let (Some(key), Some(question)) = (d["key"].as_str(), d["question"].as_str()) {
                    asked.insert(key, question);
                }
            }
            EventKind::QuestionAnswered => {
                let question = d["key"].as_str().and_then(|k| asked.get(k)).copied().unwrap_or_default();
                let (question, answer) = (clip(question, SAID_MAX), clip(d["answer"].as_str().unwrap_or(""), SAID_MAX));
                let note = match d["note"].as_str().map(str::trim).filter(|n| !n.is_empty()) {
                    Some(note) => {
                        let note = clip(note, SAID_MAX);
                        tr!(lang, "\n  补充：{note}", "\n  Note: {note}")
                    }
                    None => String::new(),
                };
                said.push(tr!(
                    lang,
                    "- 对提问「{question}」的回答：{answer}{note}",
                    "- Asked \"{question}\", answered: {answer}{note}"
                ));
            }
            EventKind::UserMessage => {
                if d["id"].as_str().is_some_and(|id| taken.contains(id)) {
                    continue;
                }
                let images = d["images"].as_array().map(Vec::as_slice).unwrap_or_default();
                let mut text = clip(d["text"].as_str().unwrap_or(""), SAID_MAX);
                if !images.is_empty() {
                    text = format!("{text}\n{}", janus_model::attachments::lines(images));
                }
                if !text.trim().is_empty() {
                    said.push(format!("- {}", text.trim().replace('\n', "\n  ")));
                }
            }
            _ => {}
        }
    }
    (persons.join("\n"), dispatchers.join("\n"))
}

/// What is on the list about `scope`: the issues to answer for, the known gaps to judge and those
/// already looked at, and what is gone. One the lead leaves as it is says only that it was not fixed: its reason is for the person, and
/// would answer the question for whoever looks.
fn issues_section(run: &Run, scope: Scope<'_>) -> String {
    let lang = run.hub.lang;
    let critiques = run.critiques.lock().unwrap();
    let open: Vec<String> = critiques
        .open_in(scope)
        .filter(|i| i.wrong())
        .map(|i| {
            let line = i.line(lang);
            // Without the lead's reason: it would settle the question for whoever critiques.
            match i.declined.is_some() {
                true => tr!(lang, "{line}\n  这条没有改。", "{line}\n  This one was not changed."),
                false => line,
            }
        })
        .collect();
    let (to_judge, left) = critiques.gaps(scope);
    let about = |i: &&Issue| scope.is_none() || i.subtask.as_deref() == scope;
    let gone: Vec<String> = critiques
        .issues
        .all()
        .iter()
        .filter(|i| i.resolved.is_some())
        .filter(about)
        .map(|i| format!("- {}：{}", i.id, i.what))
        .collect();
    let mut p = String::new();
    if !open.is_empty() {
        let open = open.join("\n");
        p.push_str(&tr!(
            lang,
            "\n\n还没解决的问题，逐条重新核对现在还在不在，在 earlier 里各答一条：\n{open}",
            "\n\nIssues not resolved yet. Check again whether each is still there, and answer for each in earlier:\n{open}"
        ));
    }
    if !to_judge.is_empty() {
        let gaps = to_judge.iter().map(|i| gap_line(i, lang)).collect::<Vec<_>>().join("\n");
        p.push_str(&tr!(
            lang,
            "\n\n做的人自己写明的缺口（没做到、没核实、查不到、估算的），Janus 会原样告诉用户。逐条看，只把要补的写进 gaps：现在补得上，而且不补会影响结论或用户的要求。公开渠道查不到的、没有披露的、写明了依据的估算，留着就行：\n{gaps}",
            "\n\nGaps those who did the work reported (not done, not checked, not to be found, estimated). Janus tells the user of them as they are. Look at each, and put in gaps only those to be closed: it can be done now, and leaving it would affect the conclusion or what the user asked for. What is not publicly available or not disclosed, and an estimate that says what it rests on, can stay:\n{gaps}"
        ));
    }
    if !left.is_empty() {
        let left = left.iter().map(|i| format!("- {}：{}", i.id, i.what)).collect::<Vec<_>>().join("\n");
        p.push_str(&tr!(
            lang,
            "\n\n之前看过、照原样留着的缺口，不用再判断，换个说法也不算新问题：\n{left}",
            "\n\nGaps looked at before and left as they are. Do not judge them again; the same gap in other words is no new issue:\n{left}"
        ));
    }
    if !gone.is_empty() {
        let gone = gone.join("\n");
        p.push_str(&tr!(
            lang,
            "\n\n之前发现、后来确认已经不在的问题：\n{gone}",
            "\n\nIssues found earlier and since confirmed gone:\n{gone}"
        ));
    }
    p
}

/// A known gap as whoever judges it reads it: with whose work it is about.
fn gap_line(i: &Issue, lang: Lang) -> String {
    let line = i.line(lang);
    match &i.subtask {
        Some(s) => tr!(lang, "{line}（{s}）", "{line} ({s})"),
        None => line,
    }
}

/// The last commands Janus recorded of the work in `scope`, those of critiques left out.
/// Given so that a heavy check is not run again over work that has not changed. A call to Janus's own
/// tools is no check, and what the board answered it is what the makers say (`board::activity`).
fn commands(run: &Run, scope: Scope<'_>, events: &[Event]) -> String {
    let lang = run.hub.lang;
    let st = run.hub.st.lock().unwrap();
    let work = |id: Option<&str>| match (scope, id) {
        (Some(_), id) => id == scope,
        (None, None) => true,
        (None, Some(id)) => st.subtasks.iter().any(|t| t.def.id == id && t.def.critique.is_none()),
    };
    let of = |e: &&Event| {
        e.kind() == EventKind::ToolCall
            && e.data.as_ref().is_some_and(|d| d["tool"] == "execute" && !janus_echo(d))
            && work(e.subtask.as_deref())
    };
    let mut last: Vec<&Event> = events.iter().rev().filter(of).take(COMMANDS).collect();
    last.reverse();
    let line = |e: &Event| {
        let d = e.data.as_ref().unwrap_or(&Value::Null);
        let whole = |k: &str| d["full"][k].as_str().or(d[k].as_str()).unwrap_or("").trim();
        let who = e.subtask.as_deref().unwrap_or(lang.pick("负责人", "lead"));
        let (input, output) = (clip(whole("input"), COMMAND_MAX), janus_base::text::tail(whole("output"), OUTPUT_MAX));
        let exit = match d["exit"].as_i64() {
            Some(code) => tr!(lang, "，退出码 {code}", ", exit {code}"),
            None => String::new(),
        };
        let since = match st.traces.edited_since(e.seq).is_empty() {
            true => "",
            false => lang.pick("，之后成果又改过", ", the work changed since"),
        };
        let output = output.replace('\n', "\n  ");
        format!("- [{who}{exit}{since}] {input}\n  {output}")
    };
    last.into_iter().map(line).collect::<Vec<_>>().join("\n")
}
