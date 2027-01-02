//! What there is for a brief since the last one (`Gathered`): what the agent is told when it writes it, and,
//! when its time comes on its own, what says whether there is anything to write (`is_news`). Both read the same
//! gathering, so nothing wakes the agent that it is not told of. Whatever is not sure to be old is news:
//! a brief with little in it is better than one that never came.
//!
//! The next begins when the last was gathered, not when it was written, so what came while the agent wrote it
//! is in the next. What its own run did meanwhile is no news: it told of that itself, or the page shows it under it.

use crate::Steward;
use crate::connectors::Preset;
use crate::store::activity::{Activity, ActivityData};
use crate::store::tidy::TidyDb;
use crate::store::wiki::WikiDb;
use crate::store::{Item, LastBrief, StewardDb};
use crate::wiki::page::parse;
use crate::wiki::store::title;
use anyhow::Result;
use janus_base::text::{Clock, one_line};
use janus_base::{lang::Lang, tr};

const DAY_MS: i64 = 24 * 3600 * 1000;
/// How far ahead a follow-up counts as due soon for the brief.
const DUE_SOON_MS: i64 = 2 * DAY_MS;
/// The most lines of a part told of records, asks or the day; how many more there are is said.
const PART_MAX: usize = 30;

/// What Janus gathers for a brief, in lines.
pub(super) struct Gathered {
    /// When it was gathered: what comes from then on is for the next brief.
    pub(super) at: i64,
    /// Since when: the last brief's gathering, or a day back before the first.
    since: i64,
    /// How the follow-ups changed.
    changed: Vec<String>,
    /// Those due within two days or past due, told of before or not.
    due: Vec<String>,
    /// Whether one of `due` was not in the last brief, or is due today.
    due_news: bool,
    /// The wiki's pages that read otherwise than they did.
    pages: Vec<String>,
    /// The latest journal pages.
    journal: Vec<String>,
    /// The runs, chats and Loops that came to something.
    work: Vec<String>,
    /// What waits on the person that did not before.
    waits: Vec<String>,
    /// What the person's calendars and reminders have for today.
    today: Vec<String>,
}

impl Gathered {
    /// Whether there is anything a brief written now has to say that the last one did not.
    pub(super) fn is_news(&self) -> bool {
        self.due_news
            || [&self.changed, &self.pages, &self.work, &self.waits, &self.today].iter().any(|part| !part.is_empty())
    }

    /// It as the agent is told.
    pub(super) fn words(&self, c: &Clock, l: Lang) -> String {
        let list = |v: &[String]| if v.is_empty() { tr!(l, "- 没有", "- none") } else { v.join("\n") };
        let some = |v: &[String]| match v.len().checked_sub(PART_MAX) {
            Some(more @ 1..) => {
                tr!(l, "{}\n- 还有 {more} 条", "{}\n- and {more} more", v[..PART_MAX].join("\n"))
            }
            _ => list(v),
        };
        let journal = match self.journal.is_empty() {
            true => tr!(l, "没有", "none"),
            false => self.journal.join(&tr!(l, "、", ", ")),
        };
        tr!(
            l,
            "上一份简报以来（{}）跟进的变化：\n{}\n\n两天内到期或已过期的跟进：\n{}\n\n今天的日程和提醒（细节用 read_item 读）：\n{}\n\n上一份以来有了结果的任务、对话和值班（细节用 status 查）：\n{}\n\n上一份以来新出现、等用户处理的：\n{}\n\nWiki 改过的页：\n{}\n\n最近的日记页（用 read_page 读）：{journal}",
            "How the follow-ups changed since the last brief ({}):\n{}\n\nFollow-ups due within two days or past due:\n{}\n\nToday's events and reminders (read_item has the details):\n{}\n\nRuns, chats and Loops that came to something since (status has the details):\n{}\n\nWhat waits on the person since then:\n{}\n\nWiki pages changed:\n{}\n\nThe latest journal pages (read them with read_page): {journal}",
            c.format(self.since, "%Y-%m-%d %H:%M"),
            list(&self.changed),
            list(&self.due),
            some(&self.today),
            some(&self.work),
            some(&self.waits),
            list(&self.pages)
        )
    }
}

impl Steward {
    /// What there is for a brief since the `last` one; none before the first.
    pub(super) fn brief_materials(&self, last: Option<&LastBrief>) -> Result<Gathered> {
        let (c, l) = (self.k.clock(), self.k.language());
        let since = last.map_or(c.now - DAY_MS, |b| b.gathered);
        let own = last.map_or(Ok(vec![]), |b| self.k.db.activity_by(&b.id))?;
        let (due, due_news) = self.follow_ups_due(last.map(|b| b.gathered), &c, l)?;
        let store = self.wiki();
        let names = store.pages();
        let journal = [c.now - DAY_MS, c.now].map(|t| c.format(t, "%Y-%m-%d"));
        let mut waits = self.waits_since(since, l)?;
        let by_it = |did: &dyn Fn(&ActivityData) -> bool| own.iter().any(|e| did(&e.data));
        for s in self.k.db.open_suggestions()?.iter().filter(|s| s.created_at >= since) {
            if !by_it(&|d| matches!(d, ActivityData::Suggested(g) if g.suggestion == s.id)) {
                waits.push(tr!(l, "- Wiki「{}」有一条修改建议", "- a suggestion on the wiki page {}", title(&s.page)));
            }
        }
        for p in self.k.db.open_tidy_plans()?.iter().filter(|p| p.created_at >= since) {
            if !by_it(&|d| matches!(d, ActivityData::TidyLooked(t) if t.plan.as_ref() == Some(&p.id))) {
                waits.push(tr!(l, "- 整理文件夹的方案：{}", "- a plan to tidy a folder: {}", p.title));
            }
        }
        Ok(Gathered {
            at: c.now,
            since,
            changed: self.follow_ups_changed(since, c.now, &own, l)?,
            due,
            due_news,
            pages: self.pages_changed(since, c.now, &own),
            journal: journal.into_iter().filter(|d| names.iter().any(|p| title(&p.name) == *d)).collect(),
            work: self.came_to_since(since, l)?,
            waits,
            today: self.today(&c)?,
        })
    }

    /// How the follow-ups changed from `since` on, but for what the last brief's `own` run did. One the person
    /// settled (done, ignored, deleted) is left out: it is not brought up again.
    fn follow_ups_changed(&self, since: i64, now: i64, own: &[Activity], l: Lang) -> Result<Vec<String>> {
        let settled = |id: &str| -> Result<bool> { Ok(self.k.db.follow_up(id)?.is_none_or(|f| f.state().by_person())) };
        let mut changed = vec![];
        let new = |e: &&Activity| e.undone_at.is_none() && !own.iter().any(|o| o.id == e.id);
        for e in self.k.db.activity_between(since, now + 1)?.iter().filter(new) {
            let (id, line) = match &e.data {
                ActivityData::FollowUp(f) => (&f.follow_up, tr!(l, "- 记了：{}", "- noted: {}", f.text)),
                ActivityData::FollowUpChanged(f) => {
                    (&f.follow_up, tr!(l, "- 改了：{}（{}）", "- changed: {} ({})", f.text, f.why))
                }
                ActivityData::FollowUpClosed(f) => {
                    (&f.follow_up, tr!(l, "- 关掉了：{}（{}）", "- closed: {} ({})", f.text, f.why))
                }
                _ => continue,
            };
            if !settled(id)? {
                changed.push(line);
            }
        }
        Ok(changed)
    }

    /// The open follow-ups due within two days or past due, and whether any is news since `last`: it was
    /// further off then, came due since, or is due today.
    fn follow_ups_due(&self, last: Option<i64>, c: &Clock, l: Lang) -> Result<(Vec<String>, bool)> {
        let now = c.now;
        let tonight = c.today().0 + DAY_MS;
        let news = |due: i64| last.is_none_or(|last| due > last + DUE_SOON_MS || (due > last && due < tonight));
        let (mut lines, mut any) = (vec![], false);
        for f in self.k.db.follow_ups(now)?.iter().filter(|f| f.is_open()) {
            let Some(due) = f.due.filter(|d| *d <= now + DUE_SOON_MS) else { continue };
            any |= news(due);
            let when = c.format(due, "%Y-%m-%d %H:%M");
            lines.push(match due < now {
                true => tr!(l, "- {}（截止 {when}，已过）", "- {} (due {when}, past)", f.text),
                false => tr!(l, "- {}（截止 {when}）", "- {} (due {when})", f.text),
            });
        }
        Ok((lines, any))
    }

    /// The pages of the wiki, not the private ones, that read otherwise now than before `since`: one Janus put
    /// back as it was, or wrote again the same, did not change; nor one only the last brief's `own` run wrote.
    fn pages_changed(&self, since: i64, now: i64, own: &[Activity]) -> Vec<String> {
        let store = self.wiki();
        // Git dates a commit by the second.
        let mut commits = store.log_between(since - since.rem_euclid(1000), now + 1);
        commits.retain(|c| !own.iter().any(|e| matches!(&e.data, ActivityData::Wiki(w) if w.commit == c.sha)));
        // Newest first: each page with its latest commit and its first.
        let mut pages: Vec<(&str, &str, &str)> = vec![];
        for commit in &commits {
            for name in &commit.pages {
                match pages.iter_mut().find(|(seen, _, _)| seen == name) {
                    Some((_, _, first)) => *first = &commit.sha,
                    None => pages.push((name, &commit.sha, &commit.sha)),
                }
            }
        }
        let changed = pages.into_iter().filter(|(name, latest, first)| {
            let is = store.read(name).ok().flatten().map(|p| p.text);
            if is == store.show(&format!("{first}^"), name) {
                return false;
            }
            // A page is as it stands, or as it was when it was taken out.
            let text = is.or_else(|| store.show(&format!("{latest}^"), name));
            !text.is_some_and(|t| parse(&t).private)
        });
        changed.map(|(name, _, _)| format!("- {}", title(name))).collect()
    }

    /// What the person has today by what their calendars, reminders and own servers gave: an item that names
    /// the day, collected today or long before.
    fn today(&self, c: &Clock) -> Result<Vec<String>> {
        let day = c.format(c.now, "%Y-%m-%d");
        let mut lines = vec![];
        for s in self.k.db.list::<crate::Source>()? {
            let Some(preset) = s.connector().map(|c| c.preset) else { continue };
            if !matches!(preset, Preset::Calendar | Preset::Reminders | Preset::Custom) {
                continue;
            }
            let items = self.k.db.latest_items(&s.id, i64::MAX as usize)?;
            lines.extend(items.iter().filter(|i| on_day(preset, i, &day)).map(|i| {
                let first = i.body.lines().next().unwrap_or_default();
                format!("- {} · {} · {}", i.id, one_line(&i.title, 80), one_line(first, 80))
            }));
        }
        Ok(lines)
    }
}

/// Whether `item` of `preset` is of `day` (`2026-12-08`): an event whose days, which its first line begins with,
/// hold it; anything else that names it.
fn on_day(preset: Preset, item: &Item, day: &str) -> bool {
    match preset {
        Preset::Calendar => match days(item.body.lines().next().unwrap_or_default())[..] {
            [] => false,
            [on] => on == day,
            [from, to, ..] => from <= day && day <= to,
        },
        _ => days(&item.title).into_iter().chain(days(&item.body)).any(|d| d == day),
    }
}

/// The days `text` names, as Janus writes them and most servers do: `2026-12-08`.
fn days(text: &str) -> Vec<&str> {
    let is_day = |w: &[u8]| {
        w.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        })
    };
    let bytes = text.as_bytes();
    (bytes.windows(10).enumerate())
        .filter(|(i, w)| is_day(w) && !(*i > 0 && bytes[i - 1].is_ascii_digit()))
        .map(|(i, _)| &text[i..i + 10])
        .collect()
}
