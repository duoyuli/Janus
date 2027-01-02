//! A look into an artifact's versions: source, what changed, and a version kept as one file.

use super::*;
use crate::artifacts::looks::{RowKind, compare, file_name, one_html, source, to_hand_on, with_script, zip};
use janus_artifact_kit::libs;
use janus_base::process::Start;

/// What a page kept as a file has ahead of its own scripts.
fn alone() -> String {
    "<script>window.janus = { submit() {}, save() {}, load: async () => null };</script>".into()
}

/// The page comes first, and a file that is no text says so.
#[test]
fn the_source_of_a_version() {
    let root = janus_base::testkit::scratch::dir("looks_source");
    let mut files = vec![NewFile::whole("a.css", "h1{}"), NewFile::whole("dot.png", b"\x89PNG\0".to_vec())];
    files.extend(page("<h1>一</h1>"));
    let v = ok(publish(&root, new("报告", files), Lang::Zh));
    let shown = source(&root, &v, Lang::Zh).unwrap();
    let read: Vec<_> = shown.iter().map(|s| (s.path.as_str(), s.text.as_deref(), s.note.as_str())).collect();
    assert_eq!(
        read,
        [
            ("index.html", Some("<h1>一</h1>"), ""),
            ("a.css", Some("h1{}"), ""),
            ("dot.png", None, "不是文本文件（5 B）")
        ]
    );
}

/// What changed, line by line with a few around it, and the files that came and went.
#[test]
fn what_changed_between_two_versions() {
    let root = janus_base::testkit::scratch::dir("looks_changes");
    let lines = |changed: &str| {
        (1..=20)
            .map(|i| if i == 10 { changed.into() } else { format!("<p>{i}</p>") })
            .collect::<Vec<String>>()
            .join("\n")
    };
    let mut files = page(&lines("<p>10</p>"));
    files.extend([NewFile::whole("same.css", "h1{}"), NewFile::whole("old.js", "1")]);
    let one = ok(publish(&root, new("报告", files), Lang::Zh));
    let mut change = next(&one.artifact, 1, page(&lines("<p>十</p>\n<p>半</p>")));
    change.remove = vec!["old.js".into()];
    change.files.push(NewFile::whole("dot.png", b"\0".to_vec()));
    let two = ok(publish(&root, change, Lang::Zh));
    let changed = compare(&root, &one, &two, Lang::Zh).unwrap();
    let names: Vec<_> = changed.iter().map(|f| (f.path.as_str(), f.what.as_str(), f.note.as_str())).collect();
    assert_eq!(names, [("index.html", "", ""), ("dot.png", "新增", "不是文本文件（1 B）"), ("old.js", "已删除", "")]);
    let rows: Vec<_> = changed[0].rows.iter().map(|r| (r.kind, r.text.as_str())).collect();
    assert_eq!(
        rows,
        [
            (RowKind::Skipped, "没变的 6 行"),
            (RowKind::Same, "<p>7</p>"),
            (RowKind::Same, "<p>8</p>"),
            (RowKind::Same, "<p>9</p>"),
            (RowKind::Removed, "<p>10</p>"),
            (RowKind::Added, "<p>十</p>"),
            (RowKind::Added, "<p>半</p>"),
            (RowKind::Same, "<p>11</p>"),
            (RowKind::Same, "<p>12</p>"),
            (RowKind::Same, "<p>13</p>"),
            (RowKind::Skipped, "没变的 7 行"),
        ]
    );
    assert!(compare(&root, &two, &two, Lang::Zh).unwrap().is_empty());
}

/// A line keeps its indent, which may be all that changed; one that is very long is cut.
#[test]
fn a_change_of_an_indent_is_seen() {
    let root = janus_base::testkit::scratch::dir("looks_indent");
    let one = ok(publish(&root, new("报告", page(&format!("<ul>\n  <li>一\n{}", "长".repeat(700)))), Lang::Zh));
    let two = ok(publish(&root, next(&one.artifact, 1, page("<ul>\n\t  <li>一\n")), Lang::Zh));
    let changed = compare(&root, &one, &two, Lang::Zh).unwrap();
    let rows: Vec<_> = changed[0].rows.iter().map(|r| (r.kind, r.text.as_str())).collect();
    let long = "长".repeat(600) + "…";
    let same = (RowKind::Same, "<ul>");
    let removed = [(RowKind::Removed, "  <li>一"), (RowKind::Removed, long.as_str())];
    assert_eq!(rows, [&[same], &removed[..], &[(RowKind::Added, "\t  <li>一")]].concat());
}

/// One file that opens on its own has the version's files in it, a stylesheet's too; what is elsewhere, another
/// page and what is no file of it stay as they are.
#[test]
fn a_page_kept_as_one_file() {
    let root = janus_base::testkit::scratch::dir("looks_html");
    let html = r#"<title>报告/终稿: 第"一"版</title><link rel=stylesheet href="css/site.css"><img src='img/a.png?x'><script src="https://x.dev/a.js"></script><a href="two.html">2</a><img data-src="img/a.png" src="no.png">"#;
    let mut files = page(html);
    files.extend([
        NewFile::whole("css/site.css", "b{background:url(../img/a.png)}i{background:url(\"site.css\")}"),
        NewFile::whole("img/a.png", "A"),
        NewFile::whole("two.html", "2"),
    ]);
    let v = ok(publish(&root, new("", files), Lang::Zh));
    assert_eq!(file_name(&v), "报告 终稿 第 一 版 v1");
    let kept = String::from_utf8(one_html(&root, &v).unwrap()).unwrap();
    let sheet = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        "b{background:url(data:image/png;base64,QQ==)}i{background:url(\"site.css\")}",
    );
    let put = html
        .replace("css/site.css", &format!("data:text/css;charset=utf-8;base64,{sheet}"))
        .replace("'img/a.png?x'", "'data:image/png;base64,QQ=='");
    assert_eq!(kept.replacen(&alone(), "", 1), put);
    assert!(kept.starts_with(&alone()), "a script that calls window.janus goes on");
}

/// However an address is written, its file is put in: without quotes, in a `srcset`, with `%20` or `&amp;`, in a
/// `style` attribute, in the markup of a script. What only reads like one, in the page's text, is left as it is.
#[test]
fn a_page_kept_as_one_file_finds_every_address() {
    let root = janus_base::testkit::scratch::dir("looks_addresses");
    let (a, b) = ("data:image/png;base64,QQ==", "data:image/png;base64,Qg==");
    let html = |a: &str, b: &str, bare: &str| {
        format!(
            "<IMG alt=x SRC={bare} hidden><img srcset='{a} 1x,{b} 2x, no.png 3x'><img srcset=\"data:image/gif;base64,R0= 1x, {a}\">\n\
             <p style=\"background:url(&quot;{b}&quot;)\">src=\"a.png\" url(a.png)</p><textarea> src=\"a.png\"</textarea>\
             <!-- <img src=\"a.png\"> --><script>if (1<2) p.innerHTML = '<img src=\"{a}\">';</script>\
             <style>p{{background:url({b})}}</style><object data='{b}'></object>"
        )
    };
    // `&amp;` is `&` in an attribute, the first of these.
    let mut files = page(&html("a.png", "%E5%9B%BE/b%20%26%201.png?v=1", "a.png").replacen("%26", "&amp;", 1));
    files.extend([NewFile::whole("a.png", "A"), NewFile::whole("图/b & 1.png", "B")]);
    let v = ok(publish(&root, new("图", files), Lang::Zh));
    let kept = String::from_utf8(one_html(&root, &v).unwrap()).unwrap();
    assert_eq!(kept, alone() + &html(a, b, &format!("\"{a}\"")));
}

/// A library named without quotes is put in, in quotes.
#[test]
fn a_page_kept_as_one_file_has_a_library_named_without_quotes() {
    let root = janus_base::testkit::scratch::dir("looks_bare_lib");
    let html = "<link rel=stylesheet href=_lib/katex.css><script src=_lib/chart.js></script><p>x</p>";
    let v = ok(publish(&root, new("图", page(html)), Lang::Zh));
    let kept = String::from_utf8(one_html(&root, &v).unwrap()).unwrap();
    assert!(kept.contains("<link rel=stylesheet href=\"data:text/css;charset=utf-8;base64,"));
    assert!(
        kept.contains("<script src=\"data:text/javascript;charset=utf-8;base64,")
            && kept.contains("\"></script><p>x</p>")
    );
    assert!(!kept.contains("_lib/chart.js") && kept.contains("Chart.js"));
}

/// Handed to somebody without Janus, a page is one file, unless it has what one page cannot hold.
#[test]
fn a_page_is_handed_on_whole() {
    let root = janus_base::testkit::scratch::dir("looks_hand_on");
    for (extra, ending) in [
        (vec![], "html"),
        (vec![NewFile::whole("a.css", "b{}"), NewFile::whole("a.js", "1"), NewFile::whole("图/a.png", "A")], "html"),
        (vec![NewFile::whole("more.html", "<p>二</p>")], "zip"),
        (vec![NewFile::whole("data.json", "{}")], "zip"),
    ] {
        let files = page("<h1>一</h1>").into_iter().chain(extra).collect();
        let v = ok(publish(&root, new("报告", files), Lang::Zh));
        let (is, bytes) = to_hand_on(&root, &v).unwrap();
        assert_eq!((is, bytes.starts_with(b"PK")), (ending, ending == "zip"), "{:?}", v.files);
    }
}

/// The libraries that come with Janus go into the one file, a stylesheet's fonts too, with their licenses; so do
/// the files the page's own styles name, in the quotes they had.
#[test]
fn a_page_kept_as_one_file_has_its_libraries() {
    let root = janus_base::testkit::scratch::dir("looks_libs");
    let html = r#"<link rel="stylesheet" href="_lib/page.css"><style>b{background:url('a.png')}</style><script src="_lib/chart.js"></script><script src="_lib/none.js"></script>"#;
    let mut files = page(html);
    files.push(NewFile::whole("a.png", "A"));
    let v = ok(publish(&root, new("图", files), Lang::Zh));
    let kept = String::from_utf8(one_html(&root, &v).unwrap()).unwrap();
    let encoded = |bytes: &[u8]| base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes);
    let chart = encoded(&libs::find("chart.js").unwrap().bytes());
    assert!(kept.contains(&format!(r#"<script src="data:text/javascript;charset=utf-8;base64,{chart}"></script>"#)));
    assert!(kept.contains("url('data:image/png;base64,QQ==')") && kept.contains(r#"src="_lib/none.js""#));
    let sheet = kept.split("data:text/css;charset=utf-8;base64,").nth(1).unwrap().split('"').next().unwrap();
    let sheet = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, sheet).unwrap();
    let sheet = String::from_utf8(sheet).unwrap();
    assert!(
        sheet.contains(&encoded(&libs::find("fonts/Inter.woff2").unwrap().bytes())) && !sheet.contains("url(fonts/")
    );
    let (_, licenses) = kept.rsplit_once("<!--").unwrap();
    assert!(licenses.contains("Chart.js") && licenses.ends_with("\n-->\n") && licenses.matches("-->").count() == 1);
}

/// A ZIP another program unpacks into the version's files.
#[test]
fn a_version_kept_as_a_zip() {
    let root = janus_base::testkit::scratch::dir("looks_zip");
    let mut files = page(&"<p>一样的一行</p>\n".repeat(200));
    files.push(NewFile::whole("数据/表.csv", "a,b"));
    files.push(NewFile::whole("a.js", "load('_lib/page.css'); load('_lib/chart.js')"));
    files.push(NewFile::whole("_lib/chart.js", "its own"));
    let v = ok(publish(&root, new("报告", files), Lang::Zh));
    let bytes = zip(&root, &v).unwrap();
    assert!(bytes.len() < 200_000, "packed: {}", bytes.len());
    let (kept, out) = (root.join("v1.zip"), root.join("out"));
    std::fs::write(&kept, bytes).unwrap();
    let mut unpack = std::process::Command::new("python3");
    let ran = unpack.args(["-I", "-m", "zipfile", "-e"]).args([&kept, &out]).start_output().unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    let page = "<p>一样的一行</p>\n".repeat(200);
    assert_eq!(std::fs::read_to_string(out.join("index.html")).unwrap(), alone() + &page);
    assert_eq!(std::fs::read_to_string(out.join("数据/表.csv")).unwrap(), "a,b");
    // The libraries it uses come along, with their fonts and licenses; one it has of its own stays its own.
    assert_eq!(std::fs::read_to_string(out.join("_lib/chart.js")).unwrap(), "its own");
    for name in ["page.css", "fonts/Inter.woff2", "LICENSES.txt"] {
        assert_eq!(std::fs::read(out.join("_lib").join(name)).unwrap(), libs::find(name).unwrap().bytes(), "{name}");
    }
    assert!(!out.join("_lib/mermaid.js").exists());
}

/// The script goes in after `<head>` (not `<header>`), else after `<html>` or the doctype,
/// else first; the page is otherwise as stored.
#[test]
fn the_script_goes_ahead_of_the_page() {
    let put = |html: &str| String::from_utf8(with_script(html.as_bytes(), "bridge()")).unwrap();
    let at = |out: &str| out.find("<script>").unwrap();
    let out = put("<!DOCTYPE html><HTML lang=zh><Head><title>x</title></head><body><header>h</header></body></html>");
    assert!(out.starts_with("<!DOCTYPE html><HTML lang=zh><Head><script>"), "{}", &out[..60]);
    assert!(out.ends_with("</script><title>x</title></head><body><header>h</header></body></html>"));
    let out = put("<header>h</header><p>x</p>");
    assert_eq!(at(&out), 0, "a <header> is no <head>");
    let out = put("<!doctype html>\n<h1>x</h1>");
    assert!(out.starts_with("<!doctype html><script>") && out.ends_with("</script>\n<h1>x</h1>"));
    let out = put("<html><body>x</body></html>");
    assert!(out.starts_with("<html><script>"));
}
