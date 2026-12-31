//! What the person and the agent say to each other on an artifact's page: threads of comments, each on a
//! spot of the page, a part of it dragged out, or the whole of it, and the forms the page handed in. They
//! are kept beside the artifact's versions (`<artifact>/.comments.json`, a hidden name no file of a page
//! can have), so they go with it.
//!
//! Nothing here knows who the comments go to or how: the desk (`Desk`) keeps them, the rules say what
//! each version shows and what is still to be sent, and whoever serves the page reads how each send
//! came along from its reader (`Reader`).

use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_base::wire_enum;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

use super::{Version, is_id};

/// The file an artifact's comments are in.
const FILE: &str = ".comments.json";
/// What one artifact may hold: its threads, the comments of one, a comment's characters and a form's JSON.
const MAX_THREADS: usize = 500;
const MAX_ENTRIES: usize = 200;
const MAX_CHARS: usize = 4000;
const MAX_FORM_BYTES: usize = 64 * 1024;
/// What is kept of the spot a comment is on: its element's path, the words there, its opening HTML.
const MAX_PATH: usize = 600;
const MAX_QUOTE: usize = 500;
const MAX_HTML: usize = 400;

wire_enum! {
    /// Who wrote a comment.
    pub enum Author {
        Person = "person",
        Agent = "agent",
    }
}

/// Where on a page a comment is, as its frame measured it: the element, and the spot in it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    /// The element's CSS selector.
    pub path: String,
    /// What the element is, as the person reads it (`h2`, `button`).
    #[serde(default)]
    pub label: String,
    /// The words selected, or the element's own.
    #[serde(default)]
    pub quote: String,
    /// The element's opening HTML.
    #[serde(default)]
    pub html: String,
    /// The spot, as a share of the element's width and height.
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    /// The part dragged out from the spot on, the same way; none for a point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
}

impl Anchor {
    /// The spot with each part of it cut to what is kept.
    fn kept(self) -> Anchor {
        let cut = |s: String, n: usize| s.trim().chars().take(n).collect::<String>();
        let share = |n: f64| if n.is_finite() { n.clamp(0.0, 1.0) } else { 0.0 };
        Anchor {
            path: cut(self.path, MAX_PATH),
            label: cut(self.label, 60),
            quote: cut(self.quote, MAX_QUOTE),
            html: cut(self.html, MAX_HTML),
            x: share(self.x),
            y: share(self.y),
            w: self.w.map(share),
            h: self.h.map(share),
        }
    }
}

/// What a comment says: words, or what a form of the page handed in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Said {
    Text {
        text: String,
    },
    Form {
        #[serde(default)]
        label: String,
        data: Value,
    },
}

impl Said {
    /// Why it cannot be kept, if it cannot.
    fn refused(&self, lang: Lang) -> Option<String> {
        match self {
            Said::Text { text } if text.trim().is_empty() => {
                Some(lang.pick("评论不能是空的", "A comment cannot be empty").into())
            }
            Said::Text { text } if text.chars().count() > MAX_CHARS => {
                Some(tr!(lang, "一条评论最多 {MAX_CHARS} 个字", "A comment is at most {MAX_CHARS} characters"))
            }
            Said::Form { data, .. } if serde_json::to_vec(data).map_or(0, |b| b.len()) > MAX_FORM_BYTES => {
                let kb = MAX_FORM_BYTES / 1024;
                Some(tr!(lang, "一份表单最多 {kb} KB", "A form is at most {kb} KB"))
            }
            _ => None,
        }
    }
}

/// One comment of a thread.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: u32,
    pub by: Author,
    pub said: Said,
    /// When it was written (ms).
    pub at: i64,
    /// How often the person changed its words: what was sent of it is the words it had then.
    #[serde(default)]
    pub edits: u32,
    /// The artifact's newest version when it was written.
    pub newest: u32,
    /// The agent answered the thread after these words of the person's reached it (`Entry::reached`). Where it stands
    /// in the thread does not say so: an answer goes before the last words the agent had yet to get
    /// (`Thread::answer_goes`), but after a first comment that was never sent, and after words changed since that
    /// others came after.
    #[serde(default)]
    pub answered: bool,
}

/// A conversation on the page: its first comment is what it is about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thread {
    /// Its number, the one on its pin, which the agent answers it by; never used again.
    pub id: u32,
    /// The version it was started on.
    pub version: u32,
    /// None for one on the whole page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor>,
    #[serde(default)]
    pub resolved: bool,
    pub entries: Vec<Entry>,
}

/// An artifact's comments.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Comments {
    /// The numbers of the next thread and the next comment, less one.
    #[serde(default)]
    threads_made: u32,
    #[serde(default)]
    entries_made: u32,
    pub threads: Vec<Thread>,
}

/// A comment as it was sent: which, and after how many changes of its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Sent {
    pub entry: u32,
    pub edits: u32,
}

/// The comments a message to their reader carries, kept with the message (`user.message`, `data.comments`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Carried {
    pub artifact: String,
    pub sent: Vec<Sent>,
}

/// An agent's answer in a thread, as it gives it with a publish or on its own.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub thread: u32,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub resolved: bool,
}

wire_enum! {
    /// How what was sent of a thread is coming along.
    pub enum Stage {
        /// Its reader has yet to read it: at work on something else, or about to begin.
        Waiting = "waiting",
        /// Its reader is at it.
        Working = "working",
        /// Its reader was done with it, and answered nothing in the thread.
        Unanswered = "unanswered",
        /// Its reader was stopped, or broke off.
        Failed = "failed",
    }
}

impl Stage {
    /// It came to an end, so the person can send it once more.
    pub fn over(self) -> bool {
        matches!(self, Stage::Unanswered | Stage::Failed)
    }
}

/// Who reads the comments of an artifact, whoever they are: all its page needs of them. Janus's is the session
/// that publishes here (`janus_holding::PageReader`).
pub trait Reader {
    /// What the page calls it.
    fn name(&self) -> String;
    /// How each comment sent from `artifact` is coming along; one it never got is not among them.
    fn heard(&self, artifact: &str) -> Result<HashMap<Sent, Stage>>;
    /// Give it what the person sent from version `version` of `artifact`, as one message; or why it could not.
    fn send(&self, artifact: &str, version: u32, parts: &[Part]) -> impl Future<Output = Result<(), String>> + Send;
}

/// What one message takes along of a thread: those of its comments, in the order they were written.
#[derive(Clone, Debug)]
pub struct Part {
    pub thread: Thread,
    pub entries: Vec<Entry>,
}

impl Part {
    /// What `parts` say, as they are sent.
    pub fn sent(parts: &[Part]) -> Vec<Sent> {
        parts.iter().flat_map(|p| &p.entries).map(Entry::sent_as).collect()
    }
}

impl Entry {
    fn sent_as(&self) -> Sent {
        Sent { entry: self.id, edits: self.edits }
    }

    /// Whether its words, as they are now, reached their reader (`heard`): sent, and not still waiting to be read.
    fn reached(&self, heard: &HashMap<Sent, Stage>) -> bool {
        heard.get(&self.sent_as()).is_some_and(|stage| *stage != Stage::Waiting)
    }
}

impl Thread {
    /// The person's comments its reader has yet to answer.
    fn open(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.by == Author::Person && !e.answered)
    }

    /// Where an answer goes: after all its reader got (`heard`), so before the person's last words when those have
    /// yet to reach it, as it does not speak to them. The first comment is what the thread is about, and stays first.
    fn answer_goes(&self, heard: &HashMap<Sent, Stage>) -> usize {
        let before = |(i, e): (usize, &Entry)| i == 0 || e.by == Author::Agent || e.reached(heard);
        self.entries.iter().enumerate().rposition(before).map_or(0, |i| i + 1)
    }

    /// Those of them not sent, or changed since.
    pub fn unsent<'a>(&'a self, heard: &'a HashMap<Sent, Stage>) -> impl Iterator<Item = &'a Entry> {
        self.open().filter(|e| !heard.contains_key(&e.sent_as()))
    }

    /// What sending this one thread sends: what was not sent, and what was sent and came to nothing.
    pub fn to_send<'a>(&'a self, heard: &'a HashMap<Sent, Stage>) -> impl Iterator<Item = &'a Entry> {
        self.open().filter(|e| heard.get(&e.sent_as()).is_none_or(|s| s.over()))
    }

    /// How what was sent of it is coming along; none with all that was sent answered. The one that is
    /// furthest from an end says it.
    pub fn stage(&self, heard: &HashMap<Sent, Stage>) -> Option<Stage> {
        let stages: Vec<Stage> = self.open().filter_map(|e| heard.get(&e.sent_as()).copied()).collect();
        if stages.contains(&Stage::Working) { Some(Stage::Working) } else { stages.last().copied() }
    }

    /// Whether version `here` shows it: the one it was started on, the one that was the newest when its reader
    /// answered it, and, while it waits for an answer, the newest now. The last two only when that version came
    /// after the thread, so what was said of an old version is not brought to one that was there already.
    // @project-doc docs/domains/20261209-artifacts.md#comments_by_version
    pub fn shown_on(&self, here: u32, versions: &[Version]) -> bool {
        let started = self.entries.first().map_or(0, |e| e.newest);
        let answered = self.entries.iter().any(|e| e.by == Author::Agent && e.newest == here);
        let waits =
            !self.resolved && self.open().next().is_some() && versions.last().is_some_and(|v| v.version == here);
        here == self.version
            || (here > started && (answered || waits))
            // Of a version that is gone.
            || (waits && !versions.iter().any(|v| v.version == self.version))
    }

    /// The version it opens on from one that does not show it: the newest that does.
    pub fn home(&self, versions: &[Version]) -> u32 {
        versions.iter().rev().map(|v| v.version).find(|v| self.shown_on(*v, versions)).unwrap_or(self.version)
    }
}

impl Comments {
    fn thread(&mut self, id: u32, lang: Lang) -> std::result::Result<&mut Thread, String> {
        self.threads.iter_mut().find(|t| t.id == id).ok_or_else(|| {
            tr!(lang, "没有评论 #{id}，可能已经删掉了", "There is no comment #{id}; it may have been deleted")
        })
    }

    fn entry(&mut self, by: Author, said: Said, newest: u32) -> Entry {
        self.entries_made += 1;
        Entry { id: self.entries_made, by, said, at: now_ms(), edits: 0, newest, answered: false }
    }

    /// The person starts a thread on version `version`; `newest` is the artifact's newest. Its number.
    pub fn start(
        &mut self,
        (version, newest): (u32, u32),
        anchor: Option<Anchor>,
        said: Said,
        lang: Lang,
    ) -> std::result::Result<u32, String> {
        if let Some(why) = said.refused(lang) {
            return Err(why);
        }
        if self.threads.len() >= MAX_THREADS {
            return Err(tr!(
                lang,
                "一个页面最多 {MAX_THREADS} 条评论，先删掉一些",
                "A page has at most {MAX_THREADS} comments; delete some first"
            ));
        }
        self.threads_made += 1;
        let (id, first) = (self.threads_made, self.entry(Author::Person, said, newest));
        let anchor = anchor.map(Anchor::kept).filter(|a| !a.path.is_empty());
        self.threads.push(Thread { id, version, anchor, resolved: false, entries: vec![first] });
        Ok(id)
    }

    /// The person writes on in thread `id`, which opens it again.
    pub fn reply(&mut self, id: u32, text: String, newest: u32, lang: Lang) -> std::result::Result<(), String> {
        let said = Said::Text { text };
        if let Some(why) = said.refused(lang) {
            return Err(why);
        }
        if self.thread(id, lang)?.entries.len() >= MAX_ENTRIES {
            return Err(tr!(
                lang,
                "一条评论下最多 {MAX_ENTRIES} 条回复，再开一条吧",
                "A comment has at most {MAX_ENTRIES} replies; start another one"
            ));
        }
        let entry = self.entry(Author::Person, said, newest);
        let thread = self.thread(id, lang)?;
        thread.entries.push(entry);
        thread.resolved = false;
        Ok(())
    }

    /// The person changes the words of comment `entry` of thread `id`, one of theirs; what was sent of it is no
    /// longer what it says, so the thread is open again.
    pub fn edit(&mut self, id: u32, entry: u32, text: String, lang: Lang) -> std::result::Result<(), String> {
        let new = Said::Text { text };
        if let Some(why) = new.refused(lang) {
            return Err(why);
        }
        let thread = self.thread(id, lang)?;
        let theirs = thread.entries.iter_mut().find(|e| e.id == entry && e.by == Author::Person);
        match theirs {
            Some(e) if matches!(e.said, Said::Text { .. }) => {
                if e.said != new {
                    e.said = new;
                    e.edits += 1;
                    e.answered = false;
                    thread.resolved = false;
                }
                Ok(())
            }
            _ => Err(lang.pick("只能改自己写的评论", "You can only change comments you wrote").into()),
        }
    }

    /// The person deletes comment `entry` of thread `id`, one of theirs, or with its first one the whole thread.
    pub fn delete(&mut self, id: u32, entry: u32, lang: Lang) -> std::result::Result<(), String> {
        let thread = self.thread(id, lang)?;
        match thread.entries.iter().position(|e| e.id == entry) {
            Some(0) => self.threads.retain(|t| t.id != id),
            Some(i) if thread.entries[i].by == Author::Person => drop(thread.entries.remove(i)),
            _ => return Err(lang.pick("只能删自己写的评论", "You can only delete comments you wrote").into()),
        }
        Ok(())
    }

    /// Forget threads `ids`, started for a send that did not go.
    pub fn take_back(&mut self, ids: &[u32]) {
        self.threads.retain(|t| !ids.contains(&t.id));
    }

    pub fn resolve(&mut self, id: u32, resolved: bool, lang: Lang) -> std::result::Result<(), String> {
        self.thread(id, lang)?.resolved = resolved;
        Ok(())
    }

    /// Why the agent cannot give `answers`, if it cannot: all of them are given, or none.
    pub fn answers_refused(&mut self, answers: &[Answer], lang: Lang) -> Option<String> {
        answers.iter().find_map(|a| {
            let n = a.thread;
            if a.text.trim().is_empty() && !a.resolved {
                return Some(tr!(
                    lang,
                    "replies 里评论 #{n} 的 text 是空的，又没有标为解决：写一句回答",
                    "The reply to comment #{n} has no text and does not resolve it: say something"
                ));
            }
            if a.text.chars().count() > MAX_CHARS {
                return Some(tr!(
                    lang,
                    "评论 #{n} 的回答最多 {MAX_CHARS} 个字",
                    "The reply to comment #{n} is at most {MAX_CHARS} characters"
                ));
            }
            match self.thread(n, lang) {
                Ok(t) if t.entries.len() >= MAX_ENTRIES => {
                    Some(tr!(lang, "评论 #{n} 下的回复太多了", "Comment #{n} has too many replies"))
                }
                Ok(_) => None,
                Err(why) => Some(why),
            }
        })
    }

    /// The agent gives `answers`, already checked (`answers_refused`), with `newest` the newest version. One that
    /// only resolves says nothing. It answers what reached it (`heard`), and a thread with words of the person's
    /// that did not stays open, also when it resolves it: the numbers of those. Where each goes: `answer_goes`.
    pub fn answer(&mut self, answers: &[Answer], newest: u32, heard: &HashMap<Sent, Stage>) -> Vec<u32> {
        let mut left_open = vec![];
        for a in answers {
            let said = Said::Text { text: a.text.trim().to_string() };
            let entry = self.entry(Author::Agent, said, newest);
            if let Some(t) = self.threads.iter_mut().find(|t| t.id == a.thread) {
                t.entries.iter_mut().for_each(|e| e.answered |= e.reached(heard));
                t.entries.insert(t.answer_goes(heard), entry);
                let more = t.open().next().is_some();
                t.resolved |= a.resolved && !more;
                if a.resolved && more {
                    left_open.push(t.id);
                }
            }
        }
        left_open
    }
}

/// The desk the comments of every artifact are kept at: one change at a time, told to whoever shows them. A
/// service holds one.
pub struct Desk {
    changing: Mutex<()>,
    changes: broadcast::Sender<String>,
    /// How many frames in front of the person follow each artifact to its newest version (`watch`).
    watched: Mutex<HashMap<String, usize>>,
    /// The artifacts something is being sent from (`sending`).
    sending: Mutex<HashSet<String>>,
}

impl Default for Desk {
    fn default() -> Desk {
        Desk {
            changing: Mutex::default(),
            changes: broadcast::channel(64).0,
            watched: Mutex::default(),
            sending: Mutex::default(),
        }
    }
}

impl Desk {
    /// The ids of the artifacts whose comments change, as they do.
    pub fn changes(&self) -> broadcast::Receiver<String> {
        self.changes.subscribe()
    }

    /// The comments of `artifact` under `root`. A file that cannot be read is an error, never taken for none:
    /// the next change would write over it.
    pub fn read(&self, root: &Path, artifact: &str) -> Result<Comments> {
        let path = file(root, artifact)?;
        match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).with_context(|| format!("读不懂评论文件 {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Comments::default()),
            Err(e) => Err(e).with_context(|| format!("读取评论文件 {} 失败", path.display())),
        }
    }

    /// Change them with `f`, which may refuse; what it refused, or left as it was, is not written.
    pub fn change<T>(
        &self,
        root: &Path,
        artifact: &str,
        f: impl FnOnce(&mut Comments) -> std::result::Result<T, String>,
    ) -> Result<std::result::Result<T, String>> {
        let _one = self.changing.lock().unwrap();
        let before = self.read(root, artifact)?;
        let mut now = before.clone();
        let done = match f(&mut now) {
            Ok(done) => done,
            Err(why) => return Ok(Err(why)),
        };
        if now != before {
            janus_base::util::write_whole(&file(root, artifact)?, &serde_json::to_vec(&now)?)?;
            let _ = self.changes.send(artifact.to_string());
        }
        Ok(Ok(done))
    }

    /// A frame in front of the person follows `artifact` to its newest version, until the guard goes.
    pub fn watch(self: &Arc<Self>, artifact: &str) -> Watched {
        *self.watched.lock().unwrap().entry(artifact.to_string()).or_default() += 1;
        Watched { desk: self.clone(), artifact: artifact.to_string() }
    }

    /// Whether one does: a new version shows there by itself.
    pub fn is_watched(&self, artifact: &str) -> bool {
        self.watched.lock().unwrap().contains_key(artifact)
    }
}

impl Desk {
    /// Something is sent from `artifact` until the guard goes; `None` while something is already: its session may
    /// take seconds to open, and a second click would send the same again.
    pub fn sending(&self, artifact: &str) -> Option<Sending<'_>> {
        let free = self.sending.lock().unwrap().insert(artifact.to_string());
        free.then(|| Sending { desk: self, artifact: artifact.to_string() })
    }
}

/// See `Desk::sending`.
pub struct Sending<'a> {
    desk: &'a Desk,
    artifact: String,
}

impl Drop for Sending<'_> {
    fn drop(&mut self) {
        self.desk.sending.lock().unwrap().remove(&self.artifact);
    }
}

/// See `Desk::watch`.
pub struct Watched {
    desk: Arc<Desk>,
    artifact: String,
}

impl Drop for Watched {
    fn drop(&mut self) {
        let mut watched = self.desk.watched.lock().unwrap();
        if let Some(n) = watched.get_mut(&self.artifact) {
            *n -= 1;
            if *n == 0 {
                watched.remove(&self.artifact);
            }
        }
    }
}

/// Where the comments of `artifact` are.
fn file(root: &Path, artifact: &str) -> Result<PathBuf> {
    anyhow::ensure!(is_id(artifact), "没有 Artifact {artifact}");
    Ok(root.join(artifact).join(FILE))
}
