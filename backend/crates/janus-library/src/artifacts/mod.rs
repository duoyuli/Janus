//! Artifacts: pages an agent publishes for the person (`publish_artifact`), an HTML page and the
//! files it uses, opened in the person's browser. Each publish is a new version that is never changed
//! afterwards, stored with the run (`RecordDirs::artifacts`): `<artifact>/v<n>/`, with what Janus
//! records of it in `v<n>/.version.json`. A version is written in a hidden folder beside it and
//! renamed into place whole, so a reader sees all of it or none of it.
//!
//! The files come with the call, from the version it is built on, or from the session's working
//! directory by a path the agent names (`source`): only a plain file inside it, none hidden, so a
//! folder the agent's own environment hides is not read through a publish.
//!
//! What the person and the agent say on a page is in `comments`, what its frame shows of them in `page`, what
//! the agent reads of them in `told`; a version's source, what changed since another and its exports are in
//! `looks`. None of these knows of Janus's sessions: who reads the comments is behind `comments::Reader`.

pub mod comments;
pub mod looks;
pub mod page;
pub mod told;

use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::sys::RealPath;
use janus_base::tr;
use janus_base::util::{hex, now_ms, random_bytes};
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

/// One file of a version to publish: where it sits in the page, and what is in it.
pub struct NewFile {
    pub path: String,
    pub content: Content,
}

/// What a publish gives of a file.
pub enum Content {
    /// The whole file.
    Whole(Vec<u8>),
    /// Passages of the version it is built on to replace, each on the text the ones before it left.
    Edits(Vec<Edit>),
}

/// One passage to replace: `old` must occur exactly once in the file.
pub struct Edit {
    pub old: String,
    pub new: String,
}

impl NewFile {
    pub fn whole(path: impl Into<String>, bytes: impl Into<Vec<u8>>) -> NewFile {
        NewFile { path: path.into(), content: Content::Whole(bytes.into()) }
    }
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
/// (not empty, not `.` or `..`, not hidden, no backslash or control characters, and one the system takes
/// for a file).
pub fn clean_path(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.trim().trim_start_matches("./").split('/').collect();
    let plain = |p: &&str| !p.starts_with('.') && !p.contains('\\') && janus_base::paths::is_file_name(p);
    (path.len() <= 300 && parts.iter().all(plain)).then(|| parts.join("/"))
}

/// The bytes of `from`, a file in `workdir` the agent names for a publish (`files[].from`), or why
/// it cannot be read, in words the agent can act on. A relative path is taken from `workdir`, an
/// absolute one must be inside it; no part may be `..` or hidden, and with links resolved the file
/// must still be inside `workdir`, not hidden, a plain file and at most `MAX_FILE_BYTES`, which is
/// checked before it is read. The file is opened by its resolved path: a part swapped for a link in
/// between is the agent's own doing, and the agent can read the file itself.
// @project-doc docs/operations/20261206-security_network.md#artifacts
pub fn source(workdir: &Path, from: &str, lang: Lang) -> std::result::Result<Vec<u8>, String> {
    let given = janus_base::paths::read(from.trim());
    let given = Path::new(&given);
    let not_allowed = || {
        tr!(
            lang,
            "from 的 {from} 不行：只能是工作目录里的文件，写相对工作目录的路径，不能有 .. 或以 . 开头的部分；隐藏的文件先复制到不隐藏的位置再发布",
            "from {from} is not allowed: it must be a file in the working directory, by its path from there, with no .. and no part starting with .; copy a hidden file somewhere not hidden first"
        )
    };
    let Ok(root) = workdir.real_path() else {
        return Err(lang
            .pick("这个会话没有工作目录，from 用不了", "This session has no working directory to read from")
            .into());
    };
    // An absolute path is the working directory's own, as given or as resolved, and the rest of it.
    let inside = if given.is_absolute() {
        given.strip_prefix(workdir).or_else(|_| given.strip_prefix(&root)).map_err(|_| not_allowed())?
    } else {
        given
    };
    if !plain_parts(inside) {
        return Err(not_allowed());
    }
    let Ok(real) = root.join(inside).real_path() else {
        return Err(tr!(lang, "工作目录里没有 {from}", "There is no {from} in the working directory"));
    };
    if !real.strip_prefix(&root).is_ok_and(plain_parts) {
        return Err(tr!(
            lang,
            "{from} 指到了工作目录外面或隐藏的位置：把文件复制到工作目录里不隐藏的位置再发布",
            "{from} leads outside the working directory or somewhere hidden: copy the file into the working directory, somewhere not hidden, first"
        ));
    }
    let meta = std::fs::metadata(&real).map_err(|e| tr!(lang, "读不了 {from}：{e}", "Cannot read {from}: {e}"))?;
    if !meta.is_file() {
        return Err(tr!(
            lang,
            "{from} 不是普通文件：目录里的文件要逐个写在 files 里",
            "{from} is not a plain file: give each file of a folder in files"
        ));
    }
    let mb = MAX_FILE_BYTES / 1024 / 1024;
    let over = || tr!(lang, "{from} 超过 {mb} MiB", "{from} is over {mb} MiB");
    if meta.len() > MAX_FILE_BYTES as u64 {
        return Err(over());
    }
    let cannot = |e: std::io::Error| tr!(lang, "读不了 {from}：{e}", "Cannot read {from}: {e}");
    let file = std::fs::File::open(&real).map_err(cannot)?;
    // What was opened is checked, not the path, which may have been swapped since. A hard link
    // cannot be told from the file it names, which may be outside the working directory or
    // hidden: a file with more than one name is not read.
    let opened = file.metadata().map_err(cannot)?;
    if !opened.is_file() || janus_base::sys::names_of(&file).map_err(cannot)? > 1 {
        return Err(tr!(
            lang,
            "{from} 有不止一个名字（硬链接），可能是工作目录外面或隐藏的文件：把内容复制成一个新文件再发布",
            "{from} has more than one name (a hard link) and may be a file outside the working directory or hidden: copy its content into a new file first"
        ));
    }
    // A file still being written may have grown since: read no more than one byte past the limit.
    let mut bytes = Vec::with_capacity(opened.len().min(MAX_FILE_BYTES as u64) as usize);
    std::io::Read::read_to_end(&mut std::io::Read::take(file, MAX_FILE_BYTES as u64 + 1), &mut bytes)
        .map_err(cannot)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(over());
    }
    Ok(bytes)
}

/// Whether `path` names something below a folder by plain names only: at least one, each not `..`,
/// not hidden, no root; `.` parts are skipped.
fn plain_parts(path: &Path) -> bool {
    use std::path::Component;
    let mut named = false;
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) if !name.to_string_lossy().starts_with('.') => named = true,
            _ => return false,
        }
    }
    named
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
// @project-doc docs/domains/20261209-artifacts.md#storage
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
                "没有 Artifact {id}：read_artifact 不写 artifact 就列出这里发布过的；新的不写 artifact",
                "There is no artifact {id}: read_artifact without artifact lists those published here; leave artifact out for a new one"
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
        let bytes = match f.content {
            Content::Whole(bytes) => bytes,
            Content::Edits(edits) => match edited(root, base.as_ref(), &path, &edits, lang) {
                Ok(text) => text.into_bytes(),
                Err(why) => return refuse(why),
            },
        };
        checked.push((path, bytes));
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
    // A change that did not come through (a field under another name, a file not yet written) must
    // not read as published.
    let as_before = |b: &Version| {
        let holds = |(path, bytes): &(String, Vec<u8>)| {
            file(root, &artifact, b.version, path).and_then(|f| std::fs::read(f).ok()).as_ref() == Some(bytes)
        };
        let described = description.is_empty() || description == b.description;
        title == b.title && described && b.files.len() == checked.len() && checked.iter().all(holds)
    };
    if let Some(b) = base.as_ref().filter(|b| as_before(b)) {
        return refuse(tr!(
            lang,
            "这一版和 v{} 完全一样，没有发布：要改的文件写在 html 或 files 里",
            "This version is the same as v{} and was not published: give the files to change in html or files",
            b.version
        ));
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
        janus_base::layout::remove(&staging);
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

/// The text of `path` in version `base`, the one the publish is built on, with each of `edits` made
/// in turn; the first that cannot be made says why.
fn edited(
    root: &Path,
    base: Option<&Version>,
    path: &str,
    edits: &[Edit],
    lang: Lang,
) -> std::result::Result<String, String> {
    let Some(b) = base else {
        return Err(tr!(
            lang,
            "文件 {path} 给的是 edits，新的 Artifact 没有上一版可改：给出整个文件，或写上要改的 artifact 和 base_version",
            "The file {path} gives edits, and a new artifact has no version to change: give the whole file, or the artifact to change with its base_version"
        ));
    };
    let (id, on) = (&b.artifact, b.version);
    let stored = file(root, id, on, path)
        .ok_or_else(|| tr!(lang, "{id} v{on} 没有文件 {path}", "{id} v{on} has no file {path}"))?;
    let mut text = std::fs::read_to_string(&stored).map_err(|_| {
        tr!(lang, "{path} 不是文本文件，不能用 edits 改", "{path} is not a text file, so edits cannot change it")
    })?;
    for (i, e) in edits.iter().enumerate() {
        let n = i + 1;
        if e.old.is_empty() {
            return Err(tr!(
                lang,
                "{path} 第 {n} 处的 old_text 是空的",
                "The old_text of replacement {n} in {path} is empty"
            ));
        }
        match text.matches(&e.old).count() {
            1 => text = text.replacen(&e.old, &e.new, 1),
            0 => {
                return Err(tr!(
                    lang,
                    "{path} 里找不到第 {n} 处的 old_text：先用 read_artifact 读一遍",
                    "The old_text of replacement {n} is not in {path}: read it with read_artifact first"
                ));
            }
            c => {
                return Err(tr!(
                    lang,
                    "第 {n} 处的 old_text 在 {path} 里出现了 {c} 次：多带一些上下文，让它只出现一次",
                    "The old_text of replacement {n} occurs {c} times in {path}: give more around it so it occurs once"
                ));
            }
        }
    }
    Ok(text)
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
    let mb = MAX_FILE_BYTES / 1024 / 1024;
    if let Some((path, _)) = files.iter().find(|(_, b)| b.len() > MAX_FILE_BYTES) {
        return Some(tr!(lang, "文件 {path} 超过 {mb} MiB", "The file {path} is over {mb} MiB"));
    }
    too_many(files.len(), files.iter().map(|(_, b)| b.len()).sum(), lang)
}

/// Why `count` files of `bytes` in all are too many for a version, if they are. A publish that
/// reads files from the working directory asks after each one, so it never reads far past the
/// limits before they refuse it.
pub fn too_many(count: usize, bytes: usize, lang: Lang) -> Option<String> {
    if count > MAX_FILES {
        return Some(tr!(lang, "一个版本最多 {MAX_FILES} 个文件", "A version has at most {MAX_FILES} files"));
    }
    let mb = MAX_VERSION_BYTES / 1024 / 1024;
    (bytes > MAX_VERSION_BYTES)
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
    match janus_base::sys::rename(staging, dir.join(format!("v{n}"))) {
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
    let dir = root.join(artifact).join(format!("v{version}")).real_path().ok()?;
    let real = dir.join(path).real_path().ok()?;
    (real.starts_with(&dir) && real.is_file()).then_some(real)
}

#[cfg(test)]
mod tests;
