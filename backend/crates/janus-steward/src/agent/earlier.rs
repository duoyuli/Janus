//! What was said earlier in the conversation, word for word (`search_conversation`): the agent
//! holds a summary of the older part, and here it looks up what the summary leaves out. Only the
//! conversation since it was last cleared, and only the messages: what tools returned is not kept.
//! Each entry has its number and says who wrote it, so what Janus wrote in is never taken for the
//! person's words. A search shows what came before and after each hit: a proposal alone would
//! hide that the person turned it down a message later.
//!
//! The same tool looks into the sessions the person had with their agents (`sessions::lookup`), when
//! the call says so.

use crate::Steward;
use crate::agent::prompts;
use crate::agent::tools::{Tool, tool};
use crate::store::{Message, MessageKind, StewardDb};
use anyhow::{Result, anyhow, bail};
use janus_base::lang::Lang;
use janus_base::numbered::{self, Asked, LISTED, Record};
use janus_base::search;
use janus_base::text::{Clock, one_line};
use janus_base::tr;
use janus_model::quote::quoted;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

/// The conversation, as its parts name it.
const SAID: Record = Record { what: ("消息", "conversation"), latest: ("什么都不传", "give nothing") };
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
    let mut arguments = json!({
        "words": { "type": "string", "description": tr!(l, "要找的词或一句话", "Words or a phrase to look for") },
        "after": { "type": "integer", "minimum": 0, "description": tr!(
            l, "接着往后看：只列这个编号之后的，0 是从头看", "Read on: only the entries after this number; 0 reads from the start") },
        "entry": { "type": "integer", "minimum": 1, "description": tr!(
            l, "看这一条的全文", "One entry in full, by its number") },
    });
    if let (Some(all), Value::Object(more)) = (arguments.as_object_mut(), crate::sessions::arguments(l)) {
        all.extend(more);
    }
    tool(
        Tool::SearchConversation,
        tr!(
            l,
            "查这次对话里较早的原话（上次清空之后的；工具当时返回的内容不在里面）。传 words 按词找：给出最相关的几条和它们前后几轮，也列出别处还有哪些条提到。每条带编号（不会变，中间可能有空号）、谁说的和时间；同一件事前后说法不同，以用户后来说的为准。编号只用来接着查，不写给用户（对话里提问和审批的 #N 是另一套）。不传 words 就列最近的。用户以前和各个 Agent 的会话也用它查，传 sessions: true。",
            "Look up what was said earlier in this conversation, word for word (since it was last cleared; what tools returned is not in it). With `words`, the messages that match best, each with the turns before and after it, and where else it came up. Each entry has a number (it never changes; some may be missing), who said it and when; where the same matter was put differently, what the person said later holds. The numbers are only for looking further, never for the person (the #N of questions and approvals are others). Without `words`, the latest. It also looks up the person's earlier sessions with their coding agents: give sessions: true."
        ),
        arguments,
        &[],
    )
}

impl Steward {
    /// What `search_conversation` answers: the conversation since it was last cleared, the part
    /// folded into the summary included, without the messages still `unanswered` (the
    /// question itself would be the best match for its own words).
    // @project-doc docs/domains/20261202-steward.md#context
    pub(crate) fn search_conversation(&self, unanswered: &HashSet<String>, args: &Value, l: Lang) -> Result<String> {
        let mut said = self.k.db.numbered_messages()?;
        said.retain(|(_, m)| !unanswered.contains(&m.id));
        let page = Page { said: &said, clock: self.k.clock(), l };
        let words = args["words"].as_str().map(str::trim).filter(|w| !w.is_empty());
        // Words beside `after: 0` are looked for: a model that fills in every argument sends both.
        let Asked { after, entry } = SAID.asked(args, words.is_some(), l).map_err(|wrong| anyhow!(wrong))?;
        match (entry, after, words) {
            (Some(n), _, words) => page.entry(n, words),
            (None, None, Some(words)) => Ok(page.find(words)),
            (None, after, _) => Ok(page.list(after)),
        }
    }
}

/// The conversation as one call answers it, each message with its number: its own for good, so one
/// the agent holds from an earlier call still names the same message, whatever was left out of
/// that call or deleted since.
struct Page<'a> {
    said: &'a [(i64, Message)],
    clock: Clock,
    l: Lang,
}

impl Page<'_> {
    fn who(&self, m: &Message) -> String {
        let l = self.l;
        match m.kind {
            MessageKind::User => l.pick("用户", "The person"),
            MessageKind::Reply | MessageKind::CutOff => l.pick("管家（你）", "Steward (you)"),
            MessageKind::Brief => l.pick("管家（你）写的简报", "Steward (you), the brief"),
            MessageKind::Team => {
                l.pick("Janus 转述的任务消息，不是用户说的", "Janus passing on a run's message, not the person")
            }
            MessageKind::Routine => l.pick(
                "管家（你）按用户的交代定期写的，不是用户说的",
                "Steward (you), written as the person asked you to regularly, not the person",
            ),
            MessageKind::Due => {
                l.pick("Janus 的到期提醒，不是用户说的", "Janus's reminder of a follow-up, not the person")
            }
            MessageKind::Trouble => {
                l.pick("Janus 说自身的问题，不是用户说的", "Janus on trouble with itself, not the person")
            }
            MessageKind::Upgrade => {
                l.pick("Janus 说升级带来的变化，不是用户说的", "Janus on what an upgrade changed, not the person")
            }
        }
        .to_string()
    }

    fn at(&self, m: &Message) -> String {
        self.clock.format(m.at, "%Y-%m-%d %H:%M")
    }

    fn head(&self, i: usize) -> String {
        let (n, m) = &self.said[i];
        let (who, at) = (self.who(m), self.at(m));
        tr!(self.l, "#{n} {who}（{at}）：", "#{n} {who} ({at}): ")
    }

    /// The words of entry `i`, how many pictures came with it included.
    fn words(&self, i: usize) -> String {
        let m = &self.said[i].1;
        prompts::with_pictures(self.l, m.text.trim(), m.images.len())
    }

    fn block(&self, i: usize, text: &str) -> String {
        format!("{}\n{}", self.head(i), self.laid(i, text))
    }

    /// `text` of entry `i` under its head: a run's words quoted, as the model got them.
    fn laid(&self, i: usize, text: &str) -> String {
        match self.said[i].1.kind {
            MessageKind::Team => quoted(text),
            _ => set_in(text),
        }
    }

    fn cut(&self, i: usize, whole: usize) -> String {
        numbered::cut(whole, self.said[i].0, self.l)
    }

    /// The latest entries, or those after `after` from the earliest on: what does not fit is
    /// counted, and says how to read it.
    fn list(&self, after: Option<i64>) -> String {
        let l = self.l;
        let numbers: Vec<i64> = self.said.iter().map(|(n, _)| *n).collect();
        let Some((newest, last)) = self.said.last() else {
            return tr!(l, "对话里还没有更早的消息。", "Nothing was said earlier in this conversation.");
        };
        let block =
            |i: usize, left| numbered::long(&self.head(i), &self.words(i), |t| self.laid(i, t), left, numbers[i], l);
        let Some(part) = SAID.part(&numbers, after, block, l) else {
            return SAID.nothing_newer(*newest, &self.at(last), l);
        };
        let mut out = vec![part.head];
        out.extend(part.blocks);
        out.push(part.foot);
        out.join("\n")
    }

    /// Entry `n` in full; one longer than a listing holds from the start, or around `words`.
    fn entry(&self, n: i64, words: Option<&str>) -> Result<String> {
        let l = self.l;
        let Ok(i) = self.said.binary_search_by_key(&n, |(n, _)| *n) else {
            bail!(tr!(
                l,
                "对话里没有 #{n}。先传 words 找，或什么都不传列出最近的，看有哪些编号。",
                "The conversation has no #{n}. Search with words, or give nothing to list the latest, to see the numbers."
            ));
        };
        let text = self.words(i);
        let whole = text.chars().count();
        let Some(words) = words.filter(|_| whole > LISTED) else {
            let mut out = format!("{}\n{}", self.head(i), numbered::full(&text, |t| self.laid(i, t), l));
            if whole > LISTED {
                out.push_str(&tr!(
                    l,
                    "\n（后面的连同 entry 传 words，列出提到它的那一段）",
                    "\n(For the rest give words with entry: the part that mentions them)"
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

/// `text` with each line set in: a line of a message can then never read as another entry's head.
pub(crate) fn set_in(text: &str) -> String {
    text.lines().map(|line| format!("  {line}")).collect::<Vec<_>>().join("\n")
}

/// The part of `text` of at most `room` characters that matches `words` best, marked where it was
/// cut; the whole when it fits.
pub(crate) fn around(text: &str, words: &str, room: usize) -> String {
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
