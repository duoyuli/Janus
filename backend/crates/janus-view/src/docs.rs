//! The Markdown files of a run: what the lead delivered, the outputs Janus saved, files the
//! agents' tool calls wrote, and files the agents only mentioned or read (absolute paths, paths
//! relative to the run's directory, or to where a command `cd`s first). Lists of the run's files
//! (the Mac app's 文件 page) leave out what was only mentioned; those
//! stay openable from the conversation that names them. The fold only collects candidates as events go by; the view lists those
//! that exist. These are also the only files of the working directory a client may read through the run
//! (`GET /api/runs/{id}/doc`).

use super::{links, text};
use janus_base::paths::{Written, is_elsewhere, is_whole, read};
use janus_base::sys::RealPath;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf, is_separator};

janus_base::wire_enum! {
    /// Where a document comes from, strongest first.
    #[derive(PartialOrd, Ord)]
    pub enum Source {
        /// A delivery handed it over, or the round changed it.
        Deliverable = "deliverable",
        /// An output Janus saved for a subtask.
        Output = "output",
        /// An agent's tool call edited or created it.
        Written = "written",
        /// An agent mentioned it, or only read it.
        Mentioned = "mentioned",
    }
}

/// A candidate as the events name it: its strongest source and its latest mention. A name read
/// off the end of a longer path (「南山铝业/FINAL_REPORT.md」 → `FINAL_REPORT.md`) is only a guess
/// for when that path is not there: `of` holds the paths it was read off, `alone` that it was also
/// written on its own.
#[derive(Clone, Debug)]
struct Found {
    source: Source,
    seq: i64,
    alone: bool,
    of: BTreeSet<String>,
}

/// The candidates collected so far, by the path as written.
#[derive(Clone, Debug, Default)]
pub(super) struct DocsFold {
    found: BTreeMap<String, Found>,
    /// The files deliveries list as changed, each with the latest one that did: counted from the top
    /// of the run's files (`Places::top`), not from where its sessions start.
    changed: BTreeMap<String, i64>,
    /// Where its sessions start in a copy; empty without one.
    copy: String,
}

/// Where the paths a run's events name are read from.
#[derive(Clone, Copy, Debug)]
pub(super) struct Places<'a> {
    /// The run's directory, where its sessions start.
    pub workdir: &'a str,
    /// The top of its files: its worktree's when it has one, else `workdir`.
    pub top: &'a str,
    pub home: &'a Path,
    /// Where a worktree that is gone went.
    pub moved: Option<&'a Moved>,
}

impl Places<'_> {
    fn at(&self, raw: &str, from: &str) -> String {
        let p = normalize(raw, from, self.home);
        self.moved.map_or(p.clone(), |m| m.apply(&p))
    }
}

impl DocsFold {
    fn add(&mut self, path: &str, source: Source, seq: i64, of: Option<&str>) {
        if !is_markdown(path) {
            return;
        }
        let f = self.found.entry(read(path)).or_insert(Found { source, seq, alone: false, of: BTreeSet::new() });
        f.source = f.source.min(source);
        f.seq = f.seq.max(seq);
        match of {
            Some(full) => {
                f.of.insert(read(full));
            }
            None => f.alone = true,
        }
    }

    /// The chat was put in a project (`run.in_project`): what it named in its own directory is
    /// where its files went, under the name each got there.
    fn moved(&mut self, d: &Value) {
        let (from, to) = (text(&d["from"]), text(&d["workdir"]));
        let names: Vec<(String, String)> =
            super::list(&d["files"]).iter().map(|f| (text(&f["name"]), text(&f["to"]))).collect();
        let at = |raw: &str| {
            let rel = match Path::new(raw).name_from(Path::new(&from)) {
                Some(rel) if !from.is_empty() => rel,
                _ if is_whole(raw) => return raw.to_string(),
                _ => raw.trim_start_matches("./").to_string(),
            };
            let (top, rest) = rel.split_once('/').map_or((rel.as_str(), String::new()), |(t, r)| (t, format!("/{r}")));
            let top = names.iter().find(|(name, _)| name == top).map_or(top, |(_, to)| to.as_str());
            Path::new(&to).at(&format!("{top}{rest}")).written()
        };
        for (raw, f) in std::mem::take(&mut self.found) {
            let of = f.of.iter().map(|p| at(p)).collect();
            self.found.insert(at(&raw), Found { of, ..f });
        }
    }

    pub(super) fn apply(&mut self, e: &Event, d: &Value) {
        match e.kind() {
            EventKind::RunInProject => {
                self.moved(d);
                self.copy = if d["worktree"].is_object() { text(&d["workdir"]) } else { String::new() };
                return;
            }
            // The run a chat became works in its copy, which moved with it.
            EventKind::RunCreated if d["worktree"].is_object() => {
                let before = std::mem::replace(&mut self.copy, text(&d["workdir"]));
                if !before.is_empty() && before != self.copy {
                    self.moved(&serde_json::json!({ "from": before, "workdir": self.copy }));
                }
            }
            EventKind::RunDelivered => {
                for a in super::list(&d["deliverables"]) {
                    self.add(&text(&a["path"]), Source::Deliverable, e.seq, None);
                }
                // The files the round changed are what it delivers too, Git or not: without Git
                // they are the only record of what the members wrote (a report in the work folder).
                for p in super::texts(&d["changed"]) {
                    if is_markdown(&p) {
                        self.changed.insert(p, e.seq);
                    }
                }
            }
            EventKind::OutputCreated => {
                self.add(&text(&d["path"]), Source::Output, e.seq, None);
                return;
            }
            // The files a tool call edited (`paths`); a read names its file only in its text.
            EventKind::ToolCall => {
                for p in super::texts(&d["paths"]) {
                    self.add(&p, Source::Written, e.seq, None);
                }
            }
            // Janus's own prompts quote instructions, not files the members produced; status lines
            // repeat tool calls.
            EventKind::SessionPrompt | EventKind::MemberStatus => return,
            _ => {}
        }
        let mut all = vec![];
        match d {
            // Not the files a delivery lists, taken above: read as words they would be looked for
            // from another folder.
            Value::Object(o) if e.kind() == EventKind::RunDelivered => {
                o.iter().filter(|(k, _)| *k != "changed").for_each(|(_, v)| strings(v, &mut all))
            }
            _ => strings(d, &mut all),
        }
        all.push(e.text.as_str());
        for s in all {
            for m in mentions(s) {
                self.add(&m.path, Source::Mentioned, e.seq, m.of.as_deref());
            }
        }
    }

    /// The documents that exist now, deliverables first, then outputs, then mentions; newest
    /// first in each. Relative paths are read from the run's directory, a delivery's changed files from
    /// the top of its files; those of a worktree that is gone (a run left alone since it was merged) in
    /// the repository its result was brought back to, where they are now (FL-19).
    ///
    /// One on another computer that was only named (`\\server\share\a.md`) is not looked for, unless the run or the
    /// person's own folder is there: that computer would learn who the person is.
    pub(super) fn existing(&self, places: Places, exists: impl Fn(&str) -> bool) -> Vec<Doc> {
        let own = [Path::new(places.workdir), Path::new(places.top), places.home];
        let ours = |p: &Path| own.iter().any(|dir| !dir.as_os_str().is_empty() && p.starts_with(dir));
        let exists = |p: &str| (!is_elsewhere(Path::new(p)) || ours(Path::new(p))) && exists(p);
        let at = |raw: &str| places.at(raw, places.workdir);
        let mut docs: BTreeMap<String, (Source, i64)> = BTreeMap::new();
        for (raw, f) in &self.found {
            // Only ever the end of a longer path that is there: that path is the document, and a
            // file of the same name elsewhere (an older one in the work folder) is not.
            if !f.alone && f.of.iter().any(|full| exists(&at(full))) {
                continue;
            }
            let d = docs.entry(at(raw)).or_insert((f.source, f.seq));
            d.0 = d.0.min(f.source);
            d.1 = d.1.max(f.seq);
        }
        for (raw, seq) in &self.changed {
            let d = docs.entry(places.at(raw, places.top)).or_insert((Source::Deliverable, *seq));
            *d = (Source::Deliverable, d.1.max(*seq));
        }
        let mut out: Vec<Doc> = docs
            .into_iter()
            .filter(|(p, _)| exists(p))
            .map(|(path, (source, seq))| Doc::new(path, source, seq, places.workdir))
            .collect();
        out.sort_by(|a, b| (a.source, -a.seq, &a.path).cmp(&(b.source, -b.seq, &b.path)));
        out
    }
}

/// A document of the run, and how the menu names it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Doc {
    pub path: String,
    pub source: Source,
    /// The latest event that delivered, saved or mentioned it.
    pub seq: i64,
    /// Inside the run's directory, the path from there; elsewhere, the path as people write it (`tilde`).
    pub label: String,
    /// Its file name, and the folder it is in (`tilde`).
    pub name: String,
    pub dir: String,
}

impl Doc {
    fn new(path: String, source: Source, seq: i64, workdir: &str) -> Doc {
        let dir_of = |p: &str| Path::new(p).parent().map(Written::written).unwrap_or_default();
        let label = match Path::new(&path).name_from(Path::new(workdir)) {
            Some(rel) if !workdir.is_empty() => rel,
            _ => tilde(&path),
        };
        let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let dir = tilde(&dir_of(&path));
        Doc { path, source, seq, label, name, dir }
    }
}

/// A path for display: `/Users/me/x` reads `~/x`. One of Windows reads as it is, as people write them there.
pub fn tilde(p: &str) -> String {
    for root in ["/Users/", "/home/"] {
        if let Some(rest) = p.strip_prefix(root)
            && let Some((user, tail)) = rest.split_once('/')
            && !user.is_empty()
        {
            return format!("~/{tail}");
        }
    }
    p.to_string()
}

/// Paths under `from` (a run's worktree) read under `to` (its repository) instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub from: String,
    pub to: String,
}

impl Moved {
    fn apply(&self, path: &str) -> String {
        match Path::new(path).name_from(Path::new(&self.from)) {
            Some(rest) if rest.is_empty() => self.to.clone(),
            Some(rest) => Path::new(&self.to).at(&rest).written(),
            None => path.to_string(),
        }
    }

    /// Where a run's worktree, whose top was `top`, went when it is gone: `repo`, where accepting
    /// brought the result. None while it is there.
    pub fn of(top: &str, repo: &str, exists: impl Fn(&str) -> bool) -> Option<Moved> {
        (!repo.is_empty() && !top.is_empty() && !exists(top)).then(|| Moved { from: top.into(), to: repo.into() })
    }
}

/// The top of the files of a run whose sessions start in `workdir`: its worktree at `work`, which may
/// be gone, when `workdir` is in it (or is it), else `workdir`.
pub(super) fn top_of(workdir: &str, work: &Path) -> String {
    // Agents' tools, and so `workdir`, name the real folder; the one above a worktree stays.
    let real = work.parent().and_then(|p| p.real_path().ok()).zip(work.file_name()).map(|(p, name)| p.join(name));
    let tops = [Some(work.to_path_buf()), real];
    let top = tops.into_iter().flatten().find(|top| Path::new(workdir).starts_with(top));
    top.map_or_else(|| workdir.to_string(), |top| top.written())
}

pub fn is_markdown(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

/// `~/x` from the person's `home`, a relative path from `workdir`, with `.` and `..` worked out.
pub fn normalize(path: &str, workdir: &str, home: &Path) -> String {
    let mut p = PathBuf::from(path);
    if path.starts_with("~/") {
        p = janus_base::util::expand_home(path, home);
    } else if !Path::new(path).has_root() && !workdir.is_empty() {
        p = Path::new(workdir).join(path);
    }
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out.written()
}

/// Every string in a JSON value.
fn strings<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
    match v {
        Value::String(s) => out.push(s),
        Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        Value::Object(o) => o.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

/// A character that ends an absolute path written in prose.
fn stops(c: char) -> bool {
    c.is_whitespace() || "\"'`<>()[]{}|,;，。；：、（）「」！？*".contains(c)
}

/// A character before which no path starts: it would be the middle of a word or a path, in any
/// script (「南山铝业/FINAL_REPORT.md」 is one relative path, not `/FINAL_REPORT.md`).
fn joins(c: char) -> bool {
    c.is_alphanumeric() || "_.-~".contains(c) || is_separator(c)
}

/// A character a name in a path is made of.
fn name_char(c: char) -> bool {
    c.is_alphabetic() || c.is_numeric() || "_.-".contains(c)
}

/// Whether the text after a match continues a word, so the match is not a whole name.
fn continues(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
}

/// `.md` or `.markdown` ends `s[..end]`.
fn markdown_end(s: &[char], end: usize) -> bool {
    let ends = |suffix: &str| {
        let n = suffix.chars().count();
        end >= n && s[end - n..end].iter().copied().eq(suffix.chars())
    };
    ends(".md") || ends(".markdown")
}

/// How long the start of an absolute path is at `s[i]`: a separator, `~`, or a drive (`C:\`) where there are any.
fn whole_start(s: &[char], i: usize) -> Option<usize> {
    if is_separator(s[i]) || s[i] == '~' {
        return Some(1);
    }
    let start: String = s[i..].iter().take(3).collect();
    is_whole(&start).then_some(3)
}

/// Absolute paths (`/…`, `~…` or `C:\…`) ending in a Markdown name, the shortest from each start.
fn absolute(s: &[char]) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut i = 0;
    'start: while i < s.len() {
        if let Some(n) = whole_start(s, i).filter(|_| i == 0 || !joins(s[i - 1])) {
            let mut end = i + n;
            loop {
                if markdown_end(s, end) && end >= i + 4 && !continues(s.get(end)) {
                    out.push((i, end));
                    i = end;
                    continue 'start;
                }
                if end >= s.len() || stops(s[end]) {
                    break;
                }
                end += 1;
            }
        }
        i += 1;
    }
    out
}

/// Relative paths (names joined by `/`) ending in a Markdown name, the longest from each start.
fn relative(s: &[char]) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut i = 0;
    while i < s.len() {
        if !name_char(s[i]) || (i > 0 && joins(s[i - 1])) {
            i += 1;
            continue;
        }
        // The names from here: a separator only between two of them.
        let mut end = i;
        while end < s.len()
            && (name_char(s[end]) || (is_separator(s[end]) && s.get(end + 1).is_some_and(|c| name_char(*c))))
        {
            end += 1;
        }
        let found = (i + 1..=end).rev().find(|&e| {
            let n = if markdown_end(s, e) { if s[e - 1] == 'n' { 9 } else { 3 } } else { return false };
            // The name before the suffix is not empty and does not end in a separator.
            e > i + n && !is_separator(s[e - n - 1]) && !continues(s.get(e))
        });
        match found {
            Some(e) => {
                out.push((i, e));
                i = e;
            }
            None => i += 1,
        }
    }
    out
}

/// A Markdown path written in text; `of`: it is the end of a longer path also written there, and
/// stands for a document only when that one is not there.
pub struct Mention {
    pub path: String,
    pub of: Option<String>,
}

/// Markdown paths written in a piece of text. A relative name glued to Chinese text
/// ("生成README.md") also yields the name without the Chinese prefix, and "a.md/b.md" yields each
/// name, each `of` the whole; the existence check later keeps the real one.
pub fn mentions(text: &str) -> Vec<Mention> {
    if !text.contains(".md") && !text.contains(".markdown") {
        return vec![];
    }
    // A command that moves first (`cd 南山铝业 && head FINAL_REPORT.md`) names its files from there.
    let from = moved_to(text);
    let mut out = found_in(text);
    if let Some(dir) = from {
        for m in &mut out {
            if !is_whole(&m.path) {
                let dir = dir.trim_end_matches(is_separator);
                m.path = format!("{dir}/{}", m.path);
                m.of = m.of.take().map(|o| format!("{dir}/{o}"));
            }
        }
    }
    out
}

/// The folder a shell command goes to before anything else (`cd <dir> &&` or `cd <dir>;`).
fn moved_to(text: &str) -> Option<&str> {
    let rest = text.trim_start().strip_prefix("cd ")?.trim_start();
    let end = rest.find(|c: char| c.is_whitespace() || c == ';' || c == '&')?;
    let dir = rest[..end].trim_matches(|c| c == '"' || c == '\'');
    let after = rest[end..].trim_start();
    (!dir.is_empty() && (after.starts_with("&&") || after.starts_with(';'))).then_some(dir)
}

/// The files links lead to by more than a plain path (`[a](a b.md)`, `<…>`, `%20`), which the words around
/// them do not end, and `text` without those paths: `b.md` is no file of its own there.
fn linked(text: &str) -> (Vec<Mention>, String) {
    let mut out = vec![];
    let mut rest = text.to_string();
    for link in links::inline(text).into_iter().rev() {
        let written = &text[link.at.clone()];
        let plain = |c: char| !stops(c) && c != '%';
        let Some(path) = links::path_of(&link.target).filter(|p| is_markdown(p)) else { continue };
        if path != written || !written.chars().all(plain) {
            rest.replace_range(link.at, " ");
            out.push(Mention { path, of: None });
        }
    }
    (out, rest)
}

fn found_in(text: &str) -> Vec<Mention> {
    let (mut out, text) = linked(text);
    let chars: Vec<char> = text.chars().collect();
    let mut rest = text;
    for (a, b) in absolute(&chars) {
        let m: String = chars[a..b].iter().collect();
        rest = rest.replace(&m, " ");
        out.push(Mention { path: m, of: None });
    }
    let rest: Vec<char> = rest.chars().collect();
    for (a, b) in relative(&rest) {
        let m: String = rest[a..b].iter().collect();
        out.push(Mention { path: m.clone(), of: None });
        // The Latin end of a name glued to Chinese text: 「生成README.md」 → `README.md`.
        let latin = |c: char| c.is_ascii_alphanumeric() || "_.-".contains(c) || is_separator(c);
        let tail = m.char_indices().rev().take_while(|(_, c)| latin(*c)).last().map(|(k, _)| k);
        if let Some(k) = tail {
            let t = m[k..].trim_start_matches(is_separator);
            let start = m.len() - t.len();
            if start != 0 && !t.is_empty() {
                out.push(Mention { path: t.to_string(), of: Some(m.clone()) });
            }
        }
        let parts: Vec<&str> = m.split(is_separator).filter(|p| is_markdown(p)).collect();
        if parts.len() > 1 {
            out.extend(parts.into_iter().map(|p| Mention { path: p.to_string(), of: Some(m.clone()) }));
        }
    }
    out
}
