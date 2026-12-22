//! Artifacts in a run: a chat's agent publishes a page and new versions of it, finds and reads
//! them, and what the person leaves on a version's page comes back to it as one message.

use super::chats::tool_chat;
use super::*;
use janus_kernel::records::RecordsDb;
use janus_session::action::{By, RecordAction};
use janus_session::artifact_tool::PageComment;

/// A chat publishes a page with a stylesheet, then a new version giving only the page, then one
/// that replaces passages of the page and gives the stylesheet whole; each is on record in its conversation (`artifact.published`), listed and
/// readable, and stored apart. A refused publish records nothing, and so does one built on a
/// version that is no longer the newest.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_publishes_and_edits_versions() {
    let h = harness("chat-artifacts", &[("lead", false), ("m1", true)], json!({}));
    let c = tool_chat(&h, false).await;
    let (text, err) = c.call("read_artifact", json!({})).await;
    assert!(!err && text == "这里还没有发布过 Artifact。", "{text}");
    let page = json!({
        "description": "第一版",
        "html": "<title>季度报告</title><link rel=stylesheet href=css/site.css><h1>Q4</h1>",
        "files": [{ "path": "css/site.css", "text": "h1{color:red}" }, { "path": "dot.png", "base64": "iVBORw0KGgo=" }]
    });
    let (text, err) = c.call("publish_artifact", page).await;
    assert!(!err && text.contains("v1") && text.contains("base_version"), "{text}");
    let published = || -> Vec<Event> {
        events(&h.app, &c.id).into_iter().filter(|e| e.kind() == EventKind::ArtifactPublished).collect()
    };
    let first = published();
    assert_eq!(first.len(), 1);
    let d = first[0].data.clone().unwrap();
    let artifact = d["artifact"].as_str().unwrap().to_string();
    assert_eq!((d["version"].as_u64(), d["title"].as_str(), d["files"].as_u64()), (Some(1), Some("季度报告"), Some(3)));
    assert_eq!((first[0].actor.as_str(), first[0].subtask.as_deref()), ("lead", None), "in the chat's conversation");

    let (text, err) =
        c.call("publish_artifact", json!({ "artifact": "a0000000000000000", "base_version": 1, "html": "x" })).await;
    assert!(err && text.contains("没有 Artifact"), "{text}");
    let (text, err) = c
        .call("publish_artifact", json!({ "html": "<title>t</title>", "files": [{ "path": "../up.txt", "text": "" }] }))
        .await;
    assert!(err && text.contains("不行"), "{text}");
    let (text, err) = c.call("publish_artifact", json!({ "artifact": artifact, "html": "<h1>Q4 v2</h1>" })).await;
    assert!(err && text.contains("base_version"), "{text}");
    let (text, err) = c
        .call(
            "publish_artifact",
            json!({ "artifact": artifact, "base_version": 1, "html": "<h1>Q4 v2</h1>", "remove": ["dot.png"] }),
        )
        .await;
    assert!(!err && text.contains("v2"), "{text}");
    let (text, err) =
        c.call("publish_artifact", json!({ "artifact": artifact, "base_version": 1, "html": "<h1>v3?</h1>" })).await;
    assert!(err && text.contains("v2") && text.contains("read_artifact"), "built on v1 when v2 is out: {text}");
    let q4_v3 = json!([{ "old_text": "Q4 v2", "new_text": "Q4" }, { "old_text": "Q4", "new_text": "Q4 v3" }]);
    let files = json!([{ "path": "index.html", "edits": q4_v3 }, { "path": "css/site.css", "text": "h1{color:tan}" }]);
    let (text, err) =
        c.call("publish_artifact", json!({ "artifact": artifact, "base_version": 2, "files": files })).await;
    assert!(!err && text.contains("v3"), "{text}");
    // One passage that cannot be replaced, or a file given two ways, and none of it is published.
    let edits = |old: &str| json!([{ "old_text": "Q4", "new_text": "Q5" }, { "old_text": old, "new_text": "x" }]);
    let on_v3 = |files: Value| json!({ "artifact": artifact, "base_version": 3, "files": files });
    for (args, why) in [
        (on_v3(json!([{ "path": "index.html", "edits": edits("Q9") }])), "index.html 里找不到第 2 处"),
        (
            on_v3(json!([{ "path": "index.html", "edits": edits("h1") }])),
            "第 2 处的 old_text 在 index.html 里出现了 2 次",
        ),
        (on_v3(json!([{ "path": "index.html", "edits": edits("") }])), "index.html 第 2 处的 old_text 是空的"),
        (
            on_v3(json!([{ "path": "index.html", "text": "<h1>", "edits": edits("v3") }])),
            "text、base64、from、edits 中的一个",
        ),
        (
            json!({ "artifact": artifact, "base_version": 3, "html": "<h1>", "files": [{ "path": "index.html", "edits": edits("v3") }] }),
            "index.html 出现了两次",
        ),
        (json!({ "title": "t", "files": [{ "path": "index.html", "edits": edits("v3") }] }), "没有上一版可改"),
        (json!({ "artifact": artifact, "base_version": 3, "edits": edits("v3") }), "edits 写在 files 里"),
    ] {
        let (text, err) = c.call("publish_artifact", args).await;
        assert!(err && text.contains(why), "{why}: {text}");
    }
    assert_eq!(published().len(), 3, "the refused ones are not on record");
    assert_eq!(published()[2].data.as_ref().unwrap()["title"], "季度报告", "the title is kept");

    let (text, _) = c.call("read_artifact", json!({})).await;
    assert!(text.starts_with(&format!("- {artifact} v3「季度报告」")) && text.contains("css/site.css"), "{text}");
    for (args, given) in
        [(json!({ "version": 2 }), "version"), (json!({ "artifact": "", "path": "css/site.css" }), "path")]
    {
        let (text, err) = c.call("read_artifact", args).await;
        assert!(err && text.starts_with(&format!("给了 {given} 却没写 artifact")), "{text}");
    }
    let (text, _) = c.call("read_artifact", json!({ "artifact": artifact })).await;
    assert!(text.starts_with(&format!("「季度报告」{artifact} v3（最新）\n文件：")), "{text}");
    assert!(text.ends_with("index.html，第 1–1 行，共 1 行：\n<h1>Q4 v3</h1>"), "{text}");
    let (text, _) =
        c.call("read_artifact", json!({ "artifact": artifact, "version": 3, "path": "css/site.css" })).await;
    assert!(text.contains("（最新）") && text.ends_with("h1{color:tan}"), "{text}");
    let (text, _) =
        c.call("read_artifact", json!({ "artifact": artifact, "version": 1, "path": "css/site.css" })).await;
    assert!(text.contains("（最新的是 v3）") && text.ends_with("h1{color:red}"), "v1 as it was: {text}");
    let (text, err) = c.call("read_artifact", json!({ "artifact": artifact, "version": 2, "path": "dot.png" })).await;
    assert!(err && text.contains("没有文件"), "removed from v2: {text}");
    let (text, err) = c.call("read_artifact", json!({ "artifact": artifact, "version": 1, "path": "dot.png" })).await;
    assert!(err && text.contains("不是文本"), "{text}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The app asks for a version's address; the browser on this Mac opens Janus's frame there, and
/// the page inside it with the frame's script put in, with no token. What the person leaves on the
/// page is sent from the frame alone and reaches the chat's agent as one message.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_opens_in_a_frame_that_sends_the_comments() {
    let h = harness("chat-artifact-comments", &[("lead", false), ("m1", true)], json!({}));
    let c = tool_chat(&h, false).await;
    let page = json!({ "title": "季度报告", "html": "<head><title>x</title></head><h1>Q4</h1>", "files": [{ "path": "css/site.css", "text": "h1{color:red}" }] });
    let (text, _) = c.call("publish_artifact", page).await;
    let artifact = text.split_whitespace().find(|w| w.starts_with('a') && w.len() == 17).unwrap().to_string();

    let base = format!("http://{}/api/solos/{}/artifacts/{artifact}", h.app.k.cfg.addr, c.id);
    let mac = crate::api::as_this_mac(&h.app.k.cfg.layout);
    let link = |v: u32| {
        let mac = mac.clone();
        let url = format!("{base}/{v}/link");
        async move {
            let r = mac.get(url).send().await.unwrap();
            assert_eq!(r.status(), 200);
            r.json::<Value>().await.unwrap()["path"].as_str().unwrap().to_string()
        }
    };
    let v1 = link(1).await;
    assert!(v1.starts_with(&format!("/artifact/solo/{}/{artifact}/1/", c.id)) && v1.ends_with('/'), "{v1}");
    let browser = reqwest::Client::builder().no_proxy().build().unwrap();
    let at = |path: &str| format!("http://{}{path}", h.app.k.cfg.addr);
    // A chat is a Solo: under a run's prefix neither its page's address nor its page is there.
    let as_run = format!("http://{}/api/runs/{}/artifacts/{artifact}/1/link", h.app.k.cfg.addr, c.id);
    assert_eq!(mac.get(as_run).send().await.unwrap().status(), 404);
    let swapped = v1.replacen("/artifact/solo/", "/artifact/run/", 1);
    assert_eq!(browser.get(at(&swapped)).send().await.unwrap().status(), 404);
    let header = |r: &reqwest::Response, name: &str| r.headers()[name].to_str().unwrap().to_string();

    let frame = browser.get(at(&v1)).send().await.unwrap();
    assert_eq!(frame.status(), 200);
    let csp = header(&frame, "content-security-policy");
    assert!(
        csp.starts_with("default-src 'none'; script-src 'nonce-") && csp.contains("frame-ancestors 'none'"),
        "{csp}"
    );
    let nonce = csp.split("'nonce-").nth(1).unwrap().split('\'').next().unwrap().to_string();
    let body = frame.text().await.unwrap();
    assert!(
        body.contains("<title>季度报告 · v1</title>") && body.contains(&format!("<script nonce=\"{nonce}\">")),
        "{body:.300}"
    );
    assert!(body.contains("\"page\":\"index.html\"") && body.contains("发给 Agent"), "the run's words");

    let r = browser.get(at(&format!("{v1}index.html"))).send().await.unwrap();
    let csp = header(&r, "content-security-policy");
    assert!(csp.starts_with("sandbox allow-scripts") && !csp.contains("same-origin"), "{csp}");
    assert_eq!(
        (header(&r, "x-content-type-options"), header(&r, "referrer-policy")),
        ("nosniff".into(), "no-referrer".into())
    );
    let html = r.text().await.unwrap();
    assert!(
        html.starts_with("<head><script>")
            && html.contains("window.janus")
            && html.ends_with("</script><title>x</title></head><h1>Q4</h1>"),
        "{html:.80}"
    );
    let r = browser.get(at(&format!("{v1}css/site.css"))).send().await.unwrap();
    assert_eq!(header(&r, "content-type"), "text/css; charset=utf-8");
    assert_eq!(r.text().await.unwrap(), "h1{color:red}", "only HTML gets the script");
    for missing in ["css/missing.css", "..%2F..%2F2%2Findex.html", ".version.json"] {
        assert_eq!(browser.get(at(&format!("{v1}{missing}"))).send().await.unwrap().status(), 404, "{missing}");
    }
    // v1's address opens v1 only: not v2, not another artifact, and a made-up one opens nothing.
    let (text, _) =
        c.call("publish_artifact", json!({ "artifact": artifact, "base_version": 1, "html": "<h1>Q4 v2</h1>" })).await;
    assert!(text.contains("v2"), "{text}");
    let v2 = link(2).await;
    assert_ne!(v1.replace("/1/", "/2/"), v2, "each version has its own address");
    let token = v1.trim_end_matches('/').rsplit('/').next().unwrap().to_string();
    for forged in [
        v1.replace("/1/", "/2/"),
        v1.replace(&artifact, "a0000000000000000"),
        v1.replace(&token, &"0".repeat(token.len())),
    ] {
        assert_eq!(browser.get(at(&forged)).send().await.unwrap().status(), 404, "{forged}");
        assert_eq!(browser.get(at(&format!("{forged}index.html"))).send().await.unwrap().status(), 404, "{forged}");
    }
    assert!(
        browser.get(at(&v1)).send().await.unwrap().text().await.unwrap().contains("已有新版本 v2"),
        "v1's frame says v2 is out"
    );
    assert_eq!(mac.get(format!("{base}/3/link")).send().await.unwrap().status(), 404, "no v3 yet");
    assert_eq!(browser.get(format!("{base}/1/link")).send().await.unwrap().status(), 401, "without the local token");

    // Comments come from the frame: the page inside it (`Origin: null`), another site, or a request
    // with no origin are refused, and so is a forged address.
    let comments = json!({ "comments": [
        { "kind": "comment", "text": "标题再大一点", "anchor": { "selector": "h1", "quote": "Q4", "html": "<h1>Q4</h1>" } },
        { "kind": "form", "label": "确认", "data": { "ok": "yes" } }
    ] });
    let addr = h.app.k.cfg.addr.to_string();
    let post = |path: &str, origin: Option<&str>| {
        let mut r = browser.post(at(path)).header("content-type", "application/json").body(comments.to_string());
        if let Some(o) = origin {
            r = r.header("origin", o);
        }
        r.send()
    };
    let own = format!("http://{addr}");
    for (path, origin) in [(&v1, Some("null")), (&v1, Some("https://evil.example")), (&v1, None)] {
        assert_eq!(post(path, origin).await.unwrap().status(), 403, "{origin:?}");
    }
    let forged = v1.replace(&token, &"0".repeat(token.len()));
    assert_eq!(post(&forged, Some(&own)).await.unwrap().status(), 404);
    let empty = browser
        .post(at(&v1))
        .header("origin", &own)
        .header("content-type", "application/json")
        .body(r#"{"comments":[]}"#);
    assert_eq!(empty.send().await.unwrap().status(), 400);
    assert!(
        !events(&h.app, &c.id).iter().any(|e| e.kind.as_str() == "user.message" && e.text.contains("页面上")),
        "nothing sent"
    );
    let r = post(&v1, Some(&own)).await.unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
    let said = format!(
        "用户在你发布的 Artifact「季度报告」（{artifact} v1）的页面上发来 1 条评论和 1 份表单：\n\n\
         评论 1 · 在 `h1` 上，选中了「Q4」\n元素：`<h1>Q4</h1>`\n标题再大一点\n\n表单「确认」\n```json\n{{\n  \"ok\": \"yes\"\n}}\n```"
    );
    let heard = |e: &[Event]| {
        e.iter().any(|e| e.kind.as_str() == "user.message" && e.data.as_ref().is_some_and(|d| d["text"] == said))
    };
    wait_until(&h.app, &c.id, "the comments as the person's message", heard).await;
    let opening = said.lines().next().unwrap().to_string();
    wait_until(&h.app, &c.id, "the reply to the comments", |e| replied(e, &opening)).await;
    let refused = h.app.sessions.artifact_comments(&c.id, &artifact, 3, &[]);
    assert!(matches!(refused, Err(Refused::Invalid(_))));
    // The comments are the page's, not the person's words in the conversation: they carry no
    // open questions of the session's (`Sessions::message`).
    let page: Vec<PageComment> = serde_json::from_value(comments["comments"].clone()).unwrap();
    let sent = h.app.sessions.artifact_comments(&c.id, &artifact, 1, &page).unwrap();
    assert!(matches!(sent.action, RecordAction::Message { by: By::Page, .. }));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A page and an image a script made in the chat's working directory are published by path
/// (`files[].from`), not pasted into the call: the browser gets their bytes as they are. A path
/// to a hidden file, or one given with text as well, publishes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_publishes_files_from_its_working_directory() {
    let h = harness("chat-artifact-from", &[("lead", false), ("m1", true)], json!({}));
    let c = tool_chat(&h, false).await;
    let work = std::path::PathBuf::from(h.app.k.db.record(&c.id).unwrap().unwrap().workdir);
    std::fs::create_dir_all(work.join("report")).unwrap();
    let html =
        format!("<title>分析报告</title><img src=chart.png><table>{}</table>", "<tr><td>1</td></tr>".repeat(40_000));
    std::fs::write(work.join("report/index.html"), &html).unwrap();
    let png: Vec<u8> = [&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'][..], &[0, 0xff, 0x7f, 0x80]].concat();
    std::fs::write(work.join("report/chart.png"), &png).unwrap();
    std::fs::write(work.join(".env"), "KEY=1").unwrap();

    for (files, why) in [
        (json!([{ "path": "index.html", "from": ".env" }]), "from 的 .env 不行"),
        (
            json!([{ "path": "index.html", "from": "report/index.html", "text": "x" }]),
            "text、base64、from、edits 中的一个",
        ),
    ] {
        let (text, err) = c.call("publish_artifact", json!({ "files": files })).await;
        assert!(err && text.contains(why), "{text}");
    }
    let published = || events(&h.app, &c.id).into_iter().filter(|e| e.kind() == EventKind::ArtifactPublished).count();
    assert_eq!(published(), 0, "the refused ones are not on record");

    let files = json!([
        { "path": "index.html", "from": "report/index.html" },
        { "path": "chart.png", "from": work.join("report/chart.png").to_string_lossy() }
    ]);
    let (text, err) = c.call("publish_artifact", json!({ "files": files })).await;
    assert!(!err && text.contains("v1") && text.contains("「分析报告」"), "{text}");
    assert_eq!(published(), 1);
    let artifact = text.split_whitespace().find(|w| w.starts_with('a') && w.len() == 17).unwrap().to_string();

    let mac = crate::api::as_this_mac(&h.app.k.cfg.layout);
    let link = format!("http://{}/api/solos/{}/artifacts/{artifact}/1/link", h.app.k.cfg.addr, c.id);
    let r = mac.get(link).send().await.unwrap();
    let path = r.json::<Value>().await.unwrap()["path"].as_str().unwrap().to_string();
    let browser = reqwest::Client::builder().no_proxy().build().unwrap();
    let get = |file: &str| browser.get(format!("http://{}{path}{file}", h.app.k.cfg.addr)).send();
    let got = get("chart.png").await.unwrap();
    assert_eq!(got.headers()["content-type"], "image/png");
    assert_eq!(got.bytes().await.unwrap().to_vec(), png, "the image as it is");
    let page = get("index.html").await.unwrap().text().await.unwrap();
    assert!(page.ends_with(&html[html.len() - 200..]) && page.len() > 700_000, "the whole page");
    let _ = std::fs::remove_dir_all(&h.dir);
}
