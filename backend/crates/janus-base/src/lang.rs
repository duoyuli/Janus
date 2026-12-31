//! The language Janus speaks to agents in, and `tr!` that picks a text's version in it. Which
//! language that is, is the person's choice kept in `janus_kernel::prefs`; each run takes it when
//! it is created and keeps it, so a run's sessions never change language halfway.

use crate::sys::Os;
use crate::text::Piece;
use serde_json::Value;

crate::wire_enum! {
    /// A language Janus writes what it tells agents in.
    #[derive(Default)]
    pub enum Lang {
        #[default]
        Zh = "zh",
        En = "en",
    }
}

impl Lang {
    /// The text in this language, from the two versions.
    pub fn pick<'a>(self, zh: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Zh => zh,
            Lang::En => en,
        }
    }

    /// What separates the names in a list (「、」 or ", ").
    pub fn list_sep(self) -> &'static str {
        self.pick("、", ", ")
    }

    /// What separates the items of a longer list (「；」 or "; ").
    pub fn item_sep(self) -> &'static str {
        self.pick("；", "; ")
    }

    /// A run's language as its snapshot records it (`language`).
    pub fn of_snapshot(snapshot: &Value) -> Lang {
        snapshot["language"].as_str().and_then(Lang::parse).unwrap_or_default()
    }
}

/// `format!` for a Chinese text that has no other version, spaced around each value as `tr!`'s is. An
/// architecture test (`names_in_chinese_are_spaced_by_what_they_are`) keeps names out of the plain one.
#[macro_export]
macro_rules! zh {
    ($text:literal $($values:tt)*) => {
        $crate::text::zh($text, format_args!($text $($values)*))
    };
}

/// Format the text in `lang`'s version: `tr!(lang, "中文 {x}", "English {x}")`, with the same
/// arguments for both, written inline or after the two strings. The Chinese is spaced around each value
/// (`text::spaced_zh`), whatever is written beside its braces.
#[macro_export]
macro_rules! tr {
    ($lang:expr, $zh:literal, $en:literal $(,)?) => {
        match $lang {
            $crate::lang::Lang::Zh => $crate::zh!($zh),
            $crate::lang::Lang::En => format!($en),
        }
    };
    ($lang:expr, $zh:literal, $en:literal, $($arg:tt)+) => {
        match $lang {
            $crate::lang::Lang::Zh => $crate::zh!($zh, $($arg)+),
            $crate::lang::Lang::En => format!($en, $($arg)+),
        }
    };
}

/// `tr!` for a text that names the computer or a part of the system: written as a Mac has it (「这台 Mac」, "this Mac"),
/// and said on Windows as Windows does (`says`). The one-text form is for what has one language. A value goes
/// after the texts, never inside the braces: what a person named is theirs and stays as it is.
/// An architecture test (`a_macs_words_are_said_through_here`) keeps a Mac's words out of every other text.
#[macro_export]
macro_rules! here {
    ($text:literal $(,)?) => {
        $crate::lang::says($crate::sys::Os::HERE, $text)
    };
    // `$text` is Chinese or English alone: the same is said for both.
    ($text:literal, $($arg:expr),+ $(,)?) => {
        $crate::here!($crate::lang::Lang::Zh, $text, $text, $($arg),+)
    };
    ($lang:expr, $zh:literal, $en:literal $(,)?) => {
        $crate::lang::says($crate::sys::Os::HERE, $lang.pick($zh, $en))
    };
    ($lang:expr, $zh:literal, $en:literal, $($arg:expr),+ $(,)?) => {{
        // Each value is a mark until the words around it are said.
        let values = [$($arg.to_string()),+];
        let mut marks = '\u{E000}'..='\u{F8FF}';
        let text = $crate::tr!($lang, $zh, $en, $({ let _ = &$arg; marks.next().unwrap_or_default() }),+);
        $crate::lang::filled($lang, &$crate::lang::says($crate::sys::Os::HERE, &text), &values)
    }};
}

/// `text`, written as a Mac has it, as it is said on `os`.
pub fn says(os: Os, text: &str) -> String {
    match os {
        Os::Macos => text.to_string(),
        Os::Windows => on_windows(text),
    }
}

/// What Windows calls otherwise than word for word: where its settings are, and a sign-in the whole computer shares.
const WINDOWS_PHRASES: &[(&str, &str)] = &[
    ("共用本机 Google 登录", "共用这台电脑的 Google 登录"),
    ("系统设置 › 网络", " Windows 设置 › 网络和 Internet "),
    ("System Settings › Network", "Windows Settings › Network & internet"),
];

fn on_windows(text: &str) -> String {
    let mut text = text.to_string();
    for (mac, windows) in WINDOWS_PHRASES {
        text = text.replace(mac, windows);
    }
    let chinese = |c: char| matches!(c, '\u{3000}'..='\u{303f}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}');
    let in_chinese = text.chars().any(chinese);
    let mut said = String::new();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("Mac") {
        let (before, after) = (&rest[..at], &rest[at + "Mac".len()..]);
        let whole = !before.ends_with(|c: char| c.is_ascii_alphanumeric())
            && !after.starts_with(|c: char| c.is_ascii_alphanumeric());
        rest = after;
        said += before;
        if !whole {
            said += "Mac";
        } else if in_chinese {
            // 「这台 Mac 上」 has its spaces for the Latin word alone.
            if said.strip_suffix(' ').is_some_and(|s| s.ends_with(chinese)) {
                said.pop();
            }
            said += "电脑";
            rest = after.strip_prefix(' ').filter(|r| r.starts_with(chinese)).unwrap_or(after);
        } else {
            said += "computer";
        }
    }
    said + rest
}

/// `text` with its marks, the first of the private characters on, replaced by `values` in turn; a Chinese one is
/// spaced around them (`text::spaced_zh`).
pub fn filled(lang: Lang, text: &str, values: &[String]) -> String {
    let mut pieces = vec![];
    let mut rest = text;
    while let Some((at, c)) = rest.char_indices().find(|(_, c)| value_of(*c, values).is_some()) {
        pieces.push(Piece::Words(&rest[..at]));
        pieces.extend(value_of(c, values).map(Piece::Value));
        rest = &rest[at + c.len_utf8()..];
    }
    pieces.push(Piece::Words(rest));
    match lang {
        Lang::Zh => crate::text::spaced_zh(&pieces),
        Lang::En => pieces.iter().map(|(Piece::Words(p) | Piece::Value(p))| *p).collect(),
    }
}

/// The one of `values` that `c` marks.
fn value_of(c: char, values: &[String]) -> Option<&str> {
    (c as usize).checked_sub(0xE000).and_then(|i| values.get(i)).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_macs_words_are_said_as_the_system_has_them() {
        for (mac, windows) in [
            ("Wiki 只在这台 Mac 上", "Wiki 只在这台电脑上"),
            ("以这台 Mac 为准（覆盖仓库）", "以这台电脑为准（覆盖仓库）"),
            ("这台 Mac，或 Mac 从睡眠中醒来", "这台电脑，或电脑从睡眠中醒来"),
            ("This Mac's Git, on another Mac.", "This computer's Git, on another computer."),
            ("把系统设置 › 网络里的代理关掉", "把 Windows 设置 › 网络和 Internet 里的代理关掉"),
            ("Machine, Macs, macOS", "Machine, Macs, macOS"),
        ] {
            assert_eq!(says(Os::Windows, mac), windows);
            assert_eq!(says(Os::Macos, mac), mac);
        }
    }

    #[test]
    fn what_a_person_named_stays_as_it_is() {
        let text = "\u{E000} 和这台 Mac 的 \u{E001} 冲突";
        let values = ["Mac 迁移".to_string(), "Mac.md".to_string()];
        assert_eq!(filled(Lang::Zh, &says(Os::Windows, text), &values), "Mac 迁移和这台电脑的 Mac.md 冲突");
        assert!(here!("「{}」在这台 Mac 上有 {} 条", "Mac", 3).starts_with("「Mac」在这台"));
    }

    #[test]
    fn tr_picks_the_version_and_captures_names() {
        let n = 3;
        assert_eq!(tr!(Lang::Zh, "有 {n} 条", "{n} notes"), "有 3 条");
        assert_eq!(tr!(Lang::En, "有 {n} 条", "{n} notes"), "3 notes");
        assert_eq!(tr!(Lang::En, "有 {} 条", "{} notes", n + 1), "4 notes");
        assert_eq!(Lang::of_snapshot(&json!({ "language": "en" })), Lang::En);
    }
}
