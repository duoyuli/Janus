//! One page of the wiki as its Markdown file holds it, read and changed line by line: the lines a
//! change does not touch stay as they were, byte for byte, so the history keeps saying who wrote
//! each one, and whatever the person wrote in their own editor (Obsidian) stays.
//!
//! ```markdown
//! ---
//! kind: person
//! aliases: [老张]
//! ---
//! # 张三
//!
//! What the page is about, in a few lines (the summary).
//!
//! ## 工作
//! - 负责 Janus 的设计评审 [^emk2a9f1] ^i1
//!
//! [^emk2a9f1]: 「下周的设计评审还是张三来主持」——Janus 对话 · 2026-12-03
//! ```
//!
//! An item is a top-level bullet ending in an Obsidian block id (`^i1`), which links to it as
//! `[[张三#^i1]]`; its sources are footnotes whose ids name the citations Janus keeps.
// @project-doc docs/domains/20261202-assistant.md#wiki

use crate::wire::wire_enum;

wire_enum! {
    /// What a page is about.
    #[derive(Default)]
    pub enum PageKind {
        /// The person themselves: one page, 「我」.
        Me = "me",
        Project = "project",
        Person = "person",
        /// A company, a team, a group.
        Org = "org",
        Topic = "topic",
        /// Anything else; a page the person wrote without saying.
        #[default]
        Note = "note",
    }
}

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
    pub kind: PageKind,
    pub aliases: Vec<String>,
    /// Whether the person keeps it from the assistant (`private: true`).
    pub private: bool,
    /// The lines of the summary (from, to), and its words.
    pub summary: Option<(usize, usize)>,
    pub summary_text: String,
    /// Each section's heading and line.
    pub sections: Vec<(String, usize)>,
    pub items: Vec<Item>,
    /// Footnotes by id: their line and words.
    pub notes: Vec<(String, usize, String)>,
    /// Lines in sections that are neither items nor footnotes: the person's own text.
    pub free: Vec<(String, usize, String)>,
}

impl Parsed {
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn note(&self, id: &str) -> Option<&str> {
        self.notes.iter().find(|(n, _, _)| n == id).map(|(_, _, t)| t.as_str())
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

/// Read a page's file.
pub fn parse(text: &str) -> Parsed {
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
                "kind" => p.kind = PageKind::parse(v.trim().trim_matches(['"', '\''])).unwrap_or_default(),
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
            p.notes.push((id, n, words));
        } else if let Some((id, text, refs)) = item_line(l) {
            // A second item with the same id is the person's copy: only the first counts.
            if p.item(&id).is_none() {
                p.items.push(Item { id, line: n, section: section.clone(), text, refs });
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

/// A new page's file: its front matter, title, summary and nothing else yet.
pub fn new_page(name: &str, kind: PageKind, aliases: &[String], summary: &str) -> String {
    let mut out = format!("---\nkind: {}\n", kind.as_str());
    if !aliases.is_empty() {
        let quoted: Vec<String> = aliases.iter().map(|a| crate::front_matter::quote(a)).collect();
        out.push_str(&format!("aliases: [{}]\n", quoted.join(", ")));
    }
    out.push_str(&format!("---\n# {}\n", name.rsplit('/').next().unwrap_or(name)));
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

    /// Add an item under `section`, after its last line; a new section goes before the footnotes.
    pub fn add_item(&mut self, section: &str, line: String) {
        let p = parse(&self.text());
        match p.sections.iter().position(|(h, _)| h == section) {
            Some(k) => {
                let end = p.sections.get(k + 1).map(|(_, n)| *n).unwrap_or_else(|| self.notes_at());
                let mut at = end;
                while at > p.sections[k].1 + 1 && self.0[at - 1].trim().is_empty() {
                    at -= 1;
                }
                self.0.insert(at, line);
            }
            None => {
                let mut at = self.notes_at();
                while at > 0 && self.0[at - 1].trim().is_empty() {
                    at -= 1;
                }
                let mut block = vec![String::new(), format!("## {}", section.trim()), line];
                if at < self.0.len() {
                    block.push(String::new());
                }
                self.0.splice(at..at, block);
            }
        }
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

    /// Give every top-level bullet in a section that has no block id the next free one: what the
    /// person wrote in their own editor becomes items they own. Whether any was given.
    pub fn number_bullets(&mut self) -> bool {
        let p = parse(&self.text());
        let Some(first) = p.sections.first().map(|(_, n)| *n) else { return false };
        let mut next = p.next_id();
        let mut changed = false;
        for n in first..self.0.len() {
            let l = &self.0[n];
            if l.starts_with("- ") && l.trim().len() > 2 && item_line(l).is_none() && footnote(l).is_none() {
                self.0[n] = format!("{} ^i{next}", l.trim_end());
                next += 1;
                changed = true;
            }
        }
        changed
    }
}

/// Whether `name` may name a page the assistant writes: not empty, not too long, one file at the
/// top of the wiki, nothing Obsidian's links or the file system read otherwise.
pub fn valid_name(name: &str) -> bool {
    let n = name.trim();
    !n.is_empty()
        && n == name
        && n.chars().count() <= NAME_MAX
        && !n.starts_with('.')
        && !n.chars().any(|c| c.is_control() || "/\\:*?\"<>|#^[]".contains(c))
}

/// Whether `name` may name a page the person has, in a folder of the wiki or not: relative, no
/// part hidden or going up.
pub fn valid_path(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains('\\')
        && !name.chars().any(char::is_control)
        && name.split('/').all(|part| !part.is_empty() && !part.starts_with('.'))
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
