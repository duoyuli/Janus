//! The steward's chat channels: WeChat, the first, was stored as if it were the only one.

use anyhow::Result;
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::json;

/// Version 178: what was kept of WeChat is kept of a channel, which each row names: the connection
/// (`steward_channels`, with the names of the bot and of the person, empty for the one there), the
/// messages seen (`steward_channel_seen`) and the outbox (`steward_outbox`, with the channel's id of a
/// message whose buttons still do something, `sent_as`). The trouble that WeChat lapsed is one of
/// a channel; the setting that sends the brief to WeChat (`briefWechat`) sends it to the channel
/// the person has things sent to (`briefPush`), which is none of their choosing yet (`pushTo`): the one
/// connected first. Run again, it changes nothing.
pub fn wechat_is_one_of_the_channels(tx: &Transaction) -> Result<usize> {
    let mut changed = 0;
    let old: Option<String> = tx
        .query_row("SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'steward_wechat'", [], |r| r.get(0))
        .optional()?;
    if old.is_some() {
        let kept = "SELECT (SELECT COUNT(*) FROM steward_wechat) + (SELECT COUNT(*) FROM steward_wechat_outbox)";
        changed += tx.query_row(kept, [], |r| r.get::<_, i64>(0))? as usize;
        tx.execute_batch(
            "CREATE TABLE steward_channels (
                 channel TEXT PRIMARY KEY, id TEXT NOT NULL, bot_id TEXT NOT NULL, bot_name TEXT NOT NULL DEFAULT '',
                 user_id TEXT NOT NULL, user_name TEXT NOT NULL DEFAULT '', base_url TEXT NOT NULL,
                 protocol TEXT NOT NULL, consented_at INTEGER NOT NULL, connected_at INTEGER NOT NULL,
                 cursor TEXT NOT NULL, last_in INTEGER, lapse TEXT, lapsed_at INTEGER);
             INSERT OR REPLACE INTO steward_channels
                 (channel, id, bot_id, user_id, base_url, protocol, consented_at, connected_at, cursor, last_in, lapse, lapsed_at)
               SELECT 'wechat', id, bot_id, user_id, base_url, protocol, consented_at, connected_at, cursor, last_in, lapse, lapsed_at
               FROM steward_wechat;
             CREATE TABLE steward_channel_seen (
                 channel TEXT NOT NULL, id TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (channel, id));
             INSERT INTO steward_channel_seen (channel, id, at) SELECT 'wechat', id, at FROM steward_wechat_seen;
             CREATE TABLE steward_outbox (
                 message TEXT PRIMARY KEY, channel TEXT NOT NULL, kind TEXT NOT NULL, reply TEXT,
                 outcome TEXT NOT NULL, at INTEGER NOT NULL, sent_as TEXT);
             INSERT INTO steward_outbox (message, channel, kind, reply, outcome, at)
               SELECT message, 'wechat', kind, reply, outcome, at FROM steward_wechat_outbox;
             DROP TABLE steward_wechat;
             DROP TABLE steward_wechat_seen;
             DROP TABLE steward_wechat_outbox;
             CREATE INDEX steward_outbox_channel ON steward_outbox (channel, kind, outcome);",
        )?;
    }
    changed +=
        tx.execute("UPDATE steward_troubles SET kind = 'channel', subject = 'wechat' WHERE kind = 'wechat'", [])?;
    changed += super::super::edit_configs(tx, "steward", |_, o| {
        let was = o.remove("briefWechat");
        if was.is_none() && o.contains_key("briefPush") && o.contains_key("pushTo") {
            return false;
        }
        o.entry("briefPush").or_insert(was.unwrap_or(json!(false)));
        o.entry("pushTo").or_insert(json!(null));
        true
    })?;
    Ok(changed)
}

/// Version 182: a message lists the files the person sent with it, and each file the steward sends them
/// is a row, with how far it got. What somebody else wrote and the person passed on, and what Janus noted
/// under a message, stand apart from the person's words.
pub const FILES_GO_THROUGH_THEM: &str = "ALTER TABLE steward_messages ADD COLUMN files TEXT NOT NULL DEFAULT '[]';
     ALTER TABLE steward_messages ADD COLUMN forwarded TEXT;
     ALTER TABLE steward_messages ADD COLUMN note TEXT NOT NULL DEFAULT '';
     ALTER TABLE steward_dispatches ADD COLUMN files TEXT NOT NULL DEFAULT '[]';
     CREATE TABLE steward_sent_files (
         id TEXT PRIMARY KEY, asked TEXT NOT NULL, channel TEXT NOT NULL, name TEXT NOT NULL, size INTEGER NOT NULL,
         path TEXT, outcome TEXT NOT NULL, at INTEGER NOT NULL);
     CREATE INDEX steward_sent_files_asked ON steward_sent_files (asked);";

/// Version 182: a message of the person's had in its words the mark of one passed on, before them, and the
/// pictures that did not come through, after them: each goes where it now stands. Run again, it changes nothing.
pub fn words_are_the_persons_own(tx: &Transaction) -> Result<usize> {
    let mut of = tx.prepare(
        "SELECT id, text FROM steward_messages WHERE kind = 'user' AND via <> 'app' AND forwarded IS NULL AND note = ''",
    )?;
    let all = of.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<(String, String)>, _>>()?;
    let mut changed = 0;
    for (id, was) in all {
        let lines: Vec<&str> = was.split('\n').collect();
        let noted =
            |l: &&&str| ["（一张图片没收下来：", "(A picture did not come through: "].iter().any(|n| l.starts_with(n));
        let (words, notes) = lines.split_at(lines.len() - lines.iter().rev().take_while(noted).count());
        let (words, note) = (words.join("\n"), notes.join("\n"));
        let passed = words.strip_prefix("[转发 / Forwarded]").map(str::trim_start);
        if passed.is_none() && note.is_empty() {
            continue;
        }
        let text = if passed.is_some() { "" } else { &words };
        changed += tx.execute(
            "UPDATE steward_messages SET text = ?2, forwarded = ?3, note = ?4 WHERE id = ?1",
            params![id, text, passed, note],
        )?;
    }
    Ok(changed)
}

/// Version 182: who connected a channel before files went through it is yet to be told (`filesUntold`);
/// who connects one from now on reads it before they do. Run again, it changes nothing.
pub fn who_is_connected_is_told_of_files(tx: &Transaction) -> Result<usize> {
    let connected: bool = tx.query_row("SELECT COUNT(*) > 0 FROM steward_channels", [], |r| r.get(0))?;
    super::super::edit_configs(tx, "steward", |_, o| {
        if o.contains_key("filesUntold") {
            return false;
        }
        o.insert("filesUntold".into(), json!(connected));
        true
    })
}
