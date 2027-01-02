//! The agent sessions the steward keeps whole, so its conversation can look up how something was
//! done: everything said and done in the session folders of the person's 「Agent 会话」 source and in
//! Janus's own chats and goal runs, in a database of its own (`db`).
//!
//! It stands beside collecting (`sources`): the items a look reads are still only what the person
//! said. Nothing is read without the person's consent, nor outside what the source names now: both are
//! checked again as each part is written, under `Steward::state.acting`, so a withdrawal or a
//! folder taken out is never written over by a read under way.
//!
//! - A session is read on from where it stopped (`read_to`), a part at a time, the part and how far it
//!   came written together: cut short anywhere, nothing is lost or kept twice.
//! - A file written anew is read again from the start; one that is gone leaves what was kept.
//! - One read of them all at a time, resting after each part as long as the part took, so the first
//!   one, over years of sessions, takes no more than half of one core.
//!
//! Nothing here expires. What the person deletes, or no longer lets the source read, goes.

mod db;
mod entries;
mod files;
mod janus;
mod lookup;
mod port;
mod said;
#[cfg(test)]
mod tests;
mod view;

use crate::store::{Message, MessageKind, Place, StewardDb, Untold, Via};
use crate::{JanusRecords, Reads, Source, Steward};
use anyhow::{Context, Result};
use db::{Batch, Known, New, State};
use janus_agents::kinds::AgentKind;
use janus_agents::session_records::{Entry, SessionReader};
use janus_base::config::{log, logged};
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::util::{new_id, now_ms};
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_model::record::{RecordKind, goal_title};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

pub(crate) use files::lines;
pub(crate) use janus::with_whom;
pub(crate) use lookup::Asked;
pub(crate) use lookup::arguments;
pub use port::Said;
pub(crate) use said::said;

/// How many of Janus's events one part reads.
const EVENTS: usize = 300;
/// The longest rest after a part.
const REST: Duration = Duration::from_secs(2);
/// How often the page hears how far a read is.
const TOLD: Duration = Duration::from_secs(5);

/// The sessions kept, and the read of them under way.
#[derive(Default)]
pub(crate) struct Sessions {
    db: db::SessionsDb,
    /// Raised through a read.
    reading: crate::held::Flag,
    /// How often a read was asked for: one asked for during another is made after it.
    asked: AtomicU64,
    /// How many sessions the read under way has left.
    left: AtomicUsize,
}

/// What the person lets the steward read: the places of their sessions source.
struct Scope {
    janus: Vec<JanusRecords>,
    records: Vec<crate::Records>,
}

impl Scope {
    fn has(&self, place: &Place) -> bool {
        match place {
            Place::Whole => false,
            Place::Janus(r) => self.janus.contains(r),
            Place::Records(dir) => self.records.iter().any(|r| r.path == *dir),
        }
    }
}

/// The key of the session of Janus's record `id`: the same while the record is, a chat or a goal run.
pub(crate) fn janus_session(id: &str) -> String {
    format!("janus:{id}")
}

/// A session with something to read, and how far this read of it is.
struct Reading {
    key: String,
    place: Place,
    /// Its row as it was last written.
    known: Option<Known>,
    of: Of,
    /// Its file was written anew: what was kept goes with the first part.
    anew: bool,
}

/// What a session is read from.
enum Of {
    File {
        of: AgentKind,
        path: PathBuf,
        size: i64,
        modified: i64,
        reader: Option<Box<dyn SessionReader>>,
    },
    /// Janus's record `id`, up to its event `until`.
    Janus {
        id: String,
        row: Option<Box<(RecordRow, janus::Of)>>,
        until: i64,
    },
}

/// One of Janus's records: which of its conversations it is, when it began and its last event.
struct JanusRecord {
    records: JanusRecords,
    id: String,
    at: i64,
    until: i64,
}

/// What came of reading one part.
#[derive(PartialEq)]
enum Went {
    More,
    Done,
    /// The person withdrew their consent or paused the source.
    Stop,
}

impl Steward {
    /// Read what is new in every session the person lets the steward read. Asked for while a read
    /// is under way, it is that read's to make once more. Each goes on by itself: one that cannot be read
    /// is said in Janus's log and tried again the next time.
    // @project-doc docs/domains/20261206-steward_sources.md#whole_sessions
    pub async fn read_sessions(self: &Arc<Self>) {
        let all = &self.state.sessions;
        all.asked.fetch_add(1, SeqCst);
        while let Some(reading) = all.reading.raise() {
            let asked = all.asked.load(SeqCst);
            logged(self.read_sessions_once().await, "agent sessions not kept");
            self.wipe_sessions().await;
            drop(reading);
            self.steward_changed();
            if all.asked.load(SeqCst) == asked {
                break;
            }
        }
    }

    /// `read_sessions` in the background: what the person changed is read without their request
    /// waiting for it.
    pub(crate) fn read_sessions_soon(&self) {
        if let (Some(app), Ok(rt)) = (self.me.upgrade(), tokio::runtime::Handle::try_current()) {
            rt.spawn(async move { app.read_sessions().await });
        }
    }

    /// Take what was deleted of the sessions kept out of their files (`db::wipe`). Whatever deletes asks
    /// for a read (`read_sessions_soon`), which does this too: a project's many chats, deleted one
    /// after another, are one wipe.
    async fn wipe_sessions(self: &Arc<Self>) {
        let app = self.clone();
        let wiped = tokio::task::spawn_blocking(move || app.sessions_db(db::wipe)).await;
        logged(wiped.map_err(Into::into).and_then(|w| w), "deleted agent sessions left in their files");
    }

    async fn read_sessions_once(self: &Arc<Self>) -> Result<()> {
        let app = self.clone();
        let all = tokio::task::spawn_blocking(move || app.sessions_to_read()).await??;
        let left = &self.state.sessions.left;
        left.store(all.len(), SeqCst);
        if !all.is_empty() {
            self.steward_changed();
        }
        let mut told = Instant::now();
        for mut reading in all {
            loop {
                let began = Instant::now();
                let app = self.clone();
                let (went, back) = tokio::task::spawn_blocking(move || {
                    let went = app.read_part(&mut reading);
                    (went, reading)
                })
                .await?;
                reading = back;
                tokio::time::sleep(began.elapsed().min(REST)).await;
                match went {
                    Ok(Went::More) => {}
                    Ok(Went::Done) => break,
                    Ok(Went::Stop) => return Ok(()),
                    Err(e) => {
                        log(format!("agent session {} not read: {e:#}", reading.key));
                        break;
                    }
                }
            }
            left.fetch_sub(1, SeqCst);
            if told.elapsed() > TOLD {
                told = Instant::now();
                self.wipe_sessions().await;
                self.steward_changed();
            }
        }
        Ok(())
    }

    /// What may be read now; none without consent, while the person is yet to be told that whole
    /// sessions are kept, or while the source is paused or not there.
    fn sessions_scope(&self) -> Result<Option<Scope>> {
        if self.steward_settings()?.sessions_untold {
            return Ok(None);
        }
        self.sessions_allowed()
    }

    /// `sessions_scope`, whether or not the person was told.
    fn sessions_allowed(&self) -> Result<Option<Scope>> {
        if self.steward_settings()?.consented_at.is_none() {
            return Ok(None);
        }
        Ok(self.k.db.list::<Source>()?.into_iter().filter(|s| s.enabled).find_map(|s| match s.reads {
            Reads::Sessions { janus, records } => Some(Scope { janus, records }),
            _ => None,
        }))
    }

    /// Tell the person, once, that whole sessions are kept from now on, when they agreed before that was
    /// so: a line of Janus's in the conversation, without the model, and to the channel that gets
    /// such, if any. Only when their sessions are about to be read: not while the source is paused.
    fn tell_sessions_kept(&self) -> Result<()> {
        let _acting = self.state.acting.lock().unwrap();
        if !self.steward_settings()?.sessions_untold || self.sessions_allowed()?.is_none() {
            return Ok(());
        }
        self.tell_upgrade(Untold::Sessions, kept_text(self.k.language()))
    }

    /// Tell the person once, when they agreed before the steward could, that it reads what their chats
    /// and goal runs hold when they ask about one: before the first is read, and soon after an
    /// upgrade (`steward_tick`). Failing that, nothing of one is read.
    pub(crate) fn tell_chats_read(&self) -> Result<()> {
        let _acting = self.state.acting.lock().unwrap();
        let s = self.steward_settings()?;
        if !s.chats_untold || s.consented_at.is_none() {
            return Ok(());
        }
        self.tell_upgrade(Untold::Chats, chats_read_text(self.k.language()))
    }

    /// Tell what an upgrade changed (`what`) as `text`, and keep that it was told, in one write: a line
    /// of Janus's in the conversation, without the model, and to the channel that gets such.
    pub(crate) fn tell_upgrade(&self, what: Untold, text: String) -> Result<()> {
        let to = self.push_news_to()?;
        let m = Message {
            id: new_id("j"),
            kind: MessageKind::Upgrade,
            text,
            at: now_ms(),
            via: Via::App,
            images: vec![],
            files: vec![],
            forwarded: None,
            note: String::new(),
            looked: vec![],
            calls: vec![],
            pages: vec![],
        };
        if self.k.db.tell_upgrade(what, &m, to)? {
            if let Some(to) = to {
                // Written already: what could not be lined up now goes with the person's next message.
                logged(self.queue_waiting(to), "telling of an upgrade in a channel");
            }
            self.steward_changed();
        }
        Ok(())
    }

    fn sessions_db<T>(&self, f: impl FnOnce(&mut rusqlite::Connection) -> Result<T>) -> Result<Option<T>> {
        self.state.sessions.db.read(&self.k.cfg.layout.steward_sessions(), f)
    }

    /// The sessions with something new, the newest first. What is kept of a place no longer read,
    /// or of a record of Janus's that is gone, goes first: it should have with the change. Before any of
    /// it, the person is told (`tell_sessions_kept`); failing that, nothing is read.
    fn sessions_to_read(&self) -> Result<Vec<Reading>> {
        self.tell_sessions_kept()?;
        let Some(scope) = self.sessions_scope()? else { return Ok(vec![]) };
        let rows = self.janus_records()?;
        let known = self.settle_sessions(&rows)?;
        let mut out: Vec<(i64, Reading)> = vec![];
        for JanusRecord { records, id, at, until } in rows {
            let (key, place) = (janus_session(&id), Place::Janus(records));
            let known = known.get(&key).cloned();
            let read = known.as_ref().is_some_and(|k| k.state != State::Kept || k.read_to >= until);
            if scope.has(&place) && !read {
                let of = Of::Janus { id, row: None, until };
                out.push((at, Reading { key, place, known, of, anew: false }));
            }
        }
        for records in &scope.records {
            for file in crate::sources::record_files(records) {
                let key = file.path.written();
                let known = known.get(&key).cloned();
                let read = known
                    .as_ref()
                    .is_some_and(|k| k.state != State::Kept || (k.size, k.modified) == (file.size, file.at));
                if !read {
                    let place = Place::Records(records.path.clone());
                    let of =
                        Of::File { of: records.of, path: file.path, size: file.size, modified: file.at, reader: None };
                    out.push((file.at, Reading { key, place, known, of, anew: false }));
                }
            }
        }
        out.sort_by_key(|r| std::cmp::Reverse(r.0));
        // One file in two folders of the source is one session.
        let mut seen = HashSet::new();
        Ok(out.into_iter().map(|r| r.1).filter(|r| seen.insert(r.key.clone())).collect())
    }

    /// Janus's chats and goal runs, each with the number of its last event.
    fn janus_records(&self) -> Result<Vec<JanusRecord>> {
        let mut out: Vec<JanusRecord> = vec![];
        for &records in JanusRecords::ALL {
            let kind = records.record_kind();
            let of = match kind {
                // A run is always a goal: ?1 is named only so both take the same parameters.
                RecordKind::Goal => "SELECT id, created_at FROM runs WHERE ?1 IS NOT NULL",
                RecordKind::Solo(_) => "SELECT id, created_at FROM solos WHERE kind = ?1",
            };
            let sql = format!(
                "SELECT r.id, r.created_at, COALESCE((SELECT MAX(seq) FROM events WHERE record_id = r.id), 0) FROM ({of}) r"
            );
            let row =
                |r: &rusqlite::Row<'_>| Ok(JanusRecord { records, id: r.get(0)?, at: r.get(1)?, until: r.get(2)? });
            out.extend(self.k.db.rows::<_, Vec<_>>(&sql, [kind.as_str()], row)?);
        }
        Ok(out)
    }

    /// Bring what is kept in line with what is read now and with the records there are; how far each
    /// session was read.
    fn settle_sessions(&self, rows: &[JanusRecord]) -> Result<HashMap<String, Known>> {
        let _acting = self.state.acting.lock().unwrap();
        let Some(scope) = self.sessions_scope()? else { return Ok(HashMap::new()) };
        let there: HashMap<String, JanusRecords> = rows.iter().map(|r| (janus_session(&r.id), r.records)).collect();
        let known = self.sessions_db(|conn| {
            for (key, k) in db::known(conn)? {
                if let (Place::Janus(was), Some(is)) = (&k.place, there.get(&key))
                    && was != is
                {
                    db::moved(conn, &key, &Place::Janus(*is))?;
                }
            }
            db::delete(conn, true, |key, place| matches!(place, Place::Janus(_)) && !there.contains_key(key))?;
            db::delete(conn, false, |_, place| !scope.has(place))?;
            db::known(conn)
        })?;
        Ok(known.unwrap_or_default())
    }

    /// Read the next part of a session and keep it.
    fn read_part(&self, r: &mut Reading) -> Result<Went> {
        let from = r.known.as_ref().map(|k| (k.n, k.read_to));
        let part = match &mut r.of {
            Of::File { .. } => self.file_part(r)?,
            Of::Janus { .. } => self.janus_part(r)?,
        };
        let more = part.ended.is_none() && !part.aside;
        let state = if part.aside { State::Aside } else { State::Kept };
        let (size, modified) = part.ended.unwrap_or_default();
        // Written under `acting`, with what the person allows read again: as every tool's work is.
        let _acting = self.state.acting.lock().unwrap();
        let Some(scope) = self.sessions_scope()? else { return Ok(Went::Stop) };
        if !scope.has(&r.place) {
            return Ok(Went::Done);
        }
        let batch = Batch {
            key: &r.key,
            place: &r.place,
            agent: &part.agent,
            from,
            anew: std::mem::take(&mut r.anew),
            when: part.when,
            entries: part.entries,
            title: part.title,
            named: part.named,
            project: part.project,
            taken_back: part.taken_back,
            aside: part.aside,
            read_to: part.read_to,
            ended: part.ended,
            mark: part.mark,
        };
        let path = self.k.cfg.layout.steward_sessions();
        let written = self.state.sessions.db.write(&path, |conn| {
            // One of Janus's own may be deleted while this part was read. Looked for with the sessions'
            // database held: its rows go before `forget_janus_session` waits for that, so it is either
            // seen gone here, or what is written here is there for that to delete.
            if let Of::Janus { id, .. } = &r.of
                && self.k.db.record(id)?.is_none()
            {
                return Ok(None);
            }
            db::keep(conn, &batch)
        })?;
        let Some(n) = written else {
            return Ok(Went::Done);
        };
        let (place, read_to, mark) = (batch.place.clone(), batch.read_to, batch.mark);
        r.known = Some(Known { n, place, state, read_to, size, modified, mark });
        Ok(if more { Went::More } else { Went::Done })
    }

    fn file_part(&self, r: &mut Reading) -> Result<Part> {
        let Of::File { of, path, size, modified, reader } = &mut r.of else { anyhow::bail!("not a file") };
        let mut from = r.known.as_ref().map_or(0, |k| k.read_to);
        if reader.is_none() {
            // The first part of this read: gone on with only in the file that was read before.
            if let Some(k) = r.known.as_ref().filter(|k| k.read_to > 0)
                && (*size < k.read_to || files::mark(path, k.read_to)? != k.mark)
            {
                (from, r.anew) = (0, true);
            }
            let Some(records) = &of.profile().records else { anyhow::bail!("no records of its sessions") };
            let mut new = (records.reader)(from > 0);
            if let Some(k) = r.known.as_ref().filter(|_| from > 0) {
                for (call, tool) in self.sessions_db(|conn| db::calls_out(conn, k.n))?.unwrap_or_default() {
                    new.knows(&call, &tool);
                }
            }
            *reader = Some(new);
        }
        let Some(reader) = reader else { anyhow::bail!("no reader") };
        let read = files::lines(path, from)?;
        let mut part = Part { agent: of.profile().name().to_string(), when: *modified, ..Part::default() };
        for (origin, line) in read.lines {
            // One that does not read is passed over: what an agent's crash left.
            let Ok(v) = serde_json::from_slice(&line) else { continue };
            let taken = reader.take(&v);
            part.aside |= taken.aside;
            part.named |= taken.named;
            part.title = taken.title.filter(|t| !t.trim().is_empty()).or(part.title);
            part.project = part.project.or(taken.cwd);
            let new = |(n, entry): (usize, Entry)| New {
                entry,
                who: String::new(),
                aside: String::new(),
                origin,
                part: n as i64,
            };
            part.entries.extend(taken.entries.into_iter().enumerate().map(new));
        }
        // The folder it began in, not one it moved to later.
        if from > 0 && !r.anew {
            part.project = None;
        }
        part.read_to = read.to;
        part.mark = files::mark(path, read.to)?;
        part.ended = read.ended.then_some((*size, *modified));
        Ok(part)
    }

    fn janus_part(&self, r: &mut Reading) -> Result<Part> {
        let Of::Janus { id, row, until } = &mut r.of else { anyhow::bail!("not a record of Janus's") };
        if row.is_none() {
            let there = self.k.db.record(id)?.context("the record is gone")?;
            let of = janus::Of::new(&there);
            *row = Some(Box::new((there, of)));
        }
        let Some((row, of)) = row.as_deref_mut() else { anyhow::bail!("the record is gone") };
        let from = r.known.as_ref().map_or(0, |k| k.read_to);
        let events = self.k.db.events_of_kinds_within(&row.id, janus::KINDS, (from, *until), EVENTS)?;
        let title = if row.title.trim().is_empty() { &row.goal } else { &row.title };
        let mut part = Part {
            agent: of.agent(),
            when: row.created_at,
            title: Some(goal_title(title)).filter(|t| !t.is_empty()),
            project: Some(of.project(row)),
            ..Part::default()
        };
        if r.known.is_none() {
            part.entries.extend(of.first(&self.k.db, row)?);
        }
        for e in &events {
            let (entries, taken_back) = of.read(&self.k.db, e)?;
            part.entries.extend(entries);
            part.taken_back.extend(taken_back);
        }
        let whole = events.len() < EVENTS;
        part.read_to = if whole { *until } else { events.last().map_or(*until, |e| e.seq) };
        part.ended = whole.then_some((0, 0));
        Ok(part)
    }

    /// The keys of the sessions the person deleted: their items are not collected either.
    pub(crate) fn dropped_sessions(&self) -> Result<HashSet<String>> {
        Ok(self.sessions_db(|conn| db::dropped(conn))?.unwrap_or_default())
    }

    /// The sessions source reads `janus` and `records` from now on, or is gone: what was kept of
    /// the rest goes. Called with `acting` held.
    pub(crate) fn drop_sessions_unread(&self, janus: &[JanusRecords], records: &[crate::Records]) -> Result<()> {
        let scope = Scope { janus: janus.to_vec(), records: records.to_vec() };
        self.sessions_db(|conn| db::delete(conn, false, |_, place| !scope.has(place)))?;
        self.read_sessions_soon();
        Ok(())
    }

    /// The sessions source, on or off: there is one at most.
    fn sessions_source(&self) -> Result<Option<Source>> {
        Ok(self.k.db.list::<Source>()?.into_iter().find(|s| matches!(s.reads, Reads::Sessions { .. })))
    }

    /// The item collected of kept session `key` goes, whether or not the session itself was kept.
    /// What the steward wrote from it stays: a citation has the words it rests on (`Citation`).
    fn drop_session_items(&self, source: &Source, key: &str) -> Result<()> {
        self.k.db.drop_items(&source.id, &crate::sources::item_keys_of(key))
    }

    /// Janus's record `id` was deleted, its rows already: what was kept and collected of it goes. A
    /// read or a collection of it under way keeps nothing more (`read_part`, `keep_record_items`),
    /// and a background wake that has it in hand writes nothing more (`Wake::lost`).
    pub(crate) fn forget_janus_session(&self, id: &str) -> Result<()> {
        let gone = janus_session(id);
        if let Some(source) = self.sessions_source()? {
            self.drop_session_items(&source, &gone)?;
        }
        if self.sessions_db(|conn| db::delete(conn, true, |key, _| key == gone))?.is_some_and(|n| n > 0) {
            self.read_sessions_soon();
        }
        Ok(())
    }

    /// Everything kept goes, with what the person deleted before. Called with `acting` held and the
    /// consent withdrawn, so a read under way writes nothing after it.
    pub(crate) fn forget_sessions(&self) -> Result<()> {
        self.state.sessions.db.forget(&self.k.cfg.layout.steward_sessions())
    }

    /// The person deletes what was kept of session `n` (`DELETE /api/steward/sessions/{n}`), and the
    /// item collected of it: it is not read again. The session itself, the agent's file or Janus's
    /// record, stays. False when there is none.
    pub fn drop_session(&self, n: i64) -> Result<bool> {
        let _acting = self.state.acting.lock().unwrap();
        let source = self.sessions_source()?;
        // After the collection under way, which may have the session in hand.
        let _collecting = source.as_ref().map(|s| self.state.sources.hold(&s.id));
        let Some(key) = self.sessions_db(|conn| db::drop_one(conn, n))?.flatten() else { return Ok(false) };
        if let Some(source) = &source {
            self.drop_session_items(source, &key)?;
        }
        self.read_sessions_soon();
        self.steward_changed();
        Ok(true)
    }
}

/// What a person who agreed before whole sessions were kept is told.
fn kept_text(l: Lang) -> String {
    here!(
        l,
        "Janus 升级后，「Agent 会话」的读法变了。以前只收你自己说的话；从现在起，你选中的会话会整个存在这台 Mac 上，包括 Agent 的回答和工具记录，里面的密钥不遮。\n\n你问起以前的事时，管家从里面查，查到的内容会发给你为它选的模型。\n\n不想要的话，在信息源里展开「Agent 会话」：可以去掉某个目录，也可以删除某个存下的会话；移除「Agent 会话」，存下的就全部删掉。",
        "This upgrade changes how Agent sessions are read. Until now only your own words were collected. From now on the sessions you picked are kept whole on this Mac, agents' answers and tool records included, and keys in them are not masked.\n\nWhen you ask about earlier work, the steward looks there, and what it finds goes to the model you chose for it.\n\nIf you don't want this, open Agent sessions in the sources: take a folder out, or delete a session that was kept. Removing Agent sessions deletes everything kept."
    )
}

/// What a person who agreed before the steward read what their chats and runs hold is told.
fn chats_read_text(l: Lang) -> String {
    here!(
        l,
        "Janus 升级后，管家能看的多了一样。以前你自己开的对话，它只看得到状态和最后一句话；从现在起，你问起某个项目、任务或对话时，它能读里面的内容，包括 Agent 的回答和工具记录，不管是谁开的，也不用先加「Agent 会话」信息源。\n\n读到的内容会发给你为它选的模型，里面的密钥不遮。它只在和你的对话和每日简报里读，你自己开的对话它仍然不能在里面说话。\n\n这一项没有单独的开关：不想要的话，在「设置 › 管家」里撤回同意。",
        "This upgrade lets the steward see more. Until now it saw only the state and last words of the chats you started. From now on, when you ask about a project, a run or a chat, it can read what is in it, agents' answers and tool records included, whoever started it, and without the Agent sessions source.\n\nWhat it reads goes to the model you chose for it, and keys in it are not masked. It reads them only in its conversation with you and in the daily brief, and it still cannot speak in the chats you started.\n\nThere is no separate switch: if you don't want this, withdraw your consent in Settings › Steward."
    )
}

/// What one part of a session holds.
#[derive(Default)]
struct Part {
    agent: String,
    /// When its first entry was, if the record gives no time.
    when: i64,
    entries: Vec<New>,
    title: Option<String>,
    /// The person gave it that title.
    named: bool,
    project: Option<String>,
    taken_back: Vec<String>,
    aside: bool,
    read_to: i64,
    ended: Option<(i64, i64)>,
    mark: String,
}
