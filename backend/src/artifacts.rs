//! Artifacts: pages an agent publishes for the person (`publish_artifact`), an HTML page and the
//! files it uses, opened in the person's browser. Each publish is a new version that is never changed
//! afterwards, stored with the run (`RunDirs::artifacts`): `<artifact>/v<n>/`, with what Janus
//! records of it in `v<n>/.version.json`. A version is written in a hidden folder beside it and
//! renamed into place whole, so a reader sees all of it or none of it.
//!
//! The files come with the call, or from the version it is built on, never from a path the agent
//! names: Janus does not read the disk on an agent's behalf, so a folder the agent's own
//! environment hides stays hidden.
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

/// What a publish asks for. A new version of an artifact is built on the version the agent last
/// read or published (`base`): the files it does not give are that version's, but for those in
/// `remove`.
pub struct Publish<'a> {
    pub artifact: Option<&'a str>,
    pub base: Option<u32>,
    /// Left empty, the page's `<title>`, or else the title of the version it is built on.
    pub title: &'a str,
    pub description: &'a str,
    pub files: Vec<NewFile>,
    pub remove: Vec<String>,
}

/// Store a new version of `p.artifact` (a new artifact when `None`) under `root`, the run's
/// artifacts folder. A new artifact's files must hold `index.html`; a new version is the one after
/// `p.base`, which must still be the newest, so two agents changing one page never write over each
/// other. A publish Janus refuses gives the reason in the words the agent reads.
pub fn publish(root: &Path, p: Publish, lang: Lang) -> Result<std::result::Result<Version, String>> {
    let refuse = |why: String| Ok(Err(why));
    let description: String = p.description.trim().chars().take(MAX_DESCRIPTION).collect();
    let (artifact, base) = match p.artifact {
        Some(id) if is_id(id) && root.join(id).is_dir() => {
            let newest = newest(&root.join(id));
            match p.base {
                Some(b) if b == newest => {}
                Some(b) => {
                    return refuse(tr!(
                        lang,
                        "{id} 已经有 v{newest}，你是在 v{b} 上改的：先用 read_artifact 读 v{newest}，在它上面改，免得盖掉别人的修改",
                        "{id} is at v{newest} already and you built on v{b}: read v{newest} with read_artifact and change that, so no one's changes are written over"
                    ));
                }
                None => {
                    return refuse(tr!(
                        lang,
                        "改 {id} 要写 base_version：你在哪一版上改的（发布或 read_artifact 给的版本号，现在最新的是 v{newest}）",
                        "To change {id} give base_version: the version you built on (as a publish or read_artifact gave it; the newest is v{newest})"
                    ));
                }
            }
            (id.to_string(), versions(root, id).pop())
        }
        Some(id) => {
            return refuse(tr!(
                lang,
                "没有 Artifact {id}：用 list_artifacts 看这里发布过的；新的不写 artifact",
                "There is no artifact {id}: list_artifacts shows those published here; leave artifact out for a new one"
            ));
        }
        None => (format!("a{}", hex(&random_bytes::<8>()?)), None),
    };
    let mut seen = std::collections::HashSet::new();
    let mut checked = vec![];
    for f in p.files {
        let Some(path) = clean_path(&f.path) else { return refuse(not_allowed(&f.path, lang)) };
        // The disk may not tell case apart: two names that differ only in case are one file.
        if !seen.insert(path.to_lowercase()) {
            return refuse(tr!(lang, "文件 {path} 出现了两次", "The file {path} is given twice"));
        }
        checked.push((path, f.bytes));
    }
    let mut removed = std::collections::HashSet::new();
    for r in &p.remove {
        let Some(path) = clean_path(r) else { return refuse(not_allowed(r, lang)) };
        let held = base.as_ref().is_some_and(|b| b.files.iter().any(|f| f.path.eq_ignore_ascii_case(&path)));
        if !held || seen.contains(&path.to_lowercase()) {
            return refuse(tr!(
                lang,
                "remove 里的 {path} 不行：只能删上一版有、这次又没给的文件",
                "{path} in remove is not allowed: only a file the version before has, and this publish does not give"
            ));
        }
        removed.insert(path.to_lowercase());
    }
    if let Some(b) = &base {
        for f in &b.files {
            let key = f.path.to_lowercase();
            if seen.contains(&key) || removed.contains(&key) {
                continue;
            }
            let from = file(root, &artifact, b.version, &f.path)
                .with_context(|| format!("{artifact} v{} 的 {} 不见了", b.version, f.path))?;
            checked.push((f.path.clone(), std::fs::read(&from)?));
        }
    }
    if let Some(why) = over_limits(&checked, lang) {
        return refuse(why);
    }
    let Some((_, page)) = checked.iter().find(|(p, _)| p == ENTRY) else {
        return refuse(tr!(lang, "没有页面 {ENTRY}", "There is no page {ENTRY}"));
    };
    let title = match p.title.trim() {
        "" => page_title(&String::from_utf8_lossy(page)).or_else(|| base.as_ref().map(|b| b.title.clone())),
        t => Some(t.to_string()),
    };
    let title: String = title.unwrap_or_default().chars().take(MAX_TITLE).collect();
    if title.is_empty() {
        return refuse(
            lang.pick(
                "要有标题：写 title，或者在页面里写 <title>",
                "It needs a title: give title, or a <title> in the page",
            )
            .into(),
        );
    }
    let size = checked.iter().map(|(_, b)| b.len() as u64).sum();
    let dir = root.join(&artifact);
    std::fs::create_dir_all(&dir).with_context(|| format!("创建目录 {} 失败", dir.display()))?;
    let staging = dir.join(format!(".staging-{}", hex(&random_bytes::<8>()?)));
    let written = write_version(&staging, &checked, &artifact, &title, &description, size);
    let placed = written.and_then(|mut record| {
        place(&dir, &staging, &mut record, base.as_ref().map(|b| b.version)).map(|ok| ok.then_some(record))
    });
    if !matches!(placed, Ok(Some(_))) {
        crate::layout::remove(&staging);
    }
    match placed? {
        Some(v) => Ok(Ok(v)),
        None => refuse(tr!(
            lang,
            "{artifact} 刚有了新的版本：先用 read_artifact 读最新的，在它上面改",
            "{artifact} just got a newer version: read the newest with read_artifact and change that"
        )),
    }
}

/// Why `path` cannot be a file of a page.
fn not_allowed(path: &str, lang: Lang) -> String {
    tr!(
        lang,
        "文件路径 {path} 不行：只能是相对路径，每一段不能为空、不能是 . 或 ..、不能以 . 开头",
        "The file path {path} is not allowed: it must be relative, and no part may be empty, . or .., or start with ."
    )
}

/// Why a version with these files is too big, if it is.
fn over_limits(files: &[(String, Vec<u8>)], lang: Lang) -> Option<String> {
    if files.len() > MAX_FILES {
        return Some(tr!(lang, "一个版本最多 {MAX_FILES} 个文件", "A version has at most {MAX_FILES} files"));
    }
    let mb = MAX_FILE_BYTES / 1024 / 1024;
    if let Some((path, _)) = files.iter().find(|(_, b)| b.len() > MAX_FILE_BYTES) {
        return Some(tr!(lang, "文件 {path} 超过 {mb} MiB", "The file {path} is over {mb} MiB"));
    }
    let mb = MAX_VERSION_BYTES / 1024 / 1024;
    (files.iter().map(|(_, b)| b.len()).sum::<usize>() > MAX_VERSION_BYTES)
        .then(|| tr!(lang, "一个版本的文件加起来超过 {mb} MiB", "A version's files add up to over {mb} MiB"))
}

/// The text of a page's `<title>`, its spaces folded and the common entities read.
pub fn page_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let open = lower.find("<title")?;
    let start = open + lower[open..].find('>')? + 1;
    let end = start + lower[start..].find("</title")?;
    let text = html[start..end].split_whitespace().collect::<Vec<_>>().join(" ");
    let text = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")]
        .iter()
        .fold(text, |t, (from, to)| t.replace(from, to));
    (!text.is_empty()).then_some(text)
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

/// Rename `staging` into the version after the newest of `dir`, with its record. Two new
/// artifacts' first versions cannot meet; for a new version of one, the version after `base` is
/// the only one it may take, and `false` says another publish took it first.
fn place(dir: &Path, staging: &Path, record: &mut Version, base: Option<u32>) -> Result<bool> {
    let n = base.unwrap_or_else(|| newest(dir)) + 1;
    record.version = n;
    std::fs::write(staging.join(RECORD), serde_json::to_vec(record)?)?;
    match std::fs::rename(staging, dir.join(format!("v{n}"))) {
        Ok(()) => Ok(true),
        Err(_) if dir.join(format!("v{n}")).exists() => Ok(false),
        Err(e) => Err(e).context("保存版本失败"),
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
