//! An HTML page as its checks read it: the start tags with their attributes, the text inside scripts and
//! styles, and what is opened and never closed. Not a browser's parser, but it ends a script, a
//! comment and an attribute where a browser does.

use std::collections::HashMap;

/// What a page's HTML has in it, in order.
#[derive(Default)]
pub struct Page {
    pub tags: Vec<Tag>,
    /// What is opened and not closed, with the line it is opened on.
    pub unclosed: Vec<(String, usize)>,
}

/// A start tag.
pub struct Tag {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    /// The line it is on, from 1.
    pub line: usize,
    /// The text inside, for the elements whose content is not HTML (`RAW`), and the line it starts on.
    pub text: String,
}

impl Tag {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

/// Elements whose content is text up to their end tag.
const RAW: &[&str] = &["script", "style", "textarea", "title"];
/// Elements with no end tag, and those whose end tag may be left out.
const NO_END: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr",
    "html", "head", "body", "p", "li", "dt", "dd", "option", "optgroup", "thead", "tbody", "tfoot", "tr", "td", "th",
    "colgroup", "caption", "rt", "rp",
];

/// Read `html`.
pub fn read(html: &str) -> Page {
    let mut page = Page::default();
    let mut open: Vec<(String, usize)> = vec![];
    // How many of each name are open: a page may leave thousands so, and is not to look through them at every tag.
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut at = 0;
    let mut lines = Lines::of(html);
    while let Some(lt) = html[at..].find('<').map(|i| at + i) {
        let rest = &html[lt..];
        let line = lines.line(lt);
        if rest.starts_with("<!--") {
            // `<!-->` is a whole comment.
            let Some(end) = html[lt + 2..].find("-->") else {
                page.unclosed.push(("!--".into(), line));
                break;
            };
            at = lt + 2 + end + 3;
        } else if rest[1..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            let (mut tag, end, closed) = start_tag(html, lt, line);
            at = end;
            if RAW.contains(&tag.name.as_str()) {
                let close = end_of_raw(&html[at..], &tag.name);
                if close.is_none() {
                    page.unclosed.push((tag.name.clone(), line));
                }
                let to = close.map_or(html.len(), |c| at + c);
                tag.text = html[at..to].into();
                at = to;
            } else if !NO_END.contains(&tag.name.as_str()) {
                // `<path/>` ends itself in a drawing; `<div/>` in HTML does not.
                let within = |name: &str| names.get(name).is_some_and(|n| *n > 0);
                let drawn = within("svg") || within("math") || tag.name == "svg";
                if !(closed && drawn) {
                    *names.entry(tag.name.clone()).or_default() += 1;
                    open.push((tag.name.clone(), line));
                }
            }
            page.tags.push(tag);
        } else if let Some(end) = rest.strip_prefix("</") {
            let name = end.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).next().unwrap_or("");
            let name = name.to_ascii_lowercase();
            if names.get(&name).is_some_and(|n| *n > 0)
                && let Some(from) = open.iter().rposition(|(n, _)| *n == name)
            {
                for (i, one) in open.drain(from..).enumerate() {
                    names.entry(one.0.clone()).and_modify(|n| *n -= 1);
                    if i > 0 {
                        page.unclosed.push(one);
                    }
                }
            }
            at = html[lt..].find('>').map_or(html.len(), |i| lt + i + 1);
        } else {
            at = lt + 1;
        }
    }
    page.unclosed.append(&mut open);
    page.unclosed.sort_by_key(|(_, line)| *line);
    page
}

/// Counts the lines up to a place that only moves forward.
pub struct Lines<'a> {
    text: &'a str,
    at: usize,
    line: usize,
}

impl<'a> Lines<'a> {
    pub fn of(text: &'a str) -> Lines<'a> {
        Lines { text, at: 0, line: 1 }
    }

    /// The line the byte `to` is on, from 1.
    pub fn line(&mut self, to: usize) -> usize {
        self.line += self.text[self.at..to].matches('\n').count();
        self.at = to;
        self.line
    }
}

/// The start tag at `lt`, where it ends, and whether it ends with `/>`.
fn start_tag(html: &str, lt: usize, line: usize) -> (Tag, usize, bool) {
    let b = html.as_bytes();
    let mut i = lt + 1;
    let space = |c: u8| c.is_ascii_whitespace();
    let until = |mut i: usize, stop: &dyn Fn(u8) -> bool| {
        while i < b.len() && !stop(b[i]) {
            i += 1;
        }
        i
    };
    let name_end = until(i, &|c| space(c) || c == b'/' || c == b'>');
    let name = html[i..name_end].to_ascii_lowercase();
    i = name_end;
    let mut attrs = vec![];
    let mut closed = false;
    while i < b.len() {
        match b[i] {
            b'>' => {
                i += 1;
                break;
            }
            b'/' => {
                closed = b.get(i + 1) == Some(&b'>');
                i += 1;
            }
            c if space(c) => i += 1,
            _ => {
                let end = until(i + 1, &|c| space(c) || matches!(c, b'=' | b'>' | b'/'));
                let key = html[i..end].to_ascii_lowercase();
                i = until(end, &|c| !space(c));
                let mut value = "";
                if b.get(i) == Some(&b'=') {
                    i = until(i + 1, &|c| !space(c));
                    match b.get(i) {
                        Some(&q @ (b'"' | b'\'')) => {
                            let end = until(i + 1, &|c| c == q);
                            value = &html[i + 1..end];
                            i = (end + 1).min(b.len());
                        }
                        _ => {
                            let end = until(i, &|c| space(c) || c == b'>');
                            value = &html[i..end];
                            i = end;
                        }
                    }
                }
                attrs.push((key, value.replace("&amp;", "&")));
            }
        }
    }
    (Tag { name, attrs, line, text: String::new() }, i, closed)
}

/// Where the end tag of the element `name`, whose content is text, starts in `rest`.
fn end_of_raw(rest: &str, name: &str) -> Option<usize> {
    rest.match_indices("</").map(|(i, _)| i).find(|i| {
        let after = &rest.as_bytes()[i + 2..];
        after.len() >= name.len()
            && after[..name.len()].eq_ignore_ascii_case(name.as_bytes())
            && after.get(name.len()).is_none_or(|c| c.is_ascii_whitespace() || matches!(c, b'>' | b'/'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tags are read with their attributes however these are written, and a `<` in a script, an
    /// attribute or a comment starts none.
    #[test]
    fn tags_are_read_as_a_browser_reads_them() {
        let page = read(
            "<!-- <img src=no> --><IMG SRC = 'a b.png' alt=\"1 > 0\">\n<a href=x?a=1&amp;b=2 hidden>é</a><script>\nif (a<b) '<p>'</script ><p>1 < 2",
        );
        let names: Vec<_> = page.tags.iter().map(|t| (t.name.as_str(), t.line)).collect();
        assert_eq!(names, [("img", 1), ("a", 2), ("script", 2), ("p", 3)]);
        assert_eq!((page.tags[0].attr("src"), page.tags[0].attr("alt")), (Some("a b.png"), Some("1 > 0")));
        assert_eq!((page.tags[1].attr("href"), page.tags[1].attr("hidden")), (Some("x?a=1&b=2"), Some("")));
        assert_eq!(page.tags[2].text, "\nif (a<b) '<p>'");
        assert!(page.unclosed.is_empty());
    }

    /// What is never closed is named with its line; an end tag that may be left out, one drawn shape
    /// after another and an end tag too many are nothing.
    #[test]
    fn what_is_not_closed_is_found() {
        let unclosed = |html: &str| read(html).unclosed;
        assert_eq!(unclosed("<main>\n<div><p>a<ul><li>b</ul></main>"), [("div".to_string(), 2)]);
        assert_eq!(unclosed("<h1>a</h1>\n<script>let a = 1;"), [("script".to_string(), 2)]);
        assert_eq!(unclosed("<p>a\n<!-- b"), [("!--".to_string(), 2)]);
        assert_eq!(unclosed("<div/><b>x</b>"), [("div".to_string(), 1)], "HTML has no <div/>");
        let fine = "<html><body><p>a<table><tr><td>1<svg/></table><svg><g><path d=''/><circle/></g></svg></div><br/>";
        assert_eq!(unclosed(fine), []);
        for half in ["<", "<a", "<a href", "<a href=", "<a href='x", "</", "</a", "<!", "<!-", "<script", "é<é"] {
            read(half);
        }
    }
}
