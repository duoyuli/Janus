//! Artifacts in a run: a chat's agent publishes a page and new versions of it, finds and reads
//! them, and what the person leaves on a version's page comes back to it as one message. In a goal
//! run only the lead does, collaborators' pages too.

use super::chats::tool_chat;
use super::*;
use janus_access::other_devices::Switch;
use janus_base::paths::Written;
use janus_kernel::records::RecordsDb;
use janus_library::artifacts::{self as store, NewFile, Publish};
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

/// The app asks for the artifact's address; the browser on this Mac opens Janus's frame there, and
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
    let v1 = opens(&h.app, &format!("solos/{}", c.id), &artifact).await;
    assert!(v1.starts_with(&format!("/artifact/solo/{}/{artifact}/1/", c.id)) && v1.ends_with('/'), "{v1}");
    let browser = reqwest::Client::builder().no_proxy().build().unwrap();
    let at = |path: &str| format!("http://{}{path}", h.app.k.cfg.addr);
    // A chat is a Solo: a run's routes do not give its page's address.
    let as_run = format!("http://{}/api/runs/{}/artifacts/{artifact}/link", h.app.k.cfg.addr, c.id);
    assert_eq!(mac.get(as_run).send().await.unwrap().status(), 404);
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
    let v2 = opens(&h.app, &format!("solos/{}", c.id), &artifact).await;
    assert!(v2.contains(&format!("/{artifact}/2/")), "the app opens the newest: {v2}");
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
    assert_eq!(browser.get(format!("{base}/link")).send().await.unwrap().status(), 401, "without the local token");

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
        "用户在你发布的 Artifact「季度报告」（{artifact} v1，最新的是 v2）的页面上发来 1 条评论和 1 份表单：\n\n\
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

/// The frame of any version lists every version of its artifact, newest first, each at an address
/// that opens it, and says when it is not on the newest; asked again, it has one published since.
/// The addresses are the frame's alone: the page, another site and whoever holds a wrong key get
/// none, no other artifact is among them, and the page's own files do not name them.
#[tokio::test(flavor = "multi_thread")]
async fn a_frame_switches_between_the_versions_of_its_artifact_alone() {
    let h = harness("chat-artifact-versions", &[("lead", false), ("m1", true)], json!({}));
    let c = tool_chat(&h, false).await;
    let publish = async |args: Value| {
        let (text, err) = c.call("publish_artifact", args).await;
        assert!(!err, "{text}");
        text.split_whitespace().find(|w| w.starts_with('a') && w.len() == 17).unwrap().to_string()
    };
    let artifact = publish(json!({ "title": "季度报告", "description": "第一版", "html": "<h1>one</h1>" })).await;
    let other = publish(json!({ "title": "别的页面", "html": "<h1>other</h1>" })).await;
    let solo = format!("solos/{}", c.id);
    let v1 = opens(&h.app, &solo, &artifact).await;
    let elsewhere = opens(&h.app, &solo, &other).await;

    let host = format!("http://{}", h.app.k.cfg.addr);
    let browser = reqwest::Client::builder().no_proxy().build().unwrap();
    let ask = |path: &str, origin: Option<&str>| {
        let r = browser.get(format!("{host}{path}"));
        if let Some(o) = origin { r.header("origin", o) } else { r }.send()
    };
    let list = async |path: &str| ask(&format!("{path}.versions"), None).await.unwrap().json::<Value>().await.unwrap();
    let one = list(&v1).await;
    assert_eq!((one["list"].as_array().unwrap().len(), &one["older"]), (1, &json!("")), "{one}");

    let second = json!({ "artifact": artifact, "base_version": 1, "title": "季度报告（终稿）", "description": "换了配色", "html": "<h1>two</h1>" });
    assert_eq!(publish(second).await, artifact);
    let v2 = opens(&h.app, &solo, &artifact).await;
    let now = list(&v1).await;
    let read = |v: &Value| {
        let text = |k: &str| v[k].as_str().unwrap().to_string();
        (v["version"].as_u64().unwrap(), text("title"), text("description"), v["newest"] == true, v["here"] == true)
    };
    let versions: Vec<_> = now["list"].as_array().unwrap().iter().map(read).collect();
    assert_eq!(
        versions,
        [
            (2, "季度报告（终稿）".into(), "换了配色".into(), true, false),
            (1, "季度报告".into(), "第一版".into(), false, true)
        ]
    );
    assert!(now["list"][0]["at"].as_str().unwrap().starts_with("今天 "), "{now}");
    assert_eq!(now["older"], "正在看 v1，最新的是 v2");
    assert_eq!((&now["list"][0]["path"], &now["list"][1]["path"]), (&json!(v2), &json!(v1)));
    assert_eq!(list(&v2).await["older"], "", "the newest says nothing");
    for (path, says) in [(&v1, "one"), (&v2, "two")] {
        let page = ask(&format!("{path}index.html"), None).await.unwrap().text().await.unwrap();
        assert!(page.contains(says) && !page.contains("/artifact/"), "a page is told of no address");
    }

    // The frame holds the same addresses as the list, and neither has the other artifact's.
    for path in [v1.clone(), format!("{v1}.versions")] {
        let r = ask(&path, None).await.unwrap();
        assert!(r.headers().get("access-control-allow-origin").is_none(), "no other origin may read {path}");
        assert_eq!(r.headers()["cache-control"], "no-store");
        let body = r.text().await.unwrap();
        assert!(body.contains(&v2) && !body.contains(&other), "{path}");
        for origin in ["null", "https://evil.example"] {
            assert_eq!(ask(&path, Some(origin)).await.unwrap().status(), 403, "{path} from {origin}");
        }
    }
    let key = |path: &str| path.trim_end_matches('/').rsplit('/').next().unwrap().to_string();
    for forged in [
        v1.replace(&key(&v1), &"0".repeat(32)),
        v1.replace(&key(&v1), &key(&v2)),
        elsewhere.replace(&key(&elsewhere), &key(&v1)),
    ] {
        assert_eq!(ask(&format!("{forged}.versions"), None).await.unwrap().status(), 404, "{forged}");
        assert_eq!(ask(&forged, None).await.unwrap().status(), 404, "{forged}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An agent reads the guide and a template before it writes; a topic there is none of is answered with those there are.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_reads_the_guide_to_writing_a_page() {
    let h = harness("chat-artifact-guide", &[("lead", false), ("m1", true)], json!({}));
    let c = tool_chat(&h, false).await;
    let (guide, err) = c.call("read_artifact", json!({ "guide": "start" })).await;
    assert!(!err && guide.contains("_lib/chart.js") && guide.contains("`report`"), "{guide}");
    let (template, err) = c.call("read_artifact", json!({ "guide": "report" })).await;
    assert!(!err && template.starts_with("<!DOCTYPE html>") && template.contains("示例内容"), "{template:.300}");
    let (text, err) = c.call("read_artifact", json!({ "guide": "excel" })).await;
    assert!(err && text.contains("没有 excel") && text.contains("dashboard"), "{text}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An agent is told with each publish what the checks found in the version as a whole, the files kept from
/// the one before too; the version is out all the same. A template as it is has its sample content.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_hears_what_is_wrong_with_its_page() {
    let h = harness("chat-artifact-checks", &[("lead", false), ("m1", true)], json!({}));
    let c = tool_chat(&h, false).await;
    let (template, _) = c.call("read_artifact", json!({ "guide": "report" })).await;
    let publish = async |args: Value| {
        let (text, err) = c.call("publish_artifact", args).await;
        assert!(!err && text.contains("已发布"), "{text}");
        text
    };
    let said = publish(json!({ "html": template })).await;
    assert!(said.contains("自检") && said.contains("示例内容") && said.matches("\n- ").count() == 2, "{said}");
    let artifact = said.split_whitespace().find(|w| w.starts_with('a') && w.len() == 17).unwrap().to_string();
    let sample = "<!-- 示例内容全部换成真的，换完删掉这一行 -->";
    let files = json!([{ "path": "index.html", "edits": [{ "old_text": sample, "new_text": "<img src=\"i/a.png\">" }] },
        { "path": "i/a.png", "base64": "iVBORw0KGgo=" }]);
    let said = publish(json!({ "artifact": artifact, "base_version": 1, "files": files })).await;
    assert!(!said.contains("自检"), "{said}");
    let said = publish(json!({ "artifact": artifact, "base_version": 2, "remove": ["i/a.png"] })).await;
    assert!(
        said.contains("v3") && said.contains("引用的 i/a.png 不在这一版的文件里"),
        "the page is the one before's: {said}"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A page finds the libraries in `_lib/` at every version's address, on another device too, compressed
/// for a browser that takes it; a file of the page's own there comes first, and there is nothing else in it.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_loads_the_libraries_that_come_with_janus() {
    let h = harness_with("chat-artifact-libs", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.shared.features.other_devices = true;
    });
    let c = tool_chat(&h, false).await;
    let page = json!({ "html": "<title>t</title><script src=_lib/chart.js></script>", "files": [{ "path": "_lib/mine.js", "text": "1" }, { "path": "_lib/page.css", "text": "p{}" }] });
    let (text, _) = c.call("publish_artifact", page).await;
    let artifact = text.split_whitespace().find(|w| w.starts_with('a') && w.len() == 17).unwrap();
    let v1 = opens(&h.app, &format!("solos/{}", c.id), artifact).await;
    // Asked for, the listener for other devices is there.
    let switch = format!("http://{}/api/other-devices", h.app.k.cfg.addr);
    assert_eq!(crate::api::as_this_mac(&h.app.k.cfg.layout).get(switch).send().await.unwrap().status(), 200);
    let port = h.app.other_devices.reach(Default::default()).await.port;
    let browser = reqwest::Client::builder().no_proxy().build().unwrap();
    for host in [h.app.k.cfg.addr.to_string(), format!("[::1]:{port}")] {
        let get = |path: &str| browser.get(format!("http://{host}{v1}{path}"));
        let r = get("_lib/chart.js").send().await.unwrap();
        assert_eq!((r.status().as_u16(), r.headers().get("content-encoding")), (200, None), "{host}");
        let header = |name: &str| r.headers()[name].to_str().unwrap().to_string();
        assert_eq!(header("content-type"), "text/javascript; charset=utf-8");
        assert_eq!(
            (header("x-content-type-options"), header("access-control-allow-origin")),
            ("nosniff".into(), "*".into())
        );
        let lib = janus_artifact_kit::libs::find("chart.js").unwrap();
        assert_eq!(r.bytes().await.unwrap(), lib.bytes().as_ref());
        let r = get("_lib/chart.js").header("accept-encoding", "br, gzip").send().await.unwrap();
        assert_eq!(r.headers()["content-encoding"], "gzip");
        assert_eq!(r.bytes().await.unwrap(), lib.gzipped().unwrap());
        let font = get("_lib/fonts/Inter.woff2").header("accept-encoding", "gzip").send().await.unwrap();
        assert_eq!(
            (font.headers()["content-type"].to_str().unwrap(), font.headers().get("content-encoding")),
            ("font/woff2", None)
        );
        assert_eq!(get("_lib/page.css").send().await.unwrap().text().await.unwrap(), "p{}", "the page's own first");
        assert_eq!(get("_lib/mine.js").send().await.unwrap().text().await.unwrap(), "1");
        for none in ["_lib/", "_lib/d3.js", "_lib/chart.js.gz", "_lib/..%2Fchart.js", "sub/_lib/chart.js", "chart.js"] {
            assert_eq!(get(none).send().await.unwrap().status(), 404, "{none}");
        }
        let token = v1.trim_end_matches('/').rsplit('/').next().unwrap();
        let forged = format!("http://{host}{}_lib/chart.js", v1.replace(token, &"0".repeat(token.len())));
        assert_eq!(browser.get(forged).send().await.unwrap().status(), 404, "only at a page's address");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Another device opens an artifact with its link and goes through its versions, and that is all it
/// gets: on the listener for it there is nothing else of Janus's, whatever the request carries, and
/// what is left on a page there does not reach the agent. Turned off, nothing connects any more.
#[tokio::test(flavor = "multi_thread")]
async fn other_devices_view_an_artifact_and_reach_nothing_else() {
    let h = harness_with("chat-artifact-devices", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.shared.features.other_devices = true;
    });
    let c = tool_chat(&h, false).await;
    let publish = async |args: Value| {
        let (text, err) = c.call("publish_artifact", args).await;
        assert!(!err, "{text}");
        text.split_whitespace().find(|w| w.starts_with('a') && w.len() == 17).unwrap().to_string()
    };
    let artifact = publish(json!({ "title": "季度报告", "html": "<h1>one</h1>" })).await;
    let other = publish(json!({ "title": "别的页面", "html": "<h1>other</h1>" })).await;
    let solo = format!("solos/{}", c.id);
    let v1 = opens(&h.app, &solo, &artifact).await;
    publish(json!({ "artifact": artifact, "base_version": 1, "html": "<h1>two</h1>" })).await;
    let v2 = opens(&h.app, &solo, &artifact).await;
    let elsewhere = opens(&h.app, &solo, &other).await;

    // The switch is on until turned off; asked for, the listener is there.
    let mac = crate::api::as_this_mac(&h.app.k.cfg.layout);
    let here = format!("http://{}", h.app.k.cfg.addr);
    let read = async |r: reqwest::RequestBuilder| r.send().await.unwrap().json::<Value>().await.unwrap();
    let switch = format!("{here}/api/other-devices");
    assert_eq!(read(mac.get(&switch)).await["enabled"], true);
    let there = async || format!("http://[::1]:{}", h.app.other_devices.reach(Default::default()).await.port);
    let base = there().await;
    let device = reqwest::Client::builder().no_proxy().build().unwrap();
    let got = async |path: &str| {
        let r = device.get(format!("{base}{path}")).send().await.unwrap();
        (r.status().as_u16(), r.text().await.unwrap())
    };

    let (status, frame) = got(&v1).await;
    assert!(status == 200 && frame.contains(&v2), "the frame, with the versions to switch between");
    assert!(frame.contains(r#""mayComment":false"#) && frame.contains(r#""devices":false"#), "{frame}");
    let (status, versions) = got(&format!("{v1}.versions")).await;
    assert!(status == 200 && versions.contains(&v2) && !versions.contains(&other), "{versions}");
    for (path, says) in [(&v1, "one"), (&v2, "two")] {
        let (status, page) = got(&format!("{path}index.html")).await;
        assert!(status == 200 && page.contains(says), "{page}");
    }
    let mine = mac.get(format!("{here}{v1}")).send().await.unwrap().text().await.unwrap();
    assert!(mine.contains(r#""mayComment":true"#) && mine.contains(r#""devices":true"#));

    // Not found, as this Mac's own programs ask too: with the local token, a loopback name for a
    // host, the key of another artifact or version.
    let key = |path: &str| path.trim_end_matches('/').rsplit('/').next().unwrap().to_string();
    for path in [
        "/".to_string(),
        "/api/meta".into(),
        "/api/inbox".into(),
        "/api/stream".into(),
        "/api/other-devices".into(),
        format!("/api/{solo}"),
        format!("/api/{solo}/artifacts/{artifact}/link"),
        format!("/api/{solo}/artifacts/{artifact}/devices"),
        format!("/mcp/solo/{}/lead/", c.id),
        "/oauth/steward/callback?code=c&state=s".into(),
        "/artifact/".into(),
        format!("/artifact/solo/{}/", c.id),
        format!("{v1}.devices"),
        format!("{v1}../../2/{}/index.html", key(&v1)),
        v1.replace(&key(&v1), &"0".repeat(32)),
        v1.replace(&key(&v1), &key(&v2)),
        elsewhere.replace(&key(&elsewhere), &key(&v1)),
    ] {
        assert_eq!(got(&path).await.0, 404, "{path}");
        let r = mac.get(format!("{base}{path}")).header("host", &h.app.k.cfg.addr).send().await.unwrap();
        assert_eq!(r.status(), 404, "{path} with the local token");
    }

    // A comment is refused, as the frame there would send it and as the one on this Mac does.
    let said = json!({ "comments": [{ "kind": "comment", "text": "从手机上写的" }] });
    let send =
        |path: &str, origin: &str| device.post(format!("{base}{path}")).header("origin", origin).json(&said).send();
    for origin in [&base, &here] {
        let r = send(&v1, origin).await.unwrap();
        assert_eq!(r.status(), 403);
        assert!(
            r.json::<Value>().await.unwrap()["message"]
                .as_str()
                .unwrap()
                .contains(&janus_base::here!("装着 Janus 的 Mac"))
        );
    }
    assert_eq!(send(&v1.replace(&key(&v1), &"0".repeat(32)), &base).await.unwrap().status(), 404);
    let heard = |e: &Event| e.data.as_ref().is_some_and(|d| d.to_string().contains("从手机上写的"));
    assert!(!events(&h.app, &c.id).iter().any(heard), "nothing of it reached the chat");

    // The links are for the app and the frame on this Mac.
    let links = read(mac.get(format!("{here}/api/{solo}/artifacts/{artifact}/devices"))).await;
    for l in links["list"].as_array().unwrap() {
        assert!(l["url"].as_str().unwrap().ends_with(&v2) && !l["network"].as_str().unwrap().is_empty(), "{links}");
    }
    let of_v1 = read(device.get(format!("{here}{v1}.devices"))).await;
    assert!(of_v1["list"].as_array().unwrap().iter().all(|l| l["url"].as_str().unwrap().ends_with(&v1)), "{of_v1}");
    let page = device.get(format!("{here}{v1}.devices")).header("origin", "null").send().await.unwrap();
    assert_eq!(page.status(), 403, "not for the page inside");

    let off = read(mac.put(&switch).json(&json!({ "enabled": false }))).await;
    assert_eq!(off["enabled"], false);
    // Refused, or cut off: a process a test beside this one is starting has a copy of the socket
    // until its `exec`, and the system takes a connection for it that nothing answers.
    let late = reqwest::Client::builder().no_proxy().build().unwrap();
    assert!(late.get(format!("{base}{v1}")).send().await.is_err(), "no device is answered any more");
    let links = read(mac.get(format!("{here}/api/{solo}/artifacts/{artifact}/devices"))).await;
    assert_eq!(links["list"], json!([]));
    assert!(links["about"].as_str().unwrap().contains("设置 › 通用"), "{links}");
    assert_eq!(mac.get(format!("{here}{v1}")).send().await.unwrap().status(), 200, "this Mac is not affected");

    let on = read(mac.put(&switch).json(&json!({ "enabled": true }))).await;
    assert_eq!(on["enabled"], true);
    assert_eq!(device.get(format!("{}{v1}", there().await)).send().await.unwrap().status(), 200, "and back");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The port held by another program on the network side is said, stops nothing else, and is tried
/// again when the person looks once more; off and on again, it is the same port, and the choice holds
/// across a restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_port_held_by_another_program_is_said_and_tried_again() {
    let dir = janus_base::testkit::scratch::dir("other-devices-port");
    let held = std::net::TcpListener::bind("[::1]:0").unwrap();
    let port = held.local_addr().unwrap().port();
    let app = test_app_with(&dir, |cfg| {
        cfg.shared.features.other_devices = true;
        cfg.other_devices.port = port;
    });
    let follow = async || {
        crate::api::other_devices::follow(&app).await;
        app.other_devices.reach(Default::default()).await
    };
    let reach = follow().await;
    assert!(reach.switch == Switch::On && reach.addresses.is_empty());
    assert!(reach.problem.contains(&format!("端口 {port} 被别的程序占着")), "{}", reach.problem);
    drop(held);
    assert!(!follow().await.problem.contains("端口"));
    let answers = async || reqwest::get(format!("http://[::1]:{port}/")).await.map(|r| r.status().as_u16());
    assert_eq!(answers().await.unwrap(), 404);
    for _ in 0..3 {
        app.other_devices.choose(false).unwrap();
        follow().await;
        assert!(answers().await.is_err());
        app.other_devices.choose(true).unwrap();
        follow().await;
        assert_eq!(answers().await.unwrap(), 404, "on the same port again");
    }
    app.other_devices.choose(false).unwrap();
    let app = test_app_with(&dir, |cfg| cfg.shared.features.other_devices = true);
    assert_eq!(app.other_devices.switch(), Switch::Off, "kept across a restart");

    // A choice that cannot be read may have been to turn it off: nothing listens, and it says so.
    app.k.db.conn().execute("UPDATE configs SET data = '{}' WHERE kind = 'other_devices'", []).unwrap();
    crate::api::other_devices::follow(&app).await;
    let reach = app.other_devices.reach(Default::default()).await;
    assert_eq!(reach.switch, Switch::Unreadable);
    assert!(reach.addresses.is_empty() && reach.problem.contains("读不出这项设置"), "{}", reach.problem);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where other devices are let in, the switch on takes every address of the computer. Where they are not
/// (Windows, for now) nothing listens but what answers this computer alone, though the choice kept is on:
/// the switch cannot be turned, no page offers links, and it says why.
#[tokio::test(flavor = "multi_thread")]
async fn a_system_without_other_devices_listens_to_itself_alone() {
    use std::net::{Ipv4Addr, Ipv6Addr};
    let h = harness_with("artifact-devices-everywhere", &[("lead", false)], json!({}), |c| {
        c.shared.features.other_devices = true;
        c.other_devices.host = None;
    });
    let every: [std::net::IpAddr; 2] = [Ipv6Addr::UNSPECIFIED.into(), Ipv4Addr::UNSPECIFIED.into()];
    assert_eq!(h.app.other_devices.listens_on(), every);
    let _ = std::fs::remove_dir_all(&h.dir);

    // A port nobody else has: the listener for other devices would be the only one there.
    let port = std::net::TcpListener::bind("[::1]:0").unwrap().local_addr().unwrap().port();
    let h = harness_with("artifact-devices-missing", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.shared.features.other_devices = false;
        (c.other_devices.host, c.other_devices.port) = (None, port);
    });
    let kept = "SELECT data FROM configs WHERE kind = 'other_devices'";
    let kept = || h.app.k.db.conn().query_row(kept, [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(kept(), r#"{"enabled":true}"#);
    crate::api::other_devices::follow(&h.app).await;
    assert!(h.app.other_devices.listens_on().is_empty());
    for ip in ["[::1]", "127.0.0.1"] {
        assert!(tokio::net::TcpStream::connect(format!("{ip}:{port}")).await.is_err(), "nothing answers on {ip}");
    }

    let (status, body) = get(&h.app, "/api/other-devices?lang=zh").await;
    let said: Value = serde_json::from_str(&body).unwrap();
    assert!(status == 200 && said["enabled"] == false, "{body}");
    assert!(said["detail"].as_str().unwrap().contains("还不能让别的设备打开"), "{body}");
    let turn = crate::api::as_this_mac(&h.app.k.cfg.layout)
        .put(format!("http://{}/api/other-devices", h.app.k.cfg.addr))
        .json(&json!({ "enabled": true }));
    let refused = turn.send().await.unwrap();
    assert!(refused.status().is_client_error(), "{}", refused.status());
    assert!(refused.text().await.unwrap().contains("还不能让别的设备打开"));
    assert_eq!(kept(), r#"{"enabled":true}"#, "the choice kept is not touched");

    let c = tool_chat(&h, false).await;
    let (text, err) = c.call("publish_artifact", json!({ "title": "季度报告", "html": "<h1>one</h1>" })).await;
    assert!(!err, "{text}");
    let artifact = text.split_whitespace().find(|w| w.starts_with('a') && w.len() == 17).unwrap();
    let page = opens(&h.app, &format!("solos/{}", c.id), artifact).await;
    let frame = reqwest::get(format!("http://{}{page}", h.app.k.cfg.addr)).await.unwrap().text().await.unwrap();
    assert!(frame.contains(r#""devices":false"#) && frame.contains(r#""mayComment":true"#), "{frame}");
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
        { "path": "chart.png", "from": work.join("report/chart.png").written() }
    ]);
    let (text, err) = c.call("publish_artifact", json!({ "files": files })).await;
    assert!(!err && text.contains("v1") && text.contains("「分析报告」"), "{text}");
    assert_eq!(published(), 1);
    let artifact = text.split_whitespace().find(|w| w.starts_with('a') && w.len() == 17).unwrap().to_string();

    let path = opens(&h.app, &format!("solos/{}", c.id), &artifact).await;
    let browser = reqwest::Client::builder().no_proxy().build().unwrap();
    let get = |file: &str| browser.get(format!("http://{}{path}{file}", h.app.k.cfg.addr)).send();
    let got = get("chart.png").await.unwrap();
    assert_eq!(got.headers()["content-type"], "image/png");
    assert_eq!(got.bytes().await.unwrap().to_vec(), png, "the image as it is");
    let page = get("index.html").await.unwrap().text().await.unwrap();
    assert!(page.ends_with(&html[html.len() - 200..]) && page.len() > 700_000, "the whole page");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A collaborator has no artifact tools: they are not listed, the server's instructions do not name
/// them, and calling one by name with its own credential is refused and publishes nothing. The page
/// it wrote in the working directory is published by the lead, by path, and what the person says on
/// the page comes to the lead.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_publishes_the_page_a_collaborator_wrote() {
    let h = harness("lead-artifact", &[("lead", false), ("m1", true)], json!({ "T1": ["write:report.html"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let (token, t1) = client_mcp_cred(&h, "T1").await;
    let ask = |method: &str| {
        let req = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": {} });
        h.app.runs.janus(&run, &token, &t1, req)
    };
    let list = ask("tools/list").await.unwrap().unwrap().to_string();
    let init = ask("initialize").await.unwrap().unwrap().to_string();
    assert!(list.contains("submit") && !list.contains("_artifact"), "{list}");
    assert!(init.contains("submit") && !init.contains("_artifact"), "{init}");
    let files = json!([{ "path": "index.html", "from": "report.html" }]);
    let page = json!({ "title": "报告", "files": files });
    for (name, args) in [("publish_artifact", page.clone()), ("read_artifact", json!({}))] {
        let (text, err) = call_with_cred(&h.app, &run, &token, &t1, name, args).await.unwrap();
        assert!(err && text.contains("没有这个工具"), "{name}: {text}");
    }
    assert!(!has(&events(&h.app, &run), "artifact.published"));

    let (text, err) = tool(&h.app, &run, "lead", "publish_artifact", page).await;
    assert!(!err && text.contains("v1"), "{text}");
    let artifact = text.split_whitespace().find(|w| w.starts_with('a') && w.len() == 17).unwrap().to_string();
    let (text, _) = tool(&h.app, &run, "lead", "read_artifact", json!({ "artifact": artifact })).await;
    assert!(text.ends_with("\nT1"), "what the collaborator wrote: {text}");
    comment(&h, &run, &artifact, 1, "标题再大一点").await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A page a collaborator published before only the lead did: it has its card in the subtask's
/// conversation, the lead lists it, reads it and publishes its next version, and what the person
/// says on it comes to the lead, who can act on it.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_a_collaborator_published_before_is_the_leads_to_change() {
    let h = harness("member-artifact", &[("lead", false), ("m1", true)], json!({}));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let live = h.app.runs.run(&run).unwrap();
    let root = h.app.sessions.dirs(&*live).artifacts();
    let files = vec![NewFile::whole(store::ENTRY, "<h1>one</h1>")];
    let p = Publish { artifact: None, base: None, title: "旧报告", description: "", files, remove: vec![] };
    let v = store::publish(&root, p, janus_base::lang::Lang::Zh).unwrap().unwrap();
    let data = json!({ "artifact": v.artifact, "version": 1, "title": v.title, "description": "", "files": 1, "size": v.size });
    let t1 = SessionKey::Subtask("T1".into());
    let e = ev(EventKind::ArtifactPublished, Actor::of("T1"), "发布了 Artifact「旧报告」v1").data(data).in_session(&t1);
    h.app.sessions.emit_kept(&*live, e).unwrap();

    opens(&h.app, &format!("runs/{run}"), &v.artifact).await;
    let (text, _) = tool(&h.app, &run, "lead", "read_artifact", json!({})).await;
    assert!(text.starts_with(&format!("- {} v1「旧报告」", v.artifact)), "{text}");
    comment(&h, &run, &v.artifact, 1, "改成 two").await;
    let edits = json!([{ "path": "index.html", "edits": [{ "old_text": "one", "new_text": "two" }] }]);
    let next = json!({ "artifact": v.artifact, "base_version": 1, "files": edits });
    let (text, err) = tool(&h.app, &run, "lead", "publish_artifact", next).await;
    assert!(!err && text.contains("v2「旧报告」"), "{text}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The page Janus publishes of what a delivery leaves unresolved: the lead reads it and cannot
/// publish over it. What the person answers on it reaches the lead even with its session closed, and
/// says which issue it is about; it settles nothing and brings nothing to the branch.
#[tokio::test(flavor = "multi_thread")]
async fn answers_on_the_page_of_the_unresolved_reach_the_lead() {
    let h = harness(
        "unresolved-page",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["write:a.txt"], "C1": ["find"], "C2": ["still"], "lead-told": ["decline:I1"] }),
    );
    let tip = head(&h.repo);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let evs = events(&h.app, &run);
    let published = evs.iter().find(|e| e.kind() == EventKind::ArtifactPublished).unwrap();
    assert_eq!(published.actor(), Actor::Janus);
    let artifact = published.data.as_ref().unwrap()["artifact"].as_str().unwrap().to_string();

    let (text, err) = tool(&h.app, &run, "lead", "read_artifact", json!({ "artifact": artifact })).await;
    assert!(!err && text.contains("I1 C1 发现的第 1 个问题"), "{text}");
    let over = json!({ "artifact": artifact, "base_version": 1, "html": "<h1>都解决了</h1>" });
    let (text, err) = tool(&h.app, &run, "lead", "publish_artifact", over).await;
    assert!(err && text.contains("只能读"), "{text}");
    let count = |app: &App, kind: EventKind| events(app, &run).iter().filter(|e| e.kind() == kind).count();
    assert_eq!(count(&h.app, EventKind::ArtifactPublished), 1);

    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    app.recover().unwrap();
    assert!(app.runs.run(&run).is_none(), "nobody has the lead's session open");
    let base = format!("http://{}", app.k.cfg.addr);
    let path = opens(&app, &format!("runs/{run}"), &artifact).await;
    let answer = json!({ "I1 C1 发现的第 1 个问题": ["要改", "空的时候写「暂无」"] });
    let form = json!({ "comments": [{ "kind": "form", "label": "没解决的问题", "data": answer }] });
    let r = reqwest::Client::builder().no_proxy().build().unwrap().post(format!("{base}{path}"));
    let r = r.header("origin", &base).header("content-type", "application/json").body(form.to_string());
    let r = r.send().await.unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
    wait_until(&app, &run, "the answer to the lead", |e| {
        e.iter().any(|e| {
            let said = e.data.as_ref().and_then(|d| d["text"].as_str()).unwrap_or_default();
            e.kind() == EventKind::UserMessage
                && e.to() == Some(Actor::Lead)
                && said.starts_with(&format!("用户在 Janus 列的「没解决的问题」（{artifact} v1）上发来 1 份表单："))
                && ["I1 C1 发现的第 1 个问题", "要改", "空的时候写「暂无」"].iter().all(|t| said.contains(t))
        })
    })
    .await;
    assert_eq!(count(&app, EventKind::IssueResolved) + count(&app, EventKind::RunMerged), 0);
    assert_eq!(head(&h.repo), tip, "nothing of it is on the branch");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The address the app opens `artifact` of the record at `/api/{record}` at.
async fn opens(app: &App, record: &str, artifact: &str) -> String {
    let url = format!("http://{}/api/{record}/artifacts/{artifact}/link", app.k.cfg.addr);
    let r = crate::api::as_this_mac(&app.k.cfg.layout).get(url).send().await.unwrap();
    assert_eq!(r.status(), 200);
    r.json::<Value>().await.unwrap()["path"].as_str().unwrap().to_string()
}

/// The person comments `text` on version `version` of `artifact`'s page in goal run `run`: it is
/// on record as a message to the lead, and to no subtask.
async fn comment(h: &Harness, run: &str, artifact: &str, version: u32, text: &str) {
    let said: Vec<PageComment> = serde_json::from_value(json!([{ "kind": "comment", "text": text }])).unwrap();
    let sent = h.app.sessions.artifact_comments(run, artifact, version, &said).unwrap();
    h.app.runs.action(&h.app.runs.run(run).unwrap(), &sent.action).unwrap();
    let to_lead = |e: &Event| {
        e.kind.as_str() == "user.message"
            && e.to.as_deref() == Some("lead")
            && e.subtask.is_none()
            && e.data.as_ref().is_some_and(|d| d["text"].as_str().is_some_and(|t| t.contains(text)))
    };
    wait_until(&h.app, run, "the comments to the lead", |e| e.iter().any(to_lead)).await;
}
