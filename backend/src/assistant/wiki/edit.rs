//! How the assistant changes a page (`edit_page`), checked here whatever the model was told:
//!
//! - a private page (`private: true`) is never read or written;
//! - what it adds or rewrites while looking over what came in cites the items it read in this
//!   wake, each with words found in the item as they are; the citation keeps the item's words
//!   then, and the page gets a footnote with the quote;
//! - what the person wrote (in the app, in their own editor, or told it in the conversation) it
//!   does not change: a rewrite or retraction of it becomes a suggestion the person accepts or
//!   not;
//! - a page the person is still writing (changed in the last minutes, not committed) waits;
//! - a new page names its kind and is not another name of a page there is.
//!
//! Each call is one commit, logged, and undone by putting the page back.
// @project-doc docs/domains/20261202-assistant.md#wiki

use super::page::{self, ITEM_MAX, Lines, PageKind, SUMMARY_MAX};
use super::store::{Author, Store};
use crate::db::{Citation, LogKind, Suggestion, SuggestionAction, SuggestionState};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::util::{new_id, now_ms};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

/// The most items a page holds, and the longest quote and section heading.
pub const PAGE_ITEMS: usize = 100;
const QUOTE_MAX: usize = 200;
const SECTION_MAX: usize = 30;
/// A page the person changed this recently, and has not finished (not committed), is left alone.
pub const WRITING_MS: i64 = 5 * 60 * 1000;

/// Words as compared for "found in the item": spaces aside.
fn squeezed(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// One line of words the model wrote for an item or the summary, checked.
fn checked_words(text: &str, max: usize, what: &str, one_line: bool) -> Result<String> {
    let t = text.trim();
    if t.is_empty() {
        bail!("{what}是空的");
    }
    if one_line && t.contains('\n') {
        bail!("{what}只能写一行");
    }
    if t.chars().count() > max {
        bail!("{what}最多 {max} 个字，写短一点或拆开");
    }
    if super::super::tools::looks_secret(t) {
        bail!("Wiki 里不能放密钥或令牌");
    }
    if t.contains(" ^i") || t.contains("[^") {
        bail!("{what}里不要写块 id 或脚注，引用写在 refs 里");
    }
    Ok(t.to_string())
}

/// What one `edit_page` call changed, for the commit, the log and the model.
#[derive(Default)]
struct Done {
    added: usize,
    rewritten: usize,
    retracted: usize,
    summary: bool,
    suggested: Vec<Suggestion>,
}

impl Done {
    fn words(&self, l: Lang) -> String {
        let parts = super::super::view::joined(
            vec![
                (usize::from(self.summary), tr!(l, "改写了摘要", "rewrote the summary")),
                (self.added, tr!(l, "新增 {} 条", "added {}", self.added)),
                (self.rewritten, tr!(l, "改写 {} 条", "rewrote {}", self.rewritten)),
                (self.retracted, tr!(l, "撤回 {} 条", "retracted {}", self.retracted)),
            ],
            l,
        );
        parts.unwrap_or_default()
    }
}

impl App {
    /// The wiki's folder and history.
    pub(crate) fn wiki(&self) -> Store {
        Store::new(self.cfg.layout.assistant_wiki())
    }

    /// Make each citation `refs` names (`[{item, quote}]`): items read in this wake, the quote
    /// found in it. Kept only once the whole change is good (`keep`).
    fn citations(&self, refs: &Value, need: bool) -> Result<Vec<Citation>> {
        let refs = refs.as_array().map(Vec::as_slice).unwrap_or_default();
        if need && refs.is_empty() {
            bail!("每一条都要有依据：refs 写这次读到的条目 id 和从条目原文里摘的一句");
        }
        let read = self.assistant.read_items.lock().unwrap().clone();
        let sources = self.db.list::<super::super::Source>()?;
        let mut out = vec![];
        for r in refs {
            let id = r["item"].as_str().unwrap_or_default().trim();
            let quote = r["quote"].as_str().unwrap_or_default().trim();
            if !read.contains(id) {
                bail!("条目 {id} 这次没有读到：先用 search_items 或 read_item 读它，再引用");
            }
            let it = self.db.item(id)?.with_context(|| format!("没有条目 {id}"))?;
            if quote.is_empty() || quote.chars().count() > QUOTE_MAX {
                bail!("quote 要从条目 {id} 的原文里摘一句，最多 {QUOTE_MAX} 字");
            }
            let all = squeezed(&format!("{}\n{}", it.title, it.body));
            if !all.contains(&squeezed(quote)) {
                bail!("条目 {id} 里没有「{quote}」：quote 要逐字摘自原文");
            }
            let source = sources.iter().find(|s| s.id == it.source).map(|s| s.name.clone()).unwrap_or_default();
            out.push(Citation {
                id: new_id("e"),
                item: it.id.clone(),
                source,
                title: it.title.clone(),
                quote: quote.to_string(),
                body: crate::text::clip(&it.body, 4000),
                at: it.at,
                created_at: now_ms(),
            });
        }
        Ok(out)
    }

    /// A citation's footnote: the quote, where and when.
    fn footnote(&self, c: &Citation) -> String {
        format!("「{}」——{} · {}", c.quote, c.source, self.clock().format(c.at, "%Y-%m-%d"))
    }

    /// Commit the person's own changes to `name` (written in their editor) before the assistant
    /// changes it; refused while they are still at it.
    fn settle_page(&self, store: &Store, name: &str) -> Result<()> {
        if let Some((_, at)) = store.pending().into_iter().find(|(n, _)| n == name) {
            if at.is_some_and(|at| now_ms() - at < WRITING_MS) {
                bail!("用户刚在改「{name}」这一页，还没改完：这次先不改它，下次再说");
            }
            self.commit_person_pages(store, &[name.to_string()])?;
        }
        Ok(())
    }

    /// The `edit_page` tool for a wake doing `job`: the change checked whole, then written as one
    /// commit; what it did, for the model.
    pub(crate) fn edit_page(&self, args: &Value, author: Author, l: Lang) -> Result<String> {
        let s = |k: &str| args[k].as_str().map(str::trim).unwrap_or_default().to_string();
        let name = s("page");
        let _wiki = self.assistant.wiki.lock().unwrap();
        let store = self.wiki();
        store.ensure(l)?;
        let existing = if page::valid_path(&name) { store.read(&name)? } else { None };
        if existing.is_none() && !page::valid_name(&name) {
            bail!("新页的名字最多 {} 个字，不能含 / \\ : * ? \" < > | # ^ [ ]", page::NAME_MAX);
        }
        if existing.as_ref().is_some_and(|p| p.parsed.private) {
            bail!("「{name}」是用户的私有页：你读不到也不能改");
        }
        if existing.is_some() {
            self.settle_page(&store, &name)?;
        }
        let need_refs = author == Author::Assistant;
        let mut lines = match &existing {
            Some(_) => Lines::of(&store.read(&name)?.context("这一页刚被删了")?.text),
            None => {
                let kind =
                    PageKind::parse(&s("kind")).context("新页要写 kind：me、project、person、org、topic、note 之一")?;
                let aliases: Vec<String> = args["aliases"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(|a| a.trim().to_string()))
                    .filter(|a| !a.is_empty())
                    .collect();
                self.check_new_page(&store, &name, kind, &aliases)?;
                Lines(page::new_page(&name, kind, &aliases, "").lines().map(str::to_string).collect())
            }
        };
        let parsed = page::parse(&lines.text());
        let blame = if existing.is_some() { store.blame(&name) } else { vec![] };
        // A line not committed, or committed by the person, is theirs.
        let persons =
            |line: usize| existing.is_some() && blame.get(line).copied().flatten().is_none_or(Author::persons);
        let protected = |line: usize| author == Author::Assistant && persons(line);

        let mut done = Done::default();
        let mut cited: Vec<Citation> = vec![];
        let now = now_ms();
        let suggestion = |item: Option<&str>, action, was: &str, text: &str, why: &str, refs: &[Citation]| Suggestion {
            id: new_id("g"),
            page: name.clone(),
            item: item.map(str::to_string),
            action,
            was: was.to_string(),
            text: text.to_string(),
            why: why.to_string(),
            refs: refs.iter().map(|c| c.id.clone()).collect(),
            state: SuggestionState::Open,
            created_at: now,
            decided_at: None,
        };

        let summary = s("summary");
        if !summary.is_empty() {
            let summary = checked_words(&summary, SUMMARY_MAX, "摘要", false)?;
            let theirs = parsed.summary.is_some_and(|(from, to)| (from..to).any(&protected));
            if theirs {
                if s("why").is_empty() {
                    bail!("摘要是用户写的：要改就在 why 里写为什么，交给用户决定");
                }
                done.suggested.push(suggestion(
                    None,
                    SuggestionAction::Summary,
                    &parsed.summary_text,
                    &summary,
                    &s("why"),
                    &[],
                ));
            } else {
                lines.set_summary(&summary);
                done.summary = true;
            }
        }
        for u in args["update"].as_array().into_iter().flatten() {
            let id = u["id"].as_str().unwrap_or_default().trim().trim_start_matches('^');
            let it = parsed.item(id).with_context(|| format!("「{name}」没有 ^{id} 这一条"))?.clone();
            let text = checked_words(u["text"].as_str().unwrap_or_default(), ITEM_MAX, "条目", true)?;
            let refs = self.citations(&u["refs"], false)?;
            let why = u["why"].as_str().unwrap_or_default().trim();
            if protected(it.line) {
                if why.is_empty() {
                    bail!("^{id} 是用户写的：要改就在 why 里写为什么，交给用户决定");
                }
                done.suggested.push(suggestion(Some(id), SuggestionAction::Update, &it.text, &text, why, &refs));
            } else {
                if need_refs && refs.is_empty() && it.refs.is_empty() {
                    bail!("^{id} 改写后也要有依据：refs 写这次读到的条目和摘录");
                }
                let mut marks: Vec<String> = refs.iter().map(|c| c.id.clone()).collect();
                if marks.is_empty() {
                    marks = it.refs.clone();
                }
                lines.replace_item(id, page::render_item(id, &text, &marks));
                done.rewritten += 1;
            }
            cited.extend(refs);
        }
        for r in args["retract"].as_array().into_iter().flatten() {
            let id = r["id"].as_str().unwrap_or_default().trim().trim_start_matches('^');
            let it = parsed.item(id).with_context(|| format!("「{name}」没有 ^{id} 这一条"))?.clone();
            let why = r["why"].as_str().unwrap_or_default().trim();
            if why.is_empty() {
                bail!("撤回 ^{id} 要在 why 里写为什么");
            }
            if protected(it.line) {
                done.suggested.push(suggestion(Some(id), SuggestionAction::Retract, &it.text, "", why, &[]));
            } else {
                lines.remove_item(id);
                done.retracted += 1;
            }
        }
        for (next, a) in (parsed.next_id()..).zip(args["add"].as_array().into_iter().flatten()) {
            let section = a["section"].as_str().unwrap_or_default().trim();
            if section.is_empty() || section.chars().count() > SECTION_MAX || section.contains('\n') {
                bail!("每一条要写 section：几个字的小标题，例如 工作、偏好、关系、进展");
            }
            let text = checked_words(a["text"].as_str().unwrap_or_default(), ITEM_MAX, "条目", true)?;
            let refs = self.citations(&a["refs"], need_refs)?;
            let id = format!("i{next}");
            let marks: Vec<String> = refs.iter().map(|c| c.id.clone()).collect();
            lines.add_item(section, page::render_item(&id, &text, &marks));
            cited.extend(refs);
            done.added += 1;
        }
        if existing.is_none() && done.added == 0 && !done.summary {
            bail!("新页至少要写摘要或一条内容");
        }
        if page::parse(&lines.text()).items.len() > PAGE_ITEMS {
            bail!("「{name}」最多 {PAGE_ITEMS} 条：先合并或撤回过时的，再加");
        }
        // Footnotes only for the citations a written line carries.
        let text = lines.text();
        for c in &cited {
            if text.contains(&format!("[^{}]", c.id)) {
                lines.add_note(&c.id, &self.footnote(c));
            }
        }

        // Checked whole: now written.
        let words = done.words(l);
        let mut commit = None;
        if !words.is_empty() {
            for c in cited.iter().filter(|c| lines.text().contains(&format!("[^{}]", c.id))) {
                self.db.put_citation(c)?;
            }
            store.write(&name, &lines.text())?;
            let message = tr!(l, "「{name}」：{words}", "{name}: {words}");
            commit = store.commit(&[&format!("{name}.md")], author, &message)?;
            if let Some(sha) = &commit {
                super::super::tools::log(
                    self,
                    LogKind::Wiki,
                    json!({ "page": name, "commit": sha, "author": author.email(), "line": words }),
                )?;
            }
        }
        for g in &done.suggested {
            for c in cited.iter().filter(|c| g.refs.contains(&c.id)) {
                self.db.put_citation(c)?;
            }
            self.db.put_suggestion(g)?;
            let text =
                if g.text.is_empty() { tr!(l, "撤回「{}」", "Retract \"{}\"", g.was) } else { g.text.clone() };
            super::super::tools::log(
                self,
                LogKind::Suggested,
                json!({ "suggestion": g.id, "page": name, "text": text }),
            )?;
        }
        let mut out = match (commit.is_some(), words.is_empty()) {
            (true, _) => tr!(l, "已改「{name}」：{words}。", "Changed {name}: {words}."),
            _ => String::new(),
        };
        if !done.suggested.is_empty() {
            out.push_str(&tr!(
                l,
                "其中 {} 处是用户自己写的，你不能改：已作为建议交给用户，由用户决定。",
                "{} of it is the person's own and not yours to change: it went to them as a suggestion.",
                done.suggested.len()
            ));
        }
        if out.is_empty() {
            out = tr!(l, "没有要改的。", "Nothing to change.");
        }
        Ok(out)
    }

    /// A new page is not another name of a page there is, and there is one page of the person.
    fn check_new_page(&self, store: &Store, name: &str, kind: PageKind, aliases: &[String]) -> Result<()> {
        let mut mine: Vec<String> = vec![page::same_key(name)];
        mine.extend(aliases.iter().map(|a| page::same_key(a)));
        for p in store.pages() {
            if kind == PageKind::Me && p.parsed.kind == PageKind::Me {
                bail!("已经有用户自己的那一页「{}」了：改那一页", p.name);
            }
            let short = p.name.rsplit('/').next().unwrap_or(&p.name).to_string();
            let theirs: Vec<String> =
                std::iter::once(&short).chain(p.parsed.aliases.iter()).map(|a| page::same_key(a)).collect();
            if mine.iter().any(|m| theirs.contains(m)) {
                if p.parsed.private {
                    bail!("这个名字已经有一页了，是用户的私有页：不要再建");
                }
                bail!("已经有「{}」这一页（名字或别名相同）：改那一页，不要再建", p.name);
            }
        }
        Ok(())
    }

    /// Commit pages the person changed outside Janus, as theirs: bullets without a block id get
    /// one first. One commit a page, logged.
    pub(crate) fn commit_person_pages(&self, store: &Store, names: &[String]) -> Result<usize> {
        let l = self.language();
        let mut n = 0;
        for name in names {
            let page = store.read(name)?;
            if let Some(p) = &page {
                let mut lines = Lines::of(&p.text);
                if lines.number_bullets() {
                    store.write(name, &lines.text())?;
                }
            }
            let line = match page {
                Some(_) => tr!(l, "你改了这一页", "You changed this page"),
                None => tr!(l, "你删了这一页", "You removed this page"),
            };
            let message = tr!(l, "「{name}」：{line}", "{name}: {line}");
            if let Some(sha) = store.commit(&[&format!("{name}.md")], Author::Person, &message)? {
                super::super::tools::log_by(
                    self,
                    LogKind::Wiki,
                    json!({ "page": name, "commit": sha, "author": Author::Person.email(), "line": line }),
                    None,
                )?;
                n += 1;
            }
        }
        Ok(n)
    }
}
