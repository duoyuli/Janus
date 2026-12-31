//! What the steward passed on and told, as old data has it: whose each part of a message was, was only in
//! its words (version 172).

use anyhow::Result;
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Value, json};

/// Data version 172: a message the steward wrote for the person says so (`data.by`) and keeps what it passed
/// on apart from what its agent reads (`data.passed`), and so does the goal of a team it dispatched; what it
/// told of its work no longer sends the reader to the computer they read it on.
pub fn what_the_steward_passed_on(tx: &Transaction) -> Result<usize> {
    Ok(opened_chats(tx)? + told_sessions(tx)? + goals(tx)? + told_here(tx)?)
}

/// The first message of each chat it started, some since a team's. The person's own is one it could not send first.
fn opened_chats(tx: &Transaction) -> Result<usize> {
    let chats: Vec<(String, i64, String)> = tx
        .prepare(
            "SELECT e.record_id, e.seq, e.data FROM events e
             JOIN (SELECT id FROM solos WHERE origin = 'steward' UNION SELECT id FROM runs WHERE origin = 'steward') s
               ON s.id = e.record_id
             WHERE json_valid(e.data) AND e.seq = (
               SELECT MIN(seq) FROM events WHERE record_id = s.id AND type = 'user.message' AND actor = 'user')",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, seq, data) in chats {
        let mut data: Value = serde_json::from_str(&data)?;
        let text = data["text"].as_str().unwrap_or_default().to_string();
        let passed = dispatched(tx, &id, &text)?;
        // A follow-up's is the goal as the person sent it.
        let follow_up = || -> Result<bool> {
            let goal: Option<String> = tx
                .query_row(
                    "SELECT goal FROM steward_dispatches WHERE run_id = ?1 AND source = 'follow_up'",
                    [&id],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(goal.is_some_and(|g| !g.trim().is_empty() && text.starts_with(g.trim())))
        };
        if data["by"].is_null() && (passed.is_some() || follow_up()?) {
            data["by"] = json!("steward");
        }
        changed += keep(tx, (&id, seq), data, passed)?;
    }
    Ok(changed)
}

/// What it told a session since, in words of a fixed form.
fn told_sessions(tx: &Transaction) -> Result<usize> {
    let said: Vec<(String, i64, String)> = tx
        .prepare(
            "SELECT record_id, seq, data FROM events
             WHERE type = 'user.message' AND actor = 'user' AND json_valid(data)
               AND (json_extract(data, '$.text') LIKE '来自用户的%' OR json_extract(data, '$.text') LIKE 'From the person''s %')",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, seq, data) in said {
        let mut data: Value = serde_json::from_str(&data)?;
        let Some(passed) = data["text"].as_str().and_then(told) else { continue };
        data["by"] = json!("steward");
        changed += keep(tx, (&id, seq), data, Some(passed))?;
    }
    Ok(changed)
}

/// The goal of each team it dispatched, as it was queued.
fn goals(tx: &Transaction) -> Result<usize> {
    let queued: Vec<(String, i64, String)> = tx
        .prepare(
            "SELECT e.record_id, e.seq, e.data FROM events e JOIN runs r ON r.id = e.record_id
             WHERE r.origin = 'steward' AND e.type = 'run.queued' AND json_valid(e.data)",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, seq, data) in queued {
        let data: Value = serde_json::from_str(&data)?;
        let passed = dispatched(tx, &id, data["goal"].as_str().unwrap_or_default())?;
        changed += keep(tx, (&id, seq), data, passed)?;
    }
    Ok(changed)
}

/// Write event `(record, seq)` anew with `data` and what it passed on, unless it has that already.
fn keep(tx: &Transaction, (id, seq): (&str, i64), mut data: Value, passed: Option<(String, String)>) -> Result<usize> {
    if !data["passed"].is_null() || (passed.is_none() && data["by"] != "steward") {
        return Ok(0);
    }
    if let Some((text, words)) = passed {
        data["passed"] = json!({ "text": text });
        if !words.is_empty() {
            data["passed"]["words"] = json!(words);
        }
    }
    let now = data.to_string();
    Ok(tx.execute(
        "UPDATE events SET data = ?3 WHERE record_id = ?1 AND seq = ?2 AND data != ?3",
        params![id, seq, now],
    )?)
}

/// Where the person's own words begin in what the steward dispatched, in every wording it had.
const OWN_WORDS: [&str; 4] = [
    "\n\n用户的原话，经管家转来",
    "\n\n用户的原话，经个人助理转来",
    "\n\nThe person's own words, passed on by their steward",
    "\n\nThe person's own words, passed on by their personal assistant",
];

/// How the paragraph began that told the agent the goal was the steward's.
const ITS_NOTE: [&str; 2] = ["\n\n（以上是用户的管家写的", "\n\n(The person's steward wrote the"];

/// The goal and the person's words in `text`, which the steward dispatched as record `id`: as its dispatch
/// has them, else as they read there. None for a text of another form.
fn dispatched(tx: &Transaction, id: &str, text: &str) -> Result<Option<(String, String)>> {
    let Some(at) = OWN_WORDS.iter().filter_map(|w| text.find(w)).min() else { return Ok(None) };
    let kept: Option<(String, String)> = tx
        .query_row("SELECT goal, words FROM steward_dispatches WHERE run_id = ?1 AND source = 'message'", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?;
    if let Some((goal, words)) = kept {
        return Ok(Some((goal.trim().to_string(), words.trim().to_string())));
    }
    let goal = &text[..at];
    let goal = ITS_NOTE.iter().filter_map(|n| goal.rfind(n)).min().map_or(goal, |n| &goal[..n]);
    let quoted = text[at..].trim_start().split_once('\n').map_or("", |(_, rest)| rest);
    // What it added after them, once.
    let quoted = ["\n\n管家补充的背景", "\n\n个人助理补充的背景", "\n\nBackground the"]
        .iter()
        .filter_map(|b| quoted.find(b))
        .min()
        .map_or(quoted, |b| &quoted[..b]);
    Ok(Some((goal.trim().to_string(), unquoted(quoted).unwrap_or_default())))
}

/// What the steward told a session and the person's words, in `text` of the form it always had.
fn told(text: &str) -> Option<(String, String)> {
    let (head, words) = text.rsplit_once("\n\n用户的原话：").or_else(|| text.rsplit_once("\n\nTheir own words: "))?;
    let starts = ["来自用户的管家，转述用户", "来自用户的个人助理，转述用户"];
    let told = if starts.iter().any(|s| head.starts_with(s)) {
        head.split_once('：')?.1
    } else if head.starts_with("From the person's steward, passing on")
        || head.starts_with("From the person's personal assistant, passing on")
    {
        head.split_once(": ")?.1
    } else {
        return None;
    };
    Some((told.trim().to_string(), unquoted(words)?))
}

/// The words in `（微信，12-29 10:00）「…」`; empty for a message of only pictures.
fn unquoted(text: &str) -> Option<String> {
    let text = text.trim();
    let words = match text.starts_with('（') {
        true => text.split_once("）「")?.1.strip_suffix('」')?,
        false => text.split_once(") \"")?.1.strip_suffix('"')?,
    };
    Some(if ["[只有图片]", "[pictures only]"].contains(&words) { String::new() } else { words.trim().to_string() })
}

/// What it told of its work in the conversation, without where on this computer the rest is: the message
/// opens that page. A reply it cut says so instead.
fn told_here(tx: &Transaction) -> Result<usize> {
    let told: Vec<(i64, String)> = tx
        .prepare("SELECT n, text FROM steward_messages WHERE kind = 'team'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (n, was) in told {
        let mut lines: Vec<String> = vec![];
        for line in was.lines() {
            let is = |starts: &str, ends: &str| {
                let said = |on: &str| line.starts_with(&format!("{starts}{on}")) && line.ends_with(ends);
                [" Mac 上", "电脑上"].iter().any(|on| said(on))
            };
            let on = |starts: &str| {
                line.starts_with(starts) && ["on the Mac.", "on the computer."].iter().any(|on| line.ends_with(on))
            };
            let whole = is("全文在", "里。") || on("The whole reply is in the chat");
            let there =
                is("详情在", "页。") || is("回到", "处理。") || on("Details are on the") || on("It is dealt with");
            if whole || there {
                let cut = lines.last().is_some_and(|l| l.ends_with('…')) && was.chars().count() > 1500;
                if whole && cut {
                    lines.push(if line.starts_with("The") { "(Not all of it)" } else { "（没写全）" }.into());
                }
                continue;
            }
            lines.push(
                line.replace("在 Mac 上的对话里选", "在它的对话里选")
                    .replace("在电脑上的对话里选", "在它的对话里选")
                    .replace("pick one in the chat on the Mac", "pick one in its chat")
                    .replace("pick one in the chat on the computer", "pick one in its chat"),
            );
        }
        let now = lines.join("\n");
        if now != was {
            changed += tx.execute("UPDATE steward_messages SET text = ?2 WHERE n = ?1", params![n, now])?;
        }
    }
    Ok(changed)
}
