//! The person's wiki: what the steward knows about them, one Markdown page a subject (the person
//! themselves at the top; projects, people, organizations, topics and a journal page a day, each
//! kind in its folder), in a folder of Janus home that is also a Git repository. The files are what it knows: the person reads and changes
//! them in the app or in any editor (Obsidian), and every change is a commit that says who made
//! it. The steward reads the pages through its tools, changes them only through `edit_page`
//! (`edit`), and judges what comes in with the pages it concerns in view.

pub mod about_you;
mod edit;
pub(crate) use edit::Skipped;
pub(super) use edit::skip_page;
pub mod merge;
mod named;
#[cfg(test)]
mod named_tests;
pub mod page;
pub mod remote;
pub use remote::{AnswerAsk, RemoteAsk};
#[cfg(test)]
mod editor_tests;
pub mod store;
#[cfg(test)]
mod sync_tests;
#[cfg(test)]
mod tests;

use janus_base::here;
use janus_base::paths::Written;
use page::{Lines, PageKind};
use store::{Author, Commit, Page, Store, title};

use crate::Steward;

/// The wiki's folder and history, in the person's language.
pub(crate) fn store_of(k: &janus_kernel::Kernel) -> Store {
    Store::new(k.cfg.layout.steward_wiki(), k.language())
}
use crate::agent::work::Job;
use crate::store::StewardDb;
use crate::store::activity::{ActivityData, WikiLog};
use crate::store::wiki::WikiDb;
use crate::store::wiki::{Suggestion, SuggestionAction, SuggestionState};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::text::Clock;
use janus_base::tr;
use janus_base::util::now_ms;
use serde_json::{Value, json};

/// How long a page changed outside Janus stays untouched before it is committed as the person's.
const QUIET_MS: i64 = 30 * 1000;
/// The most a search returns, and how much of a page `read_page` returns.
const FOUND_MAX: usize = 20;
const READ_MAX: usize = 12000;
/// How many commits a page's history and a brief's list of changes show.
const HISTORY_MAX: usize = 30;
const CHANGES_MAX: usize = 100;

/// How many pages of a kind the list shows before 「还有 N 个」.
const FOLD: usize = 5;

/// The name of the person's own page, when the steward makes it.
pub fn me_name(l: Lang) -> String {
    tr!(l, "我", "Me")
}

/// What the model calls a page: its title, or its path when another page has the same title
/// (the person made both in their editor), so it can name either.
fn model_name<'a>(p: &'a Page, pages: &[Page]) -> &'a str {
    let t = title(&p.name);
    match pages.iter().filter(|o| title(&o.name) == t).count() {
        0 | 1 => t,
        _ => &p.name,
    }
}

/// A page as the model reads it in a list: its name, other names, the start of its summary, how
/// many items. The kind is the list's heading, or a field of its own in a search: written after
/// the name, the model took it for part of the name.
fn page_line(p: &Page, pages: &[Page], l: Lang) -> String {
    let mut line = format!("- {}", model_name(p, pages));
    if !p.parsed.aliases.is_empty() {
        line.push_str(&tr!(l, " · 也叫 {}", " · also {}", p.parsed.aliases.join("、")));
    }
    let summary = janus_base::text::one_line(&p.parsed.summary_text, 80);
    if !summary.is_empty() {
        line.push_str(&format!(" · {summary}"));
    }
    line.push_str(&tr!(l, " · {} 条", " · {} items", p.parsed.items.len()));
    line
}

/// Each page by every name a link may give it (its title and other names, as compared), to its
/// path.
fn link_targets(pages: &[Page]) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for p in pages {
        for n in std::iter::once(title(&p.name)).chain(p.parsed.aliases.iter().map(String::as_str)) {
            out.entry(page::same_key(n)).or_insert_with(|| p.name.clone());
        }
    }
    out
}

/// Words with their links, as the app shows them: each part, and the page a link opens.
fn parts_json(text: &str, targets: &std::collections::HashMap<String, String>) -> Vec<Value> {
    page::parts(text)
        .into_iter()
        .map(|(t, link)| json!({ "text": t, "page": link.and_then(|n| targets.get(&page::same_key(&n)).cloned()) }))
        .collect()
}

/// A page the person writes (`PUT /api/steward/wiki/page`): `name` (its path) and the whole
/// `text`, written over what they began from (`base`); or a new page titled `name` of `kind`.
#[derive(serde::Deserialize)]
pub struct PageSave {
    pub name: String,
    pub text: Option<String>,
    pub base: Option<String>,
    pub kind: Option<PageKind>,
}

/// A page the person puts back as it was before `commit` (`POST /api/steward/wiki/page/restore`).
#[derive(serde::Deserialize)]
pub struct PageRestore {
    pub name: String,
    pub commit: String,
}

impl Steward {
    /// The pages the steward may read: all but the private ones.
    fn readable_pages(&self) -> Vec<Page> {
        self.wiki().pages().into_iter().filter(|p| !p.parsed.private).collect()
    }

    /// `wiki_pages`: every page it may read, one line each, by kind.
    pub(crate) fn wiki_pages_text(&self, l: Lang) -> String {
        let mut pages = self.readable_pages();
        if pages.is_empty() {
            return tr!(
                l,
                "Wiki 还没有页。用户自己那一页（kind me）叫「{}」。",
                "The wiki has no page yet. The person's own page (kind me) is called \"{}\".",
                me_name(l)
            );
        }
        pages.sort_by_key(|p| PageKind::ALL.iter().position(|k| *k == p.kind));
        let mut out: Vec<String> = vec![];
        for group in pages.chunk_by(|a, b| a.kind == b.kind) {
            out.push(tr!(l, "{}：", "{}:", group[0].kind.label(l)));
            out.extend(group.iter().map(|p| page_line(p, &pages, l)));
        }
        out.join("\n")
    }

    /// `read_page`: a page as its file has it, the sections it may have, and which items are the
    /// person's.
    pub(crate) fn read_page_text(&self, name: &str, l: Lang) -> Result<String> {
        let store = self.wiki();
        let found = store.resolve(name).and_then(|n| store.read(&n).ok().flatten());
        let p = found.with_context(|| format!("没有「{name}」这一页：用 wiki_pages 看有哪些"))?;
        if p.parsed.private {
            bail!("「{name}」是用户的私有页：你读不到");
        }
        let blame = store.blame(&p.name);
        let theirs: Vec<String> = p
            .parsed
            .items
            .iter()
            .filter(|it| blame.get(it.line).copied().flatten().is_none_or(Author::persons))
            .map(|it| format!("^{}", it.id))
            .collect();
        let mut out = janus_base::text::clip(&p.text, READ_MAX);
        if p.kind != PageKind::Other {
            out.push_str(&tr!(
                l,
                "\n\n这一页是{}，小节只有：{}",
                "\n\nThis page is of {}; its sections are only: {}",
                p.kind.label(l),
                p.kind.section_names(l)
            ));
        }
        if !theirs.is_empty() {
            out.push_str(&tr!(
                l,
                "\n\n用户自己写的条目（你不能改，要改就在 why 里写理由，作为建议交给用户）：{}",
                "\n\nItems the person wrote (not yours to change; to change one, give `why` and it goes to them as a suggestion): {}",
                theirs.join(" ")
            ));
        }
        Ok(out)
    }

    /// `wiki_search`: the pages and items that match `words`, best first (`janus_base::search`): a page
    /// by its name and aliases (counting most) and its summary, an item by its text and its
    /// page's name.
    pub(crate) fn wiki_search_text(&self, words: &str, l: Lang) -> String {
        use janus_base::search::{BODY, HOOK, TITLE, rank};
        if words.trim().is_empty() {
            return self.wiki_pages_text(l);
        }
        let pages = self.readable_pages();
        let names: Vec<(&str, String)> =
            pages.iter().map(|p| (model_name(p, &pages), p.parsed.aliases.join(" "))).collect();
        // Each page, then each of its items, with the line found for it.
        let mut docs: Vec<Vec<(f64, &str)>> = vec![];
        let mut lines: Vec<String> = vec![];
        for (p, (name, aliases)) in pages.iter().zip(&names) {
            docs.push(vec![(TITLE, name), (TITLE, aliases), (HOOK, &p.parsed.summary_text)]);
            lines.push(format!("{}{}", page_line(p, &pages, l), tr!(l, " · 种类：{}", " · kind: {}", p.kind.label(l))));
            for it in &p.parsed.items {
                docs.push(vec![(BODY, name), (BODY, &it.text)]);
                lines.push(format!("「{name}」^{} · {}", it.id, it.text));
            }
        }
        let found = rank(words, &docs);
        if found.is_empty() {
            return tr!(l, "Wiki 里没有找到。", "Nothing in the wiki.");
        }
        found.into_iter().take(FOUND_MAX).map(|(i, _)| lines[i].clone()).collect::<Vec<_>>().join("\n")
    }

    /// Fold each page named after another with its kind after the name (`张三（人）` beside
    /// `张三`, a copy an earlier page list led the steward to make) into that page: once after the
    /// service starts, and before each look over what came in and each nightly revisit. Its items go there with their sources, but
    /// one whose sources that page already quotes (the steward copied it over by hand) is taken
    /// out instead, so as not to be there twice; links to it become links to that one, the copy
    /// gone, as `edit_page` does it. A copy holding what the person wrote, or one of another kind,
    /// is left to the revisit's checks.
    pub(super) fn fold_kind_copies(&self, wake: &mut crate::agent::work::Wake, l: Lang) {
        let store = self.wiki();
        let pages = self.readable_pages();
        for p in &pages {
            let Some(base) = page::without_kind(title(&p.name)) else { continue };
            let Some(target) = store.resolve(base).filter(|t| *t != p.name) else { continue };
            let Some(to) = pages.iter().find(|o| o.name == target && o.kind == p.kind) else { continue };
            let quoted: Vec<&str> = to.parsed.footnotes.iter().map(|(_, _, t)| quote(t)).collect();
            let there = |it: &page::Item| {
                !it.refs.is_empty()
                    && it.refs.iter().all(|r| {
                        let q = p.parsed.footnote(r).map(quote).unwrap_or_default();
                        !q.is_empty() && quoted.iter().any(|t| t.contains(q) || q.contains(t))
                    })
            };
            let (copied, moved): (Vec<&page::Item>, Vec<&page::Item>) = p.parsed.items.iter().partition(|it| there(it));
            let moves: Vec<Value> =
                moved.iter().map(|it| json!({ "id": it.id, "section": it.section, "to": target })).collect();
            let why = tr!(l, "「{base}」已经有这一条", "{base} has it already");
            let retracts: Vec<Value> = copied.iter().map(|it| json!({ "id": it.id, "why": why })).collect();
            let args = json!({ "page": p.name, "move": moves, "retract": retracts, "into": title(&target) });
            if let Err(e) = self.edit_page(&args, wake, l) {
                janus_base::config::log(format!("管家没能把「{}」并进「{target}」：{e:#}", p.name));
            }
        }
    }

    /// What a look over what came in is told to check in the wiki: pages no other page links to,
    /// its own items outside their page's sections, pages likely one, and 「关于你」 past its
    /// length. Empty when all is well.
    pub(super) fn wiki_lint(&self, l: Lang) -> String {
        let store = self.wiki();
        let pages = self.readable_pages();
        let linked: std::collections::HashSet<String> =
            pages.iter().flat_map(|p| page::links(&p.text)).map(|n| page::same_key(&n)).collect();
        let orphans: Vec<&str> = pages
            .iter()
            .filter(|p| matches!(p.kind, PageKind::Project | PageKind::Person | PageKind::Org | PageKind::Topic))
            .filter(|p| {
                !std::iter::once(title(&p.name))
                    .chain(p.parsed.aliases.iter().map(String::as_str))
                    .any(|n| linked.contains(&page::same_key(n)))
            })
            .map(|p| title(&p.name))
            .collect();
        let mut astray: Vec<String> = vec![];
        for p in pages.iter().filter(|p| p.kind != PageKind::Other) {
            let off: Vec<&page::Item> = p.parsed.items.iter().filter(|it| p.kind.rank(&it.section).is_none()).collect();
            if off.is_empty() {
                continue;
            }
            let blame = store.blame(&p.name);
            let ids: Vec<String> = off
                .iter()
                .filter(|it| blame.get(it.line).copied().flatten() == Some(Author::Steward))
                .map(|it| format!("^{}", it.id))
                .collect();
            if !ids.is_empty() {
                astray.push(format!("「{}」{}", title(&p.name), ids.join(" ")));
            }
        }
        let mut out = vec![];
        if !orphans.is_empty() {
            out.push(tr!(
                l,
                "- 没有别的页链接到这些页：{}。有关系的，在相关的页或日记里用 [[页名]] 提到它们。",
                "- No other page links to: {}. Where they are related, mention them with [[name]] in the pages or journal they belong to.",
                orphans.join("、")
            ));
        }
        if !astray.is_empty() {
            out.push(tr!(
                l,
                "- 你写的这些条目不在这一页该有的小节里：{}。用 move 挪到对的小节。",
                "- These items of yours are outside their page's sections: {}. Move them to the right section with `move`.",
                astray.join("；")
            ));
        }
        // Two pages answering to one name, a kind written after it aside (`张三（人）`): one of
        // them is likely the other again.
        let mut twins: Vec<String> = vec![];
        for (i, a) in pages.iter().enumerate() {
            let names = |p: &Page| -> Vec<String> {
                std::iter::once(title(&p.name))
                    .chain(p.parsed.aliases.iter().map(String::as_str))
                    .map(|n| page::same_key(page::without_kind(n).unwrap_or(n)))
                    .collect()
            };
            let mine = names(a);
            for b in pages.iter().skip(i + 1).filter(|b| names(b).iter().any(|n| mine.contains(n))) {
                twins.push(format!("「{}」和「{}」", title(&a.name), title(&b.name)));
            }
        }
        if !twins.is_empty() {
            out.push(tr!(
                l,
                "- 这些页用着同一个名字或别名，可能是重复的：{}。是同一个的就并到一页。",
                "- These pages answer to the same name or other name and may be one: {}. Bring them into one page where they are.",
                twins.join("、")
            ));
        }
        // 「关于你」 past its length: Agents miss the last items.
        if let Some(a) = self.about_you_snapshot(l).filter(|a| a.left_out > 0) {
            out.push(tr!(
                l,
                "- 「{}」的「做事的方式」「偏好」有 {} 条超出了带给 Agent 的长度，Agent 看不到：把你写的说同一件事的合并，过时的撤回。",
                "- Ways of working and Preferences on \"{}\" hold {} items more than Agents are given, and they miss them: merge yours that say the same thing and retract the stale ones.",
                me_name(l),
                a.left_out
            ));
        }
        if let Some(me) = pages.iter().find(|p| p.kind == PageKind::Me) {
            out.extend(about_you::lint(me, l));
        }
        if out.is_empty() {
            return String::new();
        }
        tr!(l, "\n\nWiki 的检查：\n{}", "\n\nWiki check:\n{}", out.join("\n"))
    }

    /// Commit, as the person's, the pages changed outside Janus that have been left alone a while
    /// (they finished writing). Called every minute.
    pub fn sync_wiki(&self) -> Result<usize> {
        let store = self.wiki();
        if !store.exists() {
            return Ok(0);
        }
        let _wiki = self.state.wiki.lock().unwrap();
        let renamed = self.follow_renames(&store)?;
        let now = now_ms();
        let quiet: Vec<String> = store
            .pending()?
            .into_iter()
            .filter(|(_, at)| at.is_none_or(|at| now - at >= QUIET_MS))
            .map(|(n, _)| n)
            .collect();
        let n = renamed + self.commit_person_pages(&store, &quiet)?;
        if n > 0 {
            self.steward_changed();
        }
        Ok(n)
    }

    /// Why page `name` cannot be put back as it was before `commit` now: a later commit or an
    /// edit not committed changed it since. None when it can.
    pub(crate) fn wiki_restore_blocked(
        &self,
        name: &str,
        commit: &str,
        latest: &std::collections::HashMap<String, String>,
        pending: Option<&[String]>,
    ) -> Option<String> {
        let l = self.k.language();
        let Some(pending) = pending else {
            return Some(tr!(
                l,
                "读不出 Wiki 里有没有没记下的修改，先不撤销：稍后再试",
                "Cannot tell whether the wiki has unsaved changes, so nothing is undone: try again later"
            ));
        };
        (latest.get(name).map(String::as_str) != Some(commit) || pending.iter().any(|n| n == name)).then(|| {
            tr!(
                l,
                "「{}」之后又改过了，没法直接撤销：在这一页的历史里看看，自己改回去",
                "{} changed since: open its history and change it back yourself",
                title(name)
            )
        })
    }

    /// Put the pages `commit` changed back as they were before it, while nothing changed them
    /// since; committed as the person's, and every activity row of the commit undone. What the person
    /// put back is theirs from then on: the steward suggests, and does not write it again.
    pub(crate) fn restore_wiki(&self, name: &str, commit: &str) -> Result<()> {
        let l = self.k.language();
        let _wiki = self.state.wiki.lock().unwrap();
        let store = self.wiki();
        self.follow_renames(&store)?;
        let latest = store.latest_commits();
        let pending: Vec<String> = store.pending()?.into_iter().map(|(n, _)| n).collect();
        let mut pages = store.pages_of(commit);
        if !pages.iter().any(|p| p == name) {
            pages.push(name.to_string());
        }
        if let Some(why) = pages.iter().find_map(|p| self.wiki_restore_blocked(p, commit, &latest, Some(&pending))) {
            bail!("{why}");
        }
        // Those that were not there go first: one may be another's file under other letters.
        let (back, new): (Vec<_>, Vec<_>) =
            pages.iter().map(|p| (p, store.show(&format!("{commit}^"), p))).partition(|(_, text)| text.is_some());
        for (p, _) in new {
            store.remove(p)?;
        }
        for (p, text) in back {
            store.write(p, &text.unwrap_or_default())?;
        }
        self.follow_renames(&store)?;
        let line = tr!(l, "撤销了一次修改", "Undid a change");
        let paths: Vec<String> = pages.iter().map(|p| format!("{p}.md")).collect();
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let t = title(name);
        if let Some(sha) = store.commit(&paths, Author::Person, &tr!(l, "「{t}」：{line}", "{t}: {line}"))? {
            for p in &pages {
                let change =
                    WikiLog { page: p.clone(), commit: sha.clone(), author: Author::Person, line: line.clone() };
                crate::agent::tools::log_by(self, ActivityData::Wiki(change), None)?;
                if !store.has(p) {
                    self.wiki_page_gone(&store, p)?;
                }
            }
        }
        self.k.db.set_wiki_commit_undone(commit, now_ms())?;
        Ok(())
    }

    /// Page `name` went: what named it is let go (its suggestions, its mark, the follow-ups
    /// naming it while no page of its name is left).
    pub(crate) fn wiki_page_gone(&self, store: &Store, name: &str) -> Result<()> {
        let t = title(name);
        let left = store.resolve(t).is_some();
        self.k.db.wiki_page_gone(name, (!left).then_some(t), now_ms())
    }

    /// The person writes page `name` (its path) whole (`text`), or makes a new one titled
    /// `name` of `kind` when it has no text; committed as theirs.
    pub fn save_wiki_page(&self, ask: PageSave) -> Result<Value> {
        let l = self.k.language();
        let name = ask.name.trim().to_string();
        let store = self.wiki();
        store.ensure(l)?;
        let _wiki = self.state.wiki.lock().unwrap();
        self.follow_renames(&store)?;
        let had = if page::valid_path(&name) { store.read(&name)? } else { None };
        // Written over what the person began from (`base`): a change the steward or their editor
        // made meanwhile is not lost under it.
        if let Some(p) = &had
            && ask.base.as_deref() != Some(p.text.as_str())
        {
            bail!("这一页在你编辑时又改过了：复制你写的，关掉再打开这一页，改好再存");
        }
        let (path, text) = match (&had, ask.text.as_deref()) {
            (Some(_), Some(t)) if !t.trim().is_empty() => (name.clone(), t.to_string()),
            (Some(_), _) => bail!("内容是空的；要删这一页就点删除"),
            (None, text) => {
                let kind = ask.kind.unwrap_or_default();
                let title = if kind == PageKind::Me { me_name(l) } else { name.clone() };
                if !page::valid_name(&title) {
                    bail!("页名最多 {} 个字，{}", page::NAME_MAX, page::NOT_IN_A_NAME);
                }
                edit::check_new_page(&store.pages(), &title, kind, &[])?;
                let text = text.filter(|t| !t.trim().is_empty()).map(str::to_string);
                (store.place(kind, &title), text.unwrap_or_else(|| page::new_page(&title, &[], "")))
            }
        };
        let mut lines = Lines::of(&text);
        lines.number_bullets(store.next_id(&path, &page::parse(&text)));
        store.write(&path, &lines.text())?;
        let line = match had {
            Some(_) => tr!(l, "你改了这一页", "You changed this page"),
            None => tr!(l, "你建了这一页", "You made this page"),
        };
        self.commit_page(&store, &path, Author::Person, &line)?;
        self.steward_changed();
        Ok(json!({ "name": path }))
    }

    /// The person removes page `name`.
    pub fn delete_wiki_page(&self, name: &str) -> Result<Value> {
        let l = self.k.language();
        let _wiki = self.state.wiki.lock().unwrap();
        let store = self.wiki();
        self.follow_renames(&store)?;
        store.remove(name)?;
        self.commit_page(&store, name, Author::Person, &tr!(l, "你删了这一页", "You removed this page"))?;
        self.wiki_page_gone(&store, name)?;
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person puts page `name` back as it was before commit `commit`.
    pub fn restore_wiki_page(&self, ask: PageRestore) -> Result<Value> {
        self.restore_wiki(&ask.name, &ask.commit)?;
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Commit page `name` as `author` with `line` saying what changed, and log it.
    fn commit_page(&self, store: &Store, name: &str, author: Author, line: &str) -> Result<Option<String>> {
        let l = self.k.language();
        let t = title(name);
        let sha = store.commit(&[&format!("{name}.md")], author, &tr!(l, "「{t}」：{line}", "{t}: {line}"))?;
        if let Some(sha) = &sha {
            let change = WikiLog { page: name.to_string(), commit: sha.clone(), author, line: line.to_string() };
            crate::agent::tools::log_by(self, ActivityData::Wiki(change), None)?;
        }
        Ok(sha)
    }

    /// The person takes suggestion `id`: the change is made to their words, as theirs, while
    /// those are still what was suggested against.
    pub fn adopt_suggestion(&self, id: &str) -> Result<Value> {
        let l = self.k.language();
        let mut g = self.k.db.suggestion(id)?.context("没有这条建议")?;
        if g.state != SuggestionState::Open {
            bail!("这条建议已经处理过了");
        }
        let store = self.wiki();
        let _wiki = self.state.wiki.lock().unwrap();
        // What it was against changed or went: the suggestion is void, whatever the person does.
        let void = |g: &mut Suggestion, why: &str| -> Result<Value> {
            g.state = SuggestionState::Void;
            g.decided_at = Some(now_ms());
            self.k.db.put_suggestion(g)?;
            self.steward_changed();
            bail!("{why}")
        };
        let gone = tr!(l, "这一页已经删了，这条建议作废了", "That page was removed; the suggestion is void");
        self.follow_renames(&store)?;
        let Some(path) = store.resolve(&g.page) else { return void(&mut g, &gone) };
        if store.pending()?.iter().any(|(n, _)| *n == path) {
            self.commit_person_pages(&store, std::slice::from_ref(&path))?;
        }
        let Some(p) = store.read(&path)? else { return void(&mut g, &gone) };
        let mut lines = Lines::of(&p.text);
        let stale_words = tr!(l, "你后来又改过这里，这条建议作废了", "You changed it since; the suggestion is void");
        match (g.action, g.item.as_deref()) {
            (SuggestionAction::Summary, _) => {
                if p.parsed.summary_text != g.was {
                    return void(&mut g, &stale_words);
                }
                lines.set_summary(&g.text);
            }
            (SuggestionAction::Update, Some(item)) => {
                let Some(it) = p.parsed.item(item).filter(|it| it.text == g.was) else {
                    return void(&mut g, &stale_words);
                };
                let refs = if g.refs.is_empty() { it.refs.clone() } else { g.refs.clone() };
                lines.replace_item(item, page::render_item(item, &g.text, &refs));
                for r in &g.refs {
                    if let Some(c) = self.k.db.citation(r)? {
                        lines.add_note(
                            r,
                            &format!("「{}」——{} · {}", c.quote, c.source, self.k.clock().format(c.at, "%Y-%m-%d")),
                        );
                    }
                }
            }
            (SuggestionAction::Retract, Some(item)) => {
                if p.parsed.item(item).is_none_or(|it| it.text != g.was) {
                    return void(&mut g, &stale_words);
                }
                lines.remove_item(item);
            }
            _ => bail!("这条建议不完整"),
        }
        store.write(&path, &lines.text())?;
        self.commit_page(&store, &path, Author::Person, &tr!(l, "采纳了管家的建议", "Took the steward's suggestion"))?;
        g.state = SuggestionState::Adopted;
        g.decided_at = Some(now_ms());
        self.k.db.put_suggestion(&g)?;
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person leaves suggestion `id` be.
    pub fn dismiss_suggestion(&self, id: &str) -> Result<Value> {
        let mut g = self.k.db.suggestion(id)?.context("没有这条建议")?;
        if g.state != SuggestionState::Open {
            bail!("这条建议已经处理过了");
        }
        g.state = SuggestionState::Dismissed;
        g.decided_at = Some(now_ms());
        self.k.db.put_suggestion(&g)?;
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The suggestions waiting, as cards: the page (its title), what the person wrote, what the
    /// steward would write instead and why.
    pub(super) fn suggestion_rows(&self, page: Option<&str>, l: Lang) -> Result<Vec<Value>> {
        Ok(self
            .k
            .db
            .open_suggestions()?
            .iter()
            .filter(|g| page.is_none_or(|p| g.page == p))
            .map(|g: &Suggestion| {
                let (action, line) = match g.action {
                    SuggestionAction::Update => ("update", tr!(l, "改写你写的一条", "Rewrite what you wrote")),
                    SuggestionAction::Retract => ("retract", tr!(l, "撤回你写的一条", "Retract what you wrote")),
                    SuggestionAction::Summary => ("summary", tr!(l, "改写你写的摘要", "Rewrite your summary")),
                };
                json!({
                    "id": g.id,
                    "page": g.page,
                    "action": action,
                    "line": line,
                    "was": g.was,
                    "text": g.text,
                    "why": g.why,
                })
            })
            .collect())
    }

    /// The commits from `from` until before `to`, newest first, worded for the brief, each with the
    /// page to open for it while that is there.
    pub(super) fn wiki_changes(&self, from: i64, to: i64, c: &Clock, l: Lang) -> (Vec<Value>, usize) {
        let store = self.wiki();
        if !store.exists() {
            return (vec![], 0);
        }
        let log = store.log_between(from, to);
        let shown = log
            .iter()
            .take(CHANGES_MAX)
            .map(|cm: &Commit| {
                json!({
                    "commit": cm.sha,
                    "page": cm.pages.iter().find(|p| store.has(p)),
                    "line": cm.subject,
                    "who": cm.author.unwrap_or(Author::Person).name(l),
                    "at": c.date_time(cm.at, l),
                })
            })
            .collect();
        (shown, log.len())
    }

    /// How the looks over what came in go, as the wiki says above its pages: when the last one
    /// was and the next comes, or that one (or the nightly revisit) is under way, and the line
    /// after the interval saying what a look and the nightly revisit do. None until the steward is
    /// set up.
    fn organize_status(&self, c: &Clock, l: Lang) -> Result<Option<Value>> {
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) {
            return Ok(None);
        }
        let doing = self.state.doing.lock().unwrap().back;
        let (midnight, _) = c.today();
        let when = |t: i64| match (midnight..midnight + 24 * 3600 * 1000).contains(&t) {
            true => c.time(t),
            false => c.date_time_within(t, l),
        };
        let line = if doing == Some(Job::Organize) {
            tr!(l, "正在归纳新内容…", "Organizing what came in…")
        } else if doing == Some(Job::Revisit) {
            tr!(l, "正在回看 Wiki…", "Revisiting the wiki…")
        } else {
            // The last look made, as the activity says: kept over a restart, one that found nothing
            // counted too, and one that failed is not one. The next as the minute's check has it.
            let looked = self.k.db.last_look()?.map(|at| tr!(l, "{} 归纳过", "Organized {}", when(at)));
            let next = match self.next_look(&s)?.filter(|at| *at > c.now) {
                Some(at) => tr!(l, "下次：{}", "next {}", when(at)),
                None => tr!(l, "马上归纳", "next in a moment"),
            };
            looked.into_iter().chain([next]).collect::<Vec<_>>().join(" · ")
        };
        Ok(Some(json!({
            "line": line,
            // A look asked for now waits for the background work under way.
            "busy": doing.is_some() || !self.back_idle(),
            // The background's newest failure; it goes once that work goes well.
            "failure": self.failed_problem(&[Job::Organize, Job::Revisit, Job::Merge], c, l),
            "action": tr!(l, "现在归纳", "Organize Now"),
            // Read after the interval the person picks: 「每 30 分钟」看一遍…
            "note": tr!(
                l,
                "看一遍新收进来的内容：要跟进的记成跟进，值得长期记住的写进 Wiki，到期的文件夹提一份收拾方案；没有新内容、也没有到期的文件夹就不调用模型。",
                "look over what came in: what to follow up becomes a follow-up, what is worth keeping goes into the wiki, and a folder due to be tidied gets a plan; with nothing new and no folder due, no model is called."
            ),
            // Read after the time the person picks: 「每天 03:00」回看一遍…
            "revisitNote": here!(
                l,
                "回看一遍已有的页：合并重复的、改掉过时的、补上链接；上次回看以来 Wiki 没改过就不调用模型；那时 Janus 没打开、Mac 在睡眠，或者没做成，下次打开时补一次。按 Janus 的时区算。",
                "review the pages there are: merging duplicates, fixing what went stale, adding links; with no change to the wiki since the last review, no model is called; if Janus is closed or the Mac asleep then, or it fails, it is done once when you next open Janus. In Janus’s time zone."
            ),
        })))
    }

    /// The wiki on the steward's context page: the person's own page, the other pages by kind
    /// (the ones the steward changed and the person has not opened first, then the latest) and
    /// how the looks go.
    pub(super) fn wiki_view(&self, c: &Clock, l: Lang) -> Result<Value> {
        let store = self.wiki();
        let pages = store.pages();
        let unseen = self.k.db.wiki_unseen()?;
        let row = |p: &Page| {
            json!({
                "name": p.name,
                "title": title(&p.name),
                "unseen": unseen.contains(&p.name),
                "private": p.parsed.private,
            })
        };
        let me = pages.iter().find(|p| p.kind == PageKind::Me).map(row);
        let mut groups: Vec<Value> = vec![];
        for kind in PageKind::ALL.iter().filter(|k| **k != PageKind::Me) {
            let mut mine: Vec<&Page> = pages.iter().filter(|p| p.kind == *kind).collect();
            if mine.is_empty() {
                continue;
            }
            mine.sort_by_key(|p| (!unseen.contains(&p.name), std::cmp::Reverse(p.modified)));
            let fresh = mine.iter().filter(|p| unseen.contains(&p.name)).count();
            let rows: Vec<Value> = mine.into_iter().map(row).collect();
            let (top, rest) = rows.split_at(rows.len().min(FOLD));
            groups.push(json!({
                "kind": kind,
                "label": kind.label(l),
                "count": rows.len(),
                // Of the whole kind, those under `rest` too.
                "fresh": (fresh > 0).then(|| tr!(l, "{fresh} 新", "{fresh} new")),
                "top": top,
                "rest": rest,
                "more": (!rest.is_empty()).then(|| tr!(l, "还有 {} 个", "{} more", rest.len())),
            }));
        }
        // The first look is the one before any went well (`organized_until`).
        let first =
            self.state.doing.lock().unwrap().at(crate::agent::work::Job::Organize) && self.organized_until()?.is_none();
        let empty = pages.is_empty().then(|| match first {
            true => tr!(
                l,
                "正在第一次归纳：看最近 30 天收进来的内容",
                "First look: going over the last 30 days of what came in"
            ),
            false => tr!(
                l,
                "还没有页：管家归纳新内容时会写，你也可以自己建",
                "No page yet: the steward writes them as it looks over what came in, and you can add your own"
            ),
        });
        let kinds: Vec<Value> = [PageKind::Project, PageKind::Person, PageKind::Org, PageKind::Topic, PageKind::Other]
            .iter()
            .map(|&k| json!({ "kind": k, "label": k.label(l) }))
            .collect();
        let view = json!({
            "path": store.dir.written(),
            "me": me,
            "groups": groups,
            "status": self.organize_status(c, l)?,
            "empty": empty,
            "suggestions": self.suggestion_rows(None, l)?,
            "kinds": kinds,
            "remote": self.remote_view(&store, c, l)?,
        });
        Ok(view)
    }

    /// One page as the app shows it: its summary and items by section with their links, each
    /// item's sources numbered and whether the person wrote it, the pages that link to it, the
    /// follow-ups about it, its own text for editing, its history, and the suggestions on it.
    /// Opening it is the person seeing what the steward changed.
    pub fn wiki_page_view(&self, name: &str, l: Lang) -> Result<Value> {
        let c = self.k.clock();
        let store = self.wiki();
        let pages = store.pages();
        let path = store.resolve(name).with_context(|| format!("没有「{name}」这一页"))?;
        let p = pages.iter().find(|p| p.name == path).cloned().with_context(|| format!("没有「{name}」这一页"))?;
        if self.k.db.wiki_seen(&path, now_ms())? {
            self.steward_changed();
        }
        let t = title(&path).to_string();
        let targets = link_targets(&pages);
        let blame = store.blame(&path);
        let mine = |line: usize| blame.get(line).copied().flatten().is_none_or(Author::persons);
        // Sources are numbered through the page, as they first come.
        let mut numbered: Vec<&str> = vec![];
        for r in p.parsed.items.iter().flat_map(|it| it.refs.iter()) {
            if !numbered.contains(&r.as_str()) {
                numbered.push(r);
            }
        }
        let mut heads: Vec<String> = vec![];
        for it in &p.parsed.items {
            if !heads.contains(&it.section) {
                heads.push(it.section.clone());
            }
        }
        for (h, _) in &p.parsed.sections {
            if !heads.contains(h) {
                heads.push(h.clone());
            }
        }
        let mut sections: Vec<Value> = vec![];
        for h in heads {
            let items: Vec<Value> = p
                .parsed
                .items
                .iter()
                .filter(|it| it.section == h)
                .map(|it| {
                    let refs: Vec<Value> = it
                        .refs
                        .iter()
                        .map(|r| {
                            let n = numbered.iter().position(|x| x == r).map_or(0, |i| i + 1);
                            match self.k.db.citation(r).ok().flatten() {
                                Some(ct) => json!({
                                    "id": r,
                                    "n": n,
                                    "quote": ct.quote,
                                    "source": ct.source,
                                    "title": ct.title,
                                    "at": c.date_time(ct.at, l),
                                }),
                                None => json!({ "id": r, "n": n, "quote": p.parsed.footnote(r).unwrap_or_default(), "source": "", "title": "", "at": "" }),
                            }
                        })
                        .collect();
                    json!({
                        "id": it.id,
                        "text": it.text,
                        "parts": parts_json(&it.text, &targets),
                        "mine": mine(it.line),
                        "refs": refs,
                    })
                })
                .collect();
            let free: Vec<&str> =
                p.parsed.free.iter().filter(|(s, _, _)| *s == h).map(|(_, _, t)| t.as_str()).collect();
            sections.push(json!({ "heading": h, "items": items, "notes": free }));
        }
        // The pages whose links name this one, by its title or another of its names.
        let names: Vec<String> = std::iter::once(t.as_str())
            .chain(p.parsed.aliases.iter().map(String::as_str))
            .map(page::same_key)
            .collect();
        let backlinks: Vec<Value> = pages
            .iter()
            .filter(|o| o.name != path && page::links(&o.text).iter().any(|n| names.contains(&page::same_key(n))))
            .map(|o| json!({ "name": o.name, "title": title(&o.name) }))
            .collect();
        let history = store.history(&path, HISTORY_MAX);
        // Its latest change can be undone while nothing came after it: no edit, and no merge that
        // brought the repository's changes in (`latest_commits` goes along this Mac's line).
        let latest = store.latest_commits();
        let latest_same = history.first().is_some_and(|cm| {
            store.show(&cm.sha, &path).as_deref() == Some(p.text.as_str()) && latest.get(&path) == Some(&cm.sha)
        });
        let meta = {
            let mut parts: Vec<String> = vec![];
            if let Some(cm) = history.first() {
                let who = match cm.author {
                    Some(Author::Steward) => tr!(l, "管家改过", "The steward changed it"),
                    _ => tr!(l, "你改过", "You changed it"),
                };
                parts.push(who);
                parts.push(c.date_time(cm.at, l));
            }
            parts.push(tr!(l, "{} 条", "{} items", p.parsed.items.len()));
            parts.join(" · ")
        };
        let history: Vec<Value> = history
            .iter()
            .enumerate()
            .map(|(i, cm)| {
                json!({
                    "commit": cm.sha,
                    "at": c.date_time(cm.at, l),
                    "who": cm.author.unwrap_or(Author::Person).name(l),
                    "bySteward": cm.author == Some(Author::Steward),
                    "line": cm.subject.split_once('：').or_else(|| cm.subject.split_once(": ")).map(|(_, s)| s).unwrap_or(&cm.subject),
                    "canUndo": i == 0 && latest_same,
                })
            })
            .collect();
        let follow_ups: Vec<Value> = self
            .follow_up_rows(&c, l)?
            .into_iter()
            .filter(|f| f["page"] == t.as_str() && f["state"] == "open")
            .map(|f| json!({ "id": f["id"], "text": f["text"], "due": f["due"] }))
            .collect();
        let summary_mine = p.parsed.summary.is_some_and(|(from, to)| (from..to).any(mine));
        Ok(json!({
            "name": p.name,
            "title": t,
            "kind": p.kind,
            "kindLabel": p.kind.label(l),
            "meta": meta,
            "aliases": p.parsed.aliases,
            "private": p.parsed.private,
            // On the person's own page: what chats and runs get of it (「关于你」).
            "aboutYou": (p.kind == PageKind::Me && !p.parsed.private).then(|| self.about_you_line(l)),
            "path": store.file(&path)?.written(),
            "text": p.text,
            "summary": p.parsed.summary_text,
            "summaryParts": parts_json(&p.parsed.summary_text, &targets),
            "summaryMine": summary_mine,
            "sections": sections,
            "backlinks": backlinks,
            "followUps": follow_ups,
            "history": history,
            "suggestions": self.suggestion_rows(Some(&path), l)?,
            "tidy": self.kept_both(&store).contains(&path).then(|| here!(
                l,
                "这一页在这台 Mac 和 Git 仓库里都改了，两边的内容都留着，请你自己合并",
                "This page was changed on this Mac and in the Git repository; both are kept for you to tidy"
            )),
            "note": if p.parsed.private {
                tr!(l, "私有页：管家读不到也不会改", "Private: the steward never reads or changes it")
            } else {
                tr!(l, "标着「你」的是你写的，管家不会改，只会提建议", "What is marked yours the steward never changes; it only suggests")
            },
        }))
    }
}

/// The words a footnote quotes, inside 「」 (or the whole of it): what tells one source from another.
fn quote(footnote: &str) -> &str {
    let t = footnote.trim();
    t.strip_prefix('「').and_then(|r| r.split_once('」')).map_or(t, |(q, _)| q).trim()
}
