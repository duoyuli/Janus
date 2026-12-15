//! The daily brief. At the person's time, once a look has made follow-ups and the wiki of what
//! came in, Janus asks the conversation's agent for it, with what it gathered since the last
//! brief (`ask_brief`): how the follow-ups changed and which are due soon, the wiki's changed
//! pages and latest journal pages. The agent's answer to that ask is the brief: kept, logged, and
//! sent to WeChat when the person chose so (`keep_brief`); it stays in the agent's context like
//! any answer.
//!
//! Every brief is kept, for looking back. The page shows one at a time with what came in for it,
//! what its run did, and what happened after it until the next one: the follow-ups noted then
//! and how many are done, what the person told it. Under the latest one Janus lists, without the
//! model, what the person may act on: the follow-ups that can go to a team, the suggestions on
//! what they wrote in the wiki, and what changed in the wiki.
// @project-doc docs/domains/20261202-steward.md#briefs

use crate::app::App;
use crate::base::lang::{Lang, tr};
use crate::base::text::Clock;
use crate::base::util::{new_id, now_ms};
use crate::steward::agent::conversation::{Answer, Asked};
use crate::steward::agent::work::Job;
use crate::steward::store::activity::{Activity, ActivityData, ActivityKind, BriefLog, SourceCount};
use crate::steward::store::wiki::FollowUpState;
use crate::steward::store::{Message, MessageKind, Via};
use crate::steward::view::joined;
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;

const DAY_MS: i64 = 24 * 3600 * 1000;

/// A brief's name by its day: 「今天的简报」, 「12月1日的简报」.
pub(super) fn title(at: i64, c: &Clock, l: Lang) -> String {
    let day = c.day(at, l);
    if c.day(c.now, l) == day {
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
                "first": crate::base::text::one_line(first, 60),
            })
        })
        .collect()
}

/// How far ahead a follow-up counts as due soon for the brief.
const DUE_SOON_MS: i64 = 2 * DAY_MS;

impl App {
    /// Whether today's brief is due: its time has come, and today none was written (even one
    /// deleted since), none is asked for and waiting, and none failed (the next try is tomorrow,
    /// or by hand).
    pub(super) fn brief_due(&self, s: &crate::steward::Settings) -> Result<bool> {
        let Some(at) = s.brief_at.map(crate::steward::DayMinute::get) else { return Ok(false) };
        let (midnight, minute) = self.clock().today();
        if minute < at || self.steward.briefing.load(SeqCst) {
            return Ok(false);
        }
        let done_today = self.db.latest_activity(ActivityKind::Brief)?.is_some_and(|e| e.at >= midnight);
        let failed = self.steward.failure.lock().unwrap().get(&Job::Brief).is_some_and(|f| f.at >= midnight);
        Ok(!done_today && !failed)
    }

    /// The minute's check found the brief due: ask for it, and let the answer come on its own.
    pub(super) fn ask_brief(self: &Arc<Self>) -> Result<()> {
        if let Some(asked) = self.brief_asked()? {
            let app = self.clone();
            tokio::spawn(async move {
                crate::base::config::logged(app.brief_answer(asked).await.map(drop), "brief not written");
            });
        }
        Ok(())
    }

    /// The person asks for the brief now: asked at once, and its id comes back once written.
    pub async fn steward_brief(self: &Arc<Self>) -> Result<Value> {
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) {
            bail!("管家还没有设置好：先选模型、填密钥，并同意读取信息");
        }
        let Some(asked) = self.brief_asked()? else { bail!("正在写简报，等这一份写完") };
        let answer = self.brief_answer(asked).await?;
        Ok(json!({ "id": answer.map(|a| a.reply.id) }))
    }

    /// Put the ask for the brief in the conversation's line, with what Janus gathered since the
    /// last one; none while one is asked and not answered.
    fn brief_asked(self: &Arc<Self>) -> Result<Option<Asked>> {
        if self.steward.briefing.swap(true, SeqCst) {
            return Ok(None);
        }
        let l = self.language();
        // Since the brief before today's: one written again today covers the whole day again.
        let (midnight, _) = self.clock().today();
        let since = self.db.brief_before(midnight)?.map(|b| b.at).unwrap_or_else(|| now_ms() - DAY_MS);
        let materials = match self.brief_materials(since, l) {
            Ok(m) => m,
            Err(e) => {
                self.steward.briefing.store(false, SeqCst);
                return Err(e);
            }
        };
        let ask = Message {
            id: new_id("b"),
            kind: MessageKind::Brief,
            text: crate::steward::agent::prompts::brief(l, &materials),
            at: now_ms(),
            via: Via::App,
            images: vec![],
            looked: vec![],
            pages: vec![],
        };
        Ok(Some(self.steward_ask(&ask, || true)))
    }

    /// The answer to the ask for the brief, once there; another may be asked from then on.
    async fn brief_answer(&self, asked: Asked) -> Result<Option<Answer>> {
        let answer = asked.answer().await;
        self.steward.briefing.store(false, SeqCst);
        answer
    }

    /// What Janus gathers for the brief since `since` (the last brief): how the follow-ups
    /// changed, those due within two days or overdue, the wiki's changed pages and the latest
    /// journal pages. A follow-up the person settled (done, taken back, deleted) is left out: it
    /// is not brought up again.
    pub(super) fn brief_materials(&self, since: i64, l: Lang) -> Result<String> {
        let c = self.clock();
        let now = c.now;
        let none = || tr!(l, "- 没有", "- none");
        let settled = |id: &str| -> Result<bool> { Ok(self.db.follow_up(id)?.is_none_or(|f| f.state.by_person())) };
        let mut changed: Vec<String> = vec![];
        for e in self.db.activity_between(since, now + 1)?.iter().filter(|e| e.undone_at.is_none()) {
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
        let mut pages: Vec<String> = vec![];
        for commit in store.log_between(since, now + 1) {
            for p in commit.pages {
                if !pages.contains(&p) {
                    pages.push(p);
                }
            }
        }
        let pages: Vec<String> = pages.iter().map(|p| format!("- {}", crate::steward::wiki::store::title(p))).collect();
        let journal: Vec<String> = [now - DAY_MS, now]
            .map(|t| c.format(t, "%Y-%m-%d"))
            .into_iter()
            .filter(|d| store.pages().iter().any(|p| crate::steward::wiki::store::title(&p.name) == *d))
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
    /// for it since the brief before today's (items go, the count stays), logged, and on its way to WeChat
    /// when the person chose so.
    pub(super) fn keep_brief(&self, m: &Message) -> Result<()> {
        // A day has one brief: today's written again takes the earlier one's place.
        let (midnight, _) = self.clock().today();
        self.db.drop_briefs_since(midnight)?;
        let from = self.db.brief_before(midnight)?.map(|b| b.at).unwrap_or(m.at - DAY_MS);
        let names: HashMap<String, String> = self
            .db
            .list::<crate::steward::Source>()?
            .into_iter()
            .map(|s| (s.id.clone(), s.label(self.language())))
            .collect();
        let collected: Vec<SourceCount> = self
            .db
            .item_counts(from, m.at + 1)?
            .into_iter()
            .map(|(source, count)| {
                let name = names.get(&source).cloned().unwrap_or_default();
                SourceCount { source, name, count: count as usize }
            })
            .collect();
        self.db.add_message(m)?;
        self.db.add_activity(&Activity::new(
            ActivityData::Brief(BriefLog { brief: m.id.clone(), collected }),
            None,
            m.at,
        ))?;
        self.wechat_brief_written(&m.id)?;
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
        let collected = self.db.activity_between(b.at, b.at + 1)?.into_iter().find_map(|e| match e.data {
            ActivityData::Brief(brief) if brief.brief == b.id => Some(brief.collected),
            _ => None,
        });
        let mut read: Vec<(String, usize)> = vec![];
        for c in collected.unwrap_or_default() {
            let name = names.get(c.source.as_str()).cloned().unwrap_or(c.name);
            read.push((name, c.count));
        }
        let read = (!read.is_empty()).then(|| {
            let parts: Vec<String> = read.iter().map(|(name, n)| tr!(l, "{name} {n} 条", "{n} from {name}")).collect();
            tr!(l, "收进了 {}", "Took in {}", parts.join(&tr!(l, "、", ", ")))
        });

        // What its own run did, and what happened until the next brief.
        let after = self.db.activity_between(start, end)?;
        let alive = |e: &&Activity| e.undone_at.is_none();
        let by_it = |e: &&Activity| e.by.as_deref() == Some(b.id.as_str());
        let noted = after.iter().filter(alive).filter(by_it).filter(|e| e.kind() == ActivityKind::FollowUp).count();
        let result = joined(vec![(noted, tr!(l, "记了 {noted} 条跟进", "noted {noted} follow-ups"))], l)
            .map(|s| tr!(l, "这份简报{s}", "With this brief it {s}"));

        // From the brief on, with what its own run did just before it was written.
        let since: Vec<&Activity> = after.iter().filter(alive).filter(|e| e.at >= b.at || by_it(e)).collect();
        let mut lines = vec![];
        // Those the person took back or deleted were not follow-ups.
        let noted: Vec<crate::steward::store::wiki::FollowUp> = since
            .iter()
            .filter_map(|e| match &e.data {
                ActivityData::FollowUp(f) => self.db.follow_up(&f.follow_up).ok().flatten(),
                _ => None,
            })
            .filter(|f| !matches!(f.state, FollowUpState::Dismissed | FollowUpState::Deleted))
            .collect();
        if !noted.is_empty() {
            let done = noted.iter().filter(|f| !f.is_open()).count();
            let sent = noted.iter().filter(|f| f.is_open() && f.run.is_some()).count();
            let open = noted.len() - done - sent;
            lines.push(tr!(
                l,
                "跟进：记了 {} 条，完成 {done} 条、派给团队 {sent} 条、还开着 {open} 条",
                "Follow-ups: {} noted, {done} done, {sent} passed to a team, {open} open",
                noted.len()
            ));
        }
        let told = since
            .iter()
            .filter(|e| matches!(&e.data, ActivityData::Wiki(w) if w.author == crate::steward::wiki::store::Author::Relayed))
            .count();
        if told > 0 {
            lines.push(tr!(
                l,
                "你在对话里告诉它的，它写进了 Wiki {told} 次",
                "What you told it went into the wiki {told} times"
            ));
        }

        let when = format!("{} {}", c.weekday(b.at, l), c.time(b.at));
        let meta = match read {
            Some(r) => format!("{when} · {r}"),
            None => when,
        };
        Ok(json!({
            "id": b.id,
            "title": title(b.at, c, l),
            "at": c.time(b.at),
            "meta": meta,
            "text": b.text,
            // Whether it went to WeChat; none when it was not to go there.
            "sent": self.db.outbox(&b.id)?.map(|(d, _)| crate::steward::view::brief_delivery(d, l)),
            "result": result,
            "after": lines,
            // What changed in the wiki in its time, and, under the latest brief, what waits on
            // the person: follow-ups a team can take, suggestions on what they wrote.
            "changes": self.wiki_changes(start, end, c, l),
            "send": if newer.is_none() { self.sendable_follow_ups(c, l)? } else { vec![] },
            "review": if newer.is_none() { self.suggestion_rows(None, l)? } else { vec![] },
        }))
    }
}
