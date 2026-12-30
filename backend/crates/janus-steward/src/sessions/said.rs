//! What was said in one of Janus's chats or goal runs, as an agent that looks at it reads it
//! (`status`): its outline, or one entry in full with those around it. Straight from its log, so the
//! numbers mean the same the next time (`Whole`). An entry's number is written plain: `#4` is a
//! question's. What the person said stands as it was; everything else is quoted (`quoted`), so none of
//! it reads as theirs.

use super::db::{Head, New};
use super::entries::{OUTLINE, Telling, outline, told};
use super::janus::Whole;
use crate::agent::earlier::set_in;
use anyhow::{Context, Result};
use janus_agents::session_records::EntryKind;
use janus_base::lang::Lang;
use janus_base::numbered::{self, LISTED};
use janus_base::text::{Clock, clip, one_line};
use janus_base::tr;
use janus_kernel::records::RecordRow;
use janus_model::quote::{quoted, quoted_note};
use janus_store::Db;

/// How many entries before one opened, and how many after it, are listed with it, and how much of what
/// was said and of anything else each shows.
const AROUND: usize = 15;
const AROUND_SAID: usize = 400;
const AROUND_DID: usize = 200;

/// The outline of record `row`, each entry with its number; or entry `entry` in full, with those before
/// and after it, whatever they are. An error when there is no such entry.
pub(crate) fn said(db: &Db, row: &RecordRow, entry: Option<i64>, clock: &Clock, l: Lang) -> Result<String> {
    let whole = Whole::of(db, row)?;
    let telling = Telling { agent: whole.agent(), every: true, clock, l };
    let entries = whole.entries();
    let Some(n) = entry else { return Ok(outlined(&telling, entries)) };
    let at = entries.iter().position(|(h, _)| h.n == n).with_context(|| {
        tr!(
            l,
            "里面没有第 {n} 条：不写 entry 看有哪些编号",
            "There is no entry {n} in it: leave entry out to see the numbers"
        )
    })?;
    let near = |part: &[(Head, New)]| part.iter().map(|(h, new)| line(&telling, h, new)).collect::<Vec<_>>();
    let before = near(&entries[at.saturating_sub(AROUND)..at]);
    let after = near(&entries[at + 1..entries.len().min(at + 1 + AROUND)]);
    let (h, new) = &entries[at];
    let mut out = vec![opening(l)];
    if !before.is_empty() {
        out.push(tr!(l, "前面的（写更早的编号接着往前看）：", "Before it (an earlier number reads further back):"));
        out.extend(before);
    }
    out.push(tr!(l, "第 {n} 条，全文：", "Entry {n}, in full:"));
    let text = numbered::full(new.entry.text.trim(), |t| laid(h.kind, t), l);
    out.push(format!("{}\n{text}", head(&telling, h, new)));
    if !after.is_empty() {
        out.push(tr!(l, "后面的：", "After it:"));
        out.extend(after);
    }
    Ok(out.join("\n"))
}

/// The outline: the latest of it that fits, and what is left out before that.
fn outlined(telling: &Telling, entries: &[(Head, New)]) -> String {
    let l = telling.l;
    let heads: Vec<Head> = entries.iter().map(|(h, _)| h.clone()).collect();
    let all = outline(&heads);
    let mut left = LISTED;
    let mut blocks = vec![];
    for (i, passed) in all.iter().rev() {
        let (h, new) = &entries[*i];
        let text = new.entry.text.trim();
        let mut block = head(telling, h, new);
        if h.chars > OUTLINE {
            let cut = tr!(l, "（共 {} 字，全文写 entry: {}）", "({} characters; entry: {} has them all)", h.chars, h.n);
            block = format!("{block}\n{}\n{cut}", laid(h.kind, &clip(text, OUTLINE)));
        } else if !text.is_empty() {
            block = format!("{block}\n{}", laid(h.kind, text));
        }
        if let Some(between) = passed.words(l) {
            block = format!("{between}\n{block}");
        }
        let chars = block.chars().count();
        if chars > left && !blocks.is_empty() {
            break;
        }
        left = left.saturating_sub(chars);
        blocks.push(block);
    }
    if blocks.is_empty() {
        return match heads.last() {
            None => tr!(l, "对话里还没有内容。", "Nothing was said in it yet."),
            Some(h) => tr!(
                l,
                "对话里还没有人说话，只有过程：写 entry: {} 看。",
                "Nobody spoke in it yet; what it did opens with entry: {}.",
                h.n
            ),
        };
    }
    blocks.reverse();
    let (shown, more) = (blocks.len(), all.len() - blocks.len());
    let count = match more {
        0 => tr!(l, "对话骨架，{shown} 条", "The outline, {shown} entries"),
        _ => tr!(
            l,
            "对话骨架，最近 {shown} 条，更早的 {more} 条没列",
            "The outline: the latest {shown} entries; {more} earlier ones are not listed"
        ),
    };
    let how = tr!(
        l,
        "每条开头是条目编号，写 entry 展开它和前后的过程，写更早的编号往前翻：",
        "each begins with its number; entry opens one with what went on around it, and an earlier number reads further back:"
    );
    let first = tr!(l, "{count}；{how}", "{count}; {how}");
    [vec![opening(l), first], blocks].concat().join("\n")
}

/// What is said first: that it is a record, and whose the quoted lines are.
fn opening(l: Lang) -> String {
    format!("{}\n{}", told(l), quoted_note(l))
}

fn head(telling: &Telling, h: &Head, new: &New) -> String {
    format!("{} · {}", h.n, telling.who(h, &new.entry.tool)).trim_end().to_string()
}

/// `text` of an entry of `kind`: the person's own words set in, anything else quoted.
fn laid(kind: EntryKind, text: &str) -> String {
    match (kind, text.rsplit_once(" → ")) {
        // What it answers is the agent's (`question_and_answer`).
        (EntryKind::Answer, Some((asked, answer))) => format!("{}\n{}", quoted(asked), set_in(answer)),
        (EntryKind::Refusal, _) => quoted(text),
        _ if kind.of_person() => set_in(text),
        _ => quoted(text),
    }
}

/// An entry beside the one opened: as much of it as tells what it is.
fn line(telling: &Telling, h: &Head, new: &New) -> String {
    let head = head(telling, h, new);
    let text = match h.kind {
        EntryKind::Message | EntryKind::Plan => one_line(&new.entry.text, AROUND_SAID),
        k if k.of_person() => one_line(&new.entry.text, AROUND_SAID),
        _ => one_line(new.entry.line.as_deref().unwrap_or(&new.entry.text), AROUND_DID),
    };
    if text.is_empty() { head } else { format!("{head}\n{}", laid(h.kind, &text)) }
}
