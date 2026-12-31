//! A look into an artifact's versions: source, what changed, and a version kept as one file.

use super::*;
use crate::artifacts::looks::{RowKind, compare, file_name, one_html, source, zip};
use janus_base::process::Start;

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
    assert_eq!(kept, put);
}

/// A ZIP another program unpacks into the version's files.
#[test]
fn a_version_kept_as_a_zip() {
    let root = janus_base::testkit::scratch::dir("looks_zip");
    let mut files = page(&"<p>一样的一行</p>\n".repeat(200));
    files.push(NewFile::whole("数据/表.csv", "a,b"));
    let v = ok(publish(&root, new("报告", files), Lang::Zh));
    let bytes = zip(&root, &v).unwrap();
    assert!(bytes.len() < 1000, "packed: {}", bytes.len());
    let (kept, out) = (root.join("v1.zip"), root.join("out"));
    std::fs::write(&kept, bytes).unwrap();
    let mut unpack = std::process::Command::new("python3");
    let ran = unpack.args(["-I", "-m", "zipfile", "-e"]).args([&kept, &out]).start_output().unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(std::fs::read_to_string(out.join("index.html")).unwrap(), "<p>一样的一行</p>\n".repeat(200));
    assert_eq!(std::fs::read_to_string(out.join("数据/表.csv")).unwrap(), "a,b");
}
