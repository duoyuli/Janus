//! The daily brief. At the person's time, once a look has made follow-ups and the wiki of what
//! came in, Janus asks the conversation's agent for it, with what it gathered since the last
//! brief (`ask_brief`): how the follow-ups changed and which are due soon, the wiki's changed
//! pages and latest journal pages. The agent's answer to that ask is the brief: kept, logged, and
//! sent to a chat channel when the person chose so (`keep_brief`); it stays in the agent's context like
//! any answer.
//!
//! Every brief is kept, for looking back. The page shows one at a time with what came in for it,
//! what its run did, and what happened after it until the next one: the follow-ups noted then
//! and how many are done, what the person told it. Under the latest one Janus lists, without the
//! model, what the person may act on: the follow-ups that can go to a project, the suggestions on
//! what they wrote in the wiki, and what changed in the wiki.

use crate::Steward;
use crate::agent::conversation::Asked;
use crate::agent::work::Job;
use crate::store::StewardDb;
use crate::store::activity::{Activity, ActivityData, ActivityKind, BriefLog, SourceCount, Timed};
use crate::store::channels::ChannelsDb;
use crate::store::wiki::FollowUpState;
use crate::store::wiki::WikiDb;
use crate::store::{Message, MessageKind, Via};
use crate::view::joined;
use crate::wiki::page::parse;
use anyhow::{Result, bail};
use janus_base::lang::Lang;
use janus_base::text::Clock;
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use janus_kernel::when::Try;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

const DAY_MS: i64 = 24 * 3600 * 1000;

/// A brief's name by its day: 「今天的简报」, 「12月1日的简报」.
pub(super) fn title(at: i64, c: &Clock, l: Lang) -> String {
    let day = c.day_within(at, l);
    if c.day_within(c.now, l) == day {
        return tr!(l, "今天的简报", "Today's brief");
    }
    tr!(l, "{day}的简报", "The brief of {day}")
}

/// The list of briefs, newest first: the day, the weekday, and its first line.
pub(super) fn brief_list(briefs: &[Message], c: &Clock, l: Lang) -> Vec<Value> {
    briefs
        .iter()
        .map(|b| {
            let first = b
                .text
                .lines()
                .map(|s| s.trim_start_matches(['#', '-', '*', ' ']))
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            json!({
                "id": b.id,
                "day": c.day(b.at, l),
                "weekday": c.weekday(b.at, l),
                "first": janus_base::text::one_line(first, 60),
            })
        })
        .collect()
}

/// `text` without a heading at its top that only says it is the brief, and of what day: a model may write
/// one though it is told not to. None when it has none, or it is not sure to be over all of it. Version 174
/// takes it from the briefs before by the same rule (`steps/steward_briefs.rs` of janus-migrations).
fn untitled(text: &str) -> Option<&str> {
    let (first, rest) = text.trim_start().split_once('\n')?;
    let (first, rest) = (first.trim(), rest.trim_start());
    let level = heading_level(first)?;
    let mut left = first.to_lowercase();
    // One with a time in it is about something at that time.
    if rest.is_empty() || left.contains([':', '：']) {
        return None;
    }
    let brief = left.contains("简报") || left.contains("brief");
    // A day alone may be over a part of it as well: only the one heading of the highest level is a title.
    let day = level == 1 && is_a_day(&left) && !rest.lines().any(|line| heading_level(line.trim()) == Some(1));
    for word in TITLE_WORDS {
        left = left.replace(word, "");
    }
    ((brief || day) && !left.contains(char::is_alphabetic)).then_some(rest)
}

/// How deep a heading `line` is, a bold line under all of them; none when it is no heading.
fn heading_level(line: &str) -> Option<usize> {
    let marks = line.chars().take_while(|c| *c == '#').count();
    match marks {
        0 => (line.len() > 4 && line.starts_with("**") && line.ends_with("**")).then_some(7),
        1..=6 if line[marks..].starts_with(' ') => Some(marks),
        _ => None,
    }
}

/// Whether `line`, in small letters, names one day and no other number: its month and its day, with or
/// without the year.
fn is_a_day(line: &str) -> bool {
    let numbers: Vec<u32> =
        line.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).map(|n| n.parse().unwrap_or(0)).collect();
    let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let (year, day) = (|n: u32| (1900..2200).contains(&n), |n: u32| (1..=31).contains(&n));
    if months.iter().any(|m| line.contains(m)) {
        return matches!(numbers[..], [d] if day(d)) || matches!(numbers[..], [d, y] if day(d) && year(y));
    }
    let month = |n: u32| (1..=12).contains(&n);
    match numbers[..] {
        [y, m, d] => year(y) && month(m) && day(d),
        [m, d] => month(m) && day(d) && (line.contains('月') || line.contains('/') || line.contains('-')),
        _ => false,
    }
}

/// The words such a heading is made of, a longer one before one it holds.
const TITLE_WORDS: &[&str] = &[
    "简报",
    "今天的",
    "今日",
    "今天",
    "每日",
    "星期",
    "周",
    "年",
    "月",
    "日",
    "一",
    "二",
    "三",
    "四",
    "五",
    "六",
    "today's",
    "today’s",
    "briefing",
    "brief",
    "daily",
    "the",
    "for",
    "of",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "mon",
    "tue",
    "wed",
    "thu",
    "fri",
    "sat",
    "sun",
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "sept",
    "sep",
    "oct",
    "nov",
    "dec",
];

/// How far ahead a follow-up counts as due soon for the brief.
const DUE_SOON_MS: i64 = 2 * DAY_MS;

impl Steward {
    /// Today's brief to begin now, when it is due: its time has come, and today none was written
    /// (even one deleted since) and none is asked for and waiting. One missed, that failed or was
    /// cut off is made up for once when Janus is opened, while it is still that day
    /// (`janus_kernel::when`); the next is tomorrow's, or by hand.
    pub(super) fn brief_due(&self, s: &crate::Settings) -> Result<Option<Try>> {
        let Some(slot) = self.brief_slot(s)?.filter(|_| !self.state.briefing.is_up()) else { return Ok(None) };
        let tried = self.k.db.last_tried(Timed::Brief)?;
        Ok(self.k.opening.due(slot, None, tried.as_ref()))
    }

    /// The time of today's brief, once it has come and while none was written today.
    pub(super) fn brief_slot(&self, s: &crate::Settings) -> Result<Option<i64>> {
        if !s.brief_on {
            return Ok(None);
        }
        let at = s.brief_at.get();
        let (midnight, minute) = self.k.clock().today();
        // Written today, before its time too: the person asked for it early.
        let written = self.k.db.latest_activity(ActivityKind::Brief)?.is_some_and(|e| e.at >= midnight);
        Ok((minute >= at && !written).then_some(midnight + at * 60 * 1000))
    }

    /// The minute's check found the brief due: ask for it, and let the answer come on its own,
    /// holding its `place` among what Janus does on its own till then.
    pub(super) fn ask_brief(self: &Arc<Self>, place: Option<janus_kernel::auto::Place>) -> Result<()> {
        if let Some(asked) = self.brief_asked()? {
            tokio::spawn(async move {
                let _place = place;
                janus_base::config::logged(asked.answer().await.map(drop), "brief not written");
            });
        }
        Ok(())
    }

    /// The person asks for the brief now: asked at once, and its id comes back once written.
    pub async fn steward_brief(self: &Arc<Self>) -> Result<Value> {
        self.steward_set_up()?;
        let Some(asked) = self.brief_asked()? else { bail!("正在写简报，等这一份写完") };
        let answer = asked.answer().await?;
        Ok(json!({ "id": answer.map(|a| a.reply.id) }))
    }

    /// Put the ask for the brief in the conversation's line, with what Janus gathered since the
    /// last one; none while one is asked and not answered.
    fn brief_asked(self: &Arc<Self>) -> Result<Option<Asked>> {
        // Held by the ask in line: let go once it is answered or leaves the line, however that
        // ends, even when the person's request went away first.
        let Some(briefing) = self.state.briefing.raise() else { return Ok(None) };
        let l = self.k.language();
        // Since the brief before today's: one written again today covers the whole day again.
        let (midnight, _) = self.k.clock().today();
        let since = self.k.db.brief_before(midnight)?.map(|b| b.at).unwrap_or_else(|| now_ms() - DAY_MS);
        let materials = self.brief_materials(since, l)?;
        let ask = Message {
            id: new_id("b"),
            kind: MessageKind::Brief,
            text: crate::agent::prompts::brief(l, &materials),
            at: now_ms(),
            via: Via::App,
            images: vec![],
            looked: vec![],
            calls: vec![],
            pages: vec![],
        };
        Ok(Some(self.steward_ask(&ask, || true, Some(briefing))))
    }

    /// What Janus gathers for the brief since `since` (the last brief): how the follow-ups
    /// changed, those due within two days or overdue, the wiki's changed pages and the latest
    /// journal pages. A follow-up the person settled (done, ignored, deleted) is left out: it
    /// is not brought up again.
    pub(super) fn brief_materials(&self, since: i64, l: Lang) -> Result<String> {
        let c = self.k.clock();
        let now = c.now;
        let none = || tr!(l, "- 没有", "- none");
        let settled = |id: &str| -> Result<bool> { Ok(self.k.db.follow_up(id)?.is_none_or(|f| f.state().by_person())) };
        let mut changed: Vec<String> = vec![];
        for e in self.k.db.activity_between(since, now + 1)?.iter().filter(|e| e.undone_at.is_none()) {
            let follow_up = match &e.data {
                ActivityData::FollowUp(f) => &f.follow_up,
                ActivityData::FollowUpChanged(f) => &f.follow_up,
                ActivityData::FollowUpClosed(f) => &f.follow_up,
                _ => continue,
            };
            if settled(follow_up)? {
                continue;
            }
            changed.push(match &e.data {
                ActivityData::FollowUp(f) => tr!(l, "- 记了：{}", "- noted: {}", f.text),
                ActivityData::FollowUpChanged(f) => tr!(l, "- 改了：{}（{}）", "- changed: {} ({})", f.text, f.why),
                ActivityData::FollowUpClosed(f) => tr!(l, "- 关掉了：{}（{}）", "- closed: {} ({})", f.text, f.why),
                _ => continue,
            });
        }
        let due: Vec<String> = self
            .k
            .db
            .follow_ups(now)?
            .iter()
            .filter(|f| f.is_open() && f.due.is_some_and(|d| d <= now + DUE_SOON_MS))
            .map(|f| {
                let when = c.format(f.due.unwrap_or_default(), "%Y-%m-%d %H:%M");
                match f.due.is_some_and(|d| d < now) {
                    true => tr!(l, "- {}（截止 {when}，已过）", "- {} (due {when}, past)", f.text),
                    false => tr!(l, "- {}（截止 {when}）", "- {} (due {when})", f.text),
                }
            })
            .collect();
        let store = self.wiki();
        let mut seen: Vec<String> = vec![];
        let mut pages: Vec<String> = vec![];
        // Newest first: a page is as it stands, or as it was when it was taken out.
        for commit in store.log_between(since, now + 1) {
            for p in commit.pages {
                if seen.contains(&p) {
                    continue;
                }
                let text = store.read(&p).ok().flatten().map(|p| p.text);
                let text = text.or_else(|| store.show(&format!("{}^", commit.sha), &p));
                if !text.is_some_and(|t| parse(&t).private) {
                    pages.push(p.clone());
                }
                seen.push(p);
            }
        }
        let pages: Vec<String> = pages.iter().map(|p| format!("- {}", crate::wiki::store::title(p))).collect();
        let journal: Vec<String> = [now - DAY_MS, now]
            .map(|t| c.format(t, "%Y-%m-%d"))
            .into_iter()
            .filter(|d| store.pages().iter().any(|p| crate::wiki::store::title(&p.name) == *d))
            .collect();
        let list = |v: Vec<String>| if v.is_empty() { none() } else { v.join("\n") };
        let journal = match journal.is_empty() {
            true => tr!(l, "没有", "none"),
            false => journal.join(&tr!(l, "、", ", ")),
        };
        Ok(tr!(
            l,
            "上一份简报以来（{}）跟进的变化：\n{}\n\n两天内到期或已过期的跟进：\n{}\n\nWiki 改过的页：\n{}\n\n最近的日记页（用 read_page 读）：{journal}",
            "How the follow-ups changed since the last brief ({}):\n{}\n\nFollow-ups due within two days or past due:\n{}\n\nWiki pages changed:\n{}\n\nThe latest journal pages (read them with read_page): {journal}",
            c.format(since, "%Y-%m-%d %H:%M"),
            list(changed),
            list(due),
            list(pages)
        ))
    }

    /// Keep `m`, the agent's answer to the ask for the brief, as the brief: with how much came in
    /// for it since the brief before today's (items go, the count stays), logged, and on its way to a channel
    /// when the person chose so.
    pub(super) fn keep_brief(&self, m: &Message) -> Result<()> {
        // A day has one brief: today's written again takes the earlier one's place.
        let (midnight, _) = self.k.clock().today();
        self.k.db.drop_briefs_since(midnight)?;
        let from = self.k.db.brief_before(midnight)?.map(|b| b.at).unwrap_or(m.at - DAY_MS);
        let names: HashMap<String, String> = self
            .k
            .db
            .list::<crate::Source>()?
            .into_iter()
            .map(|s| (s.id.clone(), s.label(self.k.language())))
            .collect();
        let collected: Vec<SourceCount> = self
            .k
            .db
            .item_counts(from, m.at + 1)?
            .into_iter()
            .map(|(source, count)| {
                let name = names.get(&source).cloned().unwrap_or_default();
                SourceCount { source, name, count: count as usize }
            })
            .collect();
        // The page and the channels name it over its words, so a title of its own would say it twice.
        self.k.db.add_message(&Message { text: untitled(&m.text).unwrap_or(&m.text).to_string(), ..m.clone() })?;
        self.k.db.add_activity(&Activity::new(
            ActivityData::Brief(BriefLog { brief: m.id.clone(), collected }),
            None,
            m.at,
        ))?;
        self.brief_written(&m.id)?;
        self.note_failure(Job::Brief, None);
        self.steward_changed();
        Ok(())
    }

    /// The brief `id` (the latest when none or unknown), or none when there is no brief.
    pub(super) fn brief_detail(
        &self,
        briefs: &[Message],
        id: Option<&str>,
        names: &HashMap<&str, String>,
        c: &Clock,
        l: Lang,
    ) -> Result<Value> {
        let Some(i) = id.and_then(|id| briefs.iter().position(|b| b.id == id)).or((!briefs.is_empty()).then_some(0))
        else {
            return Ok(Value::Null);
        };
        let b = &briefs[i];
        let (newer, older) = (i.checked_sub(1).map(|j| &briefs[j]), briefs.get(i + 1));
        let end = newer.map(|n| n.at).unwrap_or(i64::MAX);
        let start = older.map(|o| o.at).unwrap_or(b.at - DAY_MS);

        // What came in for it since the brief before, as its activity row kept it.
        let collected = self.k.db.activity_between(b.at, b.at + 1)?.into_iter().find_map(|e| match e.data {
            ActivityData::Brief(brief) if brief.brief == b.id => Some(brief.collected),
            _ => None,
        });
        let mut read: Vec<(String, usize)> = vec![];
        for c in collected.unwrap_or_default() {
            let name = names.get(c.source.as_str()).cloned().unwrap_or(c.name);
            read.push((name, c.count));
        }
        let total: usize = read.iter().map(|(_, n)| n).sum();
        let read = (!read.is_empty()).then(|| {
            let parts: Vec<String> = read.iter().map(|(name, n)| tr!(l, "{name} {n} 条", "{n} from {name}")).collect();
            tr!(l, "收进了 {}", "Took in {}", parts.join(&tr!(l, "、", ", ")))
        });

        // What its own run did, and what happened until the next brief.
        let after = self.k.db.activity_between(start, end)?;
        let alive = |e: &&Activity| e.undone_at.is_none();
        let by_it = |e: &&Activity| e.by.as_deref() == Some(b.id.as_str());
        let noted = after.iter().filter(alive).filter(by_it).filter(|e| e.kind() == ActivityKind::FollowUp).count();
        let result = joined(vec![(noted, tr!(l, "记了 {noted} 条跟进", "noted {noted} follow-ups"))], l)
            .map(|s| tr!(l, "这份简报{s}", "With this brief it {s}"));

        // From the brief on, with what its own run did just before it was written.
        let since: Vec<&Activity> = after.iter().filter(alive).filter(|e| e.at >= b.at || by_it(e)).collect();
        let mut lines = vec![];
        // Those the person ignored or deleted were not follow-ups.
        let noted: Vec<crate::store::wiki::FollowUp> = since
            .iter()
            .filter_map(|e| match &e.data {
                ActivityData::FollowUp(f) => self.k.db.follow_up(&f.follow_up).ok().flatten(),
                _ => None,
            })
            .filter(|f| !matches!(f.state(), FollowUpState::Dismissed | FollowUpState::Deleted))
            .collect();
        if !noted.is_empty() {
            let done = noted.iter().filter(|f| !f.is_open()).count();
            let sent = noted.iter().filter(|f| f.is_open() && f.sent.is_some()).count();
            let open = noted.len() - done - sent;
            lines.push(tr!(
                l,
                "跟进：记了 {} 条，完成 {done} 条、交出去 {sent} 条、还开着 {open} 条",
                "Follow-ups: {} noted, {done} done, {sent} passed on, {open} open",
                noted.len()
            ));
        }
        let told = since
            .iter()
            .filter(|e| matches!(&e.data, ActivityData::Wiki(w) if w.author == crate::wiki::store::Author::Relayed))
            .count();
        if told > 0 {
            lines.push(tr!(
                l,
                "你在对话里告诉它的，它写进了 Wiki {told} 次",
                "What you told it went into the wiki {told} times"
            ));
        }

        let when = format!("{} {}", c.weekday(b.at, l), c.time(b.at));
        let mut facts = vec![];
        if total > 0 {
            facts.push(match total {
                1 => tr!(l, "收进 1 条新内容", "1 new item came in"),
                _ => tr!(l, "收进 {total} 条新内容", "{total} new items came in"),
            });
        }
        if let Some(sent) = self.k.db.outbox(&b.id)? {
            facts.push(crate::view::brief_delivery(sent, l));
        }
        let meta = match facts.is_empty() {
            true => when,
            false => format!("{when} · {}", facts.join(l.pick("，", ", "))),
        };
        let (changes, changed) = self.wiki_changes(start, end, c, l);
        Ok(json!({
            "id": b.id,
            "title": title(b.at, c, l),
            "at": c.time(b.at),
            // When it was written, how much came in for it and how it went to a channel; where that came from.
            "meta": meta,
            "metaDetail": read,
            "text": b.text,
            "result": result,
            "after": lines,
            // What changed in the wiki in its time, and, under the latest brief, what waits on
            // the person: follow-ups a project can take, suggestions on what they wrote.
            "changes": changes,
            "changesLine": (changed > 0).then(|| tr!(l, "Wiki 改了 {changed} 处", "{changed} changes in the wiki")),
            "send": if newer.is_none() { self.sendable_follow_ups(c, l)? } else { vec![] },
            "review": if newer.is_none() { self.suggestion_rows(None, l)? } else { vec![] },
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::untitled;

    /// A heading that only says it is the brief and of what day goes. Any other stays, one over the first of
    /// several days or times among them, and so does a brief of nothing but its title.
    #[test]
    fn only_the_title_of_all_of_it_goes() {
        for title in [
            "# 简报 · 2026-12-31",
            "## 今天的简报（12 月 31 日，周四）",
            "**每日简报**",
            "# Daily Brief — Thursday, December 31",
            "# 12/31",
            "# 2026 年 12 月 31 日 星期四",
            "# Thursday, December 31, 2026",
        ] {
            let text = format!("{title}\n\n## 今天\n- 回复接口文档");
            assert_eq!(untitled(&text), Some("## 今天\n- 回复接口文档"), "{title}");
        }
        for kept in [
            "## 今天要做的\n- 一",
            "简报：今天没有新东西\n再说",
            "# 简报的改版\n- 一",
            "# 简报",
            "- 12-31 交稿\n- 二",
            "## 12 月 31 日\n- 交稿\n\n## 1 月 1 日\n- 休息",
            "# 12 月 31 日\n- 交稿\n\n# 1 月 1 日\n- 休息",
            "## 12 月 31 日\n- 交稿",
            "**12 月 31 日**\n- 交稿\n\n1 月 1 日休息",
            "**今天 10:00**\n- 评审",
            "**9:30**\n- 站会\n\n**14:00**\n- 评审",
            "**10:00 Daily briefing**\n- 会议室 3",
            "# 12/31-1/2\n- 放假",
            "# 2026-12\n- 月底",
            "# 3\n- 三件事",
        ] {
            assert_eq!(untitled(kept), None, "{kept}");
        }
    }
}
