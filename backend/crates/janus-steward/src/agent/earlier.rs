//! What was said earlier in the conversation, word for word (`search_conversation`): the agent
//! holds a summary of the older part, and here it looks up what the summary leaves out. Only the
//! conversation since it was last cleared, and only the messages: what tools returned is not kept.
//! Each entry has its number and says who wrote it, so what Janus wrote in is never taken for the
//! person's words. A search shows what came before and after each hit: a proposal alone would
//! hide that the person turned it down a message later.

use crate::Steward;
use crate::agent::prompts;
use crate::agent::tools::{Tool, tool};
use crate::store::{Conversation, Message, MessageKind, StewardDb};
use anyhow::{Result, bail};
use janus_base::lang::Lang;
use janus_base::search;
use janus_base::text::{Clock, clip, one_line};
use janus_base::tr;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// How many characters of entries one listing holds, and how many of one entry are shown.
const LISTED: usize = 12_000;
/// The least room worth starting a long message in; with less, the listing ends before it.
const ROOM: usize = 400;
/// How many hits a search shows with what surrounds them, and how many entries on each side:
/// three turns.
const HITS: usize = 3;
const AROUND: usize = 6;
/// How much a search shows of a hit, of an entry beside it, and of each further hit's line.
const HIT: usize = 1500;
const BESIDE: usize = 200;
const LINE: usize = 100;
/// How many further hits a search names, and the least of the best one's score that counts: any
/// two characters in common match, so the tail of a search is noise.
const MORE: usize = 10;
const MORE_SCORE: f64 = 0.35;

pub(crate) fn definition(l: Lang) -> Value {
    tool(
        Tool::SearchConversation,
        tr!(
            l,
            "查这次对话里较早的原话（上次清空之后的；工具当时返回的内容不在里面）。传 words 按词找：给出最相关的几条和它们前后几轮，也列出别处还有哪些条提到。每条带编号、谁说的和时间；同一件事前后说法不同，以用户后来说的为准。编号只用来接着查，不写给用户（对话里提问和审批的 #N 是另一套）。不传 words 就列最近的。",
            "Look up what was said earlier in this conversation, word for word (since it was last cleared; what tools returned is not in it). With `words`, the messages that match best, each with the turns before and after it, and where else it came up. Each entry has a number, who said it and when; where the same matter was put differently, what the person said later holds. The numbers are only for looking further, never for the person (the #N of questions and approvals are others). Without `words`, the latest."
        ),
        json!({
            "words": { "type": "string", "description": tr!(l, "要找的词或一句话", "Words or a phrase to look for") },
            "after": { "type": "integer", "minimum": 0, "description": tr!(
                l, "接着往后看：只列这个编号之后的，0 是从头看", "Read on: only the entries after this number; 0 reads from the start") },
            "entry": { "type": "integer", "minimum": 1, "description": tr!(
                l, "看这一条的全文", "One entry in full, by its number") },
        }),
        &[],
    )
}

/// The entry number in argument `key`, if it is there; models write one as `12`, `"12"` or `"#12"`.
fn number(args: &Value, key: &str, l: Lang) -> Result<Option<usize>> {
    let given = &args[key];
    let n = match given {
        Value::Null => return Ok(None),
        Value::String(s) => s.trim().trim_start_matches('#').parse().ok(),
        v => v.as_u64(),
    };
    match n.and_then(|n| usize::try_from(n).ok()) {
        Some(n) => Ok(Some(n)),
        None => bail!(tr!(
            l,
            "{key} 要写对话里的编号（整数），收到的是 {given}",
            "{key} takes an entry's number (an integer), not {given}"
        )),
    }
}

impl Steward {
    /// What `search_conversation` answers: the conversation since it was last cleared, the part
    /// folded into the summary included, without the messages waiting for an answer (the
    /// question itself would be the best match for its own words).
    // @project-doc docs/domains/20261202-steward.md#context
    pub(crate) fn search_conversation(&self, args: &Value, l: Lang) -> Result<String> {
        let whole = Conversation { summary: None, ..self.k.db.conversation()? };
        let mut said = self.k.db.conversation_messages(&whole)?;
        let answered = said.iter().rposition(|m| matches!(m.kind, MessageKind::Reply | MessageKind::Brief));
        let answered = answered.map_or(0, |i| i + 1);
        let mut n = 0;
        said.retain(|m| {
            n += 1;
            n <= answered || m.kind != MessageKind::User
        });
        let page = Page { said: &said, clock: self.k.clock(), l };
        let words = args["words"].as_str().map(str::trim).filter(|w| !w.is_empty());
        let (after, entry) = (number(args, "after", l)?, number(args, "entry", l)?);
        match (entry, after, words) {
            (Some(n), _, words) => page.entry(n, words),
            (None, None, Some(words)) => Ok(page.find(words)),
            (None, after, _) => Ok(page.list(after)),
        }
    }
}

/// The conversation as one call answers it; an entry's number is its place in it, from 1.
struct Page<'a> {
    said: &'a [Message],
    clock: Clock,
    l: Lang,
}

impl Page<'_> {
    fn who(&self, m: &Message) -> String {
        let l = self.l;
        match m.kind {
            MessageKind::User => l.pick("用户", "The person"),
            MessageKind::Reply => l.pick("管家（你）", "Steward (you)"),
            MessageKind::Brief => l.pick("管家（你）写的简报", "Steward (you), the brief"),
            MessageKind::Team => {
                l.pick("Janus 转述的任务消息，不是用户说的", "Janus passing on a run's message, not the person")
            }
            MessageKind::Due => {
                l.pick("Janus 的到期提醒，不是用户说的", "Janus's reminder of a follow-up, not the person")
            }
        }
        .to_string()
    }

    fn head(&self, i: usize) -> String {
        let m = &self.said[i];
        let (n, who, at) = (i + 1, self.who(m), self.clock.format(m.at, "%Y-%m-%d %H:%M"));
        tr!(self.l, "#{n} {who}（{at}）：", "#{n} {who} ({at}): ")
    }

    /// The words of entry `i`, how many pictures came with it included.
    fn words(&self, i: usize) -> String {
        let m = &self.said[i];
        prompts::with_pictures(self.l, m.text.trim(), m.images.len())
    }

    /// Entry `i` with `text` under its head, each line set in: a line of a message can then never
    /// read as another entry's head.
    fn block(&self, i: usize, text: &str) -> String {
        let text = text.lines().map(|line| format!("  {line}")).collect::<Vec<_>>().join("\n");
        format!("{}\n{text}", self.head(i))
    }

    fn cut(&self, i: usize, whole: usize) -> String {
        let n = i + 1;
        tr!(
            self.l,
            "（共 {whole} 字，没列完，看全文传 entry: {n}）",
            "({whole} characters, cut here; entry: {n} has the rest)"
        )
    }

    /// The latest entries, or those after `after` from the earliest on: what does not fit is
    /// counted, and says how to read it.
    fn list(&self, after: Option<usize>) -> String {
        let l = self.l;
        let all = self.said.len();
        if all == 0 {
            return tr!(l, "对话里还没有更早的消息。", "Nothing was said earlier in this conversation.");
        }
        let first = after.unwrap_or(0).min(all);
        if first == all {
            return tr!(l, "没有更新的消息，最近一条是 #{all}。", "Nothing newer; the latest entry is #{all}.");
        }
        let order: Box<dyn Iterator<Item = usize>> =
            if after.is_some() { Box::new(first..all) } else { Box::new((0..all).rev()) };
        let mut left = LISTED;
        let mut shown: Vec<(usize, String)> = vec![];
        for i in order {
            let text = self.words(i);
            let whole = text.chars().count();
            let room = left.saturating_sub(self.head(i).chars().count());
            let block = if whole <= room {
                self.block(i, &text)
            } else if room < ROOM {
                break;
            } else {
                format!("{}\n{}", self.block(i, &clip(&text, room)), self.cut(i, whole))
            };
            left = left.saturating_sub(block.chars().count());
            shown.push((i, block));
        }
        shown.sort_by_key(|(i, _)| *i);
        let n = shown.len();
        let (from, to, rest) = (shown[0].0 + 1, shown[n - 1].0 + 1, all - first - n);
        let mut out = vec![match (after, rest) {
            (None, 0) => tr!(l, "整段对话，{n} 条：", "The whole conversation, {n} entries:"),
            (None, _) => tr!(
                l,
                "最近 {n} 条，前面还有 {rest} 条没列出（从头看传 after: 0，按词找传 words）：",
                "The latest {n} entries; {rest} earlier ones are not listed (after: 0 reads from the start; words searches them):"
            ),
            (Some(a), 0) => tr!(l, "#{a} 之后的 {n} 条：", "Since #{a}, {n} entries:"),
            (Some(a), _) => tr!(
                l,
                "#{a} 之后的 {n} 条，后面还有 {rest} 条没列出（接着看传 after: {to}）：",
                "{n} entries since #{a}; {rest} later ones are not listed (go on with after: {to}):"
            ),
        }];
        out.extend(shown.into_iter().map(|(_, block)| block));
        out.push(tr!(
            l,
            "看某一条的全文传 entry，例如 entry: {from}。",
            "For one entry in full give entry, such as entry: {from}."
        ));
        out.join("\n")
    }

    /// Entry `n` in full; one longer than a listing holds from the start, or around `words`.
    fn entry(&self, n: usize, words: Option<&str>) -> Result<String> {
        let l = self.l;
        let Some(i) = n.checked_sub(1).filter(|i| *i < self.said.len()) else {
            bail!(tr!(
                l,
                "对话里没有 #{n}。先传 words 找，或什么都不传列出最近的，看有哪些编号。",
                "The conversation has no #{n}. Search with words, or give nothing to list the latest, to see the numbers."
            ));
        };
        let text = self.words(i);
        let whole = text.chars().count();
        let Some(words) = words.filter(|_| whole > LISTED) else {
            let mut out = self.block(i, &clip(&text, LISTED));
            if whole > LISTED {
                out.push_str(&tr!(
                    l,
                    "\n（共 {whole} 字，只列出前 {LISTED} 字；后面的连同 entry 传 words，列出提到它的那一段）",
                    "\n({whole} characters, only the first {LISTED} shown; for the rest give words with entry: the part that mentions them)"
                ));
            }
            return Ok(out);
        };
        Ok(format!(
            "{}\n{}",
            self.block(i, &around(&text, words, LISTED)),
            tr!(
                l,
                "（共 {whole} 字，列出的是和 words 最相关的一段）",
                "({whole} characters; this is the part that matches words best)"
            )
        ))
    }

    /// The entries that match `words` best, each with those before and after it, and where else
    /// they came up, oldest first.
    fn find(&self, words: &str) -> String {
        let l = self.l;
        let texts: Vec<String> = (0..self.said.len()).map(|i| self.words(i)).collect();
        let docs: Vec<Vec<(f64, &str)>> = texts.iter().map(|t| vec![(search::BODY, t.as_str())]).collect();
        let found = search::rank(words, &docs);
        let Some(&(_, best)) = found.first() else {
            return tr!(
                l,
                "这次对话里没有提到「{words}」的消息。换个说法再找，或传 after: 0 从头看。",
                "Nothing in this conversation mentions \"{words}\". Try other words, or after: 0 to read from the start."
            );
        };
        let hits: BTreeSet<usize> = found.iter().take(HITS).map(|(i, _)| *i).collect();
        let shown: BTreeSet<usize> =
            hits.iter().flat_map(|i| i.saturating_sub(AROUND)..(i + AROUND + 1).min(texts.len())).collect();
        let mut out = vec![tr!(
            l,
            "最相关的 {} 条（标着 ★）和它们前后的消息，从早到晚：",
            "The {} that match best (marked ★), with what came before and after, oldest first:",
            hits.len()
        )];
        let mut last = None;
        for &i in &shown {
            if last.is_some_and(|last| last + 1 < i) {
                out.push("……".into());
            }
            last = Some(i);
            let whole = texts[i].chars().count();
            if !hits.contains(&i) {
                out.push(self.block(i, &one_line(&texts[i], BESIDE)));
                continue;
            }
            out.push(format!("★ {}", self.block(i, &around(&texts[i], words, HIT))));
            if whole > HIT {
                out.push(self.cut(i, whole));
            }
        }
        let others = || found.iter().skip(HITS).filter(|(i, score)| *score >= best * MORE_SCORE && !shown.contains(i));
        let mut more: Vec<usize> = others().take(MORE).map(|(i, _)| *i).collect();
        more.sort_unstable();
        if !more.is_empty() {
            let rest = others().count() - more.len();
            out.push(match rest {
                0 => tr!(l, "别处也提到：", "Also mentioned in:"),
                _ => tr!(
                    l,
                    "别处也提到（还有 {rest} 条相关较弱的没列，换更具体的词再找）：",
                    "Also mentioned in ({rest} weaker matches are not listed; search with more specific words):"
                ),
            });
            out.extend(more.into_iter().map(|i| {
                let line = one_line(&around(&texts[i], words, LINE), LINE + 2);
                format!("{}{line}", self.head(i))
            }));
        }
        out.push(tr!(
            l,
            "看某一条的全文传 entry，从某一条往后看传 after。",
            "For one entry in full give entry; to read on from one, after."
        ));
        out.join("\n")
    }
}

/// The part of `text` of at most `room` characters that matches `words` best, marked where it was
/// cut; the whole when it fits.
fn around(text: &str, words: &str, room: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= room {
        return text.to_string();
    }
    let step = (room / 2).max(1);
    let last = chars.len() - room;
    let starts: Vec<usize> = (0..last).step_by(step).chain([last]).collect();
    let parts: Vec<String> = starts.iter().map(|&s| chars[s..s + room].iter().collect()).collect();
    let docs: Vec<Vec<(f64, &str)>> = parts.iter().map(|p| vec![(search::BODY, p.as_str())]).collect();
    let best = search::rank(words, &docs).first().map_or(0, |(i, _)| *i);
    let (before, after) = (if best == 0 { "" } else { "…" }, if best + 1 == starts.len() { "" } else { "…" });
    format!("{before}{}{after}", parts[best])
}
