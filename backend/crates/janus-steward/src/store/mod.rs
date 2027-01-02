//! What the steward keeps in Janus's database, besides its settings and sources (`configs`):
//! the items its sources collected, its conversation and briefs, its follow-ups, and its activity,
//! everything it did. Its wiki is files (`crate::wiki`); what goes with it is in `wiki`.

pub mod activity;
pub mod channels;
pub mod files;
pub mod notifications;
pub mod projects;
pub mod routines;
pub mod tidy;
pub mod troubles;
pub mod wiki;

use crate::store::activity::{
    Activity, ActivityData, ActivityKind, BriefLog, CheckedLog, Timed, TriedLog, activity_of,
};
use crate::store::channels::{ChannelKind, Delivery, OutboxKind, put_outbox_in};
use anyhow::Result;
use janus_base::wire_enum;
use janus_kernel::when::Try;
use janus_model::calls::Purpose;
use janus_model::record::{Actor, RecordKind};
use janus_model::tools::CallEnd;
use janus_model::tools::common::CommonTool;
use janus_store::Db;
use janus_store::wire;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// When a connector was collected (`CheckedLog`): the last time Janus began it because it was due,
/// and the last time it went well.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Check {
    pub tried: Try,
    pub went: Option<i64>,
}

impl Check {
    /// Whether the last one Janus began came to nothing: it failed, was cut off, or is under way.
    pub fn failed(&self) -> bool {
        self.went.is_none_or(|at| at < self.tried.at)
    }
}

fn check_of(e: Activity) -> Option<(String, Check)> {
    let ActivityData::Checked(c) = e.data else { return None };
    Some((c.source, Check { tried: Try { slot: c.slot, at: e.at, made_up: c.made_up }, went: c.went }))
}

fn check_in(tx: &rusqlite::Transaction, source: &str) -> Result<Option<Check>> {
    let row = tx
        .query_row(
            "SELECT id, kind, data, at, undone_at FROM steward_activity WHERE kind = ?1 AND json_extract(data, '$.source') = ?2",
            params![ActivityKind::Checked.as_str(), source],
            activity_of,
        )
        .optional()?;
    Ok(row.and_then(check_of).map(|(_, c)| c))
}

fn put_check_in(tx: &rusqlite::Transaction, source: &str, c: &Check) -> Result<()> {
    forget_checks_in(tx, Some(source))?;
    let Check { tried: t, went } = *c;
    let log = CheckedLog { source: source.into(), slot: t.slot, made_up: t.made_up, went };
    add_activity_in(tx, &Activity::new(ActivityData::Checked(log), None, t.at))
}

/// Forget when connector `source` was collected (none: every one).
fn forget_checks_in(conn: &rusqlite::Connection, source: Option<&str>) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM steward_activity WHERE kind = ?1 AND (?2 IS NULL OR json_extract(data, '$.source') = ?2)",
        params![ActivityKind::Checked.as_str(), source],
    )
}

/// One thing a source collected: a file, a session's words, a notification (its latest version).
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub source: String,
    /// What names it within its source: a file's path, a record file's path, a notification's id.
    pub key: String,
    pub title: String,
    /// Its words as the source gave them: a file's beginning, what was said, the part of an
    /// account's answer about it.
    pub body: String,
    /// What a collection of an account said it is and how it concerns the person; empty for
    /// what is read by fixed rules.
    pub summary: String,
    /// When it happened: the file's or record's last change, the notification's delivery.
    pub at: i64,
    /// Where the person reads it in its own place (a connector's page or thread); empty for the
    /// local sources.
    pub link: String,
    /// Which of its source's places it came from: what goes once the source stops reading it.
    pub place: Place,
}

/// Which of the places a source reads an item came from: for a sessions source, one kind of
/// Janus's own conversations or one record directory; the whole source for every other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Whole,
    Janus(crate::JanusRecords),
    /// A record directory, as the source lists it (`Records::path`).
    Records(String),
}

wire_enum! {
    /// How `Place` is stored: its kind (`steward_items.place_kind`), beside what it names
    /// (`place`).
    enum PlaceKind {
        Whole = "whole",
        Janus = "janus",
        Records = "records",
    }
}

impl Place {
    /// Its two columns: the kind and what it names.
    pub(crate) fn columns(&self) -> (&'static str, &str) {
        match self {
            Place::Whole => (PlaceKind::Whole.as_str(), ""),
            Place::Janus(r) => (PlaceKind::Janus.as_str(), r.as_str()),
            Place::Records(dir) => (PlaceKind::Records.as_str(), dir),
        }
    }

    /// Read back from columns `i` (the kind) and `i + 1`.
    pub(crate) fn of(r: &rusqlite::Row, i: usize) -> rusqlite::Result<Place> {
        Ok(match wire(r, i, PlaceKind::parse)? {
            PlaceKind::Whole => Place::Whole,
            PlaceKind::Janus => Place::Janus(wire(r, i + 1, crate::JanusRecords::parse)?),
            PlaceKind::Records => Place::Records(r.get(i + 1)?),
        })
    }
}

/// What a look reads (`Db::items_to_look`).
#[derive(Debug)]
pub struct Look {
    pub items: Vec<Item>,
    /// When the last of them came in, when more came in after; none when they are all.
    pub until: Option<i64>,
    pub more: usize,
}

/// One thing a collection of an account read and left, by what the person wants of it: its
/// title, the collection's reason, and when it was left. Only shown to the person on the card;
/// kept a week.
#[derive(Clone, Debug, PartialEq)]
pub struct Skipped {
    /// What names it within its source, once: its id, else its title.
    pub key: String,
    pub title: String,
    pub reason: String,
    pub at: i64,
}

/// One source the steward looked into while answering, and how many times.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Looked {
    pub source: String,
    pub count: usize,
}

/// One call of a collaboration tool while answering: what is counted under the reply, and said when it
/// did not go through (`view::calls`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Called {
    pub tool: CommonTool,
    /// What it is about (`Purpose::about`): the title of what it hands out, else what it names.
    pub about: String,
    /// What it says (`Purpose::words`).
    pub words: String,
    pub end: CallEnd,
}

impl Called {
    pub(crate) fn of(tool: CommonTool, args: &serde_json::Value, end: CallEnd) -> Called {
        Called { tool, about: purpose(tool).about(args), words: purpose(tool).words(args), end }
    }

    pub(crate) fn purpose(&self) -> Purpose {
        purpose(self.tool)
    }
}

/// What a call of `tool` is for: with the arguments of today's tools it is the same whatever they are.
fn purpose(tool: CommonTool) -> Purpose {
    Purpose::of(tool.as_str(), &serde_json::Value::Null)
}

wire_enum! {
    /// Who wrote a message of the steward's conversation.
    pub enum MessageKind {
        /// The person.
        User = "user",
        /// The steward, answering.
        Reply = "reply",
        /// What the steward had done when a turn of it ended before its answer, put in by Janus: it
        /// failed, or Janus stopped. It shows with what it did under it, as a reply does.
        CutOff = "cut_off",
        /// The steward's brief of the day.
        Brief = "brief",
        /// What a team's run the steward dispatched asked or delivered, written by Janus without
        /// the model (`steward_team_messages`).
        Team = "team",
        /// A follow-up whose due time came, told by Janus without the model.
        Due = "due",
        /// Something of Janus itself went wrong or is about to (`crate::health`), told by Janus
        /// without the model.
        Trouble = "trouble",
        /// What an upgrade changed in what the steward keeps or sends, told once by Janus without
        /// the model to who agreed before it (`Steward::tell_upgrade`).
        Upgrade = "upgrade",
        /// The draft a routine wrote on its own (`routines`), put in by Janus.
        Routine = "routine",
    }
}

/// Where a message of the conversation was said: the person's message, and the reply that
/// answers it, which goes back the same way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Via {
    /// The app's conversation on this Mac (and every brief).
    #[default]
    App,
    /// A chat channel, through the bot the person connected there (`crate::channels`).
    Channel(ChannelKind),
}

impl From<ChannelKind> for Via {
    fn from(kind: ChannelKind) -> Via {
        Via::Channel(kind)
    }
}

impl Via {
    /// As it is stored and sent: `app`, or the channel's own word.
    pub fn as_str(self) -> &'static str {
        match self {
            Via::App => "app",
            Via::Channel(kind) => kind.as_str(),
        }
    }

    pub fn parse(s: &str) -> Option<Via> {
        if s == Via::App.as_str() { Some(Via::App) } else { ChannelKind::parse(s).map(Via::Channel) }
    }

    pub fn channel(self) -> Option<ChannelKind> {
        match self {
            Via::App => None,
            Via::Channel(kind) => Some(kind),
        }
    }
}

impl Serialize for Via {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

/// The brief another follows: what comes after it was gathered is for the next.
#[derive(Clone, Debug, PartialEq)]
pub struct LastBrief {
    pub id: String,
    pub gathered: i64,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub id: String,
    pub kind: MessageKind,
    /// Its words; of a message of the person's, those they wrote themselves and no others.
    pub text: String,
    /// What the person passed on and somebody else wrote: its words, empty when a picture or a file came
    /// without any; none when nothing in the message was passed on, as far as the channel says.
    pub forwarded: Option<String>,
    /// What Janus noted under it: the pictures that did not come through.
    pub note: String,
    pub at: i64,
    pub via: Via,
    /// The pictures the person sent with it, in `Layout::steward_images` under its id.
    pub images: Vec<Picture>,
    /// The files the person sent with it from a chat channel, in `Layout::steward_files` under its id.
    pub files: Vec<files::Received>,
    /// The connectors a reply looked into, and how often; empty for the others.
    pub looked: Vec<Looked>,
    /// The wiki pages (paths) Janus gave the reply's run, found by the names the person said in
    /// the message it answers (`Steward::named_pages`); empty for the others.
    pub pages: Vec<String>,
    /// The collaboration tools its run called before it, in order; empty for the others, and for the
    /// replies from before they were kept.
    pub calls: Vec<Called>,
}

impl Message {
    /// Whether it is the person's own words and nothing came with them.
    pub(crate) fn only_words(&self) -> bool {
        self.images.is_empty() && self.files.is_empty() && self.forwarded.is_none() && self.note.is_empty()
    }

    /// The words that came in it, whoever wrote them: what was passed on stands after `FORWARDED`.
    pub(crate) fn words(&self) -> String {
        let passed = self.forwarded.as_deref().map(|p| format!("{}\n{}", crate::channels::FORWARDED, p.trim()));
        let parts = [Some(self.text.trim()), passed.as_deref().map(str::trim)];
        parts.into_iter().flatten().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n")
    }

    /// Its words, then what Janus noted under them, as they are shown.
    pub(crate) fn shown(&self) -> String {
        if self.forwarded.is_none() && self.note.is_empty() {
            return self.text.clone();
        }
        let words = self.words();
        [words.as_str(), &self.note].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n")
    }

    /// Whether any words came in it, whoever wrote them.
    pub(crate) fn has_words(&self) -> bool {
        [Some(&self.text), self.forwarded.as_ref()].into_iter().flatten().any(|t| !t.trim().is_empty())
    }
}

/// Where the conversation the steward answers from begins, and how much of it is folded into a
/// summary (`steward_conversation`, one row; none after all the steward's data was deleted, as if it
/// began at the start).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conversation {
    /// When it began: the last time the person cleared it. The briefs from before stay on the
    /// briefs page and are not part of it.
    pub since: i64,
    pub summary: Option<Summary>,
}

/// What the sidecar folded the older conversation into, and how far it reaches.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub text: String,
    /// The newest message it reaches, where the conversation orders it (`at`, then `id`): the
    /// messages after it are given word for word.
    pub upto_at: i64,
    pub upto_id: String,
    /// When it was written.
    pub at: i64,
}

/// A picture of a message: its file under the message's folder, its type and size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Picture {
    pub file: String,
    pub mime_type: String,
    pub size: u64,
}

fn item_of(r: &rusqlite::Row) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(0)?,
        source: r.get(1)?,
        key: r.get(2)?,
        title: r.get(3)?,
        body: r.get(4)?,
        summary: r.get(5)?,
        at: r.get(6)?,
        link: r.get(7)?,
        place: Place::of(r, 8)?,
    })
}

/// Column `i` read as `T` where it may be empty (NULL): an error, like `wire`, when it holds a
/// value `T` does not know, not taken for none.
fn wire_or_none<T>(r: &rusqlite::Row<'_>, i: usize, parse: fn(&str) -> Option<T>) -> rusqlite::Result<Option<T>> {
    match r.get::<_, Option<String>>(i)? {
        Some(_) => wire(r, i, parse).map(Some),
        None => Ok(None),
    }
}

/// Column `i`, JSON Janus wrote, read back: an error when it does not parse, not taken for empty.
fn json<T: serde::de::DeserializeOwned>(r: &rusqlite::Row<'_>, i: usize) -> rusqlite::Result<T> {
    let s: String = r.get(i)?;
    serde_json::from_str(&s)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, e.into()))
}

const ITEM: &str = "SELECT id, source, key, title, body, summary, at, link, place_kind, place FROM steward_items";

pub(crate) fn message_of(r: &rusqlite::Row) -> rusqlite::Result<Message> {
    Ok(Message {
        id: r.get(0)?,
        kind: wire(r, 1, MessageKind::parse)?,
        text: r.get(2)?,
        at: r.get(3)?,
        via: wire(r, 4, Via::parse)?,
        images: json(r, 5)?,
        looked: json(r, 6)?,
        pages: json(r, 7)?,
        calls: json(r, 8)?,
        files: json(r, 9)?,
        forwarded: r.get(10)?,
        note: r.get(11)?,
    })
}

/// What the person said in one of Janus's runs: its goal (a chat's first message), where it
/// ran (its project's name, else its folder), and their messages in order, without the ones
/// they took back.
#[derive(Clone, Debug, PartialEq)]
pub struct PersonWords {
    pub run: String,
    pub goal: String,
    pub place: String,
    pub created_at: i64,
    /// Each message's text and when it was sent.
    pub said: Vec<(String, i64)>,
}

/// Something an upgrade changed that who agreed before it is yet to be told, as the settings keep it.
#[derive(Clone, Copy, Debug)]
pub enum Untold {
    /// `Settings::sessions_untold`.
    Sessions,
    /// `Settings::chats_untold`.
    Chats,
    /// `Settings::files_untold`.
    Files,
}

impl Untold {
    /// Where the settings keep it.
    fn setting(self) -> &'static str {
        match self {
            Untold::Sessions => "$.sessionsUntold",
            Untold::Chats => "$.chatsUntold",
            Untold::Files => "$.filesUntold",
        }
    }
}

/// The queries of the steward's tables.
pub trait StewardDb {
    /// What the person said in the newest `limit` runs of `kind`, newest run first.
    fn person_words(&self, kind: RecordKind, limit: usize) -> Result<Vec<PersonWords>>;

    /// Keep a source's `items` from one collection and note what a connector's rules left aside
    /// (`skipped`), all or nothing, unless the source was removed meanwhile; how many
    /// items are new or changed. An unchanged item is left alone.
    fn keep_items(&self, source: &str, items: &[Item], skipped: &[Skipped]) -> Result<usize>;

    /// Keep `items`, each with the record of Janus it was collected of (its id), as `keep_items`
    /// does; one whose record was deleted since it was read is left out.
    fn keep_record_items(&self, source: &str, items: &[(String, Item)]) -> Result<usize>;

    /// What a source left aside since `since`, newest first, at most `limit`.
    fn skipped(&self, source: &str, since: i64, limit: usize) -> Result<Vec<Skipped>>;

    /// Forget one thing source `source` left aside: the person asked for its kind.
    fn forget_skipped(&self, source: &str, key: &str) -> Result<()>;

    /// Forget what was left aside before `before`, or a key a source has since kept.
    fn expire_skipped(&self, before: i64) -> Result<()>;

    /// A source's newest items, by when they happened.
    fn latest_items(&self, source: &str, limit: usize) -> Result<Vec<Item>>;

    /// The keys a source's items have, with when each happened.
    fn item_keys(&self, source: &str) -> Result<std::collections::HashMap<String, i64>>;

    /// Drop a sessions source's items from the places it no longer reads: Janus conversations
    /// but `janus`, record directories but `records`.
    fn drop_items_unread(
        &self,
        source: &str,
        janus: &[crate::JanusRecords],
        records: &[crate::Records],
    ) -> Result<usize>;

    /// Drop a source's items under `keys` (files gone from its folder, sessions the person
    /// deleted), with their words in the full-text index.
    fn drop_items(&self, source: &str, keys: &[String]) -> Result<()>;

    /// How many items of each source came in or changed between `from` and `to`, by source id.
    fn item_counts(&self, from: i64, to: i64) -> Result<std::collections::BTreeMap<String, i64>>;

    /// The latest time a source's items happened at, for collecting only what is newer.
    fn latest_item_at(&self, source: &str) -> Result<Option<i64>>;

    fn item(&self, id: &str) -> Result<Option<Item>>;

    /// What a look reads: the items collected or changed after `since` (by when they came in,
    /// not when they happened: a file copied with its old date, a notification read late), oldest
    /// first, about `max` of them. When more came in, `until` is when the last of them came in
    /// (those that came in at that same moment read with it) and `more` how many wait.
    fn items_to_look(&self, since: i64, max: usize) -> Result<Look>;

    /// The latest activity row of `kind`.
    fn latest_activity(&self, kind: ActivityKind) -> Result<Option<Activity>>;

    /// Note `nothing` at `at`, that it looked and found nothing (`NothingNew`, `BriefNothing`), in place of the
    /// one before it: a look every few minutes leaves one row, not a row each.
    fn note_nothing(&self, nothing: ActivityData, at: i64) -> Result<()>;

    /// When a look over what came in was last made, whether it found anything (`Organized`) or
    /// not (`NothingNew`); none before the first.
    fn last_look(&self) -> Result<Option<i64>>;

    /// Note that `what` began because it was due (`t`), in place of the time before.
    fn note_tried(&self, what: Timed, t: &Try) -> Result<()>;

    /// The last time `what` began because it was due.
    fn last_tried(&self, what: Timed) -> Result<Option<Try>>;

    /// Note that connector `source` began to be collected because it was due (`t`), in place of the
    /// time before; when it last went well stays.
    fn note_check(&self, source: &str, t: &Try) -> Result<()>;

    /// Note that collecting connector `source` went well at `at`, whoever asked for it.
    fn note_check_went(&self, source: &str, at: i64) -> Result<()>;

    /// When the connectors were collected, by source.
    fn checks(&self) -> Result<HashMap<String, Check>>;

    /// Forget when connector `source` was collected (none: every one).
    fn forget_checks(&self, source: Option<&str>) -> Result<()>;

    /// Items that match `words` (`janus_base::search`), best first: a term in an item's title counts
    /// most, then in its summary, then in its text; among equals, the newest. With no words, the
    /// newest items. `since` keeps only those that happened after it.
    fn find_items(&self, words: &str, since: Option<i64>, limit: usize) -> Result<Vec<Item>>;

    fn add_message(&self, m: &Message) -> Result<()>;

    /// Whether message `id` is still in the conversation.
    fn has_message(&self, id: &str) -> Result<bool>;

    /// Keep reply `m` to message `said`, unless the conversation was cleared since (`said` is
    /// gone): whether it was kept. It answers the messages `with` too (put in while the agent
    /// answered, and answered together). A reply to a channel's message is noted as its answer, from
    /// then on to go back (`Sending`), unless what became of the message was settled meanwhile.
    fn add_reply(&self, said: &str, with: &[String], m: &Message) -> Result<bool>;

    /// The conversation's messages since `since`, oldest first.
    fn messages(&self, since: i64) -> Result<Vec<Message>>;

    /// Message `id`, if it is still there.
    fn message(&self, id: &str) -> Result<Option<Message>>;

    /// Keep the pictures of message `id` and what Janus notes of those that did not come through (`note`, apart
    /// from its words), and it as it now is; none when it is gone (the conversation was cleared meanwhile).
    fn set_message_pictures(&self, id: &str, images: &[Picture], note: &str) -> Result<Option<Message>>;

    /// Where the conversation begins and what of it is summarized.
    fn conversation(&self) -> Result<Conversation>;

    /// Let the conversation begin at `since`, as an upgraded one does: a test of one days long.
    #[cfg(test)]
    fn begin_conversation_at(&self, since: i64);

    /// The messages of conversation `c` not in its summary, briefs among them, oldest first.
    fn conversation_messages(&self, c: &Conversation) -> Result<Vec<Message>>;

    /// The messages since the conversation began, its summary's among them, each with its number:
    /// its own for good, going up as they were kept, never another's once it is deleted.
    fn numbered_messages(&self) -> Result<Vec<(i64, Message)>>;

    /// Keep `text` as the conversation's summary, written at `at`, reaching message `through`:
    /// never back from where the one before reached. None when `through` is gone (the
    /// conversation was cleared meanwhile). Without `through` (no message of the conversation went
    /// into it), only a summary already there is replaced, reaching as far as before. Whether it was
    /// kept.
    fn keep_summary(&self, text: &str, through: Option<&str>, at: i64) -> Result<bool>;

    /// The latest brief gathered before `at` that is still kept, if any.
    fn brief_before(&self, at: i64) -> Result<Option<LastBrief>>;

    /// When brief `id` was gathered, and what its activity row holds.
    fn brief_log(&self, id: &str) -> Result<Option<(i64, BriefLog)>>;

    /// Keep brief `m`, gathered at `gathered`, with its activity row, in place of those gathered from
    /// `day` on, their rows and what was to take them to a channel: a day has one brief.
    fn put_brief(&self, m: &Message, log: BriefLog, gathered: i64, day: i64) -> Result<()>;

    /// Delete one brief; whether there was one.
    fn drop_brief(&self, id: &str) -> Result<bool>;

    /// Delete the conversation, not the briefs: the person's messages, the replies (with what
    /// became of the channels' ones), the runs' notes, the follow-ups said due and the routines' drafts (each
    /// stays in its routine's history). Which of a channel's
    /// messages were seen stays (a replay stays out); so do the runs' notes' rows, without their
    /// messages and, like the follow-ups said due, no longer to go to a channel, so a run's event is not noted again and their numbers go on. The
    /// conversation begins now, without its summary: the briefs from before are no longer part
    /// of it.
    fn clear_conversation(&self) -> Result<()>;

    /// Every brief, newest first, until the person deletes it.
    fn briefs(&self) -> Result<Vec<Message>>;

    fn add_activity(&self, e: &Activity) -> Result<()>;

    fn activity_entry(&self, id: &str) -> Result<Option<Activity>>;

    /// Claim row `id` to undo it, at `at`: whether it was not undone (or claimed) already.
    fn claim_undo(&self, id: &str, at: i64) -> Result<bool>;

    /// Row `e` was not undone, or only in part: it is as `e` says, its undo to be tried again.
    fn release_undo(&self, e: &Activity) -> Result<()>;

    /// Write row `e` again as it is now: what it holds changed (a plan run, change by change).
    fn put_activity(&self, e: &Activity) -> Result<()>;

    /// Remove row `id`: what it was to record never happened.
    fn remove_activity(&self, id: &str) -> Result<()>;

    /// Every change of the wiki logged for commit `sha` is undone: putting its pages back undid
    /// all of them.
    fn set_wiki_commit_undone(&self, sha: &str, at: i64) -> Result<()>;

    /// The newest activity rows, newest first, without the looks over what came in: those come
    /// every interval, and would push out what the steward and the person did.
    fn activity(&self, limit: usize) -> Result<Vec<Activity>>;

    /// What was done under message `by`, oldest first.
    fn activity_by(&self, by: &str) -> Result<Vec<Activity>>;

    /// The turns of the conversation since `since` that did something and have no message of their own:
    /// the id theirs would have had, and when they did the last of it.
    fn done_unanswered(&self, since: i64) -> Result<Vec<(String, i64)>>;

    /// The activity rows from `from` until before `to`, oldest first.
    fn activity_between(&self, from: i64, to: i64) -> Result<Vec<Activity>>;

    /// Write `m`, telling the person that whole sessions are kept, into the conversation (and the
    /// outbox, to go to `to`), and note that they were told, as one: whether they were yet to be.
    fn tell_upgrade(&self, what: Untold, m: &Message, to: Option<ChannelKind>) -> Result<bool>;

    /// Remove everything the steward keeps in the database's own tables.
    fn forget_steward(&self) -> Result<()>;
}

impl StewardDb for Db {
    fn person_words(&self, kind: RecordKind, limit: usize) -> Result<Vec<PersonWords>> {
        use janus_model::record::events::EventKind;
        let conn = self.conn();
        let newest = match kind {
            // A run is always a goal: ?1 is named only so both take the same parameters.
            RecordKind::Goal => {
                "SELECT id, goal, workdir, snapshot, created_at FROM runs WHERE ?1 IS NOT NULL ORDER BY created_at DESC, id DESC LIMIT ?2"
            }
            RecordKind::Solo(_) => {
                "SELECT id, title AS goal, workdir, snapshot, created_at FROM solos WHERE kind = ?1 ORDER BY created_at DESC, id DESC LIMIT ?2"
            }
        };
        let taken: std::collections::HashSet<String> = conn
            .prepare(&format!(
                "SELECT json_extract(data, '$.id') FROM events WHERE type = ?3 AND record_id IN (SELECT id FROM ({newest}))"
            ))?
            .query_map(params![kind.as_str(), limit as i64, EventKind::MessageRetracted.as_str()], |r| r.get::<_, Option<String>>(0))?
            .filter_map(|r| r.ok().flatten())
            .collect();
        let mut stmt = conn.prepare(&format!(
            "SELECT r.id, r.goal, COALESCE(json_extract(r.snapshot, '$.project.name'), r.workdir), r.created_at,
                    json_extract(e.data, '$.id'), json_extract(e.data, '$.text'), e.ts
             FROM ({newest}) r
             LEFT JOIN events e ON e.record_id = r.id AND e.type = ?3 AND e.actor = ?4
             ORDER BY r.created_at DESC, r.id DESC, e.seq"
        ))?;
        let rows = stmt.query_map(
            params![kind.as_str(), limit as i64, EventKind::UserMessage.as_str(), Actor::User.as_str()],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                ))
            },
        )?;
        let mut out: Vec<PersonWords> = vec![];
        for row in rows {
            let (run, goal, place, created_at, id, text, ts) = row?;
            if out.last().is_none_or(|w| w.run != run) {
                out.push(PersonWords { run, goal, place, created_at, said: vec![] });
            }
            if let (Some(text), Some(ts)) = (text, ts)
                && !id.is_some_and(|id| taken.contains(&id))
            {
                out.last_mut().expect("pushed above").said.push((text, ts));
            }
        }
        Ok(out)
    }

    fn keep_items(&self, source: &str, items: &[Item], skipped: &[Skipped]) -> Result<usize> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if !source_kept(&tx, source)? {
            return Ok(0);
        }
        let mut new = 0;
        for it in items {
            new += usize::from(put_item_in(&tx, it)?);
        }
        put_skipped_in(&tx, source, skipped)?;
        tx.commit()?;
        Ok(new)
    }

    fn keep_record_items(&self, source: &str, items: &[(String, Item)]) -> Result<usize> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if !source_kept(&tx, source)? {
            return Ok(0);
        }
        let mut new = 0;
        {
            let mut there =
                tx.prepare("SELECT 1 FROM runs WHERE id = ?1 UNION ALL SELECT 1 FROM solos WHERE id = ?1")?;
            for (record, it) in items {
                new += usize::from(there.exists(params![record])? && put_item_in(&tx, it)?);
            }
        }
        tx.commit()?;
        Ok(new)
    }

    fn skipped(&self, source: &str, since: i64, limit: usize) -> Result<Vec<Skipped>> {
        self.rows(
            "SELECT key, title, reason, at FROM steward_skips WHERE source = ?1 AND at >= ?2
             ORDER BY at DESC, key LIMIT ?3",
            params![source, since, limit as i64],
            |r| Ok(Skipped { key: r.get(0)?, title: r.get(1)?, reason: r.get(2)?, at: r.get(3)? }),
        )
    }

    fn forget_skipped(&self, source: &str, key: &str) -> Result<()> {
        let conn = self.conn();
        conn.execute("DELETE FROM steward_skips WHERE source = ?1 AND key = ?2", params![source, key])?;
        Ok(())
    }

    fn expire_skipped(&self, before: i64) -> Result<()> {
        let conn = self.conn();
        conn.execute("DELETE FROM steward_skips WHERE at < ?1", params![before])?;
        conn.execute(
            "DELETE FROM steward_skips WHERE EXISTS
               (SELECT 1 FROM steward_items i WHERE i.source = steward_skips.source AND i.key = steward_skips.key)",
            [],
        )?;
        Ok(())
    }

    fn latest_items(&self, source: &str, limit: usize) -> Result<Vec<Item>> {
        self.rows(
            &format!("{ITEM} WHERE source = ?1 ORDER BY at DESC, id LIMIT ?2"),
            params![source, limit as i64],
            item_of,
        )
    }

    fn item_keys(&self, source: &str) -> Result<std::collections::HashMap<String, i64>> {
        self.rows("SELECT key, at FROM steward_items WHERE source = ?1", params![source], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
    }

    fn drop_items_unread(
        &self,
        source: &str,
        janus: &[crate::JanusRecords],
        records: &[crate::Records],
    ) -> Result<usize> {
        let conn = self.conn();
        let kept: Vec<Place> = janus
            .iter()
            .map(|&r| Place::Janus(r))
            .chain(records.iter().map(|r| Place::Records(r.path.clone())))
            .collect();
        let mut stmt = conn.prepare("SELECT id, place_kind, place FROM steward_items WHERE source = ?1")?;
        let places: Vec<(String, Place)> =
            stmt.query_map(params![source], |r| Ok((r.get(0)?, Place::of(r, 1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut gone = 0;
        for (id, place) in places {
            if place != Place::Whole && !kept.contains(&place) {
                gone += conn.execute("DELETE FROM steward_items WHERE id = ?1", params![id])?;
            }
        }
        Ok(gone)
    }

    fn drop_items(&self, source: &str, keys: &[String]) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut gone = 0;
        for k in keys {
            gone += tx.execute("DELETE FROM steward_items WHERE source = ?1 AND key = ?2", params![source, k])?;
        }
        if gone > 0 {
            tx.execute("DELETE FROM steward_items_terms WHERE id NOT IN (SELECT id FROM steward_items)", [])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn item_counts(&self, from: i64, to: i64) -> Result<std::collections::BTreeMap<String, i64>> {
        self.rows(
            "SELECT source, COUNT(*) FROM steward_items WHERE seen_at >= ?1 AND seen_at < ?2 GROUP BY source",
            params![from, to],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    fn latest_item_at(&self, source: &str) -> Result<Option<i64>> {
        let conn = self.conn();
        Ok(conn.query_row("SELECT MAX(at) FROM steward_items WHERE source = ?1", params![source], |r| r.get(0))?)
    }

    fn item(&self, id: &str) -> Result<Option<Item>> {
        let conn = self.conn();
        Ok(conn.query_row(&format!("{ITEM} WHERE id = ?1"), params![id], item_of).optional()?)
    }

    fn items_to_look(&self, since: i64, max: usize) -> Result<Look> {
        let conn = self.conn();
        let cut: Option<i64> = conn
            .query_row(
                "SELECT seen_at FROM steward_items WHERE seen_at > ?1 ORDER BY seen_at LIMIT 1 OFFSET ?2",
                params![since, max.saturating_sub(1) as i64],
                |r| r.get(0),
            )
            .optional()?;
        let more: i64 = match cut {
            Some(cut) => {
                conn.query_row("SELECT COUNT(*) FROM steward_items WHERE seen_at > ?1", params![cut], |r| r.get(0))?
            }
            None => 0,
        };
        let until = cut.filter(|_| more > 0);
        let mut stmt = conn.prepare(&format!("{ITEM} WHERE seen_at > ?1 AND seen_at <= ?2 ORDER BY seen_at, id"))?;
        let rows = stmt.query_map(params![since, until.unwrap_or(i64::MAX)], item_of)?;
        let items: Vec<Item> = rows.collect::<rusqlite::Result<_>>()?;
        Ok(Look { items, until, more: more as usize })
    }

    fn latest_activity(&self, kind: ActivityKind) -> Result<Option<Activity>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT id, kind, data, at, undone_at FROM steward_activity WHERE kind = ?1 ORDER BY at DESC, id DESC LIMIT 1",
                params![kind.as_str()],
                activity_of,
            )
            .optional()?)
    }

    fn note_nothing(&self, nothing: ActivityData, at: i64) -> Result<()> {
        let e = Activity::new(nothing, None, at);
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM steward_activity WHERE kind = ?1", params![e.kind().as_str()])?;
        add_activity_in(&tx, &e)?;
        tx.commit()?;
        Ok(())
    }

    fn last_look(&self) -> Result<Option<i64>> {
        let conn = self.conn();
        Ok(conn.query_row(
            "SELECT max(at) FROM steward_activity WHERE kind IN (?1, ?2)",
            params![ActivityKind::Organized.as_str(), ActivityKind::NothingNew.as_str()],
            |r| r.get(0),
        )?)
    }

    fn note_tried(&self, what: Timed, t: &Try) -> Result<()> {
        let e = Activity::new(ActivityData::Tried(TriedLog { what, slot: t.slot, made_up: t.made_up }), None, t.at);
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM steward_activity WHERE kind = ?1 AND json_extract(data, '$.what') = ?2",
            params![e.kind().as_str(), what.as_str()],
        )?;
        add_activity_in(&tx, &e)?;
        tx.commit()?;
        Ok(())
    }

    fn last_tried(&self, what: Timed) -> Result<Option<Try>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT id, kind, data, at, undone_at FROM steward_activity WHERE kind = ?1 AND json_extract(data, '$.what') = ?2",
                params![ActivityKind::Tried.as_str(), what.as_str()],
                activity_of,
            )
            .optional()?;
        Ok(row.and_then(|e| match e.data {
            ActivityData::Tried(t) => Some(Try { slot: t.slot, at: e.at, made_up: t.made_up }),
            _ => None,
        }))
    }

    fn note_check(&self, source: &str, t: &Try) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let went = check_in(&tx, source)?.and_then(|c| c.went);
        put_check_in(&tx, source, &Check { tried: *t, went })?;
        tx.commit()?;
        Ok(())
    }

    fn note_check_went(&self, source: &str, at: i64) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let tried = check_in(&tx, source)?.map_or(Try { slot: at, at, made_up: false }, |c| c.tried);
        put_check_in(&tx, source, &Check { tried, went: Some(at) })?;
        tx.commit()?;
        Ok(())
    }

    fn checks(&self) -> Result<HashMap<String, Check>> {
        let rows: Vec<Activity> = self.rows(
            "SELECT id, kind, data, at, undone_at FROM steward_activity WHERE kind = ?1",
            params![ActivityKind::Checked.as_str()],
            activity_of,
        )?;
        Ok(rows.into_iter().filter_map(check_of).collect())
    }

    fn forget_checks(&self, source: Option<&str>) -> Result<()> {
        forget_checks_in(&self.conn(), source)?;
        Ok(())
    }

    fn find_items(&self, words: &str, since: Option<i64>, limit: usize) -> Result<Vec<Item>> {
        let mut conn = self.conn();
        let since = since.unwrap_or(0);
        let Some(query) = janus_base::search::fts_query(words) else {
            let sql = format!("{ITEM} WHERE at >= ?1 ORDER BY at DESC LIMIT {limit}");
            let mut stmt = conn.prepare(&sql)?;
            return Ok(stmt.query_map(params![since], item_of)?.collect::<rusqlite::Result<_>>()?);
        };
        index_items(&mut conn)?;
        let mut stmt = conn.prepare(&format!(
            "SELECT i.id, i.source, i.key, i.title, i.body, i.summary, i.at, i.link, i.place_kind, i.place
             FROM steward_items_terms t JOIN steward_items i ON i.id = t.id
             WHERE steward_items_terms MATCH ?1 AND i.at >= ?2
             ORDER BY bm25(steward_items_terms, 0, 0, {TITLE}, {HOOK}, {BODY}), i.at DESC LIMIT {limit}",
            TITLE = janus_base::search::TITLE,
            HOOK = janus_base::search::HOOK,
            BODY = janus_base::search::BODY,
        ))?;
        let rows = stmt.query_map(params![query, since], item_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn add_message(&self, m: &Message) -> Result<()> {
        add_message_in(&self.conn(), m)
    }

    fn has_message(&self, id: &str) -> Result<bool> {
        let conn = self.conn();
        Ok(conn
            .query_row("SELECT 1 FROM steward_messages WHERE id = ?1", params![id], |_| Ok(()))
            .optional()?
            .is_some())
    }

    fn add_reply(&self, said: &str, with: &[String], m: &Message) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let n = tx.execute(
            "INSERT INTO steward_messages (id, kind, text, at, via, images, looked, pages, calls)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?8, ?9, ?10 WHERE EXISTS (SELECT 1 FROM steward_messages WHERE id = ?7)",
            params![
                m.id,
                m.kind.as_str(),
                m.text,
                m.at,
                m.via.as_str(),
                stored(&m.images),
                said,
                stored(&m.looked),
                stored(&m.pages),
                stored(&m.calls)
            ],
        )?;
        for said in std::iter::once(said).chain(with.iter().map(String::as_str)) {
            tx.execute(
                // In the app the answer is there once kept; to a channel it is still to go.
                "UPDATE steward_outbox SET reply = ?1,
                     outcome = CASE WHEN outcome NOT IN (?4, ?5) THEN outcome WHEN channel = ?6 THEN ?7 ELSE ?8 END
                 WHERE message = ?2 AND kind = ?3",
                params![
                    m.id,
                    said,
                    OutboxKind::Answer.as_str(),
                    Delivery::Pending.as_str(),
                    Delivery::Again.as_str(),
                    Via::App.as_str(),
                    Delivery::Sent.as_str(),
                    Delivery::Sending.as_str()
                ],
            )?;
        }
        tx.commit()?;
        Ok(n > 0)
    }

    fn messages(&self, since: i64) -> Result<Vec<Message>> {
        self.rows(
            "SELECT id, kind, text, at, via, images, looked, pages, calls, files, forwarded, note FROM steward_messages WHERE at >= ?1 ORDER BY at, id",
            params![since],
            message_of,
        )
    }

    fn message(&self, id: &str) -> Result<Option<Message>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT id, kind, text, at, via, images, looked, pages, calls, files, forwarded, note FROM steward_messages WHERE id = ?1",
                params![id],
                message_of,
            )
            .optional()?)
    }

    fn set_message_pictures(&self, id: &str, images: &[Picture], note: &str) -> Result<Option<Message>> {
        let conn = self.conn();
        conn.execute(
            "UPDATE steward_messages SET images = ?2, note = ?3 WHERE id = ?1",
            params![id, stored(images), note],
        )?;
        drop(conn);
        self.message(id)
    }

    fn conversation(&self) -> Result<Conversation> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT since, summary, upto_at, upto_id, summarized_at FROM steward_conversation WHERE id = 1",
                [],
                |r| {
                    let summary = match (r.get::<_, Option<String>>(1)?, r.get(2)?, r.get(3)?, r.get(4)?) {
                        (Some(text), Some(upto_at), Some(upto_id), Some(at)) => {
                            Some(Summary { text, upto_at, upto_id, at })
                        }
                        _ => None,
                    };
                    Ok(Conversation { since: r.get(0)?, summary })
                },
            )
            .optional()?;
        Ok(row.unwrap_or_default())
    }

    #[cfg(test)]
    fn begin_conversation_at(&self, since: i64) {
        let conn = self.conn();
        conn.execute("UPDATE steward_conversation SET since = ?1 WHERE id = 1", params![since]).unwrap();
    }

    fn conversation_messages(&self, c: &Conversation) -> Result<Vec<Message>> {
        let conn = self.conn();
        let (upto_at, upto_id) = c.summary.as_ref().map_or((i64::MIN, ""), |s| (s.upto_at, s.upto_id.as_str()));
        let mut stmt = conn.prepare(
            "SELECT id, kind, text, at, via, images, looked, pages, calls, files, forwarded, note FROM steward_messages
             WHERE at >= ?1 AND (at, id) > (?2, ?3) ORDER BY at, id",
        )?;
        let rows = stmt.query_map(params![c.since, upto_at, upto_id], message_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn numbered_messages(&self) -> Result<Vec<(i64, Message)>> {
        let since = self.conversation()?.since;
        self.rows(
            "SELECT id, kind, text, at, via, images, looked, pages, calls, files, forwarded, note, n FROM steward_messages WHERE at >= ?1 ORDER BY n",
            params![since],
            |r| Ok((r.get(12)?, message_of(r)?)),
        )
    }

    fn keep_summary(&self, text: &str, through: Option<&str>, at: i64) -> Result<bool> {
        let conn = self.conn();
        let Some(through) = through else {
            let n = conn.execute(
                "UPDATE steward_conversation SET summary = ?1, summarized_at = ?2 WHERE id = 1 AND summary IS NOT NULL",
                params![text, at],
            )?;
            return Ok(n > 0);
        };
        let n = conn.execute(
            "INSERT INTO steward_conversation (id, since, summary, upto_at, upto_id, summarized_at)
             SELECT 1, 0, ?1, m.at, m.id, ?2 FROM steward_messages m WHERE m.id = ?3
             ON CONFLICT (id) DO UPDATE SET summary = excluded.summary, summarized_at = excluded.summarized_at,
                 upto_at = CASE WHEN upto_at IS NULL OR (excluded.upto_at, excluded.upto_id) > (upto_at, upto_id)
                                THEN excluded.upto_at ELSE upto_at END,
                 upto_id = CASE WHEN upto_at IS NULL OR (excluded.upto_at, excluded.upto_id) > (upto_at, upto_id)
                                THEN excluded.upto_id ELSE upto_id END",
            params![text, at, through],
        )?;
        Ok(n > 0)
    }

    fn brief_before(&self, at: i64) -> Result<Option<LastBrief>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT m.id, a.at FROM steward_activity a JOIN steward_messages m ON m.id = a.data ->> '$.brief'
                 WHERE a.kind = ?2 AND a.at < ?1 ORDER BY a.at DESC LIMIT 1",
                params![at, ActivityKind::Brief.as_str()],
                |r| Ok(LastBrief { id: r.get(0)?, gathered: r.get(1)? }),
            )
            .optional()?)
    }

    fn brief_log(&self, id: &str) -> Result<Option<(i64, BriefLog)>> {
        let rows: Vec<Activity> = self.rows(
            "SELECT id, kind, data, at, undone_at FROM steward_activity WHERE kind = ?1 AND data ->> '$.brief' = ?2",
            params![ActivityKind::Brief.as_str(), id],
            activity_of,
        )?;
        Ok(rows.into_iter().find_map(|e| match e.data {
            ActivityData::Brief(log) => Some((e.at, log)),
            _ => None,
        }))
    }

    fn put_brief(&self, m: &Message, log: BriefLog, gathered: i64, day: i64) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let of = "SELECT data ->> '$.brief' FROM steward_activity WHERE kind = ?1 AND at >= ?2";
        for (table, id) in [("steward_outbox", "message"), ("steward_messages", "id")] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE {id} IN ({of})"),
                params![ActivityKind::Brief.as_str(), day],
            )?;
        }
        tx.execute(
            "DELETE FROM steward_activity WHERE kind = ?1 AND at >= ?2",
            params![ActivityKind::Brief.as_str(), day],
        )?;
        add_message_in(&tx, m)?;
        add_activity_in(&tx, &Activity::new(ActivityData::Brief(log), None, gathered))?;
        tx.commit()?;
        Ok(())
    }

    fn drop_brief(&self, id: &str) -> Result<bool> {
        let n = self.conn().execute(
            "DELETE FROM steward_messages WHERE id = ?1 AND kind = ?2",
            params![id, MessageKind::Brief.as_str()],
        )?;
        self.conn().execute("DELETE FROM steward_outbox WHERE message = ?1", params![id])?;
        Ok(n > 0)
    }

    fn clear_conversation(&self) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        // The conversation begins anew: nothing before, its summary included, is given again.
        tx.execute(
            "INSERT INTO steward_conversation (id, since) VALUES (1, ?1)
             ON CONFLICT (id) DO UPDATE SET since = excluded.since, summary = NULL, upto_at = NULL,
                 upto_id = NULL, summarized_at = NULL",
            params![janus_base::util::now_ms()],
        )?;
        tx.execute("DELETE FROM steward_messages WHERE kind <> ?1", params![MessageKind::Brief.as_str()])?;
        tx.execute("DELETE FROM steward_outbox WHERE kind = ?1", params![OutboxKind::Answer.as_str()])?;
        tx.execute("DELETE FROM steward_sent_files", [])?;
        // The briefs stay, and go.
        tx.execute(
            "UPDATE steward_outbox SET outcome = ?1 WHERE kind <> ?2 AND outcome = ?3",
            params![Delivery::Expired.as_str(), OutboxKind::Brief.as_str(), Delivery::Pending.as_str()],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn briefs(&self) -> Result<Vec<Message>> {
        self.rows(
            "SELECT id, text, at FROM steward_messages WHERE kind = ?1 ORDER BY at DESC, id DESC",
            params![MessageKind::Brief.as_str()],
            |r| {
                Ok(Message {
                    id: r.get(0)?,
                    kind: MessageKind::Brief,
                    text: r.get(1)?,
                    at: r.get(2)?,
                    via: Via::App,
                    images: vec![],
                    files: vec![],
                    forwarded: None,
                    note: String::new(),
                    looked: vec![],
                    calls: vec![],
                    pages: vec![],
                })
            },
        )
    }

    fn add_activity(&self, e: &Activity) -> Result<()> {
        add_activity_in(&self.conn(), e)
    }

    fn activity_entry(&self, id: &str) -> Result<Option<Activity>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT id, kind, data, at, undone_at FROM steward_activity WHERE id = ?1",
                params![id],
                activity_of,
            )
            .optional()?)
    }

    fn claim_undo(&self, id: &str, at: i64) -> Result<bool> {
        let n = self.conn().execute(
            "UPDATE steward_activity SET undone_at = ?2 WHERE id = ?1 AND undone_at IS NULL",
            params![id, at],
        )?;
        Ok(n > 0)
    }

    fn release_undo(&self, e: &Activity) -> Result<()> {
        self.put_activity(&Activity { undone_at: None, ..e.clone() })
    }

    fn put_activity(&self, e: &Activity) -> Result<()> {
        self.conn().execute(
            "UPDATE steward_activity SET data = ?2, undone_at = ?3 WHERE id = ?1",
            params![e.id, e.stored()?, e.undone_at],
        )?;
        Ok(())
    }

    fn remove_activity(&self, id: &str) -> Result<()> {
        self.conn().execute("DELETE FROM steward_activity WHERE id = ?1", params![id])?;
        Ok(())
    }

    fn set_wiki_commit_undone(&self, sha: &str, at: i64) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let rows: Vec<Activity> = tx
            .prepare(
                "SELECT id, kind, data, at, undone_at FROM steward_activity WHERE kind = ?1 AND undone_at IS NULL",
            )?
            .query_map(params![ActivityKind::Wiki.as_str()], activity_of)?
            .collect::<rusqlite::Result<_>>()?;
        for e in rows.iter().filter(|e| matches!(&e.data, ActivityData::Wiki(w) if w.commit == sha)) {
            tx.execute("UPDATE steward_activity SET undone_at = ?2 WHERE id = ?1", params![e.id, at])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn activity(&self, limit: usize) -> Result<Vec<Activity>> {
        self.rows(
            "SELECT id, kind, data, at, undone_at FROM steward_activity WHERE kind NOT IN (?1, ?2, ?3, ?4, ?5) ORDER BY at DESC, id DESC LIMIT ?6",
            params![
                ActivityKind::Organized.as_str(),
                ActivityKind::NothingNew.as_str(),
                ActivityKind::Tried.as_str(),
                ActivityKind::Checked.as_str(),
                ActivityKind::BriefNothing.as_str(),
                limit as i64
            ],
            activity_of,
        )
    }

    fn activity_by(&self, by: &str) -> Result<Vec<Activity>> {
        self.rows(
            "SELECT id, kind, data, at, undone_at FROM steward_activity WHERE data ->> 'by' = ?1 ORDER BY at, id",
            params![by],
            activity_of,
        )
    }

    fn done_unanswered(&self, since: i64) -> Result<Vec<(String, i64)>> {
        // A routine's are under its draft, which is not the conversation's.
        self.rows(
            "SELECT data ->> 'by' AS by, max(at) AS last FROM steward_activity
             WHERE at >= ?1 AND by IS NOT NULL
                 AND NOT EXISTS (SELECT 1 FROM steward_messages WHERE id = by)
                 AND NOT EXISTS (SELECT 1 FROM steward_routine_runs WHERE id = by)
             GROUP BY by ORDER BY last",
            params![since],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    fn activity_between(&self, from: i64, to: i64) -> Result<Vec<Activity>> {
        self.rows(
            "SELECT id, kind, data, at, undone_at FROM steward_activity WHERE at >= ?1 AND at < ?2 ORDER BY at, id",
            params![from, to],
            activity_of,
        )
    }

    fn tell_upgrade(&self, what: Untold, m: &Message, to: Option<ChannelKind>) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let told = tx.execute(
            "UPDATE configs SET data = json_set(data, ?3, json('false')), updated_at = ?2
             WHERE kind = ?1 AND data ->> ?3 = 1",
            params![janus_store::ConfigKind::Steward.as_str(), m.at, what.setting()],
        )?;
        if told == 0 {
            return Ok(false);
        }
        add_message_in(&tx, m)?;
        if let Some(to) = to {
            put_outbox_in(&tx, &m.id, to, OutboxKind::Upgrade, Delivery::Pending, m.at)?;
        }
        tx.commit()?;
        Ok(true)
    }

    fn forget_steward(&self) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM configs WHERE kind IN (?1, ?2)",
            params![janus_store::ConfigKind::Steward.as_str(), janus_store::ConfigKind::StewardSource.as_str()],
        )?;
        tx.execute_batch(
            "DELETE FROM steward_items;
             DELETE FROM steward_follow_ups; DELETE FROM steward_citations; DELETE FROM steward_suggestions; DELETE FROM steward_wiki_marks; DELETE FROM steward_messages; DELETE FROM steward_activity;
             DELETE FROM steward_notification_cursors;
             DELETE FROM steward_channels; DELETE FROM steward_channel_seen; DELETE FROM steward_outbox; DELETE FROM steward_sent_files;
             DELETE FROM steward_dispatches; DELETE FROM steward_team_messages; DELETE FROM steward_skips;
             DELETE FROM steward_tidy_plans; DELETE FROM steward_troubles; DELETE FROM steward_conversation;
             DELETE FROM steward_routine_runs; DELETE FROM steward_routines;",
        )?;
        tx.commit()?;
        Ok(())
    }
}

/// Whether `source` is still a source: what a collection read is kept only then, in the same
/// transaction, so a source removed (or all the steward's data) while it was read gets nothing.
pub(crate) fn source_kept(conn: &rusqlite::Connection, source: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM configs WHERE kind = ?1 AND id = ?2",
            params![janus_store::ConfigKind::StewardSource.as_str(), source],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Bring the full-text index of the items up to date before a search: an item is indexed by
/// its id and when it last came in or changed (`seen_at`), so an index row whose item is gone or
/// has changed since is dropped, and each item without a row is indexed by its terms. Keeping the
/// index here, not where items are written, leaves the many ways items come and go (sources
/// collecting, removed, cleared) alone; what the person deleted leaves it at once (`drop_items`).
fn index_items(conn: &mut rusqlite::Connection) -> Result<()> {
    use janus_base::search::indexed;
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM steward_items_terms WHERE (id, seen) NOT IN (SELECT id, seen_at FROM steward_items)", [])?;
    let missing: Vec<(String, i64, String, String, String)> = {
        let mut stmt = tx.prepare(
            "SELECT id, seen_at, title, summary, body FROM steward_items WHERE id NOT IN (SELECT id FROM steward_items_terms)",
        )?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    for (id, seen, title, summary, body) in &missing {
        tx.execute(
            "INSERT INTO steward_items_terms (id, seen, title, summary, body) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, seen, indexed(title), indexed(summary), indexed(body)],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// One item kept on a connection or transaction already held: notifications keep their items in
/// the same transaction as their cursor. A change always moves `seen_at` on, even within the same
/// millisecond, so the full-text index (`index_items`) sees it.
pub(crate) fn put_item_in(conn: &rusqlite::Connection, it: &Item) -> Result<bool> {
    let had: Option<(String, i64, String, String)> = conn
        .query_row(
            "SELECT body, at, title, summary FROM steward_items WHERE source = ?1 AND key = ?2",
            params![it.source, it.key],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    if had.as_ref().is_some_and(|(body, at, title, summary)| {
        *body == it.body && *at == it.at && *title == it.title && *summary == it.summary
    }) {
        return Ok(false);
    }
    let (place_kind, place) = it.place.columns();
    conn.execute(
        "INSERT INTO steward_items (id, source, key, title, body, summary, at, seen_at, link, place_kind, place)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(source, key) DO UPDATE SET title = ?4, body = ?5, summary = ?6, at = ?7,
           seen_at = MAX(?8, steward_items.seen_at + 1), link = ?9, place_kind = ?10, place = ?11",
        params![
            it.id,
            it.source,
            it.key,
            it.title,
            it.body,
            it.summary,
            it.at,
            janus_base::util::now_ms(),
            it.link,
            place_kind,
            place
        ],
    )?;
    Ok(true)
}

/// Note what a source left aside, each once by its key (the latest reason), on a transaction
/// already held.
pub(crate) fn put_skipped_in(conn: &rusqlite::Connection, source: &str, rows: &[Skipped]) -> Result<()> {
    for s in rows {
        conn.execute(
            "INSERT INTO steward_skips (source, key, title, reason, at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(source, key) DO UPDATE SET title = ?3, reason = ?4, at = ?5",
            params![source, s.key, s.title, s.reason, s.at],
        )?;
    }
    Ok(())
}

/// A list of a message's (its pictures, what its run looked into, was given and called), as stored.
fn stored<T: Serialize>(list: &[T]) -> String {
    serde_json::to_string(list).unwrap_or_else(|_| "[]".into())
}

pub(crate) fn add_message_in(conn: &rusqlite::Connection, m: &Message) -> Result<()> {
    conn.execute(
        "INSERT INTO steward_messages (id, kind, text, at, via, images, looked, pages, calls, seen, files, forwarded, note)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            m.id,
            m.kind.as_str(),
            m.text,
            m.at,
            m.via.as_str(),
            stored(&m.images),
            stored(&m.looked),
            stored(&m.pages),
            stored(&m.calls),
            // A brief is new to the person until they look at it (`RoutineDb::brief_seen`).
            m.kind != MessageKind::Brief,
            stored(&m.files),
            m.forwarded,
            m.note
        ],
    )?;
    Ok(())
}

pub(crate) fn add_activity_in(conn: &rusqlite::Connection, e: &Activity) -> Result<()> {
    conn.execute(
        "INSERT INTO steward_activity (id, kind, data, at, undone_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![e.id, e.kind().as_str(), e.stored()?, e.at, e.undone_at],
    )?;
    Ok(())
}
