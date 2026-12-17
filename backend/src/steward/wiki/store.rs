//! The wiki's folder: one Markdown file a page, and a Git repository whose every commit is one
//! change by one author. Who wrote a line is what `git blame` says of it: the steward
//! (`steward@janus.local`), the person (`person@janus.local`, in the app or any editor), or the
//! steward writing down what the person told it (`relayed@janus.local`, which counts as the
//! person's). A line not committed yet is the person's too: they are writing it now.
//!
//! Beside the pages, Janus writes two files at the top: `index.md`, every page by kind with its
//! summary, written again with every commit; and `log.md`, a section appended each time the
//! steward looks over what came in.

use super::page::{self, PageKind, Parsed};
use crate::base::lang::{Lang, tr};
use crate::base::wire::wire_enum;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

wire_enum! {
    /// Who wrote a change, as the commit's author email says.
    // @project-doc docs/domains/20261206-steward_wiki.md#wiki_history
    pub enum Author {
        Steward = "steward@janus.local",
        Person = "person@janus.local",
        /// The steward, writing what the person said in the conversation.
        Relayed = "relayed@janus.local",
        /// Janus, bringing in what changed in the person's Git repository (`remote`): a merge,
        /// and the item ids it gives. What only it wrote counts as the person's, so taking two
        /// sides together never makes the person's words the steward's.
        Sync = "sync@janus.local",
    }
}

impl Author {
    /// Whether what it wrote is the person's: the steward may not change it, only suggest.
    pub fn persons(self) -> bool {
        self != Author::Steward
    }

    /// The name its commits are made under; the address is `as_str`.
    pub fn commit_name(self) -> &'static str {
        match self {
            Author::Steward => "Janus steward",
            Author::Person => "Person",
            Author::Relayed => "Person (via steward)",
            Author::Sync => "Janus sync",
        }
    }

    /// The name a commit carries, and the page says.
    pub fn name(self, l: Lang) -> String {
        match self {
            Author::Steward => tr!(l, "管家", "Steward"),
            Author::Person => tr!(l, "你", "You"),
            Author::Relayed => tr!(l, "你（经管家）", "You (via the steward)"),
            Author::Sync => tr!(l, "同步", "Sync"),
        }
    }
}

/// One commit, as a page's history and the brief list it.
#[derive(Clone, Debug)]
pub struct Commit {
    pub sha: String,
    /// None for a commit made outside Janus (the person's own git).
    pub author: Option<Author>,
    pub at: i64,
    pub subject: String,
    /// The pages it changed (for `log_between`).
    pub pages: Vec<String>,
}

/// A page read from its file.
#[derive(Clone, Debug)]
pub struct Page {
    /// Its path in the wiki without `.md`: `人/张三`.
    pub name: String,
    pub kind: PageKind,
    pub text: String,
    pub parsed: Parsed,
    /// When the file last changed.
    pub modified: i64,
}

impl Page {
    /// Its title and other names.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(title(&self.name)).chain(self.parsed.aliases.iter().map(String::as_str))
    }

    /// Whether it goes by `name`, names compared as `page::same_key` does.
    pub fn goes_by(&self, name: &str) -> bool {
        let k = page::same_key(name);
        self.names().any(|n| page::same_key(n) == k)
    }
}

pub struct Store {
    pub dir: PathBuf,
    /// The language of the files Janus writes, and of new folders.
    pub lang: Lang,
}

const IGNORE: &str = ".obsidian/\n.trash/\n.DS_Store\n*.tmp\n";

/// A field separator git prints and no subject holds.
const SEP: char = '\u{1f}';

impl Store {
    pub fn new(dir: PathBuf, lang: Lang) -> Store {
        Store { dir, lang }
    }

    pub fn exists(&self) -> bool {
        self.dir.join(".git").is_dir()
    }

    /// Make the folder and its repository when there are none yet.
    pub fn ensure(&self, l: Lang) -> Result<()> {
        if self.exists() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir)?;
        crate::base::git::write(&self.dir, &["init", "-q", "-b", "main"])?;
        std::fs::write(self.dir.join(".gitignore"), IGNORE)?;
        self.commit(&[".gitignore"], Author::Steward, &tr!(l, "开始记录", "Start the wiki"))?;
        Ok(())
    }

    /// A page's file, the name checked.
    pub fn file(&self, name: &str) -> Result<PathBuf> {
        if !page::valid_path(name) {
            bail!("页名不对：{name}");
        }
        Ok(self.dir.join(format!("{name}.md")))
    }

    /// Every page's name, sorted: the Markdown files of the folder and its folders, the hidden
    /// ones and Janus's own files left out.
    pub fn names(&self) -> Vec<String> {
        fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                let path = e.path();
                if path.is_dir() {
                    walk(&path, &format!("{prefix}{name}/"), out);
                } else if let Some(stem) = name.strip_suffix(".md") {
                    out.push(format!("{prefix}{stem}"));
                }
            }
        }
        let mut out = vec![];
        walk(&self.dir, "", &mut out);
        out.retain(|n| !page::RESERVED.contains(&n.as_str()));
        out.sort();
        out
    }

    /// The page `name` means: its path, its title, or one of its other names (case, width and
    /// spaces aside), else that name without a kind after it (`张三（人）`); none when there is no
    /// such page.
    pub fn resolve(&self, name: &str) -> Option<String> {
        self.resolve_exactly(name).or_else(|| page::without_kind(name).and_then(|base| self.resolve(base)))
    }

    fn resolve_exactly(&self, name: &str) -> Option<String> {
        let name = name.trim().trim_end_matches(".md");
        let names = self.names();
        if let Some(n) = names.iter().find(|n| *n == name).or_else(|| names.iter().find(|n| title(n) == name)) {
            return Some(n.clone());
        }
        let key = page::same_key(name);
        if key.is_empty() {
            return None;
        }
        names.iter().find(|n| page::same_key(title(n)) == key).cloned().or_else(|| {
            self.pages().into_iter().find(|p| p.parsed.aliases.iter().any(|a| page::same_key(a) == key)).map(|p| p.name)
        })
    }

    /// Where a new page of `kind` titled `title` goes: in its kind's folder there is, else the
    /// one in the wiki's language; the person's own page and other pages at the top.
    pub fn place(&self, kind: PageKind, title: &str) -> String {
        match kind.folders() {
            Some(f) => {
                let at = f.iter().find(|f| self.dir.join(f).is_dir()).copied();
                let folder = at.unwrap_or(match self.lang {
                    Lang::Zh => f[0],
                    Lang::En => f[1],
                });
                format!("{folder}/{title}")
            }
            None => title.to_string(),
        }
    }

    pub fn read(&self, name: &str) -> Result<Option<Page>> {
        let file = self.file(name)?;
        let Ok(text) = std::fs::read_to_string(&file) else { return Ok(None) };
        let modified = std::fs::metadata(&file).map(|m| crate::base::util::modified_ms(&m)).unwrap_or_default();
        Ok(Some(Page { name: name.to_string(), kind: page::kind_of(name), parsed: page::parse(&text), text, modified }))
    }

    pub fn pages(&self) -> Vec<Page> {
        self.names().iter().filter_map(|n| self.read(n).ok().flatten()).collect()
    }

    /// Write a page's file whole: to a file beside it first, then moved over it, so an editor
    /// never reads half of it.
    pub fn write(&self, name: &str, text: &str) -> Result<()> {
        let file = self.file(name)?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("md.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &file)?;
        Ok(())
    }

    pub fn remove(&self, name: &str) -> Result<()> {
        let file = self.file(name)?;
        std::fs::remove_file(&file).with_context(|| format!("没有「{name}」这一页"))
    }

    /// Commit what changed at `paths` (relative to the folder; all of it when empty) as `author`,
    /// with the index written again; the commit, or none when nothing changed.
    pub fn commit(&self, paths: &[&str], author: Author, message: &str) -> Result<Option<String>> {
        self.refresh_index()?;
        // Only these paths: what the person staged elsewhere (their own git plugin) stays theirs.
        let mut only: Vec<&str> = vec!["--"];
        if paths.is_empty() {
            only.push(".");
        } else {
            only.extend(paths);
            only.push(INDEX);
        }
        let mut add = vec!["add", "-A"];
        add.extend(&only);
        crate::base::git::write(&self.dir, &add)?;
        let mut diff = vec!["-c", "core.quotepath=false", "diff", "--cached", "--no-renames", "--name-only"];
        diff.extend(&only);
        let staged = crate::base::git::read(&self.dir, &diff).unwrap_or_default();
        if staged.trim().is_empty() {
            return Ok(None);
        }
        let name = author.commit_name();
        // Only the staged paths among them: a path with nothing to commit would stop git.
        let mut commit = vec!["commit", "-q", "-m", message, "--"];
        commit.extend(staged.lines().map(str::trim).filter(|p| !p.is_empty()));
        crate::base::git::write_as(&self.dir, &commit, name, author.as_str())?;
        Ok(crate::base::git::read(&self.dir, &["rev-parse", "HEAD"]).map(|s| s.trim().to_string()))
    }

    /// The pages changed and not committed (written in an editor), with when each file last
    /// changed (none for one removed). An error when git cannot tell: taken for none, the
    /// person's edits would be written over.
    pub fn pending(&self) -> Result<Vec<(String, Option<i64>)>> {
        let out = crate::base::git::query_here(
            &self.dir,
            &["-c", "core.quotepath=false", "status", "--porcelain", "-z", "-uall"],
        )
        .context("Wiki 里有没有没记下的修改，git 读不出来")?;
        Ok(out
            .split('\0')
            .filter(|e| e.len() > 3)
            .filter_map(|e| e[3..].strip_suffix(".md").map(str::to_string))
            .filter(|name| !page::RESERVED.contains(&name.as_str()))
            .map(|name| {
                let at = self.read(&name).ok().flatten().map(|p| p.modified);
                (name, at)
            })
            .collect())
    }

    /// Who wrote each line of a page, in order; none for a line not committed.
    pub fn blame(&self, name: &str) -> Vec<Option<Author>> {
        self.blame_at(name).into_iter().map(|l| l.map(|(a, _)| a)).collect()
    }

    /// Who wrote each line of a page and when (ms), in order; none for a line not committed.
    pub fn blame_at(&self, name: &str) -> Vec<Option<(Author, i64)>> {
        let rel = format!("{name}.md");
        let Some(out) = crate::base::git::read(&self.dir, &["blame", "--porcelain", "--", &rel]) else {
            // Not committed at all: every line is being written now.
            let lines = self.read(name).ok().flatten().map(|p| p.text.lines().count()).unwrap_or(0);
            return vec![None; lines];
        };
        let mut by_sha: std::collections::HashMap<String, (Option<Author>, i64)> = Default::default();
        let mut lines: Vec<(usize, String)> = vec![];
        let mut current = String::new();
        let mut final_line = 0;
        for l in out.lines() {
            if l.starts_with('\t') {
                lines.push((final_line, current.clone()));
                continue;
            }
            let mut parts = l.split(' ');
            let first = parts.next().unwrap_or_default();
            if first.len() == 40 && first.chars().all(|c| c.is_ascii_hexdigit()) {
                current = first.to_string();
                final_line = parts.nth(1).and_then(|n| n.parse::<usize>().ok()).unwrap_or(1);
            } else if let Some(mail) = l.strip_prefix("author-mail ") {
                let mail = mail.trim_matches(['<', '>']);
                by_sha.entry(current.clone()).or_default().0 = Author::parse(mail);
            } else if let Some(secs) = l.strip_prefix("author-time ") {
                by_sha.entry(current.clone()).or_default().1 = secs.trim().parse::<i64>().unwrap_or(0) * 1000;
            }
        }
        let n = lines.iter().map(|(n, _)| *n).max().unwrap_or(0);
        let mut out = vec![None; n];
        for (line, sha) in lines {
            if sha.chars().all(|c| c == '0') {
                continue;
            }
            let (author, at) = by_sha.get(&sha).copied().unwrap_or_default();
            // A commit from outside Janus is the person's own.
            out[line - 1] = Some((author.unwrap_or(Author::Person), at));
        }
        out
    }

    /// The next item id a page may give: past every id it ever had, so a link to an item taken
    /// out (`[[页#^i7]]`) never comes to mean a new one.
    pub fn next_id(&self, name: &str, parsed: &Parsed) -> u32 {
        let rel = format!("{name}.md");
        let history = crate::base::git::output(&self.dir, &["log", "--all", "-p", "--format=", "--", &rel]);
        let ever = history
            .split(" ^i")
            .skip(1)
            .filter_map(|rest| {
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                digits.parse::<u32>().ok()
            })
            .max()
            .map_or(0, |n| n + 1);
        parsed.next_id().max(ever)
    }

    /// The latest commit of each page, by its path: a change can be undone while it is its
    /// page's latest and the file has not changed since (`pending`). Along this Mac's own line of
    /// commits, a merge counting as changing what it brought in.
    pub fn latest_commits(&self) -> std::collections::HashMap<String, String> {
        let out = crate::base::git::output(
            &self.dir,
            &[
                "-c",
                "core.quotepath=false",
                "log",
                "--first-parent",
                "--diff-merges=first-parent",
                "--no-renames",
                "--format=%x1e%H",
                "--name-only",
            ],
        );
        let mut latest = std::collections::HashMap::new();
        for block in out.split('\u{1e}') {
            let mut lines = block.lines();
            let Some(sha) = lines.next().map(str::trim).filter(|s| !s.is_empty()) else { continue };
            for page in lines.filter_map(|l| l.trim().strip_suffix(".md")) {
                latest.entry(page.to_string()).or_insert_with(|| sha.to_string());
            }
        }
        latest
    }

    /// The pages commit `sha` changed, by path.
    pub fn pages_of(&self, sha: &str) -> Vec<String> {
        let out = crate::base::git::output(
            &self.dir,
            &[
                "-c",
                "core.quotepath=false",
                "show",
                "--diff-merges=first-parent",
                "--no-renames",
                "--name-only",
                "--format=",
                sha,
            ],
        );
        out.lines()
            .filter_map(|l| l.trim().strip_suffix(".md"))
            .filter(|p| !page::RESERVED.contains(p))
            .map(str::to_string)
            .collect()
    }

    /// The latest `n` commits that changed a page, newest first.
    pub fn history(&self, name: &str, n: usize) -> Vec<Commit> {
        let rel = format!("{name}.md");
        let count = format!("-n{n}");
        let out = crate::base::git::output(&self.dir, &["log", &count, "--format=%H%x1f%ae%x1f%at%x1f%s", "--", &rel]);
        out.lines().filter_map(|l| commit_line(l, vec![name.to_string()])).collect()
    }

    /// The commits from `from` until before `to` (ms), newest first, each with the pages it
    /// changed.
    pub fn log_between(&self, from: i64, to: i64) -> Vec<Commit> {
        let since = format!("--since=@{}", from / 1000);
        let until = format!("--until=@{}", to / 1000);
        let out = crate::base::git::output(
            &self.dir,
            &[
                "-c",
                "core.quotepath=false",
                "log",
                &since,
                &until,
                "--format=%x1e%H%x1f%ae%x1f%at%x1f%s",
                "--name-only",
            ],
        );
        out.split('\u{1e}')
            .filter_map(|block| {
                let mut lines = block.lines();
                let head = lines.next()?;
                let pages: Vec<String> = lines
                    .filter_map(|l| l.trim().strip_suffix(".md").map(str::to_string))
                    .filter(|p| !page::RESERVED.contains(&p.as_str()))
                    .collect();
                commit_line(head, pages)
            })
            .filter(|c| c.at >= from && c.at < to && !c.pages.is_empty())
            .collect()
    }

    /// A page as it was at `rev`; none when it was not there.
    pub fn show(&self, rev: &str, name: &str) -> Option<String> {
        if !rev.chars().all(|c| c.is_ascii_hexdigit() || c == '^') {
            return None;
        }
        crate::base::git::read(&self.dir, &["show", &format!("{rev}:{name}.md")])
    }
}

pub(super) const INDEX: &str = "index.md";
const LOG: &str = "log.md";

impl Store {
    /// Write `index.md` again from the pages as they are.
    pub(super) fn refresh_index(&self) -> Result<()> {
        self.write_file(INDEX, &self.index())
    }

    /// A file of Janus's own at the top, written whole.
    fn write_file(&self, file: &str, text: &str) -> Result<()> {
        let path = self.dir.join(file);
        if std::fs::read_to_string(&path).ok().as_deref() == Some(text) {
            return Ok(());
        }
        let tmp = path.with_extension("md.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    /// `index.md`: every page by kind, each with the start of its summary (a private page only
    /// by its name).
    pub fn index(&self) -> String {
        let l = self.lang;
        let pages = self.pages();
        let mut out = tr!(
            l,
            "# 索引\n\n> Janus 每次改动后重写这个文件，在这里改的会被覆盖。\n",
            "# Index\n\n> Janus writes this file again after every change; what you change here is overwritten.\n"
        );
        for kind in PageKind::ALL {
            let mine: Vec<&Page> = pages.iter().filter(|p| p.kind == *kind).collect();
            if mine.is_empty() {
                continue;
            }
            out.push_str(&format!("\n## {}\n\n", kind.label(l)));
            for p in mine {
                let summary = crate::base::text::one_line(&p.parsed.summary_text, 80);
                match p.parsed.private || summary.is_empty() {
                    true => out.push_str(&format!("- [[{}]]\n", title(&p.name))),
                    false => out.push_str(&format!("- [[{}]]{}{summary}\n", title(&p.name), l.pick("：", ": "))),
                }
            }
        }
        out
    }

    /// Append one look's section to `log.md` and commit it as the steward's: `heading` (when),
    /// then a line for each page changed or let be.
    pub fn append_log(&self, heading: &str, lines: &[String]) -> Result<()> {
        let l = self.lang;
        let path = self.dir.join(LOG);
        let mut text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
            tr!(
                l,
                "# 归纳记录\n\n> 管家每次归纳新内容，Janus 在这里追加一段：改了哪些页，哪些没建、为什么。\n",
                "# Log\n\n> Each time the steward organizes what came in, Janus adds a section here: the pages it changed, and the ones it let be and why.\n"
            )
        });
        text.push_str(&format!("\n## {heading}\n\n"));
        for line in lines {
            text.push_str(&format!("- {line}\n"));
        }
        self.write_file(LOG, &text)?;
        self.commit(&[LOG], Author::Steward, &tr!(l, "归纳记录：{heading}", "Log: {heading}"))?;
        Ok(())
    }
}

/// A page's last part: its title.
pub fn title(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

fn commit_line(l: &str, pages: Vec<String>) -> Option<Commit> {
    let f: Vec<&str> = l.trim().split(SEP).collect();
    let [sha, mail, at, subject] = f.as_slice() else { return None };
    Some(Commit {
        sha: sha.to_string(),
        author: Author::parse(mail),
        at: at.parse::<i64>().ok()? * 1000,
        subject: subject.to_string(),
        pages,
    })
}
