//! The steward's activity log as the app shows it: what each row says it did, which kinds it
//! keeps, and a page of rows with whether each can still be undone.

use super::*;

/// What activity row `e` says it did. Whether it can be undone now is `App::undo_blocked`.
pub(super) fn activity_line(e: &Activity, l: Lang) -> String {
    match &e.data {
        ActivityData::Wiki(w) => {
            let who = match w.author {
                Author::Steward => tr!(l, "改了", "Changed"),
                Author::Person | Author::Relayed => tr!(l, "你改了", "You changed"),
                Author::Sync => tr!(l, "同步了", "Synced"),
            };
            let page = crate::steward::wiki::store::title(&w.page);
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
        ActivityData::Dispatched(d) => tr!(l, "交给「{}」团队：{}", "Dispatched to the {} team: {}", d.team, d.goal),
        ActivityData::Drafted(d) => tr!(
            l,
            "起草了给「{}」团队的目标（草稿 {}）：{}，等你确认",
            "Drafted a goal for the {} team (draft {}): {}, for your go",
            d.team,
            d.code,
            d.goal
        ),
        ActivityData::Relayed(r) => tr!(l, "转给「{}」团队：{}", "Passed on to the {} team: {}", r.team, r.text),
        ActivityData::Answered(a) => {
            tr!(l, "替你回复了「{}」团队的 #{}：{}", "Replied to the {} team's #{} for you: {}", a.team, a.n, a.answer)
        }
        ActivityData::Stopped(s) => tr!(l, "停止了「{}」团队的任务", "Stopped the {} team's run", s.team),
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
                    format!("{} · {}{times}{failed}", t.server, t.tool)
                })
                .collect::<Vec<_>>()
                .join(l.pick("、", ", "));
            if u.code {
                tr!(l, "运行了一段代码，用了 {tools}", "Ran a script that used {tools}")
            } else {
                tr!(l, "用了 {tools}", "Used {tools}")
            }
        }
        ActivityData::Ran(r) => {
            let secs = (r.ms + 500) / 1000;
            use crate::steward::store::activity::RanEnd;
            match r.end {
                RanEnd::Exited { code: 0 } => tr!(l, "运行了 {}（{secs} 秒）", "Ran {} ({secs}s)", r.command),
                RanEnd::Exited { code } => {
                    tr!(l, "运行了 {}：退出码 {code}（{secs} 秒）", "Ran {}: exit code {code} ({secs}s)", r.command)
                }
                RanEnd::Signaled => tr!(l, "运行了 {}：被信号结束", "Ran {}: ended by a signal", r.command),
                RanEnd::TimedOut => tr!(l, "运行了 {}：超时，停掉了", "Ran {}: timed out and stopped", r.command),
                RanEnd::Stopped => tr!(l, "运行了 {}：中途停掉了", "Ran {}: stopped midway", r.command),
            }
        }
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

/// What an activity row is about, as the activity page's column names it; none for a collection.
pub(super) fn kind_label(kind: ActivityKind, l: Lang) -> Option<String> {
    Some(match kind {
        ActivityKind::Wiki | ActivityKind::Suggested => "Wiki".to_string(),
        ActivityKind::FollowUp | ActivityKind::FollowUpChanged | ActivityKind::FollowUpClosed => {
            tr!(l, "跟进", "Follow-up")
        }
        ActivityKind::Brief => tr!(l, "简报", "Brief"),
        ActivityKind::Revisited => tr!(l, "回看", "Revisit"),
        ActivityKind::Collected => tr!(l, "收集", "Collecting"),
        ActivityKind::Dispatched
        | ActivityKind::Drafted
        | ActivityKind::Relayed
        | ActivityKind::Answered
        | ActivityKind::Stopped => {
            tr!(l, "团队", "Teams")
        }
        ActivityKind::TidyLooked | ActivityKind::Tidied => tr!(l, "收拾文件夹", "Tidy Folders"),
        ActivityKind::Used => tr!(l, "资源库", "Library"),
        ActivityKind::Ran => "Shell".to_string(),
        ActivityKind::Organized => return None,
    })
}

/// What one wake kept, as a reply shows it under its text: each change of the wiki, each
/// follow-up, to undo where it can be (`can_undo`).
pub(super) fn kept(entries: &[&Activity], can_undo: impl Fn(&Activity) -> bool, l: Lang) -> Vec<Value> {
    entries
        .iter()
        .filter_map(|e| {
            let label = kind_label(e.kind(), l)?;
            let text = match &e.data {
                ActivityData::Wiki(w) => format!("「{}」{}", crate::steward::wiki::store::title(&w.page), w.line),
                ActivityData::Suggested(g) => tr!(l, "建议改「{}」：{}", "Suggests in {}: {}", g.page, g.text),
                ActivityData::FollowUp(f) => f.text.clone(),
                ActivityData::FollowUpChanged(c) => tr!(l, "改了：{}", "Changed: {}", c.text),
                ActivityData::FollowUpClosed(c) => tr!(l, "关掉：{}", "Closed: {}", c.text),
                _ => activity_line(e, l),
            };
            Some(json!({
                "id": e.id,
                "label": label,
                "text": text,
                "canUndo": can_undo(e),
                "undone": e.undone_at.is_some(),
            }))
        })
        .collect()
}

impl App {
    /// 操作记录: what it did, by day, newest first, with the briefs it wrote; each row with what
    /// can be done about it (undo it, see the brief while it is kept).
    pub(super) fn activity_page(
        &self,
        entries: &[Activity],
        briefs: &[crate::steward::store::Message],
        c: &Clock,
        l: Lang,
    ) -> Result<Value> {
        let look = self.undo_look();
        let rows: Vec<(i64, Value)> = entries
            .iter()
            .filter_map(|e| {
                let kind = kind_label(e.kind(), l)?;
                if let ActivityData::Brief(brief) = &e.data {
                    let id = brief.brief.as_str();
                    let wrote = tr!(l, "写了{}", "Wrote {}", crate::steward::briefs::title(e.at, c, l).to_lowercase());
                    let kept = briefs.iter().any(|b| b.id == id);
                    let line = if kept { wrote } else { tr!(l, "{wrote}（已删除）", "{wrote} (deleted)") };
                    return Some((
                        e.at,
                        json!({ "id": e.id, "at": c.time(e.at), "kind": kind, "line": line,
                                "action": kept.then_some("brief"), "target": kept.then_some(id), "undone": false }),
                    ));
                }
                let line = activity_line(e, l);
                let (action, target) = match self.undo_blocked(e, &look) {
                    None => (Some("undo"), Some(e.id.clone())),
                    Some(_) => (None, None),
                };
                Some((
                    e.at,
                    json!({ "id": e.id, "at": c.time(e.at), "kind": kind, "line": line,
                            "action": action, "target": target, "undone": e.undone_at.is_some() }),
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
