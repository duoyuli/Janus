//! Artifacts: pages an agent publishes for the person (`publish_artifact`), an HTML page and the
//! files it uses, opened in the Mac app. Each publish is a new version that is never changed
//! afterwards, stored with the run (`RunDirs::artifacts`): `<artifact>/v<n>/`, with what Janus
//! records of it in `v<n>/.version.json`. A version is written in a hidden folder beside it and
//! renamed into place whole, so a reader sees all of it or none of it.
//!
//! The files come with the call, never from a path the agent names: Janus does not read the disk
//! on an agent's behalf, so a folder the agent's own environment hides stays hidden.
// @project-doc docs/domains/20261209-artifacts.md#storage

use crate::lang::{Lang, tr};
use crate::util::{hex, now_ms, random_bytes};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The page a version opens on.
pub const ENTRY: &str = "index.html";
/// At most this many files in one version, each at most `MAX_FILE_BYTES`, together at most
/// `MAX_VERSION_BYTES`.
pub const MAX_FILES: usize = 255;
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_VERSION_BYTES: usize = 64 * 1024 * 1024;
/// What a title and a description are cut to.
const MAX_TITLE: usize = 120;
const MAX_DESCRIPTION: usize = 600;
/// Where a version keeps what Janus records of it; a hidden name, which no file of the page can
/// have (`clean_path`), so it is never served.
const RECORD: &str = ".version.json";

/// One file of a version to publish: where it sits in the page, and its bytes.
pub struct NewFile {
    pub path: String,
    pub bytes: Vec<u8>,
}

/// One file of a stored version.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredFile {
    pub path: String,
    pub size: u64,
}

/// A stored version, as `.version.json` records it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Version {
    pub artifact: String,
    pub version: u32,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub files: Vec<StoredFile>,
    pub size: u64,
    pub ts: i64,
}

/// An artifact's id as Janus makes it: `a` and 16 hex digits. Anything else names no artifact, so
/// an id from a request is never a path of its own.
pub fn is_id(id: &str) -> bool {
    id.len() == 17 && id.starts_with('a') && id[1..].bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A path of a file in the page, checked and written with `/`: relative, each part a plain name
/// (not empty, not `.` or `..`, not hidden, no backslash or control characters).
pub fn clean_path(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.trim().trim_start_matches("./").split('/').collect();
    let plain =
        |p: &&str| !p.is_empty() && !p.starts_with('.') && !p.contains('\\') && !p.chars().any(char::is_control);
    (path.len() <= 300 && parts.iter().all(plain)).then(|| parts.join("/"))
}

/// Store a new version of `artifact` (a new artifact when `None`) under `root`, the run's
/// artifacts folder. The files must hold `index.html`; the version is the one after the newest.
/// A publish Janus refuses gives the reason in the words the agent reads.
pub fn publish(
    root: &Path,
    artifact: Option<&str>,
    title: &str,
    description: &str,
    files: Vec<NewFile>,
    lang: Lang,
) -> Result<std::result::Result<Version, String>> {
    let refuse = |why: String| Ok(Err(why));
    let title: String = title.trim().chars().take(MAX_TITLE).collect();
    if title.is_empty() {
        return refuse(lang.pick("title 不能为空", "title must not be empty").into());
    }
    let description: String = description.trim().chars().take(MAX_DESCRIPTION).collect();
    if files.len() > MAX_FILES {
        return refuse(tr!(lang, "一个版本最多 {MAX_FILES} 个文件", "A version has at most {MAX_FILES} files"));
    }
    let mut seen = std::collections::HashSet::new();
    let mut checked = vec![];
    let mut size = 0usize;
    for f in files {
        let Some(path) = clean_path(&f.path) else {
            let p = &f.path;
            return refuse(tr!(
                lang,
                "文件路径 {p} 不行：只能是相对路径，每一段不能为空、不能是 . 或 ..、不能以 . 开头",
                "The file path {p} is not allowed: it must be relative, and no part may be empty, . or .., or start with ."
            ));
        };
        // The disk may not tell case apart: two names that differ only in case are one file.
        if !seen.insert(path.to_lowercase()) {
            return refuse(tr!(lang, "文件 {path} 出现了两次", "The file {path} is given twice"));
        }
        if f.bytes.len() > MAX_FILE_BYTES {
            let mb = MAX_FILE_BYTES / 1024 / 1024;
            return refuse(tr!(lang, "文件 {path} 超过 {mb} MiB", "The file {path} is over {mb} MiB"));
        }
        size += f.bytes.len();
        checked.push((path, f.bytes));
    }
    if size > MAX_VERSION_BYTES {
        let mb = MAX_VERSION_BYTES / 1024 / 1024;
        return refuse(tr!(lang, "一个版本的文件加起来超过 {mb} MiB", "A version's files add up to over {mb} MiB"));
    }
    if !checked.iter().any(|(p, _)| p == ENTRY) {
        return refuse(tr!(lang, "没有页面 {ENTRY}", "There is no page {ENTRY}"));
    }
    let artifact = match artifact {
        Some(id) if is_id(id) && root.join(id).is_dir() => id.to_string(),
        Some(id) => {
            return refuse(tr!(
                lang,
                "没有 Artifact {id}：用 list_artifacts 看这里发布过的；新的不写 artifact",
                "There is no artifact {id}: list_artifacts shows those published here; leave artifact out for a new one"
            ));
        }
        None => format!("a{}", hex(&random_bytes::<8>()?)),
    };
    let dir = root.join(&artifact);
    std::fs::create_dir_all(&dir).with_context(|| format!("创建目录 {} 失败", dir.display()))?;
    let staging = dir.join(format!(".staging-{}", hex(&random_bytes::<8>()?)));
    let written = write_version(&staging, &checked, &artifact, &title, &description, size as u64);
    let placed = written.and_then(|mut record| place(&dir, &staging, &mut record).map(|()| record));
    if placed.is_err() {
        crate::layout::remove(&staging);
    }
    placed.map(Ok)
}

/// Write a version's files and its record into `staging`; the version's number is set when it is
/// placed.
fn write_version(
    staging: &Path,
    files: &[(String, Vec<u8>)],
    artifact: &str,
    title: &str,
    description: &str,
    size: u64,
) -> Result<Version> {
    for (path, bytes) in files {
        let file = staging.join(path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&file, bytes).with_context(|| format!("写入 {} 失败", file.display()))?;
    }
    let files = files.iter().map(|(p, b)| StoredFile { path: p.clone(), size: b.len() as u64 }).collect();
    Ok(Version {
        artifact: artifact.into(),
        version: 0,
        title: title.into(),
        description: description.into(),
        files,
        size,
        ts: now_ms(),
    })
}

/// Rename `staging` into the version after the newest of `dir`, with its record. Two publishes at
/// once both find the same newest; the one whose rename comes second tries the next number.
fn place(dir: &Path, staging: &Path, record: &mut Version) -> Result<()> {
    let mut n = newest(dir) + 1;
    loop {
        record.version = n;
        std::fs::write(staging.join(RECORD), serde_json::to_vec(record)?)?;
        match std::fs::rename(staging, dir.join(format!("v{n}"))) {
            Ok(()) => return Ok(()),
            Err(_) if dir.join(format!("v{n}")).exists() => n += 1,
            Err(e) => return Err(e).context("保存版本失败"),
        }
    }
}

/// The number of `dir`'s newest version, 0 without one.
fn newest(dir: &Path) -> u32 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_prefix('v')?.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
}

/// Every version of `artifact` under `root`, oldest first; none for an id Janus did not make.
pub fn versions(root: &Path, artifact: &str) -> Vec<Version> {
    if !is_id(artifact) {
        return vec![];
    }
    let dir = root.join(artifact);
    let mut out: Vec<Version> = (1..=newest(&dir))
        .filter_map(|n| std::fs::read(dir.join(format!("v{n}")).join(RECORD)).ok())
        .filter_map(|b| serde_json::from_slice(&b).ok())
        .collect();
    out.sort_by_key(|v| v.version);
    out
}

/// The newest version of every artifact under `root`, the one published last first.
pub fn latest(root: &Path) -> Vec<Version> {
    let mut out: Vec<Version> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| versions(root, e.file_name().to_str()?).pop())
        .collect();
    out.sort_by_key(|v| std::cmp::Reverse(v.ts));
    out
}

/// The file `path` of version `version` of `artifact`, when it is one of that version's files:
/// with links resolved, still inside the version's folder.
pub fn file(root: &Path, artifact: &str, version: u32, path: &str) -> Option<PathBuf> {
    let path = clean_path(path)?;
    if !is_id(artifact) {
        return None;
    }
    let dir = root.join(artifact).join(format!("v{version}")).canonicalize().ok()?;
    let real = dir.join(path).canonicalize().ok()?;
    (real.starts_with(&dir) && real.is_file()).then_some(real)
}

/// The content type a file of a page is served with, by its name.
pub fn content_type(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" | "md" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests;
