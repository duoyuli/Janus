//! Artifacts on the `janus` server: an agent publishes a page for the person
//! (`publish_artifact`), finds and reads what was published in its run (`list_artifacts`,
//! `read_artifact`), and the person's notes on a version come back to the session that published
//! it as a message. What is stored, and how, is `crate::artifacts`.
// @project-doc docs/domains/20261209-artifacts.md#artifact_tools

use super::board_tools::{board_act, board_read};
use super::*;
use crate::artifacts::{self as store, NewFile, Version};
use crate::lang::{Lang, tr};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

wire_enum! {
    /// A tool every caller but a consolidation has: publishing pages for the person.
    pub(super) enum ArtifactTool {
        PublishArtifact = "publish_artifact",
        ListArtifacts = "list_artifacts",
        ReadArtifact = "read_artifact",
    }
}

/// How much of a file `read_artifact` gives back.
const READ_CHARS: usize = 200_000;

impl ArtifactTool {
    /// The lines `initialize` says of these tools: when to publish comes first, so an agent that
    /// only reads the server's instructions knows the tool is there.
    pub(super) const LINES: &[(&str, &str)] = &[
        (
            "publish_artifact：要交给用户一页能看、能点的东西（报告、图表、交互原型、对比表）时，把 HTML 发布成 Artifact，用户在对话里点开看、写意见；改了再发布同一个 artifact 得到新版本。",
            "publish_artifact: when you have something for the person to look at or click through (a report, a chart, an interactive prototype, a comparison), publish it as an HTML artifact; they open it from the conversation and can send you notes. Publish the same artifact again for a new version.",
        ),
        (
            "list_artifacts、read_artifact：看这里发布过的 Artifacts，读某个版本的文件。",
            "list_artifacts, read_artifact: see the artifacts published here, and read a version's files.",
        ),
    ];

    /// What `tools/list` says about the tool, in `lang`.
    // @project-doc docs/interfaces/20261031-board_mcp.md#artifact_tools
    pub(super) fn definition(self, lang: Lang) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        let s = |zh, en| json!({ "type": "string", "description": lang.pick(zh, en) });
        let mut d = match self {
            ArtifactTool::PublishArtifact => json!({
                "description": t(
                    "把一页 HTML 发布成 Artifact 交给用户：用户在对话里看到一张卡片，点开在 Janus 的窗口里看，可以切换版本，写的意见会作为消息发给你。适合报告、图表、交互原型、对比表这类要看、要点的东西。html 是完整的页面；页面用到的 CSS、JS、图片放进 files，按相对路径引用，也可以从 CDN 加载。每次发布是一个新版本，旧版本不变：修改已发布的 Artifact 时写上它的 artifact，页面和文件都要给全。单个文件不超过 16 MiB，一个版本不超过 64 MiB、255 个文件。",
                    "Publish an HTML page as an artifact for the person: they see a card in the conversation, open it in a Janus window, switch between versions, and their notes on it come to you as a message. For things to look at or click through: reports, charts, interactive prototypes, comparisons. html is the whole page; the CSS, JS and images it uses go in files, referenced by relative path, or load from a CDN. Each publish is a new version and older ones stay as they were: to change a published artifact give its artifact, with the whole page and every file. At most 16 MiB a file, 64 MiB and 255 files a version."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "title": s("标题，用户在卡片上看到的。", "Its title, as the person sees it on the card."),
                    "description": s("一两句话写这一版是什么、改了什么。", "A sentence or two on what this version is, or what changed."),
                    "artifact": s("要出新版本的 Artifact 的 id（发布时返回的，或 list_artifacts 列出的）。新的不写。", "The id of the artifact to publish a new version of (as a publish returned it, or list_artifacts lists it). Leave out for a new one."),
                    "html": s("页面的完整 HTML，存为 index.html。", "The page's whole HTML, stored as index.html."),
                    "files": { "type": "array", "description": t("页面用到的其他文件。", "The other files the page uses."), "items": { "type": "object", "properties": {
                        "path": s("相对路径，如 css/site.css。", "Its relative path, like css/site.css."),
                        "text": s("文本文件的内容。", "A text file's content."),
                        "base64": s("二进制文件（图片、字体）的内容，base64。", "A binary file's content (an image, a font), in base64.")
                    }, "required": ["path"] } }
                }, "required": ["title", "html"] },
                "annotations": board_act()
            }),
            ArtifactTool::ListArtifacts => json!({
                "description": t(
                    "列出这里发布过的 Artifacts：每个的 id、最新的版本、标题、说明和文件。",
                    "List the artifacts published here: each one's id, newest version, title, description and files."
                ),
                "inputSchema": { "type": "object", "properties": {} },
                "annotations": board_read()
            }),
            ArtifactTool::ReadArtifact => json!({
                "description": t(
                    "读一个 Artifact 某个版本的一个文本文件，默认是最新版本的 index.html。要在已发布的基础上修改时先读。",
                    "Read one text file of an artifact's version, by default the newest version's index.html. Read it before changing what was published."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "artifact": s("Artifact 的 id。", "The artifact's id."),
                    "version": { "type": "integer", "description": t("版本号，不写是最新的。", "The version; the newest when left out.") },
                    "path": s("文件的相对路径，不写是 index.html。", "The file's relative path; index.html when left out.")
                }, "required": ["artifact"] },
                "annotations": board_read()
            }),
        };
        d["name"] = json!(self.as_str());
        d
    }
}

/// The files of a publish, as the call gives them: the page, then each other file's text or
/// base64.
fn new_files(args: &Value, lang: Lang) -> std::result::Result<Vec<NewFile>, String> {
    let html = args["html"].as_str().filter(|h| !h.trim().is_empty());
    let html = html.ok_or_else(|| lang.pick("html 不能为空", "html must not be empty").to_string())?;
    let mut files = vec![NewFile { path: store::ENTRY.into(), bytes: html.as_bytes().to_vec() }];
    for f in args["files"].as_array().into_iter().flatten() {
        let path = f["path"].as_str().unwrap_or("").to_string();
        let bytes = match (f["text"].as_str(), f["base64"].as_str()) {
            (Some(text), None) => text.as_bytes().to_vec(),
            (None, Some(b64)) => STANDARD.decode(b64.trim()).map_err(|_| {
                tr!(lang, "文件 {path} 的 base64 不是有效的", "The base64 of the file {path} is not valid")
            })?,
            _ => {
                return Err(tr!(
                    lang,
                    "文件 {path} 要给 text 或 base64 中的一个",
                    "The file {path} needs one of text or base64"
                ));
            }
        };
        files.push(NewFile { path, bytes });
    }
    Ok(files)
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

impl App {
    /// Run one of the artifact tools for the session at `seat`; its error is the text the agent
    /// reads.
    pub(super) fn artifact_tool(
        &self,
        run: &Run,
        seat: &SessionKey,
        tool: ArtifactTool,
        args: &Value,
    ) -> std::result::Result<String, String> {
        let lang = run.lang;
        let root = self.dirs(run).artifacts();
        match tool {
            ArtifactTool::PublishArtifact => self.publish_artifact(run, seat, args),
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
                let Some(newest) = versions.last() else {
                    return Err(tr!(lang, "没有 Artifact {artifact}", "There is no artifact {artifact}"));
                };
                let version = args["version"].as_u64().map_or(newest.version, |n| n as u32);
                let path = args["path"].as_str().map(str::trim).filter(|p| !p.is_empty()).unwrap_or(store::ENTRY);
                let file = store::file(&root, artifact, version, path)
                    .ok_or_else(|| tr!(lang, "v{version} 没有文件 {path}", "v{version} has no file {path}"))?;
                let text = std::fs::read_to_string(&file)
                    .map_err(|_| tr!(lang, "{path} 不是文本文件", "{path} is not a text file"))?;
                Ok(clip(&text, READ_CHARS))
            }
        }
    }

    /// `publish_artifact`: store the version, then put its card in the session's conversation
    /// (`artifact.published`).
    fn publish_artifact(&self, run: &Run, seat: &SessionKey, args: &Value) -> std::result::Result<String, String> {
        let lang = run.lang;
        let files = new_files(args, lang)?;
        let artifact = args["artifact"].as_str().map(str::trim).filter(|a| !a.is_empty());
        let title = args["title"].as_str().unwrap_or("");
        let description = args["description"].as_str().unwrap_or("");
        let root = self.dirs(run).artifacts();
        let v = store::publish(&root, artifact, title, description, files, lang).map_err(|e| format!("{e:#}"))??;
        let e = ev(EventKind::ArtifactPublished, seat.who(), format!("发布了 Artifact「{}」v{}", v.title, v.version))
            .data(json!({
                "artifact": v.artifact, "version": v.version, "title": v.title, "description": v.description,
                "files": v.files.len(), "size": v.size,
            }))
            .in_session(seat);
        self.emit_kept(run, e).ok_or_else(|| tr!(lang, "没能记下这一版", "Could not record this version"))?;
        Ok(tr!(
            lang,
            "已发布，用户在对话里看到它的卡片：\n{}\n要改就带上 artifact 再发布一次，得到下一个版本；用户写的意见会作为消息发给你。",
            "Published; the person sees its card in the conversation:\n{}\nTo change it, publish again with its artifact for the next version; the person's notes on it come to you as a message.",
            version_line(&v, lang)
        ))
    }

    /// The person's notes on version `version` of `artifact` (`POST
    /// /api/runs/{id}/artifacts/{artifact}/feedback`), as a message to the session that published
    /// it: the same as a message typed in its conversation, opening with which page it is about.
    // @project-doc docs/domains/20261209-artifacts.md#feedback
    pub async fn artifact_feedback(
        self: &Arc<Self>,
        run_id: &str,
        artifact: &str,
        version: u32,
        text: &str,
    ) -> Result<ActionReply, Refused> {
        let Some(row) = self.db.run(run_id)? else { return Err(Refused::NotFound) };
        let text = text.trim();
        if text.is_empty() {
            return Err(Refused::Invalid(anyhow!("意见不能为空")));
        }
        let published = self.db.events_of(run_id, EventKind::ArtifactPublished, 0)?;
        let of = |e: &&Event| {
            let d = e.data.as_ref();
            d.is_some_and(|d| d["artifact"] == artifact && d["version"].as_u64() == Some(u64::from(version)))
        };
        let Some(e) = published.iter().find(of) else {
            return Err(Refused::Invalid(anyhow!("这个任务没有发布过 {artifact} v{version}")));
        };
        let title = e.data.as_ref().and_then(|d| d["title"].as_str()).unwrap_or("");
        let lang: Lang = serde_json::from_value(row.config["lang"].clone()).unwrap_or_default();
        let text = tr!(
            lang,
            "关于你发布的 Artifact「{title}」（{artifact} v{version}），用户的意见：\n{text}",
            "The person's notes on the artifact you published, \"{title}\" ({artifact} v{version}):\n{text}"
        );
        let to = match &e.task {
            Some(task) => SessionTarget { agent: String::new(), task: task.clone() },
            None => SessionTarget { agent: e.actor.clone(), task: String::new() },
        };
        let message = RunAction::Message { text, images: vec![], to };
        self.request_action(run_id, &ActionRequest { command_id: None, expected_sequence: None, action: message }).await
    }
}
