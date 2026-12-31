//! An HTML page as its checks read it: the start tags with their attributes, the text inside scripts and
//! styles, and what is opened and never closed. Not a browser's parser, but it ends a script, a
//! comment and an attribute where a browser does.

use std::collections::HashMap;
use std::ops::Range;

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
    pub attrs: Vec<Attr>,
    /// The line it is on, from 1.
    pub line: usize,
    /// The text inside, for the elements whose content is not HTML (`RAW`), and where in the page it is.
    pub text: String,
    pub text_at: Range<usize>,
}

/// An attribute of a start tag.
pub struct Attr {
    pub name: String,
    pub value: String,
    /// Where in the page its value is written, inside its quotes when it has any.
    pub at: Range<usize>,
    pub quoted: bool,
}

impl Tag {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.name == name).map(|a| a.value.as_str())
    }
}

/// Where in `value`, read or as it is written, the addresses are that the page loads or leads to, when it is that of
/// `attr` in a `tag`.
pub fn addresses(tag: &str, attr: &str, value: &str) -> Vec<Range<usize>> {
    match attr {
        "src" | "poster" | "href" | "xlink:href" => std::iter::once(0..value.len()).collect(),
        "data" if tag == "object" => std::iter::once(0..value.len()).collect(),
        "srcset" => candidates(value),
        _ => vec![],
    }
}

/// Where each address of a `srcset` is. One ends at a space, so it may have commas of its own (`data:`), and what is
/// said of it at the next comma.
fn candidates(set: &str) -> Vec<Range<usize>> {
    let mut all = vec![];
    let mut at = 0;
    while let Some(from) = set[at..].find(|c: char| !c.is_ascii_whitespace() && c != ',').map(|i| at + i) {
        let to = set[from..].find(|c: char| c.is_ascii_whitespace()).map_or(set.len(), |i| from + i);
        let address = set[from..to].trim_end_matches(',');
        all.push(from..from + address.len());
        at = if address.len() < to - from { to } else { set[to..].find(',').map_or(set.len(), |i| to + i) };
    }
    all
}

/// `path` with its `%20`s read.
pub fn decoded(path: &str) -> String {
    let b = path.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
        match hex.filter(|_| b[i] == b'%').and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(c) => {
                out.push(c);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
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
                tag.text_at = at..to;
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
                let (mut value, mut quoted) = (i..i, false);
                if b.get(i) == Some(&b'=') {
                    i = until(i + 1, &|c| !space(c));
                    match b.get(i) {
                        Some(&q @ (b'"' | b'\'')) => {
                            let end = until(i + 1, &|c| c == q);
                            (value, quoted) = (i + 1..end, true);
                            i = (end + 1).min(b.len());
                        }
                        _ => {
                            let end = until(i, &|c| space(c) || c == b'>');
                            value = i..end;
                            i = end;
                        }
                    }
                }
                attrs.push(Attr { name: key, value: html[value.clone()].replace("&amp;", "&"), at: value, quoted });
            }
        }
    }
    (Tag { name, attrs, line, text: String::new(), text_at: i..i }, i, closed)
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

    /// The addresses of an attribute, a `srcset`'s one by one, a picture given whole among them; and where they are
    /// written.
    #[test]
    fn addresses_are_found_where_they_are_written() {
        let html = "<img srcset='a.png 1x,b%20c.png?x=1&amp;y 2x, data:image/png;base64,QQ== 3x, d.png,\n e.png' alt=a.png><object data=f.svg></object><p data=g.svg>";
        let page = read(html);
        let of = |t: &Tag| -> Vec<String> {
            let each = |a: &Attr| -> Vec<String> {
                addresses(&t.name, &a.name, &a.value).into_iter().map(|r| a.value[r].to_string()).collect()
            };
            t.attrs.iter().flat_map(each).collect()
        };
        assert_eq!(of(&page.tags[0]), ["a.png", "b%20c.png?x=1&y", "data:image/png;base64,QQ==", "d.png", "e.png"]);
        assert_eq!((of(&page.tags[1]), of(&page.tags[2])), (vec!["f.svg".to_string()], vec![]));
        let written = |t: usize, a: usize| (&html[page.tags[t].attrs[a].at.clone()], page.tags[t].attrs[a].quoted);
        assert!(written(0, 0).0.starts_with("a.png 1x,b%20c.png?x=1&amp;y") && written(0, 0).1);
        assert_eq!((written(0, 1), written(1, 0)), (("a.png", false), ("f.svg", false)));
        assert_eq!(decoded("%E5%9B%BE%201.png%"), "图 1.png%");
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
