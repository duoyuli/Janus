//! A look into an artifact's versions, for its frame: the source of a version's files, what changed between two of
//! them, line by line, and a version to keep, as one HTML file or as a ZIP of all its files.

use super::{ENTRY, Version, clean_path, file};
use anyhow::{Context, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use janus_artifact_kit::{check, html, libs};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::wire_enum;
use serde::Serialize;
use std::io::Write;
use std::path::Path;

/// A file is shown as source, and compared, up to this size.
const MAX_SHOWN: u64 = 2 * 1024 * 1024;
/// A change is shown up to this many lines, each cut to `MAX_LINE` characters, with `AROUND` unchanged ones around it.
const MAX_ROWS: usize = 3000;
const MAX_LINE: usize = 600;
const AROUND: usize = 3;
/// Two files are matched line by line up to this many pairs of lines, a few megabytes of table; past it, all that
/// lies between their common beginning and end counts as changed.
const MAX_PAIRS: usize = 4_000_000;

/// A file of a version, as its source is shown.
#[derive(Debug, Serialize)]
pub struct Source {
    pub path: String,
    pub size: String,
    /// Its text; none when it is no text, or too big, which `note` says.
    pub text: Option<String>,
    pub note: String,
}

/// The text of `path` in `v`, or why there is none to show.
fn text_of(root: &Path, v: &Version, path: &str, lang: Lang) -> Result<std::result::Result<String, String>> {
    let real = file(root, &v.artifact, v.version, path).with_context(|| format!("{path} 不见了"))?;
    let size = real.metadata()?.len();
    let shown = janus_base::text::file_size(size);
    if size > MAX_SHOWN {
        return Ok(Err(tr!(lang, "文件太大，不在这里显示（{shown}）", "Too large to show here ({shown})")));
    }
    let bytes = std::fs::read(&real)?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => Ok(text),
        _ => Err(tr!(lang, "不是文本文件（{shown}）", "Not a text file ({shown})")),
    })
}

/// The files of `v`, its page first.
pub fn source(root: &Path, v: &Version, lang: Lang) -> Result<Vec<Source>> {
    let mut files: Vec<_> = v.files.iter().collect();
    files.sort_by_key(|f| f.path != ENTRY);
    files
        .into_iter()
        .map(|f| {
            let (text, note) = match text_of(root, v, &f.path, lang)? {
                Ok(text) => (Some(text), String::new()),
                Err(why) => (None, why),
            };
            Ok(Source { path: f.path.clone(), size: janus_base::text::file_size(f.size), text, note })
        })
        .collect()
}

wire_enum! {
    /// What a line of a change is.
    pub enum RowKind {
        Same = "same",
        Added = "added",
        Removed = "removed",
        /// Unchanged lines left out, which the row counts.
        Skipped = "skipped",
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Row {
    pub kind: RowKind,
    pub text: String,
}

/// What changed in a file from one version to another.
#[derive(Debug, Serialize)]
pub struct FileChange {
    pub path: String,
    /// Said beside its name: new, gone, or nothing for one that changed.
    pub what: String,
    pub rows: Vec<Row>,
    /// Said in place of the lines when they are not shown.
    pub note: String,
}

/// What changed from `from` to `to`, file by file; empty when nothing did.
pub fn compare(root: &Path, from: &Version, to: &Version, lang: Lang) -> Result<Vec<FileChange>> {
    let has = |v: &Version, path: &str| v.files.iter().any(|f| f.path == path);
    let mut paths: Vec<&str> = to.files.iter().chain(&from.files).map(|f| f.path.as_str()).collect();
    paths.sort_unstable();
    paths.dedup();
    paths.sort_by_key(|p| *p != ENTRY);
    let mut out = vec![];
    for path in paths {
        let bytes = |v: &Version| -> Result<Option<Vec<u8>>> {
            Ok(match file(root, &v.artifact, v.version, path).filter(|_| has(v, path)) {
                Some(f) => Some(std::fs::read(f)?),
                None => None,
            })
        };
        if bytes(from)? == bytes(to)? {
            continue;
        }
        let read = |v: &Version| match has(v, path) {
            true => text_of(root, v, path, lang),
            false => Ok(Ok(String::new())),
        };
        let what = match (has(from, path), has(to, path)) {
            (false, _) => lang.pick("新增", "New"),
            (_, false) => lang.pick("已删除", "Removed"),
            _ => "",
        };
        let (rows, note) = match (read(from)?, read(to)?) {
            (Ok(a), Ok(b)) => match rows(&a, &b, lang) {
                rows if rows.len() > MAX_ROWS => {
                    (vec![], lang.pick("改动太多，不在这里显示", "Too much changed to show here").to_string())
                }
                rows => (rows, String::new()),
            },
            (Err(why), _) | (_, Err(why)) => (vec![], why),
        };
        out.push(FileChange { path: path.into(), what: what.into(), rows, note });
    }
    Ok(out)
}

/// The lines of a change from `a` to `b`: those removed and added, a few around them, and how many were left out.
fn rows(a: &str, b: &str, lang: Lang) -> Vec<Row> {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let all = matched(&a, &b);
    let near = |i: usize| {
        all[i.saturating_sub(AROUND)..(i + AROUND + 1).min(all.len())].iter().any(|(k, _)| *k != RowKind::Same)
    };
    let mut out = vec![];
    let mut skipped = 0;
    let flush = |out: &mut Vec<Row>, skipped: &mut usize| {
        if *skipped > 0 {
            let n = std::mem::take(skipped);
            out.push(Row { kind: RowKind::Skipped, text: tr!(lang, "没变的 {n} 行", "{n} unchanged line(s)") });
        }
    };
    for (i, (kind, line)) in all.iter().enumerate() {
        if *kind == RowKind::Same && !near(i) {
            skipped += 1;
            continue;
        }
        flush(&mut out, &mut skipped);
        // Its indent is kept: it may be all that changed.
        let text = match line.char_indices().nth(MAX_LINE) {
            Some((cut, _)) => format!("{}…", &line[..cut]),
            None => line.to_string(),
        };
        out.push(Row { kind: *kind, text });
    }
    flush(&mut out, &mut skipped);
    out
}

/// Every line of `a` and `b` in order, each the same in both, only in `a` (removed) or only in `b` (added): the
/// longest run of common lines between what they begin and end with alike.
fn matched<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<(RowKind, &'a str)> {
    let begins = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a_rest, b_rest) = (&a[begins..], &b[begins..]);
    let ends = a_rest.iter().rev().zip(b_rest.iter().rev()).take_while(|(x, y)| x == y).count();
    let (a_mid, b_mid) = (&a_rest[..a_rest.len() - ends], &b_rest[..b_rest.len() - ends]);
    let mut out: Vec<(RowKind, &str)> = a[..begins].iter().map(|l| (RowKind::Same, *l)).collect();
    let (n, m) = (a_mid.len(), b_mid.len());
    let (mut i, mut j) = (0, 0);
    if n * m > 0 && n * m <= MAX_PAIRS {
        // The longest common run of what is left from each pair of places on.
        let mut long = vec![0u32; (n + 1) * (m + 1)];
        let at = |i: usize, j: usize| i * (m + 1) + j;
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                long[at(i, j)] = if a_mid[i] == b_mid[j] {
                    long[at(i + 1, j + 1)] + 1
                } else {
                    long[at(i + 1, j)].max(long[at(i, j + 1)])
                };
            }
        }
        while i < n && j < m {
            if a_mid[i] == b_mid[j] {
                out.push((RowKind::Same, a_mid[i]));
                (i, j) = (i + 1, j + 1);
            } else if long[at(i + 1, j)] >= long[at(i, j + 1)] {
                out.push((RowKind::Removed, a_mid[i]));
                i += 1;
            } else {
                out.push((RowKind::Added, b_mid[j]));
                j += 1;
            }
        }
    }
    out.extend(a_mid[i..].iter().map(|l| (RowKind::Removed, *l)));
    out.extend(b_mid[j..].iter().map(|l| (RowKind::Added, *l)));
    out.extend(a_rest[a_rest.len() - ends..].iter().map(|l| (RowKind::Same, *l)));
    out
}

/// A name for what is kept of `v`, without its ending: its title, without what no file name may have.
pub fn file_name(v: &Version) -> String {
    let plain = |c: char| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { ' ' } else { c };
    let name: String = v.title.chars().map(plain).take(80).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.trim_matches(['.', ' ']);
    format!("{} v{}", if name.is_empty() { &v.artifact } else { name }, v.version)
}

/// `window.janus` of a page kept as a file, where there is no one to hand anything to and nothing was kept: a script
/// that calls it goes on.
const ALONE: &str = "window.janus = { submit() {}, save() {}, load: async () => null };";

/// `html` with `script` put in ahead of the page's own: right after `<head>`, else after `<html>`, else after the
/// doctype, else first.
pub fn with_script(html: &[u8], script: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(html);
    let lower = text.to_ascii_lowercase();
    let after = |tag: &str| {
        let mut from = 0;
        while let Some(at) = lower[from..].find(tag).map(|i| i + from) {
            let next = lower[at + tag.len()..].chars().next();
            if next.is_some_and(|c| c == '>' || c.is_ascii_whitespace()) {
                return lower[at..].find('>').map(|end| at + end + 1);
            }
            from = at + tag.len();
        }
        None
    };
    let at = after("<head").or_else(|| after("<html")).or_else(|| after("<!doctype")).unwrap_or(0);
    let mut out = String::with_capacity(text.len() + script.len() + 20);
    out.push_str(&text[..at]);
    out.push_str("<script>");
    out.push_str(script);
    out.push_str("</script>");
    out.push_str(&text[at..]);
    out.into_bytes()
}

/// The file at `path` beside `v`'s page: the version's own, or a library that comes with Janus.
fn beside(root: &Path, v: &Version, path: &str) -> Result<Option<Vec<u8>>> {
    if v.files.iter().any(|f| f.path == path) {
        return file(root, &v.artifact, v.version, path).map(std::fs::read).transpose().map_err(Into::into);
    }
    let lib = path.strip_prefix(libs::DIR).and_then(|p| libs::find(p.strip_prefix('/')?));
    Ok(lib.map(|l| l.bytes().into_owned()))
}

/// The libraries that come with Janus which `v` names and has no file of its own for, with their path beside its page.
fn libraries(root: &Path, v: &Version) -> Vec<(String, &'static libs::Lib)> {
    let read = |path: &str| std::fs::read_to_string(file(root, &v.artifact, v.version, path)?).ok();
    let texts: Vec<String> = v.files.iter().filter(|f| check::is_read(&f.path)).filter_map(|f| read(&f.path)).collect();
    let used =
        libs::used(texts.iter().map(String::as_str)).into_iter().map(|l| (format!("{}/{}", libs::DIR, l.name), l));
    used.filter(|(path, _)| v.files.iter().all(|f| f.path != *path)).collect()
}

/// `v`'s page as one HTML file that opens on its own, without a network: the files it names (in the attributes
/// `html::addresses` knows, in `url()` in its styles, and in either within its scripts), its own and the libraries that
/// come with Janus, are put into it, and the libraries' licenses at its end. What a script loads by itself is not found
/// there: a page with more than that is kept whole as a ZIP.
pub fn one_html(root: &Path, v: &Version) -> Result<Vec<u8>> {
    let page = file(root, &v.artifact, v.version, ENTRY).with_context(|| format!("没有页面 {ENTRY}"))?;
    let text = String::from_utf8_lossy(&std::fs::read(page)?).into_owned();
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    let mut put = |at: std::ops::Range<usize>, now: String| {
        out.push_str(&text[done..at.start]);
        out.push_str(&now);
        done = at.end;
    };
    for tag in html::read(&text).tags {
        for a in &tag.attrs {
            let was = &text[a.at.clone()];
            let now = match a.name.as_str() {
                "style" => css_inlined(root, v, "", was)?,
                "srcdoc" => script_inlined(root, v, was)?,
                name => {
                    let (mut now, mut from) = (String::new(), 0);
                    for to in html::addresses(&tag.name, name, was) {
                        now.push_str(&was[from..to.start]);
                        let said = &was[to.clone()];
                        now.push_str(
                            &inlined(root, v, "", &said.replace("&amp;", "&"))?.unwrap_or_else(|| said.into()),
                        );
                        from = to.end;
                    }
                    now + &was[from..]
                }
            };
            if now != was {
                put(a.at.clone(), if a.quoted { now } else { format!("\"{now}\"") });
            }
        }
        match tag.name.as_str() {
            "style" => put(tag.text_at, css_inlined(root, v, "", &tag.text)?),
            "script" => put(tag.text_at, script_inlined(root, v, &tag.text)?),
            _ => {}
        }
    }
    out.push_str(&text[done..]);
    // Said last of the libraries used.
    if let Some((_, licenses)) = libraries(root, v).last() {
        out.push_str(&format!("\n<!--\n{}\n-->\n", String::from_utf8_lossy(&licenses.bytes()).replace("-->", "-- >")));
    }
    Ok(with_script(out.as_bytes(), ALONE))
}

/// `v` as the one file to hand somebody who has no Janus by, and its ending: its page alone where that is all of it, a
/// ZIP when it has files of a kind `one_html` leaves out (another page, data a script loads).
pub fn to_hand_on(root: &Path, v: &Version) -> Result<(&'static str, Vec<u8>)> {
    let put_in = |path: &str| {
        let kind = janus_kernel::http::content_type(path.as_ref());
        ["text/css", "text/javascript", "image/", "font/", "audio/", "video/"].iter().any(|k| kind.starts_with(k))
    };
    Ok(match v.files.iter().all(|f| f.path == ENTRY || put_in(&f.path)) {
        true => ("html", one_html(root, v)?),
        false => ("zip", zip(root, v)?),
    })
}

/// `text`, a script with HTML or styles in its strings, with the files these name put in.
fn script_inlined(root: &Path, v: &Version, text: &str) -> Result<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(begins) = next_address(rest) {
        let quote = rest.as_bytes()[begins - 1] as char;
        let Some(ends) = rest[begins..].find(quote).map(|i| i + begins) else { break };
        out.push_str(&css_inlined(root, v, "", &rest[..begins])?);
        out.push_str(&inlined(root, v, "", &rest[begins..ends])?.unwrap_or_else(|| rest[begins..ends].to_string()));
        rest = &rest[ends..];
    }
    out.push_str(&css_inlined(root, v, "", rest)?);
    Ok(out)
}

/// Where in a script the value of the next `src=`, `href=` or `poster=` begins, inside its quotes: its markup is in
/// strings of the script's, so it is not read as a page is.
fn next_address(script: &str) -> Option<usize> {
    let bytes = script.as_bytes();
    let is = |at: usize, name: &str| {
        script.is_char_boundary(at)
            && bytes.len() > at + name.len()
            && bytes[at..at + name.len()].eq_ignore_ascii_case(name.as_bytes())
            && matches!(bytes[at + name.len()], b'"' | b'\'')
            && at > 0
            && bytes[at - 1].is_ascii_whitespace()
    };
    (0..bytes.len()).find_map(|at| ["src=", "href=", "poster="].iter().find(|n| is(at, n)).map(|n| at + n.len() + 1))
}

/// The file beside `v`'s page that `reference` names from its folder `folder`, as a `data:` address; none for what
/// is not there, and for another page of it, which a link goes to.
fn inlined(root: &Path, v: &Version, folder: &str, reference: &str) -> Result<Option<String>> {
    let named = reference.trim().split(['?', '#']).next().unwrap_or_default();
    let Some(path) = resolved(folder, named) else { return Ok(None) };
    let kind = janus_kernel::http::content_type(path.as_ref());
    if kind.starts_with("text/html") {
        return Ok(None);
    }
    let Some(mut bytes) = beside(root, v, &path)? else { return Ok(None) };
    if kind.starts_with("text/css") {
        let within = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        bytes = css_inlined(root, v, within, &String::from_utf8_lossy(&bytes))?.into_bytes();
    }
    Ok(Some(format!("data:{};base64,{}", kind.replace(' ', ""), STANDARD.encode(bytes))))
}

/// `css`, a stylesheet in `folder` or a page with styles in it, with the files its `url()` name put in.
fn css_inlined(root: &Path, v: &Version, folder: &str, css: &str) -> Result<String> {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(at) = rest.find("url(").map(|i| i + 4) {
        let Some(ends) = rest[at..].find(')').map(|i| i + at) else { break };
        let said = &rest[at..ends];
        // In a `style` attribute its quotes may be written so.
        let named = said.trim().trim_start_matches("&quot;").trim_end_matches("&quot;").trim_matches(['"', '\'']);
        // A stylesheet that names itself, or another that names it, is not followed round.
        let sheet = named.split(['?', '#']).next().is_some_and(|n| n.ends_with(".css"));
        out.push_str(&rest[..at]);
        match if sheet { None } else { inlined(root, v, folder, named)? } {
            // Within the quotes it had: a script or an attribute around it reads on.
            Some(data) => out.push_str(&said.replacen(named, &data, 1)),
            None => out.push_str(said),
        }
        rest = &rest[ends..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The path of a version's file that `named`, an address up to its `?` or `#`, is from `folder`; none for an address
/// elsewhere.
fn resolved(folder: &str, named: &str) -> Option<String> {
    if named.is_empty() || named.starts_with('/') || named.split('/').next().is_some_and(|first| first.contains(':')) {
        return None;
    }
    let named = html::decoded(named);
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for part in named.split('/') {
        match part {
            "." | "" => {}
            ".." => drop(parts.pop()?),
            p => parts.push(p),
        }
    }
    clean_path(&parts.join("/"))
}

/// Every file of `v` in a ZIP, with the libraries that come with Janus it uses, where its page finds them. A page in it
/// opens on its own, as `one_html` does.
pub fn zip(root: &Path, v: &Version) -> Result<Vec<u8>> {
    let mut out: Vec<u8> = vec![];
    let mut directory: Vec<u8> = vec![];
    let libraries = libraries(root, v);
    let files: Vec<&str> =
        v.files.iter().map(|f| f.path.as_str()).chain(libraries.iter().map(|(path, _)| path.as_str())).collect();
    for path in &files {
        let mut bytes = beside(root, v, path)?.with_context(|| format!("{path} 不见了"))?;
        if janus_kernel::http::content_type(path.as_ref()).starts_with("text/html") {
            bytes = with_script(&bytes, ALONE);
        }
        let mut sum = flate2::Crc::new();
        sum.update(&bytes);
        let mut packed = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
        packed.write_all(&bytes)?;
        let packed = packed.finish()?;
        let at = u32::try_from(out.len())?;
        // What both its own header and the directory's entry say of it: version 2.0, names in UTF-8, deflated, on
        // 1 January 1980, the first day a ZIP knows.
        let mut said: Vec<u8> = vec![];
        for n in [20u16, 0x0800, 8, 0, 0x21] {
            said.extend(n.to_le_bytes());
        }
        for n in [sum.sum(), u32::try_from(packed.len())?, u32::try_from(bytes.len())?] {
            said.extend(n.to_le_bytes());
        }
        said.extend(u16::try_from(path.len())?.to_le_bytes());
        said.extend([0, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&said);
        out.extend(path.as_bytes());
        out.extend(packed);
        directory.extend(b"PK\x01\x02");
        directory.extend(20u16.to_le_bytes());
        directory.extend(&said);
        // No comment, on disk 0, no attributes.
        directory.extend([0; 10]);
        directory.extend(at.to_le_bytes());
        directory.extend(path.as_bytes());
    }
    let (at, count) = (u32::try_from(out.len())?, u16::try_from(files.len())?);
    out.extend(&directory);
    out.extend(b"PK\x05\x06");
    out.extend([0; 4]);
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(u32::try_from(directory.len())?.to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0; 2]);
    Ok(out)
}
