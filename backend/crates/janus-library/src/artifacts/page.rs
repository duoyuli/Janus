//! What an artifact's frame shows of its comments, and what the person does with them there: read, worked
//! out and worded here, so the frame only draws it. Who the comments go to is its `Reader`.

use super::Version;
use super::comments::{Anchor, Author, Comments, Desk, Part, Reader, Said, Sent, Stage, Thread};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::tr;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// At most this many comments in one message.
const MAX_SEND: usize = 50;

/// Version `here` of an artifact as the person has it open, with all its versions, oldest first.
pub struct Page<'a, R> {
    pub desk: &'a Desk,
    pub root: &'a Path,
    pub artifact: &'a str,
    pub here: u32,
    pub versions: &'a [Version],
    pub reader: &'a R,
    pub lang: Lang,
    /// A moment (ms) as the person reads it.
    pub clock: &'a (dyn Fn(i64) -> String + Sync),
}

/// What the person does in the frame.
#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Act {
    /// Write a comment on a spot, or on the whole page; `send` gives it to the reader at once.
    Start {
        #[serde(default)]
        anchor: Option<Anchor>,
        text: String,
        #[serde(default)]
        send: bool,
    },
    Reply {
        thread: u32,
        text: String,
        #[serde(default)]
        send: bool,
    },
    Edit {
        thread: u32,
        entry: u32,
        text: String,
    },
    Delete {
        thread: u32,
        entry: u32,
    },
    Resolve {
        thread: u32,
        resolved: bool,
    },
    /// Send one thread (again), or all that is not sent, with the forms kept in the browser until now.
    Send {
        #[serde(default)]
        thread: Option<u32>,
        #[serde(default)]
        forms: Vec<Form>,
    },
}

/// What a form of the page handed in.
#[derive(Debug, Deserialize)]
pub struct Form {
    #[serde(default)]
    pub label: String,
    pub data: Value,
}

/// What an act came to.
#[derive(Debug, Default, Serialize)]
pub struct Done {
    /// The thread it was about, a new one too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<u32>,
    /// Why what it kept was not sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// The comments as the frame draws them.
#[derive(Debug, PartialEq, Serialize)]
pub struct Shown {
    pub threads: Vec<ThreadShown>,
    /// How many comments a send of them all takes along.
    pub unsent: usize,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct ThreadShown {
    pub id: u32,
    pub anchor: Option<Anchor>,
    pub resolved: bool,
    /// Whether the version shown has it, and the one it opens on when not.
    pub here: bool,
    pub home: u32,
    pub stage: Option<StageShown>,
    /// How many of its comments are not sent.
    pub unsent: usize,
    pub entries: Vec<EntryShown>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct StageShown {
    pub kind: Stage,
    pub text: String,
    /// It came to nothing: the person can send it again.
    pub again: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct EntryShown {
    pub id: u32,
    pub by: Author,
    pub who: String,
    pub at: String,
    pub edited: bool,
    pub unsent: bool,
    /// Its words; a form's label.
    pub text: String,
    /// What a form handed in, field by field.
    pub form: Option<Vec<(String, String)>>,
    /// The person can change its words.
    pub editable: bool,
}

/// A form's data as the person reads it: a field a line; anything else as it is.
fn fields(data: &Value) -> Vec<(String, String)> {
    let read = |v: &Value| match v {
        Value::String(s) => s.clone(),
        Value::Array(all) if all.iter().all(Value::is_string) => {
            all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
        }
        Value::Null => String::new(),
        other => other.to_string(),
    };
    match data {
        Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), read(v))).collect(),
        other => vec![(String::new(), read(other))],
    }
}

impl<R: Reader> Page<'_, R> {
    fn newest(&self) -> u32 {
        self.versions.last().map_or(self.here, |v| v.version)
    }

    /// The comments now.
    pub fn shown(&self) -> Result<Shown> {
        let comments = self.desk.read(self.root, self.artifact)?;
        let heard = self.reader.heard(self.artifact)?;
        let agent = self.reader.name();
        let threads: Vec<_> = comments.threads.iter().map(|t| self.thread(t, &heard, &agent)).collect();
        let unsent = all_unsent(&comments, &heard).iter().map(|p| p.entries.len()).sum();
        Ok(Shown { threads, unsent })
    }

    fn thread(&self, t: &Thread, heard: &HashMap<Sent, Stage>, agent: &str) -> ThreadShown {
        let l = self.lang;
        let unsent: Vec<u32> = if t.resolved { vec![] } else { t.unsent(heard).map(|e| e.id).collect() };
        let stage = t.stage(heard).filter(|_| !t.resolved).map(|kind| StageShown {
            kind,
            text: match kind {
                Stage::Waiting => tr!(l, "等 {agent} 处理", "Waiting for {agent}"),
                Stage::Working => tr!(l, "{agent} 正在处理", "{agent} is working on it"),
                Stage::Unanswered => {
                    tr!(l, "{agent} 处理完了，没有在这里回答", "{agent} finished without answering here")
                }
                Stage::Failed => tr!(l, "没处理成，{agent} 中途停下了", "Not done: {agent} stopped partway"),
            },
            again: kind.over(),
        });
        let entries = t.entries.iter().map(|e| {
            let (text, form) = match &e.said {
                Said::Text { text } if text.is_empty() => (l.pick("标为已解决", "Marked as resolved").into(), None),
                Said::Text { text } => (text.clone(), None),
                Said::Form { label, data } => (label.clone(), Some(fields(data))),
            };
            EntryShown {
                id: e.id,
                by: e.by,
                who: if e.by == Author::Person { l.pick("你", "You").into() } else { agent.to_string() },
                at: (self.clock)(e.at),
                edited: e.edits > 0,
                unsent: unsent.contains(&e.id),
                text,
                editable: e.by == Author::Person && form.is_none(),
                form,
            }
        });
        ThreadShown {
            id: t.id,
            anchor: t.anchor.clone(),
            resolved: t.resolved,
            here: t.shown_on(self.here, self.versions),
            home: t.home(self.versions),
            stage,
            unsent: unsent.len(),
            entries: entries.collect(),
        }
    }

    /// Do `act` for the person, or say why not.
    pub async fn act(&self, act: Act) -> Result<std::result::Result<Done, String>> {
        let (l, newest) = (self.lang, self.newest());
        let change = |f: &mut dyn FnMut(&mut Comments) -> std::result::Result<u32, String>| {
            self.desk.change(self.root, self.artifact, |c| f(c))
        };
        let (kept, send) = match act {
            Act::Start { anchor, text, send } => {
                let said = Said::Text { text };
                let at = (self.here, newest);
                (change(&mut |c| c.start(at, anchor.clone(), said.clone(), l))?, send)
            }
            Act::Reply { thread, text, send } => {
                (change(&mut |c| c.reply(thread, text.clone(), newest, l).map(|()| thread))?, send)
            }
            Act::Edit { thread, entry, text } => {
                (change(&mut |c| c.edit(thread, entry, text.clone(), l).map(|()| thread))?, false)
            }
            Act::Delete { thread, entry } => (change(&mut |c| c.delete(thread, entry, l).map(|()| thread))?, false),
            Act::Resolve { thread, resolved } => {
                (change(&mut |c| c.resolve(thread, resolved, l).map(|()| thread))?, false)
            }
            Act::Send { thread, forms } => return self.send_all(thread, forms).await,
        };
        let thread = match kept {
            Ok(thread) => thread,
            Err(why) => return Ok(Err(why)),
        };
        let problem = if send { self.send(Some(thread)).await?.err() } else { None };
        Ok(Ok(Done { thread: Some(thread), problem }))
    }

    /// Send thread `only`, or all that is not sent, with `forms`: those are kept as threads of their own once
    /// they are sent, and stay the browser's when they could not be.
    async fn send_all(&self, only: Option<u32>, forms: Vec<Form>) -> Result<std::result::Result<Done, String>> {
        let at = (self.here, self.newest());
        let made = self.desk.change(self.root, self.artifact, |c| {
            let one = |f: Form| c.start(at, None, Said::Form { label: f.label, data: f.data }, self.lang);
            forms.into_iter().map(one).collect::<std::result::Result<Vec<u32>, String>>()
        })?;
        let made = match made {
            Ok(made) => made,
            Err(why) => return Ok(Err(why)),
        };
        let sent = self.send(only).await?;
        if sent.is_err() && !made.is_empty() {
            self.desk
                .change(self.root, self.artifact, |c| {
                    c.take_back(&made);
                    Ok(())
                })?
                .ok();
        }
        Ok(sent.map(|()| Done { thread: only, problem: None }))
    }

    /// Give the reader what is to be sent: of thread `only` what it has yet to answer, sent before or not, else all
    /// that was not sent.
    async fn send(&self, only: Option<u32>) -> Result<std::result::Result<(), String>> {
        let Some(_one) = self.desk.sending(self.artifact) else {
            return Ok(Err(self.lang.pick("上一次还在发，等它发完", "The last send is still going out").into()));
        };
        let comments = self.desk.read(self.root, self.artifact)?;
        let heard = self.reader.heard(self.artifact)?;
        let parts = match only {
            None => all_unsent(&comments, &heard),
            Some(id) => {
                let one = comments.threads.iter().filter(|t| t.id == id);
                parts(one.map(|t| (t, t.to_send(&heard).cloned().collect())))
            }
        };
        let n: usize = parts.iter().map(|p| p.entries.len()).sum();
        if n == 0 {
            return Ok(Err(self.lang.pick("没有要发的评论或表单", "There is nothing to send").into()));
        }
        if n > MAX_SEND {
            return Ok(Err(tr!(self.lang, "一次最多发 {MAX_SEND} 条", "At most {MAX_SEND} go in one message")));
        }
        Ok(self.reader.send(self.artifact, self.here, &parts).await)
    }
}

/// All a send of everything takes along: what was not sent of each thread still open.
fn all_unsent(comments: &Comments, heard: &HashMap<Sent, Stage>) -> Vec<Part> {
    let open = comments.threads.iter().filter(|t| !t.resolved);
    parts(open.map(|t| (t, t.unsent(heard).cloned().collect())))
}

fn parts<'a>(of: impl Iterator<Item = (&'a Thread, Vec<super::comments::Entry>)>) -> Vec<Part> {
    of.filter(|(_, e)| !e.is_empty()).map(|(t, entries)| Part { thread: t.clone(), entries }).collect()
}
