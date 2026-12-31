//! What is wrong with a finished page that reading it shows: what an agent would only find out by opening
//! it. A page with something wrong is still a page; what publishes it says what was found, for the
//! agent to put right.

use crate::html::{self, Lines, Tag};
use crate::{guide, libs};
use janus_base::lang::Lang;
use janus_base::tr;
use std::collections::HashSet;

/// The page itself.
const ENTRY: &str = "index.html";
/// The most that is said of one page.
const MOST: usize = 12;

/// A file of the page: its path from the page's folder, and what is in it when it is text (`is_read`).
pub struct File<'a> {
    pub path: &'a str,
    pub text: Option<&'a str>,
}

/// Whether the checks read what is in the file at `path`.
pub fn is_read(path: &str) -> bool {
    kind(path).is_some()
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Html,
    Css,
    Script,
}

fn kind(path: &str) -> Option<Kind> {
    let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => Some(Kind::Html),
        "css" => Some(Kind::Css),
        "js" | "mjs" | "jsx" | "tsx" => Some(Kind::Script),
        _ => None,
    }
}

/// Where in the page something is.
#[derive(Clone, PartialEq, Eq, Hash)]
struct At {
    file: String,
    line: usize,
}

/// Something wrong with a page.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Problem {
    NoTitle,
    NoViewport,
    /// Opened and never closed.
    Unclosed(At, String),
    /// A file the page asks for and does not have.
    Missing(At, String),
    /// An address starting with `/`, which is not in the page's folder.
    FromRoot(At, String),
    /// A name in `_lib/` that is none, and the one it may be meant to be.
    NoLibrary(At, String, Option<&'static str>),
    /// A library taken from the network that is in `_lib/`.
    Online(At, String, &'static str),
    /// Storage of the browser's, which a page has none of.
    Storage(At, &'static str),
    /// A starting page's own content, still there.
    Sample(At),
}

/// What is wrong with the page made of `files`, a sentence each, in `lang`; none when nothing is.
pub fn check(files: &[File], lang: Lang) -> Vec<String> {
    let mut found = Found { files, problems: vec![], said: HashSet::new(), storage: HashSet::new() };
    for f in files {
        let Some(text) = f.text else { continue };
        match kind(f.path) {
            Some(Kind::Html) => found.html(f.path, text),
            Some(Kind::Css) => found.css(f.path, text, 1),
            Some(Kind::Script) => found.script(f.path, text, 1),
            None => {}
        }
    }
    let more = found.problems.len().saturating_sub(MOST);
    let mut said: Vec<String> = found.problems.iter().take(MOST).map(|p| p.say(lang)).collect();
    if more > 0 {
        said.push(tr!(lang, "还有 {more} 处，改完上面的再看", "{more} more, to see once these are put right"));
    }
    said
}

struct Found<'a> {
    files: &'a [File<'a>],
    problems: Vec<Problem>,
    said: HashSet<Problem>,
    /// The storage each file was already said to use.
    storage: HashSet<(String, &'static str)>,
}

impl Found<'_> {
    fn add(&mut self, p: Problem) {
        if self.said.insert(p.clone()) {
            self.problems.push(p);
        }
    }

    fn html(&mut self, file: &str, text: &str) {
        let page = html::read(text);
        let has = |name: &str, ok: &dyn Fn(&Tag) -> bool| page.tags.iter().any(|t| t.name == name && ok(t));
        if file == ENTRY {
            if !has("title", &|t| !t.text.trim().is_empty()) {
                self.add(Problem::NoTitle);
            }
            if !has("meta", &|t| t.attr("name").is_some_and(|n| n.eq_ignore_ascii_case("viewport"))) {
                self.add(Problem::NoViewport);
            }
        }
        for (name, line) in &page.unclosed {
            self.add(Problem::Unclosed(At { file: file.into(), line: *line }, name.clone()));
        }
        for sample in [Lang::Zh, Lang::En].map(guide::sample) {
            if let Some(i) = text.find(sample) {
                self.add(Problem::Sample(At { file: file.into(), line: Lines::of(text).line(i) }));
            }
        }
        // Its addresses are from somewhere else.
        let based = has("base", &|t| t.attr("href").is_some());
        for t in &page.tags {
            let at = At { file: file.into(), line: t.line };
            if t.name == "style" {
                self.css(file, &t.text, t.line);
            } else if t.name == "script" && runs(t) {
                self.script(file, &t.text, t.line);
            }
            if let (Some(style), false) = (t.attr("style"), based) {
                self.css(file, style, t.line);
            }
            if !based {
                addresses(t).into_iter().for_each(|to| self.address(&at, &to));
            }
        }
    }

    fn css(&mut self, file: &str, text: &str, from: usize) {
        let text = without_comments(text);
        let mut named = |lines: &mut Lines, start: usize, close: &dyn Fn(char) -> bool| {
            let rest = &text[start..];
            let to = rest.trim_start().trim_start_matches(['"', '\'']);
            let to = &to[..to.find(|c| close(c) || matches!(c, '"' | '\'' | '\n')).unwrap_or(to.len())];
            self.address(&At { file: file.into(), line: from - 1 + lines.line(start) }, to.trim());
        };
        let mut lines = Lines::of(&text);
        for (i, url) in text.match_indices("url(") {
            named(&mut lines, i + url.len(), &|c| c == ')');
        }
        let mut lines = Lines::of(&text);
        for (i, import) in text.match_indices("@import") {
            let start = i + import.len();
            if text[start..].trim_start().starts_with(['"', '\'']) {
                named(&mut lines, start, &|_| false);
            }
        }
    }

    fn script(&mut self, file: &str, text: &str, from: usize) {
        for (i, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") || code.starts_with('*') || code.starts_with("/*") {
                continue;
            }
            let at = At { file: file.into(), line: from + i };
            for name in ["localStorage", "sessionStorage", "indexedDB", "document.cookie"] {
                let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '$');
                let whole = |i: usize| !line[..i].ends_with(word) && !line[i + name.len()..].starts_with(word);
                if line.match_indices(name).any(|(i, _)| whole(i)) && self.storage.insert((file.into(), name)) {
                    self.add(Problem::Storage(at.clone(), name));
                }
            }
            for (i, _) in line.match_indices("https://") {
                let url = &line[i..];
                self.online(&at, &url[..url.find(['"', '\'', '`', ' ', ')']).unwrap_or(url.len())]);
            }
        }
    }

    /// An address the page loads or leads to, written in the file `at` is in.
    fn address(&mut self, at: &At, to: &str) {
        let to = to.trim();
        // Empty, a place on this page, or put together by a script.
        if to.is_empty() || to.starts_with('#') || to.contains("${") || to.contains("{{") {
            return;
        }
        if to.starts_with("//") || to.split(['/', '?', '#']).next().is_some_and(|head| head.contains(':')) {
            return self.online(at, to);
        }
        let path = decoded(to.split(['?', '#']).next().unwrap_or(""));
        if path.is_empty() {
            return;
        }
        if path.starts_with('/') {
            return self.add(Problem::FromRoot(at.clone(), path));
        }
        let mut parts: Vec<&str> = at.file.split('/').collect();
        parts.pop();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => drop(parts.pop()),
                _ => parts.push(part),
            }
        }
        let path = match path.ends_with('/') || parts.is_empty() {
            true => [parts.as_slice(), &[ENTRY]].concat().join("/"),
            false => parts.join("/"),
        };
        if self.files.iter().any(|f| f.path.eq_ignore_ascii_case(&path)) {
            return;
        }
        match path.strip_prefix(libs::DIR).and_then(|p| p.strip_prefix('/')) {
            Some(name) if libs::find(name).is_some() => {}
            Some(name) => self.add(Problem::NoLibrary(at.clone(), name.into(), closest(name))),
            None => self.add(Problem::Missing(at.clone(), to.into())),
        }
    }

    /// Say when `url` is a library's that is in `_lib/`.
    fn online(&mut self, at: &At, url: &str) {
        const HOSTS: &[&str] = &[
            "cdn.jsdelivr.net",
            "unpkg.com",
            "cdnjs.cloudflare.com",
            "esm.sh",
            "cdn.tailwindcss.com",
            "cdn.skypack.dev",
        ];
        const PACKAGES: &[(&str, &str)] = &[
            ("chart.js", "chart.js"),
            ("mermaid", "mermaid.js"),
            ("marked", "marked.js"),
            ("katex", "katex.js"),
            ("react-dom", "react-dom.js"),
            ("react", "react.js"),
            ("babel-standalone", "jsx.js"),
            ("@babel/standalone", "jsx.js"),
            ("lucide", "lucide.js"),
            ("lucide-react", "lucide.js"),
            ("highlight.js", "highlight.js"),
            ("@highlightjs/cdn-assets", "highlight.js"),
            ("tailwindcss", "tailwind.js"),
            ("@tailwindcss/browser", "tailwind.js"),
        ];
        let lower = url.to_ascii_lowercase();
        let rest = lower.trim_start_matches("https:").trim_start_matches("http:");
        let Some(rest) = rest.strip_prefix("//") else { return };
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        if !HOSTS.contains(&host) {
            return;
        }
        let path = path.trim_start_matches("npm/").trim_start_matches("ajax/libs/");
        let named =
            |name: &str| path.strip_prefix(name).is_some_and(|r| r.is_empty() || r.starts_with(['@', '/', '?']));
        let known = PACKAGES.iter().find(|(name, _)| named(name)).map(|(_, lib)| *lib);
        if let Some(lib) = known.or((host == "cdn.tailwindcss.com").then_some("tailwind.js")) {
            self.add(Problem::Online(at.clone(), url.into(), lib));
        }
    }
}

/// Whether the script `t` is one, and not data.
fn runs(t: &Tag) -> bool {
    let kind = t.attr("type").unwrap_or("").to_ascii_lowercase();
    kind.is_empty() || kind == "module" || ["javascript", "babel", "jsx", "tsx"].iter().any(|k| kind.ends_with(k))
}

/// The addresses in a tag that the page loads or leads to.
fn addresses(t: &Tag) -> Vec<String> {
    let mut all = vec![];
    for (name, value) in &t.attrs {
        match name.as_str() {
            "src" | "poster" => all.push(value.clone()),
            "href" | "xlink:href" => all.push(value.clone()),
            "data" if t.name == "object" => all.push(value.clone()),
            // A picture given whole has commas of its own.
            "srcset" if !value.contains("data:") => {
                all.extend(value.split(',').filter_map(|s| s.split_whitespace().next()).map(String::from));
            }
            _ => {}
        }
    }
    all
}

/// `css` with its comments blank, each on the lines it was.
fn without_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some((before, after)) = rest.split_once("/*") {
        let (comment, next) = after.split_once("*/").unwrap_or((after, ""));
        out.push_str(before);
        out.extend(comment.chars().filter(|c| *c == '\n'));
        rest = next;
    }
    out + rest
}

/// `path` with its `%20`s read.
fn decoded(path: &str) -> String {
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

/// The library `name` may be meant to be: the one that starts the same, or has it in its name.
fn closest(name: &str) -> Option<&'static str> {
    let plain = |n: &str| {
        let n = n.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
        let n = n.replace(".min", "").replace(".umd", "").replace("js.", ".");
        let (stem, ext) = n.rsplit_once('.').unwrap_or((&n, ""));
        (stem.trim_end_matches(['.', '-']).to_string(), ext.to_string())
    };
    let (stem, ext) = plain(name);
    if stem.is_empty() {
        return None;
    }
    let near = libs::ALL.iter().filter(|l| {
        let (s, e) = plain(l.name);
        (e == ext || ext.is_empty()) && (s.starts_with(&stem) || stem.starts_with(&s))
    });
    // `react-dom.production` is `react-dom` before it is `react`.
    near.max_by_key(|l| (plain(l.name).0 == stem, l.name.len())).map(|l| l.name)
}

impl Problem {
    fn say(&self, lang: Lang) -> String {
        let place = |at: &At| {
            let (file, line) = (&at.file, at.line);
            tr!(lang, "{file} 第 {line} 行", "{file} line {line}")
        };
        match self {
            Problem::NoTitle => {
                tr!(lang, "{ENTRY} 没有 <title>，或者是空的", "{ENTRY} has no <title>, or an empty one")
            }
            Problem::NoViewport => tr!(
                lang,
                "{ENTRY} 没有 <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">，手机上字会很小",
                "{ENTRY} has no <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">: its text is tiny on a phone"
            ),
            Problem::Unclosed(at, name) => {
                let at = place(at);
                tr!(lang, "{at}：<{name}> 没有闭合", "{at}: <{name}> is not closed")
            }
            Problem::Missing(at, to) => {
                let at = place(at);
                tr!(lang, "{at}：引用的 {to} 不在这一版的文件里", "{at}: {to} is not among this version's files")
            }
            Problem::FromRoot(at, to) => {
                let at = place(at);
                tr!(
                    lang,
                    "{at}：{to} 以 / 开头，打不开；写相对路径，文件放进 files",
                    "{at}: {to} starts with / and does not open; use a relative path, with the file in files"
                )
            }
            Problem::NoLibrary(at, name, near) => {
                let at = place(at);
                let near = near.map(|n| tr!(lang, "，是不是 _lib/{n}", "; is it _lib/{n}?")).unwrap_or_default();
                tr!(lang, "{at}：自带的库里没有 _lib/{name}{near}", "{at}: there is no library _lib/{name}{near}")
            }
            Problem::Online(at, url, lib) => {
                let at = place(at);
                tr!(
                    lang,
                    "{at}：{url} 断网时加载不了，换成自带的 _lib/{lib}",
                    "{at}: {url} does not load without a network; use _lib/{lib}, which does"
                )
            }
            Problem::Storage(at, name) => {
                let at = place(at);
                tr!(
                    lang,
                    "{at}：用了 {name}，页面里一用就报错；要记住用户的操作，用 janus.save 和 janus.load",
                    "{at}: {name} throws in the page; to remember what the person did, use janus.save and janus.load"
                )
            }
            Problem::Sample(at) => {
                let at = place(at);
                tr!(
                    lang,
                    "{at}：还留着模板「示例内容」那一行；核对内容都换成真的了，再删掉它",
                    "{at}: the template's \"sample content\" line is still there; see that all of it is replaced, then delete it"
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "<title>t</title><meta name=viewport content=\"width=device-width\">";

    fn problems(files: &[(&str, &str)]) -> Vec<String> {
        let files: Vec<_> =
            files.iter().map(|(path, text)| File { path, text: is_read(path).then_some(*text) }).collect();
        check(&files, Lang::Zh)
    }

    /// What is wrong with a page whose body is `body`.
    fn body(body: &str) -> Vec<String> {
        problems(&[(ENTRY, &format!("{HEAD}\n{body}")), ("a b.png", ""), ("sub/page.html", "<p>")])
    }

    /// The one problem `body` has, which says each of `says`.
    fn one(html: &str, says: &[&str]) {
        let found = body(html);
        assert!(found.len() == 1 && says.iter().all(|s| found[0].contains(s)), "{html}: {found:?}");
    }

    #[test]
    fn a_page_without_a_title_or_a_viewport() {
        let found = problems(&[(ENTRY, "<title> </title><h1>a</h1>"), ("part.html", "<p>")]);
        assert_eq!(found.len(), 2, "of the page alone: {found:?}");
        assert!(found[0].contains("<title>") && found[1].contains("viewport"), "{found:?}");
        assert!(body("<h1>a</h1>").is_empty());
    }

    #[test]
    fn a_tag_that_is_not_closed() {
        one("<div>\n<section><p>a</section>", &["index.html 第 2 行", "<div>"]);
        one("<p>a\n<script>let a = 1;", &["第 3 行", "<script>"]);
        one("<style>p { color: red }", &["<style>"]);
    }

    /// A file the page asks for is looked for from where it is asked, however it is asked; what is elsewhere,
    /// on the page itself or put together by a script is not looked for.
    #[test]
    fn a_file_that_is_not_there() {
        one("<img src=chart.png>", &["第 2 行", "chart.png"]);
        one("<img src='a b.png' srcset='a%20b.png 1x, big.png 2x'>", &["big.png"]);
        one("<video poster=p.jpg></video>", &["p.jpg"]);
        one("<a href='more.html#top'>a</a>", &["more.html"]);
        one("<p style='background: url(\"bg.png\")'>", &["bg.png"]);
        one("<style>\n/* url(no.png) */\n@import 'x.css';</style>", &["第 4 行", "x.css"]);
        one("<img src=/a.png>", &["/a.png", "以 / 开头"]);
        let fine = "<img src='./a%20b.png?v=2'><a href=#x>a</a><a href=sub/page.html>a</a><a href=mailto:a@b.c>a</a>\
            <img src=data:image/png;base64,AA><img src=https://example.com/a.png><img src='${row.png}'><a href='?a=1'>a</a>\
            <style>a { background: url(#g) url(data:image/png;base64,AA) }</style><a href='./'>a</a>";
        assert_eq!(body(fine), [""; 0]);
        let nested = [(ENTRY, HEAD), ("css/a.css", "p { background: url(../i/a.png) url(b.png) }"), ("i/a.png", "")];
        let found = problems(&nested);
        assert!(found.len() == 1 && found[0].contains("css/a.css 第 1 行") && found[0].contains("b.png"), "{found:?}");
        assert!(body("<base href='https://example.com/'><img src=a.png>").is_empty());
    }

    #[test]
    fn a_library_that_does_not_exist() {
        one("<script src=_lib/chartjs.min.js></script>", &["_lib/chartjs.min.js", "是不是 _lib/chart.js"]);
        one("<script src=_lib/react-dom.production.min.js></script>", &["是不是 _lib/react-dom.js"]);
        one("<link href=_lib/pages.css>", &["是不是 _lib/page.css"]);
        let found = body("<script src=_lib/d3.js></script>");
        assert!(found.len() == 1 && !found[0].contains("是不是"), "{found:?}");
        assert!(body("<script src=_lib/chart.js></script><link href='_lib/katex.css'>").is_empty());
        let own = [(ENTRY, &*format!("{HEAD}<script src=_lib/d3.js></script>")), ("_lib/d3.js", "")];
        assert!(problems(&own).is_empty(), "the page's own");
        let nested = [
            (ENTRY, HEAD),
            ("sub/a.html", "<script src=_lib/chart.js></script><script src=../_lib/chart.js></script>"),
        ];
        assert_eq!(problems(&nested).len(), 1, "_lib is beside the page, not in each folder");
    }

    #[test]
    fn a_library_taken_from_the_network() {
        for (url, lib) in [
            ("https://cdn.jsdelivr.net/npm/chart.js@4", "chart.js"),
            ("https://cdnjs.cloudflare.com/ajax/libs/Chart.js/4.4.1/chart.umd.js", "chart.js"),
            ("https://unpkg.com/react-dom@18/umd/react-dom.production.min.js", "react-dom.js"),
            ("https://unpkg.com/@babel/standalone/babel.min.js", "jsx.js"),
            ("//cdn.tailwindcss.com", "tailwind.js"),
            ("https://cdn.jsdelivr.net/npm/@tailwindcss/browser@4", "tailwind.js"),
        ] {
            one(&format!("<script src='{url}'></script>"), &[url, &format!("换成自带的 _lib/{lib}")]);
        }
        one(
            "<script type=module>\nimport mermaid from 'https://esm.sh/mermaid@11';</script>",
            &["第 3 行", "_lib/mermaid.js"],
        );
        let fine = "<script src=https://cdn.jsdelivr.net/npm/d3@7></script><a href=https://react.dev/react>React</a>\
            <script src=https://cdn.jsdelivr.net/npm/chartjs-plugin-datalabels></script>";
        assert_eq!(body(fine), [""; 0]);
    }

    /// Storage is said once a file for each kind; a comment, another name and data are not a use.
    #[test]
    fn storage_a_page_does_not_have() {
        one("<script>\nlocalStorage.a = 1;\nlocalStorage.b = 2;</script>", &["第 3 行", "localStorage", "janus.save"]);
        one("<script type=text/babel>window.sessionStorage.clear()</script>", &["sessionStorage"]);
        one("<script>document.cookie = 'a=1'</script>", &["document.cookie"]);
        let found = problems(&[(ENTRY, HEAD), ("js/a.js", "indexedDB.open('a')")]);
        assert!(found.len() == 1 && found[0].contains("js/a.js 第 1 行"), "{found:?}");
        let fine = "<script>\n// localStorage\nconst mylocalStorage = 1;</script><p>localStorage</p>\
            <script type=application/json>\"localStorage\"</script>";
        assert_eq!(body(fine), [""; 0]);
    }

    #[test]
    fn a_starting_page_with_its_sample_still_in() {
        for lang in [Lang::Zh, Lang::En] {
            one(&format!("<p>a\n<!-- {} -->", guide::sample(lang)), &["第 3 行", "示例内容"]);
        }
    }

    /// Of a page with much wrong, the first are said and the rest are counted; in English too.
    #[test]
    fn a_page_with_much_wrong_is_cut_short() {
        let html = format!("{HEAD}{}", (0..20).map(|n| format!("<img src={n}.png>")).collect::<String>());
        let files = [File { path: ENTRY, text: Some(&html) }];
        let found = check(&files, Lang::En);
        assert_eq!((found.len(), found[MOST].as_str()), (MOST + 1, "8 more, to see once these are put right"));
        assert_eq!(found[0], "index.html line 1: 0.png is not among this version's files");
    }

    /// Text that is no page, or half of one, is read to its end.
    #[test]
    fn anything_is_read() {
        let odd = [
            "<",
            "é<a href='中 文.png",
            "<style>@import '",
            "<style>url(",
            "<a style='url(é' srcset=', ,é'>",
            "%e4%b8\0%",
            "<img src=%>",
            "<img src='%é1'>",
            "<img src=../../../a>",
            "🙂</🙂><🙂",
            "<svg><div/></svg>",
        ];
        for a in odd {
            for b in odd {
                body(&format!("{a}{b}"));
                problems(&[("a.css", &format!("{a}{b}")), ("b.js", &format!("{b}https://unpkg.com/é{a}"))]);
            }
        }
    }

    /// A page `TIMES` as big takes about that many times as long to read, whatever is in it: a publish waits for it.
    /// Two sizes are held against each other on the same machine, so a slow one changes nothing; a check that looks
    /// through all it has seen at every step takes `TIMES` times as long again, far past what is allowed here.
    #[test]
    fn a_big_page_takes_no_longer_than_its_size() {
        const TIMES: usize = 16;
        let took = |file: &str, text: &str| {
            let t = std::time::Instant::now();
            problems(&[(file, text)]);
            t.elapsed()
        };
        for (file, part) in [
            (ENTRY, "<div><img src=a.png>\n</b><p style='background:url(b.png)'>"),
            (ENTRY, "<svg><g><path d=''/></svg></i><section><b>\n"),
            (ENTRY, "<script>localStorage.a = 'https://unpkg.com/react'</script>\n<img srcset='a.png 1x, b.png 2x'>"),
            ("a.css", "a{background:url(c.png)}\n@import 'd.css';/* */"),
            ("a.js", "localStorage.a = 1; fetch('https://unpkg.com/react')\n"),
        ] {
            let (one, many) = (part.repeat(1_500), part.repeat(1_500 * TIMES));
            // The quickest of a few: what else the machine is at only adds to one.
            let mut small = (0..5).map(|_| took(file, &one)).min().unwrap();
            let mut big = std::time::Duration::MAX;
            for _ in 0..8 {
                (small, big) = (small.min(took(file, &one)), big.min(took(file, &many)));
                if big < small * TIMES as u32 * 3 {
                    break;
                }
            }
            assert!(big < small * TIMES as u32 * 3, "{part}: {small:?}, and {TIMES} times as much {big:?}");
        }
    }

    /// The starting pages and the examples have nothing wrong but the sample they are given with.
    #[test]
    fn the_guides_own_pages_pass() {
        for lang in [Lang::Zh, Lang::En] {
            for topic in guide::TOPICS.iter().filter(|t| t.page.is_some()) {
                let html = guide::page(topic, lang).unwrap();
                let found = check(&[File { path: ENTRY, text: Some(&html) }], lang);
                let sample = usize::from(html.contains(guide::sample(lang)));
                assert_eq!(found.len(), sample, "{}: {found:?}", topic.name);
            }
        }
    }
}
