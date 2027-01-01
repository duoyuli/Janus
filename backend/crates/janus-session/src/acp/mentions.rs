//! `@` and a file of the working directory: the word being typed (`typing`), the files that match it
//! (`FileIndex`), how the one picked is written into the message (`written`), and the resource links the
//! message goes to the agent with (`resource_links`). One file, so that what the menu writes is what is
//! read back.

use janus_base::files;
use janus_base::paths::{self, Written};
use janus_base::search::{Hit, hit, is_cjk};
use janus_base::sys::RealPath;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use unicode_normalization::UnicodeNormalization;

/// Whether the `@` at byte `at` of `text` can name a file: at the start, after a space, after punctuation,
/// and right after Chinese, which is written without spaces. After any other letter, or what an address
/// has before one (`me@example.com`, `https://x.com/@me`), it is part of that.
fn begins(text: &str, at: usize) -> bool {
    text[..at]
        .chars()
        .next_back()
        .is_none_or(|c| c.is_whitespace() || is_cjk(c) || !(c.is_alphanumeric() || "._%+-/\\@&=#~".contains(c)))
}

/// A file being typed where the caret is.
#[derive(Debug, PartialEq, Eq)]
pub struct Typing {
    /// Where its `@` is in what is before the caret.
    pub at: usize,
    /// What is typed of it, without a quote around it.
    pub file: String,
    /// How much of what is after the caret is of it, too.
    pub over: usize,
}

/// The file being typed between `before` and `after` the caret. With a quote after the `@` it goes on over
/// spaces, until the quote that closes it.
pub fn typing(before: &str, after: &str) -> Option<Typing> {
    let (at, _) = before.rmatch_indices('@').find(|(at, _)| begins(before, *at))?;
    let rest = &before[at + 1..];
    if let Some(quoted) = rest.strip_prefix('"') {
        let line = after.split('\n').next().unwrap_or_default();
        let (more, over) = line.find('"').map_or(("", 0), |end| (&line[..end], end + 1));
        return (!quoted.contains(['"', '\n'])).then(|| Typing { at, file: format!("{quoted}{more}"), over });
    }
    // Put before a word already there, it is that word it asks for.
    let over = after.find(|c: char| !(c.is_ascii_alphanumeric() || "._-/".contains(c))).unwrap_or(after.len());
    (!rest.contains(char::is_whitespace)).then(|| Typing { at, file: format!("{rest}{}", &after[..over]), over })
}

/// How `path` is mentioned in a message: in quotes when it has a space in it, as Claude Code writes one.
pub fn written(path: &str) -> String {
    let quoted = path.contains(char::is_whitespace) && !path.contains('"');
    if quoted { format!("@\"{path}\"") } else { format!("@{path}") }
}

/// How a mention of something in folder `path` starts.
pub fn open(path: &str) -> String {
    let written = written(path);
    written.strip_suffix('"').map_or(written.clone(), str::to_owned)
}

/// The most files one message is looked through for: a long text pasted in may have an `@` at every word.
const LOOKS: usize = 10_000;

/// The files and folders the person mentioned in a message, as ACP resource links: every agent takes
/// them, and reads the file itself. They are in the working directory `cwd`; one that is not in the copy
/// `cwd` is, like a file the person has not committed, is linked where it is in their own folder.
// @project-doc docs/domains/20261206-run_workdir.md#mentions
pub(crate) fn resource_links(text: &str, cwd: &Path) -> Vec<Value> {
    let Ok(here) = cwd.real_path() else { return vec![] };
    let theirs = janus_model::worktrees::made_from(&here);
    let mut looks = LOOKS;
    let mut past = 0;
    let mut out: Vec<Value> = vec![];
    for (at, _) in text.match_indices('@') {
        if at < past || !begins(text, at) {
            continue;
        }
        if looks == 0 {
            break;
        }
        let rest = &text[at + 1..text.floor_char_boundary(at + 1 + PATH)];
        // The longer name: the copy may have the folder of a file it does not have.
        let mut best: Option<Mention> = None;
        for root in std::iter::once(&here).chain(&theirs) {
            let found = mention(rest, root, &mut looks);
            if found.as_ref().is_some_and(|f| best.as_ref().is_none_or(|b| f.len > b.len)) {
                best = found;
            }
        }
        let Some(found) = best else { continue };
        past = at + 1 + found.len;
        let uri = paths::file_url(&found.real);
        if out.iter().all(|x| x["uri"] != uri.as_str()) {
            out.push(json!({ "type": "resource_link", "uri": uri, "name": found.name }));
        }
    }
    out
}

/// A file or folder found behind an `@`.
struct Mention {
    /// Its path from the folder looked in; a folder's ends with `/`.
    name: String,
    real: PathBuf,
    /// How many bytes of the message name it.
    len: usize,
}

/// What `rest`, which follows an `@`, names in `root` (a real path): the quoted path, or the longest one
/// there is. Nothing out of `root`, by `..` or by a link.
fn mention(rest: &str, root: &Path, looks: &mut usize) -> Option<Mention> {
    if let Some((quoted, _)) = rest.strip_prefix('"').and_then(|r| r.split_once(['"', '\n'])) {
        let parts: Vec<&str> =
            quoted.trim_end_matches(std::path::is_separator).split(std::path::is_separator).collect();
        if parts.iter().all(|p| paths::is_file_name(p)) {
            *looks = looks.saturating_sub(1);
            if let Some((name, real)) = there(root, &parts.join("/")) {
                return Some(Mention { name, real, len: quoted.len() + 2 });
            }
        }
    }
    let line = rest.split('\n').next().unwrap_or_default();
    let (mut folder, mut from) = (String::new(), 0);
    while line[from..].strip_prefix("./").is_some() {
        from += 2;
    }
    loop {
        let part = &line[from..];
        let end = part.find(std::path::is_separator).unwrap_or(part.len());
        if end < part.len()
            && let Some(name) = look(root, &folder, &part[..end], looks).filter(|n| n.ends_with('/'))
        {
            folder = name;
            from += end + 1;
            continue;
        }
        // The longest file name `part` starts with, where a name can end.
        let ends = part[..end].char_indices().map(|(i, c)| i + c.len_utf8()).take(NAME).filter(|&i| ends(part, i));
        for i in ends.collect::<Vec<_>>().into_iter().rev() {
            if let Some(name) = look(root, &folder, &part[..i], looks).filter(|n| !n.ends_with('/')) {
                let (name, real) = there(root, &name)?;
                return Some(Mention { name, real, len: from + i });
            }
        }
        // A folder by itself: no name goes on after its `/`.
        let alone = !folder.is_empty() && !part.starts_with("..") && !goes_on(part, true);
        let (name, real) = there(root, &folder).filter(|_| alone)?;
        return Some(Mention { name, real, len: from });
    }
}

/// The most characters a file's name has, and the most bytes a path is read as.
const NAME: usize = 255;
const PATH: usize = 4096;

/// Whether a path written in `text` can end at byte `at`, which is not in the middle of a word or a number.
fn ends(text: &str, at: usize) -> bool {
    let last = text[..at].chars().next_back();
    last.is_some_and(|c| !c.is_whitespace() && c != '.' && !goes_on(&text[at..], c.is_ascii()))
}

/// Whether the name before `rest` seems to go on in it. A space or punctuation ends it, and so does Chinese
/// after a name that is not (`ascii`): `@main.rs的开头`.
fn goes_on(rest: &str, ascii: bool) -> bool {
    let mut rest = rest.chars();
    match rest.next() {
        None => false,
        Some('.') => rest.next().is_some_and(char::is_alphanumeric),
        Some('_' | '-' | '@') => true,
        Some(c) if c.is_alphanumeric() => !(ascii && is_cjk(c)),
        Some(c) => std::path::is_separator(c),
    }
}

/// `name` in `folder` of `root` as a path from there, a folder's with `/` at its end; `None` when there is
/// no such file, or no more `looks`.
fn look(root: &Path, folder: &str, name: &str, looks: &mut usize) -> Option<String> {
    if *looks == 0 || !paths::is_file_name(name) {
        return None;
    }
    *looks -= 1;
    let path = format!("{folder}{name}");
    let meta = root.at(&path).metadata().ok()?;
    Some(if meta.is_dir() { path + "/" } else { path })
}

/// The file or folder at `path` in `root` (a real path), with a folder's `/`, and where it really is;
/// `None` when it is not there or a link leads out of `root`.
fn there(root: &Path, path: &str) -> Option<(String, PathBuf)> {
    let real = root.at(path.trim_end_matches('/')).real_path().ok()?;
    let meta = real.metadata().ok().filter(|m| real.starts_with(root) && (m.is_dir() || m.is_file()))?;
    Some((if meta.is_dir() { format!("{}/", path.trim_end_matches('/')) } else { path.to_string() }, real))
}

/// A file the `@` menu offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// From the working directory; a folder's ends with `/`.
    pub path: String,
    /// It is not in the copy worked in, only in the person's own folder (`resource_links`).
    pub outside: bool,
}

/// The files of each working directory the composer's `@` menu searched lately (`Sessions::files`): a draft
/// asks again at every pause in typing, and listing a big repository each time costs more than the search
/// itself.
#[derive(Default)]
pub struct FileIndex(Mutex<HashMap<PathBuf, Arc<Mutex<Option<Kept>>>>>);

/// A listing, and how long it stands.
struct Kept {
    until: Instant,
    listing: Arc<Listing>,
}

/// What is in a working directory.
#[derive(Default)]
struct Listing {
    entries: Vec<Entry>,
    /// There is more than was listed.
    cut: bool,
}

struct Entry {
    found: Found,
    /// The path as it is matched (`folded`), without a folder's `/`.
    low: String,
    /// Where in `low` its name starts.
    name: usize,
}

impl Entry {
    fn new(path: String, outside: bool) -> Entry {
        let low = folded(path.trim_end_matches('/'));
        let name = low.rfind('/').map_or(0, |i| i + 1);
        Entry { found: Found { path, outside }, low, name }
    }

    fn folder(&self) -> bool {
        self.found.path.ends_with('/')
    }
}

/// `text` as it is matched: small letters, in one spelling (a Mac may write `é` as two characters).
fn folded(text: &str) -> String {
    if text.is_ascii() { text.to_ascii_lowercase() } else { text.nfc().collect::<String>().to_lowercase() }
}

impl FileIndex {
    /// How long a listing stands at least: agents add files as they work.
    const FRESH: Duration = Duration::from_secs(3);

    /// The files and folders in `cwd` that match `typed`, best first: those Git tracks or would, and
    /// outside Git what is found there (`files::listed`).
    pub fn search(&self, cwd: &Path, typed: &str, limit: usize) -> Vec<Found> {
        let Ok(root) = cwd.real_path() else { return vec![] };
        let typed = folded(&paths::slashed(typed));
        let typed = typed.strip_prefix("./").unwrap_or(&typed);
        let listing = self.listing(&root);
        // Past what was listed, the folder typed is looked into by itself.
        let inside = typed.rfind('/').map(|i| &typed[..i]).filter(|_| listing.cut);
        let more: Vec<Entry> = inside
            .filter(|folder| folder.split('/').all(paths::is_file_name))
            .and_then(|folder| there(&root, folder))
            .map(|(folder, real)| {
                files::beside(&real).into_iter().map(|f| Entry::new(folder.clone() + &f, false)).collect()
            })
            .unwrap_or_default();
        let theirs = janus_model::worktrees::made_from(&root);
        let mut seen = HashSet::new();
        // Only what can be linked is offered: a listing may be older than the disk, a link may lead out, and a
        // mention is on one line.
        let linked = |f: &Found| {
            let root = if f.outside { theirs.as_ref() } else { Some(&root) };
            !f.path.contains(char::is_control) && root.is_some_and(|root| there(root, &f.path).is_some())
        };
        best(listing.entries.iter().chain(&more), typed, limit * 4)
            .filter(|f| seen.insert(&f.path) && linked(f))
            .take(limit)
            .cloned()
            .collect()
    }

    /// The listing of `root`, listed again once it is too old: after `FRESH`, or later where listing takes
    /// long. Whoever asks while it is being listed waits for that one, and nobody asking for another
    /// working directory does.
    fn listing(&self, root: &Path) -> Arc<Listing> {
        let slot = {
            let mut kept = self.0.lock().unwrap();
            kept.retain(|_, slot| {
                let Ok(slot) = slot.try_lock() else { return true };
                slot.as_ref().is_some_and(|k| k.until > Instant::now())
            });
            kept.entry(root.to_path_buf()).or_default().clone()
        };
        let mut slot = slot.lock().unwrap();
        if let Some(kept) = slot.as_ref().filter(|k| k.until > Instant::now()) {
            return kept.listing.clone();
        }
        let began = Instant::now();
        let listing = Arc::new(list(root));
        let until = Instant::now() + Self::FRESH.max(began.elapsed() * 20);
        *slot = Some(Kept { until, listing: listing.clone() });
        listing
    }
}

/// What is in `root` now, and what the person's own folder has beside it when it is a copy of that.
fn list(root: &Path) -> Listing {
    let mut paths = match janus_base::git::in_repo(root) {
        true => janus_base::git::files(root, &["ls-files", "--cached", "--others", "--exclude-standard"]),
        false => None,
    }
    .unwrap_or_default();
    let mut cut = false;
    // A folder a repository around it ignores has nothing to say by Git, either.
    if paths.is_empty() {
        (paths, cut) = files::listed(root, files::WALKED, Duration::from_millis(700));
    }
    let mut theirs = janus_model::worktrees::made_from(root)
        .and_then(|theirs| janus_base::git::files(&theirs, &["ls-files", "--others", "--exclude-standard"]))
        .unwrap_or_default();
    theirs.retain(|p| !root.at(p).exists());
    let mut folders = BTreeSet::new();
    for path in &paths {
        let mut at = path.as_str();
        while let Some((folder, _)) = at.rsplit_once('/') {
            if !folders.insert(folder.to_string()) {
                break;
            }
            at = folder;
        }
    }
    let folders = folders.into_iter().map(|f| Entry::new(f + "/", false));
    let files = paths.into_iter().map(|p| Entry::new(p, false));
    Listing { entries: folders.chain(files).chain(theirs.into_iter().map(|p| Entry::new(p, true))).collect(), cut }
}

/// How well an entry matches: the lower, the better. By what matched (`rank`) and how, a file before a
/// folder, the shorter path first.
type Rank<'a> = (u8, usize, usize, bool, usize, &'a str);

/// The `limit` of `entries` that match `typed` best, best first.
fn best<'a>(entries: impl Iterator<Item = &'a Entry>, typed: &str, limit: usize) -> impl Iterator<Item = &'a Found> {
    let mut ranked: Vec<(Rank, &Entry)> = entries.filter_map(|e| Some((rank(e, typed)?, e))).collect();
    if ranked.len() > limit {
        ranked.select_nth_unstable_by(limit, |a, b| a.0.cmp(&b.0));
        ranked.truncate(limit);
    }
    ranked.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    ranked.into_iter().map(|(_, e)| &e.found)
}

/// How `e` matches `typed` (`folded`): by its name, or by its path, all of it once there is a `/` in what is
/// typed. Nothing typed yet, or a folder just entered, starts with what is right there.
fn rank<'a>(e: &'a Entry, typed: &str) -> Option<Rank<'a>> {
    let (low, name) = (e.low.as_str(), &e.low[e.name..]);
    let folder = typed.strip_suffix('/');
    let deep = if typed.is_empty() || folder.is_some() { low.matches('/').count() } else { 0 };
    let rank = |tier, apart| Some((tier, deep, apart, e.folder(), low.len(), low));
    if folder == Some(low) && e.folder() {
        return rank(0, 0);
    }
    if typed.is_empty() {
        return Some((1, deep, usize::from(low.starts_with('.')), false, 0, low));
    }
    let whole = typed.contains('/');
    match hit(if whole { low } else { name }, typed) {
        Some(Hit::Whole) => rank(0, 0),
        Some(Hit::Start) if name.rsplit_once('.').is_some_and(|(stem, _)| stem == typed) => rank(0, 0),
        Some(Hit::Start) => rank(1, 0),
        Some(Hit::Word(at)) => rank(2, at),
        Some(Hit::Inside(at)) => rank(3, if whole { 0 } else { at }),
        // In the letters of a long path there is a little of everything: only where they are close.
        Some(Hit::Letters(apart)) if whole => (apart <= typed.len() * 3).then(|| rank(6, apart)).flatten(),
        by_name => match (hit(low, typed), by_name) {
            (Some(Hit::Whole | Hit::Start | Hit::Word(_) | Hit::Inside(_)), _) => rank(4, 0),
            (_, Some(Hit::Letters(apart))) => rank(5, apart),
            (Some(Hit::Letters(apart)), _) if apart <= typed.len() * 3 => rank(6, apart),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests;
