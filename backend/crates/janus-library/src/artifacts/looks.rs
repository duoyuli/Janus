//! A look into an artifact's versions, for its frame: the source of a version's files, what changed between two of
//! them, line by line, and a version to keep, as one HTML file or as a ZIP of all its files.

use super::{ENTRY, Version, clean_path, file};
use anyhow::{Context, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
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
        out.push(Row { kind: *kind, text: janus_base::text::clip(line, MAX_LINE) });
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

/// `v`'s page as one HTML file that opens on its own: the version's files it names (`src`, `href`, `poster`, and in
/// its stylesheets `url()`) are put into it. What a script loads by itself is not found there: a page with more
/// than that is kept whole as a ZIP.
pub fn one_html(root: &Path, v: &Version) -> Result<Vec<u8>> {
    let page = file(root, &v.artifact, v.version, ENTRY).with_context(|| format!("没有页面 {ENTRY}"))?;
    let html = String::from_utf8_lossy(&std::fs::read(page)?).into_owned();
    let mut out = String::with_capacity(html.len());
    let mut rest = html.as_str();
    while let Some((at, len)) = next_attribute(rest) {
        let quote = rest.as_bytes()[at + len] as char;
        let begins = at + len + 1;
        let Some(ends) = rest[begins..].find(quote).map(|i| i + begins) else { break };
        out.push_str(&rest[..begins]);
        out.push_str(&inlined(root, v, "", &rest[begins..ends])?.unwrap_or_else(|| rest[begins..ends].to_string()));
        rest = &rest[ends..];
    }
    out.push_str(rest);
    Ok(out.into_bytes())
}

/// Where in `html` the next `src=`, `href=` or `poster=` with a quoted value begins, and how long it is up to the
/// quote.
fn next_attribute(html: &str) -> Option<(usize, usize)> {
    let bytes = html.as_bytes();
    let is = |at: usize, name: &str| {
        html.is_char_boundary(at)
            && bytes.len() > at + name.len()
            && bytes[at..at + name.len()].eq_ignore_ascii_case(name.as_bytes())
            && matches!(bytes[at + name.len()], b'"' | b'\'')
            && at > 0
            && bytes[at - 1].is_ascii_whitespace()
    };
    (0..bytes.len()).find_map(|at| ["src=", "href=", "poster="].iter().find(|n| is(at, n)).map(|n| (at, n.len())))
}

/// The file of `v` that `reference` names from folder `folder` of the page, as a `data:` address; none for what
/// is not one of its files, and for another page of it, which a link goes to.
fn inlined(root: &Path, v: &Version, folder: &str, reference: &str) -> Result<Option<String>> {
    let named = reference.trim().split(['?', '#']).next().unwrap_or_default();
    let Some(path) = resolved(folder, named) else { return Ok(None) };
    let Some(real) =
        v.files.iter().any(|f| f.path == path).then(|| file(root, &v.artifact, v.version, &path)).flatten()
    else {
        return Ok(None);
    };
    let kind = janus_kernel::http::content_type(&real);
    if kind.starts_with("text/html") {
        return Ok(None);
    }
    let mut bytes = std::fs::read(&real)?;
    if kind.starts_with("text/css") {
        let within = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        bytes = css_inlined(root, v, within, &String::from_utf8_lossy(&bytes))?.into_bytes();
    }
    Ok(Some(format!("data:{};base64,{}", kind.replace(' ', ""), STANDARD.encode(bytes))))
}

/// `css`, a stylesheet in `folder`, with the version's files its `url()` name put in.
fn css_inlined(root: &Path, v: &Version, folder: &str, css: &str) -> Result<String> {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(at) = rest.find("url(").map(|i| i + 4) {
        let Some(ends) = rest[at..].find(')').map(|i| i + at) else { break };
        let named = rest[at..ends].trim().trim_matches(['"', '\'']);
        // A stylesheet that names itself, or another that names it, is not followed round.
        let sheet = named.split(['?', '#']).next().is_some_and(|n| n.ends_with(".css"));
        out.push_str(&rest[..at]);
        match if sheet { None } else { inlined(root, v, folder, named)? } {
            Some(data) => out.push_str(&data),
            None => out.push_str(&rest[at..ends]),
        }
        rest = &rest[ends..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The path of a version's file that `named` is from `folder`; none for an address elsewhere.
fn resolved(folder: &str, named: &str) -> Option<String> {
    if named.is_empty() || named.starts_with('/') || named.split('/').next().is_some_and(|first| first.contains(':')) {
        return None;
    }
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

/// Every file of `v` in a ZIP.
pub fn zip(root: &Path, v: &Version) -> Result<Vec<u8>> {
    let mut out: Vec<u8> = vec![];
    let mut directory: Vec<u8> = vec![];
    for f in &v.files {
        let real = file(root, &v.artifact, v.version, &f.path).with_context(|| format!("{} 不见了", f.path))?;
        let bytes = std::fs::read(real)?;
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
        said.extend(u16::try_from(f.path.len())?.to_le_bytes());
        said.extend([0, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&said);
        out.extend(f.path.as_bytes());
        out.extend(packed);
        directory.extend(b"PK\x01\x02");
        directory.extend(20u16.to_le_bytes());
        directory.extend(&said);
        // No comment, on disk 0, no attributes.
        directory.extend([0; 10]);
        directory.extend(at.to_le_bytes());
        directory.extend(f.path.as_bytes());
    }
    let (at, count) = (u32::try_from(out.len())?, u16::try_from(v.files.len())?);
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
