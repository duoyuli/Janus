//! The steward's activity log as the app shows it: what each row says it did, which kinds it
//! keeps, and a page of rows with whether each can still be undone.

use super::*;
use crate::store::activity::{PassedTo, RanEnd, RanLog};
use crate::store::routines::{Routine, RoutineDb, RoutineState};

/// What activity row `e` says it did. Whether it can be undone now is `Steward::undo_blocked`.
pub(crate) fn activity_line(e: &Activity, l: Lang) -> String {
    match &e.data {
        ActivityData::Wiki(w) => {
            let who = match w.author {
                Author::Steward => tr!(l, "改了", "Changed"),
                Author::Person | Author::Relayed => tr!(l, "你改了", "You changed"),
                Author::Sync => tr!(l, "同步了", "Synced"),
            };
            let page = crate::wiki::store::title(&w.page);
            tr!(l, "{who}「{page}」：{}", "{who} {page}: {}", w.line)
        }
        ActivityData::Suggested(g) => {
            tr!(l, "建议改你在「{}」里写的：{}", "Suggested changing what you wrote in {}: {}", g.page, g.text)
        }
        ActivityData::FollowUp(f) => tr!(l, "记了一条跟进：{}", "Noted a follow-up: {}", f.text),
        ActivityData::FollowUpChanged(c) => {
            tr!(l, "改了跟进「{}」：{}", "Changed the follow-up \"{}\": {}", c.text, c.why)
        }
        ActivityData::FollowUpClosed(c) => {
            tr!(l, "关掉了跟进「{}」：{}", "Closed the follow-up \"{}\": {}", c.text, c.why)
        }
        ActivityData::Organized(o) => tr!(l, "归纳了 {} 条新内容", "Organized {} new items", o.count),
        ActivityData::NothingNew(_) => tr!(l, "看过了，没有新内容", "Looked: nothing new"),
        ActivityData::Tried(_) => tr!(l, "到点开始做", "Began on time"),
        ActivityData::Checked(_) => tr!(l, "到点收集", "Collected on time"),
        ActivityData::Revisited(r) => match r.changed {
            0 => tr!(l, "回看了 Wiki：没有要改的", "Revisited the wiki: nothing needed changing"),
            n => tr!(l, "回看了 Wiki：改了 {n} 处", "Revisited the wiki: {n} changes"),
        },
        ActivityData::Collected(c) => match c.skipped {
            0 => tr!(l, "收集了「{}」：收进 {} 条", "Collected {}: kept {}", c.name, c.kept),
            n => tr!(l, "收集了「{}」：收进 {} 条，没收 {n} 条", "Collected {}: kept {}, left {n}", c.name, c.kept),
        },
        // The brief's title needs the clock: `log_page` writes this row.
        ActivityData::Brief(_) => String::new(),
        ActivityData::BriefNothing(_) => {
            tr!(l, "看过了，没有新情况", "Looked: nothing new for a brief")
        }
        ActivityData::Dispatched(d) => tr!(l, "{}：{}", "{}: {}", d.to.goes(l), d.goal),
        ActivityData::Drafted(d) => {
            tr!(l, "起草了草稿 {}（{}）：{}", "Wrote draft {} ({}): {}", d.code, d.to.goes(l), d.goal)
        }
        ActivityData::RoutineChanged(r) => {
            let name = &r.name;
            match r.to {
                RoutineState::Paused => tr!(l, "暂停了「{name}」", "Paused {name}"),
                RoutineState::Deleted => tr!(l, "删掉了「{name}」", "Deleted {name}"),
                _ => tr!(l, "恢复了「{name}」", "Resumed {name}"),
            }
        }
        ActivityData::RoutineDrafted(r) => tr!(l, "写了「{}」", "Wrote {}", r.name),
        ActivityData::Relayed(r) => tr!(l, "转给{}：{}", "Passed on to {}: {}", r.to.words(l), r.text),
        ActivityData::Answered(a) => {
            tr!(l, "替你回复了{}的 #{}：{}", "Replied to {} #{} for you: {}", a.to.words(l), a.n, a.answer)
        }
        ActivityData::Stopped(s) => {
            let whose = s.to.words(l);
            let what = match &s.to {
                PassedTo::Team { .. } if s.rework => tr!(l, "停下了{whose}的返工", "Stopped the rework of {whose}"),
                PassedTo::Team { .. } => tr!(l, "停止了{whose}的任务", "Stopped the run of {whose}"),
                PassedTo::ProjectHub { .. } | PassedTo::Chat { .. } => {
                    tr!(l, "停下了{whose}的这一轮", "Stopped the turn of {whose}")
                }
            };
            match &s.reason {
                Some(why) => tr!(l, "{what}：{why}", "{what}: {why}"),
                None => what,
            }
        }
        ActivityData::Retried(r) => match &r.to {
            PassedTo::Team { .. } => {
                tr!(l, "让{}的任务从中断处继续", "Had the run of {} go on from where it stopped", r.to.words(l))
            }
            PassedTo::ProjectHub { .. } | PassedTo::Chat { .. } => {
                tr!(l, "让{}从中断处继续", "Had {} go on from where it stopped", r.to.words(l))
            }
        },
        ActivityData::LoopWoken(w) => {
            tr!(l, "让「{}」项目的值班「{}」现在醒来", "Woke the {} project's Loop \"{}\" now", w.project, w.name)
        }
        ActivityData::TidyLooked(t) => match t.plan {
            Some(_) => tr!(
                l,
                "看了「{}」：提了收拾方案，{} 项，等你确认",
                "Looked at {}: proposed a plan of {} changes, for your go",
                t.name,
                t.count
            ),
            None => tr!(l, "看了「{}」：没有要收拾的", "Looked at {}: nothing to tidy", t.name),
        },
        ActivityData::Used(u) => {
            let tools = u
                .tools
                .iter()
                .map(|t| {
                    let times = if t.count > 1 { format!(" ×{}", t.count) } else { String::new() };
                    let failed = match t.failed {
                        0 => String::new(),
                        n => tr!(l, "（{n} 次出错）", " ({n} failed)"),
                    };
                    let open = match t.open {
                        0 => String::new(),
                        n => tr!(l, "（{n} 次没有记下结果）", " ({n} with no result on record)"),
                    };
                    format!("{} · {}{times}{failed}{open}", t.server, t.tool)
                })
                .collect::<Vec<_>>()
                .join(l.pick("、", ", "));
            if u.code {
                tr!(l, "运行了一段代码，用了 {tools}", "Ran a script that used {tools}")
            } else {
                tr!(l, "用了 {tools}", "Used {tools}")
            }
        }
        ActivityData::Ran(r) => ran_line(r, l),
        ActivityData::GaveFile(f) => tr!(l, "把「{}」发到{}", "Sent \"{}\" to {}", f.name, f.channel.name(l)),
        ActivityData::Tidied(t) => match t.skipped.len() {
            0 => {
                tr!(l, "按你的确认收拾了「{}」：{} 项", "Tidied \"{}\" as you said: {} changes", t.title, t.done.len())
            }
            m => tr!(
                l,
                "按你的确认收拾了「{}」：{} 项，跳过 {m} 项",
                "Tidied \"{}\" as you said: {} changes, {m} left alone",
                t.title,
                t.done.len()
            ),
        },
    }
}

/// What one command did, as a line shows it: the command's first line and how it ended.
fn ran_line(r: &RanLog, l: Lang) -> String {
    ran(&command_line(&r.command), r, l)
}

/// What one command did, all of it written out, for the model to go on from: that it ended well too, which a
/// row leaves to be understood.
pub(crate) fn ran_whole(r: &RanLog, l: Lang) -> String {
    let command = r.command.trim();
    match r.end {
        Some(RanEnd::Exited { code: 0 }) => ran_code(command, 0, r.ms, l),
        _ => ran(command, r, l),
    }
}

fn ran_code(command: &str, code: i32, ms: i64, l: Lang) -> String {
    let secs = (ms + 500) / 1000;
    tr!(l, "运行了 {command}：退出码 {code}（{secs} 秒）", "Ran {command}: exit code {code} ({secs}s)")
}

fn ran(command: &str, r: &RanLog, l: Lang) -> String {
    let secs = (r.ms + 500) / 1000;
    match r.end {
        None => tr!(l, "运行 {command}：没有记下结果", "Ran {command}: no result on record"),
        Some(RanEnd::Exited { code: 0 }) => tr!(l, "运行了 {command}（{secs} 秒）", "Ran {command} ({secs}s)"),
        Some(RanEnd::Exited { code }) => ran_code(command, code, r.ms, l),
        Some(RanEnd::Signaled) => tr!(l, "运行了 {command}：被信号结束", "Ran {command}: ended by a signal"),
        Some(RanEnd::TimedOut) => tr!(l, "运行了 {command}：超时，停掉了", "Ran {command}: timed out and stopped"),
        Some(RanEnd::Stopped) => tr!(l, "运行了 {command}：中途停掉了", "Ran {command}: stopped midway"),
    }
}

/// A command as one line shows it: its first line, clipped to `COMMAND_SHOWN` characters, and
/// 「…」 when there is more. The whole command is the row's `detail`.
fn command_line(command: &str) -> String {
    let mut lines = command.trim().lines();
    let first = lines.next().unwrap_or_default().trim_end();
    let shown: String = first.chars().take(COMMAND_SHOWN).collect();
    if shown.len() < first.len() || lines.next().is_some() { format!("{shown} …") } else { shown }
}

/// How many characters of a command's first line a line shows.
const COMMAND_SHOWN: usize = 60;

/// The whole command where the line shows only part of it: the row's `detail`, shown on hover.
fn ran_detail(r: &RanLog) -> Option<&str> {
    let command = r.command.trim();
    (command_line(command) != command).then_some(command)
}

/// What a wake's commands did, as one chip under the reply says it: one command as its own line,
/// more as how many ran and how many did not end well, each listed in `detail`.
fn ran_chip(rows: &[&RanLog], l: Lang) -> (String, Option<String>) {
    if let [r] = rows {
        return (ran_line(r, l), ran_detail(r).map(str::to_string));
    }
    let n = rows.len();
    let secs = (rows.iter().map(|r| r.ms).sum::<i64>() + 500) / 1000;
    let text = match rows.iter().filter(|r| r.end != Some(RanEnd::Exited { code: 0 })).count() {
        0 => tr!(l, "运行了 {n} 条命令（共 {secs} 秒）", "Ran {n} commands ({secs}s in all)"),
        bad => tr!(
            l,
            "运行了 {n} 条命令，{bad} 条没正常结束（共 {secs} 秒）",
            "Ran {n} commands, {bad} not ending well ({secs}s in all)"
        ),
    };
    (text, Some(rows.iter().map(|r| ran_line(r, l)).collect::<Vec<_>>().join("\n")))
}

/// What an activity row is about, as the activity page's column names it; none for a collection.
pub(super) fn kind_label(kind: ActivityKind, l: Lang) -> Option<String> {
    Some(match kind {
        ActivityKind::Wiki | ActivityKind::Suggested => "Wiki".to_string(),
        ActivityKind::FollowUp | ActivityKind::FollowUpChanged | ActivityKind::FollowUpClosed => {
            tr!(l, "跟进", "Follow-up")
        }
        ActivityKind::Brief
        | ActivityKind::BriefNothing
        | ActivityKind::RoutineChanged
        | ActivityKind::RoutineDrafted => {
            tr!(l, "简报", "Brief")
        }
        ActivityKind::Revisited => tr!(l, "回看", "Revisit"),
        ActivityKind::Collected => tr!(l, "收集", "Collecting"),
        ActivityKind::Dispatched
        | ActivityKind::Drafted
        | ActivityKind::Relayed
        | ActivityKind::Answered
        | ActivityKind::Stopped
        | ActivityKind::Retried
        | ActivityKind::LoopWoken => {
            tr!(l, "转交", "Handoffs")
        }
        ActivityKind::TidyLooked | ActivityKind::Tidied => tr!(l, "收拾文件夹", "Tidy Folders"),
        ActivityKind::Used => tr!(l, "资源库", "Library"),
        ActivityKind::Ran => "Shell".to_string(),
        ActivityKind::GaveFile => tr!(l, "文件", "Files"),
        ActivityKind::Organized | ActivityKind::NothingNew | ActivityKind::Tried | ActivityKind::Checked => {
            return None;
        }
    })
}

/// What undoing a row of `kind` is called, and what it says once done: a run sent out is stopped,
/// what it did by then stays.
fn undo_words(kind: ActivityKind, l: Lang) -> Value {
    match kind {
        ActivityKind::Dispatched => json!({ "do": tr!(l, "停止", "Stop"), "done": tr!(l, "已停止", "Stopped") }),
        _ => json!({ "do": tr!(l, "撤销", "Undo"), "done": tr!(l, "已撤销", "Undone") }),
    }
}

/// What one wake kept, as a reply shows it under its text: each change of the wiki, each
/// follow-up, to undo where it can be (`can_undo`). What it did to records has cards and lines of its own
/// (`handed`).
pub(super) fn kept(entries: &[&Activity], can_undo: impl Fn(&Activity) -> bool, l: Lang) -> Vec<Value> {
    // Commands are many and cannot be undone: one chip says what they all did, where the first was.
    let ran: Vec<&RanLog> = entries
        .iter()
        .filter_map(|e| match &e.data {
            ActivityData::Ran(r) => Some(r),
            _ => None,
        })
        .collect();
    let first_ran = entries.iter().position(|e| matches!(e.data, ActivityData::Ran(_)));
    entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let label = kind_label(e.kind(), l)?;
            let (text, detail) = match &e.data {
                // A draft that waits is a card of its own; what became of it is said where it did.
                ActivityData::Drafted(_)
                | ActivityData::Dispatched(_)
                | ActivityData::Relayed(_)
                | ActivityData::Answered(_)
                | ActivityData::Stopped(_)
                | ActivityData::Retried(_)
                | ActivityData::LoopWoken(_)
                // The files of an answer are listed under it, those that did not go too.
                | ActivityData::GaveFile(_) => return None,
                ActivityData::Ran(_) if Some(i) != first_ran => return None,
                ActivityData::Ran(_) => ran_chip(&ran, l),
                ActivityData::Wiki(w) => {
                    (tr!(l, "「{}」{}", "{}: {}", crate::wiki::store::title(&w.page), w.line), None)
                }
                ActivityData::Suggested(g) => (tr!(l, "建议改「{}」：{}", "Suggests in {}: {}", g.page, g.text), None),
                ActivityData::FollowUp(f) => (f.text.clone(), None),
                ActivityData::FollowUpChanged(c) => (tr!(l, "改了：{}", "Changed: {}", c.text), None),
                ActivityData::FollowUpClosed(c) => (tr!(l, "关掉：{}", "Closed: {}", c.text), None),
                _ => (activity_line(e, l), None),
            };
            Some(json!({
                "id": e.id,
                "label": label,
                "text": text,
                "detail": detail,
                "canUndo": can_undo(e),
                "undone": e.undone_at.is_some(),
                "undo": undo_words(e.kind(), l),
            }))
        })
        .collect()
}

impl Steward {
    /// The drafts among `entries` whose routine is still there, by the row's id: the routine and the draft,
    /// which was kept in the row's moment.
    fn drafts_opened<'a>(
        &self,
        entries: &'a [Activity],
        routines: &[Routine],
    ) -> Result<std::collections::HashMap<&'a str, (i64, String)>> {
        let mut out = std::collections::HashMap::new();
        for r in routines.iter().filter(|r| r.state.kept()) {
            let of_it: Vec<&Activity> = entries
                .iter()
                .filter(|e| matches!(&e.data, ActivityData::RoutineDrafted(d) if d.routine == r.n))
                .collect();
            if of_it.is_empty() {
                continue;
            }
            let drafts = self.k.db.routine_drafts(r.n, ACTIVITY_MAX)?;
            for e in of_it {
                if let Some((id, _)) = drafts.iter().find(|(_, at)| *at == e.at) {
                    out.insert(e.id.as_str(), (r.n, id.clone()));
                }
            }
        }
        Ok(out)
    }

    /// 操作记录: what it did, by day, newest first, with the briefs it wrote; each row with what
    /// can be done about it (undo it, see the brief while it is kept).
    pub(super) fn activity_page(
        &self,
        entries: &[Activity],
        briefs: &[crate::store::Message],
        routines: &[Routine],
        c: &Clock,
        l: Lang,
    ) -> Result<Value> {
        let look = self.undo_look();
        let drafts = self.drafts_opened(entries, routines)?;
        let rows: Vec<(i64, Value)> = entries
            .iter()
            .filter_map(|e| {
                let kind = kind_label(e.kind(), l)?;
                if let ActivityData::Brief(brief) = &e.data {
                    let id = brief.brief.as_str();
                    let wrote = tr!(l, "写了{}", "Wrote {}", crate::briefs::title(e.at, c, l).to_lowercase());
                    let kept = briefs.iter().any(|b| b.id == id);
                    let line = if kept { wrote } else { tr!(l, "{wrote}（已删除）", "{wrote} (deleted)") };
                    return Some((
                        e.at,
                        json!({ "id": e.id, "at": c.time(e.at), "kind": kind, "line": line,
                                "action": kept.then_some("brief"), "target": kept.then_some(id), "undone": false }),
                    ));
                }
                let line = activity_line(e, l);
                let detail = match &e.data {
                    ActivityData::Ran(r) => ran_detail(r),
                    ActivityData::GaveFile(f) => f.path.as_deref(),
                    _ => None,
                };
                let draft = drafts.get(e.id.as_str());
                let (action, target) = match (draft, self.undo_blocked(e, &look)) {
                    (Some((_, id)), _) => (Some("routine"), Some(id.clone())),
                    (None, None) => (Some("undo"), Some(e.id.clone())),
                    (None, Some(_)) => (None, None),
                };
                Some((
                    e.at,
                    json!({ "id": e.id, "at": c.time(e.at), "kind": kind, "line": line, "detail": detail,
                            "action": action, "target": target, "routine": draft.map(|(n, _)| n), "undone": e.undone_at.is_some(), "undo": undo_words(e.kind(), l) }),
                ))
            })
            .collect();
        let mut days: Vec<(String, Vec<Value>)> = vec![];
        for (at, row) in rows {
            let day = c.day(at, l);
            match days.last_mut() {
                Some((d, rows)) if *d == day => rows.push(row),
                _ => days.push((day, vec![row])),
            }
        }
        Ok(json!(days.into_iter().map(|(day, rows)| json!({ "day": day, "rows": rows })).collect::<Vec<_>>()))
    }
}
