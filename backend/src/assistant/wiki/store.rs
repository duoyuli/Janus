//! The wiki's folder: one Markdown file a page, and a Git repository whose every commit is one
//! change by one author. Who wrote a line is what `git blame` says of it: the assistant
//! (`assistant@janus.local`), the person (`person@janus.local`, in the app or any editor), or the
//! assistant writing down what the person told it (`relayed@janus.local`, which counts as the
//! person's). A line not committed yet is the person's too: they are writing it now.
// @project-doc docs/domains/20261202-assistant.md#wiki

use super::page::{self, Parsed};
use crate::lang::{Lang, tr};
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

/// Who wrote a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Author {
    Assistant,
    Person,
    /// The assistant, writing what the person said in the conversation.
    Relayed,
}

impl Author {
    pub fn email(self) -> &'static str {
        match self {
            Author::Assistant => "assistant@janus.local",
            Author::Person => "person@janus.local",
            Author::Relayed => "relayed@janus.local",
        }
    }

    pub fn of_email(email: &str) -> Option<Author> {
        [Author::Assistant, Author::Person, Author::Relayed].into_iter().find(|a| a.email() == email)
    }

    /// Whether what it wrote is the person's: the assistant may not change it, only suggest.
    pub fn persons(self) -> bool {
        self != Author::Assistant
    }

    /// The name a commit carries, and the page says.
    pub fn name(self, l: Lang) -> String {
        match self {
            Author::Assistant => tr!(l, "助理", "Assistant"),
            Author::Person => tr!(l, "你", "You"),
            Author::Relayed => tr!(l, "你（经助理）", "You (via the assistant)"),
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
    pub name: String,
    pub text: String,
    pub parsed: Parsed,
    /// When the file last changed.
    pub modified: i64,
}

pub struct Store {
    pub dir: PathBuf,
}

const IGNORE: &str = ".obsidian/\n.trash/\n.DS_Store\n*.tmp\n";

/// A field separator git prints and no subject holds.
const SEP: char = '\u{1f}';

impl Store {
    pub fn new(dir: PathBuf) -> Store {
        Store { dir }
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
        crate::git::write(&self.dir, &["init", "-q", "-b", "main"])?;
        std::fs::write(self.dir.join(".gitignore"), IGNORE)?;
        self.commit(&[".gitignore"], Author::Assistant, &tr!(l, "开始记录", "Start the wiki"))?;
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
    /// ones left out.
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
        out.sort();
        out
    }

    pub fn read(&self, name: &str) -> Result<Option<Page>> {
        let file = self.file(name)?;
        let Ok(text) = std::fs::read_to_string(&file) else { return Ok(None) };
        let modified = std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or_default();
        Ok(Some(Page { name: name.to_string(), parsed: page::parse(&text), text, modified }))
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

    /// Commit what changed at `paths` (relative to the folder; all of it when empty) as `author`;
    /// the commit, or none when nothing changed.
    pub fn commit(&self, paths: &[&str], author: Author, message: &str) -> Result<Option<String>> {
        let mut add = vec!["add", "-A", "--"];
        if paths.is_empty() {
            add.push(".");
        } else {
            add.extend(paths);
        }
        crate::git::write(&self.dir, &add)?;
        let staged = crate::git::read(&self.dir, &["diff", "--cached", "--name-only"]).unwrap_or_default();
        if staged.trim().is_empty() {
            return Ok(None);
        }
        let name = match author {
            Author::Assistant => "Janus assistant",
            Author::Person => "Person",
            Author::Relayed => "Person (via assistant)",
        };
        crate::git::write_as(&self.dir, &["commit", "-q", "-m", message], name, author.email())?;
        Ok(crate::git::read(&self.dir, &["rev-parse", "HEAD"]).map(|s| s.trim().to_string()))
    }

    /// The pages changed and not committed (written in an editor), with when each file last
    /// changed (none for one removed).
    pub fn pending(&self) -> Vec<(String, Option<i64>)> {
        let out =
            crate::git::output(&self.dir, &["-c", "core.quotepath=false", "status", "--porcelain", "-z", "-uall"]);
        out.split('\0')
            .filter(|e| e.len() > 3)
            .filter_map(|e| e[3..].strip_suffix(".md").map(str::to_string))
            .map(|name| {
                let at = self.read(&name).ok().flatten().map(|p| p.modified);
                (name, at)
            })
            .collect()
    }

    /// Who wrote each line of a page, in order; none for a line not committed.
    pub fn blame(&self, name: &str) -> Vec<Option<Author>> {
        let rel = format!("{name}.md");
        let Some(out) = crate::git::read(&self.dir, &["blame", "--porcelain", "--", &rel]) else {
            // Not committed at all: every line is being written now.
            let lines = self.read(name).ok().flatten().map(|p| p.text.lines().count()).unwrap_or(0);
            return vec![None; lines];
        };
        let mut by_sha: std::collections::HashMap<String, Option<Author>> = Default::default();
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
                by_sha.entry(current.clone()).or_insert_with(|| Author::of_email(mail));
            }
        }
        let n = lines.iter().map(|(n, _)| *n).max().unwrap_or(0);
        let mut out = vec![None; n];
        for (line, sha) in lines {
            if sha.chars().all(|c| c == '0') {
                continue;
            }
            // A commit from outside Janus is the person's own.
            out[line - 1] = Some(by_sha.get(&sha).copied().flatten().unwrap_or(Author::Person));
        }
        out
    }

    /// The latest `n` commits that changed a page, newest first.
    pub fn history(&self, name: &str, n: usize) -> Vec<Commit> {
        let rel = format!("{name}.md");
        let count = format!("-n{n}");
        let out = crate::git::output(&self.dir, &["log", &count, "--format=%H%x1f%ae%x1f%at%x1f%s", "--", &rel]);
        out.lines().filter_map(|l| commit_line(l, vec![name.to_string()])).collect()
    }

    /// The commits from `from` until before `to` (ms), newest first, each with the pages it
    /// changed.
    pub fn log_between(&self, from: i64, to: i64) -> Vec<Commit> {
        let since = format!("--since=@{}", from / 1000);
        let until = format!("--until=@{}", to / 1000);
        let out = crate::git::output(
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
                let pages: Vec<String> =
                    lines.filter_map(|l| l.trim().strip_suffix(".md").map(str::to_string)).collect();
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
        crate::git::read(&self.dir, &["show", &format!("{rev}:{name}.md")])
    }
}

fn commit_line(l: &str, pages: Vec<String>) -> Option<Commit> {
    let f: Vec<&str> = l.trim().split(SEP).collect();
    let [sha, mail, at, subject] = f.as_slice() else { return None };
    Some(Commit {
        sha: sha.to_string(),
        author: Author::of_email(mail),
        at: at.parse::<i64>().ok()? * 1000,
        subject: subject.to_string(),
        pages,
    })
}
