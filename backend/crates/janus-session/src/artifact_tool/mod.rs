//! Artifacts on the `janus` server: an agent publishes a page for the person
//! (`publish_artifact`, `edit_artifact`), finds and reads what was published in its run
//! (`list_artifacts`, `read_artifact`), and what the person leaves on a version's page (comments
//! and forms) comes back to the session that published it as one message. Every holder's sessions
//! have them, a goal run's and a Solo's alike, served beside its own tools (`artifact_call`). What
//! is stored, and how, is `janus_library::artifacts`; the page's frame is the service's
//! (`api::artifacts`).

use crate::Holder;
use crate::Sessions;
use crate::action::ActionRequest;
use crate::action::By;
use crate::action::RecordAction;
use crate::action::Refused;
use crate::action::SessionTarget;
use anyhow::Result;
use anyhow::anyhow;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::text::one_line;
use janus_base::tr;
use janus_base::wire_enum;
use janus_kernel::records::RecordsDb;
use janus_library::artifacts::{self as store, NewFile, Publish, Version};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::log::ev;
use janus_model::session::SessionKey;
use janus_model::tools::{Tools, act_hints, read_hints};
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;
use std::path::Path;

wire_enum! {
    /// A tool every caller but a consolidation has: publishing pages for the person.
    pub enum ArtifactTool {
        PublishArtifact = "publish_artifact",
        EditArtifact = "edit_artifact",
        ListArtifacts = "list_artifacts",
        ReadArtifact = "read_artifact",
    }
}

/// How much of a file `read_artifact` gives back at once.
const READ_CHARS: usize = 200_000;
/// What one send of comments from a page may hold: comments (written ones and forms), a written
/// comment's characters, and a form's JSON.
const MAX_COMMENTS: usize = 50;
const MAX_COMMENT_CHARS: usize = 4000;
const MAX_FORM_BYTES: usize = 64 * 1024;

impl ArtifactTool {
    /// The lines `initialize` says of these tools: when to publish comes first, so an agent that
    /// only reads the server's instructions knows the tool is there.
    pub const LINES: &[(&str, &str)] = &[
        (
            "publish_artifact：要交给用户一页能看、能点的东西（报告、图表、交互原型、对比表），或者要用户填一份表单时，把 HTML 发布成 Artifact，页面在用户的浏览器里打开；用户在页面上写的评论和填的表单会一起作为一条消息发给你。改了再发布同一个 artifact 得到新版本。",
            "publish_artifact: when you have something for the person to look at or click through (a report, a chart, an interactive prototype, a comparison), or a form for them to fill in, publish it as an HTML artifact; it opens in their browser, and the comments they write on the page and the forms they fill in come to you together as one message. Publish the same artifact again for a new version.",
        ),
        (
            "edit_artifact、list_artifacts、read_artifact：改几处文字出新版本，看这里发布过的 Artifacts，读某个版本。",
            "edit_artifact, list_artifacts, read_artifact: change a few passages for a new version, see the artifacts published here, and read a version.",
        ),
    ];

    /// What `tools/list` says about the tool, in `lang`.
    // @project-doc docs/interfaces/20261031-board_mcp.md#artifact_tools
    pub fn definition(self, lang: Lang) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        let s = |zh, en| json!({ "type": "string", "description": lang.pick(zh, en) });
        let n = |zh, en| json!({ "type": "integer", "minimum": 1, "description": lang.pick(zh, en) });
        let artifact = s(
            "Artifact 的 id（发布时返回的，或 list_artifacts 列出的）。",
            "The artifact's id (as a publish returned it, or list_artifacts lists it).",
        );
        let base = n(
            "你在哪一版上改的：发布或 read_artifact 给的版本号。它已经不是最新的时这次不发布，免得盖掉别人的修改。",
            "The version you built on, as a publish or read_artifact gave it. When it is no longer the newest nothing is published, so no one's changes are written over.",
        );
        let description =
            s("一两句话写这一版是什么、改了什么。", "A sentence or two on what this version is, or what changed.");
        let mut d = match self {
            ArtifactTool::PublishArtifact => json!({
                "description": t(
                    "把一页 HTML 发布成 Artifact 交给用户：页面在用户的浏览器里打开，对话里也有一张卡片。适合报告、图表、交互原型、对比表这类要看、要点的东西，也适合要用户填的东西。用户可以在页面上点选位置写评论；页面里的 <form data-janus=\"表单名\"> 提交时不离开页面，填的内容和评论攒在一起，用户点「发给 Agent」后作为一条消息发给你。\n\nhtml 是完整的页面；它用到的 CSS、JS、图片放进 files，按相对路径引用（不以 / 开头），也可以从 CDN 加载。脚本生成的大页面、图片，用 files 的 from 从工作目录读（整页写成 {\"path\": \"index.html\", \"from\": \"report/index.html\"}），不要把内容贴进参数。页面在沙箱里运行，localStorage 和 cookie 用不了：要记住用户的操作，用 janus.save(值) 和 await janus.load()；不是表单的结果（选中的方案、排好的顺序）用 janus.submit(数据, 名字) 交上来，同样攒着等用户发出。\n\n每次发布是一个新版本，旧版本不变。改已发布的 Artifact 写上 artifact 和 base_version，只给改了的文件：没给的沿用上一版，remove 列出要删的；只改几处文字用 edit_artifact。单个文件不超过 16 MiB，一个版本不超过 64 MiB、255 个文件。",
                    "Publish an HTML page as an artifact for the person: it opens in their browser, and a card shows it in the conversation. For things to look at or click through (reports, charts, interactive prototypes, comparisons) and for things for them to fill in. They can pick a spot on the page and comment on it; a <form data-janus=\"form name\"> in the page is kept when submitted, without leaving the page, together with the comments, and when they press Send to Agent it all comes to you as one message.\n\nhtml is the whole page; the CSS, JS and images it uses go in files, referenced by relative path (not starting with /), or load from a CDN. A large page or an image a script made is read from the working directory with from in files (the whole page as {\"path\": \"index.html\", \"from\": \"report/index.html\"}); do not paste its content into the call. The page runs in a sandbox without localStorage or cookies: to remember what the person did, use janus.save(value) and await janus.load(); hand in a result that is not a form (the option they picked, the order they set) with janus.submit(data, name), kept the same way until they send it.\n\nEach publish is a new version and older ones stay as they were. To change a published artifact give its artifact and base_version, with only the files that changed: the others are kept from the version before, and remove names those to drop; to change a few passages use edit_artifact. At most 16 MiB a file, 64 MiB and 255 files a version."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "title": s("标题，用户在卡片上看到的。不写时用页面的 <title>，改版时沿用上一版的。", "Its title, as the person sees it on the card. Left out, the page's <title>, or for a new version the one before's."),
                    "description": description,
                    "artifact": s("要出新版本的 Artifact 的 id（发布时返回的，或 list_artifacts 列出的）。新的不写。", "The id of the artifact to publish a new version of (as a publish returned it, or list_artifacts lists it). Leave out for a new one."),
                    "base_version": base,
                    "html": s("页面的完整 HTML，存为 index.html。新的 Artifact 要给它，或在 files 里给 index.html；改版时不给就沿用上一版的。", "The page's whole HTML, stored as index.html. A new artifact needs it, or index.html in files; a new version without it keeps the one before's."),
                    "files": { "type": "array", "description": t("页面用到的其他文件（也可以是 index.html 本身），改版时只给改了的。", "The other files the page uses (index.html itself too); for a new version, only those that changed."), "items": { "type": "object", "properties": {
                        "path": s("相对路径，如 css/site.css。", "Its relative path, like css/site.css."),
                        "text": s("文本文件的内容。", "A text file's content."),
                        "base64": s("二进制文件（图片、字体）的内容，base64。", "A binary file's content (an image, a font), in base64."),
                        "from": s("工作目录里的文件，按原样读：相对工作目录的路径，不能有 .. 或以 . 开头的部分。text、base64、from 只给一个。", "A file in the working directory, read as it is: its path from there, with no .. and no part starting with .. Give one of text, base64 and from.")
                    }, "required": ["path"] } },
                    "remove": { "type": "array", "items": { "type": "string" }, "description": t("改版时要删掉的上一版的文件，写相对路径。", "For a new version: the files of the version before to drop, by relative path.") }
                } },
                "annotations": act_hints()
            }),
            ArtifactTool::EditArtifact => json!({
                "description": t(
                    "在已发布的版本上改几处文字，发布成新版本：每处 old_text 在文件里只能出现一次，按顺序替换；别的文件原样沿用。有一处找不到或不止一处，整次不发布。改得多就用 publish_artifact 给出整个文件。",
                    "Change a few passages of a published version and publish it as a new version: each old_text must occur exactly once in the file, and they are replaced in order; the other files are kept as they are. If one is missing or occurs more than once, nothing is published. For larger changes give the whole file to publish_artifact."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "artifact": artifact,
                    "base_version": base,
                    "path": s("要改的文件，不写是 index.html。", "The file to change; index.html when left out."),
                    "edits": { "type": "array", "minItems": 1, "description": t("要做的替换。", "The replacements."), "items": { "type": "object", "properties": {
                        "old_text": s("要替换的原文，带上足够的上下文，让它在文件里只出现一次。", "The text to replace, with enough around it to occur once in the file."),
                        "new_text": s("换成的文字；空的就是删掉。", "What takes its place; empty deletes it.")
                    }, "required": ["old_text", "new_text"] } },
                    "description": description
                }, "required": ["artifact", "base_version", "edits"] },
                "annotations": act_hints()
            }),
            ArtifactTool::ListArtifacts => json!({
                "description": t(
                    "列出这里发布过的 Artifacts：每个的 id、最新的版本、标题、说明和文件。",
                    "List the artifacts published here: each one's id, newest version, title, description and files."
                ),
                "inputSchema": { "type": "object", "properties": {} },
                "annotations": read_hints()
            }),
            ArtifactTool::ReadArtifact => json!({
                "description": t(
                    "读一个 Artifact 的一个版本：先是标题、版本和文件清单，再是一个文本文件的内容，默认是最新版本的 index.html。文件长时按行分段读。改之前先读，改的时候把读到的版本号写进 base_version。",
                    "Read a version of an artifact: its title, version and files, then one text file's content, by default the newest version's index.html. Read a long file in parts, by line. Read before changing it, and give the version you read as base_version."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "artifact": artifact,
                    "version": n("版本号，不写是最新的。", "The version; the newest when left out."),
                    "path": s("文件的相对路径，不写是 index.html。", "The file's relative path; index.html when left out."),
                    "offset": n("从第几行读起，从 1 数，不写是 1。", "The first line to read, counted from 1; 1 when left out."),
                    "limit": n("最多读几行，不写是读得下的全部。", "The most lines to read; as many as fit when left out.")
                }, "required": ["artifact"] },
                "annotations": read_hints()
            }),
        };
        d["name"] = json!(self.as_str());
        d
    }
}

/// The files a publish gives: the page when it has one, then each other file's text, base64, or
/// the file `from` names in the session's working directory `workdir`. Past a version's limits it
/// stops at once, before reading any more files.
fn new_files(args: &Value, workdir: &Path, lang: Lang) -> std::result::Result<Vec<NewFile>, String> {
    let mut files = vec![];
    match args["html"].as_str() {
        Some(h) if h.trim().is_empty() => return Err(lang.pick("html 不能是空的", "html must not be empty").into()),
        Some(h) => files.push(NewFile { path: store::ENTRY.into(), bytes: h.as_bytes().to_vec() }),
        None => {}
    }
    let mut total = files.iter().map(|f| f.bytes.len()).sum();
    for f in args["files"].as_array().into_iter().flatten() {
        let path = f["path"].as_str().unwrap_or("").to_string();
        let bytes = match (f["text"].as_str(), f["base64"].as_str(), f["from"].as_str()) {
            (Some(text), None, None) => text.as_bytes().to_vec(),
            (None, Some(b64), None) => STANDARD.decode(b64.trim()).map_err(|_| {
                tr!(lang, "文件 {path} 的 base64 不是有效的", "The base64 of the file {path} is not valid")
            })?,
            (None, None, Some(from)) => store::source(workdir, from, lang)?,
            _ => {
                return Err(tr!(
                    lang,
                    "文件 {path} 要给 text、base64、from 中的一个",
                    "The file {path} needs one of text, base64 and from"
                ));
            }
        };
        total += bytes.len();
        files.push(NewFile { path, bytes });
        if let Some(why) = store::too_many(files.len(), total, lang) {
            return Err(why);
        }
    }
    Ok(files)
}

/// `text` with each of `args["edits"]` made in turn; the first that cannot be made says why.
fn edited(text: &str, path: &str, args: &Value, lang: Lang) -> std::result::Result<String, String> {
    let edits = args["edits"].as_array().filter(|e| !e.is_empty());
    let edits =
        edits.ok_or_else(|| lang.pick("edits 至少要有一处", "edits needs at least one replacement").to_string())?;
    let mut out = text.to_string();
    for (i, e) in edits.iter().enumerate() {
        let n = i + 1;
        let (Some(old), Some(new)) = (e["old_text"].as_str(), e["new_text"].as_str()) else {
            return Err(tr!(lang, "第 {n} 处要给 old_text 和 new_text", "Replacement {n} needs old_text and new_text"));
        };
        if old.is_empty() {
            return Err(tr!(lang, "第 {n} 处的 old_text 是空的", "The old_text of replacement {n} is empty"));
        }
        match out.matches(old).count() {
            1 => out = out.replacen(old, new, 1),
            0 => {
                return Err(tr!(
                    lang,
                    "第 {n} 处的 old_text 在 {path} 里找不到：先用 read_artifact 读一遍",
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
    Ok(out)
}

/// One version as `list_artifacts` and a publish's answer read it.
fn version_line(v: &Version, lang: Lang) -> String {
    let files = v.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>().join(", ");
    let about = if v.description.is_empty() { String::new() } else { format!("\n  {}", v.description) };
    tr!(
        lang,
        "- {} v{}「{}」{about}\n  文件：{files}",
        "- {} v{} \"{}\"{about}\n  Files: {files}",
        v.artifact,
        v.version,
        v.title
    )
}

/// What `read_artifact` says first of version `v` (`newest` being the artifact's newest): its
/// title and version, and its files with their sizes.
fn version_head(v: &Version, newest: u32, lang: Lang) -> String {
    let files = v
        .files
        .iter()
        .map(|f| format!("{}（{}）", f.path, janus_base::text::file_size(f.size)))
        .collect::<Vec<_>>()
        .join(lang.pick("、", ", "));
    let at = if v.version == newest {
        lang.pick("（最新）", " (the newest)").to_string()
    } else {
        tr!(lang, "（最新的是 v{newest}）", " (the newest is v{newest})")
    };
    tr!(lang, "「{}」{} v{}{at}\n文件：{files}", "\"{}\" {} v{}{at}\nFiles: {files}", v.title, v.artifact, v.version)
}

/// Lines `offset` on of `text` (from 1), at most `limit` of them and no more than `READ_CHARS`
/// characters (one line at least), with where they sit in the file and where to go on.
fn lines_from(text: &str, path: &str, offset: usize, limit: Option<usize>, lang: Lang) -> String {
    let all: Vec<&str> = text.lines().collect();
    let total = all.len();
    if total == 0 {
        return tr!(lang, "{path} 是空的。", "{path} is empty.");
    }
    let first = offset.clamp(1, total);
    let mut taken = vec![];
    let mut chars = 0;
    for line in all.iter().skip(first - 1).take(limit.unwrap_or(usize::MAX).max(1)) {
        chars += line.chars().count() + 1;
        if chars > READ_CHARS && !taken.is_empty() {
            break;
        }
        taken.push(*line);
    }
    let last = first + taken.len() - 1;
    let mut out =
        tr!(lang, "{path}，第 {first}–{last} 行，共 {total} 行：", "{path}, lines {first}–{last} of {total}:");
    out.push('\n');
    out.push_str(&clip(&taken.join("\n"), READ_CHARS));
    if last < total {
        let (more, next) = (total - last, last + 1);
        out.push_str(&tr!(
            lang,
            "\n\n……还有 {more} 行：offset 写 {next} 接着读。",
            "\n\n… {more} more lines: give offset {next} to go on."
        ));
    }
    out
}

/// One comment the person left on a page, as its frame sends it (`POST /artifact/…`): words written
/// on a spot of the page or on the whole of it (`kind` `comment`), or what a form of the page handed
/// in (`form`). The frame lists both as comments.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PageComment {
    #[serde(rename = "comment")]
    Text {
        text: String,
        #[serde(default)]
        anchor: Option<Anchor>,
    },
    Form {
        #[serde(default)]
        label: String,
        data: Value,
    },
}

/// Where on a page a comment is: the element's CSS selector, the words picked out, and the
/// element's opening HTML.
#[derive(Debug, Default, Deserialize)]
pub struct Anchor {
    #[serde(default)]
    pub selector: String,
    #[serde(default)]
    pub quote: String,
    #[serde(default)]
    pub html: String,
}

/// Why a send of comments cannot go, if it cannot.
fn comments_refused(comments: &[PageComment]) -> Option<String> {
    if comments.is_empty() {
        return Some("没有要发的评论或表单".into());
    }
    if comments.len() > MAX_COMMENTS {
        return Some(format!("一次最多发 {MAX_COMMENTS} 条"));
    }
    comments.iter().find_map(|n| match n {
        PageComment::Text { text, .. } if text.trim().is_empty() => Some("评论不能是空的".to_string()),
        PageComment::Text { text, .. } if text.chars().count() > MAX_COMMENT_CHARS => {
            Some(format!("一条评论最多 {MAX_COMMENT_CHARS} 个字"))
        }
        PageComment::Form { data, .. } if serde_json::to_vec(data).map_or(0, |b| b.len()) > MAX_FORM_BYTES => {
            Some(format!("一份表单最多 {} KB", MAX_FORM_BYTES / 1024))
        }
        _ => None,
    })
}

/// The message the comments on `title` (`artifact` v`version`) is to the agent: what came,
/// then each comment with where it is, and each form with what was filled in.
fn comments_message(title: &str, artifact: &str, version: u32, comments: &[PageComment], lang: Lang) -> String {
    let written = comments.iter().filter(|n| matches!(n, PageComment::Text { .. })).count();
    let forms = comments.len() - written;
    let what = match (written, forms) {
        (c, 0) => tr!(lang, "{c} 条评论", "{c} comment(s)"),
        (0, f) => tr!(lang, "{f} 份表单", "{f} form(s)"),
        (c, f) => tr!(lang, "{c} 条评论和 {f} 份表单", "{c} comment(s) and {f} form(s)"),
    };
    let mut out = tr!(
        lang,
        "用户在你发布的 Artifact「{title}」（{artifact} v{version}）的页面上发来 {what}：",
        "The person sent {what} from the page of the artifact you published, \"{title}\" ({artifact} v{version}):"
    );
    let mut c = 0;
    for comment in comments {
        out.push_str("\n\n");
        match comment {
            PageComment::Text { text, anchor } => {
                c += 1;
                match anchor.as_ref().filter(|a| !a.selector.trim().is_empty()) {
                    None => out.push_str(&tr!(lang, "评论 {c} · 整个页面", "Comment {c} · the whole page")),
                    Some(a) => {
                        let at = one_line(&a.selector, 300);
                        out.push_str(&tr!(lang, "评论 {c} · 在 `{at}` 上", "Comment {c} · on `{at}`"));
                        if !a.quote.trim().is_empty() {
                            let quote = one_line(&a.quote, 500);
                            out.push_str(&tr!(lang, "，选中了「{quote}」", ", picking out \"{quote}\""));
                        }
                        if !a.html.trim().is_empty() {
                            let html = one_line(&a.html, 400);
                            out.push_str(&tr!(lang, "\n元素：`{html}`", "\nElement: `{html}`"));
                        }
                    }
                }
                out.push('\n');
                out.push_str(text.trim());
            }
            PageComment::Form { label, data } => {
                let label = one_line(label, 120);
                if label.is_empty() {
                    out.push_str(lang.pick("表单", "Form"));
                } else {
                    out.push_str(&tr!(lang, "表单「{label}」", "Form \"{label}\""));
                }
                let body = serde_json::to_string_pretty(data).unwrap_or_default();
                out.push_str(&format!("\n```json\n{body}\n```"));
            }
        }
    }
    out
}

impl Sessions {
    /// Tool `name` called by the session at `seat` of `h`, which has `tools`, when it is an
    /// artifact tool; `None` when it is not one. A session without the artifacts is told there is
    /// no such tool.
    pub fn artifact_call<H: Holder + ?Sized>(
        &self,
        h: &H,
        seat: &SessionKey,
        tools: Tools,
        name: &str,
        args: &Value,
    ) -> Option<std::result::Result<String, String>> {
        let tool = ArtifactTool::parse(name)?;
        Some(match tools.artifacts {
            true => self.artifact_tool(h, seat, tool, args),
            false => Err(crate::mcp::no_such_tool(h.hub().lang, name)),
        })
    }

    /// Run one of the artifact tools for the session at `seat`; its error is the text the agent
    /// reads.
    // @project-doc docs/domains/20261209-artifacts.md#artifact_tools
    fn artifact_tool<H: Holder + ?Sized>(
        &self,
        h: &H,
        seat: &SessionKey,
        tool: ArtifactTool,
        args: &Value,
    ) -> std::result::Result<String, String> {
        let lang = h.hub().lang;
        let root = self.dirs(h).artifacts();
        let base = args["base_version"].as_u64().map(|n| n as u32);
        let description = args["description"].as_str().unwrap_or("");
        match tool {
            ArtifactTool::PublishArtifact => {
                let remove = args["remove"].as_array().into_iter().flatten();
                let p = Publish {
                    artifact: args["artifact"].as_str().map(str::trim).filter(|a| !a.is_empty()),
                    base,
                    title: args["title"].as_str().unwrap_or(""),
                    description,
                    files: new_files(args, &h.hub().workdir, lang)?,
                    remove: remove.filter_map(|r| r.as_str().map(String::from)).collect(),
                };
                self.publish_artifact(h, seat, p)
            }
            ArtifactTool::EditArtifact => {
                let artifact = args["artifact"].as_str().unwrap_or("").trim();
                let path = args["path"].as_str().map(str::trim).filter(|p| !p.is_empty()).unwrap_or(store::ENTRY);
                let Some(on) = base else {
                    return Err(lang.pick("要写 base_version", "base_version is needed").into());
                };
                let file = store::file(&root, artifact, on, path).ok_or_else(|| {
                    tr!(lang, "{artifact} v{on} 没有文件 {path}", "{artifact} v{on} has no file {path}")
                })?;
                let text = std::fs::read_to_string(&file)
                    .map_err(|_| tr!(lang, "{path} 不是文本文件", "{path} is not a text file"))?;
                let text = edited(&text, path, args, lang)?;
                let files = vec![NewFile { path: path.into(), bytes: text.into_bytes() }];
                let p = Publish { artifact: Some(artifact), base, title: "", description, files, remove: vec![] };
                self.publish_artifact(h, seat, p)
            }
            ArtifactTool::ListArtifacts => {
                let all = store::latest(&root);
                if all.is_empty() {
                    return Ok(lang
                        .pick("这里还没有发布过 Artifact。", "No artifact has been published here yet.")
                        .into());
                }
                Ok(all.iter().map(|v| version_line(v, lang)).collect::<Vec<_>>().join("\n"))
            }
            ArtifactTool::ReadArtifact => {
                let artifact = args["artifact"].as_str().unwrap_or("").trim();
                let versions = store::versions(&root, artifact);
                let Some(newest) = versions.last().map(|v| v.version) else {
                    return Err(tr!(lang, "没有 Artifact {artifact}", "There is no artifact {artifact}"));
                };
                let version = args["version"].as_u64().map_or(newest, |n| n as u32);
                let v = versions
                    .iter()
                    .find(|v| v.version == version)
                    .ok_or_else(|| tr!(lang, "{artifact} 没有 v{version}", "{artifact} has no v{version}"))?;
                let path = args["path"].as_str().map(str::trim).filter(|p| !p.is_empty()).unwrap_or(store::ENTRY);
                let file = store::file(&root, artifact, version, path)
                    .ok_or_else(|| tr!(lang, "v{version} 没有文件 {path}", "v{version} has no file {path}"))?;
                let text = std::fs::read_to_string(&file)
                    .map_err(|_| tr!(lang, "{path} 不是文本文件", "{path} is not a text file"))?;
                let offset = args["offset"].as_u64().map_or(1, |n| n as usize);
                let limit = args["limit"].as_u64().map(|n| n as usize);
                Ok(format!("{}\n\n{}", version_head(v, newest, lang), lines_from(&text, path, offset, limit, lang)))
            }
        }
    }

    /// Store a version, then put its card in the session's conversation (`artifact.published`).
    fn publish_artifact<H: Holder + ?Sized>(
        &self,
        h: &H,
        seat: &SessionKey,
        p: Publish,
    ) -> std::result::Result<String, String> {
        let lang = h.hub().lang;
        let root = self.dirs(h).artifacts();
        let v = store::publish(&root, p, lang).map_err(|e| format!("{e:#}"))??;
        let e = ev(
            EventKind::ArtifactPublished,
            Actor::of(seat.who()),
            format!("发布了 Artifact「{}」v{}", v.title, v.version),
        )
        .data(json!({
            "artifact": v.artifact, "version": v.version, "title": v.title, "description": v.description,
            "files": v.files.len(), "size": v.size,
        }))
        .in_session(seat);
        self.emit_kept(h, e).ok_or_else(|| tr!(lang, "没能记下这一版", "Could not record this version"))?;
        Ok(tr!(
            lang,
            "已发布，用户在对话里看到它的卡片，页面在用户的浏览器里打开：\n{}\n要改就带上 artifact 和 base_version（这一版是 v{}）再发布，或用 edit_artifact。用户在页面上写的评论和填的表单会作为一条消息发给你。",
            "Published; the person sees its card in the conversation, and the page opens in their browser:\n{}\nTo change it, publish again with its artifact and base_version (this is v{}), or use edit_artifact. The comments the person writes on the page and the forms they fill in come to you as one message.",
            version_line(&v, lang),
            v.version
        ))
    }

    /// What the person left on version `version` of `artifact`'s page (`POST /artifact/…`): their
    /// comments and the forms they filled in, as one message to the session that published it,
    /// the same as a message typed in its conversation; the caller sends it as the person's action.
    // @project-doc docs/domains/20261209-artifacts.md#comments
    pub fn artifact_comments(
        &self,
        run_id: &str,
        artifact: &str,
        version: u32,
        comments: &[PageComment],
    ) -> Result<ActionRequest, Refused> {
        let Some(row) = self.k.db.record(run_id)? else { return Err(Refused::NotFound) };
        if let Some(why) = comments_refused(comments) {
            return Err(Refused::Invalid(anyhow!(why)));
        }
        let published = self.k.db.events_of(run_id, EventKind::ArtifactPublished, 0)?;
        let of = |e: &&Event| {
            let d = e.data.as_ref();
            d.is_some_and(|d| d["artifact"] == artifact && d["version"].as_u64() == Some(u64::from(version)))
        };
        let Some(e) = published.iter().find(of) else {
            return Err(Refused::Invalid(anyhow!("这个任务没有发布过 {artifact} v{version}")));
        };
        let title = e.data.as_ref().and_then(|d| d["title"].as_str()).unwrap_or("");
        let lang = Lang::of_snapshot(&row.snapshot);
        let text = comments_message(title, artifact, version, comments, lang);
        let to = match &e.subtask {
            Some(subtask) => SessionTarget { member: String::new(), subtask: subtask.clone() },
            None => SessionTarget { member: e.actor.clone(), subtask: String::new() },
        };
        let message = RecordAction::Message { text, images: vec![], to, by: By::Page };
        Ok(ActionRequest { command_id: None, expected_sequence: None, action: message })
    }
}

#[cfg(test)]
mod tests;
