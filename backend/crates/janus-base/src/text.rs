//! Text cut to fit where it goes: a line of a list, an event's summary, a commit in a message;
//! and durations in words. One rule everywhere: lengths are in characters, and a cut is marked
//! with `…` (a tail of output, which is the latest part, is not marked).

use crate::lang::Lang;
use crate::tr;

/// `s` trimmed, at most `n` characters of it, marked with `…` when cut.
pub fn clip(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_string();
    }
    let cut: String = s.chars().take(n).collect();
    format!("{}…", cut.trim_end())
}

/// `s` as text in HTML, an attribute's value included.
pub fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// About how many tokens a model reads `s` as, on the high side: a character of Chinese,
/// Japanese or Korean (or a full-width form) is one, other text one per 3.5 characters, as the
/// steward's sidecar counts (`tokensOf`).
pub fn tokens(s: &str) -> usize {
    let wide = |c: char| matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF);
    let (w, rest) = s.chars().fold((0usize, 0usize), |(w, r), c| if wide(c) { (w + 1, r) } else { (w, r + 1) });
    w + (rest * 2).div_ceil(7)
}

/// The opening of Markdown prose, for the summary of a long reply or result: its first paragraph
/// or list (no heading, table, code block or rule; one too short to say anything, such as a lone
/// marker, is passed over), clipped to `n` characters. `None` when that is nearly all of it, so
/// folding it to the opening would hide next to nothing.
pub fn excerpt(md: &str, n: usize) -> Option<String> {
    let mut para: Vec<&str> = vec![];
    let mut fence = false;
    for line in md.lines() {
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
        }
        let prose = !fence
            && !(t.is_empty()
                || t.starts_with("```")
                || t.starts_with("~~~")
                || t.starts_with('#')
                || t.starts_with('|')
                || t.chars().all(|c| matches!(c, '-' | '*' | '_' | ' ')));
        if prose {
            para.push(line);
        } else if !para.is_empty() {
            if para.join("\n").trim().chars().count() >= EXCERPT_LEAST {
                break;
            }
            para.clear();
        }
    }
    let first = para.join("\n");
    let first = first.trim();
    if first.chars().count() < EXCERPT_LEAST {
        return None;
    }
    let shown = first.chars().count().min(n);
    if md.trim().chars().count() <= shown + n / 4 {
        return None;
    }
    Some(clip(first, n))
}

/// The fewest characters an excerpt's paragraph has.
const EXCERPT_LEAST: usize = 16;

/// `s` on one line (every run of whitespace a single space), clipped to `n` characters.
pub fn one_line(s: &str, n: usize) -> String {
    clip(&squash(s), n)
}

/// `s` on one line, every run of whitespace a single space, nothing cut.
pub fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `s` in at most `n` characters, cut at a word (anywhere in a script without spaces) and
/// marked with `…`: for prose read by an agent, where half a word reads worse than a shorter line.
pub fn cut_at_word(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let c: String = s.chars().take(n.saturating_sub(1)).collect();
    let c = match c.rfind(' ') {
        Some(i) if i > 0 => c[..i].to_string(),
        _ => c,
    };
    format!("{}…", c.trim_end_matches([' ', ',', '，', '、']))
}

/// The end of `s`: at most its last `n` characters, as a terminal shows the latest output.
pub fn tail(s: &str, n: usize) -> String {
    let count = s.chars().count();
    if count <= n {
        return s.to_string();
    }
    s.chars().skip(count - n).collect()
}

/// The first line of a reply with any text, for a one-line summary of it; empty when it has none.
pub fn first_line(text: &str) -> String {
    clip(text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default(), 120)
}

/// What a Markdown reply says first, for a one-line summary of it: 「## 结论」 above it says nothing
/// about what came of the work, so a heading stands only when nothing else does.
pub fn opening(text: &str) -> String {
    let bold = |l: &str| l.len() > 4 && l.starts_with("**") && l.ends_with("**") && l.matches("**").count() == 2;
    let heading = |l: &str| l.starts_with('#') && l.trim_start_matches('#').starts_with(' ') || bold(l);
    let mark = |l: &str| {
        l.starts_with("```") || l.starts_with('|') || l.chars().all(|c| matches!(c, '-' | '*' | '_' | '=' | ' '))
    };
    let lines = || text.lines().map(str::trim).filter(|l| !l.is_empty() && !mark(l));
    let line = lines().find(|l| !heading(l)).or_else(|| lines().next()).unwrap_or_default();
    let item = ["- ", "* ", "> "].iter().find_map(|m| line.strip_prefix(m)).unwrap_or(line);
    first_line(&plain(item))
}

/// `s` as a sentence begins: with its first letter a capital.
pub fn capitalized(s: &str) -> String {
    let mut letters = s.chars();
    letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// `s` as it goes on in a sentence: without the capital it begins with.
pub fn uncapitalized(s: &str) -> String {
    let mut letters = s.chars();
    letters.next().map(|c| c.to_lowercase().chain(letters).collect()).unwrap_or_default()
}

/// A commit's short form, as people read it in messages.
pub fn short_sha(commit: &str) -> &str {
    commit.get(..8).unwrap_or(commit)
}

/// A rough duration in words: seconds under a minute, whole minutes after that.
pub fn span(ms: i64, lang: Lang) -> String {
    let (s, m) = (ms / 1000, ms / 60_000);
    if ms < 60_000 { tr!(lang, "{s} 秒", "{s} s") } else { tr!(lang, "{m} 分钟", "{m} min") }
}

/// A wall-clock duration to the second, as the app writes it (`L.dur`).
pub fn duration(ms: i64, lang: Lang) -> String {
    if ms < 1000 {
        return lang.pick("不到 1 秒", "under 1 sec").into();
    }
    let s = (ms + 500) / 1000;
    let (h, m, sec) = (s / 3600, s % 3600 / 60, s % 60);
    match s {
        0..60 => tr!(lang, "{s} 秒", "{s} sec"),
        60..3600 => tr!(lang, "{m} 分 {sec:02} 秒", "{m} min {sec:02} sec"),
        _ => tr!(lang, "{h} 小时 {m} 分", "{h} hr {m} min"),
    }
}

/// Now, and the time zone the person reads times in (`Kernel::clock`): what writing a moment for
/// them takes.
pub struct Clock {
    pub now: i64,
    pub zone: jiff::tz::TimeZone,
}

/// The months as English writes them short.
pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

impl Clock {
    /// A moment in the zone, and how many days it is from now's day.
    fn local(&self, ms: i64) -> Option<(jiff::ZonedDateTime, jiff::ZonedDateTime, i32)> {
        use jiff::Timestamp;
        let at = Timestamp::from_millisecond(ms).ok()?.to_zoned_datetime(self.zone.clone());
        let now = Timestamp::from_millisecond(self.now).ok()?.to_zoned_datetime(self.zone.clone());
        let days = (at.date() - now.date()).get_days();
        Some((at, now, days))
    }

    /// How many days ago a moment was, by the calendar in the zone: 0 for any time today.
    pub fn days_ago(&self, ms: i64) -> i64 {
        self.local(ms).map_or(0, |(_, _, days)| -i64::from(days))
    }

    /// A day as the person reads it: 「今天」, 「昨天」, 「明天」, else the date (with the year when
    /// it is not this year). It starts a line or is a value of its own; inside a phrase it is
    /// `day_within`.
    pub fn day(&self, ms: i64, lang: Lang) -> String {
        self.day_named(ms, lang, ["Today", "Yesterday", "Tomorrow"])
    }

    /// `day` inside a phrase: "the brief of yesterday".
    pub fn day_within(&self, ms: i64, lang: Lang) -> String {
        self.day_named(ms, lang, ["today", "yesterday", "tomorrow"])
    }

    /// The day, those next to now by their English names in `near`.
    fn day_named(&self, ms: i64, lang: Lang, near: [&'static str; 3]) -> String {
        let Some((at, now, days)) = self.local(ms) else { return String::new() };
        match days {
            0 => return lang.pick("今天", near[0]).into(),
            -1 => return lang.pick("昨天", near[1]).into(),
            1 => return lang.pick("明天", near[2]).into(),
            _ => {}
        }
        let (y, m, d) = (at.year(), at.month(), at.day());
        let mon = MONTHS[(m - 1) as usize];
        // A Chinese date is written closed up, which `tr!` would space.
        match (lang, at.year() == now.year()) {
            (Lang::Zh, true) => format!("{m}月{d}日"),
            (Lang::Zh, false) => format!("{y}年{m}月{d}日"),
            (Lang::En, true) => format!("{mon} {d}"),
            (Lang::En, false) => format!("{mon} {d}, {y}"),
        }
    }

    /// The day of the week of a moment: 「周三」, "Wed".
    pub fn weekday(&self, ms: i64, lang: Lang) -> String {
        const ZH: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
        const EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        let Some((at, _, _)) = self.local(ms) else { return String::new() };
        let i = (at.weekday().to_monday_zero_offset()) as usize;
        lang.pick(ZH[i], EN[i]).into()
    }

    /// The time of day of a moment, `HH:MM`.
    pub fn time(&self, ms: i64) -> String {
        self.format(ms, "%H:%M")
    }

    /// A moment as `strftime` writes it in the zone, e.g. `%Y-%m-%d`.
    pub fn format(&self, ms: i64, how: &str) -> String {
        jiff::Timestamp::from_millisecond(ms)
            .map(|t| t.to_zoned_datetime(self.zone.clone()).strftime(how).to_string())
            .unwrap_or_default()
    }

    /// Now for a model to read: the date and time with the offset and the zone's name, e.g.
    /// `2026-12-06 20:36 UTC+08:00 (Asia/Shanghai)`. An abbreviation would be ambiguous: `CST` is
    /// China's and the US Central's.
    pub fn now_line(&self) -> String {
        let at = self.format(self.now, "%Y-%m-%d %H:%M UTC%:z");
        match self.zone.iana_name() {
            Some(name) => format!("{at} ({name})"),
            None => at,
        }
    }

    /// A moment as the person reads it: 「今天 20:16」, 「昨天 …」, 「明天 …」, else the day (with the
    /// year when it is not this year), as the app wrote it (`L.dateTime`). It starts a line or is a
    /// value of its own ("Next: Tomorrow at 09:00"); inside a phrase it is `date_time_within`.
    pub fn date_time(&self, ms: i64, lang: Lang) -> String {
        self.with_time(ms, lang, self.day(ms, lang))
    }

    /// `date_time` inside a phrase: "wakes tomorrow at 09:00".
    pub fn date_time_within(&self, ms: i64, lang: Lang) -> String {
        self.with_time(ms, lang, self.day_within(ms, lang))
    }

    /// `day`, the day of moment `ms`, with its time.
    fn with_time(&self, ms: i64, lang: Lang, day: String) -> String {
        let Some((_, _, days)) = self.local(ms) else { return String::new() };
        let time = self.time(ms);
        match (lang, days) {
            (Lang::Zh, _) => format!("{day} {time}"),
            (_, -1..=1) => format!("{day} at {time}"),
            _ => format!("{day}, {time}"),
        }
    }

    /// A moment past or to come at the end of a row, in as little as says it: the time today,
    /// 「昨天」 or how many days ago this week, else the day. It says nothing that ages within the
    /// day (「刚刚」, 「5 分钟前」): a list is read again when something changes, not as time passes.
    pub fn brief(&self, ms: i64, lang: Lang) -> String {
        match self.days_ago(ms) {
            0 => self.time(ms),
            n @ 2..=6 => tr!(lang, "{n} 天", "{n}d"),
            n if n < 0 => self.date_time(ms, lang),
            _ => self.day(ms, lang),
        }
    }

    /// Midnight of today in the zone, and the minute of the day now.
    pub fn today(&self) -> (i64, i64) {
        let Ok(now) = jiff::Timestamp::from_millisecond(self.now) else { return (0, 0) };
        let now = now.to_zoned_datetime(self.zone.clone());
        let start = now.start_of_day().map(|d| d.timestamp().as_millisecond()).unwrap_or(0);
        (start, self.minute_of(self.now))
    }

    /// The minute of its day moment `ms` is, in the zone.
    pub(crate) fn minute_of(&self, ms: i64) -> i64 {
        let Ok(at) = jiff::Timestamp::from_millisecond(ms) else { return 0 };
        let at = at.to_zoned_datetime(self.zone.clone());
        i64::from(at.hour()) * 60 + i64::from(at.minute())
    }
}

/// A file's size in a few characters: `812 B`, `14 KB`, `3.2 MB`.
pub fn file_size(n: u64) -> String {
    match n {
        0..1024 => format!("{n} B"),
        1024..1_048_576 => format!("{} KB", n / 1024),
        _ => format!("{:.1} MB", n as f64 / 1_048_576.0),
    }
}

/// Minute `minute` of the day as a clock shows it, `HH:MM`.
pub fn hh_mm(minute: i64) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// What a typed message says: without the blank lines and spaces around it, except one space
/// kept before a leading `/`, which is how the person sends `/word` as words (`is_command`).
pub fn message(text: &str) -> String {
    let t = text.trim();
    if t.starts_with('/') && text.trim_end() != t { format!(" {t}") } else { t.to_string() }
}

/// A message that is a slash command (`/compact`, `/review main`): `/` and a name, not a path.
/// A space before the `/` makes it words (`message`).
pub fn is_command(text: &str) -> bool {
    let Some(name) = text.strip_prefix('/').and_then(|t| t.split_whitespace().next()) else {
        return false;
    };
    name.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && !name.contains('/')
}

/// A name made for a file or an id: lowercase ASCII letters, digits and single `-`, at most `max`
/// characters. None when nothing usable is left (a name in another script).
pub fn slug(raw: &str, max: usize) -> Option<String> {
    let mut out = String::new();
    for c in raw.trim().chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_matches('-').chars().take(max).collect();
    let out = out.trim_end_matches('-').to_string();
    (!out.is_empty()).then_some(out)
}

/// `1,234,567`: a count with thousands separators, as both languages write it. Every number Janus
/// writes in full comes from here.
pub fn num(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// `15.4K`, `21.4M`, `6.45B`: a count in three significant digits, for where there is little room.
pub fn compact(n: i64) -> String {
    for (size, unit) in [(1e9, "B"), (1e6, "M"), (1e3, "K")] {
        if (n.unsigned_abs() as f64) >= size {
            let v = n as f64 / size;
            let digits = if v.abs() >= 100.0 {
                0
            } else if v.abs() >= 10.0 {
                1
            } else {
                2
            };
            let mut s = format!("{v:.digits$}");
            if s.contains('.') {
                s = s.trim_end_matches('0').trim_end_matches('.').to_string();
            }
            return s + unit;
        }
    }
    num(n)
}

/// An amount as an agent reported it, to four decimals at most: `0.25`, `3`, `0.1235`.
pub fn money(v: f64) -> String {
    let r = (v * 10_000.0).round() / 10_000.0;
    if r == r.round() && r.abs() < 1e15 {
        return format!("{}", r as i64);
    }
    format!("{r:.4}").trim_end_matches('0').to_string()
}

/// Text that looks like a credential, which never goes into a project note or the steward's
/// wiki (neither keeps credentials): private keys and the token shapes of the common services.
pub fn looks_secret(text: &str) -> bool {
    const MARKS: &[&str] =
        &["-----BEGIN", "sk-ant-", "ghp_", "gho_", "ghs_", "github_pat_", "xoxb-", "xoxp-", "AKIA", "AIza"];
    MARKS.iter().any(|m| text.contains(m))
        || text
            .split(|c: char| c.is_whitespace() || "=:'\"`,;".contains(c))
            .any(|w| w.starts_with("sk-") && w.len() > 30)
}

/// A character that changes how text reads without showing itself: a bidirectional control
/// (which can make a command read in another order than it runs) or a zero-width one. An agent's
/// request to approve a command, a path or an edit that holds one is shown with it spelled out
/// (`show_hidden`).
pub(crate) fn is_hidden(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// Whether `s` holds a character `is_hidden` names.
pub fn has_hidden(s: &str) -> bool {
    s.chars().any(is_hidden)
}

/// `s` with each hidden character written out as `<U+202E>`, so it reads as what it is.
pub fn show_hidden(s: &str) -> String {
    if !has_hidden(s) {
        return s.to_string();
    }
    s.chars().map(|c| if is_hidden(c) { format!("<U+{:04X}>", c as u32) } else { c.to_string() }).collect()
}

/// `t` with its Markdown marks dropped (links to their text, `**`, backticks, heading marks), for
/// a preview cut to a length.
pub fn plain(t: &str) -> String {
    // A link `[text](target)` keeps its text: the target has no whitespace, the text no newline.
    let mut s = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let link = after.find(']').filter(|&close| close > 0 && !after[..close].contains('\n')).and_then(|close| {
            let target = after[close + 1..].strip_prefix('(')?;
            let end = target.find(')').filter(|&e| e > 0 && !target[..e].contains(char::is_whitespace))?;
            Some((close, close + 2 + end + 1))
        });
        match link {
            Some((close, len)) => {
                s.push_str(&rest[..open]);
                s.push_str(&after[..close]);
                rest = &after[len..];
            }
            None => {
                s.push_str(&rest[..=open]);
                rest = after;
            }
        }
    }
    s.push_str(rest);
    unmarked(&s)
}

/// `t` with its `**`, backticks, heading marks and code fences dropped, for where Markdown is not drawn. Links
/// keep their targets, and code stays letter for letter.
pub fn unmarked(t: &str) -> String {
    let mut fenced = false;
    let mut lines = vec![];
    for line in t.split('\n') {
        if line.trim_start().starts_with("```") && !line.trim_start().trim_start_matches('`').contains('`') {
            fenced = !fenced;
        } else if fenced {
            lines.push(line.to_string());
        } else {
            // With no space after them they are part of the words, as in `#42`.
            let said = line.trim_start_matches('#');
            let heading = said.len() < line.len() && (said.is_empty() || said.starts_with(char::is_whitespace));
            let parts: Vec<&str> = (if heading { said.trim_start() } else { line }).split('`').collect();
            // Between a pair of backticks is code; the last backtick of an odd number opens none.
            let code = |i: usize| i % 2 == 1 && i + 1 < parts.len();
            lines.push(parts.iter().enumerate().fold(String::new(), |said, (i, part)| {
                if code(i) { said + part } else { said + &part.replace("**", "") }
            }));
        }
    }
    lines.join("\n")
}

/// `parts` in one Chinese line, a space where one written in Latin letters or digits (「Claude Code」)
/// meets a Chinese one. Within a part nothing changes: it may be a name.
pub fn joined_zh(parts: &[&str]) -> String {
    let mut said = String::new();
    for part in parts {
        if apart(&said, part) {
            said.push(' ');
        }
        said.push_str(part);
    }
    said
}

/// How a list of names is read: all of them, or one of them.
#[derive(Clone, Copy)]
pub enum Joined {
    And,
    Or,
}

/// `names` for the person to read in `lang`: 「Codex、Claude Code 和 Pi」, "Codex, Claude Code or Pi".
pub fn listed(names: &[impl AsRef<str>], lang: Lang, joined: Joined) -> String {
    let (comma, last) = match (lang, joined) {
        (Lang::Zh, Joined::And) => ("、", "和"),
        (Lang::Zh, Joined::Or) => ("、", "或"),
        (Lang::En, Joined::And) => (", ", "and"),
        (Lang::En, Joined::Or) => (", ", "or"),
    };
    let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
    match names.split_last() {
        None => String::new(),
        Some((one, [])) => one.to_string(),
        Some((tail, rest)) => format!("{} {last} {tail}", rest.join(comma)),
    }
}

fn han(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

/// Whether Chinese meets a Latin letter or a digit where `b` follows `a`.
fn apart(a: &str, b: &str) -> bool {
    let (Some(a), Some(b)) = (a.chars().next_back(), b.chars().next()) else { return false };
    han(a) && b.is_ascii_alphanumeric() || a.is_ascii_alphanumeric() && han(b)
}

/// A part of a text with values in it.
pub enum Piece<'a> {
    Words(&'a str),
    Value(&'a str),
}

/// A Chinese text around its values: where one in Latin letters or digits (「Claude Code」) meets a Chinese
/// character there is a space, and none between two Chinese ones, so 「{who} 开始」 is right for any name. Only the
/// space the words have beside a value comes or goes; the value, which may be a name, a command or what someone
/// wrote, stays letter for letter. Beside a path the words keep their space too: it shows where the path ends.
pub fn spaced_zh(pieces: &[Piece<'_>]) -> String {
    let value = |at: Option<usize>| match at.and_then(|at| pieces.get(at)) {
        Some(Piece::Value(v)) if !v.contains(['/', '\\']) => *v,
        _ => "",
    };
    let mut said = String::new();
    for (i, piece) in pieces.iter().enumerate() {
        let part = match piece {
            Piece::Value(v) => v,
            // One space alone keeps two values apart.
            Piece::Words(" ") => " ",
            Piece::Words(words) => {
                let mut words = *words;
                if value(i.checked_sub(1)).ends_with(han) {
                    words = words.strip_prefix(' ').filter(|w| w.starts_with(han)).unwrap_or(words);
                }
                if value(Some(i + 1)).starts_with(han) {
                    words = words.strip_suffix(' ').filter(|w| w.ends_with(han)).unwrap_or(words);
                }
                words
            }
        };
        if apart(&said, part) {
            said.push(' ');
        }
        said.push_str(part);
    }
    said
}

/// `text`, made from the format string `template`, as `spaced_zh` sets it (`zh!`).
pub fn zh(template: &str, text: std::fmt::Arguments<'_>) -> String {
    let mut written = Written::default();
    let _ = std::fmt::Write::write_fmt(&mut written, text);
    // The compiler makes a value that is a literal part of the words: such a text stays as it is written.
    let spaced = written.pieces(&words_of(template)).map(|pieces| spaced_zh(&pieces));
    spaced.unwrap_or(written.text)
}

/// The words of a format string before, between and after its values.
fn words_of(template: &str) -> Vec<String> {
    let mut all = vec![];
    let mut words = String::new();
    let mut rest = template.chars().peekable();
    while let Some(c) = rest.next() {
        if matches!(c, '{' | '}') && rest.next_if_eq(&c).is_none() {
            rest.by_ref().find(|c| *c == '}');
            all.push(std::mem::take(&mut words));
        } else {
            words.push(c);
        }
    }
    all.push(words);
    all
}

/// A text as it is formatted: the words between two values come in one go, a value in one or more.
#[derive(Default)]
struct Written {
    text: String,
    ends: Vec<usize>,
}

impl Written {
    /// The text with its values told from `words`, which has one more than there are values.
    fn pieces(&self, words: &[String]) -> Option<Vec<Piece<'_>>> {
        let n = self.ends.len();
        let from = |i: usize| i.checked_sub(1).map_or(0, |i| self.ends[i]);
        let part = |i: usize, j: usize| &self.text[from(i)..from(j)];
        let mut pieces = vec![];
        let mut at = 0;
        for (i, w) in words.iter().enumerate() {
            let last = i + 1 == words.len();
            if i > 0 {
                let end = match (last, w.is_empty()) {
                    (true, true) => n,
                    (true, false) => n.checked_sub(1)?,
                    (false, true) => at + 1,
                    // Past the value's first part, which may read as the words after it do.
                    (false, false) => (at + 1..n).find(|&j| part(j, j + 1) == w)?,
                };
                if end < at || end > n {
                    return None;
                }
                pieces.push(Piece::Value(part(at, end)));
                at = end;
            }
            if !w.is_empty() {
                if at >= n || part(at, at + 1) != w {
                    return None;
                }
                pieces.push(Piece::Words(part(at, at + 1)));
                at += 1;
            }
        }
        (at == n).then_some(pieces)
    }
}

impl std::fmt::Write for Written {
    fn write_str(&mut self, part: &str) -> std::fmt::Result {
        self.text.push_str(part);
        self.ends.push(self.text.len());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_names_stand_apart_in_a_chinese_line() {
        assert_eq!(joined_zh(&["项目主控", "派给", "Claude Code"]), "项目主控派给 Claude Code");
        assert_eq!(joined_zh(&["Codex", "交回给", "研发A组", "："]), "Codex 交回给研发A组：");
        assert_eq!(joined_zh(&["", "派给", "求伯君"]), "派给求伯君");
    }

    /// The same as the apps set a name in a sentence of theirs (`L.text`, `L.Text`).
    #[test]
    fn a_value_in_a_chinese_text_is_spaced_by_what_it_is() {
        let id = "T1";
        let said = |who: &str| crate::zh!("和 {who} 说，{who}开始 {id}");
        let times = 3;
        assert_eq!(said("林一"), "和林一说，林一开始 T1");
        assert_eq!(said("Codex"), "和 Codex 说，Codex 开始 T1");
        assert_eq!(said("研发 A"), "和研发 A 说，研发 A 开始 T1");
        assert_eq!(said("「账本」"), "和 「账本」 说，「账本」开始 T1", "punctuation keeps what was written");
        assert_eq!(said("~/账本"), "和 ~/账本 说，~/账本开始 T1", "a path ends where its space is");
        assert_eq!(said("账本/草稿"), "和 账本/草稿 说，账本/草稿开始 T1");
        assert_eq!(crate::zh!("第{times}次，{} 件", times + 9), "第 3 次，12 件");
        assert_eq!(crate::zh!("{} {}", "审阅", "账本"), "审阅 账本", "two values set apart stay so");
        assert_eq!(crate::zh!("{}：{}\n{}", "项目主控", "Mac 上", "数据 平台"), "项目主控：Mac 上\n数据 平台");
        assert_eq!(crate::tr!(crate::lang::Lang::En, "{} 开始", "{} starts", "林一"), "林一 starts");
    }

    /// A command, a path, JSON or what someone wrote is in the text as it was, however it is written out: only the
    /// space the text has beside it may come or go.
    #[test]
    fn a_value_in_a_chinese_text_stays_letter_for_letter() {
        let json = serde_json::json!({ "说": "第1行\n中文abc\"引号\"", "n": [1, "二"] });
        let values: [&dyn std::fmt::Display; 7] =
            [&json, &"第2次 full满", &" 前后有空格 ", &"echo 你好&&ls 目录", &"/Users/a/我的 账本", &" ", &""];
        for value in values {
            let plain = value.to_string();
            for said in [
                crate::zh!("运行 {value} 之后"),
                crate::zh!("运行{value}之后"),
                crate::zh!("来自用户的管家，转述用户的话：{value}\n\n用户的原话：{value}"),
            ] {
                assert!(said.contains(&plain), "{plain:?} in {said:?}");
            }
            let quoted = crate::zh!("来自用户的管家，转述用户的话：{value}\n\n用户的原话：{value}");
            assert_eq!(quoted, format!("来自用户的管家，转述用户的话：{value}\n\n用户的原话：{value}"));
        }
        let (n, by) = (3, "林一");
        assert_eq!(crate::zh!("{{{n}}} 和 {by}"), "{3} 和林一", "braces are words");
    }

    #[test]
    fn a_reply_opens_with_what_it_says_not_with_its_heading() {
        assert_eq!(opening("## 结论\n\n表头**中文**，金额两位小数。\n\n## 验证"), "表头中文，金额两位小数。");
        assert_eq!(opening("**结论**\n---\n- 表头中文\n- 金额两位小数"), "表头中文");
        assert_eq!(opening("**改好了**：表头中文"), "改好了：表头中文");
        assert_eq!(opening("#42 修好了\n其余"), "#42 修好了", "an issue, not a heading");
        assert_eq!(opening("## 都做完了\n| 项 | 值 |"), "都做完了", "nothing else but a table");
        assert_eq!((opening(""), opening("\n---\n")), (String::new(), String::new()));
        assert_eq!(plain("## 结论\n  缩进的一行\n#42 修好了\n#"), "结论\n  缩进的一行\n#42 修好了\n");
        assert_eq!(plain("**改了** `src/**/*.rs`"), "改了 src/**/*.rs", "code stays as it is");
        // Where a link cannot be opened by its words, its target stays.
        assert_eq!(unmarked("## 好了\n见 [说明](https://a.b/c)"), "好了\n见 [说明](https://a.b/c)");
        assert_eq!(unmarked("跑：\n```sh\n# 先装\nrm **/x\n```\n**完**"), "跑：\n# 先装\nrm **/x\n完");
        assert_eq!(unmarked("一个 ` 和 **粗**"), "一个  和 粗");
    }

    #[test]
    fn tokens_count_wide_characters_one_each() {
        assert_eq!(tokens("回复先给结论"), 6);
        assert_eq!(tokens("abcdefg"), 2, "3.5 characters a token");
        assert_eq!(tokens("用 just e2e"), 1 + 3);
        assert_eq!(tokens(""), 0);
    }

    #[test]
    fn hidden_characters_are_spelled_out() {
        let tricky = "rm -rf /tmp/a\u{202E}gpj.exe\u{200B}";
        assert!(has_hidden(tricky));
        assert_eq!(show_hidden(tricky), "rm -rf /tmp/a<U+202E>gpj.exe<U+200B>");
        assert_eq!(show_hidden("bom\u{FEFF}"), "bom<U+FEFF>");
        assert_eq!(show_hidden("\u{2066}x\u{2069}"), "<U+2066>x<U+2069>");
        // Ordinary text, Chinese and emoji included, stays as it is.
        assert!(!has_hidden("cargo test · 运行测试 ✓"));
        assert_eq!(show_hidden("cargo test"), "cargo test");
    }

    #[test]
    fn credentials_are_not_kept() {
        assert!(looks_secret("gho_abcdefghijklmnopqrstuvwxyz0123456789"));
        assert!(looks_secret("token: ghp_abcdefghijklmnopqrstuvwxyz0123456789"));
        assert!(looks_secret("-----BEGIN OPENSSH PRIVATE KEY-----"));
        assert!(looks_secret("export OPENAI_API_KEY=sk-proj-abcdefghijklmnopqrstuvwxyz0123456789"));
        assert!(!looks_secret("Run `just test` before committing; sk- prefixes are API keys."));
    }

    /// Every number Janus writes: in full, in little room, and as an agent reported an amount.
    #[test]
    fn numbers_are_written_one_way() {
        assert_eq!((num(3_111_893), num(0), num(-1234)), ("3,111,893".into(), "0".into(), "-1,234".into()));
        assert_eq!(
            (compact(15_400), compact(21_400_000), compact(6_450_000_000), compact(999)),
            ("15.4K".into(), "21.4M".into(), "6.45B".into(), "999".into())
        );
        assert_eq!(
            (compact(120_000), compact(2_000_000), compact(123_456)),
            ("120K".into(), "2M".into(), "123K".into())
        );
        assert_eq!((money(0.25), money(3.0), money(0.123456)), ("0.25".into(), "3".into(), "0.1235".into()));
    }

    #[test]
    fn a_message_keeps_the_space_that_makes_a_slash_words() {
        assert_eq!(message("\n  看看 \n"), "看看");
        assert_eq!(message("\n  /review main \n"), " /review main");
        assert_eq!(message("/review"), "/review");
        assert!(message(" \n ").is_empty());
    }

    #[test]
    fn a_command_is_a_slash_and_a_name() {
        assert!(is_command("/compact"));
        assert!(!is_command(" /review main"), "a space before the / sends it as words");
        assert!(is_command("/mcp:fetch url"));
        assert!(!is_command("/Users/me/notes.md is wrong"), "a path is words");
        assert!(!is_command("/ 这里"));
        assert!(!is_command("compact /now"));
        assert!(!is_command("/1 不算"));
    }

    /// A long reply's opening is its first paragraph of prose, past headings, markers, tables and
    /// code; a reply about as short as its opening has none.
    #[test]
    fn an_excerpt_is_the_first_paragraph_of_prose() {
        let body = "目标已达成：北京文化报 **3.35 元**，明天可以小仓位试网格。";
        let long = format!(
            "GOAL_DONE\n\n## 结论\n\n{body}\n第二行。\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n{}",
            "其余".repeat(200)
        );
        assert_eq!(excerpt(&long, 200).as_deref(), Some(format!("{body}\n第二行。").as_str()));
        assert_eq!(excerpt(&long, 10).as_deref(), Some("目标已达成：北京文化…"));
        let code =
            format!("```\nlet x = 1;\n\nlet y = 2;\n```\n\n- 第一项说明了很多事情\n- 第二项\n\n{}", "尾".repeat(300));
        assert_eq!(excerpt(&code, 200).as_deref(), Some("- 第一项说明了很多事情\n- 第二项"));
        assert_eq!(excerpt(&format!("{body}\n\n补一句。"), 200), None, "nearly all of it");
        assert_eq!(excerpt("## 只有标题\n\n| a |\n|---|", 200), None);
    }

    /// A row's time says the time today and the day before that, never an age of minutes.
    #[test]
    fn a_rows_time_is_as_short_as_says_it() {
        let day = 86_400_000;
        let clock = Clock { now: 20 * day + 3_600_000, zone: jiff::tz::TimeZone::UTC };
        let said: Vec<String> =
            [1, 0, -1, -2, -6, -7].iter().map(|d| clock.brief((20 + d) * day + 60_000, Lang::Zh)).collect();
        assert_eq!(said, ["明天 00:01", "00:01", "昨天", "2 天", "6 天", "1月14日"]);
        assert_eq!(clock.brief(18 * day, Lang::En), "2d");
    }

    #[test]
    fn cuts_are_counted_in_characters_and_marked() {
        assert_eq!(clip("  短  ", 4), "短");
        assert_eq!(clip("一二三四五", 3), "一二三…");
        assert_eq!(clip("ab  cd", 3), "ab…");
        assert_eq!(one_line("a\n  b\tc", 10), "a b c");
        assert_eq!(first_line("\n\n  结论在这\n其余"), "结论在这");
        assert_eq!(first_line(""), "");
        assert_eq!(short_sha("0123456789"), "01234567");
        assert_eq!(short_sha("abc"), "abc");
        assert_eq!([capitalized("the lead"), capitalized("项目主控"), capitalized("")], ["The lead", "项目主控", ""]);
        assert_eq!(span(59_000, Lang::Zh), "59 秒");
        assert_eq!(span(120_000, Lang::Zh), "2 分钟");
        assert_eq!(span(120_000, Lang::En), "2 min");
        assert_eq!(squash(" a \n b "), "a b");
        assert_eq!(cut_at_word("one two three four", 10), "one two…");
        assert_eq!(tail("负责人回复", 2), "回复");
        assert_eq!(tail("ok", 5), "ok");
        assert_eq!(duration(192_000, Lang::Zh), "3 分 12 秒");
        assert_eq!(duration(65_000, Lang::Zh), "1 分 05 秒");
        assert_eq!(duration(44_600, Lang::Zh), "45 秒");
        let now = jiff::Timestamp::now().as_millisecond();
        let c = Clock { now, zone: jiff::tz::TimeZone::system() };
        assert!(c.date_time(now, Lang::Zh).starts_with("今天 "));
        assert!(c.date_time(now - 86_400_000, Lang::En).starts_with("Yesterday at "));
        assert!(c.date_time_within(now - 86_400_000, Lang::En).starts_with("yesterday at "));
        assert_eq!(c.day_within(now + 86_400_000, Lang::En), "tomorrow");
        let (far, next) = (now - 20 * 86_400_000, now + 86_400_000);
        assert_eq!(c.date_time_within(far, Lang::En), c.date_time(far, Lang::En), "a month keeps its capital");
        assert_eq!(c.date_time_within(next, Lang::Zh), c.date_time(next, Lang::Zh));
        // The same moment in two zones: Shanghai is eight hours ahead of UTC.
        let noon = "2026-12-02T12:00:00Z".parse::<jiff::Timestamp>().unwrap().as_millisecond();
        let utc = Clock { now: noon, zone: jiff::tz::TimeZone::UTC };
        let sh = Clock { now: noon, zone: jiff::tz::TimeZone::get("Asia/Shanghai").unwrap() };
        assert_eq!((utc.time(noon), sh.time(noon)), ("12:00".to_string(), "20:00".to_string()));
        assert_eq!(sh.today().1, 20 * 60);
        // Now for a model: the offset and the zone's name, never an abbreviation like `CST`.
        assert_eq!(sh.now_line(), "2026-12-02 20:00 UTC+08:00 (Asia/Shanghai)");
        let chicago = Clock { now: noon, zone: jiff::tz::TimeZone::get("America/Chicago").unwrap() };
        assert_eq!(chicago.now_line(), "2026-12-02 06:00 UTC-06:00 (America/Chicago)");
        assert_eq!(duration(3_840_000, Lang::Zh), "1 小时 4 分");
        assert_eq!(duration(400, Lang::Zh), "不到 1 秒");
        assert_eq!(duration(65_000, Lang::En), "1 min 05 sec");
        assert_eq!(duration(500, Lang::En), "under 1 sec");
    }
}
