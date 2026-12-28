//! One page of the wiki as its Markdown file holds it, read and changed line by line: the lines a
//! change does not touch stay as they were, byte for byte, so the history keeps saying who wrote
//! each one, and whatever the person wrote in their own editor (Obsidian) stays.
//!
//! ```markdown
//! ---
//! aliases: [老张]
//! ---
//! # 张三
//!
//! What the page is about, in a few lines (the summary).
//!
//! ## 和你的关系
//! - 负责 [[Janus]] 的设计评审 [^emk2a9f1] ^i1
//!
//! [^emk2a9f1]: 「下周的设计评审还是张三来主持」——Janus 对话 · 2026-12-03
//! ```
//!
//! A page's kind is its folder (`人/张三.md` is a person; the person's own page, 「我」, is at the
//! top), and each kind has its fixed sections. An item is a top-level bullet ending in an
//! Obsidian block id (`^i1`), which links to it as `[[张三#^i1]]`; its sources are footnotes whose
//! ids name the citations Janus keeps; `[[页名]]` links another page.

use janus_base::lang::Lang;
use janus_base::wire_enum;

wire_enum! {
    /// What a page is about, as its folder says.
    #[derive(Default)]
    pub enum PageKind {
        /// The person themselves: one page at the top of the wiki, 「我」.
        Me = "me",
        Project = "project",
        Person = "person",
        /// A team, company, community or open-source project the person deals with.
        Org = "org",
        Topic = "topic",
        /// One page a day: what happened, with whom, what was settled.
        Journal = "journal",
        /// A page the person keeps elsewhere in the folder; the steward makes none.
        #[default]
        Other = "other",
    }
}

/// The sections of each kind's pages, in order, in Chinese and English.
const ME_SECTIONS: &[(&str, &str)] =
    &[("身份与工作", "Who and work"), ("做事的方式", "Ways of working"), ("偏好", "Preferences"), ("习惯", "Habits")];
const PERSON_SECTIONS: &[(&str, &str)] = &[
    ("是谁", "Who"),
    ("和你的关系", "With you"),
    ("怎么打交道", "Working with them"),
    ("关心什么", "Cares about"),
    TIMELINE,
];
const ORG_SECTIONS: &[(&str, &str)] = &[("是什么", "What"), ("和你的关系", "With you"), TIMELINE];
const PROJECT_SECTIONS: &[(&str, &str)] =
    &[("现状", "Status"), ("方向", "Direction"), ("定下的事", "Decisions"), TIMELINE];
const TOPIC_SECTIONS: &[(&str, &str)] = &[("概述", "Overview"), ("你的看法", "Your view"), ("相关资料", "Material")];
const JOURNAL_SECTIONS: &[(&str, &str)] =
    &[("发生了什么", "What happened"), ("和谁有往来", "Who with"), ("定下的事", "Decisions")];
/// The dated section, newest first, at most `TIMELINE_MAX` items.
const TIMELINE: (&str, &str) = ("往来", "Timeline");
pub const TIMELINE_MAX: usize = 20;

impl PageKind {
    /// What it is called on the page and to the model, in `l`.
    pub fn label(self, l: Lang) -> &'static str {
        let (zh, en) = match self {
            PageKind::Me => ("我", "Me"),
            PageKind::Project => ("项目", "Projects"),
            PageKind::Person => ("人", "People"),
            PageKind::Org => ("组织", "Organizations"),
            PageKind::Topic => ("主题", "Topics"),
            PageKind::Journal => ("日记", "Journal"),
            PageKind::Other => ("其他", "Other"),
        };
        l.pick(zh, en)
    }

    /// The folder its pages are in, in Chinese and English; none for the person's own page (at
    /// the top) and the person's other pages.
    pub fn folders(self) -> Option<[&'static str; 2]> {
        Some(match self {
            PageKind::Person => ["人", "People"],
            PageKind::Org => ["组织", "Organizations"],
            PageKind::Project => ["项目", "Projects"],
            PageKind::Topic => ["主题", "Topics"],
            PageKind::Journal => ["日记", "Journal"],
            PageKind::Me | PageKind::Other => return None,
        })
    }

    /// Its pages' sections, in order, in Chinese and English; none for other pages, whose
    /// sections are the person's.
    pub fn sections(self) -> &'static [(&'static str, &'static str)] {
        match self {
            PageKind::Me => ME_SECTIONS,
            PageKind::Person => PERSON_SECTIONS,
            PageKind::Org => ORG_SECTIONS,
            PageKind::Project => PROJECT_SECTIONS,
            PageKind::Topic => TOPIC_SECTIONS,
            PageKind::Journal => JOURNAL_SECTIONS,
            PageKind::Other => &[],
        }
    }

    /// Its sections' headings in `l`, joined for the model.
    pub fn section_names(self, l: Lang) -> String {
        self.sections().iter().map(|&(zh, en)| l.pick(zh, en)).collect::<Vec<_>>().join(l.pick("、", ", "))
    }

    /// Where `heading` comes among its sections, in either language; none for one not of them.
    pub fn rank(self, heading: &str) -> Option<usize> {
        self.sections().iter().position(|&(zh, en)| heading == zh || heading == en)
    }

    /// Whether `heading` is its dated section, which takes the newest item first.
    pub fn timeline(self, heading: &str) -> bool {
        self.rank(heading).is_some_and(|k| self.sections()[k] == TIMELINE)
    }
}

/// A page's kind, from its name: the folder it is in, or the person's own page at the top.
// @project-doc docs/domains/20261206-steward_wiki.md#wiki_pages
pub fn kind_of(name: &str) -> PageKind {
    match name.split_once('/') {
        Some((top, _)) => {
            PageKind::ALL.iter().copied().find(|k| k.folders().is_some_and(|f| f.contains(&top))).unwrap_or_default()
        }
        None if ME_NAMES.contains(&name) => PageKind::Me,
        None => PageKind::Other,
    }
}

/// `name` without a kind written after it in brackets (`张三（人）`, `Janus (Projects)`), when it
/// has one: a page's kind is its folder and part of no name. Page lists once wrote the kind that
/// way, and the steward took it for part of the name.
pub fn without_kind(name: &str) -> Option<&str> {
    let n = name.trim();
    let inner = n.strip_suffix('）').or_else(|| n.strip_suffix(')'))?;
    let open = inner.rfind(['（', '('])?;
    let word = inner[open..].trim_start_matches(['（', '(']).trim();
    let base = inner[..open].trim();
    let kind = PageKind::ALL
        .iter()
        .flat_map(|k| [k.label(Lang::Zh), k.label(Lang::En)])
        .any(|label| label.eq_ignore_ascii_case(word));
    (kind && !base.is_empty()).then_some(base)
}

/// The person's own page, in Chinese and English.
pub const ME_NAMES: [&str; 2] = ["我", "Me"];
/// Files Janus writes at the top of the wiki, which are no pages.
pub const RESERVED: [&str; 2] = ["index", "log"];

/// The longest item, summary and page name, in characters.
pub const ITEM_MAX: usize = 300;
pub const SUMMARY_MAX: usize = 600;
pub const NAME_MAX: usize = 60;

/// An item of a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// Its block id without the caret: `i3`.
    pub id: String,
    /// Its line, from 0, in the file.
    pub line: usize,
    /// The heading of its section; empty above the first one.
    pub section: String,
    /// Its words, without its footnote marks and block id.
    pub text: String,
    /// The footnotes it cites, in order.
    pub refs: Vec<String>,
}

/// What a page's file holds, as read.
#[derive(Clone, Debug, Default)]
pub struct Parsed {
    pub aliases: Vec<String>,
    /// Whether the person keeps it from the steward (`private: true`).
    pub private: bool,
    /// The lines of the summary (from, to), and its words.
    pub summary: Option<(usize, usize)>,
    pub summary_text: String,
    /// Each section's heading and line.
    pub sections: Vec<(String, usize)>,
    pub items: Vec<Item>,
    /// Footnotes by id: their line and words.
    pub footnotes: Vec<(String, usize, String)>,
    /// Lines in sections that are neither items nor footnotes: the person's own text.
    pub free: Vec<(String, usize, String)>,
}

impl Parsed {
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn footnote(&self, id: &str) -> Option<&str> {
        self.footnotes.iter().find(|(n, _, _)| n == id).map(|(_, _, t)| t.as_str())
    }

    /// The next free item id.
    pub fn next_id(&self) -> u32 {
        self.items.iter().filter_map(|i| i.id.strip_prefix('i')?.parse::<u32>().ok()).max().unwrap_or(0) + 1
    }
}

/// The front matter's lines (from, to), the closing `---` excluded; none without front matter.
fn front(lines: &[&str]) -> Option<(usize, usize)> {
    if lines.first().map(|l| l.trim_end()) != Some("---") {
        return None;
    }
    let end = lines.iter().skip(1).position(|l| l.trim_end() == "---")? + 1;
    Some((1, end))
}

/// An inline YAML list (`[a, "b"]`) or a single value, as strings.
fn list(v: &str) -> Vec<String> {
    let v = v.trim();
    let inner = v.strip_prefix('[').and_then(|v| v.strip_suffix(']')).unwrap_or(v);
    inner.split(',').map(|s| s.trim().trim_matches(['"', '\'']).trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// A footnote's id and words when `line` defines one: `[^id]: words`.
fn footnote(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("[^")?;
    let (id, words) = rest.split_once("]:")?;
    (!id.is_empty() && !id.contains(char::is_whitespace)).then(|| (id.to_string(), words.trim().to_string()))
}

/// An item's parts when `line` is one: a top-level bullet ending in `^iN`.
fn item_line(line: &str) -> Option<(String, String, Vec<String>)> {
    let body = line.trim_end().strip_prefix("- ")?;
    let (words, id) = body.rsplit_once(" ^")?;
    if !(id.starts_with('i') && id.len() > 1 && id[1..].chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let (text, refs) = marks(words);
    Some((id.to_string(), text, refs))
}

/// Words without their footnote marks (`[^id]`), and the marks' ids.
pub fn marks(words: &str) -> (String, Vec<String>) {
    let mut text = String::new();
    let mut refs = vec![];
    let mut rest = words;
    while let Some(at) = rest.find("[^") {
        match rest[at + 2..].find(']') {
            Some(end) if !rest[at + 2..at + 2 + end].contains(char::is_whitespace) => {
                text.push_str(&rest[..at]);
                refs.push(rest[at + 2..at + 2 + end].to_string());
                rest = &rest[at + 3 + end..];
            }
            _ => {
                text.push_str(&rest[..at + 2]);
                rest = &rest[at + 2..];
            }
        }
    }
    text.push_str(rest);
    (text.split_whitespace().collect::<Vec<_>>().join(" "), refs)
}

/// Read a page's file. What decides that a page is private is read here alone, so a byte order mark
/// before its first line counts for nothing here, wherever the text is from (Git holds it as it came).
pub fn parse(text: &str) -> Parsed {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines: Vec<&str> = text.lines().collect();
    let mut p = Parsed::default();
    let mut start = 0;
    if let Some((from, to)) = front(&lines) {
        let mut key = "";
        for l in &lines[from..to] {
            if let Some(v) = l.trim_start().strip_prefix("- ") {
                if key == "aliases" {
                    p.aliases.extend(list(v));
                }
                continue;
            }
            let Some((k, v)) = l.split_once(':') else { continue };
            key = k.trim();
            match key {
                "aliases" => p.aliases.extend(list(v)),
                "private" => p.private = v.trim() == "true",
                _ => {}
            }
        }
        start = to + 1;
    }
    // The title, then the summary until the first section, item or footnote.
    let mut i = start;
    while i < lines.len() && lines[i].trim().is_empty() {
        i += 1;
    }
    if i < lines.len() && lines[i].starts_with("# ") {
        i += 1;
    }
    let from = i;
    while i < lines.len()
        && !lines[i].starts_with("## ")
        && item_line(lines[i]).is_none()
        && footnote(lines[i]).is_none()
    {
        i += 1;
    }
    let words: Vec<&str> = lines[from..i].iter().map(|l| l.trim()).collect();
    let summary = words.join("\n").trim().to_string();
    if !summary.is_empty() {
        let first = from + lines[from..i].iter().position(|l| !l.trim().is_empty()).unwrap_or(0);
        let last = from + lines[from..i].iter().rposition(|l| !l.trim().is_empty()).unwrap_or(0);
        p.summary = Some((first, last + 1));
        p.summary_text = summary;
    }
    let mut section = String::new();
    for (n, l) in lines.iter().enumerate().skip(i) {
        if let Some(h) = l.strip_prefix("## ") {
            section = h.trim().to_string();
            p.sections.push((section.clone(), n));
        } else if let Some((id, words)) = footnote(l) {
            p.footnotes.push((id, n, words));
        } else if let Some((id, text, refs)) = item_line(l) {
            // A second item with the same id is the person's copy: only the first counts, the
            // copy is their own text until it is given an id of its own (`number_bullets`).
            if p.item(&id).is_none() {
                p.items.push(Item { id, line: n, section: section.clone(), text, refs });
            } else {
                p.free.push((section.clone(), n, l.to_string()));
            }
        } else if !l.trim().is_empty() {
            p.free.push((section.clone(), n, l.to_string()));
        }
    }
    p
}

/// An item's line as written: `- words [^e1] ^i3`.
pub fn render_item(id: &str, text: &str, refs: &[String]) -> String {
    let marks: String = refs.iter().map(|r| format!("[^{r}]")).collect();
    match marks.is_empty() {
        true => format!("- {} ^{id}", text.trim()),
        false => format!("- {} {marks} ^{id}", text.trim()),
    }
}

/// A new page's file: its other names, title, summary and nothing else yet.
pub fn new_page(name: &str, aliases: &[String], summary: &str) -> String {
    let mut out = String::new();
    if !aliases.is_empty() {
        let quoted: Vec<String> = aliases.iter().map(|a| janus_base::front_matter::quote(a)).collect();
        out.push_str(&format!("---\naliases: [{}]\n---\n", quoted.join(", ")));
    }
    out.push_str(&format!("# {}\n", name.rsplit('/').next().unwrap_or(name)));
    if !summary.trim().is_empty() {
        out.push_str(&format!("\n{}\n", summary.trim()));
    }
    out
}

/// A page's lines while they are changed; written back with `text`.
pub struct Lines(pub Vec<String>);

impl Lines {
    pub fn of(text: &str) -> Lines {
        Lines(text.lines().map(str::to_string).collect())
    }

    pub fn text(&self) -> String {
        let mut t = self.0.join("\n");
        t.push('\n');
        t
    }

    /// The line footnotes go before: the first footnote, else the end.
    fn notes_at(&self) -> usize {
        self.0.iter().position(|l| footnote(l).is_some()).unwrap_or(self.0.len())
    }

    /// Put `summary` in place of the summary there is, or under the title.
    pub fn set_summary(&mut self, summary: &str) {
        let p = parse(&self.text());
        let new: Vec<String> = summary.trim().lines().map(str::to_string).collect();
        match p.summary {
            Some((from, to)) => {
                self.0.splice(from..to, new);
            }
            None => {
                let lines: Vec<&str> = self.0.iter().map(String::as_str).collect();
                let mut at = front(&lines).map(|(_, to)| to + 1).unwrap_or(0);
                if self.0.get(at).is_some_and(|l| l.starts_with("# ")) {
                    at += 1;
                }
                let mut block = vec![String::new()];
                block.extend(new);
                self.0.splice(at..at, block);
            }
        }
    }

    /// Add an item under `section` of a page of `kind`: after its last line, or in the dated
    /// section by its date, newest first. A new section goes where the kind's order puts it, else before the
    /// footnotes.
    pub fn add_item(&mut self, kind: PageKind, section: &str, line: String) {
        let p = parse(&self.text());
        match p.sections.iter().position(|(h, _)| h == section) {
            // The dated section runs newest first: before the first item of its date or older.
            Some(k) if kind.timeline(section) => {
                let date = |l: &str| l.trim_start_matches("- ").chars().take(10).collect::<String>();
                let end = p.sections.get(k + 1).map(|(_, n)| *n).unwrap_or_else(|| self.notes_at());
                let mine = date(&line);
                let at = p
                    .items
                    .iter()
                    .filter(|it| it.section == section && it.line > p.sections[k].1 && it.line < end)
                    .find(|it| !dated(&mine) || date(&self.0[it.line]) <= mine)
                    .map(|it| it.line);
                let last = p.items.iter().filter(|it| it.section == section).map(|it| it.line + 1).max();
                self.0.insert(at.or(last).unwrap_or(p.sections[k].1 + 1), line);
            }
            Some(k) => {
                let end = p.sections.get(k + 1).map(|(_, n)| *n).unwrap_or_else(|| self.notes_at());
                let mut at = end;
                while at > p.sections[k].1 + 1 && self.0[at - 1].trim().is_empty() {
                    at -= 1;
                }
                self.0.insert(at, line);
            }
            None => {
                let heading = format!("## {}", section.trim());
                // Before the first section the kind puts after it.
                let later = kind.rank(section).and_then(|r| {
                    p.sections.iter().find(|(h, _)| kind.rank(h).is_some_and(|x| x > r)).map(|(_, n)| *n)
                });
                if let Some(at) = later {
                    self.0.splice(at..at, [heading, line, String::new()]);
                    return;
                }
                let mut at = self.notes_at();
                while at > 0 && self.0[at - 1].trim().is_empty() {
                    at -= 1;
                }
                let mut block = vec![String::new(), heading, line];
                if at < self.0.len() {
                    block.push(String::new());
                }
                self.0.splice(at..at, block);
            }
        }
    }

    /// Give the page these other names too (`aliases` in its front matter), those it has kept.
    pub fn add_aliases(&mut self, more: &[String]) {
        let p = parse(&self.text());
        let mut all = p.aliases.clone();
        for a in more {
            if !all.iter().any(|x| same_key(x) == same_key(a)) {
                all.push(a.clone());
            }
        }
        if all.len() == p.aliases.len() {
            return;
        }
        let quoted: Vec<String> = all.iter().map(|a| janus_base::front_matter::quote(a)).collect();
        let line = format!("aliases: [{}]", quoted.join(", "));
        let lines: Vec<&str> = self.0.iter().map(String::as_str).collect();
        match front(&lines) {
            Some((from, to)) => {
                // The old names go, written inline or as a list under the key.
                let mut keep = vec![line];
                let mut listing = false;
                for l in &self.0[from..to] {
                    if listing && l.trim_start().starts_with("- ") {
                        continue;
                    }
                    listing = l.split_once(':').is_some_and(|(k, _)| k.trim() == "aliases");
                    if !listing {
                        keep.push(l.clone());
                    }
                }
                self.0.splice(from..to, keep);
            }
            None => {
                self.0.splice(0..0, ["---".to_string(), line, "---".to_string()]);
            }
        }
    }

    /// Move item `id` to `section` of a page of `kind`, as it is; whether it was there.
    pub fn move_item(&mut self, kind: PageKind, id: &str, section: &str) -> bool {
        let Some(it) = parse(&self.text()).item(id).cloned() else { return false };
        let line = self.0.remove(it.line);
        self.add_item(kind, section, line);
        true
    }

    /// Put `line` in place of item `id`'s; whether it was there.
    pub fn replace_item(&mut self, id: &str, line: String) -> bool {
        let Some(it) = parse(&self.text()).item(id).cloned() else { return false };
        self.0[it.line] = line;
        true
    }

    /// Take item `id` out; whether it was there.
    pub fn remove_item(&mut self, id: &str) -> bool {
        let Some(it) = parse(&self.text()).item(id).cloned() else { return false };
        self.0.remove(it.line);
        true
    }

    /// Add footnote `id` at the end.
    pub fn add_note(&mut self, id: &str, words: &str) {
        if footnote(self.0.last().map(String::as_str).unwrap_or_default()).is_none() {
            while self.0.last().is_some_and(|l| l.trim().is_empty()) {
                self.0.pop();
            }
            self.0.push(String::new());
        }
        self.0.push(format!("[^{id}]: {}", words.trim()));
    }

    /// Give every top-level bullet in a section that has no block id, or the id of one above it
    /// (a copied line), the next free one from `next`: what the person wrote in their own editor
    /// becomes items they own. Whether any was given.
    pub fn number_bullets(&mut self, mut next: u32) -> bool {
        let p = parse(&self.text());
        let Some(first) = p.sections.first().map(|(_, n)| *n) else { return false };
        let mut seen = std::collections::HashSet::new();
        let mut changed = false;
        for n in first..self.0.len() {
            let l = &self.0[n];
            if !l.starts_with("- ") || l.trim().len() <= 2 || footnote(l).is_some() {
                continue;
            }
            match item_line(l) {
                Some((id, _, _)) if seen.insert(id.clone()) => {}
                Some((id, _, _)) => {
                    let words = l.trim_end().strip_suffix(&format!(" ^{id}")).unwrap_or(l).to_string();
                    self.0[n] = format!("{words} ^i{next}");
                    next += 1;
                    changed = true;
                }
                None => {
                    self.0[n] = format!("{} ^i{next}", l.trim_end());
                    next += 1;
                    changed = true;
                }
            }
        }
        changed
    }
}

/// What a name `valid_name` turns away has, as the person and the steward are told.
pub const NOT_IN_A_NAME: &str =
    r#"不能含 / \ : * ? " < > | # ^ [ ]，也不能叫 index、log 或 Windows 留用的名字（con、aux 等）"#;

/// Whether `name` may be a new page's title: not empty, not too long, not a file Janus writes,
/// nothing Obsidian's links or the file system read otherwise, on Windows either: the wiki may be
/// synced to it.
pub fn valid_name(name: &str) -> bool {
    let n = name.trim();
    !n.is_empty()
        && n == name
        && n.chars().count() <= NAME_MAX
        && !n.starts_with('.')
        && !RESERVED.iter().any(|r| r.eq_ignore_ascii_case(n))
        && !n.chars().any(|c| c.is_control() || "/\\:*?\"<>|#^[]".contains(c))
        && janus_base::paths::windows_takes(&format!("{n}.md"))
}

/// Words cut at their links (`[[页名]]`, `[[页名#…]]`, `[[页名|写法]]`): each part's words as
/// shown, and the page a link names.
pub fn parts(text: &str) -> Vec<(String, Option<String>)> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(at) = rest.find("[[") {
        let Some(end) = rest[at + 2..].find("]]") else { break };
        let inner = &rest[at + 2..at + 2 + end];
        let (target, shown) = match inner.split_once('|') {
            Some((t, s)) => (t, s),
            None => (inner, inner.split('#').next().unwrap_or(inner)),
        };
        let target = target.split('#').next().unwrap_or(target).trim();
        if target.is_empty() || inner.contains('\n') {
            out.push((rest[..at + 2].to_string(), None));
            rest = &rest[at + 2..];
            continue;
        }
        if at > 0 {
            out.push((rest[..at].to_string(), None));
        }
        out.push((shown.trim().to_string(), Some(target.to_string())));
        rest = &rest[at + 4 + end..];
    }
    if !rest.is_empty() {
        out.push((rest.to_string(), None));
    }
    // Plain words next to each other are one part.
    out.into_iter().fold(vec![], |mut acc: Vec<(String, Option<String>)>, (t, link)| {
        match acc.last_mut() {
            Some((last, None)) if link.is_none() => last.push_str(&t),
            _ => acc.push((t, link)),
        }
        acc
    })
}

/// Whether an item of the dated section begins with its date: `2026-12-05 …`, or a month,
/// `2026-09 至 2026-10 …`, for merged ones.
pub fn dated(text: &str) -> bool {
    let head: Vec<char> = text.chars().take(7).collect();
    head.len() == 7 && head.iter().enumerate().all(|(i, c)| if i == 4 { *c == '-' } else { c.is_ascii_digit() })
}

/// `line` with each link to `from` (as compared, `same_key`) made a link to `to`, the part after
/// `#` or `|` kept.
pub fn relink(line: &str, from: &str, to: &str) -> String {
    let key = same_key(from);
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find("[[") {
        let Some(end) = rest[at + 2..].find("]]") else { break };
        let inner = &rest[at + 2..at + 2 + end];
        let cut = inner.find(['#', '|']).unwrap_or(inner.len());
        out.push_str(&rest[..at + 2]);
        match same_key(inner[..cut].trim()) == key {
            true => out.push_str(&format!("{to}{}", &inner[cut..])),
            false => out.push_str(inner),
        }
        out.push_str("]]");
        rest = &rest[at + 4 + end..];
    }
    out.push_str(rest);
    out
}

/// The pages `text` links to, as written.
pub fn links(text: &str) -> Vec<String> {
    parts(text).into_iter().filter_map(|(_, link)| link).collect()
}

/// Whether `name` may name a page the person has, in a folder of the wiki or not: relative, no
/// part hidden or going up, each one the system takes for a file.
pub fn valid_path(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('\\')
        && name.split('/').all(|part| !part.starts_with('.') && janus_base::paths::is_file_name(part))
}

/// A name or alias as compared for "the same one": case, width and spaces aside.
pub fn same_key(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\u{3000}' => None,
            c if c.is_whitespace() || "·・-_".contains(c) => None,
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0),
            c => Some(c),
        })
        .flat_map(char::to_lowercase)
        .collect()
}
