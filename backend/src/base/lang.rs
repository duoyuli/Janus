//! The language Janus speaks to agents in, and `tr!` that picks a text's version in it. Which
//! language that is, is the person's choice kept in `prefs`; each run takes it when it is created
//! and keeps it, so a run's sessions never change language halfway.

use serde_json::Value;

crate::base::wire::wire_enum! {
    /// A language Janus writes what it tells agents in.
    // @project-doc docs/domains/20261031-goal_mode.md#prompt_language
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

/// Format the text in `lang`'s version: `tr!(lang, "中文 {x}", "English {x}")`, with the same
/// arguments for both, written inline or after the two strings.
macro_rules! tr {
    ($lang:expr, $zh:literal, $en:literal $(,)?) => {
        match $lang {
            $crate::base::lang::Lang::Zh => format!($zh),
            $crate::base::lang::Lang::En => format!($en),
        }
    };
    ($lang:expr, $zh:literal, $en:literal, $($arg:tt)+) => {
        match $lang {
            $crate::base::lang::Lang::Zh => format!($zh, $($arg)+),
            $crate::base::lang::Lang::En => format!($en, $($arg)+),
        }
    };
}
pub(crate) use tr;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tr_picks_the_version_and_captures_names() {
        let n = 3;
        assert_eq!(tr!(Lang::Zh, "有 {n} 条", "{n} notes"), "有 3 条");
        assert_eq!(tr!(Lang::En, "有 {n} 条", "{n} notes"), "3 notes");
        assert_eq!(tr!(Lang::En, "有 {} 条", "{} notes", n + 1), "4 notes");
        assert_eq!(Lang::of_snapshot(&json!({ "language": "en" })), Lang::En);
    }
}
