//! The guide to writing a page, read a topic at a time: `start` is the guide itself, a starting page's name
//! is that page whole, and a library's name is a page that shows it at work. A page is written
//! once for both languages, each text of it as `{{中文||English}}`.

use janus_base::lang::Lang;
use janus_base::tr;

/// Something the guide has to say.
pub struct Topic {
    pub name: &'static str,
    /// Its page, the texts still in both languages; `start` has none.
    pub page: Option<&'static str>,
}

macro_rules! topics {
    ($($dir:literal: $($name:literal)*;)*) => {
        /// Every topic, the guide itself first.
        pub const TOPICS: &[Topic] = &[
            Topic { name: START, page: None },
            $($(Topic { name: $name, page: Some(include_str!(concat!("../", $dir, "/", $name, ".html"))) },)*)*
        ];
    };
}

/// The guide itself.
pub const START: &str = "start";

topics! {
    "templates": "report" "slides" "dashboard" "comparison" "diagram" "form";
    "examples": "chart" "mermaid" "marked" "katex" "react" "tailwind" "lucide" "highlight";
}

/// The line a starting page is given with, for its writer to delete once the content is real.
pub fn sample(lang: Lang) -> &'static str {
    lang.pick("示例内容全部换成真的，换完删掉这一行", "Sample content: replace all of it, then delete this line")
}

/// What the guide says of `topic`; for one it does not have, the ones it has.
pub fn read(topic: &str, lang: Lang) -> Result<String, String> {
    let topic = topic.trim();
    if topic == START {
        return Ok(lang.pick(include_str!("../guide/start.zh.md"), include_str!("../guide/start.en.md")).into());
    }
    let page = TOPICS.iter().find(|t| t.name == topic).and_then(|t| page(t, lang));
    page.ok_or_else(|| {
        let all = TOPICS.iter().map(|t| t.name).collect::<Vec<_>>().join(lang.list_sep());
        tr!(lang, "指南里没有 {topic}，有的是：{all}", "The guide has no {topic}; it has: {all}")
    })
}

/// The page of `topic` in `lang`.
pub(crate) fn page(topic: &Topic, lang: Lang) -> Option<String> {
    topic.page.map(|both| in_one_language(both, lang))
}

/// `both` with each `{{中文||English}}` in it as one of the two; other braces stay.
fn in_one_language(both: &str, lang: Lang) -> String {
    let mut out = String::with_capacity(both.len());
    let mut rest = both;
    while let Some(at) = rest.find("{{") {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        match from[2..].split_once("}}").and_then(|(inside, after)| Some((inside.split_once("||")?, after))) {
            Some(((zh, en), after)) => {
                out.push_str(lang.pick(zh, en));
                rest = after;
            }
            None => {
                out.push_str("{{");
                rest = &from[2..];
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::libs;

    /// The guide names every page there is to read and every library, and nothing in `_lib/` that is not there.
    #[test]
    fn the_guide_names_everything_there_is() {
        for lang in [Lang::Zh, Lang::En] {
            let text = read(START, lang).unwrap();
            for t in TOPICS.iter().filter(|t| t.name != START) {
                assert!(text.contains(&format!("`{}`", t.name)), "{lang:?}: {}", t.name);
            }
            for l in libs::ALL.iter().filter(|l| l.name.ends_with(".js") || l.name.ends_with(".css")) {
                assert!(text.contains(&format!("`{}`", l.name)), "{lang:?}: {}", l.name);
            }
            // The classes it names are in the stylesheet.
            let css = String::from_utf8(libs::find("page.css").unwrap().bytes().into_owned()).unwrap();
            for class in text.split('`').skip(1).step_by(2).filter_map(|c| c.strip_prefix('.')) {
                if class.starts_with('.') {
                    continue; // `../_lib/`
                }
                assert!(css.contains(&format!(".{class}")), "{lang:?}: .{class}");
            }
        }
    }

    /// Each page comes in the one language asked for, and what is not there is answered with what is.
    #[test]
    fn a_page_is_in_one_language() {
        let han = |s: &str| s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
        for t in TOPICS.iter().filter(|t| t.page.is_some()) {
            let (zh, en) = (read(t.name, Lang::Zh).unwrap(), read(t.name, Lang::En).unwrap());
            assert!(han(&zh) && !han(&en), "{}", t.name);
            assert!(!zh.contains("||\u{4e00}") && zh.starts_with("<!DOCTYPE html>"), "{}", t.name);
        }
        let refused = read("d3", Lang::En).unwrap_err();
        assert!(refused.contains("no d3") && refused.contains("report, slides"), "{refused}");
        assert_eq!(in_one_language("a {{b}} {{中||en}} {{", Lang::En), "a {{b}} en {{");
    }
}
