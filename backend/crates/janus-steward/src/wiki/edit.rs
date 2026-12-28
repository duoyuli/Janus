//! How the steward changes a page (`edit_page`), checked here whatever the model was told:
//!
//! - a private page (`private: true`) is never read or written;
//! - what it adds or rewrites while looking over what came in cites the items it read in this
//!   wake, each with words found in the item as they are; the citation keeps the item's words
//!   then, and the page gets a footnote with the quote;
//! - what the person wrote (in the app or their own editor) it does not change, and what it
//!   wrote down of what they told it is theirs too once it looks over what came in: a rewrite or
//!   retraction of it becomes a suggestion the person adopts or not. Answering the person, what
//!   it writes is what they said (`Relayed`) unless it cites items, which makes it the steward's;
//! - a page the person is still writing (changed in the last minutes, not committed) waits;
//! - a new page names its kind (which puts it in that kind's folder) and is not another name of
//!   a page there is;
//! - items go in their kind's sections; the dated one (往来) takes the newest first, each item
//!   beginning with its date, at most `TIMELINE_MAX` of its own, the oldest merged into one when
//!   full; the person's items do not count against it;
//! - a link (`[[页名]]`) names a page there is, and one it may read;
//! - the nightly revisit makes no page; it, or the steward when the person asks, may move its items
//!   to another page and fold a page wholly its own into another (its names become the other's),
//!   so two pages of one thing become one;
//! - a name carries no kind (`张三（人）`): one that does finds the page without it, and makes none;
//! - what it writes in the two sections of the person's page every session is given (「关于你」)
//!   rests only on what the person said: told it in the conversation, or cited from their agent
//!   sessions; nothing is moved in there.
//!
//! Each call is one commit, logged, and undone by putting the page back.

use super::about_you;
use super::page::{self, ITEM_MAX, Lines, PageKind, SUMMARY_MAX, TIMELINE_MAX};
use super::store::{Author, Page, Store};
use crate::Steward;
use crate::agent::work::{Job, Wake};
use crate::store::StewardDb;
use crate::store::activity::{ActivityData, SuggestedLog, WikiLog};
use crate::store::wiki::WikiDb;
use crate::store::wiki::{Citation, Suggestion, SuggestionAction, SuggestionState};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use serde_json::Value;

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
    if janus_base::text::looks_secret(t) {
        bail!("Wiki 里不能放密钥或令牌");
    }
    if t.contains(" ^i") || t.contains("[^") {
        bail!("{what}里不要写块 id 或脚注，引用写在 refs 里");
    }
    Ok(t.to_string())
}

/// Whether what `author` adds must cite items read in this wake: what the person told it needs
/// none.
fn need_refs(author: Author) -> bool {
    author == Author::Steward
}

/// Whether an `edit_page` call moves items to another page or folds the page into one.
fn regroups(args: &Value) -> bool {
    let to = |m: &Value| m["to"].as_str().is_some_and(|t| !t.trim().is_empty());
    args["into"].as_str().is_some_and(|t| !t.trim().is_empty()) || args["move"].as_array().into_iter().flatten().any(to)
}

/// Who an `edit_page` call in a wake doing `job` writes as: answering the person, what they told
/// it, unless it cites items (then it is what the steward found, and the steward's) or moves its
/// lines between pages (they stay the steward's, the move being the person's wish).
fn author_of(job: Job, args: &Value) -> Author {
    let cites = ["add", "update"].iter().any(|k| {
        args[*k].as_array().into_iter().flatten().any(|v| v["refs"].as_array().is_some_and(|r| !r.is_empty()))
    });
    if job == Job::Reply && !cites && !regroups(args) { Author::Relayed } else { Author::Steward }
}

/// Whether a line `owner` wrote is not for `author` to change: the person's is never the
/// steward's to change, and what it wrote down of what they said is theirs once it looks over
/// what came in. A line not committed, or committed outside Janus, is the person's, and so is one
/// only a sync wrote (an id it gave to what came in).
fn theirs(owner: Option<Author>, author: Author) -> bool {
    match owner {
        Some(Author::Steward) => false,
        Some(Author::Relayed) => author == Author::Steward,
        Some(Author::Person | Author::Sync) | None => true,
    }
}

/// A new page is not another name of a page there is, and there is one page of the person.
pub(super) fn check_new_page(pages: &[Page], name: &str, kind: PageKind, aliases: &[String]) -> Result<()> {
    for p in pages {
        if kind == PageKind::Me && p.kind == PageKind::Me {
            bail!("已经有用户自己的那一页「{}」了：改那一页", p.name);
        }
        if std::iter::once(name).chain(aliases.iter().map(String::as_str)).any(|n| p.goes_by(n)) {
            if p.parsed.private {
                bail!("这个名字已经有一页了，是用户的私有页：不要再建");
            }
            bail!("已经有「{}」这一页（名字或别名相同）：改那一页，不要再建", super::store::title(&p.name));
        }
    }
    Ok(())
}

/// What one `edit_page` call changed, for the commit, the activity and the model.
#[derive(Default)]
struct Done {
    added: usize,
    rewritten: usize,
    retracted: usize,
    merged: usize,
    moved: usize,
    summary: bool,
    /// Other names given a page there is.
    aliases: Vec<String>,
    suggested: Vec<Suggestion>,
}

impl Done {
    fn words(&self, l: Lang) -> String {
        let parts = crate::view::joined(
            vec![
                (usize::from(self.summary), tr!(l, "改写了摘要", "rewrote the summary")),
                (self.added, tr!(l, "新增 {} 条", "added {}", self.added)),
                (self.rewritten, tr!(l, "改写 {} 条", "rewrote {}", self.rewritten)),
                (self.retracted, tr!(l, "撤回 {} 条", "retracted {}", self.retracted)),
                (self.merged, tr!(l, "把 {} 条合成一条", "merged {} into one", self.merged)),
                (self.moved, tr!(l, "挪了 {} 条", "moved {}", self.moved)),
                (
                    self.aliases.len(),
                    tr!(l, "加了别名「{}」", "named it also {}", self.aliases.join(l.pick("」「", ", "))),
                ),
            ],
            l,
        );
        parts.unwrap_or_default()
    }
}

/// Another page an `edit_page` call changes: items moved to it, or a page folded into it.
struct Other {
    name: String,
    kind: PageKind,
    lines: Lines,
    /// Its items before, and the next id it gives.
    before: usize,
    next: u32,
    moved: usize,
    /// The page folded into it, by title.
    folded: Option<String>,
    /// Links to a page folded into another made links to that one.
    relinked: bool,
}

impl Other {
    fn words(&self, l: Lang) -> String {
        let mut parts = vec![];
        if self.moved > 0 {
            parts.push(tr!(l, "挪来 {} 条", "{} moved here", self.moved));
        }
        if let Some(t) = &self.folded {
            parts.push(tr!(l, "并入了「{t}」", "took in {t}"));
        }
        if self.relinked {
            parts.push(tr!(l, "改了链接", "relinked"));
        }
        parts.join(tr!(l, "，", ", ").as_str())
    }
}

/// Pages a look let be for one reason (`why`), in the order it named them: one line of `log.md`
/// however many there are.
#[derive(Debug)]
pub(crate) struct Skipped {
    why: String,
    pages: Vec<String>,
}

impl Skipped {
    /// The names a line lists before it only counts the rest.
    const NAMED_MAX: usize = 8;

    /// Its line in `log.md`.
    pub(crate) fn line(&self, l: Lang) -> String {
        let named = self.pages.iter().take(Self::NAMED_MAX);
        let named = match l {
            Lang::Zh => named.map(|p| format!("「{p}」")).collect(),
            Lang::En => named.map(String::as_str).collect::<Vec<_>>().join(", "),
        };
        let named = match self.pages.len() {
            n if n > Self::NAMED_MAX => {
                let rest = n - Self::NAMED_MAX;
                tr!(l, "{named}等 {n} 个", "{named} and {rest} more")
            }
            _ => named,
        };
        janus_base::text::clip(&tr!(l, "没建{named}：{}", "Let {named} be: {}", self.why), 300)
    }
}

/// What separates names a model wrote in one element of `skip_page`'s `pages`.
const NAME_SEPARATORS: [char; 5] = [',', '，', '、', ';', '；'];

/// The `skip_page` tool: pages `wake` did not make, and why, for the look's log; pages let be for
/// the same reason before in this wake share its line, so a class of senders costs one line.
/// Several names written in one element are taken apart, so a name counts once however it came.
pub(crate) fn skip_page(args: &Value, wake: &mut Wake, l: Lang) -> Result<String> {
    let why = args["why"].as_str().unwrap_or_default().trim();
    let pages: Vec<&str> = args["pages"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_str)
        .flat_map(|p| p.split(NAME_SEPARATORS))
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if pages.is_empty() || why.is_empty() {
        bail!("pages 和 why 都要写：pages 列出不建的名字，why 写原因");
    }
    let at = match wake.skipped.iter().position(|s| s.why == why) {
        Some(at) => at,
        None => {
            wake.skipped.push(Skipped { why: why.to_string(), pages: vec![] });
            wake.skipped.len() - 1
        }
    };
    let skipped = &mut wake.skipped[at];
    for p in pages {
        if !skipped.pages.iter().any(|q| q == p) {
            skipped.pages.push(p.to_string());
        }
    }
    Ok(tr!(l, "记下了。", "Noted."))
}

impl Steward {
    /// The wiki's folder and history.
    pub(crate) fn wiki(&self) -> Store {
        super::store_of(&self.k)
    }

    /// Make each citation `refs` names (`[{item, quote}]`): items read in this wake, the quote
    /// found in its original, its title only where that is part of it
    /// (`Source::titles_are_original`). Kept only once the whole change is good (`keep`).
    fn citations(&self, refs: &Value, need: bool, read: &std::collections::HashSet<String>) -> Result<Vec<Citation>> {
        let refs = refs.as_array().map(Vec::as_slice).unwrap_or_default();
        if need && refs.is_empty() {
            bail!("每一条都要有依据：refs 写这次读到的条目 id 和从条目原文里摘的一句");
        }
        let sources = self.k.db.list::<crate::Source>()?;
        let mut out = vec![];
        for r in refs {
            let id = r["item"].as_str().unwrap_or_default().trim();
            let quote = r["quote"].as_str().unwrap_or_default().trim();
            if !read.contains(id) {
                bail!("条目 {id} 这次没有读到：先用 search_items 或 read_item 读它，再引用");
            }
            let it = self.k.db.item(id)?.with_context(|| format!("没有条目 {id}"))?;
            if quote.is_empty() || quote.chars().count() > QUOTE_MAX {
                bail!("quote 要从条目 {id} 的原文里摘一句，最多 {QUOTE_MAX} 字");
            }
            let source = sources.iter().find(|s| s.id == it.source);
            let all = squeezed(&format!("{}\n{}", it.title, it.body));
            if !all.contains(&squeezed(quote)) {
                bail!("条目 {id} 里没有「{quote}」：quote 要逐字摘自原文");
            }
            let titled = source.is_some_and(crate::Source::titles_are_original);
            if !titled && !squeezed(&it.body).contains(&squeezed(quote)) {
                bail!("「{quote}」在条目 {id} 的标题里，标题是收集时写的，不是原文：quote 要逐字摘自正文");
            }
            let source = source.map(|s| s.label(self.k.language())).unwrap_or_default();
            out.push(Citation {
                id: new_id("e"),
                item: it.id.clone(),
                source,
                title: it.title.clone(),
                quote: quote.to_string(),
                body: janus_base::text::clip(&it.body, 4000),
                at: it.at,
                created_at: now_ms(),
            });
        }
        Ok(out)
    }

    /// What the steward writes into `section`, one of those 「关于你」 holds, rests only on what the
    /// person said in their agent sessions (`SourceKind::Sessions`, which keeps only their words):
    /// the section goes to every chat and run.
    fn only_said(&self, refs: &[Citation], section: &str, l: Lang) -> Result<()> {
        let sources = self.k.db.list::<crate::Source>()?;
        for c in refs {
            let kind =
                self.k.db.item(&c.item)?.and_then(|it| sources.iter().find(|s| s.id == it.source).map(|s| s.kind()));
            if kind != Some(crate::SourceKind::Sessions) {
                bail!(
                    "{}",
                    tr!(
                        l,
                        "「{section}」会带给每个对话和任务，只写用户自己说过的：refs 只能引用「Agent 会话」里用户的原话，条目 {} 不是。别处看到的写进「习惯」或那天的日记",
                        "\"{section}\" goes to every chat and run and holds only what the person said: refs may cite only their own words in the agent sessions source, and item {} is not that. What you saw elsewhere goes under Habits or in that day's journal",
                        c.item
                    )
                );
            }
        }
        Ok(())
    }

    /// A citation's footnote: the quote, where and when.
    fn footnote(&self, c: &Citation) -> String {
        format!("「{}」——{} · {}", c.quote, c.source, self.k.clock().format(c.at, "%Y-%m-%d"))
    }

    /// Commit the person's own changes to `name` (written in their editor) before the steward
    /// changes it; refused while they are still at it.
    fn settle_page(&self, store: &Store, name: &str) -> Result<()> {
        if let Some((_, at)) = store.pending()?.into_iter().find(|(n, _)| n == name) {
            if at.is_some_and(|at| now_ms() - at < WRITING_MS) {
                bail!("用户刚在改「{name}」这一页，还没改完：这次先不改它，下次再说");
            }
            self.commit_person_pages(store, &[name.to_string()])?;
        }
        Ok(())
    }

    /// Page `name` as another page this call changes, read once: one it may change, the
    /// person's own changes to it committed first.
    fn other_page<'a>(
        &self,
        store: &Store,
        pages: &[Page],
        others: &'a mut Vec<Other>,
        name: &str,
    ) -> Result<&'a mut Other> {
        if let Some(k) = others.iter().position(|o| o.name == name) {
            return Ok(&mut others[k]);
        }
        let p = pages.iter().find(|p| p.name == name).with_context(|| format!("没有「{name}」这一页"))?;
        if p.parsed.private {
            bail!("「{}」是用户的私有页：你读不到也不能改", super::store::title(name));
        }
        self.settle_page(store, name)?;
        let text = store.read(name)?.context("这一页刚被删了")?.text;
        let parsed = page::parse(&text);
        others.push(Other {
            name: name.to_string(),
            kind: p.kind,
            lines: Lines::of(&text),
            before: parsed.items.len(),
            next: store.next_id(name, &parsed),
            moved: 0,
            folded: None,
            relinked: false,
        });
        Ok(others.last_mut().expect("just pushed"))
    }

    /// Make the links to page `from` (its path and title) on the pages that have them links to
    /// `to`, as other pages this call changes; a line not `author`'s to change keeps its link.
    /// Whether none was kept.
    fn relink(
        &self,
        store: &Store,
        pages: &[Page],
        others: &mut Vec<Other>,
        from: (&str, &str),
        to: &str,
        author: Author,
    ) -> Result<bool> {
        let key = page::same_key(from.1);
        let links_to = |text: &str| page::links(text).iter().any(|n| page::same_key(n) == key);
        let mut all = true;
        for p in pages.iter().filter(|p| p.name != from.0 && links_to(&p.text)) {
            if p.parsed.private {
                all = false;
                continue;
            }
            let o = self.other_page(store, pages, others, &p.name)?;
            // Who wrote each line as committed; a line this call wrote is the author's.
            let committed = store.read(&p.name)?.map(|c| c.text).unwrap_or_default();
            let blame = store.blame(&p.name);
            let theirs_at = |k: usize| theirs(blame.get(k).copied().flatten(), author);
            for line in o.lines.0.iter_mut().filter(|l| links_to(l)) {
                if committed.lines().position(|c| c == line.as_str()).is_some_and(theirs_at) {
                    all = false;
                    continue;
                }
                *line = page::relink(line, from.1, to);
                o.relinked = true;
            }
        }
        Ok(all)
    }

    /// The `edit_page` tool for `wake`: the change checked whole, then written as one commit;
    /// what it did, for the model.
    // @project-doc docs/domains/20261206-steward_wiki.md#wiki
    pub(crate) fn edit_page(&self, args: &Value, wake: &mut Wake, l: Lang) -> Result<String> {
        let s = |k: &str| args[k].as_str().map(str::trim).unwrap_or_default().to_string();
        let job = wake.job();
        let author = author_of(job, args);
        // Answering, a call that moves or folds writes as the steward, the lines staying its own:
        // what the person tells it goes in a call of its own, as theirs.
        let writes =
            ["add", "update", "retract", "merge"].iter().any(|k| args[*k].as_array().is_some_and(|a| !a.is_empty()));
        if job == Job::Reply && regroups(args) && (writes || !s("summary").is_empty()) {
            bail!("挪到别的页、并页单独调用一次，不和新增、改写、撤回、合并写在一起");
        }
        let asked = s("page");
        let _wiki = self.state.wiki.lock().unwrap();
        let store = self.wiki();
        store.ensure(l)?;
        self.follow_renames(&store)?;
        let pages = store.pages();
        let existing = store.resolve(&asked).and_then(|n| pages.iter().find(|p| p.name == n).cloned());
        // Two names of one page (a copy already folded back, its name now finding the page):
        // nothing to fold, and nothing to move to make way for it.
        let into = s("into");
        if !into.is_empty() && existing.as_ref().is_some_and(|p| store.resolve(&into).is_some_and(|n| n == p.name)) {
            bail!("「{asked}」和「{into}」已经是同一页：重复的页已经并好了，不用再挪、再并");
        }
        if existing.as_ref().is_some_and(|p| p.parsed.private) {
            bail!("「{asked}」是用户的私有页：你读不到也不能改");
        }
        if existing.as_ref().is_some_and(|p| self.page_merging(&p.name)) {
            bail!("「{asked}」在等和用户 Git 仓库里的改动合并：先别改它");
        }
        let (name, kind, mut lines) = match &existing {
            Some(p) => {
                self.settle_page(&store, &p.name)?;
                let text = store.read(&p.name)?.context("这一页刚被删了")?.text;
                (p.name.clone(), p.kind, Lines::of(&text))
            }
            None if job == Job::Revisit => {
                bail!("没有「{asked}」这一页。回看只改已有的页，不建新页")
            }
            None => {
                let kind = PageKind::parse(&s("kind")).filter(|k| *k != PageKind::Other).with_context(|| {
                    tr!(
                        l,
                        "没有「{asked}」这一页。新页要写 kind：project、person、org、topic、journal 之一，用户自己那一页是 me",
                        "There is no page \"{asked}\". A new page needs `kind`: project, person, org, topic or journal; the person's own page is me"
                    )
                })?;
                let title = if kind == PageKind::Me { super::me_name(l) } else { asked.clone() };
                if !page::valid_name(&title) {
                    bail!(
                        "新页的名字最多 {} 个字，不能含 / \\ : * ? \" < > | # ^ [ ]，也不能叫 index 或 log",
                        page::NAME_MAX
                    );
                }
                if kind == PageKind::Journal && jiff::civil::Date::strptime("%Y-%m-%d", &title).is_err() {
                    bail!("日记一天一页，页名就是日期：YYYY-MM-DD");
                }
                let aliases: Vec<String> = args["aliases"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(|a| a.trim().to_string()))
                    .filter(|a| !a.is_empty())
                    .collect();
                // The kind is the folder's, not the name's: the person may name a page so, not the steward.
                if let Some(base) = std::iter::once(&title).chain(&aliases).find_map(|n| page::without_kind(n)) {
                    bail!("名字里不写种类（kind 决定种类，页放在那一类的文件夹里）：写「{base}」");
                }
                check_new_page(&pages, &title, kind, &aliases)?;
                (store.place(kind, &title), kind, Lines::of(&page::new_page(&title, &aliases, "")))
            }
        };
        let title = super::store::title(&name).to_string();
        let parsed = page::parse(&lines.text());
        let blame = if existing.is_some() { store.blame(&name) } else { vec![] };
        let protected = |line: usize| existing.is_some() && theirs(blame.get(line).copied().flatten(), author);
        // The pages a link may name: every page it may read by its title and other names, this
        // one too.
        let mut known: std::collections::HashSet<String> = pages
            .iter()
            .filter(|p| !p.parsed.private)
            .flat_map(|p| std::iter::once(super::store::title(&p.name).to_string()).chain(p.parsed.aliases.clone()))
            .map(|n| page::same_key(&n))
            .collect();
        known.insert(page::same_key(&title));
        let linked = |text: &str| -> Result<()> {
            match page::links(text).into_iter().find(|t| !known.contains(&page::same_key(t))) {
                Some(t) => match page::without_kind(&t).filter(|b| known.contains(&page::same_key(b))) {
                    Some(base) => bail!("[[{t}]]：链接只写页名 [[{base}]]，不带种类"),
                    None => bail!("[[{t}]] 这一页不存在：先建那一页再链接，或者不加链接"),
                },
                None => Ok(()),
            }
        };
        let section_ok = |section: &str| -> Result<()> {
            if section.is_empty() || section.chars().count() > SECTION_MAX || section.contains('\n') {
                bail!("每一条要写 section：{}", kind.section_names(l));
            }
            if kind != PageKind::Other && kind.rank(section).is_none() {
                bail!("「{title}」这一页的小节只有：{}", kind.section_names(l));
            }
            Ok(())
        };
        // Moves are the steward's: none goes into a section 「关于你」 holds.
        let moved_in = |kind: PageKind, section: &str| -> Result<()> {
            if about_you::holds(kind, section) {
                bail!(
                    "{}",
                    tr!(
                        l,
                        "「{section}」会带给每个对话和任务，只写用户自己说过的，不从别处挪进来：用 add 写，refs 引用「Agent 会话」里用户的原话",
                        "\"{section}\" goes to every chat and run and holds only what the person said; nothing is moved in: write it with `add`, citing their own words in the agent sessions source"
                    )
                );
            }
            Ok(())
        };
        let dated = |section: &str, text: &str| -> Result<()> {
            if kind.timeline(section) && !page::dated(text) {
                bail!("「{section}」的每一条以日期开头：YYYY-MM-DD 发生了什么（合并的写 YYYY-MM 至 YYYY-MM …）");
            }
            Ok(())
        };

        // The two sections every session is given hold principles only, whoever wrote what it
        // stands on.
        let principle = |section: &str, text: &str| -> Result<()> {
            if about_you::holds(kind, section)
                && let Some(why) = about_you::not_principle(text, l)
            {
                bail!("「{section}」：{why}");
            }
            Ok(())
        };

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
        let item_of = |id: &str| -> Result<page::Item> {
            parsed.item(id).cloned().with_context(|| format!("「{title}」没有 ^{id} 这一条"))
        };
        let id_of = |v: &Value| v.as_str().unwrap_or_default().trim().trim_start_matches('^').to_string();

        let summary = s("summary");
        if !summary.is_empty() {
            let summary = checked_words(&summary, SUMMARY_MAX, "摘要", false)?;
            linked(&summary)?;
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
        // Other names for a page there is (a new one takes them as it is made): added, never taken
        // out, and none that names another page, private ones too.
        if let Some(this) = &existing {
            for a in args["aliases"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::trim) {
                let k = page::same_key(a);
                if a.is_empty() || this.goes_by(a) || done.aliases.iter().any(|n| page::same_key(n) == k) {
                    continue;
                }
                if !page::valid_name(a) {
                    bail!(
                        "别名「{a}」最多 {} 个字，不能含 / \\ : * ? \" < > | # ^ [ ]，也不能叫 index 或 log",
                        page::NAME_MAX
                    );
                }
                if let Some(base) = page::without_kind(a) {
                    bail!("别名里不写种类：写「{base}」");
                }
                match pages.iter().find(|p| p.name != name && p.goes_by(a)) {
                    Some(o) if o.parsed.private => bail!("「{a}」已经是用户一个私有页的名字：不能再给这一页"),
                    Some(o) => bail!(
                        "「{a}」已经是「{}」的名字或别名，一个名字只能指一页：不加别名，在小节里写一句怎么区分",
                        super::store::title(&o.name)
                    ),
                    None => done.aliases.push(a.to_string()),
                }
            }
            if !done.aliases.is_empty() {
                lines.add_aliases(&done.aliases);
            }
        }
        for u in args["update"].as_array().into_iter().flatten() {
            let id = id_of(&u["id"]);
            let it = item_of(&id)?;
            let text = checked_words(u["text"].as_str().unwrap_or_default(), ITEM_MAX, "条目", true)?;
            linked(&text)?;
            dated(&it.section, &text)?;
            principle(&it.section, &text)?;
            let refs = self.citations(&u["refs"], false, &wake.read)?;
            if author == Author::Steward && about_you::holds(kind, &it.section) {
                self.only_said(&refs, &it.section, l)?;
            }
            let why = u["why"].as_str().unwrap_or_default().trim();
            if protected(it.line) {
                if why.is_empty() {
                    bail!("^{id} 是用户写的：要改就在 why 里写为什么，交给用户决定");
                }
                done.suggested.push(suggestion(Some(&id), SuggestionAction::Update, &it.text, &text, why, &refs));
            } else {
                if need_refs(author) && refs.is_empty() && it.refs.is_empty() {
                    bail!("^{id} 改写后也要有依据：refs 写这次读到的条目和摘录");
                }
                let mut marks: Vec<String> = refs.iter().map(|c| c.id.clone()).collect();
                if marks.is_empty() {
                    marks = it.refs.clone();
                }
                lines.replace_item(&id, page::render_item(&id, &text, &marks));
                done.rewritten += 1;
            }
            cited.extend(refs);
        }
        for r in args["retract"].as_array().into_iter().flatten() {
            let id = id_of(&r["id"]);
            let it = item_of(&id)?;
            let why = r["why"].as_str().unwrap_or_default().trim();
            if why.is_empty() {
                bail!("撤回 ^{id} 要在 why 里写为什么");
            }
            if protected(it.line) {
                done.suggested.push(suggestion(Some(&id), SuggestionAction::Retract, &it.text, "", why, &[]));
            } else {
                lines.remove_item(&id);
                done.retracted += 1;
            }
        }
        for m in args["merge"].as_array().into_iter().flatten() {
            let ids: Vec<String> = m["ids"].as_array().into_iter().flatten().map(id_of).collect();
            if ids.len() < 2 {
                bail!("merge 的 ids 至少要两条");
            }
            let items: Vec<page::Item> = ids.iter().map(|id| item_of(id)).collect::<Result<_>>()?;
            if let Some(it) = items.iter().find(|it| protected(it.line)) {
                bail!("^{} 是用户写的，不能合并", it.id);
            }
            if items.iter().any(|it| it.section != items[0].section) {
                bail!("只能合并同一小节里的条目");
            }
            let text = checked_words(m["text"].as_str().unwrap_or_default(), ITEM_MAX, "条目", true)?;
            linked(&text)?;
            dated(&items[0].section, &text)?;
            principle(&items[0].section, &text)?;
            // The merged item keeps every source of the ones it replaces, in the place of the
            // first of them.
            let mut refs: Vec<String> = vec![];
            for r in items.iter().flat_map(|it| it.refs.iter()) {
                if !refs.contains(r) {
                    refs.push(r.clone());
                }
            }
            let first = items.iter().min_by_key(|it| it.line).map(|it| it.id.clone()).unwrap_or_default();
            lines.replace_item(&first, page::render_item(&first, &text, &refs));
            for it in items.iter().filter(|it| it.id != first) {
                lines.remove_item(&it.id);
            }
            done.merged += items.len();
        }
        // Pages other than this one it changes: items moved there, a page folded into one.
        let mut others: Vec<Other> = vec![];
        for m in args["move"].as_array().into_iter().flatten() {
            let id = id_of(&m["id"]);
            let it = item_of(&id)?;
            let section = m["section"].as_str().unwrap_or_default().trim();
            if protected(it.line) {
                bail!("^{id} 是用户写的，不能挪");
            }
            let to = m["to"].as_str().map(str::trim).unwrap_or_default();
            let elsewhere = (!to.is_empty()).then(|| store.resolve(to)).flatten().filter(|n| *n != name);
            if !to.is_empty() && elsewhere.is_none() && store.resolve(to).is_none() {
                bail!("没有「{to}」这一页：挪到别的页要写已有的页");
            }
            let Some(target) = elsewhere else {
                section_ok(section)?;
                moved_in(kind, section)?;
                dated(section, &it.text)?;
                lines.move_item(kind, &id, section);
                done.moved += 1;
                continue;
            };
            if job == Job::Brief {
                bail!("写简报时不把条目挪到别的页");
            }
            let o = self.other_page(&store, &pages, &mut others, &target)?;
            if o.kind != PageKind::Other && o.kind.rank(section).is_none() {
                bail!("「{}」这一页的小节只有：{}", super::store::title(&o.name), o.kind.section_names(l));
            }
            if o.kind.timeline(section) && !page::dated(&it.text) {
                bail!("「{section}」的每一条以日期开头：先把 ^{id} 改成以日期开头，再挪");
            }
            moved_in(o.kind, section)?;
            // It keeps its sources: their footnotes go with it.
            let new_id = format!("i{}", o.next);
            o.next += 1;
            o.lines.add_item(o.kind, section, page::render_item(&new_id, &it.text, &it.refs));
            for r in &it.refs {
                if let Some(words) = parsed.footnote(r)
                    && page::parse(&o.lines.text()).footnote(r).is_none()
                {
                    o.lines.add_note(r, words);
                }
            }
            o.moved += 1;
            lines.remove_item(&id);
            done.moved += 1;
        }
        let mut adds: Vec<(String, String)> = vec![];
        let first_id = if existing.is_some() { store.next_id(&name, &parsed) } else { parsed.next_id() };
        for (next, a) in (first_id..).zip(args["add"].as_array().into_iter().flatten()) {
            let section = a["section"].as_str().unwrap_or_default().trim();
            section_ok(section)?;
            let text = checked_words(a["text"].as_str().unwrap_or_default(), ITEM_MAX, "条目", true)?;
            linked(&text)?;
            dated(section, &text)?;
            principle(section, &text)?;
            let refs = self.citations(&a["refs"], need_refs(author), &wake.read)?;
            if author == Author::Steward && about_you::holds(kind, section) {
                self.only_said(&refs, section, l)?;
            }
            let id = format!("i{next}");
            let marks: Vec<String> = refs.iter().map(|c| c.id.clone()).collect();
            adds.push((section.to_string(), page::render_item(&id, &text, &marks)));
            cited.extend(refs);
            done.added += 1;
        }
        // The dated section takes each new item first: they go in from the last, to keep their
        // order.
        for (section, line) in adds.iter().filter(|(s, _)| !kind.timeline(s)) {
            lines.add_item(kind, section, line.clone());
        }
        for (section, line) in adds.iter().rev().filter(|(s, _)| kind.timeline(s)) {
            lines.add_item(kind, section, line.clone());
        }
        if existing.is_none() && done.added == 0 && !done.summary {
            bail!("新页至少要写摘要或一条内容");
        }
        let after = page::parse(&lines.text());
        // Only a change that makes the page longer is held to its size: taking out or merging
        // is always possible, whatever the person wrote.
        if after.items.len() > PAGE_ITEMS && after.items.len() > parsed.items.len() {
            bail!("「{title}」最多 {PAGE_ITEMS} 条：先合并或撤回你写的过时的，再加");
        }
        // The dated section holds at most so many of its own: the person's do not count, as it
        // may not merge them.
        let persons: std::collections::HashSet<&str> =
            parsed.items.iter().filter(|it| protected(it.line)).map(|it| it.id.as_str()).collect();
        let own_dated =
            after.items.iter().filter(|it| kind.timeline(&it.section) && !persons.contains(it.id.as_str())).count();
        if done.added > 0 && own_dated > TIMELINE_MAX {
            bail!(
                "「{title}」的往来里你写的最多 {TIMELINE_MAX} 条：先用 merge 把你写的最早的几条合成一条（以时间段开头，例如 2026-09 至 2026-10），再加"
            );
        }
        // Each of the two sections every session is given holds a few principles: a new one comes
        // in only once those it is a case of are merged.
        for (section, _) in adds.iter().filter(|(s, _)| about_you::holds(kind, s)) {
            let rank = kind.rank(section);
            let n = after.items.iter().filter(|it| kind.rank(&it.section) == rank).count();
            if n > about_you::PRINCIPLES_MAX {
                bail!(
                    "{}",
                    tr!(
                        l,
                        "「{section}」最多 {} 条原则：新的要求是已有一条的一例就不加，或把那一条改得更概括；确是新原则，先把你写的说同一原则的几条 merge 成一条，再加",
                        "\"{section}\" holds at most {} principles: a request that is a case of one there adds nothing, or makes that one more general; for a new principle, first merge yours that are cases of one principle, then add",
                        about_you::PRINCIPLES_MAX
                    )
                );
            }
        }
        for o in &others {
            let p = page::parse(&o.lines.text());
            if p.items.len() > PAGE_ITEMS && p.items.len() > o.before {
                bail!("「{}」最多 {PAGE_ITEMS} 条：先合并或撤回过时的，再挪过去", super::store::title(&o.name));
            }
        }
        // Folding this page into another: only a page wholly its own, emptied first; its names
        // become the other's, so links to it still find it.
        let mut folded = false;
        if !into.is_empty() {
            if !matches!(job, Job::Revisit | Job::Reply) {
                bail!("把一页并进另一页只在回看或用户要你并的时候做");
            }
            if existing.is_none() || (0..blame.len()).any(&protected) {
                bail!("「{title}」有用户写的内容，不能并掉：留着它，或者在 why 里说明，交给用户");
            }
            if !after.items.is_empty() {
                bail!("「{title}」还有条目：先用 move 把它们挪到「{into}」（写 to），再并");
            }
            let target =
                store.resolve(&into).filter(|n| *n != name).with_context(|| format!("没有「{into}」这一页"))?;
            // A copy named with its kind after the other's name (`张三（人）`) leaves the other no
            // such name: links to it become links to the other, where the steward may change them.
            let to = super::store::title(&target).to_string();
            let copy = page::without_kind(&title).is_some_and(|b| page::same_key(b) == page::same_key(&to));
            let mut names = parsed.aliases.clone();
            if !copy || !self.relink(&store, &pages, &mut others, (&name, &title), &to, author)? {
                names.insert(0, title.clone());
            }
            let o = self.other_page(&store, &pages, &mut others, &target)?;
            o.lines.add_aliases(&names);
            o.folded = Some(title.clone());
            folded = true;
        }
        // Footnotes only for the citations a written line carries.
        let text = lines.text();
        for c in &cited {
            if text.contains(&format!("[^{}]", c.id)) {
                lines.add_note(&c.id, &self.footnote(c));
            }
        }

        // Checked whole: now written.
        let mut words = done.words(l);
        if folded {
            words = tr!(l, "并进了「{into}」", "folded into {into}");
        }
        let mut commit = None;
        if !words.is_empty() {
            for c in cited.iter().filter(|c| lines.text().contains(&format!("[^{}]", c.id))) {
                self.k.db.put_citation(c)?;
            }
            if folded {
                store.remove(&name)?;
            } else {
                store.write(&name, &lines.text())?;
            }
            let mut changed: Vec<(String, String)> = vec![(name.clone(), words.clone())];
            for o in &others {
                store.write(&o.name, &o.lines.text())?;
                changed.push((o.name.clone(), o.words(l)));
            }
            let message = tr!(l, "「{title}」：{words}", "{title}: {words}");
            let paths: Vec<String> = changed.iter().map(|(n, _)| format!("{n}.md")).collect();
            let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
            commit = store.commit(&paths, author, &message)?;
            if let Some(sha) = &commit {
                for (page, line) in &changed {
                    let change = WikiLog { page: page.clone(), commit: sha.clone(), author, line: line.clone() };
                    crate::agent::tools::log(self, wake, ActivityData::Wiki(change))?;
                    // New to the person until they open it; not what the first look writes, or
                    // every page would be.
                    let gone = folded && *page == name;
                    if author == Author::Steward && !gone && !wake.first_look() {
                        self.k.db.wiki_changed(page, now)?;
                    }
                }
                if folded {
                    self.wiki_page_gone(&store, &name)?;
                }
                // A look over what came in, or the nightly revisit, lists it in the wiki's log.
                if matches!(wake.job(), Job::Organize | Job::Revisit) {
                    wake.wiki_lines.push(message);
                }
            }
        }
        for g in &done.suggested {
            if self.k.db.suggestion_dismissed(g)? {
                continue;
            }
            for c in cited.iter().filter(|c| g.refs.contains(&c.id)) {
                self.k.db.put_citation(c)?;
            }
            self.k.db.put_suggestion(g)?;
            let text =
                if g.text.is_empty() { tr!(l, "撤回「{}」", "Retract \"{}\"", g.was) } else { g.text.clone() };
            let suggested = SuggestedLog { suggestion: g.id.clone(), page: title.to_string(), text };
            crate::agent::tools::log(self, wake, ActivityData::Suggested(suggested))?;
        }
        let mut out = match (commit.is_some(), words.is_empty()) {
            (true, _) => tr!(l, "已改「{title}」：{words}。", "Changed {title}: {words}."),
            _ => String::new(),
        };
        let declined = done.suggested.iter().filter(|g| self.k.db.suggestion_dismissed(g).unwrap_or(false)).count();
        if declined > 0 {
            out.push_str(&tr!(
                l,
                "其中 {declined} 处用户已经不要过同样的建议，没有再提：别再提它。",
                "{declined} of it the person already turned down as it is: not suggested again; leave it."
            ));
        }
        if done.suggested.len() > declined {
            out.push_str(&tr!(
                l,
                "其中 {} 处是用户自己写的，你不能改：已作为建议交给用户，由用户决定。",
                "{} of it is the person's own and not yours to change: it went to them as a suggestion.",
                done.suggested.len() - declined
            ));
        }
        if out.is_empty() {
            out = tr!(l, "没有要改的。", "Nothing to change.");
        }
        Ok(out)
    }

    /// Take the names of files the person gave other letters (`Store::recased`) into the history,
    /// before anything reads who wrote those pages or changes them.
    pub(super) fn follow_renames(&self, store: &Store) -> Result<usize> {
        let l = self.k.language();
        let renamed = store.recased();
        for (from, to) in &renamed {
            let line = tr!(l, "你把「{from}」改名为「{to}」", "You renamed {from} to {to}");
            let message = tr!(l, "「{to}」：{line}", "{to}: {line}");
            if let Some(sha) = store.commit_renamed(from, to, &message)? {
                let change = WikiLog { page: to.clone(), commit: sha, author: Author::Person, line };
                crate::agent::tools::log_by(self, ActivityData::Wiki(change), None)?;
            }
            self.wiki_page_gone(store, from)?;
        }
        Ok(renamed.len())
    }

    /// Commit pages the person changed outside Janus, as theirs: written as Janus writes them
    /// first (`Store::read`), bullets without a block id given one. One commit a page, logged;
    /// none for a page whose words are what they were.
    pub(crate) fn commit_person_pages(&self, store: &Store, names: &[String]) -> Result<usize> {
        let l = self.k.language();
        let mut n = 0;
        for name in names {
            let page = store.read(name)?;
            if let Some(p) = &page {
                let mut lines = Lines::of(&p.text);
                let numbered = lines.number_bullets(store.next_id(name, &p.parsed));
                let text = if numbered { lines.text() } else { p.text.clone() };
                if std::fs::read(store.file(name)?)? != text.as_bytes() {
                    store.write(name, &text)?;
                }
            }
            let line = match store.has(name) {
                true => tr!(l, "你改了这一页", "You changed this page"),
                false => tr!(l, "你删了这一页", "You removed this page"),
            };
            let message = tr!(l, "「{name}」：{line}", "{name}: {line}");
            if let Some(sha) = store.commit(&[&format!("{name}.md")], Author::Person, &message)? {
                let change = WikiLog { page: name.clone(), commit: sha, author: Author::Person, line };
                crate::agent::tools::log_by(self, ActivityData::Wiki(change), None)?;
                if !store.has(name) {
                    self.wiki_page_gone(store, name)?;
                }
                n += 1;
            }
        }
        Ok(n)
    }
}
