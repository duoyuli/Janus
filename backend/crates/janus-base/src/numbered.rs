//! A record too long to show at once, read in parts by an agent: its entries carry numbers that go
//! up, a call lists the latest that fit, those after a number (`after`), or one in full (`entry`), and
//! each part says what it leaves out and how to read on. One way for every such record, so an agent
//! that can read one can read the next: a subtask's activity (`status`), the steward's conversation.
//! What the entries are, how each is written and who may read them is the caller's.

use crate::lang::Lang;
use crate::text::clip;
use crate::tr;
use serde_json::Value;
use std::ops::Range;

/// How many characters of entries one listing holds, and how many of one entry's text are shown in
/// full: room for the longest things agents say, and still a fraction of a context.
pub const LISTED: usize = 12_000;
/// The most entries of one listing.
const ENTRIES: usize = 80;
/// The least room worth starting a long text in; with less, the listing ends before it.
const ROOM: usize = 400;

/// What is read, in the words the parts say it with, each in Chinese and English.
pub struct Record {
    /// Its name: 「过程」, "activity".
    pub what: (&'static str, &'static str),
    /// How the call asks for the latest entries again.
    pub latest: (&'static str, &'static str),
}

/// Which part of a record a call asks for; neither is the latest, `entry` goes first.
#[derive(Debug, PartialEq)]
pub struct Asked {
    pub after: Option<i64>,
    pub entry: Option<i64>,
}

/// A part of a record: what to say first, the entries shown (by place) and written, and how to
/// read on.
pub struct Part {
    pub head: String,
    pub shown: Range<usize>,
    pub blocks: Vec<String>,
    pub foot: String,
}

impl Record {
    /// What `args` asks for. Some models fill in every optional argument, `after: 0, entry: 0`: what
    /// is empty asks for nothing. `after: 0` alone reads from the start, so it counts as empty only
    /// beside another that is, or when `filled` says something else tells; no entry has number 0.
    pub fn asked(&self, args: &Value, filled: bool, l: Lang) -> Result<Asked, String> {
        let (after, entry) = (self.number(args, "after", l)?, self.number(args, "entry", l)?);
        let filled = filled || entry == Some(0);
        Ok(Asked { after: after.filter(|n| *n > 0 || !filled), entry: entry.filter(|n| *n > 0) })
    }

    /// The entry number in argument `key`, if it is there; models write one as `12`, `"12"` or `"#12"`.
    fn number(&self, args: &Value, key: &str, l: Lang) -> Result<Option<i64>, String> {
        let given = &args[key];
        let n = match given {
            Value::Null => return Ok(None),
            Value::String(s) if s.trim().is_empty() => return Ok(None),
            Value::String(s) => s.trim().trim_start_matches('#').parse().ok(),
            v => v.as_i64(),
        };
        let what = self.what.0;
        n.filter(|n| *n >= 0).map(Some).ok_or_else(|| match l {
            Lang::Zh => format!("{key} 要写{what}里的编号（整数），收到的是 {given}"),
            Lang::En => format!("{key} takes an entry's number (an integer), not {given}"),
        })
    }

    /// The latest of the entries numbered `numbers`, or those after `after` from the earliest on,
    /// each as `block` writes it given its place and the room left, until one does not fit (`None`).
    /// None when there is nothing to list.
    pub fn part(
        &self,
        numbers: &[i64],
        after: Option<i64>,
        mut block: impl FnMut(usize, usize) -> Option<String>,
        l: Lang,
    ) -> Option<Part> {
        let first = numbers.partition_point(|n| *n <= after.unwrap_or(0));
        let order: Box<dyn Iterator<Item = usize>> =
            if after.is_some() { Box::new(first..numbers.len()) } else { Box::new((first..numbers.len()).rev()) };
        let mut left = LISTED;
        let mut blocks: Vec<String> = vec![];
        for i in order.take(ENTRIES) {
            let Some(b) = block(i, left) else { break };
            left = left.saturating_sub(b.chars().count());
            blocks.push(b);
        }
        let n = blocks.len();
        let shown = if after.is_some() {
            first..first + n
        } else {
            blocks.reverse();
            numbers.len() - n..numbers.len()
        };
        let (from, to) = (*numbers.get(shown.start)?, *numbers.get(shown.end.checked_sub(1)?)?);
        let rest = numbers.len() - first - n;
        let (what, latest) = (l.pick(self.what.0, self.what.1), l.pick(self.latest.0, self.latest.1));
        let head = match (l, after, rest) {
            (Lang::Zh, None, 0) => format!("全部{what}，{n} 条："),
            (Lang::En, None, 0) => format!("The whole {what}, {n} entries:"),
            (_, None, _) => tr!(
                l,
                "最近 {n} 条{}，前面还有 {rest} 条没列出（从头看传 after: 0，或传一个更小的编号）：",
                "The latest {n} entries{}; {rest} earlier ones are not listed (after: 0 reads from the start, or give a smaller number):",
                l.pick(what, "")
            ),
            (Lang::Zh, Some(a), 0) => format!("#{a} 之后的{what}，{n} 条："),
            (Lang::En, Some(a), 0) => format!("Since #{a}, {n} entries:"),
            (Lang::Zh, Some(a), _) => format!(
                "#{a} 之后的 {n} 条{what}，后面还有 {rest} 条没列出（接着看传 after: {to}，只看最近的{latest}）："
            ),
            (Lang::En, Some(a), _) => format!(
                "{n} entries since #{a}; {rest} later ones are not listed (go on with after: {to}; for the latest, {latest}):"
            ),
        };
        let foot = tr!(
            l,
            "看某一条的全文传 entry，例如 entry: {from}；以后只看新的传 after: {to}。",
            "For one entry in full give entry, such as entry: {from}; for only what is new later, after: {to}."
        );
        Some(Part { head, shown, blocks, foot })
    }

    /// Said when nothing came after the number asked: the last entry is `n`, from `when`.
    pub fn nothing_newer(&self, n: i64, when: &str, l: Lang) -> String {
        match l {
            Lang::Zh => format!("没有更新的{}，最近一条是 #{n}（{when}）。", self.what.0),
            Lang::En => format!("Nothing newer; the latest entry is #{n} ({when})."),
        }
    }
}

/// A long text of entry `n` under its `head`, laid out by `lay`, in a listing with room for `left`
/// characters: whole, or cut at the end of the room and said so; `None` when that is too little to
/// start it in.
pub fn long(head: &str, text: &str, lay: impl Fn(&str) -> String, left: usize, n: i64, l: Lang) -> Option<String> {
    let room = left.saturating_sub(head.chars().count());
    let whole = text.chars().count();
    if whole <= room {
        return Some(format!("{head}\n{}", lay(text)));
    }
    (room >= ROOM).then(|| format!("{head}\n{}\n{}", lay(&clip(text, room)), cut(whole, n, l)))
}

/// Said under a text of entry `n` cut short in a listing, `whole` characters long.
pub fn cut(whole: usize, n: i64, l: Lang) -> String {
    tr!(l, "（共 {whole} 字，没列完，看全文传 entry: {n}）", "({whole} characters, cut here; entry: {n} has the rest)")
}

/// The text of one entry asked for by its number, laid out by `lay`: whole, or its first `LISTED`
/// characters and said so.
pub fn full(text: &str, lay: impl Fn(&str) -> String, l: Lang) -> String {
    let whole = text.chars().count();
    let mut out = lay(&clip(text, LISTED));
    if whole > LISTED {
        out.push_str(&tr!(
            l,
            "\n（共 {whole} 字，只列出前 {LISTED} 字）",
            "\n({whole} characters, only the first {LISTED} shown)"
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTIVITY: Record =
        Record { what: ("过程", "activity"), latest: ("传 activity: true", "give activity: true") };

    /// Each kind of part says in either language what it leaves out and how to read on, and the
    /// numbers need not follow one another.
    #[test]
    fn a_part_says_what_it_leaves_out() {
        let numbers = [2, 5, 9];
        let heads = |after, fits: usize, l| {
            let mut left_to = fits;
            let write = |i: usize, _| {
                left_to = left_to.checked_sub(1)?;
                Some(format!("[{i}]"))
            };
            ACTIVITY.part(&numbers, after, write, l).map(|p| (p.head, p.shown, p.blocks.concat()))
        };
        let part = |head: &str, shown, blocks: &str| Some((head.to_string(), shown, blocks.to_string()));
        let zh = Lang::Zh;
        assert_eq!(heads(None, 3, zh), part("全部过程，3 条：", 0..3, "[0][1][2]"));
        assert_eq!(
            heads(None, 2, zh),
            part("最近 2 条过程，前面还有 1 条没列出（从头看传 after: 0，或传一个更小的编号）：", 1..3, "[1][2]")
        );
        assert_eq!(heads(Some(2), 3, zh), part("#2 之后的过程，2 条：", 1..3, "[1][2]"));
        assert_eq!(
            heads(Some(0), 2, zh),
            part(
                "#0 之后的 2 条过程，后面还有 1 条没列出（接着看传 after: 5，只看最近的传 activity: true）：",
                0..2,
                "[0][1]"
            )
        );
        assert_eq!(
            heads(Some(0), 2, Lang::En).unwrap().0,
            "2 entries since #0; 1 later ones are not listed (go on with after: 5; for the latest, give activity: true):"
        );
        assert_eq!((heads(Some(9), 3, zh), heads(None, 0, zh)), (None, None));
        assert_eq!(ACTIVITY.nothing_newer(9, "3 分钟前", zh), "没有更新的过程，最近一条是 #9（3 分钟前）。");
    }

    /// A text is laid out whole, cut and said so, or not begun when little room is left.
    #[test]
    fn a_long_text_is_cut_and_says_so() {
        let lay = |t: &str| format!("> {t}");
        assert_eq!(long("#1", "好", lay, 10, 1, Lang::Zh).unwrap(), "#1\n> 好");
        let cut = long("#1", &"长".repeat(900), lay, 502, 1, Lang::Zh).unwrap();
        assert!(cut.starts_with("#1\n> 长") && cut.ends_with("（共 900 字，没列完，看全文传 entry: 1）"), "{cut}");
        assert_eq!(long("#1", &"长".repeat(900), lay, 300, 1, Lang::Zh), None);
        assert!(full(&"长".repeat(LISTED + 1), lay, Lang::Zh).ends_with("（共 12001 字，只列出前 12000 字）"));
    }
}
