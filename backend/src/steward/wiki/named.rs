//! The wiki pages the person's words name, given the conversation's agent with what they said
//! (`App::named_pages`), so it answers from what the steward knows without having to look first:
//! a page whose name or other name is in the words, and a person's page one of whose name's
//! words they said (`Alex` for 「Alex 陈」). Names only point, never decide who is meant: a word
//! naming several pages gives them all, said so, and the agent asks when it cannot tell; what
//! the person then makes clear goes in the page (another name, or a line telling them apart).

use super::page::{self, PageKind};
use super::store::{Page, title};
use crate::app::App;
use crate::steward::store::wiki::FollowUp;
use crate::steward::store::wiki::WikiDb;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::tr;
use serde_json::{Value, json};

/// The most pages given with one run.
pub const NAMED_MAX: usize = 3;
/// How many of a page's dated items (or its first ones, on a page without a dated section) go
/// with it.
const NAMED_ITEMS: usize = 5;
/// The fewest letters of a word of a name that names a person on its own, and of a name in
/// letters only.
const WORD_MIN: usize = 3;
/// The fewest characters of a name, as compared, that is looked for in the words.
const NAME_MIN: usize = 2;

/// A page the words name.
pub struct Named<'a> {
    pub page: &'a Page,
    /// The name, or word of a name, found in the words.
    pub by: String,
    /// The other pages the same word names, by title: the person may mean any of them.
    pub shared: Vec<String>,
}

/// The words of `s` in Latin letters and digits, lowercased, full width made half.
fn latin_words(s: &str) -> Vec<String> {
    let folded: String = s
        .chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            c => c,
        })
        .flat_map(char::to_lowercase)
        .collect();
    folded.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// Whether `inner` is a run of words in `words`.
fn has_run(words: &[String], inner: &[String]) -> bool {
    !inner.is_empty() && words.windows(inner.len()).any(|w| w == inner)
}

/// Whether `name` is said in words compared as `key` (`page::same_key`) and as `words`: a name
/// in Latin letters only as whole words, any other as it is compared.
fn said(name: &str, key: &str, words: &[String]) -> bool {
    let k = page::same_key(name);
    if k.chars().count() < NAME_MIN {
        return false;
    }
    if name.is_ascii() {
        let inner = latin_words(name);
        inner.iter().map(String::len).sum::<usize>() >= WORD_MIN && has_run(words, &inner)
    } else {
        key.contains(&k)
    }
}

/// Pages one name or word names: where in the words, and the name.
type Group<'a> = (usize, String, Vec<&'a Page>);

/// Put page `p`, named by `by` at `at`, with the others that name names.
fn put<'a>(groups: &mut Vec<Group<'a>>, at: usize, by: &str, p: &'a Page) {
    let k = page::same_key(by);
    match groups.iter_mut().find(|(_, b, _)| page::same_key(b) == k) {
        Some((_, _, ps)) => ps.push(p),
        None => groups.push((at, by.to_string(), vec![p])),
    }
}

/// The pages `text` names, at most `NAMED_MAX`, in the order the words name them: whole names
/// first, a shorter name said only inside a longer one aside (「张三」 in 「张三丰」); then the
/// people one of whose name's words was said. Pages named by one word come all or none. Private
/// pages, the person's own and the journal are never given.
pub fn named<'a>(pages: &'a [Page], text: &str) -> Vec<Named<'a>> {
    let key = page::same_key(text);
    let words = latin_words(text);
    let open: Vec<&Page> =
        pages.iter().filter(|p| !p.parsed.private && !matches!(p.kind, PageKind::Me | PageKind::Journal)).collect();
    // Each page named whole, by the name found, and where.
    let mut whole: Vec<(&Page, String)> = vec![];
    for p in &open {
        if let Some(n) = p.names().find(|n| said(n, &key, &words)) {
            whole.push((p, n.to_string()));
        }
    }
    let inside = |short: &str| {
        let s = page::same_key(short);
        whole.iter().map(|(_, n)| page::same_key(n)).filter(|n| *n != s && n.contains(&s)).any(|long| {
            key.matches(s.as_str()).count() <= key.matches(long.as_str()).count() * long.matches(s.as_str()).count()
        })
    };
    let mut groups: Vec<Group<'a>> = vec![];
    for (p, n) in &whole {
        if !inside(n) {
            put(&mut groups, key.find(&page::same_key(n)).unwrap_or(0), n, p);
        }
    }
    let whole_count = groups.len();
    // The people one of whose name's words was said, not as part of a name said whole.
    let said_whole: Vec<String> = whole.iter().flat_map(|(_, n)| latin_words(n)).collect();
    for p in open.iter().filter(|p| p.kind == PageKind::Person && !whole.iter().any(|(w, _)| w.name == p.name)) {
        let mut theirs: Vec<String> = p.names().flat_map(latin_words).filter(|w| w.len() >= WORD_MIN).collect();
        theirs.sort();
        theirs.dedup();
        for w in theirs.iter().filter(|w| words.contains(w) && !said_whole.contains(w)) {
            put(&mut groups, usize::MAX, w, p);
        }
    }
    let (first, rest) = groups.split_at_mut(whole_count);
    first.sort_by_key(|(at, _, _)| *at);
    rest.sort_by_key(|(_, by, _)| words.iter().position(|w| w == by).unwrap_or(usize::MAX));
    let mut out: Vec<Named<'a>> = vec![];
    for (_, by, ps) in groups {
        let fresh: Vec<&Page> = ps.into_iter().filter(|p| !out.iter().any(|n| n.page.name == p.name)).collect();
        if fresh.is_empty() || out.len() + fresh.len() > NAMED_MAX {
            continue;
        }
        let titles: Vec<String> = fresh.iter().map(|p| title(&p.name).to_string()).collect();
        for p in &fresh {
            let t = title(&p.name);
            let shared = titles.iter().filter(|o| o.as_str() != t).cloned().collect();
            out.push(Named { page: p, by: by.clone(), shared });
        }
    }
    out
}

/// Whether open follow-up `f` concerns page `p` (found as `resolved` names it): it names the page,
/// or its words hold one of the page's names.
fn concerns(f: &FollowUp, p: &Page, resolved: Option<&str>) -> bool {
    resolved == Some(p.name.as_str()) || {
        let words = page::same_key(&f.text);
        p.names().map(page::same_key).any(|n| n.chars().count() >= NAME_MIN && words.contains(&n))
    }
}

impl App {
    /// What the conversation's agent is given with the person's `words`: the pages they name
    /// (`named`), each with its summary, its newest dated items and the open follow-ups that
    /// concern it, and what to do where one word names several; and those pages' paths, which
    /// the answer lists. Empty when they name none.
    // @project-doc docs/domains/20261202-steward.md#named_pages
    pub(crate) fn named_pages(&self, words: &str, l: Lang) -> Result<(String, Vec<String>)> {
        if words.trim().is_empty() {
            return Ok((String::new(), vec![]));
        }
        let store = self.wiki();
        let pages = self.readable_pages();
        let found = named(&pages, words);
        if found.is_empty() {
            return Ok((String::new(), vec![]));
        }
        let follow_ups: Vec<FollowUp> =
            self.k.db.follow_ups(janus_base::util::now_ms())?.into_iter().filter(FollowUp::is_open).collect();
        let resolved: Vec<Option<String>> =
            follow_ups.iter().map(|f| f.page.as_deref().and_then(|n| store.resolve(n))).collect();
        let mut parts = vec![tr!(
            l,
            "\n\n用户这次说到的，Wiki 里有这几页（Janus 按名字找出来的，只供参考，要全文用 read_page）：",
            "\n\nWhat the person mentions this time has these pages in the wiki (Janus found them by name; for reference only; read_page has them whole):"
        )];
        for n in &found {
            let p = n.page;
            let t = title(&p.name);
            let mut lines =
                vec![tr!(l, "「{t}」（{}，按「{}」找到）", "{t} ({}, found by \"{}\")", p.kind.label(l), n.by)];
            if !p.parsed.summary_text.trim().is_empty() {
                lines.push(tr!(l, "摘要：{}", "Summary: {}", p.parsed.summary_text.trim()));
            }
            let dated: Vec<&page::Item> = p.parsed.items.iter().filter(|it| p.kind.timeline(&it.section)).collect();
            let items: Vec<&page::Item> = match dated.is_empty() {
                true => p.parsed.items.iter().take(NAMED_ITEMS).collect(),
                false => dated.into_iter().take(NAMED_ITEMS).collect(),
            };
            lines.extend(items.iter().map(|it| format!("- {}", it.text)));
            let open: Vec<String> = follow_ups
                .iter()
                .zip(&resolved)
                .filter(|(f, r)| concerns(f, p, r.as_deref()))
                .map(|(f, _)| format!("{}：{}", f.id, f.text))
                .collect();
            if !open.is_empty() {
                lines.push(tr!(l, "和它有关的开着的跟进：{}", "Open follow-ups about it: {}", open.join("；")));
            }
            if !n.shared.is_empty() {
                lines.push(tr!(
                    l,
                    "「{}」不只对上这一页，还有：{}。拿不准用户说的是哪一个就问他。他说清楚了，用 edit_page 记进那一页：他平时就这么叫的，用 aliases 加成别名；不是的，在小节里加一句怎么区分。",
                    "\"{}\" names more than this page; also: {}. When you cannot tell which the person means, ask them. Once they make it clear, note it on that page with edit_page: a name they go by, as another name in `aliases`; otherwise a line in a section telling the pages apart.",
                    n.by,
                    n.shared.join("、")
                ));
            }
            parts.push(lines.join("\n"));
        }
        let paths = found.iter().map(|n| n.page.name.clone()).collect();
        Ok((parts.join("\n\n"), paths))
    }

    /// The pages an answer's run was given (`Message.pages`), as the app shows them under it:
    /// 「参考了」 and each page still there, which opens it. Null when there are none.
    pub(crate) fn given_pages(&self, given: &[String], l: Lang) -> Value {
        if given.is_empty() {
            return Value::Null;
        }
        let store = self.wiki();
        let pages: Vec<Value> =
            given.iter().filter_map(|n| store.resolve(n)).map(|n| json!({ "page": n, "title": title(&n) })).collect();
        if pages.is_empty() {
            return Value::Null;
        }
        json!({
            "line": tr!(l, "参考了", "Drew on"),
            "help": tr!(
                l,
                "你说到了这几页里的人和事，管家回答时带着它们在 Wiki 里的内容",
                "You mentioned what these pages are about, so the steward answered with what the wiki has on them"
            ),
            "pages": pages,
        })
    }
}
