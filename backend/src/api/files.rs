//! The files a client shows for a run or a Solo, read through the service so that a client without this
//! Mac's disk (the Web app) shows the same: the run's Markdown documents and what they link to,
//! the images pasted into it, a subtask's diff file by file, and a runtime's install log. Each route
//! serves only what the run names (`view::docs`) or Janus stored for it; the rest of the disk,
//! and of Janus home, is refused (docs/operations/20261206-security_network.md#run_files).
// @project-doc docs/interfaces/20261031-http_api.md#run_files_read

use super::records::stored_record;
use super::setup::PathQuery;
use super::{ApiError, ApiResult, Body, Params, reply};
use crate::app::App;
use crate::store::db::RecordRow;
use axum::extract::{Path as UrlPath, State};
use axum::http::header;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// `path` with links resolved, when it is a file.
fn real_file(path: &Path) -> Result<PathBuf, ApiError> {
    match path.canonicalize() {
        Ok(p) if p.is_file() => Ok(p),
        _ => Err(ApiError::not_found("文件不存在")),
    }
}

/// `real` is inside `dir` (both with links resolved).
fn inside(real: &Path, dir: &Path) -> bool {
    dir.canonicalize().is_ok_and(|d| real.starts_with(d))
}

/// A file Janus stored for run `row` itself: an output or a diff of its subtasks (`outputs`), or
/// an image pasted into it (`attachment`).
fn stored_for(app: &App, row: &RecordRow, real: &Path, attachment: bool) -> bool {
    let layout = &app.cfg.layout;
    let ok = if attachment {
        crate::agent::record::is_attachment(layout, real)
    } else {
        crate::agent::record::is_output(layout, real)
    };
    ok && inside(real, &row.kind.dirs(layout, &row.id).data)
}

/// The document `path` of run `row`, when the client may read it: one of the run's Markdown
/// documents (`RecordView::docs`), or one of its outputs.
fn run_doc(app: &App, row: &RecordRow, path: &str) -> Result<PathBuf, ApiError> {
    let real = real_file(Path::new(path))?;
    if stored_for(app, row, &real, false) {
        return Ok(real);
    }
    let work = row.kind.dirs(&app.cfg.layout, &row.id).work;
    let docs = app.with_fold(&row.id, None, |f| f.docs(&work, &app.cfg.host_home))?.unwrap_or_default();
    let listed = docs.iter().any(|d| Path::new(&d.path).canonicalize().is_ok_and(|p| p == real));
    if !listed {
        return Err(ApiError::forbidden("只能读取这个任务交付、保存或提到的文档"));
    }
    own_in_home(app, row, &real)?;
    Ok(real)
}

/// In Janus home only what is the run's own: its working copy and what Janus stored for it.
fn own_in_home(app: &App, row: &RecordRow, real: &Path) -> Result<(), ApiError> {
    let layout = &app.cfg.layout;
    let own = inside(real, &row.kind.dirs(layout, &row.id).work)
        || stored_for(app, row, real, false)
        || stored_for(app, row, real, true);
    if inside(real, layout.home()) && !own {
        return Err(ApiError::forbidden("Janus home 里只能读这个任务自己的文件"));
    }
    Ok(())
}

fn text_reply(path: &Path) -> ApiResult {
    let text = std::fs::read_to_string(path).map_err(|_| ApiError::bad_request("这个文件不是文本"))?;
    Ok(([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], text).into_response())
}

/// One of the run's Markdown documents or outputs, as text.
// @project-doc docs/interfaces/20261031-http_api.md#run_files_read
pub(super) async fn doc(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<PathQuery>,
) -> ApiResult {
    let row = stored_record(&app, &id)?;
    text_reply(&run_doc(&app, &row, &q.path)?)
}

#[derive(Deserialize)]
pub(super) struct AssetQuery {
    doc: String,
    /// The file a link of the document leads to, resolved from the document's folder.
    path: String,
}

/// The images a document shows, by the type their name serves them as.
const DOCUMENT_IMAGES: [&str; 5] = ["image/png", "image/jpeg", "image/gif", "image/webp", "image/svg+xml"];

/// An image type a document shows, by its name.
fn image_type(path: &Path) -> Option<&'static str> {
    let served = super::content_type(path);
    DOCUMENT_IMAGES.contains(&served).then_some(served)
}

/// `%20` and the like in a link, decoded.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or(""), 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The link targets written in a Markdown text: `[a](target)`, `![a](target "title")`,
/// `[a](<target>)`, `[id]: target` and `<img src="target">`.
pub(crate) fn link_targets(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(i) = rest.find("](") {
        let after = &rest[i + 2..];
        let t = match after.strip_prefix('<') {
            Some(a) => a.split('>').next().unwrap_or(""),
            None => after.split(|c: char| c == ')' || c.is_whitespace()).next().unwrap_or(""),
        };
        out.push(t.to_string());
        rest = after;
    }
    for line in text.lines() {
        let l = line.trim_start();
        if l.starts_with('[')
            && let Some((_, t)) = l.split_once("]:")
        {
            out.extend(t.split_whitespace().next().map(|t| t.trim_matches(['<', '>']).to_string()));
        }
    }
    let mut rest = text;
    while let Some(i) = rest.find("src=") {
        let after = &rest[i + 4..];
        let q = after.chars().next().filter(|c| *c == '"' || *c == '\'');
        let t = match q {
            Some(q) => after[1..].split(q).next().unwrap_or(""),
            None => after.split(|c: char| c == '>' || c.is_whitespace()).next().unwrap_or(""),
        };
        out.push(t.to_string());
        rest = after;
    }
    out.retain(|t| !t.is_empty());
    out
}

/// Where link `target` of document `doc` leads: from the document's folder, `~` from the person's
/// `home`, `%20` and the like decoded, without a `#heading` or `?query`.
fn resolve(doc: &Path, target: &str, home: &Path) -> PathBuf {
    let t = decode(target.split(['#', '?']).next().unwrap_or(""));
    if t.starts_with("~/") {
        crate::base::util::expand_home(&t, home)
    } else if t.starts_with('/') {
        PathBuf::from(&t)
    } else {
        doc.parent().unwrap_or(Path::new("/")).join(&t)
    }
}

/// What a document links to or shows (`path`, resolved): an image, or another Markdown file.
/// Only what one of the document's links leads to; a Markdown file as text, an image as itself.
/// Nothing in Janus home but the run's own working copy and stored files.
// @project-doc docs/interfaces/20261031-http_api.md#run_files_read
pub(super) async fn doc_asset(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<AssetQuery>,
) -> ApiResult {
    let row = stored_record(&app, &id)?;
    let doc = run_doc(&app, &row, &q.doc)?;
    let real = real_file(Path::new(&q.path))?;
    let source = std::fs::read_to_string(&doc).unwrap_or_default();
    let linked = link_targets(&source)
        .iter()
        .any(|t| resolve(&doc, t, &app.cfg.host_home).canonicalize().is_ok_and(|p| p == real));
    if !linked {
        return Err(ApiError::forbidden("文档里没有链到这个文件"));
    }
    own_in_home(&app, &row, &real)?;
    if let Some(mime) = image_type(&real) {
        let bytes = std::fs::read(&real).map_err(anyhow::Error::from)?;
        return Ok(([(header::CONTENT_TYPE, mime)], bytes).into_response());
    }
    if crate::agent::view::docs::is_markdown(&real.to_string_lossy()) {
        return text_reply(&real);
    }
    Err(ApiError::forbidden("文档里只能打开图片和 Markdown 文件"))
}

/// An image pasted into the run's goal or one of its messages.
// @project-doc docs/interfaces/20261031-http_api.md#run_files_read
pub(super) async fn image(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<PathQuery>,
) -> ApiResult {
    let row = stored_record(&app, &id)?;
    let real = real_file(Path::new(&q.path))?;
    if !stored_for(&app, &row, &real, true) {
        return Err(ApiError::forbidden("只能读取这个任务里贴的图片"));
    }
    let bytes = std::fs::read(&real).map_err(anyhow::Error::from)?;
    let mime = crate::attachments::sniff(&bytes).map_or("application/octet-stream", |(m, _)| m);
    Ok(([(header::CONTENT_TYPE, mime)], bytes).into_response())
}

#[derive(Deserialize)]
pub(super) struct DiffQuery {
    path: String,
    /// Only the files whose path holds this, in any case.
    #[serde(default)]
    q: String,
    /// One file, by its id, with its hunks.
    file: Option<usize>,
}

/// The most files one reply lists; the rest are reached by a search (`q`).
const LISTED: usize = 500;
/// The lines of hunks a list brings along, from the first files; the others' come one by one.
const LISTED_LINES: usize = 4000;

/// A diff of the run (one subtask's, or the whole run's), file by file (`diff::read`): the first
/// `LISTED` files (of those matching `q`), with the hunks of the first ones up to `LISTED_LINES`
/// lines, or one file whole (`file`). Read on a blocking thread: a diff of a generated tree runs
/// to gigabytes.
// @project-doc docs/interfaces/20261031-http_api.md#run_files_read
pub(super) async fn diff(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<DiffQuery>,
) -> ApiResult {
    let row = stored_record(&app, &id)?;
    let real = real_file(Path::new(&q.path))?;
    if !stored_for(&app, &row, &real, false) {
        return Err(ApiError::forbidden("只能读取这个任务的 diff"));
    }
    let reply_body = super::blocking(move || {
        if let Some(want) = q.file {
            let file = read_diff(&real, |f| f.id == want)?.into_iter().find(|f| f.id == want);
            return Ok(json!({ "file": file.ok_or_else(|| ApiError::not_found("这个 diff 没有这个文件"))? }));
        }
        let needle = q.q.trim().to_lowercase();
        let listed = |path: &str| needle.is_empty() || path.to_lowercase().contains(&needle);
        let (mut matched, mut lines) = (0, 0);
        let files = read_diff(&real, |f| {
            if !listed(&f.path) {
                return false;
            }
            matched += 1;
            let take = matched <= LISTED && lines < LISTED_LINES;
            if take {
                lines += f.shown().count();
            }
            take
        })?;
        let total = files.len();
        let files: Vec<_> = files.into_iter().filter(|f| listed(&f.path)).collect();
        let matched = files.len();
        let files: Vec<_> = files.into_iter().take(LISTED).collect();
        Ok(json!({ "files": files, "total": total, "matched": matched }))
    })
    .await?;
    reply(reply_body)
}

/// The run's diff at `real`, read file by file (`diff::read`).
fn read_diff(
    real: &Path,
    take: impl FnMut(&crate::agent::run::model::diff::File) -> bool,
) -> Result<Vec<crate::agent::run::model::diff::File>, ApiError> {
    let file = std::fs::File::open(real).map_err(anyhow::Error::from)?;
    Ok(crate::agent::run::model::diff::read(std::io::BufReader::new(file), take).map_err(anyhow::Error::from)?)
}

#[derive(Deserialize)]
pub(super) struct ReviewBody {
    path: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    comments: Vec<crate::agent::run::model::diff::Comment>,
}

/// The comments of a review of one of the run's diffs, written as one message to an agent in the
/// run's language (`diff::message`); the client sends it as it sends any message. Only the files
/// the comments are on are kept while the diff is read.
// @project-doc docs/interfaces/20261031-http_api.md#run_files_read
pub(super) async fn review_message(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(b): Body<ReviewBody>,
) -> ApiResult {
    let row = stored_record(&app, &id)?;
    let real = real_file(Path::new(&b.path))?;
    if !stored_for(&app, &row, &real, false) {
        return Err(ApiError::forbidden("只能审阅这个任务的 diff"));
    }
    let output = app
        .with_fold(&id, None, |f| f.state.outputs.iter().find(|a| a.path == b.path).cloned())?
        .flatten()
        .ok_or_else(|| ApiError::not_found("这个任务没有这个 diff"))?;
    let lang = crate::base::lang::Lang::of_snapshot(&row.snapshot);
    let text = super::blocking(move || {
        let on: std::collections::HashSet<usize> = b.comments.iter().map(|c| c.line).collect();
        let files = read_diff(&real, |f| f.shown().any(|l| on.contains(&l.id)))?;
        let subject = (!output.subtask.is_empty()).then_some(output.subtask.as_str());
        Ok(crate::agent::run::model::diff::message(lang, subject, &output.name, &files, &b.comments, &b.summary))
    })
    .await?;
    reply(json!({ "text": text }))
}

/// What installing and updating one runtime printed (`logs/runtimes/<id>.log`).
// @project-doc docs/interfaces/20261031-http_api.md#run_files_read
pub(super) async fn runtime_log(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    if !crate::agent::runtimes::RUNTIMES.iter().any(|a| a.id == id) {
        return Err(ApiError::not_found(format!("没有这个运行组件：{id}")));
    }
    let path = app.cfg.layout.runtime_log(&id);
    if !path.is_file() {
        return Err(ApiError::not_found("还没有安装记录"));
    }
    text_reply(&path)
}

#[cfg(test)]
mod tests {
    /// A document shows the images a browser draws, by their name in any case; an icon or
    /// anything else is not one of them.
    #[test]
    fn a_document_shows_images_by_their_name() {
        let shown = |name: &str| super::image_type(std::path::Path::new(name));
        assert_eq!(shown("a.PNG"), Some("image/png"));
        assert_eq!(shown("a.jpg"), Some("image/jpeg"));
        assert_eq!(shown("a.jpeg"), Some("image/jpeg"));
        assert_eq!(shown("a.gif"), Some("image/gif"));
        assert_eq!(shown("a.webp"), Some("image/webp"));
        assert_eq!(shown("a.svg"), Some("image/svg+xml"));
        for other in ["favicon.ico", "a.pdf", "a.txt", "png"] {
            assert_eq!(shown(other), None, "{other}");
        }
    }
}
